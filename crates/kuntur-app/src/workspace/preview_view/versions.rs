//! Versiones de un archivo (0.6.0):
//!
//! - **Historial local** (idea E4): Kuntur guarda una copia comprimida cada vez que el archivo
//!   cambia: cómo estaba al empezar (Original), lo que guardé (Yo), lo que escribió un agente
//!   (Agente) u otro programa (Externo). «Historial» lista las versiones, muestra qué cambiaría al
//!   restaurar una y la pone en el editor (se puede deshacer). Ver `kuntur_preview::history`: 50
//!   por archivo, se borran a los 7 días (las 10 últimas siempre quedan).
//! - **Comparar con el disco** (idea E2): en el conflicto (el archivo cambió en el disco con
//!   cambios sin guardar), en vez de elegir todo lo mío o todo lo del disco, bloque por bloque.
//! - **El agente está editando** (idea E1): el gancho `PostToolUse` de Write/Edit trae la ruta;
//!   la pestaña muestra el ícono del agente un minuto y, al recargar, las líneas que cambiaron se
//!   resaltan unos segundos.
//!
//! Rendimiento: leer, comprimir, comparar y escribir va en segundo plano; solo se guardan
//! versiones de archivos que cambian (abrir un archivo para mirarlo no escribe nada).

use std::time::{Instant, SystemTime};

use gpui_kit::component::input::{TextDecoration, TextDecorationCollection};
use kuntur_preview::edit::EditDoc;
use kuntur_preview::history::{self, Entry, Origin};
use kuntur_preview::merge::{self, Pick, Piece};

use super::*;
use crate::i18n::{T, t};
use crate::workspace::files_panel::small_button;
use crate::workspace::toast_view::Toast;

/// Cuánto tiempo la pestaña muestra que la tocó un agente.
const AGENT_MARK: Duration = Duration::from_secs(60);
/// Cuánto tiempo se resaltan las líneas que cambiaron.
const FLASH_TIME: Duration = Duration::from_secs(4);
/// Líneas iguales que se ven antes y después de cada bloque distinto al comparar.
const MERGE_CONTEXT: usize = 2;

/// Carpeta del historial: junto a la configuración de prueba (`KUNTUR_CONFIG`) o en la carpeta
/// local de Kuntur.
pub(in crate::workspace) fn history_dir() -> PathBuf {
    match std::env::var_os("KUNTUR_CONFIG").map(PathBuf::from) {
        Some(config) => config
            .parent()
            .map_or_else(|| PathBuf::from("historial-editor"), |d| d.join("historial-editor")),
        None => kuntur_config::dirs::local_dir().join("historial-editor"),
    }
}

/// Guarda una versión en segundo plano (si es igual a la última, no hace nada).
pub(super) fn record_version(path: PathBuf, text: String, origin: Origin, min_gap: Duration, cx: &App) {
    cx.background_executor()
        .spawn(async move {
            let _ = history::record(&history_dir(), &path, &text, origin, SystemTime::now(), min_gap);
        })
        .detach();
}

/// Al arrancar: borra las versiones viejas (en segundo plano).
pub(in crate::workspace) fn prune_history(cx: &App) {
    cx.background_executor()
        .spawn(async move { history::prune_all(&history_dir(), SystemTime::now()) })
        .detach();
}

/// Líneas (desde 0) de `new` que no estaban en `old`.
fn changed_lines(old: &str, new: &str) -> Vec<usize> {
    kuntur_preview::diff_texts(old, new, 0)
        .into_iter()
        .filter(|l| l.kind == DiffLineKind::Added)
        .filter_map(|l| l.new_no)
        .filter_map(|n| usize::try_from(n).ok()?.checked_sub(1))
        .collect()
}

/// Bytes de cada línea pedida de `text` (para resaltarlas en el editor).
fn line_ranges(text: &str, lines: &[usize]) -> Vec<std::ops::Range<usize>> {
    let mut out = Vec::with_capacity(lines.len());
    let mut wanted = lines.iter().copied().peekable();
    let mut start = 0;
    for (n, l) in text.split('\n').enumerate() {
        while wanted.peek().is_some_and(|&w| w < n) {
            wanted.next();
        }
        if wanted.peek() == Some(&n) && !l.is_empty() {
            out.push(start..start + l.len());
        }
        start += l.len() + 1;
    }
    out
}

/// «Historial…» abierto en una pestaña.
pub(super) struct HistoryView {
    entries: Vec<Entry>,
    selected: usize,
    /// Texto de la versión elegida (`None` mientras se lee).
    text: Option<String>,
    /// Qué cambiaría al restaurarla (contra lo que se ve ahora).
    lines: Rc<[DiffLine]>,
    stats: DiffStats,
}

/// «Comparar» abierto en una pestaña con conflicto.
pub(super) struct MergeView {
    pieces: Vec<Piece>,
    picks: Vec<Pick>,
    disk: EditDoc,
}

/// Resaltado de las líneas que acaban de cambiar.
pub(super) enum Flash {
    /// Vista previa de solo lectura: los números de línea.
    Lines(Rc<[usize]>),
    /// Editor: decoraciones (se borran al soltarlas).
    Editor(TextDecorationCollection),
}

impl Workspace {
    // ── El agente está editando ─────────────────────────────────────────────

    /// El gancho avisó que un agente escribió `path`: se marcan sus pestañas.
    pub(in crate::workspace) fn note_agent_file(&mut self, path: &Path, cx: &mut Context<Self>) {
        let mut found = false;
        for tab in &mut self.preview.tabs {
            if tab.file().is_some_and(|p| same_file(p, path)) {
                tab.agent_at = Some(Instant::now());
                found = true;
            }
        }
        if !found {
            return;
        }
        cx.notify();
        // Para que la marca se apague sola.
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(AGENT_MARK).await;
            let _ = this.update(cx, |_, cx| cx.notify());
        })
        .detach();
    }

    /// El archivo de la pestaña cambió en el disco (de `old` a `new`): guarda las dos versiones en
    /// el historial y resalta las líneas nuevas.
    pub(super) fn note_disk_change(&mut self, id: u64, old: String, new: String, cx: &mut Context<Self>) {
        let Some(tab) = self.tab_index(id).map(|i| &self.preview.tabs[i]) else {
            return;
        };
        let Some(path) = tab.file().map(Path::to_path_buf) else {
            return;
        };
        let origin = if tab.agent_at.is_some_and(|at| at.elapsed() < AGENT_MARK) {
            Origin::Agent
        } else {
            Origin::External
        };
        cx.spawn(async move |this, cx| {
            let changed = cx
                .background_executor()
                .spawn(async move {
                    let root = history_dir();
                    let now = SystemTime::now();
                    // Cómo estaba antes (si ya no estaba guardado) y cómo quedó.
                    let _ = history::record(&root, &path, &old, Origin::Original, now, Duration::ZERO);
                    let _ = history::record(&root, &path, &new, origin, now, Duration::ZERO);
                    (changed_lines(&old, &new), new)
                })
                .await;
            let _ = this.update(cx, |w, cx| w.flash_lines(id, &changed.0, &changed.1, cx));
        })
        .detach();
    }

    /// Resalta `lines` de la pestaña (si sigue mostrando `text`) durante [`FLASH_TIME`].
    fn flash_lines(&mut self, id: u64, lines: &[usize], text: &str, cx: &mut Context<Self>) {
        if lines.is_empty() {
            return;
        }
        let accent = self.colors.accent;
        let Some(tab) = self.tab_index(id).map(|i| &mut self.preview.tabs[i]) else {
            return;
        };
        tab.flash = match &tab.editor {
            Some(ed) => {
                if ed.state.read(cx).value().as_ref() != text {
                    return;
                }
                let style = HighlightStyle {
                    background_color: Some(accent.opacity(0.28)),
                    ..HighlightStyle::default()
                };
                let decos = line_ranges(text, lines)
                    .into_iter()
                    .map(|r| TextDecoration::new(r, style))
                    .collect();
                Some(Flash::Editor(
                    ed.state.update(cx, |s, cx| s.create_decorations_collection(decos, cx)),
                ))
            }
            None => Some(Flash::Lines(Rc::from(lines))),
        };
        cx.notify();
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(FLASH_TIME).await;
            let _ = this.update(cx, |w, cx| {
                if let Some(i) = w.tab_index(id) {
                    if let Some(Flash::Editor(d)) = w.preview.tabs[i].flash.take() {
                        d.clear(cx);
                    }
                    cx.notify();
                }
            });
        })
        .detach();
    }

    /// Líneas resaltadas de la vista previa de solo lectura.
    pub(super) fn flashed(tab: &PreviewTab) -> Option<Rc<[usize]>> {
        match &tab.flash {
            Some(Flash::Lines(l)) => Some(Rc::clone(l)),
            _ => None,
        }
    }

    // ── Historial ───────────────────────────────────────────────────────────

    /// Texto que se ve ahora en la pestaña (el del editor o el leído).
    fn current_text(tab: &PreviewTab, cx: &App) -> Option<String> {
        match (&tab.editor, &tab.state) {
            (Some(ed), _) => Some(ed.state.read(cx).value().to_string()),
            (None, TabState::Ready { content, .. }) => content.text().map(str::to_owned),
            _ => None,
        }
    }

    pub(super) fn toggle_history(&mut self, id: u64, cx: &mut Context<Self>) {
        let Some(i) = self.tab_index(id) else {
            return;
        };
        let tab = &mut self.preview.tabs[i];
        if tab.history.take().is_some() {
            cx.notify();
            return;
        }
        let Some(path) = tab.file().map(Path::to_path_buf) else {
            return;
        };
        tab.merge = None;
        tab.transient = false;
        cx.spawn(async move |this, cx| {
            let entries = cx
                .background_executor()
                .spawn(async move { history::list(&history_dir(), &path) })
                .await;
            let _ = this.update(cx, |w, cx| {
                if let Some(i) = w.tab_index(id) {
                    let empty = entries.is_empty();
                    w.preview.tabs[i].history = Some(HistoryView {
                        entries,
                        selected: 0,
                        text: None,
                        lines: Rc::from([]),
                        stats: DiffStats::default(),
                    });
                    if empty {
                        cx.notify();
                    } else {
                        w.select_version(id, 0, cx);
                    }
                }
            });
        })
        .detach();
    }

    fn select_version(&mut self, id: u64, n: usize, cx: &mut Context<Self>) {
        let Some(tab) = self.tab_index(id).map(|i| &self.preview.tabs[i]) else {
            return;
        };
        let current = Self::current_text(tab, cx).unwrap_or_default();
        let Some(entry) = tab.history.as_ref().and_then(|h| h.entries.get(n)).cloned() else {
            return;
        };
        if let Some(h) = self
            .preview
            .tabs
            .iter_mut()
            .find(|t| t.id == id)
            .and_then(|t| t.history.as_mut())
        {
            h.selected = n;
            h.text = None;
        }
        cx.notify();
        cx.spawn(async move |this, cx| {
            let read = cx
                .background_executor()
                .spawn(async move {
                    let text = history::read(&entry).ok()?;
                    let lines = kuntur_preview::diff_texts(&current, &text, 3);
                    Some((text, lines))
                })
                .await;
            let _ = this.update(cx, |w, cx| {
                let Some(h) = w.tab_index(id).and_then(|i| w.preview.tabs[i].history.as_mut()) else {
                    return;
                };
                if h.selected != n {
                    return;
                }
                if let Some((text, lines)) = read {
                    h.stats = DiffStats::of(&lines);
                    h.lines = Rc::from(lines);
                    h.text = Some(text);
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// «Restaurar»: la versión elegida va al editor (sin guardar; se puede deshacer).
    fn restore_version(&mut self, id: u64, window: &mut Window, cx: &mut Context<Self>) {
        let Some(i) = self.tab_index(id) else {
            return;
        };
        let tab = &mut self.preview.tabs[i];
        let Some(text) = tab.history.as_ref().and_then(|h| h.text.clone()) else {
            return;
        };
        tab.history = None;
        if let Some(ed) = &tab.editor {
            ed.state.update(cx, |s, cx| s.replace_all(text, window, cx));
            self.show_toast(Toast::confirm(t(T::HistoryRestored)), cx);
            cx.notify();
            return;
        }
        // Sin editor: se abre con la versión encima de lo que hay en el disco (como un respaldo).
        let Some(path) = tab.file().map(Path::to_path_buf) else {
            return;
        };
        cx.spawn_in(window, async move |this, cx| {
            let read_path = path.clone();
            let result = cx
                .background_executor()
                .spawn(async move { kuntur_preview::read_for_edit(&read_path) })
                .await;
            let _ = this.update_in(cx, |w, window, cx| {
                if let Ok(doc) = &result {
                    w.preview.restore.insert(
                        id,
                        kuntur_preview::backup::Backup {
                            path,
                            text,
                            format: doc.format,
                            stamp: None,
                        },
                    );
                }
                w.install_editor(id, result, window, cx);
                w.show_toast(Toast::confirm(t(T::HistoryRestored)), cx);
            });
        })
        .detach();
    }

    pub(super) fn render_history_button(&self, tab: &PreviewTab, cx: &mut Context<Self>) -> Option<AnyElement> {
        if tab.file().is_none() || !tab.kind.is_textual() {
            return None;
        }
        let id = tab.id;
        Some(
            icon_button("preview-history", IconName::FileClock, &self.colors, t(T::HistoryOpen))
                .when(tab.history.is_some(), |d| d.bg(self.colors.accent.opacity(0.2)))
                .on_click(cx.listener(move |this, _, _, cx| this.toggle_history(id, cx)))
                .into_any_element(),
        )
    }

    /// Lista virtual con lo que cambiaría al restaurar la versión elegida.
    fn history_diff(&self, tab: &PreviewTab, h: &HistoryView, cx: &App) -> gpui::UniformList {
        let c = &self.colors;
        let id = tab.id;
        let lines = Rc::clone(&h.lines);
        let masking = self.mask_path(tab, cx);
        let added: Hsla = rgb(0x3fb950).into();
        let removed: Hsla = rgb(0xf85149).into();
        let (muted, text, accent) = (c.muted, c.text, c.accent);
        let mono = self.mono_font.clone();
        let size = px((self.settings.font_size - 1.0).max(9.0));
        let row_h = (size * 1.45).round();
        uniform_list(("history-diff", id), lines.len(), move |range, _, _| {
            range
                .filter_map(|i| {
                    let l = lines.get(i)?;
                    let (bg, fg) = match l.kind {
                        DiffLineKind::Added => (Some(added.opacity(0.16)), text),
                        DiffLineKind::Removed => (Some(removed.opacity(0.16)), text),
                        DiffLineKind::Hunk => (Some(accent.opacity(0.10)), accent),
                        DiffLineKind::Meta | DiffLineKind::NoNewline => (None, muted),
                        DiffLineKind::Context => (None, text),
                    };
                    let sign = match l.kind {
                        DiffLineKind::Added => "+",
                        DiffLineKind::Removed => "−",
                        _ => " ",
                    };
                    Some(
                        h_flex()
                            .h(row_h)
                            .w_full()
                            .px(px(6.))
                            .gap(px(6.))
                            .font_family(mono.clone())
                            .text_size(size)
                            .whitespace_nowrap()
                            .overflow_hidden()
                            .when_some(bg, gpui_kit::Styled::bg)
                            .child(div().w(px(10.)).flex_shrink_0().text_color(muted).child(sign))
                            .child(div().text_color(fg).child(match &masking {
                                Some(p) => super::secret_mask::mask_line(p, &l.text),
                                None => l.text.clone(),
                            })),
                    )
                })
                .collect()
        })
        .flex_1()
        .min_h_0()
    }

    pub(super) fn render_history(&self, tab: &PreviewTab, h: &HistoryView, cx: &mut Context<Self>) -> AnyElement {
        let c = self.colors.clone();
        let id = tab.id;
        let hover = c.hover;
        let origin_label = |o: Origin| match o {
            Origin::Original => t(T::HistoryOriginal),
            Origin::Mine => t(T::HistoryMine),
            Origin::Agent => t(T::HistoryAgent),
            Origin::External => t(T::HistoryExternal),
        };
        if h.entries.is_empty() {
            return v_flex()
                .size_full()
                .items_center()
                .justify_center()
                .p(px(20.))
                .gap(px(8.))
                .text_color(c.muted)
                .text_center()
                .child(t(T::HistoryEmpty))
                .child(
                    small_button("history-close", t(T::HistoryClose), c.text, &c)
                        .on_click(cx.listener(move |this, _, _, cx| this.toggle_history(id, cx))),
                )
                .into_any_element();
        }
        let list = h.entries.iter().enumerate().map(|(n, e)| {
            let when = jiff::Timestamp::try_from(e.time)
                .map(|ts| {
                    ts.to_zoned_datetime(jiff::tz::TimeZone::system())
                        .strftime("%d/%m %H:%M:%S")
                        .to_string()
                })
                .unwrap_or_default();
            let selected = n == h.selected;
            let tint = match e.origin {
                Origin::Agent => c.accent,
                Origin::Mine => c.ok,
                Origin::External => c.warn,
                Origin::Original => c.muted,
            };
            v_flex()
                .id(("history-entry", n))
                .w_full()
                .px(px(8.))
                .py(px(4.))
                .rounded(px(4.))
                .cursor_pointer()
                .when(selected, |d| d.bg(c.accent.opacity(0.18)))
                .when(!selected, |d| d.hover(move |s| s.bg(hover)))
                .on_click(cx.listener(move |this, _, _, cx| this.select_version(id, n, cx)))
                .child(div().text_size(px(12.)).text_color(c.text).child(when))
                .child(div().text_size(px(11.)).text_color(tint).child(origin_label(e.origin)))
        });
        let header = match &h.text {
            None => t(T::HistoryReading).to_string(),
            Some(_) if h.lines.is_empty() => t(T::HistorySame).to_string(),
            Some(_) => format!("{} · +{} −{}", t(T::HistoryChanges), h.stats.added, h.stats.removed),
        };
        let diff = self.history_diff(tab, h, cx);
        h_flex()
            .size_full()
            .child(
                v_flex()
                    .id("history-list")
                    .w(px(150.))
                    .h_full()
                    .flex_shrink_0()
                    .p(px(4.))
                    .gap(px(2.))
                    .border_r_1()
                    .border_color(c.border)
                    .overflow_y_scroll()
                    .children(list),
            )
            .child(
                v_flex()
                    .flex_1()
                    .min_w_0()
                    .h_full()
                    .child(
                        h_flex()
                            .w_full()
                            .flex_shrink_0()
                            .px(px(10.))
                            .py(px(4.))
                            .gap(px(6.))
                            .items_center()
                            .border_b_1()
                            .border_color(c.border)
                            .text_size(px(11.5))
                            .text_color(c.muted)
                            .child(div().flex_1().min_w_0().child(header))
                            .when(h.text.is_some() && !h.lines.is_empty(), |d| {
                                d.child(
                                    small_button("history-restore", t(T::HistoryRestore), c.accent, &c).on_click(
                                        cx.listener(move |this, _, window, cx| this.restore_version(id, window, cx)),
                                    ),
                                )
                            })
                            .child(
                                small_button("history-close", t(T::HistoryClose), c.text, &c)
                                    .on_click(cx.listener(move |this, _, _, cx| this.toggle_history(id, cx))),
                            ),
                    )
                    .child(diff),
            )
            .into_any_element()
    }

    // ── Comparar con el disco ───────────────────────────────────────────────

    pub(super) fn open_merge(&mut self, id: u64, cx: &mut Context<Self>) {
        let Some(tab) = self.tab_index(id).map(|i| &self.preview.tabs[i]) else {
            return;
        };
        let (Some(path), Some(ed)) = (tab.file().map(Path::to_path_buf), tab.editor.as_ref()) else {
            return;
        };
        let mine = ed.state.read(cx).value().to_string();
        cx.spawn(async move |this, cx| {
            let found = cx
                .background_executor()
                .spawn(async move {
                    let disk = kuntur_preview::read_for_edit(&path).map_err(|e| e.to_string())?;
                    let pieces = merge::pieces(&mine, &disk.text);
                    Ok::<_, String>((pieces, disk))
                })
                .await;
            let _ = this.update(cx, |w, cx| match found {
                Ok((pieces, disk)) => {
                    if let Some(i) = w.tab_index(id) {
                        let picks = vec![Pick::Mine; merge::conflicts(&pieces)];
                        let tab = &mut w.preview.tabs[i];
                        tab.history = None;
                        tab.merge = Some(MergeView { pieces, picks, disk });
                        cx.notify();
                    }
                }
                Err(e) => w.show_toast(Toast::confirm(format!("{}: {e}", t(T::EditOpenFailed))), cx),
            });
        })
        .detach();
    }

    fn pick(&mut self, id: u64, n: usize, pick: Pick, cx: &mut Context<Self>) {
        if let Some(m) = self.tab_index(id).and_then(|i| self.preview.tabs[i].merge.as_mut())
            && let Some(p) = m.picks.get_mut(n)
        {
            *p = pick;
            cx.notify();
        }
    }

    /// «Aplicar»: el editor queda con lo elegido, y el disco pasa a ser la base (guardar ya no
    /// choca).
    fn apply_merge(&mut self, id: u64, window: &mut Window, cx: &mut Context<Self>) {
        let Some(tab) = self.tab_index(id).map(|i| &mut self.preview.tabs[i]) else {
            return;
        };
        let Some(m) = tab.merge.take() else {
            return;
        };
        let Some(ed) = tab.editor.as_mut() else {
            return;
        };
        let text = merge::assemble(&m.pieces, &m.picks);
        ed.base = m.disk.text;
        ed.format = m.disk.format;
        ed.stamp = m.disk.stamp;
        ed.conflict = false;
        ed.state.update(cx, |s, cx| s.replace_all(text, window, cx));
        cx.notify();
    }

    /// Barra de «Comparar»: cuántos bloques, Aplicar y Cancelar.
    fn merge_header(&self, id: u64, count: usize, cx: &mut Context<Self>) -> AnyElement {
        let c = self.colors.clone();
        h_flex()
            .w_full()
            .flex_shrink_0()
            .px(px(10.))
            .py(px(4.))
            .gap(px(6.))
            .items_center()
            .border_b_1()
            .border_color(c.border)
            .text_size(px(11.5))
            .text_color(c.muted)
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .child(format!("{} · {}", t(T::MergeTitle), count)),
            )
            .child(
                small_button("merge-apply", t(T::MergeApply), c.accent, &c)
                    .on_click(cx.listener(move |this, _, window, cx| this.apply_merge(id, window, cx))),
            )
            .child(
                small_button("merge-cancel", t(T::EditCancel), c.text, &c).on_click(cx.listener(
                    move |this, _, _, cx| {
                        if let Some(i) = this.tab_index(id) {
                            this.preview.tabs[i].merge = None;
                            cx.notify();
                        }
                    },
                )),
            )
            .into_any_element()
    }

    pub(super) fn render_merge(&self, tab: &PreviewTab, m: &MergeView, cx: &mut Context<Self>) -> AnyElement {
        let c = self.colors.clone();
        let id = tab.id;
        let mono = self.mono_font.clone();
        let size = px((self.settings.font_size - 1.0).max(9.0));
        let masking = self.mask_path(tab, cx);
        let code = |text: String, color: Hsla| {
            let text = match &masking {
                Some(p) => super::secret_mask::mask_line(p, &text),
                None => text,
            };
            div()
                .w_full()
                .px(px(8.))
                .py(px(2.))
                .font_family(mono.clone())
                .text_size(size)
                .text_color(color)
                .whitespace_nowrap()
                .overflow_hidden()
                .child(text)
        };
        let mut blocks: Vec<AnyElement> = Vec::new();
        let mut n = 0usize;
        let last = m.pieces.len().saturating_sub(1);
        for (k, piece) in m.pieces.iter().enumerate() {
            match piece {
                Piece::Same(text) => {
                    let lines: Vec<&str> = text.lines().collect();
                    let keep_head = if k == 0 { 0 } else { MERGE_CONTEXT };
                    let keep_tail = if k == last { 0 } else { MERGE_CONTEXT };
                    let shown = if lines.len() > keep_head + keep_tail + 1 {
                        let mut v: Vec<String> = lines[..keep_head].iter().map(|l| (*l).to_owned()).collect();
                        v.push(format!(
                            "⋯ {} {}",
                            lines.len() - keep_head - keep_tail,
                            t(T::MergeSameLines)
                        ));
                        v.extend(lines[lines.len() - keep_tail..].iter().map(|l| (*l).to_owned()));
                        v
                    } else {
                        lines.iter().map(|l| (*l).to_owned()).collect()
                    };
                    blocks.extend(shown.into_iter().map(|l| code(l, c.muted).into_any_element()));
                }
                Piece::Conflict { mine, disk } => {
                    let pick = m.picks.get(n).copied().unwrap_or_default();
                    let at = n;
                    let panel = |title: &'static str, body: &str, chosen: bool, tint: Hsla| {
                        v_flex()
                            .flex_1()
                            .min_w_0()
                            .rounded(px(4.))
                            .border_1()
                            .border_color(if chosen { tint } else { c.border })
                            .bg(tint.opacity(if chosen { 0.14 } else { 0.04 }))
                            .child(
                                div()
                                    .px(px(8.))
                                    .py(px(2.))
                                    .text_size(px(11.))
                                    .text_color(tint)
                                    .child(title),
                            )
                            .children(body.lines().map(|l| code(l.to_owned(), c.text)).collect::<Vec<_>>())
                            .when(body.is_empty(), |d| d.child(code(t(T::MergeNothing).into(), c.muted)))
                    };
                    let choose = |label: &'static str, value: Pick| {
                        let on = pick == value;
                        small_button(
                            SharedString::from(format!("merge-{at}-{label}")),
                            label,
                            if on { c.accent } else { c.muted },
                            &c,
                        )
                        .on_click(cx.listener(move |this, _, _, cx| this.pick(id, at, value, cx)))
                    };
                    blocks.push(
                        v_flex()
                            .w_full()
                            .my(px(4.))
                            .gap(px(4.))
                            .child(
                                h_flex()
                                    .w_full()
                                    .gap(px(6.))
                                    .items_start()
                                    .child(panel(
                                        t(T::MergeMine),
                                        mine,
                                        matches!(pick, Pick::Mine | Pick::Both),
                                        c.accent,
                                    ))
                                    .child(panel(
                                        t(T::MergeDisk),
                                        disk,
                                        matches!(pick, Pick::Disk | Pick::Both),
                                        c.warn,
                                    )),
                            )
                            .child(
                                h_flex()
                                    .gap(px(4.))
                                    .child(choose(t(T::MergeTakeMine), Pick::Mine))
                                    .child(choose(t(T::MergeTakeDisk), Pick::Disk))
                                    .child(choose(t(T::MergeTakeBoth), Pick::Both)),
                            )
                            .into_any_element(),
                    );
                    n += 1;
                }
            }
        }
        v_flex()
            .size_full()
            .child(self.merge_header(id, m.picks.len(), cx))
            .child(
                v_flex()
                    .id("merge-blocks")
                    .flex_1()
                    .min_h_0()
                    .p(px(6.))
                    .overflow_y_scroll()
                    .children(blocks),
            )
            .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::{changed_lines, line_ranges};

    #[test]
    fn lineas_que_cambiaron() {
        assert_eq!(changed_lines("a\nb\nc\n", "a\nB\nc\nd\n"), [1, 3]);
        assert!(changed_lines("a\n", "a\n").is_empty());
    }

    #[test]
    fn bytes_de_las_lineas() {
        assert_eq!(line_ranges("ab\n\ncde\nf", &[0, 1, 2]), [0..2, 4..7]);
    }
}

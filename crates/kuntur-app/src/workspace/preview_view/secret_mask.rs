//! Secretos tapados (0.6.0, idea E3/E4): en `.env`, claves y archivos de credenciales se tapan todos
//! los valores, y en cualquier archivo los tokens con formato conocido (`sk-ant-…`, `ghp_…`, JWT).
//! El archivo no cambia: en el editor son decoraciones (texto transparente sobre una barra) y en la
//! vista previa de solo lectura se ven `*`. La línea del cursor se ve normal (para poder escribir un
//! valor), «Mostrar valores» los destapa todos, y Ctrl+C de una selección con un valor tapado no
//! copia sin destapar antes. Además, si un archivo de secretos no está en `.gitignore`, una franja
//! avisa y ofrece agregarlo.
//!
//! Rendimiento: la búsqueda va en segundo plano (al leer el archivo y tras una pausa al escribir);
//! en cada tecla solo se mira si el cursor cambió de línea.

use std::ops::Range;

use gpui_kit::component::input::{EditorState, TextDecoration, TextDecorationCollection};

use super::*;
use crate::git_status::{SecretHygiene, add_to_gitignore, secret_hygiene};
use crate::i18n::{T, t};
use crate::workspace::files_panel::small_button;
use crate::workspace::toast_view::Toast;

/// Pausa tras la última tecla antes de volver a buscar secretos.
const RESCAN_DELAY: Duration = Duration::from_millis(400);

/// Dónde hay secretos en el texto de `path`, en orden y sin solaparse.
pub(super) fn secret_ranges(path: &Path, text: &str) -> Vec<Range<usize>> {
    let mut r = kuntur_preview::secrets::secret_value_ranges(path, text);
    r.extend(kuntur_audit::redact::secret_ranges(text));
    r.sort_by_key(|r| r.start);
    let mut out: Vec<Range<usize>> = Vec::with_capacity(r.len());
    for x in r {
        match out.last_mut() {
            Some(last) if x.start <= last.end => last.end = last.end.max(x.end),
            _ => out.push(x),
        }
    }
    out
}

/// Las líneas con los secretos cambiados por `*` (un `*` por byte: los colores de sintaxis, que
/// van por bytes, siguen en su lugar). `None` si no hay secretos.
pub(super) fn masked_lines(path: &Path, lines: &[String]) -> Option<Vec<String>> {
    let joined = lines.join("\n");
    let ranges = secret_ranges(path, &joined);
    if ranges.is_empty() {
        return None;
    }
    let mut bytes = joined.into_bytes();
    for r in ranges {
        for b in &mut bytes[r] {
            if *b != b'\n' {
                *b = b'*';
            }
        }
    }
    // Un carácter de varios bytes tapado queda como varios `*` (siguen siendo ASCII válido); los
    // bordes de los rangos caen siempre entre caracteres.
    let text = String::from_utf8_lossy(&bytes).into_owned();
    Some(text.split('\n').map(str::to_owned).collect())
}

/// Una línea suelta con los secretos tapados (historial y comparar).
pub(super) fn mask_line(path: &Path, line: &str) -> String {
    let ranges = secret_ranges(path, line);
    if ranges.is_empty() {
        return line.to_owned();
    }
    let mut out = String::with_capacity(line.len());
    let mut at = 0;
    for r in ranges {
        out.push_str(&line[at..r.start]);
        out.extend(std::iter::repeat_n('*', line[r.clone()].chars().count()));
        at = r.end;
    }
    out.push_str(&line[at..]);
    out
}

/// Tapado de un editor abierto.
pub(super) struct Mask {
    /// Todos los secretos, sin estilo: sus rangos siguen las ediciones solos.
    track: TextDecorationCollection,
    /// Los que se ven tapados (todos menos los de la línea del cursor).
    shown: TextDecorationCollection,
    /// Línea del cursor la última vez que se tapó.
    line: Option<u32>,
    scan: Option<Task<()>>,
    _observe: Subscription,
}

impl Mask {
    /// Pone el tapado en un editor recién creado, con los secretos que se encontraron al leer.
    pub(super) fn install(
        id: u64,
        state: &Entity<EditorState>,
        ranges: Vec<Range<usize>>,
        cx: &mut Context<Workspace>,
    ) -> Self {
        let track = state.update(cx, |s, cx| {
            s.create_decorations_collection(
                ranges
                    .into_iter()
                    .map(|r| TextDecoration::new(r, HighlightStyle::default()))
                    .collect(),
                cx,
            )
        });
        let shown = state.update(cx, |s, cx| s.create_decorations_collection(Vec::new(), cx));
        // Cada aviso del editor (también al mover el cursor): ¿cambió de línea?
        let observe = cx.observe(state, move |this, _, cx| this.mask_cursor_moved(id, cx));
        Self {
            track,
            shown,
            line: None,
            scan: None,
            _observe: observe,
        }
    }
}

fn style(c: &UiColors) -> HighlightStyle {
    HighlightStyle {
        color: Some(gpui::transparent_black()),
        background_color: Some(c.muted.opacity(0.35)),
        ..HighlightStyle::default()
    }
}

impl Workspace {
    /// Vuelve a tapar si el cursor cambió de línea.
    fn mask_cursor_moved(&mut self, id: u64, cx: &mut Context<Self>) {
        let Some(ed) = self.tab_index(id).and_then(|i| self.preview.tabs[i].editor.as_ref()) else {
            return;
        };
        let Some(mask) = ed.mask.as_ref() else {
            return;
        };
        let line = ed.state.read(cx).cursor_position().line;
        if mask.line != Some(line) {
            self.apply_mask(id, cx);
        }
    }

    /// Tapa los secretos (salvo los de la línea del cursor) o los destapa todos.
    pub(super) fn apply_mask(&mut self, id: u64, cx: &mut Context<Self>) {
        let c = self.colors.clone();
        let hide = self.settings.editor.hide_secrets;
        let Some(tab) = self.tab_index(id).map(|i| &mut self.preview.tabs[i]) else {
            return;
        };
        let reveal = tab.reveal_secrets || !hide;
        let Some(ed) = tab.editor.as_mut() else {
            return;
        };
        let state = ed.state.clone();
        let Some(mask) = ed.mask.as_mut() else {
            return;
        };
        let s = state.read(cx);
        let line = s.cursor_position().line;
        let text = s.value();
        let line_range = line_bytes(&text, line);
        let ranges = mask.track.get_ranges(cx);
        mask.line = Some(line);
        let shown: Vec<TextDecoration> = if reveal {
            Vec::new()
        } else {
            ranges
                .into_iter()
                .filter(|r| r.end <= line_range.start || r.start > line_range.end)
                .map(|r| TextDecoration::new(r, style(&c)))
                .collect()
        };
        mask.shown.set(shown, cx);
    }

    /// Tras una pausa al escribir, vuelve a buscar secretos (en segundo plano).
    pub(super) fn schedule_mask_scan(&mut self, id: u64, cx: &mut Context<Self>) {
        let Some(tab) = self.tab_index(id).map(|i| &mut self.preview.tabs[i]) else {
            return;
        };
        let Some(path) = tab.file().map(Path::to_path_buf) else {
            return;
        };
        let Some(ed) = tab.editor.as_mut() else {
            return;
        };
        let state = ed.state.clone();
        let Some(mask) = ed.mask.as_mut() else {
            return;
        };
        mask.scan = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(RESCAN_DELAY).await;
            let Ok(text) = this.update(cx, |_, cx| state.read(cx).value().to_string()) else {
                return;
            };
            let (ranges, text) = cx
                .background_executor()
                .spawn(async move { (secret_ranges(&path, &text), text) })
                .await;
            let _ = this.update(cx, |w, cx| {
                let Some(ed) = w.tab_index(id).and_then(|i| w.preview.tabs[i].editor.as_ref()) else {
                    return;
                };
                // Si mientras tanto se escribió algo, la próxima búsqueda lo cubre.
                if ed.state.read(cx).value().as_ref() != text {
                    return;
                }
                if let Some(mask) = &ed.mask {
                    mask.track.set(
                        ranges
                            .into_iter()
                            .map(|r| TextDecoration::new(r, HighlightStyle::default()))
                            .collect(),
                        cx,
                    );
                }
                w.apply_mask(id, cx);
            });
        }));
    }

    /// «Mostrar valores» / «Ocultar valores» de la pestaña.
    pub(super) fn toggle_reveal(&mut self, id: u64, cx: &mut Context<Self>) {
        if let Some(i) = self.tab_index(id) {
            let tab = &mut self.preview.tabs[i];
            tab.reveal_secrets = !tab.reveal_secrets;
            self.apply_mask(id, cx);
            cx.notify();
        }
    }

    /// Botón «Mostrar valores» / «Ocultar valores» de la barra (solo con secretos).
    pub(super) fn render_reveal_button(&self, tab: &PreviewTab, cx: &mut Context<Self>) -> Option<AnyElement> {
        if !self.has_secrets(tab, cx) {
            return None;
        }
        let id = tab.id;
        let (icon, tip) = if tab.reveal_secrets {
            (IconName::EyeOff, t(T::SecretHide))
        } else {
            (IconName::Eye, t(T::SecretShow))
        };
        Some(
            super::super::icon_button("preview-reveal-secrets", icon, &self.colors, tip)
                .on_click(cx.listener(move |this, _, _, cx| this.toggle_reveal(id, cx)))
                .into_any_element(),
        )
    }

    /// Se cambió «Ocultar secretos» en la configuración.
    pub(in crate::workspace) fn refresh_secret_masks(&mut self, cx: &mut Context<Self>) {
        let ids: Vec<u64> = self.preview.tabs.iter().map(|t| t.id).collect();
        for id in ids {
            self.apply_mask(id, cx);
        }
        cx.notify();
    }

    /// Archivo cuyas líneas se tapan al mostrarlas sueltas (`None`: se ven tal cual).
    pub(super) fn mask_path(&self, tab: &PreviewTab, cx: &App) -> Option<PathBuf> {
        (!tab.reveal_secrets && self.has_secrets(tab, cx))
            .then(|| tab.file().map(Path::to_path_buf))
            .flatten()
    }

    /// ¿La pestaña tiene algo tapado (o tapable)?
    pub(super) fn has_secrets(&self, tab: &PreviewTab, cx: &App) -> bool {
        if !self.settings.editor.hide_secrets {
            return false;
        }
        match &tab.editor {
            Some(ed) => ed.mask.as_ref().is_some_and(|m| !m.track.get_ranges(cx).is_empty()),
            None => matches!(&tab.state, TabState::Ready { lines, .. } if lines.masked.is_some()),
        }
    }

    /// Ctrl+C en el editor: si la selección toca un valor tapado, no copia y avisa.
    pub(super) fn copy_blocked(&mut self, id: u64, cx: &mut Context<Self>) -> bool {
        let Some(tab) = self.tab_index(id).map(|i| &self.preview.tabs[i]) else {
            return false;
        };
        if tab.reveal_secrets || !self.settings.editor.hide_secrets {
            return false;
        }
        let Some(ed) = &tab.editor else {
            return false;
        };
        let Some(mask) = &ed.mask else {
            return false;
        };
        let sel = ed.state.read(cx).selected_range();
        if sel.is_empty() {
            return false;
        }
        let blocked = mask
            .track
            .get_ranges(cx)
            .iter()
            .any(|r| r.start < sel.end && sel.start < r.end);
        if blocked {
            self.show_toast(Toast::confirm(t(T::SecretCopyBlocked)), cx);
        }
        blocked
    }

    // ── ¿Está en .gitignore? ────────────────────────────────────────────────

    /// Al abrir un archivo de secretos: ¿lo ignora git? (en segundo plano; tres llamadas a `git`
    /// sin ventana, solo para estos archivos).
    pub(super) fn check_hygiene(&mut self, id: u64, cx: &mut Context<Self>) {
        let Some(path) = self
            .tab_index(id)
            .and_then(|i| self.preview.tabs[i].file().map(Path::to_path_buf))
        else {
            return;
        };
        if !kuntur_preview::secrets::is_secret_file(&path) {
            return;
        }
        cx.spawn(async move |this, cx| {
            let found = cx
                .background_executor()
                .spawn(async move { secret_hygiene(&path) })
                .await;
            let _ = this.update(cx, |w, cx| {
                if let Some(i) = w.tab_index(id) {
                    w.preview.tabs[i].hygiene = found.filter(|h| !h.ignored || h.tracked);
                    cx.notify();
                }
            });
        })
        .detach();
    }

    fn fix_gitignore(&mut self, id: u64, cx: &mut Context<Self>) {
        let Some(i) = self.tab_index(id) else {
            return;
        };
        let tab = &self.preview.tabs[i];
        let (Some(path), Some(h)) = (tab.file().map(Path::to_path_buf), tab.hygiene.clone()) else {
            return;
        };
        match add_to_gitignore(&h.root, &path) {
            Ok(()) => {
                self.show_toast(Toast::confirm(t(T::SecretGitignoreAdded)), cx);
                self.check_hygiene(id, cx);
            }
            Err(e) => self.show_toast(Toast::confirm(format!("{}: {e}", t(T::SecretGitignoreFailed))), cx),
        }
    }

    /// Franja de aviso: el archivo de secretos no está ignorado por git (o ya se subió).
    pub(super) fn render_hygiene_banner(&self, tab: &PreviewTab, cx: &mut Context<Self>) -> Option<AnyElement> {
        let h: &SecretHygiene = tab.hygiene.as_ref()?;
        let c = self.colors.clone();
        let id = tab.id;
        let warn = c.warn;
        let text = match (h.ignored, h.tracked) {
            (_, true) => t(T::SecretTracked),
            _ => t(T::SecretNotIgnored),
        };
        Some(
            h_flex()
                .w_full()
                .flex_shrink_0()
                .flex_wrap()
                .gap(px(6.))
                .px(px(10.))
                .py(px(5.))
                .items_center()
                .bg(warn.opacity(0.16))
                .border_b_1()
                .border_color(c.border)
                .text_size(px(12.))
                .text_color(c.text)
                .child(Icon::new(IconName::TriangleAlert).size(px(13.)).text_color(warn))
                .child(div().flex_1().min_w(px(120.)).child(text))
                .when(!h.ignored, |d| {
                    d.child(
                        small_button("hygiene-fix", t(T::SecretAddGitignore), c.accent, &c)
                            .on_click(cx.listener(move |this, _, _, cx| this.fix_gitignore(id, cx))),
                    )
                })
                .child(
                    small_button("hygiene-close", "×", c.muted, &c).on_click(cx.listener(move |this, _, _, cx| {
                        if let Some(i) = this.tab_index(id) {
                            this.preview.tabs[i].hygiene = None;
                            cx.notify();
                        }
                    })),
                )
                .into_any_element(),
        )
    }
}

/// Bytes de la línea `line` (sin el `\n`).
fn line_bytes(text: &str, line: u32) -> Range<usize> {
    let mut start = 0;
    for (n, l) in text.split('\n').enumerate() {
        if u32::try_from(n).is_ok_and(|n| n == line) {
            return start..start + l.len();
        }
        start += l.len() + 1;
    }
    start..start
}

#[cfg(test)]
mod tests {
    use super::{Path, line_bytes, masked_lines, secret_ranges};

    #[test]
    fn junta_los_secretos_del_env_y_los_tokens() {
        let text = "A=1\nTOKEN=ghp_abcdefghijklmnopqrstuvwxyz0123456789\n";
        let r = secret_ranges(Path::new(".env"), text);
        // El valor del `.env` contiene el token: queda un solo rango.
        assert_eq!(r.len(), 2, "{r:?}");
        assert_eq!(&text[r[0].clone()], "1");
        assert!(text[r[1].clone()].starts_with("ghp_"));
    }

    #[test]
    fn la_vista_previa_ve_asteriscos() {
        let lines = vec!["CLAVE=año".to_owned(), "# nota".to_owned()];
        let m = masked_lines(Path::new(".env"), &lines).unwrap();
        assert_eq!(m, ["CLAVE=****", "# nota"]);
        assert!(masked_lines(Path::new("a.rs"), &["let a = 1;".to_owned()]).is_none());
    }

    #[test]
    fn linea_suelta_tapada() {
        assert_eq!(super::mask_line(Path::new(".env"), "CLAVE=año"), "CLAVE=***");
        assert_eq!(super::mask_line(Path::new("a.rs"), "let a = 1;"), "let a = 1;");
    }

    #[test]
    fn bytes_de_una_linea() {
        assert_eq!(line_bytes("ab\ncde\nf", 1), 3..6);
        assert_eq!(line_bytes("ab", 5), 3..3);
    }
}

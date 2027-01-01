//! Edición en vivo de un archivo desde la vista previa: «Editar» en la barra (o abrirlo y
//! escribir) cambia la pestaña a un editor con números de línea, colores de sintaxis, búsqueda
//! (Ctrl+F), deshacer y rehacer, y Guardar (Ctrl+S).
//!
//! - **Formato del archivo**: se lee y se guarda con `kuntur_preview::edit`, que respeta la
//!   codificación (UTF-8, con BOM, UTF-16) y los fines de línea (CRLF/LF). Un archivo que no es
//!   texto válido, o de más de 2 MB, no se edita (guardarlo lo dañaría).
//! - **Cambios del agente**: si el archivo cambia en el disco mientras se edita, sin cambios
//!   propios el editor toma la versión nueva; con cambios sin guardar, avisa y deja elegir.
//! - **No perder trabajo**: cerrar la pestaña, «Terminar de editar», cerrar todo o la ventana con
//!   cambios sin guardar pregunta antes (Guardar / Descartar / Cancelar).
//! - **Nunca pisar al agente**: al guardar se comprueba que el archivo siga con la fecha y el tamaño
//!   de cuando se leyó; si cambió (aunque el vigilante aún no haya avisado), no se escribe y se
//!   muestra el conflicto.
//! - **Respaldo**: con cambios sin guardar, el texto se copia cada segundo a una carpeta de Kuntur
//!   (`kuntur_preview::backup`); si Kuntur se cierra de golpe, al volver se recupera.
//! - **Colores**: los de `kuntur_preview::Lang` (syntect, ~200 lenguajes, con los colores del
//!   tema), incrementales: cada tecla vuelve a analizar solo lo que cambió, con un tope de tiempo
//!   para no perder un cuadro; lo que no alcanza (o el archivo entero al abrirlo) sigue por tramos
//!   cortos entre cuadros. Medido en `kuntur-preview/tests/rendimiento.rs`.

use std::cell::RefCell;
use std::ops::Range;

use gpui_kit::component::input::{
    Editor, EditorState, FoldRange, HighlightStyleResolver, InputEdit, InputEvent, InputHighlighter, Position, Redo,
    Rope, RopeExt as _, TabSize, Undo,
};
use kuntur_preview::backup::{self, Backup};
use kuntur_preview::edit::{EditDoc, EditError, FileStamp, SaveError, TextFormat};
use kuntur_preview::{Highlighter, Lang, Progress, Span};

use super::*;
use crate::i18n::{T, t};
use crate::theme_bridge::SyntaxColors;
use crate::workspace::files_panel::small_button;
use crate::workspace::toast_view::Toast;

/// Tiempo de colores por tecla (el resto del cuadro de 16 ms queda para dibujar).
const KEY_HIGHLIGHT_TIME: Duration = Duration::from_millis(6);
/// Lo que falta se colorea en tramos de este tiempo, con una pausa igual entre uno y otro (la
/// interfaz sigue fluida). El estado de syntect con Oniguruma no puede pasar a otro hilo.
const HIGHLIGHT_SLICE: Duration = Duration::from_millis(5);
/// Pausa desde la última tecla hasta copiar el respaldo de lo no guardado.
const BACKUP_DELAY: Duration = Duration::from_secs(1);

/// Carpeta de los respaldos: junto a la configuración de prueba (`KUNTUR_CONFIG`, humo y tests) o
/// en la carpeta local de Kuntur.
pub(in crate::workspace) fn backup_dir() -> PathBuf {
    match std::env::var_os("KUNTUR_CONFIG").map(PathBuf::from) {
        Some(config) => config
            .parent()
            .map_or_else(|| PathBuf::from("respaldos-editor"), |d| d.join("respaldos-editor")),
        None => kuntur_config::dirs::local_dir().join("respaldos-editor"),
    }
}

/// Editor abierto en una pestaña.
#[expect(
    clippy::struct_excessive_bools,
    reason = "estados independientes: cambios sin guardar, conflicto, guardando y autoguardado"
)]
pub(super) struct TabEditor {
    pub(super) state: Entity<EditorState>,
    /// Texto en el disco la última vez que se leyó o guardó (con `\n`).
    pub(super) base: String,
    pub(super) format: TextFormat,
    /// Hay cambios sin guardar.
    pub(super) dirty: bool,
    /// El archivo cambió en el disco mientras había cambios sin guardar.
    pub(super) conflict: bool,
    saving: bool,
    /// Fecha y tamaño del archivo al leerlo o guardarlo (`None`: no comprobar en el próximo
    /// guardado, tras «Mantener la mía»).
    pub(super) stamp: Option<FileStamp>,
    /// Lenguaje con que se colorea (para la barra).
    lang: Option<&'static str>,
    /// Respaldo pendiente (se reemplaza en cada tecla).
    _backup: Option<Task<()>>,
    /// Autoguardado pendiente (con «Tras una pausa»; se reemplaza en cada tecla).
    _autosave: Option<Task<()>>,
    /// El guardado en curso es automático (sin aviso; el historial guarda una versión cada 5 min).
    autosaving: bool,
    /// Revisión de sintaxis pendiente (JSON, TOML, YAML; `checks.rs`).
    pub(super) check: Option<Task<()>>,
    /// Primer error de sintaxis encontrado.
    pub(super) problem: Option<kuntur_preview::validate::Problem>,
    /// Secretos tapados (solo en archivos de secretos o con tokens; `secret_mask.rs`).
    pub(super) mask: Option<super::secret_mask::Mask>,
    _changes: Subscription,
}

/// Qué se hace después de resolver los cambios sin guardar.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Then {
    CloseTab,
    StopEditing,
    CloseAll,
    CloseWindow,
}

/// Pregunta abierta: la pestaña `id` tiene cambios sin guardar y se quiere `then`.
#[derive(Clone, Copy, Debug)]
pub(super) struct Pending {
    id: u64,
    then: Then,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Choice {
    Save,
    Discard,
    Cancel,
}

// ── Colores de sintaxis en el editor ────────────────────────────────────────

/// Fragmentos coloreados con posiciones absolutas (bytes) sobre todo el texto, en orden.
fn absolute_runs(spans: &[Vec<Span>], lines: &[&str]) -> Runs {
    let mut runs = Vec::new();
    let mut start = 0;
    for (line, spans) in lines.iter().zip(spans) {
        runs.extend(
            spans
                .iter()
                .map(|s| (start + s.range.start..start + s.range.end, s.kind)),
        );
        start += line.len() + 1;
    }
    runs
}

/// Divide `range` en tramos ordenados y sin huecos: los coloreados con su clase y el resto con
/// `None` (el editor pide que la lista cubra todo el rango).
fn cover(runs: &[(Range<usize>, TokenKind)], range: &Range<usize>) -> Vec<(Range<usize>, Option<TokenKind>)> {
    let mut out = Vec::new();
    let mut at = range.start;
    let first = runs.partition_point(|(r, _)| r.end <= range.start);
    for (r, kind) in &runs[first..] {
        if r.start >= range.end {
            break;
        }
        let (s, e) = (r.start.max(at), r.end.min(range.end));
        if s >= e {
            continue;
        }
        if s > at {
            out.push((at..s, None));
        }
        out.push((s..e, Some(*kind)));
        at = e;
    }
    if at < range.end {
        out.push((at..range.end, None));
    }
    out
}

/// Fragmentos coloreados del texto entero (posiciones absolutas, en orden).
type Runs = Vec<(Range<usize>, TokenKind)>;

/// Resaltador del editor con el mismo lenguaje (y colores del tema) que la vista previa.
struct KunturHighlighter {
    colors: SyntaxColors,
    /// Estado incremental (compartido con la tarea que termina lo que no alcanzó en la tecla).
    hl: Rc<RefCell<Highlighter>>,
    runs: Rc<RefCell<Runs>>,
    /// Terminar los colores por tramos (reemplazarla cancela la anterior).
    task: Option<Task<()>>,
}

impl KunturHighlighter {
    fn new(lang: Lang, colors: SyntaxColors) -> Self {
        Self {
            colors,
            hl: Rc::new(RefCell::new(lang.highlighter())),
            runs: Rc::default(),
            task: None,
        }
    }

    fn rehighlight(&mut self, text: &Rope, window: &mut Window, cx: &mut Context<EditorState>) {
        let text = text.to_string();
        let lines: Vec<&str> = text.split('\n').collect();
        let mut hl = self.hl.borrow_mut();
        let progress = hl.update_for(&lines, KEY_HIGHLIGHT_TIME);
        *self.runs.borrow_mut() = absolute_runs(hl.spans(), &lines);
        drop(hl);
        self.task = (progress == Progress::Partial).then(|| {
            let (hl, runs) = (Rc::clone(&self.hl), Rc::clone(&self.runs));
            cx.spawn_in(window, async move |editor, cx| {
                loop {
                    cx.background_executor().timer(HIGHLIGHT_SLICE).await;
                    let lines: Vec<&str> = text.split('\n').collect();
                    let mut hl = hl.borrow_mut();
                    if hl.update_for(&lines, HIGHLIGHT_SLICE) == Progress::Done {
                        *runs.borrow_mut() = absolute_runs(hl.spans(), &lines);
                        break;
                    }
                }
                let _ = editor.update(cx, |_, cx| cx.notify());
            })
        });
    }
}

/// Colores de SQL para el editor de consultas de «Bases de datos».
pub(in crate::workspace) fn sql_highlighter(
    colors: SyntaxColors,
) -> gpui_kit::component::input::InputHighlighterFactory {
    Rc::new(move |_: &str| {
        let lang = Lang::Builtin(kuntur_preview::Syntax::Sql);
        Some(Box::new(KunturHighlighter::new(lang, colors)) as Box<dyn InputHighlighter>)
    })
}

impl InputHighlighter for KunturHighlighter {
    fn language(&self) -> SharedString {
        "kuntur".into()
    }

    fn update(
        &mut self,
        _edit: Option<InputEdit>,
        text: &Rope,
        _folding: bool,
        window: &mut Window,
        cx: &mut Context<EditorState>,
    ) {
        self.rehighlight(text, window, cx);
    }

    fn update_batch(
        &mut self,
        edits: &[(InputEdit, Rope)],
        _folding: bool,
        window: &mut Window,
        cx: &mut Context<EditorState>,
    ) {
        if let Some((_, text)) = edits.last() {
            self.rehighlight(text, window, cx);
        }
    }

    fn styles(
        &self,
        range: &Range<usize>,
        _resolver: &dyn HighlightStyleResolver,
    ) -> Vec<(Range<usize>, HighlightStyle)> {
        cover(&self.runs.borrow(), range)
            .into_iter()
            .map(|(r, kind)| {
                let style = kind.map_or_else(HighlightStyle::default, |kind| HighlightStyle {
                    color: Some(self.colors.color(kind)),
                    font_style: (kind == TokenKind::Comment).then_some(FontStyle::Italic),
                    ..HighlightStyle::default()
                });
                (r, style)
            })
            .collect()
    }

    fn fold_ranges(&self, _text: &Rope) -> Vec<FoldRange> {
        Vec::new()
    }
}

/// ¿Indenta con tabuladores? (la mayoría de las líneas indentadas empiezan con `\t`).
fn uses_hard_tabs(text: &str) -> bool {
    let (mut tabs, mut spaces) = (0usize, 0usize);
    for line in text.lines().take(2000) {
        if line.starts_with('\t') {
            tabs += 1;
        } else if line.starts_with("  ") {
            spaces += 1;
        }
    }
    tabs > spaces
}

/// Lo que vuelve del guardado (en segundo plano).
struct Saved {
    /// El texto del editor al guardar.
    typed: String,
    /// Lo que se escribió (formateado, si se formateó).
    written: String,
    /// El formateador falló: se guardó sin formatear.
    format_error: Option<String>,
    result: Result<FileStamp, SaveError>,
}

impl PreviewTab {
    /// ¿Se puede editar? Archivos de texto leídos enteros.
    fn editable(&self) -> bool {
        if self.file().is_none() || !self.kind.is_textual() {
            return false;
        }
        match &self.state {
            TabState::Ready {
                content: Content::Text(d) | Content::Markdown(d),
                ..
            } => !d.truncated,
            // SVG y HTML se ven como imagen o página: su código se edita igual.
            TabState::Ready { .. } => true,
            TabState::Loading | TabState::Error(_) => false,
        }
    }

    pub(super) fn dirty(&self) -> bool {
        self.editor.as_ref().is_some_and(|e| e.dirty)
    }
}

impl Workspace {
    // ── Abrir y cerrar el editor ────────────────────────────────────────────

    /// «Editar»: lee el archivo (en segundo plano) y cambia la pestaña al editor.
    pub(super) fn start_editing(&mut self, i: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(tab) = self.preview.tabs.get_mut(i) else {
            return;
        };
        if tab.editor.is_some() {
            return;
        }
        let Some(path) = tab.file().map(Path::to_path_buf) else {
            return;
        };
        tab.transient = false;
        let id = tab.id;
        cx.spawn_in(window, async move |this, cx| {
            let result = cx
                .background_executor()
                .spawn(async move { kuntur_preview::read_for_edit(&path) })
                .await;
            let _ = this.update_in(cx, |w, window, cx| w.install_editor(id, result, window, cx));
        })
        .detach();
    }

    pub(super) fn install_editor(
        &mut self,
        id: u64,
        result: Result<EditDoc, EditError>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(i) = self.tab_index(id) else {
            return;
        };
        let doc = match result {
            Ok(doc) => doc,
            Err(e) => {
                self.show_toast(Toast::confirm(format!("{}: {e}", t(T::EditOpenFailed))), cx);
                return;
            }
        };
        let tab = &self.preview.tabs[i];
        if tab.editor.is_some() {
            return;
        }
        let first_line = doc.text.lines().next().unwrap_or_default();
        let lang = tab.file().and_then(|p| Lang::for_path(p, first_line));
        // Sin línea pedida: donde se estaba leyendo, o la recordada.
        let shown = u32::try_from(super::reading::top_line(&tab.src_scroll)).unwrap_or(0);
        let remembered = match (tab.line, tab.file().map(Path::to_path_buf)) {
            (None, _) if shown > 0 => Some(shown + 1),
            (None, Some(p)) => self.remembered_line(&p).map(|l| l + 1),
            _ => None,
        };
        let tab = &self.preview.tabs[i];
        let line = tab.line.or(remembered);
        // Recuperado de un respaldo: el texto sin guardar va encima del que hay en disco.
        let restored = self.preview.restore.remove(&id);
        let initial = restored.as_ref().map_or_else(|| doc.text.clone(), |b| b.text.clone());
        let colors = self.colors.syntax;
        let hard_tabs = uses_hard_tabs(&doc.text);
        let state = cx.new(|cx| {
            let mut s = EditorState::new(window, cx)
                .tab_size(TabSize { tab_size: 4, hard_tabs })
                .soft_wrap(false)
                .language("kuntur")
                .default_value(initial.clone());
            if let Some(lang) = lang {
                let factory: gpui_kit::component::input::InputHighlighterFactory = Rc::new(move |_: &str| {
                    Some(Box::new(KunturHighlighter::new(lang, colors)) as Box<dyn InputHighlighter>)
                });
                s.set_highlighter_factory(factory, cx);
            }
            s
        });
        let changes = cx.subscribe_in(&state, window, move |this, _, ev: &InputEvent, window, cx| match ev {
            InputEvent::Change => this.editor_changed(id, window, cx),
            InputEvent::Blur if this.settings.editor.autosave == kuntur_config::AutoSave::OnBlur => {
                this.autosave(id, window, cx);
            }
            _ => {}
        });
        state.update(cx, |s, cx| match line {
            Some(l) if l > 1 => s.set_cursor_position(Position::new(l - 1, 0), window, cx),
            _ => s.focus(window, cx),
        });
        let secrets = tab
            .file()
            .map_or_default(|p| super::secret_mask::secret_ranges(p, &initial));
        let watch = !secrets.is_empty() || tab.file().is_some_and(kuntur_preview::secrets::is_secret_file);
        let mask = watch.then(|| super::secret_mask::Mask::install(id, &state, secrets, cx));
        let dirty = initial != doc.text;
        // El archivo cambió en el disco desde el respaldo: mostrar el conflicto.
        let conflict = dirty
            && restored
                .as_ref()
                .is_some_and(|b| b.stamp.is_some() && b.stamp != doc.stamp);
        if let Some(path) = self.preview.tabs[i].file() {
            super::versions::record_version(
                path.to_path_buf(),
                doc.text.clone(),
                kuntur_preview::history::Origin::Original,
                Duration::ZERO,
                cx,
            );
        }
        let tab = &mut self.preview.tabs[i];
        tab.diff_mode = false;
        if dirty {
            tab.transient = false;
        }
        tab.editor = Some(TabEditor {
            state,
            base: doc.text,
            format: doc.format,
            dirty,
            conflict,
            saving: false,
            stamp: doc.stamp,
            lang: lang.map(Lang::name),
            _backup: None,
            _autosave: None,
            autosaving: false,
            check: None,
            problem: None,
            mask,
            _changes: changes,
        });
        self.apply_mask(id, cx);
        self.schedule_check(id, false, cx);
        if restored.is_some() && !dirty {
            self.remove_backup(id, cx);
        }
        // El visor web (HTML/SVG) se oculta mientras se edita el código.
        self.sync_web_visibility(cx);
        cx.notify();
    }

    pub(super) fn editor_changed(&mut self, id: u64, window: &mut Window, cx: &mut Context<Self>) {
        let Some(i) = self.tab_index(id) else {
            return;
        };
        let tab = &mut self.preview.tabs[i];
        let Some(ed) = tab.editor.as_mut() else {
            return;
        };
        let dirty = ed.state.read(cx).value().as_ref() != ed.base;
        let masked = ed.mask.is_some();
        if dirty != ed.dirty {
            ed.dirty = dirty;
            tab.transient = false;
            cx.notify();
        }
        if dirty {
            self.schedule_backup(id, cx);
            if self.settings.editor.autosave == kuntur_config::AutoSave::AfterDelay {
                self.schedule_autosave(id, window, cx);
            }
        } else {
            self.remove_backup(id, cx);
        }
        if masked {
            self.schedule_mask_scan(id, cx);
        }
        self.schedule_check(id, true, cx);
    }

    // ── Autoguardado (0.6.0, apagado por defecto) ───────────────────────────

    fn schedule_autosave(&mut self, id: u64, window: &mut Window, cx: &mut Context<Self>) {
        let delay = Duration::from_secs(u64::from(self.settings.editor.autosave_secs.clamp(1, 60)));
        let task = cx.spawn_in(window, async move |this, cx| {
            cx.background_executor().timer(delay).await;
            let _ = this.update_in(cx, |w, window, cx| w.autosave(id, window, cx));
        });
        if let Some(ed) = self.tab_index(id).and_then(|i| self.preview.tabs[i].editor.as_mut()) {
            ed._autosave = Some(task);
        }
    }

    /// Guarda solo, si hay cambios y no hay conflicto con el disco (el guardado igual comprueba
    /// que el archivo no haya cambiado: nunca pisa lo que escribió un agente).
    fn autosave(&mut self, id: u64, window: &mut Window, cx: &mut Context<Self>) {
        let pending = self.preview.pending.is_some_and(|p| p.id == id);
        let Some(ed) = self.tab_index(id).and_then(|i| self.preview.tabs[i].editor.as_mut()) else {
            return;
        };
        if !ed.dirty || ed.conflict || ed.saving || pending {
            return;
        }
        ed.autosaving = true;
        self.save_editor(id, None, window, cx);
    }

    // ── Respaldo de lo no guardado ──────────────────────────────────────────

    /// Copia el texto sin guardar al respaldo, un segundo después de la última tecla.
    fn schedule_backup(&mut self, id: u64, cx: &mut Context<Self>) {
        let task = cx.spawn(async move |this, cx| {
            cx.background_executor().timer(BACKUP_DELAY).await;
            let Ok(Some(b)) = this.update(cx, |w, cx| {
                let tab = &w.preview.tabs[w.tab_index(id)?];
                let ed = tab.editor.as_ref().filter(|e| e.dirty)?;
                Some(Backup {
                    path: tab.file()?.to_path_buf(),
                    text: ed.state.read(cx).value().to_string(),
                    format: ed.format,
                    stamp: ed.stamp,
                })
            }) else {
                return;
            };
            let dir = backup_dir();
            cx.background_executor()
                .spawn(async move {
                    let _ = backup::write(&dir, &b);
                })
                .await;
        });
        if let Some(ed) = self.tab_index(id).and_then(|i| self.preview.tabs[i].editor.as_mut()) {
            ed._backup = Some(task);
        }
    }

    /// Borra el respaldo del archivo de la pestaña (ya guardado o descartado).
    fn remove_backup(&mut self, id: u64, cx: &mut Context<Self>) {
        let Some(i) = self.tab_index(id) else {
            return;
        };
        if let Some(ed) = self.preview.tabs[i].editor.as_mut() {
            ed._backup = None;
        }
        let Some(path) = self.preview.tabs[i].file().map(Path::to_path_buf) else {
            return;
        };
        cx.background_executor()
            .spawn(async move { backup::remove(&backup_dir(), &path) })
            .detach();
    }

    /// Al arrancar: abre en el editor los archivos con respaldo (Kuntur se cerró sin guardarlos).
    pub(in crate::workspace) fn restore_editor_backups(window: &mut Window, cx: &mut Context<Self>) {
        cx.spawn_in(window, async move |this, cx| {
            let found = cx
                .background_executor()
                .spawn(async move {
                    let found = backup::read_all(&backup_dir());
                    // Copias de archivos remotos de la sesión anterior: fuera, salvo las que tienen
                    // cambios sin guardar que se van a recuperar.
                    let keep: Vec<PathBuf> = found.iter().map(|b| b.path.clone()).collect();
                    super::remote::clean_mirrors(&keep);
                    found
                })
                .await;
            if found.is_empty() {
                return;
            }
            let _ = this.update_in(cx, |w, window, cx| {
                let n = found.len();
                for b in found {
                    let path = b.path.clone();
                    w.open_preview(path, None, window, cx);
                    let i = w.preview.active;
                    let id = w.preview.tabs[i].id;
                    w.preview.restore.insert(id, b);
                    w.start_editing(i, window, cx);
                }
                w.show_toast(Toast::confirm(format!("{} ({n})", t(T::EditRestored))), cx);
            });
        })
        .detach();
    }

    /// Vuelve a la vista previa (si hay cambios sin guardar, pregunta antes).
    pub(super) fn stop_editing(&mut self, id: u64, window: &mut Window, cx: &mut Context<Self>) {
        let Some(i) = self.tab_index(id) else {
            return;
        };
        if self.preview.tabs[i].dirty() {
            self.ask_unsaved(id, Then::StopEditing, cx);
            return;
        }
        self.remember_position(i, cx);
        self.preview.tabs[i].editor = None;
        // La vista previa muestra lo último guardado.
        self.start_load(id, window, cx);
        self.sync_web(window, cx);
        cx.notify();
    }

    // ── Guardar, deshacer, rehacer ──────────────────────────────────────────

    pub(super) fn save_editor(&mut self, id: u64, then: Option<Then>, window: &mut Window, cx: &mut Context<Self>) {
        let Some(i) = self.tab_index(id) else {
            return;
        };
        let tab = &mut self.preview.tabs[i];
        let Some(path) = tab.file().map(Path::to_path_buf) else {
            return;
        };
        let Some(ed) = tab.editor.as_mut() else {
            return;
        };
        if ed.saving {
            return;
        }
        let text = ed.state.read(cx).value().to_string();
        let format = ed.format;
        let stamp = ed.stamp;
        let base = ed.base.clone();
        // 0.7.0: formatear al guardar (no en el autoguardado: movería el texto mientras se escribe).
        let pretty = self.settings.editor.format_on_save && !ed.autosaving;
        ed.saving = true;
        cx.notify();
        cx.spawn_in(window, async move |this, cx| {
            let typed = text.clone();
            let saved = cx
                .background_executor()
                .spawn(async move {
                    let mut written = text;
                    let mut format_error = None;
                    if pretty {
                        match kuntur_preview::format::format(&path, &written) {
                            Ok(Some(f)) => written = f,
                            Ok(None) => {}
                            Err(e) => format_error = Some(e.to_string()),
                        }
                    }
                    let result = match kuntur_preview::edit::save(&path, &written, format, stamp) {
                        // Cambió la fecha pero no el contenido (lo tocó otro programa sin cambiarlo,
                        // o es lo mismo que ya se tenía): no hay nada que perder.
                        Err(SaveError::ChangedOnDisk)
                            if kuntur_preview::read_for_edit(&path).is_ok_and(|d| d.text == base) =>
                        {
                            kuntur_preview::edit::save(&path, &written, format, None)
                        }
                        other => other,
                    };
                    Saved {
                        typed,
                        written,
                        format_error,
                        result,
                    }
                })
                .await;
            let _ = this.update_in(cx, |w, window, cx| w.after_save(id, saved, then, window, cx));
        })
        .detach();
    }

    fn after_save(&mut self, id: u64, saved: Saved, then: Option<Then>, window: &mut Window, cx: &mut Context<Self>) {
        let Saved {
            typed,
            written: text,
            format_error,
            result,
        } = saved;
        let Some(i) = self.tab_index(id) else {
            return;
        };
        let Some(ed) = self.preview.tabs[i].editor.as_mut() else {
            return;
        };
        ed.saving = false;
        let auto = std::mem::take(&mut ed.autosaving);
        match result {
            Ok(stamp) => {
                if let Some(path) = self.preview.tabs[i].file().map(Path::to_path_buf) {
                    // 0.7.0: la copia de un archivo remoto se sube al servidor.
                    self.upload_if_remote(&path, cx);
                    super::versions::record_version(
                        path.clone(),
                        text.clone(),
                        kuntur_preview::history::Origin::Mine,
                        // El autoguardado no llena el historial: una versión cada 5 minutos.
                        if auto { Duration::from_secs(300) } else { Duration::ZERO },
                        cx,
                    );
                }
                let Some(ed) = self.preview.tabs[i].editor.as_mut() else {
                    return;
                };
                // Formateado: el editor muestra lo que se guardó, salvo que se haya seguido
                // escribiendo mientras tanto (se puede deshacer con Ctrl+Z).
                if text != typed && ed.state.read(cx).value().as_ref() == typed {
                    let formatted = text.clone();
                    ed.state.update(cx, |s, cx| s.replace_all(formatted, window, cx));
                }
                ed.dirty = ed.state.read(cx).value().as_ref() != text;
                ed.base = text;
                ed.conflict = false;
                ed.stamp = Some(stamp);
                let clean = !ed.dirty;
                if clean {
                    self.remove_backup(id, cx);
                }
                if let Some(e) = format_error {
                    self.show_toast(Toast::confirm(format!("{}: {e}", t(T::EditSavedNotFormatted))), cx);
                } else if !auto {
                    self.show_toast(Toast::confirm(t(T::EditSaved)), cx);
                }
                if clean && let Some(then) = then {
                    self.continue_after(id, then, window, cx);
                }
            }
            Err(SaveError::ChangedOnDisk) => {
                // Un agente lo cambió: no se pisa; la franja deja elegir.
                ed.conflict = true;
                self.preview.pending = None;
                self.show_toast(
                    Toast::confirm(format!("{}: {}", t(T::EditSaveFailed), SaveError::ChangedOnDisk)),
                    cx,
                );
            }
            Err(e) => {
                self.preview.pending = None;
                self.show_toast(Toast::confirm(format!("{}: {e}", t(T::EditSaveFailed))), cx);
            }
        }
        cx.notify();
    }

    /// Deshacer o rehacer en el editor (los botones de la barra; el teclado ya lo hace solo).
    fn editor_history(&mut self, id: u64, redo: bool, window: &mut Window, cx: &mut Context<Self>) {
        let Some(ed) = self.tab_index(id).and_then(|i| self.preview.tabs[i].editor.as_ref()) else {
            return;
        };
        let focus = ed.state.read(cx).focus_handle(cx);
        window.focus(&focus, cx);
        if redo {
            window.dispatch_action(Box::new(Redo), cx);
        } else {
            window.dispatch_action(Box::new(Undo), cx);
        }
    }

    // ── El archivo cambió en el disco ───────────────────────────────────────

    /// Se recargó el archivo de una pestaña con editor: si no hay cambios propios, el editor toma
    /// la versión del disco; si los hay, avisa del conflicto. `true` si la pestaña tiene editor.
    pub(super) fn editor_disk_changed(
        &mut self,
        id: u64,
        disk: Option<&str>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some(ed) = self.tab_index(id).and_then(|i| self.preview.tabs[i].editor.as_mut()) else {
            return false;
        };
        // Lo mismo que ya tiene (p. ej. lo que se acaba de guardar): nada que hacer.
        if ed.saving || disk.is_none_or(|d| d == ed.base) {
            return true;
        }
        if ed.dirty {
            ed.conflict = true;
            cx.notify();
        } else {
            self.reload_editor(id, window, cx);
        }
        true
    }

    /// Lee otra vez el archivo y lo pone en el editor (descarta lo no guardado).
    fn reload_editor(&mut self, id: u64, window: &mut Window, cx: &mut Context<Self>) {
        let Some(path) = self
            .tab_index(id)
            .and_then(|i| self.preview.tabs[i].file().map(Path::to_path_buf))
        else {
            return;
        };
        cx.spawn_in(window, async move |this, cx| {
            let result = cx
                .background_executor()
                .spawn(async move { kuntur_preview::read_for_edit(&path) })
                .await;
            let _ = this.update_in(cx, |w, window, cx| {
                let Some(ed) = w.tab_index(id).and_then(|i| w.preview.tabs[i].editor.as_mut()) else {
                    return;
                };
                match result {
                    Ok(doc) => {
                        let old = std::mem::take(&mut ed.base);
                        ed.state.update(cx, |s, cx| s.set_value(doc.text.clone(), window, cx));
                        ed.base.clone_from(&doc.text);
                        ed.format = doc.format;
                        ed.stamp = doc.stamp;
                        ed.dirty = false;
                        ed.conflict = false;
                        w.remove_backup(id, cx);
                        if old != doc.text {
                            w.note_disk_change(id, old, doc.text, cx);
                        }
                    }
                    Err(e) => w.show_toast(Toast::confirm(format!("{}: {e}", t(T::EditOpenFailed))), cx),
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// «Mantener la mía»: el próximo guardado escribe aunque el archivo haya cambiado en el disco.
    fn keep_mine(&mut self, id: u64, cx: &mut Context<Self>) {
        if let Some(ed) = self.tab_index(id).and_then(|i| self.preview.tabs[i].editor.as_mut()) {
            ed.conflict = false;
            ed.stamp = None;
            cx.notify();
        }
    }

    // ── Cambios sin guardar ─────────────────────────────────────────────────

    fn ask_unsaved(&mut self, id: u64, then: Then, cx: &mut Context<Self>) {
        if let Some(i) = self.tab_index(id) {
            self.preview.active = i;
        }
        self.preview.pending = Some(Pending { id, then });
        self.sync_web_visibility(cx);
        cx.notify();
    }

    /// Cerrar una pestaña (la × o el menú): con cambios sin guardar, pregunta.
    pub(super) fn request_close_tab(&mut self, i: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(tab) = self.preview.tabs.get(i) else {
            return;
        };
        if tab.dirty() {
            let id = tab.id;
            self.ask_unsaved(id, Then::CloseTab, cx);
        } else {
            self.close_tab(i, window, cx);
        }
    }

    /// Cerrar la vista previa entera: pregunta por cada pestaña con cambios, de a una.
    pub(super) fn request_close_all(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        match self.preview.tabs.iter().find(|t| t.dirty()).map(|t| t.id) {
            Some(id) => self.ask_unsaved(id, Then::CloseAll, cx),
            None => self.close_all_tabs(window, cx),
        }
    }

    /// La ventana se va a cerrar: `false` si hay que preguntar antes por archivos sin guardar.
    pub(in crate::workspace) fn preview_may_close_window(&mut self, cx: &mut Context<Self>) -> bool {
        match self.preview.tabs.iter().find(|t| t.dirty()).map(|t| t.id) {
            Some(id) => {
                self.ask_unsaved(id, Then::CloseWindow, cx);
                false
            }
            None => true,
        }
    }

    fn resolve_pending(&mut self, choice: Choice, window: &mut Window, cx: &mut Context<Self>) {
        let Some(Pending { id, then }) = self.preview.pending else {
            return;
        };
        match choice {
            Choice::Cancel => self.preview.pending = None,
            Choice::Save => self.save_editor(id, Some(then), window, cx),
            Choice::Discard => {
                self.remove_backup(id, cx);
                if let Some(i) = self.tab_index(id) {
                    self.preview.tabs[i].editor = None;
                }
                self.continue_after(id, then, window, cx);
            }
        }
        self.sync_web_visibility(cx);
        cx.notify();
    }

    /// Lo que se quería hacer, ya sin cambios pendientes en la pestaña `id`.
    fn continue_after(&mut self, id: u64, then: Then, window: &mut Window, cx: &mut Context<Self>) {
        self.preview.pending = None;
        match then {
            Then::CloseTab => {
                if let Some(i) = self.tab_index(id) {
                    self.close_tab(i, window, cx);
                }
            }
            Then::StopEditing => self.stop_editing(id, window, cx),
            Then::CloseAll => self.request_close_all(window, cx),
            Then::CloseWindow => {
                if self.preview_may_close_window(cx) {
                    self.request_quit(window, cx);
                }
            }
        }
    }

    // ── Teclado ─────────────────────────────────────────────────────────────

    /// Ctrl+S guarda y Ctrl+Shift+Z rehace con el editor enfocado (sin esto, Ctrl+Shift+Z
    /// reabriría la última pestaña cerrada); Esc cierra la pregunta de cambios sin guardar.
    pub(in crate::workspace) fn file_editor_key(
        &mut self,
        ev: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let ks = &ev.keystroke;
        let m = ks.modifiers;
        if self.preview.pending.is_some() && ks.key == "escape" && !m.modified() {
            self.resolve_pending(Choice::Cancel, window, cx);
            return true;
        }
        let Some(tab) = self.preview.active_tab() else {
            return false;
        };
        let Some(ed) = &tab.editor else {
            return false;
        };
        if !ed.state.read(cx).focus_handle(cx).is_focused(window) || !m.control || m.alt || m.platform {
            return false;
        }
        let id = tab.id;
        match (m.shift, ks.key.to_ascii_lowercase().as_str()) {
            (false, "s") => self.save_editor(id, None, window, cx),
            // Copiar un valor tapado: no, sin «Mostrar valores» antes.
            (false, "c" | "x") => return self.copy_blocked(id, cx),
            // 0.7.0: una imagen en un `.md` se guarda en `imagenes\` y se enlaza.
            (false, "v") => return self.paste_markdown_image(id, window, cx),
            // 0.6.0: las líneas elegidas van al editor de prompt (`@ruta#L10-24`).
            (true, "g") => self.ask_agent_about(id, window, cx),
            (true, "z") => self.editor_history(id, true, window, cx),
            _ => return false,
        }
        true
    }

    /// «Preguntar al agente»: `@ruta#Lx-y` de la selección (o de la línea del cursor) al editor de
    /// prompt de la sesión activa.
    pub(super) fn ask_agent_about(&mut self, id: u64, window: &mut Window, cx: &mut Context<Self>) {
        let Some(tab) = self.tab_index(id).map(|i| &self.preview.tabs[i]) else {
            return;
        };
        let (Some(path), Some(ed)) = (tab.file().map(Path::to_path_buf), tab.editor.as_ref()) else {
            return;
        };
        let s = ed.state.read(cx);
        let sel = s.selected_range();
        let text = s.text();
        let first = text.offset_to_position(sel.start).line + 1;
        // Una selección que termina al comienzo de una línea no la incluye.
        let end = text.offset_to_position(sel.end);
        let last = if sel.end > sel.start && end.character == 0 {
            end.line.max(first)
        } else {
            end.line + 1
        };
        let lines = if last > first {
            format!("#L{first}-{last}")
        } else {
            format!("#L{first}")
        };
        self.add_to_prompt(
            move |cwd| {
                let shown = cwd
                    .and_then(|c| path.strip_prefix(c).ok())
                    .map_or_else(|| path.display().to_string(), |r| r.display().to_string());
                let shown = if shown.contains(' ') {
                    format!("\"{shown}\"")
                } else {
                    shown
                };
                format!("@{shown}{lines}")
            },
            window,
            cx,
        );
    }

    /// Prueba de humo (`KUNTUR_SMOKE_PREVIEW_EDITOR`): la primera pestaña pasa al editor y se le
    /// escribe una línea, sin guardar.
    pub(super) fn smoke_editor(delay: Duration, window: &mut Window, cx: &mut Context<Self>) {
        cx.spawn_in(window, async move |this, cx| {
            cx.background_executor().timer(delay).await;
            let _ = this.update_in(cx, |w, window, cx| w.start_editing(0, window, cx));
            cx.background_executor().timer(Duration::from_millis(800)).await;
            let _ = this.update_in(cx, |w, window, cx| {
                if let Some(ed) = w.preview.tabs.first().and_then(|t| t.editor.as_ref()) {
                    ed.state.update(cx, |s, cx| {
                        s.insert("// Editado en Kuntur: comentario nuevo\n", window, cx);
                    });
                }
            });
        })
        .detach();
    }

    // ── Dibujo ──────────────────────────────────────────────────────────────

    /// Botón «Editar» de la barra de un archivo de texto.
    pub(super) fn render_edit_button(&self, i: usize, cx: &mut Context<Self>) -> Option<AnyElement> {
        let tab = self.preview.tabs.get(i)?;
        if !tab.editable() || tab.editor.is_some() {
            return None;
        }
        Some(
            icon_button("preview-edit", IconName::Pencil, &self.colors, t(T::EditStart))
                .on_click(cx.listener(move |this, _, window, cx| this.start_editing(i, window, cx)))
                .into_any_element(),
        )
    }

    /// Barra del editor: estado, formato, deshacer, rehacer, guardar y volver a la vista previa.
    pub(super) fn render_edit_controls(&self, tab: &PreviewTab, cx: &mut Context<Self>) -> Option<AnyElement> {
        let ed = tab.editor.as_ref()?;
        let c = self.colors.clone();
        let id = tab.id;
        let status = if ed.saving {
            "…".to_string()
        } else if ed.dirty {
            format!("● {}", t(T::EditUnsaved))
        } else {
            String::new()
        };
        let format = match ed.lang {
            Some(lang) => format!(
                "{lang} · {} · {}",
                ed.format.encoding.label(),
                ed.format.line_ending.label()
            ),
            None => format!("{} · {}", ed.format.encoding.label(), ed.format.line_ending.label()),
        };
        let (accent, hover) = (c.accent, c.hover);
        let save = div()
            .id("edit-save")
            .h(px(22.))
            .px(px(8.))
            .gap(px(4.))
            .flex()
            .items_center()
            .rounded(px(5.))
            .cursor_pointer()
            .when(ed.dirty, |d| d.bg(accent.opacity(0.85)).text_color(c.on_accent))
            .when(!ed.dirty, |d| d.text_color(c.muted).hover(move |s| s.bg(hover)))
            .tooltip(|window, cx| Tooltip::new(t(T::EditSave)).build(window, cx))
            .on_click(cx.listener(move |this, _, window, cx| this.save_editor(id, None, window, cx)))
            .child(Icon::new(IconName::Save).size(px(14.)))
            .child(t(T::EditSaveButton));
        Some(
            h_flex()
                .gap(px(4.))
                .items_center()
                .flex_shrink_0()
                .child(div().text_color(c.accent).child(status))
                .children(self.render_problem(tab, cx))
                .child(div().px(px(4.)).child(format))
                .child(
                    icon_button("edit-undo", IconName::Undo2, &c, t(T::EditUndo))
                        .on_click(cx.listener(move |this, _, window, cx| this.editor_history(id, false, window, cx))),
                )
                .child(
                    icon_button("edit-redo", IconName::Redo2, &c, t(T::EditRedo))
                        .on_click(cx.listener(move |this, _, window, cx| this.editor_history(id, true, window, cx))),
                )
                .child(save)
                .child(
                    icon_button("edit-ask", IconName::MessageSquarePlus, &c, t(T::EditAskAgent))
                        .on_click(cx.listener(move |this, _, window, cx| this.ask_agent_about(id, window, cx))),
                )
                .child(
                    icon_button("edit-done", IconName::Eye, &c, t(T::EditDone))
                        .on_click(cx.listener(move |this, _, window, cx| this.stop_editing(id, window, cx))),
                )
                .into_any_element(),
        )
    }

    /// Franja bajo la barra: la pregunta de cambios sin guardar o el conflicto con el disco.
    pub(super) fn render_edit_banner(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let c = self.colors.clone();
        let tab = self.preview.active_tab()?;
        let id = tab.id;
        let banner = |text: String| {
            h_flex()
                .w_full()
                .flex_shrink_0()
                .flex_wrap()
                .gap(px(6.))
                .px(px(10.))
                .py(px(6.))
                .items_center()
                .bg(c.accent.opacity(0.14))
                .border_b_1()
                .border_color(c.border)
                .text_size(px(12.))
                .text_color(c.text)
                .child(div().flex_1().min_w(px(120.)).child(text))
        };
        if self.preview.pending.is_some_and(|p| p.id == id) {
            let text = format!("«{}» {}", tab.label(), t(T::EditUnsavedAsk));
            return Some(
                banner(text)
                    .child(
                        small_button("pending-save", t(T::EditSaveButton), c.accent, &c).on_click(
                            cx.listener(|this, _, window, cx| this.resolve_pending(Choice::Save, window, cx)),
                        ),
                    )
                    .child(
                        small_button("pending-discard", t(T::EditDiscard), c.text, &c).on_click(
                            cx.listener(|this, _, window, cx| this.resolve_pending(Choice::Discard, window, cx)),
                        ),
                    )
                    .child(
                        small_button("pending-cancel", t(T::EditCancel), c.muted, &c).on_click(
                            cx.listener(|this, _, window, cx| this.resolve_pending(Choice::Cancel, window, cx)),
                        ),
                    )
                    .into_any_element(),
            );
        }
        let ed = tab.editor.as_ref()?;
        if !ed.conflict {
            return None;
        }
        Some(
            banner(t(T::EditConflict).to_string())
                .child(
                    small_button("conflict-compare", t(T::MergeCompare), c.accent, &c)
                        .on_click(cx.listener(move |this, _, _, cx| this.open_merge(id, cx))),
                )
                .child(
                    small_button("conflict-disk", t(T::EditReloadDisk), c.text, &c)
                        .on_click(cx.listener(move |this, _, window, cx| this.reload_editor(id, window, cx))),
                )
                .child(
                    small_button("conflict-mine", t(T::EditKeepMine), c.accent, &c)
                        .on_click(cx.listener(move |this, _, _, cx| this.keep_mine(id, cx))),
                )
                .into_any_element(),
        )
    }

    /// El editor, con la fuente y el tamaño de la terminal.
    pub(super) fn render_editor_body(&self, ed: &TabEditor) -> AnyElement {
        let size = px((self.settings.font_size - 1.0).max(9.0));
        div()
            .size_full()
            .child(
                Editor::new(&ed.state)
                    .font_family(self.mono_font.clone())
                    .text_size(size)
                    .text_color(self.colors.text)
                    .bg(self.colors.terminal)
                    .h_full()
                    .bordered(false),
            )
            .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    // Sin `super::*`: GPUI exporta su propio atributo `test`, que taparía el de Rust.
    use super::{Lang, TokenKind, absolute_runs, cover, uses_hard_tabs};
    use kuntur_preview::Syntax;

    #[test]
    fn fragmentos_con_posicion_absoluta() {
        let lines = ["let a = 1;", "// fin"];
        let runs = absolute_runs(&Lang::Builtin(Syntax::Rust).highlight_lines(&lines), &lines);
        assert!(runs.iter().any(|(r, k)| *k == TokenKind::Keyword && *r == (0..3)));
        // El comentario de la segunda línea empieza después del salto (byte 11).
        assert!(runs.iter().any(|(r, k)| *k == TokenKind::Comment && r.start == 11));
    }

    #[test]
    fn el_rango_queda_cubierto_sin_huecos() {
        let runs = vec![(2..4, TokenKind::Keyword), (6..9, TokenKind::String)];
        let out = cover(&runs, &(0..10));
        assert_eq!(
            out,
            vec![
                (0..2, None),
                (2..4, Some(TokenKind::Keyword)),
                (4..6, None),
                (6..9, Some(TokenKind::String)),
                (9..10, None),
            ]
        );
        // Un rango que corta fragmentos por la mitad.
        assert_eq!(
            cover(&runs, &(3..7)),
            vec![
                (3..4, Some(TokenKind::Keyword)),
                (4..6, None),
                (6..7, Some(TokenKind::String))
            ]
        );
        assert_eq!(cover(&[], &(5..8)), vec![(5..8, None)]);
    }

    #[test]
    fn detecta_indentacion_con_tabuladores() {
        assert!(uses_hard_tabs("a\n\tb\n\tc\n  d"));
        assert!(!uses_hard_tabs("a\n    b\n  c"));
        assert!(!uses_hard_tabs(""));
    }
}

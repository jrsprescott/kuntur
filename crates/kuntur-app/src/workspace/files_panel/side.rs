//! El panel "Archivos" a la derecha: un riel fino de íconos que lo abre y lo cierra, su ancho, y lo que
//! cada pestaña recuerda (si lo tenía abierto, carpetas desplegadas, selección y desplazamiento).
//!
//! También pide las marcas de git del árbol, siempre en segundo plano y solo con el panel abierto.

use std::time::{Duration, Instant};

use super::*;
use crate::git_marks::{FileMarks, Mark};
use crate::workspace::rail_view::rail_button;
use crate::workspace::sash;

/// Ancho del riel de íconos (px).
const RAIL: f32 = 40.0;
/// Ancho del panel si nunca se ajustó, y sus límites (px).
const WIDTH: f32 = 280.0;
const WIDTH_MIN: f32 = 200.0;
const WIDTH_MAX: f32 = 560.0;
/// Parte de la ventana que el panel ocupa como mucho: la terminal no queda aplastada.
const MAX_SHARE: f32 = 0.45;
/// Entre dos lecturas de git: la mínima tras un cambio, y la periódica con la ventana al frente.
const MARKS_MIN: Duration = Duration::from_secs(3);
const MARKS_EVERY: Duration = Duration::from_secs(15);
const MARKS_TIMEOUT: Duration = Duration::from_secs(3);

/// Valor que viaja mientras se arrastra el borde del panel.
#[derive(Clone, Copy, Debug)]
pub(in crate::workspace) struct FilesDrag;

impl Render for FilesDrag {
    fn render(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        Empty
    }
}

/// Árbol de una pestaña que no se está mostrando.
pub(super) struct SavedTree {
    remote: bool,
    dir: Option<String>,
    follow: Option<String>,
    tree: Tree,
    selected: Option<String>,
    scroll: UniformListScrollHandle,
    marks: Option<Arc<FileMarks>>,
}

/// Lo que se recuerda de cada pestaña.
#[derive(Default)]
pub(super) struct TabMemory {
    open: HashSet<u64>,
    /// Muestran solo los archivos cambiados.
    changes: HashSet<u64>,
    trees: HashMap<u64, SavedTree>,
}

/// Marcas de git del árbol que se ve.
#[derive(Default)]
pub(super) struct MarksState {
    pub(super) marks: Option<Arc<FileMarks>>,
    task: Option<Task<()>>,
    asked: Option<Instant>,
    /// Último comando de la terminal que se vio: al terminar otro, se vuelve a leer.
    last_block: Option<i64>,
    /// Algo cambió desde la última lectura.
    pub(super) stale: bool,
}

/// ¿Toca leer git? Tras un cambio, enseguida; si no, cada `every` (`None` = con la ventana atrás).
fn marks_due(since: Option<Duration>, stale: bool, every: Option<Duration>) -> bool {
    since.is_none_or(|d| (stale && d >= MARKS_MIN) || every.is_some_and(|e| d >= e))
}

/// Ancho guardado dentro de los límites.
fn files_width(saved: Option<f32>) -> f32 {
    saved
        .filter(|w| w.is_finite())
        .map_or(WIDTH, |w| w.clamp(WIDTH_MIN, WIDTH_MAX))
}

/// Ancho según el mouse; `right` = borde derecho de la ventana.
pub(in crate::workspace) fn files_width_for_pointer(right: f32, pointer_x: f32) -> f32 {
    files_width(Some(right - RAIL - pointer_x))
}

impl Workspace {
    /// ¿La pestaña activa tiene abierto el panel?
    pub(in crate::workspace) fn files_open(&self) -> bool {
        self.sessions
            .active_id()
            .is_some_and(|id| self.files.memory.open.contains(&id))
    }

    /// ¿Se muestran solo los archivos cambiados?
    pub(super) fn files_only_changes(&self) -> bool {
        self.sessions
            .active_id()
            .is_some_and(|id| self.files.memory.changes.contains(&id))
    }

    /// Abre el panel en la pestaña activa (o lo cierra si ya mostraba eso mismo).
    fn toggle_files_as(&mut self, only_changes: bool, window: &mut Window, cx: &mut Context<Self>) {
        let Some(id) = self.sessions.active_id() else {
            return;
        };
        // Uso, auditoría y bases de datos ocupan toda la ventana: se vuelve a la terminal con el panel abierto.
        let hidden = self.view_open();
        if hidden {
            self.activate(id, window, cx);
        }
        let steps = self.steps_shown(cx);
        self.show_steps(false, cx);
        if self.files_open() && self.files_only_changes() == only_changes && !hidden && !steps {
            self.files.memory.open.remove(&id);
            // El árbol deja de dibujarse: el teclado vuelve a la terminal.
            let focused = self.files.focus.is_focused(window);
            self.files_reset_transient();
            if focused {
                self.focus_active(window, cx);
            }
        } else {
            self.files.memory.open.insert(id);
            if only_changes {
                self.files.memory.changes.insert(id);
            } else {
                self.files.memory.changes.remove(&id);
            }
            self.files.git.stale = true;
            self.sync_files(true, cx);
        }
        cx.notify();
    }

    /// Abre el panel en los archivos cambiados (si ya se ven, no lo cierra).
    pub(in crate::workspace) fn show_changes(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !(self.files_open() && self.files_only_changes()) {
            self.toggle_files_as(true, window, cx);
        }
    }

    /// Los archivos cambiaron por algo que no es un comando de la terminal.
    pub(in crate::workspace) fn files_marks_stale(&mut self) {
        self.files.git.stale = true;
    }

    /// Ctrl+Shift+E y el ícono del riel.
    pub(in crate::workspace) fn toggle_files(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.toggle_files_as(false, window, cx);
    }

    /// Prueba de humo: el panel abierto en la pestaña activa.
    pub(in crate::workspace) fn smoke_open_files(&mut self) {
        if let Some(id) = self.sessions.active_id() {
            self.files.memory.open.insert(id);
            if std::env::var_os("KUNTUR_SMOKE_CHANGES").is_some() {
                self.files.memory.changes.insert(id);
            }
        }
    }

    /// La pestaña se cerró: se olvida su árbol.
    pub(in crate::workspace) fn files_forget(&mut self, id: u64) {
        self.files.memory.open.remove(&id);
        self.files.memory.changes.remove(&id);
        self.files.memory.trees.remove(&id);
        if self.files.session == Some(id) {
            self.files.session = None;
            self.files_reset_transient();
        }
    }

    /// Cierra lo que solo vale mientras el árbol se ve (menú, campo de nombre, confirmación, vistazo).
    fn files_reset_transient(&mut self) {
        self.files.menu = None;
        self.files.edit = None;
        self.files.confirm_delete = None;
        self.files.task = None;
        self.files.git.task = None;
        self.files.quicklook.close();
    }

    /// Guarda el árbol de la pestaña que se deja de ver.
    pub(super) fn files_leave(&mut self) {
        let Some(id) = self.files.session.take() else {
            return;
        };
        self.files_reset_transient();
        let style = self.files.tree.style();
        let saved = SavedTree {
            remote: self.files.remote,
            dir: self.files.dir.take(),
            follow: self.files.follow.take(),
            tree: std::mem::replace(&mut self.files.tree, Tree::new(style)),
            selected: self.files.selected.take(),
            scroll: std::mem::replace(&mut self.files.scroll, UniformListScrollHandle::new()),
            marks: self.files.git.marks.take(),
        };
        // Una pestaña ya cerrada no se guarda.
        if self.sessions.get(id).is_some() {
            self.files.memory.trees.insert(id, saved);
        }
    }

    /// Muestra el árbol de la pestaña `id`: el que tenía o uno nuevo (nunca mezclar local con remoto).
    pub(super) fn files_enter(&mut self, id: u64, remote: bool) {
        self.files.session = Some(id);
        self.files.remote = remote;
        self.files.fs = (!remote).then(|| Arc::new(LocalFs) as Arc<dyn FileSystem>);
        self.files.fs_error = None;
        self.files.git = MarksState::default();
        let saved = self.files.memory.trees.remove(&id).filter(|s| s.remote == remote);
        if let Some(s) = saved {
            self.files.dir = s.dir;
            self.files.follow = s.follow;
            self.files.tree = s.tree;
            self.files.selected = s.selected;
            self.files.scroll = s.scroll;
            self.files.git.marks = s.marks;
        } else {
            self.files.dir = None;
            self.files.follow = None;
            self.files.tree = Tree::new(if remote { PathStyle::Posix } else { PathStyle::Native });
            self.files.selected = None;
            self.files.scroll = UniformListScrollHandle::new();
        }
    }

    /// Filas del árbol o, con "solo cambios", los archivos cambiados de la carpeta.
    pub(in crate::workspace) fn file_tree_rows(&self) -> Vec<TreeRow> {
        if !self.files_only_changes() {
            return self.files.tree.rows();
        }
        let Some(marks) = &self.files.git.marks else {
            return Vec::new();
        };
        marks
            .iter()
            .map(|(path, _)| TreeRow {
                entry: FileEntry {
                    name: std::path::Path::new(path)
                        .file_name()
                        .map_or_else(|| path.clone(), |n| n.to_string_lossy().into_owned()),
                    path: path.clone(),
                    is_dir: false,
                    size: 0,
                    modified: None,
                },
                depth: 0,
                expanded: false,
                loading: false,
                error: None,
            })
            .collect()
    }

    /// Pide las marcas de git si toca (solo local y con el panel abierto; ver [`marks_due`]).
    pub(super) fn sync_marks(&mut self, cx: &mut Context<Self>) {
        let (Some(id), Some(dir), false) = (self.files.session, self.files.dir.clone(), self.files.remote) else {
            self.files.git.marks = None;
            return;
        };
        let block = self
            .sessions
            .get(id)
            .and_then(|e| e.value.view.read(cx).last_block_start());
        if block != self.files.git.last_block {
            self.files.git.last_block = block;
            self.files.git.stale = true;
        }
        let since = self.files.git.asked.map(|t| t.elapsed());
        let every = self.window_active.then_some(MARKS_EVERY);
        if self.files.git.task.is_some() || !marks_due(since, self.files.git.stale, every) {
            return;
        }
        self.files.git.asked = Some(Instant::now());
        self.files.git.stale = false;
        self.files.git.task = Some(cx.spawn(async move |this, cx| {
            let path = PathBuf::from(&dir);
            let marks = cx
                .background_executor()
                .spawn(async move { crate::git_marks::read(&path, MARKS_TIMEOUT) })
                .await
                .map(Arc::new);
            let _ = this.update(cx, |w, cx| {
                w.files.git.task = None;
                // Mientras se leía, el árbol pasó a otra carpeta: se lee esa.
                if w.files.dir.as_deref() != Some(dir.as_str()) {
                    w.files.git.stale = true;
                    return;
                }
                if w.files.git.marks != marks {
                    w.files.git.marks = marks;
                    cx.notify();
                }
            });
        }));
    }

    /// Color de una marca: por confirmar en ámbar, nuevo en verde, quitado o en conflicto en rojo.
    fn mark_color(&self, mark: Mark) -> Hsla {
        match mark {
            Mark::Modified => self.colors.warn,
            Mark::Added | Mark::Untracked | Mark::Renamed => self.colors.ok,
            Mark::Deleted | Mark::Conflict => self.colors.error,
        }
    }

    /// Marca de git de una fila (letra, o punto en las carpetas) y su texto de ayuda.
    pub(super) fn row_mark(&self, entry: &FileEntry) -> Option<(Div, &'static str)> {
        let marks = self.files.git.marks.as_ref()?;
        if entry.is_dir {
            let dot = div()
                .size(px(6.))
                .mr(px(3.))
                .flex_shrink_0()
                .rounded_full()
                .bg(self.colors.warn);
            return marks.dir_changed(&entry.path).then(|| (dot, t(T::MarkInside)));
        }
        let mark = marks.of(&entry.path)?;
        let letter = div()
            .w(px(12.))
            .flex_shrink_0()
            .text_center()
            .text_size(px(11.))
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(self.mark_color(mark))
            .child(mark.letter());
        Some((letter, t(mark.label())))
    }

    /// Carpeta de un archivo cambiado, relativa a la raíz del árbol (en la lista "solo cambios").
    pub(super) fn change_folder(&self, entry: &FileEntry) -> Option<String> {
        let root = self.files.dir.as_deref()?;
        let parent = std::path::Path::new(&entry.path).parent()?;
        let relative = parent.strip_prefix(root).ok()?.to_string_lossy().into_owned();
        (!relative.is_empty()).then_some(relative)
    }

    /// Cantidad de archivos cambiados en la carpeta del árbol.
    pub(super) fn changes_count(&self) -> usize {
        self.files.git.marks.as_ref().map_or(0, |m| m.len())
    }

    /// Panel y riel de la derecha; nada con las vistas que usan todo el ancho.
    pub(in crate::workspace) fn render_files_side(
        &self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        if self.view_open() {
            return None;
        }
        let c = &self.colors;
        let open = self.files_open() && self.files.session == self.sessions.active_id();
        let panel = open.then(|| {
            let most = (f32::from(window.viewport_size().width) * MAX_SHARE).max(WIDTH_MIN);
            let width = files_width(self.settings.files_width).min(most);
            h_flex()
                .h_full()
                .flex_shrink_0()
                .child(sash::vertical_sash(
                    "files-sash",
                    FilesDrag,
                    sash::SashColors {
                        background: c.surface,
                        line: c.border,
                        accent: c.accent,
                    },
                ))
                .child(
                    v_flex()
                        .h_full()
                        .w(px(width - sash::HIT_WIDTH))
                        .bg(c.surface)
                        .children(self.render_side_tabs(cx))
                        .child(if self.steps_shown(cx) {
                            self.render_steps(cx)
                        } else {
                            self.render_files_view(cx)
                        }),
                )
        });
        Some(
            h_flex()
                .h_full()
                .flex_shrink_0()
                .children(panel)
                .child(self.render_files_rail(open, cx))
                .into_any_element(),
        )
    }

    /// "Archivos", "Cambios" y "Pasos N", en un repositorio local.
    fn render_side_tabs(&self, cx: &mut Context<Self>) -> Option<Div> {
        let count = self.steps_count(cx)?;
        let c = &self.colors;
        let steps = self.steps_shown(cx);
        let changes = !steps && self.files_only_changes();
        let (selected, text) = (c.selected, c.text);
        let tab = |id: &'static str, label: String, on: bool| {
            div()
                .id(id)
                .px(px(10.))
                .h(px(24.))
                .flex()
                .items_center()
                .rounded(px(6.))
                .text_size(px(12.))
                .text_color(if on { c.text } else { c.muted })
                .cursor_pointer()
                .when(on, |d| d.bg(selected).font_weight(FontWeight::MEDIUM))
                .when(!on, |d| d.hover(move |s| s.text_color(text)))
                .child(label)
        };
        let title = if count == 0 {
            t(T::StepsTitle).to_string()
        } else {
            format!("{} {count}", t(T::StepsTitle))
        };
        Some(
            h_flex()
                .flex_shrink_0()
                .h(px(40.))
                .px(px(8.))
                .gap(px(2.))
                .items_center()
                .child(
                    tab("side-files", t(T::FilesTitle).into(), !steps && !changes).when(steps || changes, |d| {
                        d.on_click(cx.listener(|this, _, window, cx| this.toggle_files_as(false, window, cx)))
                    }),
                )
                .child(
                    tab("side-changes", t(T::FilesChanges).into(), changes).when(!changes, |d| {
                        d.on_click(cx.listener(|this, _, window, cx| this.toggle_files_as(true, window, cx)))
                    }),
                )
                .child(
                    tab("side-steps", title, steps).on_click(cx.listener(|this, _, _, cx| this.show_steps(true, cx))),
                ),
        )
    }

    /// Riel de íconos: el árbol y, en un repositorio, solo lo cambiado.
    fn render_files_rail(&self, open: bool, cx: &mut Context<Self>) -> Div {
        let c = &self.colors;
        let changes = open && self.files_only_changes();
        let tree = open && !changes;
        let git = self
            .sessions
            .active()
            .filter(|e| e.value.remote.is_none())
            .and_then(|_| self.active_cwd(cx))
            .and_then(|dir| self.git_of(&dir.to_string_lossy()));
        let folder = if tree { IconName::FolderOpen } else { IconName::Folder };
        v_flex()
            .h_full()
            .w(px(RAIL))
            .flex_shrink_0()
            .items_center()
            .pt(px(crate::motion::CARD_GAP))
            .gap(px(4.))
            .bg(c.surface)
            .child(
                rail_button(c, "rail-files", folder, t(T::SideFilesTip), tree)
                    .on_click(cx.listener(|this, _, window, cx| this.toggle_files(window, cx))),
            )
            .children(git.map(|git| {
                rail_button(c, "rail-changes", IconName::GitCompare, t(T::FilesChangesTip), changes)
                    .when(git.dirty(), |this| {
                        this.child(
                            div()
                                .absolute()
                                .top(px(5.))
                                .right(px(5.))
                                .size(px(6.))
                                .rounded_full()
                                .bg(c.warn),
                        )
                    })
                    .on_click(cx.listener(|this, _, window, cx| this.toggle_files_as(true, window, cx)))
            }))
    }
}

#[cfg(test)]
mod tests {
    // Sin `super::*`: GPUI exporta su propio atributo `test`, que taparía el de Rust.
    use super::{
        Duration, MARKS_EVERY, RAIL, WIDTH, WIDTH_MAX, WIDTH_MIN, files_width, files_width_for_pointer, marks_due,
    };

    #[test]
    fn el_ancho_respeta_los_limites() {
        assert_eq!(files_width(None), WIDTH);
        assert_eq!(files_width(Some(f32::NAN)), WIDTH);
        assert_eq!(files_width(Some(10.0)), WIDTH_MIN);
        assert_eq!(files_width(Some(9_000.0)), WIDTH_MAX);
    }

    #[test]
    fn el_ancho_sigue_al_mouse_desde_la_derecha() {
        assert_eq!(files_width_for_pointer(1_000.0, 1_000.0 - RAIL - 300.0), 300.0);
        assert_eq!(files_width_for_pointer(1_000.0, 990.0), WIDTH_MIN);
    }

    #[test]
    fn git_se_lee_tras_un_cambio_o_cada_tanto() {
        let s = Duration::from_secs;
        assert!(marks_due(None, false, None), "la primera vez, siempre");
        assert!(!marks_due(Some(s(1)), true, Some(MARKS_EVERY)), "recién leído");
        assert!(marks_due(Some(s(4)), true, None));
        assert!(!marks_due(Some(s(4)), false, Some(MARKS_EVERY)));
        assert!(marks_due(Some(s(20)), false, Some(MARKS_EVERY)));
        assert!(
            !marks_due(Some(s(20)), false, None),
            "en segundo plano, solo si algo cambió"
        );
    }
}

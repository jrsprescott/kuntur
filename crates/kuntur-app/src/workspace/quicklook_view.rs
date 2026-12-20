//! Vistazo rápido (como Quick Look de macOS): Espacio sobre un archivo del árbol de Archivos abre
//! una tarjeta flotante sobre la ventana (con el fondo atenuado) con su contenido: texto con números
//! de línea o la imagen, como la vista previa (`preview_view.rs`, de donde sale la lectura).
//!
//! Encabezado: ícono de color del archivo (`crate::file_icons`), nombre, tamaño y fecha, y los
//! botones "Abrir en el editor" (su programa), "Pegar ruta" (entre comillas, en la terminal activa)
//! y cerrar. Mientras está abierto, ↑/↓ cambian el archivo elegido del árbol y el vistazo lo sigue;
//! Espacio o Esc lo cierran, Enter abre el archivo. Solo archivos locales (como Enter → vista previa).

use std::path::{Path, PathBuf};
use std::sync::Arc;

use kuntur_agents::ShellFlavor;
use kuntur_files::{FileEntry, format_modified, format_size};
use kuntur_preview::Content;

use super::*;
use crate::i18n::{self, Lang, T, t, tr};

const CARD_W: f32 = 760.0;
const CARD_H: f32 = 540.0;
/// Espacio para los ids de la lista de texto, aparte de los de las pestañas de la vista previa.
const TEXT_ID_BASE: u64 = 1 << 48;

/// La ruta lista para pegar en el shell, **siempre** entre comillas (aunque no tenga espacios),
/// seguida de un espacio para seguir escribiendo.
pub(super) fn quoted_path(path: &str, shell: ShellFlavor) -> String {
    match shell {
        // Entre comillas simples PowerShell no expande nada; la comilla simple se duplica.
        ShellFlavor::PowerShell => format!("'{}' ", path.replace('\'', "''")),
        // En Windows un nombre no puede llevar `"`: se quita por si acaso.
        ShellFlavor::Cmd => format!("\"{}\" ", path.replace('"', "")),
        ShellFlavor::Posix => format!("'{}' ", path.replace('\'', r"'\''")),
    }
}

/// "2,1 KB · modificado 10:30" (lo que haya).
fn meta_line(size: Option<&str>, modified: Option<&str>, lang: Lang) -> String {
    let modified = modified.map(|m| format!("{} {m}", tr(lang, T::QuickLookModified)));
    [size.map(str::to_owned), modified]
        .into_iter()
        .flatten()
        .collect::<Vec<_>>()
        .join(" · ")
}

/// Qué muestra el cuerpo de la tarjeta.
enum LookBody {
    /// Una carpeta (al pasar por ella con ↑/↓).
    Folder,
    Loading,
    Error(String),
    Ready {
        content: Content,
        lines: preview_view::TextLines,
        image: Option<Arc<Image>>,
    },
}

struct Look {
    entry: FileEntry,
    body: LookBody,
    /// Lectura a la que corresponde (las de un archivo anterior se descartan).
    generation: u64,
}

/// Estado del vistazo rápido (vive en `FilesState`).
#[derive(Default)]
pub(super) struct QuickLookState {
    current: Option<Look>,
    generation: u64,
}

impl QuickLookState {
    pub(super) fn is_open(&self) -> bool {
        self.current.is_some()
    }

    pub(super) fn close(&mut self) {
        self.current = None;
    }
}

impl Workspace {
    // ── Estado ──────────────────────────────────────────────────────────────

    /// Abre (o cambia) el vistazo para `entry`: una carpeta solo se nombra; un archivo se lee en
    /// segundo plano.
    pub(super) fn open_quicklook(&mut self, entry: FileEntry, window: &mut Window, cx: &mut Context<Self>) {
        let ql = &mut self.files.quicklook;
        if ql.current.as_ref().is_some_and(|l| l.entry.path == entry.path) {
            return;
        }
        ql.generation += 1;
        let generation = ql.generation;
        let body = if entry.is_dir {
            LookBody::Folder
        } else {
            LookBody::Loading
        };
        let path = PathBuf::from(&entry.path);
        let is_dir = entry.is_dir;
        ql.current = Some(Look {
            entry,
            body,
            generation,
        });
        cx.notify();
        if is_dir {
            return;
        }
        let temp_dir = std::env::temp_dir().join("kuntur-preview").join("vistazo");
        cx.spawn_in(window, async move |this, cx| {
            let result = cx
                .background_executor()
                .spawn(async move { preview_view::load_file(&path, None, &temp_dir) })
                .await;
            let _ = this.update_in(cx, |w, _window, cx| w.apply_quicklook(generation, result, cx));
        })
        .detach();
    }

    fn apply_quicklook(
        &mut self,
        generation: u64,
        result: Result<preview_view::LoadResult, String>,
        cx: &mut Context<Self>,
    ) {
        let Some(look) = self
            .files
            .quicklook
            .current
            .as_mut()
            .filter(|l| l.generation == generation)
        else {
            return;
        };
        look.body = match result {
            Ok(r) => {
                let lines = preview_view::TextLines::new(r.lines, r.spans, r.masked);
                LookBody::Ready {
                    image: r
                        .image
                        .map(|(format, bytes)| Arc::new(Image::from_bytes(format, bytes))),
                    content: r.content,
                    lines,
                }
            }
            Err(e) => LookBody::Error(e),
        };
        cx.notify();
    }

    pub(super) fn close_quicklook(&mut self, cx: &mut Context<Self>) {
        if self.files.quicklook.is_open() {
            self.files.quicklook.close();
            cx.notify();
        }
    }

    /// El vistazo sigue al elegido del árbol (después de ↑/↓).
    fn quicklook_follow(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(path) = self.files.selected.clone() else {
            return;
        };
        let entry = self
            .files
            .tree
            .rows()
            .into_iter()
            .find(|r| r.entry.path == path)
            .map(|r| r.entry);
        if let Some(entry) = entry {
            self.open_quicklook(entry, window, cx);
        }
    }

    /// Teclas con el vistazo abierto (el árbol sigue enfocado). Las demás no hacen nada, salvo los
    /// atajos con Ctrl, que lo cierran y siguen su curso.
    pub(super) fn on_quicklook_key(&mut self, ev: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let ks = &ev.keystroke;
        let m = ks.modifiers;
        if m.control || m.platform {
            self.close_quicklook(cx);
            return false;
        }
        match ks.key.to_ascii_lowercase().as_str() {
            "space" | "escape" => self.close_quicklook(cx),
            "up" | "down" if !m.modified() => {
                self.step_files_selection(ks.key.eq_ignore_ascii_case("down"));
                self.quicklook_follow(window, cx);
            }
            "enter" => self.quicklook_open_editor(cx),
            _ => {}
        }
        cx.notify();
        true
    }

    /// "Abrir en el editor": el archivo con su programa (el mismo de doble clic en el árbol).
    fn quicklook_open_editor(&mut self, cx: &mut Context<Self>) {
        let Some(look) = self.files.quicklook.current.as_ref().filter(|l| !l.entry.is_dir) else {
            return;
        };
        cx.open_with_system(Path::new(&look.entry.path));
        self.close_quicklook(cx);
    }

    /// "Pegar ruta": la escribe entre comillas (sin Enter) en la terminal de la sesión activa.
    fn quicklook_paste_path(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(path) = self.files.quicklook.current.as_ref().map(|l| l.entry.path.clone()) else {
            return;
        };
        let Some(e) = self.sessions.active() else {
            return;
        };
        let shell = if e.value.remote.is_some() {
            ShellFlavor::Posix
        } else {
            ShellFlavor::from_program(e.value.shell.as_deref())
        };
        e.value
            .view
            .read(cx)
            .paste_text(quoted_path(&path, shell), Duration::ZERO);
        self.close_quicklook(cx);
        self.focus_active(window, cx);
        self.files.notice = Some(t(T::QuickLookPasted).to_string());
        cx.notify();
    }

    /// Prueba de humo: `KUNTUR_SMOKE_QUICKLOOK=<nombre>` (o `1`: el primer archivo) abre el vistazo
    /// en el árbol local a los `KUNTUR_SMOKE_QUICKLOOK_MS` (por defecto 3 s, tras leer la carpeta).
    pub(super) fn smoke_quicklook(window: &mut Window, cx: &mut Context<Self>) {
        let Ok(name) = std::env::var("KUNTUR_SMOKE_QUICKLOOK") else {
            return;
        };
        let delay = Duration::from_millis(
            std::env::var("KUNTUR_SMOKE_QUICKLOOK_MS")
                .ok()
                .and_then(|v| v.parse().ok())
                .unwrap_or(3_000),
        );
        cx.spawn_in(window, async move |this, cx| {
            cx.background_executor().timer(delay).await;
            let _ = this.update_in(cx, |w, window, cx| {
                let rows = w.files.tree.rows();
                // Con un nombre, solo ese archivo (si el árbol aún no está en la carpeta de prueba,
                // no se muestra otro cualquiera); con `1`, el primero.
                let pick = if name == "1" {
                    rows.iter().find(|r| !r.entry.is_dir)
                } else {
                    rows.iter()
                        .find(|r| !r.entry.is_dir && r.entry.name.eq_ignore_ascii_case(&name))
                };
                if let Some(row) = pick {
                    w.files.selected = Some(row.entry.path.clone());
                    window.focus(&w.files.focus, cx);
                    w.open_quicklook(row.entry.clone(), window, cx);
                }
            });
        })
        .detach();
    }

    // ── Dibujo ──────────────────────────────────────────────────────────────

    pub(super) fn render_quicklook(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let look = self.files.quicklook.current.as_ref()?;
        let c = &self.colors;
        let card = v_flex()
            .id("quicklook")
            .w(px(CARD_W))
            .h(px(CARD_H))
            .max_w(relative(0.9))
            .max_h(relative(0.86))
            .bg(c.popover)
            .border_1()
            .border_color(c.border)
            .rounded(px(14.))
            .shadow(crate::motion::popover_shadow(c.light))
            .overflow_hidden()
            .occlude()
            .font_family(self.ui_font.clone())
            .text_size(px(13.))
            .text_color(c.text)
            // Un clic en la tarjeta no la cierra y deja el teclado en el árbol (↑/↓, Espacio).
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, window, cx| {
                    cx.stop_propagation();
                    window.focus(&this.files.focus, cx);
                }),
            )
            .child(self.render_quicklook_header(look, cx))
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .bg(c.terminal)
                    .py(px(8.))
                    .child(self.render_quicklook_body(look)),
            );
        Some(
            deferred(
                div()
                    .id("quicklook-backdrop")
                    .absolute()
                    .top_0()
                    .left_0()
                    .right_0()
                    .bottom_0()
                    .flex()
                    .items_center()
                    .justify_center()
                    .bg(gpui_kit::black().opacity(if c.light { 0.18 } else { 0.35 }))
                    .occlude()
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|this, _, _, cx| this.close_quicklook(cx)),
                    )
                    .child(crate::motion::appear(card, "quicklook-appear")),
            )
            .with_priority(1)
            .into_any_element(),
        )
    }

    fn render_quicklook_header(&self, look: &Look, cx: &mut Context<Self>) -> AnyElement {
        let c = &self.colors;
        let hover = c.hover;
        let entry = &look.entry;
        let kind = if entry.is_dir {
            crate::file_icons::Entry::Dir
        } else {
            crate::file_icons::Entry::File
        };
        let style = crate::file_icons::file_style(&entry.name, kind);
        let icon_color: Hsla = match style.color {
            Some(hex) => rgb(crate::file_icons::for_theme(hex, self.theme.is_light())).into(),
            None if entry.is_dir => c.accent,
            None => c.muted,
        };
        let size = (!entry.is_dir).then(|| format_size(entry.size));
        let modified = entry
            .modified
            .map(|m| format_modified(m, now_secs_i64(), &jiff::tz::TimeZone::system()))
            .filter(|m| !m.is_empty());
        let meta = meta_line(size.as_deref(), modified.as_deref(), i18n::current());
        let button = |id: &'static str, label: &'static str, tip: &'static str| {
            div()
                .id(id)
                .flex_shrink_0()
                .h(px(28.))
                .px(px(12.))
                .flex()
                .items_center()
                .rounded(px(7.))
                .bg(c.surface_2)
                .border_1()
                .border_color(c.border)
                .text_size(px(12.5))
                .cursor_pointer()
                .hover(move |s| s.bg(hover))
                .tooltip(move |window, cx| Tooltip::new(tip).build(window, cx))
                .child(label)
        };
        let is_file = !entry.is_dir;
        h_flex()
            .h(px(46.))
            .flex_shrink_0()
            .pl(px(16.))
            .pr(px(10.))
            .gap(px(10.))
            .items_center()
            .border_b_1()
            .border_color(c.border)
            .child(
                Icon::new(style.icon)
                    .size(px(16.))
                    .flex_shrink_0()
                    .text_color(icon_color),
            )
            .child(
                h_flex()
                    .flex_1()
                    .min_w_0()
                    .gap(px(6.))
                    .items_center()
                    .whitespace_nowrap()
                    .overflow_hidden()
                    .child(
                        div()
                            .min_w_0()
                            .overflow_hidden()
                            .text_ellipsis()
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(entry.name.clone()),
                    )
                    .when(!meta.is_empty(), |d| {
                        d.child(div().flex_shrink_0().text_color(c.muted).child(format!("· {meta}")))
                    }),
            )
            .when(is_file, |d| {
                d.child(
                    button(
                        "quicklook-open",
                        t(T::QuickLookOpenEditor),
                        t(T::QuickLookOpenEditorTip),
                    )
                    .on_click(cx.listener(|this, _, _, cx| this.quicklook_open_editor(cx))),
                )
            })
            .child(
                button("quicklook-paste", t(T::QuickLookPastePath), t(T::QuickLookPastePathTip))
                    .on_click(cx.listener(|this, _, window, cx| this.quicklook_paste_path(window, cx))),
            )
            .child(
                div()
                    .id("quicklook-close")
                    .size(px(28.))
                    .flex_shrink_0()
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded(px(7.))
                    .cursor_pointer()
                    .text_color(c.muted)
                    .hover(move |s| s.bg(hover))
                    .tooltip(|window, cx| Tooltip::new(t(T::QuickLookClose)).build(window, cx))
                    .on_click(cx.listener(|this, _, _, cx| this.close_quicklook(cx)))
                    .child(Icon::new(IconName::Close).size(px(13.))),
            )
            .into_any_element()
    }

    fn render_quicklook_body(&self, look: &Look) -> AnyElement {
        let c = &self.colors;
        let message = |text: String| {
            v_flex()
                .size_full()
                .items_center()
                .justify_center()
                .p(px(20.))
                .text_color(c.muted)
                .text_center()
                .child(text)
                .into_any_element()
        };
        match &look.body {
            LookBody::Folder => message(t(T::QuickLookFolder).to_string()),
            LookBody::Loading => message(t(T::FilesLoading).to_string()),
            LookBody::Error(e) => message(format!("{}: {e}", t(T::QuickLookReadError))),
            LookBody::Ready { content, lines, image } => match content {
                Content::Markdown(_) | Content::Text(_) => self.render_text_lines(
                    TEXT_ID_BASE + look.generation,
                    lines.visible(!self.settings.editor.hide_secrets),
                    None,
                    None,
                    &UniformListScrollHandle::new(),
                    c,
                ),
                Content::Image => match image {
                    Some(image) => div()
                        .size_full()
                        .p(px(12.))
                        .flex()
                        .items_center()
                        .justify_center()
                        .child(
                            img(Arc::clone(image))
                                .max_w_full()
                                .max_h_full()
                                .object_fit(ObjectFit::Contain),
                        )
                        .into_any_element(),
                    None => message(t(T::QuickLookNoPreview).to_string()),
                },
                Content::Web | Content::Office | Content::Binary { .. } => {
                    message(t(T::QuickLookNoPreview).to_string())
                }
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{meta_line, quoted_path};
    use crate::i18n::Lang;
    use kuntur_agents::ShellFlavor;

    #[test]
    fn la_ruta_se_pega_siempre_entre_comillas() {
        assert_eq!(
            quoted_path(r"C:\proyectos\Cargo.toml", ShellFlavor::PowerShell),
            r"'C:\proyectos\Cargo.toml' "
        );
        assert_eq!(
            quoted_path(r"C:\Mis cosas\it's.md", ShellFlavor::PowerShell),
            r"'C:\Mis cosas\it''s.md' "
        );
        assert_eq!(
            quoted_path(r"C:\Mis cosas\a.txt", ShellFlavor::Cmd),
            r#""C:\Mis cosas\a.txt" "#
        );
        assert_eq!(
            quoted_path("/home/demo/it's.md", ShellFlavor::Posix),
            r"'/home/demo/it'\''s.md' "
        );
    }

    #[test]
    fn linea_de_datos_del_encabezado() {
        assert_eq!(
            meta_line(Some("2,1 KB"), Some("10:30"), Lang::Es),
            "2,1 KB · modificado 10:30"
        );
        assert_eq!(meta_line(Some("512 B"), None, Lang::Es), "512 B");
        assert_eq!(meta_line(None, Some("ayer"), Lang::Es), "modificado ayer");
        assert_eq!(meta_line(None, None, Lang::En), "");
        assert_eq!(
            meta_line(Some("3 MB"), Some("2 ene"), Lang::En),
            "3 MB · modified 2 ene"
        );
    }
}

//! Pegar una imagen en Markdown (0.7.0): Ctrl+V en el editor de un `.md` con una imagen en el
//! portapapeles (o un archivo de imagen copiado en el Explorador) la guarda como PNG en `imagenes\`
//! junto al archivo y escribe `![](imagenes/captura-….png)` donde está el cursor. Con texto en el
//! portapapeles, Ctrl+V pega el texto como siempre.

use std::path::{Path, PathBuf};

use super::*;
use crate::i18n::{T, t};
use crate::image_paste as ip;
use crate::workspace::toast_view::Toast;

/// Carpeta de las imágenes, junto al archivo Markdown.
const IMAGES_DIR: &str = "imagenes";

/// ¿Es un archivo Markdown?
fn is_markdown(path: &Path) -> bool {
    path.extension().is_some_and(|e| {
        matches!(
            e.to_string_lossy().to_ascii_lowercase().as_str(),
            "md" | "markdown" | "mdx"
        )
    })
}

/// El enlace Markdown a `image`, relativo a la carpeta de `doc` y con `/`.
fn markdown_link(doc: &Path, image: &Path) -> String {
    let rel = doc
        .parent()
        .and_then(|d| image.strip_prefix(d).ok())
        .unwrap_or(image)
        .to_string_lossy()
        .replace('\\', "/");
    // Los espacios rompen el enlace: se escriben como %20.
    format!("![]({})", rel.replace(' ', "%20"))
}

/// Lo que se pega: los bytes de la imagen del portapapeles o un archivo de imagen.
enum Pasted {
    Bytes(Vec<u8>),
    File(PathBuf),
}

impl Workspace {
    /// Ctrl+V en el editor. `true` si había una imagen y se pegó (si no, pega el editor).
    pub(super) fn paste_markdown_image(&mut self, id: u64, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let Some(doc) = self
            .tab_index(id)
            .and_then(|i| self.preview.tabs[i].file())
            .filter(|p| is_markdown(p))
            .map(Path::to_path_buf)
        else {
            return false;
        };
        let Some(item) = cx.read_from_clipboard() else {
            return false;
        };
        let mut pasted = None;
        for entry in item.entries() {
            match entry {
                // Hay texto: se pega el texto.
                ClipboardEntry::String(s) if !s.text().trim().is_empty() => return false,
                ClipboardEntry::Image(image) if pasted.is_none() => pasted = Some(Pasted::Bytes(image.bytes.clone())),
                ClipboardEntry::ExternalPaths(paths) if pasted.is_none() => {
                    pasted = paths
                        .paths()
                        .iter()
                        .find(|p| ip::is_image_path(p))
                        .map(|p| Pasted::File(p.clone()));
                }
                _ => {}
            }
        }
        let Some(pasted) = pasted else {
            return false;
        };
        let dir = doc
            .parent()
            .map_or_else(|| PathBuf::from(IMAGES_DIR), |d| d.join(IMAGES_DIR));
        cx.spawn_in(window, async move |this, cx| {
            let saved = cx
                .background_executor()
                .spawn(async move {
                    let bytes = match pasted {
                        Pasted::Bytes(b) => b,
                        Pasted::File(p) => std::fs::read(&p).map_err(|e| e.to_string())?,
                    };
                    let prepared = ip::prepare_png(&bytes)?;
                    ip::save(&dir, &prepared.png, &ip::capture_name_now()).map_err(|e| e.to_string())
                })
                .await;
            let _ = this.update_in(cx, |w, window, cx| match saved {
                Ok(image) => w.insert_in_editor(id, &markdown_link(&doc, &image), window, cx),
                Err(e) => w.show_toast(Toast::confirm(format!("{}: {e}", t(T::ImageFailed))), cx),
            });
        })
        .detach();
        true
    }

    /// Escribe `text` en el cursor del editor de la pestaña `id` (se puede deshacer).
    fn insert_in_editor(&mut self, id: u64, text: &str, window: &mut Window, cx: &mut Context<Self>) {
        let Some(ed) = self.tab_index(id).and_then(|i| self.preview.tabs[i].editor.as_ref()) else {
            return;
        };
        let text = text.to_string();
        ed.state.update(cx, |s, cx| s.replace(text, window, cx));
        // `replace` no avisa del cambio: se marca a mano (sin guardar, respaldo, revisión).
        self.editor_changed(id, window, cx);
    }
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use crate::workspace::preview_view::md_image::{is_markdown, markdown_link};

    #[test]
    fn enlace_relativo_al_documento() {
        let doc = Path::new(r"C:\docs\guia\README.md");
        let img = Path::new(r"C:\docs\guia\imagenes\captura-20261220-101500.png");
        assert_eq!(markdown_link(doc, img), "![](imagenes/captura-20261220-101500.png)");
        let img = Path::new(r"C:\docs\guia\imagenes\mi captura.png");
        assert_eq!(markdown_link(doc, img), "![](imagenes/mi%20captura.png)");
        assert!(is_markdown(Path::new("NOTAS.MD")));
        assert!(!is_markdown(Path::new("a.txt")));
    }
}

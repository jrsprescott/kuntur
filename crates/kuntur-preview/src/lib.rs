//! Vista previa de archivos de Kuntur (especificación §9 y §14), sin UI: qué tipo de archivo es,
//! cómo leerlo con límites, el diff a colores (parseo de diff unificado, diff entre dos versiones y
//! `git diff`), la edición con el formato original (`edit`), los colores de sintaxis (`highlight`), la vigilancia de cambios (`notify`), la detección de `LibreOffice` y qué páginas web
//! locales se abren dentro de Kuntur.

pub mod backup;
pub mod diff;
pub mod edit;
pub mod format;
pub mod highlight;
pub mod history;
pub mod kind;
pub mod lang;
pub mod load;
pub mod merge;
pub mod office;
pub mod page;
pub mod positions;
pub mod secrets;
pub mod table;
pub mod validate;
pub mod watch;

pub use diff::{DiffLine, DiffLineKind, DiffStats, diff_texts, git_diff, parse_unified};
pub use edit::{EditDoc, EditError, Encoding, FileStamp, LineEnding, SaveError, TextFormat, read_for_edit};
pub use highlight::{Span, Syntax, TokenKind, highlight_lines};
pub use kind::{FileKind, kind_for};
pub use lang::{Highlighter, Lang, Progress};
pub use load::{Content, MAX_TEXT_BYTES, TextDoc, load};
pub use office::{convert_to_pdf, find_libreoffice};
pub use page::{is_local_url, page_label};
pub use watch::{FileWatcher, same_file};

/// URL `file:///` de una ruta absoluta (para el visor web), con los caracteres especiales
/// codificados (`%`, `#`, `?`, espacios, no ASCII…).
pub fn file_url(path: &std::path::Path) -> String {
    let s = path.to_string_lossy().replace('\\', "/");
    let mut out = String::from("file:///");
    for b in s.trim_start_matches('/').bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' | b'/' | b':' => out.push(b as char),
            _ => push_fmt(&mut out, format_args!("%{b:02X}")),
        }
    }
    out
}

/// Proceso sin ventana de consola (la app es de subsistema Windows: sin esto, `git` o
/// `LibreOffice` abrirían una consola negra un instante).
pub(crate) fn hidden_command(program: impl AsRef<std::ffi::OsStr>) -> std::process::Command {
    #[cfg_attr(not(windows), expect(unused_mut, reason = "solo en Windows se le agregan banderas"))]
    let mut cmd = std::process::Command::new(program);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    cmd
}

/// Agrega texto con formato a `out` sin crear un `String` intermedio. Escribir en un `String` no
/// puede fallar.
fn push_fmt(out: &mut String, args: std::fmt::Arguments<'_>) {
    let _ = std::fmt::Write::write_fmt(out, args);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn url_de_archivo() {
        assert_eq!(
            file_url(std::path::Path::new(r"C:\Mis datos\informe #1.pdf")),
            "file:///C:/Mis%20datos/informe%20%231.pdf"
        );
        assert_eq!(
            file_url(std::path::Path::new(r"D:\año\a.html")),
            "file:///D:/a%C3%B1o/a.html"
        );
    }
}

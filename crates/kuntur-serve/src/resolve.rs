//! De la ruta pedida (`/css/estilo.css?v=2`) al archivo de la carpeta servida, sin salir de ella.

use std::path::{Path, PathBuf};

/// Qué responder a una ruta.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Target {
    File(PathBuf),
    /// Carpeta sin `index.html`: se lista su contenido.
    Listing(PathBuf),
    /// Carpeta pedida sin la barra final: redirigir a esta ruta (si no, fallan las rutas relativas).
    AddSlash(String),
    NotFound,
}

/// Quita `?consulta` y `#fragmento`.
pub(crate) fn path_only(raw: &str) -> &str {
    raw.split(['?', '#']).next().unwrap_or_default()
}

/// Decodifica `%20` y compañía. `None` si no queda UTF-8 válido o trae un `NUL`.
pub(crate) fn percent_decode(s: &str) -> Option<String> {
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' {
            let hex = s.get(i + 1..i + 3)?;
            out.push(u8::from_str_radix(hex, 16).ok()?);
            i += 3;
        } else {
            out.push(bytes[i]);
            i += 1;
        }
    }
    let text = String::from_utf8(out).ok()?;
    (!text.contains('\0')).then_some(text)
}

/// ¿Es un nombre que se puede servir? Ni `..`, ni ocultos (`.env`, `.git`), ni cosas de Windows
/// que cambian de carpeta o de unidad (`\`, `:`).
fn safe_segment(seg: &str) -> bool {
    !seg.starts_with('.') && !seg.contains(['\\', ':'])
}

/// Resuelve `raw` (la ruta de la petición) dentro de `root` (canónica).
pub(crate) fn resolve(root: &Path, raw: &str) -> Target {
    let Some(decoded) = percent_decode(path_only(raw)) else {
        return Target::NotFound;
    };
    let mut path = root.to_path_buf();
    for seg in decoded.split('/').filter(|s| !s.is_empty()) {
        if !safe_segment(seg) {
            return Target::NotFound;
        }
        path.push(seg);
    }
    // Un enlace simbólico podría apuntar fuera de la carpeta: se compara la ruta real.
    let Ok(real) = path.canonicalize() else {
        return Target::NotFound;
    };
    if !real.starts_with(root) {
        return Target::NotFound;
    }
    if real.is_dir() {
        if !decoded.ends_with('/') {
            return Target::AddSlash(format!("{}/", path_only(raw)));
        }
        let index = real.join("index.html");
        return if index.is_file() {
            Target::File(index)
        } else {
            Target::Listing(real)
        };
    }
    if real.is_file() {
        Target::File(real)
    } else {
        Target::NotFound
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decodifica_y_rechaza_lo_raro() {
        assert_eq!(
            percent_decode("/mi%20web/a%C3%B1o.html").as_deref(),
            Some("/mi web/año.html")
        );
        assert_eq!(percent_decode("/a%2"), None);
        assert_eq!(percent_decode("/a%00b"), None);
        assert_eq!(percent_decode("/%FF"), None);
        assert_eq!(path_only("/a.css?v=1#x"), "/a.css");
    }

    #[test]
    fn no_sale_de_la_carpeta() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().canonicalize().unwrap();
        std::fs::write(root.join("a.html"), "").unwrap();
        std::fs::create_dir(root.join("sub")).unwrap();
        std::fs::write(root.join("sub").join("index.html"), "").unwrap();
        std::fs::create_dir(root.join("vacia")).unwrap();

        assert_eq!(resolve(&root, "/a.html"), Target::File(root.join("a.html")));
        assert_eq!(resolve(&root, "/sub"), Target::AddSlash("/sub/".into()));
        assert_eq!(
            resolve(&root, "/sub/?x=1"),
            Target::File(root.join("sub").join("index.html"))
        );
        assert_eq!(resolve(&root, "/vacia/"), Target::Listing(root.join("vacia")));
        for bad in [
            "/../a.html",
            "/sub/../../x",
            "/%2e%2e/x",
            "/.git/config",
            "/..%5c..%5cwindows",
            "/C:/Windows/win.ini",
            "/no.html",
        ] {
            assert_eq!(resolve(&root, bad), Target::NotFound, "{bad}");
        }
    }
}

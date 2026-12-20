//! Errores de sintaxis de JSON, TOML y YAML mientras se edita (el `settings.json` de Claude Code,
//! `Cargo.toml`, un `docker-compose.yml`…): se marcan en el editor antes de guardar un archivo roto.
//!
//! Solo se informa el primer error (los analizadores se detienen ahí). Los JSON con comentarios
//! (`.jsonc`, `tsconfig.json`, los de `.vscode`…) no se revisan: darían errores falsos.

use std::path::Path;

/// Un error: línea y columna desde 0 (la columna en caracteres) y el mensaje.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Problem {
    pub line: usize,
    pub col: usize,
    pub message: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Format {
    Json,
    Toml,
    Yaml,
}

/// Formato a revisar según el nombre del archivo (`None`: no se revisa).
pub fn format_for(path: &Path) -> Option<Format> {
    let name = path.file_name()?.to_str()?.to_ascii_lowercase();
    let ext = name.rsplit_once('.').map(|(_, e)| e)?;
    let in_vscode = path
        .parent()
        .and_then(Path::file_name)
        .is_some_and(|d| d.eq_ignore_ascii_case(".vscode"));
    match ext {
        "json" if in_vscode || name.starts_with("tsconfig") || name.starts_with("jsconfig") => None,
        "json" | "geojson" | "webmanifest" => Some(Format::Json),
        "toml" => Some(Format::Toml),
        "yml" | "yaml" => Some(Format::Yaml),
        _ => None,
    }
}

/// Primer error del texto (`None`: está bien o no se revisa).
pub fn check(path: &Path, text: &str) -> Option<Problem> {
    match format_for(path)? {
        Format::Json => json(text),
        Format::Toml => toml_problem(text),
        Format::Yaml => yaml(text),
    }
}

/// Línea y columna (en caracteres) del byte `at`.
fn position_of(text: &str, at: usize) -> (usize, usize) {
    let mut at = at.min(text.len());
    while !text.is_char_boundary(at) {
        at -= 1;
    }
    let before = &text[..at];
    let line = before.matches('\n').count();
    let start = before.rfind('\n').map_or(0, |i| i + 1);
    (line, before[start..].chars().count())
}

fn json(text: &str) -> Option<Problem> {
    if text.trim().is_empty() {
        return None;
    }
    let err = serde_json::from_str::<serde::de::IgnoredAny>(text).err()?;
    let line = err.line().saturating_sub(1);
    // La columna de serde_json cuenta bytes desde 1: pasarla a caracteres.
    let line_text = text.split('\n').nth(line).unwrap_or_default();
    let (_, col) = position_of(line_text, err.column().saturating_sub(1));
    let message = err.to_string();
    // Sin el «at line X column Y» del final: el editor ya lo señala.
    let message = message
        .rsplit_once(" at line ")
        .map_or(message.as_str(), |(m, _)| m)
        .to_owned();
    Some(Problem { line, col, message })
}

fn toml_problem(text: &str) -> Option<Problem> {
    let err = text.parse::<toml::Table>().err()?;
    let (line, col) = err.span().map_or((0, 0), |s| position_of(text, s.start));
    Some(Problem {
        line,
        col,
        message: err.message().trim().to_owned(),
    })
}

fn yaml(text: &str) -> Option<Problem> {
    for ev in saphyr_parser::Parser::new_from_str(text) {
        if let Err(e) = ev {
            let m = e.marker();
            return Some(Problem {
                line: m.line().saturating_sub(1),
                col: m.col(),
                message: e.info().to_owned(),
            });
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    fn p(name: &str, text: &str) -> Option<Problem> {
        check(Path::new(name), text)
    }

    #[test]
    fn formatos_por_nombre() {
        assert_eq!(format_for(Path::new("settings.json")), Some(Format::Json));
        assert_eq!(format_for(Path::new("Cargo.TOML")), Some(Format::Toml));
        assert_eq!(format_for(Path::new("ci.yml")), Some(Format::Yaml));
        assert_eq!(format_for(Path::new("tsconfig.json")), None);
        assert_eq!(format_for(Path::new(".vscode/settings.json")), None);
        assert_eq!(format_for(Path::new("a.jsonc")), None);
        assert_eq!(format_for(Path::new("a.rs")), None);
    }

    #[test]
    fn json_con_error_en_su_linea() {
        assert_eq!(p("a.json", "{\"a\": 1}"), None);
        assert_eq!(p("a.json", ""), None);
        let e = p("a.json", "{\n  \"a\": 1,\n  \"b\": ñ\n}").unwrap();
        assert_eq!((e.line, e.col), (2, 7), "{e:?}");
        assert!(!e.message.contains("at line"), "{}", e.message);
        // Coma de más al final.
        assert_eq!(p("a.json", "{\"a\": 1,}").unwrap().line, 0);
    }

    #[test]
    fn toml_y_yaml() {
        assert_eq!(p("a.toml", "[x]\na = 1\n"), None);
        let e = p("a.toml", "[x]\na = \nb = 2\n").unwrap();
        assert_eq!(e.line, 1, "{e:?}");
        assert_eq!(p("a.yml", "a: 1\nb:\n  - x\n"), None);
        let e = p("a.yaml", "a: 1\nb: [1, 2\nc: 3\n").unwrap();
        assert!(e.line >= 1, "{e:?}");
        assert!(!e.message.is_empty());
    }
}

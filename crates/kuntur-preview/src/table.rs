//! Vista de tabla (0.7.0) para CSV / TSV y `.env`: el texto pasa a filas y columnas. Solo lectura;
//! con topes para que un archivo enorme no infle la memoria.

use std::path::Path;

/// Filas que se muestran como mucho.
pub const MAX_ROWS: usize = 5_000;
/// Columnas que se muestran como mucho.
pub const MAX_COLS: usize = 50;

/// Una tabla: la primera fila es el encabezado.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Table {
    pub header: Vec<String>,
    pub rows: Vec<Vec<String>>,
    /// Había más filas de las que se muestran.
    pub truncated: bool,
}

/// Qué clase de tabla es un archivo (por nombre).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TableKind {
    Csv,
    Tsv,
    Env,
}

/// ¿Se puede ver como tabla?
pub fn kind_for(path: &Path) -> Option<TableKind> {
    let name = path.file_name()?.to_string_lossy().to_ascii_lowercase();
    let ext = path.extension().map(|e| e.to_string_lossy().to_ascii_lowercase());
    match ext.as_deref() {
        Some("csv") => Some(TableKind::Csv),
        Some("tsv" | "tab") => Some(TableKind::Tsv),
        _ if name == ".env" || name.starts_with(".env.") || ext.as_deref() == Some("env") => Some(TableKind::Env),
        _ => None,
    }
}

/// Arma la tabla del texto.
pub fn parse(kind: TableKind, text: &str) -> Table {
    match kind {
        TableKind::Csv => parse_delimited(text, detect_delimiter(text)),
        TableKind::Tsv => parse_delimited(text, '\t'),
        TableKind::Env => parse_env(text),
    }
}

/// Separador de un CSV: coma, punto y coma (Excel en español) o tabulador, el que más aparece en la
/// primera línea fuera de comillas.
pub fn detect_delimiter(text: &str) -> char {
    let first = text.lines().next().unwrap_or_default();
    let mut counts = [(',', 0usize), (';', 0), ('\t', 0)];
    let mut quoted = false;
    for c in first.chars() {
        if c == '"' {
            quoted = !quoted;
        } else if !quoted && let Some(slot) = counts.iter_mut().find(|(d, _)| *d == c) {
            slot.1 += 1;
        }
    }
    counts
        .iter()
        .max_by_key(|(_, n)| *n)
        .filter(|(_, n)| *n > 0)
        .map_or(',', |(d, _)| *d)
}

/// CSV con comillas (RFC 4180): `""` dentro de comillas es una comilla, y un campo entre comillas
/// puede tener saltos de línea.
fn parse_delimited(text: &str, delim: char) -> Table {
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let mut records: Vec<Vec<String>> = Vec::new();
    let mut record: Vec<String> = Vec::new();
    let mut field = String::new();
    let mut quoted = false;
    let mut truncated = false;
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        if quoted {
            match c {
                '"' if chars.peek() == Some(&'"') => {
                    chars.next();
                    field.push('"');
                }
                '"' => quoted = false,
                _ => field.push(c),
            }
            continue;
        }
        match c {
            '"' if field.is_empty() => quoted = true,
            '\r' => {}
            '\n' => {
                record.push(std::mem::take(&mut field));
                records.push(std::mem::take(&mut record));
                if records.len() > MAX_ROWS {
                    truncated = true;
                    break;
                }
            }
            _ if c == delim => record.push(std::mem::take(&mut field)),
            _ => field.push(c),
        }
    }
    if !truncated && (!field.is_empty() || !record.is_empty()) {
        record.push(field);
        records.push(record);
    }
    records.retain(|r| !(r.len() == 1 && r[0].trim().is_empty()));
    for r in &mut records {
        r.truncate(MAX_COLS);
    }
    let mut it = records.into_iter();
    let header = it.next().unwrap_or_default();
    let mut rows: Vec<Vec<String>> = it.collect();
    rows.truncate(MAX_ROWS);
    Table {
        header,
        rows,
        truncated,
    }
}

/// `.env`: `CLAVE=valor` por línea (con `export` opcional); comentarios y líneas vacías fuera.
/// Las comillas que rodean el valor se quitan.
fn parse_env(text: &str) -> Table {
    let mut rows = Vec::new();
    let mut truncated = false;
    for line in text.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let line = line.strip_prefix("export ").unwrap_or(line);
        let Some((key, value)) = line.split_once('=') else {
            continue;
        };
        if rows.len() >= MAX_ROWS {
            truncated = true;
            break;
        }
        let value = value.trim();
        let unquoted = ['"', '\'']
            .iter()
            .find_map(|q| value.strip_prefix(*q).and_then(|v| v.strip_suffix(*q)))
            .unwrap_or(value);
        rows.push(vec![key.trim().to_string(), unquoted.to_string()]);
    }
    Table {
        header: vec!["Clave".into(), "Valor".into()],
        rows,
        truncated,
    }
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use crate::table::{TableKind, detect_delimiter, kind_for, parse};

    #[test]
    fn tipos_por_nombre() {
        assert_eq!(kind_for(Path::new("datos.CSV")), Some(TableKind::Csv));
        assert_eq!(kind_for(Path::new(".env.local")), Some(TableKind::Env));
        assert_eq!(kind_for(Path::new("a.tsv")), Some(TableKind::Tsv));
        assert_eq!(kind_for(Path::new("notas.txt")), None);
    }

    #[test]
    fn csv_con_comillas_y_punto_y_coma() {
        assert_eq!(detect_delimiter("a;b;\"c,d\"\n1;2;3"), ';');
        let t = parse(
            TableKind::Csv,
            "\u{feff}nombre,nota\r\n\"Pérez, Ana\",\"dijo \"\"hola\"\"\"\r\nLuis,\"dos\nlíneas\"\r\n\r\n",
        );
        assert_eq!(t.header, ["nombre", "nota"]);
        assert_eq!(t.rows[0], ["Pérez, Ana", "dijo \"hola\""]);
        assert_eq!(t.rows[1], ["Luis", "dos\nlíneas"]);
        assert_eq!(t.rows.len(), 2);
    }

    #[test]
    fn env_clave_valor() {
        let t = parse(
            TableKind::Env,
            "# comentario\nexport A=1\nB = \"con espacios\"\n\nsin_igual\nC='x'\n",
        );
        assert_eq!(t.rows, [vec!["A", "1"], vec!["B", "con espacios"], vec!["C", "x"]]);
    }
}

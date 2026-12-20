//! Línea donde se dejó cada archivo (0.6.0): al volver a abrirlo, la vista previa y el editor
//! empiezan ahí. Un archivo de texto `línea<TAB>ruta` por renglón, del más reciente al más viejo,
//! con [`MAX_FILES`] como mucho.

use std::path::Path;

/// Archivos que se recuerdan (los más viejos se olvidan).
pub const MAX_FILES: usize = 500;

/// Posiciones recordadas, de la más reciente a la más vieja.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Positions {
    entries: Vec<(String, u32)>,
}

/// Clave de una ruta: en minúsculas y con `\` (Windows no distingue mayúsculas).
fn key(path: &Path) -> String {
    path.to_string_lossy().replace('/', "\\").to_lowercase()
}

impl Positions {
    pub fn parse(text: &str) -> Self {
        let entries = text
            .lines()
            .filter_map(|l| {
                let (line, path) = l.split_once('\t')?;
                Some((path.to_owned(), line.trim().parse().ok()?))
            })
            .take(MAX_FILES)
            .collect();
        Self { entries }
    }

    pub fn to_text(&self) -> String {
        use std::fmt::Write as _;
        let mut out = String::new();
        for (path, line) in &self.entries {
            let _ = writeln!(out, "{line}\t{path}");
        }
        out
    }

    /// Línea (desde 0) donde se dejó `path`.
    pub fn get(&self, path: &Path) -> Option<u32> {
        let k = key(path);
        self.entries.iter().find(|(p, _)| *p == k).map(|&(_, l)| l)
    }

    /// Recuerda `line` para `path` (pasa a ser la más reciente). La línea 0 se olvida: es donde
    /// empieza igual.
    pub fn set(&mut self, path: &Path, line: u32) {
        let k = key(path);
        self.entries.retain(|(p, _)| *p != k);
        if line > 0 {
            self.entries.insert(0, (k, line));
            self.entries.truncate(MAX_FILES);
        }
    }

    pub fn load(file: &Path) -> Self {
        std::fs::read_to_string(file)
            .map(|t| Self::parse(&t))
            .unwrap_or_default()
    }

    pub fn save(&self, file: &Path) -> std::io::Result<()> {
        if let Some(dir) = file.parent() {
            std::fs::create_dir_all(dir)?;
        }
        std::fs::write(file, self.to_text())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recuerda_y_olvida() {
        let mut p = Positions::default();
        p.set(Path::new(r"C:\Repo\a.rs"), 40);
        p.set(Path::new(r"C:\Repo\b.md"), 7);
        assert_eq!(p.get(Path::new("c:/repo/A.rs")), Some(40));
        p.set(Path::new(r"C:\Repo\a.rs"), 0);
        assert_eq!(p.get(Path::new(r"C:\Repo\a.rs")), None);
        let back = Positions::parse(&p.to_text());
        assert_eq!(back, p);
        assert_eq!(back.get(Path::new(r"c:\repo\b.md")), Some(7));
    }

    #[test]
    fn no_pasa_del_maximo() {
        let mut p = Positions::default();
        for i in 0..(MAX_FILES + 20) {
            p.set(Path::new(&format!("C:\\f{i}.txt")), 3);
        }
        assert_eq!(p.entries.len(), MAX_FILES);
        // Las más viejas se olvidan.
        assert_eq!(p.get(Path::new("C:\\f0.txt")), None);
        assert_eq!(p.get(Path::new(&format!("C:\\f{}.txt", MAX_FILES + 19))), Some(3));
    }
}

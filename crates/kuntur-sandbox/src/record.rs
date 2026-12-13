//! Registro de las carpetas marcadas (`%LOCALAPPDATA%\Kuntur\carpetas-aisladas.txt`, una por
//! línea): así Kuntur puede ofrecer quitar las marcas después. Vive en una carpeta de integridad
//! media: el agente aislado no puede editarlo.

use std::path::{Path, PathBuf};

use crate::policy::normalize;

/// Ruta del registro.
pub fn record_path() -> Option<PathBuf> {
    std::env::var_os("LOCALAPPDATA")
        .filter(|v| !v.is_empty())
        .map(|d| PathBuf::from(d).join("Kuntur").join("carpetas-aisladas.txt"))
}

/// Las rutas del texto del registro (sin líneas vacías ni repetidas).
pub fn parse(text: &str) -> Vec<PathBuf> {
    let mut out: Vec<PathBuf> = Vec::new();
    for line in text.lines().map(str::trim).filter(|l| !l.is_empty()) {
        let path = PathBuf::from(line);
        if !out.iter().any(|p| normalize(p) == normalize(&path)) {
            out.push(path);
        }
    }
    out
}

/// Texto del registro.
pub fn format(paths: &[PathBuf]) -> String {
    let mut out = String::new();
    for p in paths {
        out.push_str(&p.display().to_string());
        out.push('\n');
    }
    out
}

/// Lee el registro (vacío si no existe).
pub fn load(path: &Path) -> Vec<PathBuf> {
    std::fs::read_to_string(path).map(|t| parse(&t)).unwrap_or_default()
}

/// Agrega rutas al registro (las que ya están no se repiten).
pub fn add(path: &Path, new: &[PathBuf]) -> std::io::Result<()> {
    let mut all = load(path);
    all.extend(new.iter().cloned());
    save(path, &parse(&format(&all)))
}

/// Saca rutas del registro.
pub fn remove(path: &Path, gone: &[PathBuf]) -> std::io::Result<()> {
    let mut all = load(path);
    all.retain(|p| !gone.iter().any(|g| normalize(g) == normalize(p)));
    save(path, &all)
}

fn save(path: &Path, paths: &[PathBuf]) -> std::io::Result<()> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    std::fs::write(path, format(paths))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lee_sin_repetidas() {
        let p = parse("D:\\a\n\n d:\\A\\ \nC:\\b\n");
        assert_eq!(p, vec![PathBuf::from(r"D:\a"), PathBuf::from(r"C:\b")]);
        assert_eq!(parse(&format(&p)), p);
    }

    #[test]
    fn agrega_y_quita() {
        let dir = std::env::temp_dir().join(format!("kuntur-registro-{}", std::process::id()));
        let file = dir.join("carpetas.txt");
        add(&file, &[PathBuf::from(r"D:\a"), PathBuf::from(r"D:\b")]).unwrap();
        add(&file, &[PathBuf::from(r"d:\a")]).unwrap();
        assert_eq!(load(&file), vec![PathBuf::from(r"D:\a"), PathBuf::from(r"D:\b")]);
        remove(&file, &[PathBuf::from(r"D:\A")]).unwrap();
        assert_eq!(load(&file), vec![PathBuf::from(r"D:\b")]);
        let _ = std::fs::remove_dir_all(&dir);
    }
}

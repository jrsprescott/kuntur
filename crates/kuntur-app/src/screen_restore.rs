//! Idea 20: lo que se veía en cada terminal al cerrar Kuntur, en `pantallas/<n>.txt` junto a
//! `config.toml` (`n` = posición de la sesión en `config.toml`). Al reabrir, cada sesión local lo
//! muestra atenuado antes de su shell (ver `kuntur_term::restore`) y los archivos se borran: el
//! texto puede tener datos sensibles y no debe quedar más tiempo del necesario. Lógica pura.

use std::path::{Path, PathBuf};

/// Carpeta de las pantallas guardadas, junto al `config.toml` de `config_path`.
pub fn dir_for(config_path: &Path) -> Option<PathBuf> {
    config_path.parent().map(|p| p.join("pantallas"))
}

fn file(dir: &Path, index: usize) -> PathBuf {
    dir.join(format!("{index}.txt"))
}

/// Reemplaza lo guardado por `items` (posición de la sesión, texto). Sin nada que guardar, la
/// carpeta queda vacía.
pub fn save_all(dir: &Path, items: &[(usize, String)]) -> std::io::Result<()> {
    clear(dir);
    if items.is_empty() {
        return Ok(());
    }
    std::fs::create_dir_all(dir)?;
    for (index, text) in items {
        std::fs::write(file(dir, *index), text)?;
    }
    Ok(())
}

/// El texto guardado de la sesión `index` y cuándo se guardó (segundos Unix).
pub fn load(dir: &Path, index: usize) -> Option<(String, Option<i64>)> {
    let path = file(dir, index);
    let text = std::fs::read_to_string(&path).ok()?;
    let saved = std::fs::metadata(&path)
        .and_then(|m| m.modified())
        .ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .and_then(|d| i64::try_from(d.as_secs()).ok());
    Some((text, saved))
}

/// Borra las pantallas guardadas (solo los `.txt` de la carpeta, y la carpeta si queda vacía).
pub fn clear(dir: &Path) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.extension().is_some_and(|e| e == "txt") {
            let _ = std::fs::remove_file(path);
        }
    }
    let _ = std::fs::remove_dir(dir);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("kuntur-pantallas-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        d
    }

    #[test]
    fn guarda_lee_y_limpia() {
        let dir = tmp("ida-vuelta");
        save_all(&dir, &[(0, "PS C:\\> dir".into()), (2, "hola".into())]).unwrap();
        let (text, saved) = load(&dir, 2).unwrap();
        assert_eq!(text, "hola");
        assert!(saved.is_some());
        assert!(load(&dir, 1).is_none());
        // Guardar de nuevo reemplaza: lo que ya no está se borra.
        save_all(&dir, &[(1, "nuevo".into())]).unwrap();
        assert!(load(&dir, 0).is_none() && load(&dir, 1).is_some());
        clear(&dir);
        assert!(!dir.exists());
    }

    #[test]
    fn carpeta_junto_a_la_configuracion() {
        assert_eq!(
            dir_for(Path::new(r"C:\Users\Ana\AppData\Roaming\Kuntur\config.toml")),
            Some(PathBuf::from(r"C:\Users\Ana\AppData\Roaming\Kuntur\pantallas"))
        );
    }
}

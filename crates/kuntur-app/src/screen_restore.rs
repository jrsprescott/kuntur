//! Idea 20: lo que se veía en cada terminal al cerrar Kuntur, en `pantallas/<n>.txt` de la carpeta
//! local de Kuntur (`n` = posición de la sesión en `config.toml`). Al reabrir, cada sesión local lo
//! muestra atenuado antes de su shell (ver `kuntur_term::restore`) y los archivos se borran: el
//! texto puede tener datos sensibles y no debe quedar más tiempo del necesario. Lógica pura.
//!
//! La primera línea de cada archivo es el nombre de la sesión: si no coincide con la sesión que
//! se abre en esa posición (se cerró una pestaña sin volver a guardar), el texto no se muestra.

use std::path::{Path, PathBuf};

/// Lo que se guarda de una sesión.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Saved {
    /// Posición de la sesión en `config.toml`.
    pub index: usize,
    pub name: String,
    pub text: String,
}

/// Carpeta de las pantallas guardadas dentro de la carpeta local `local`.
pub fn dir_in(local: &Path) -> PathBuf {
    local.join("pantallas")
}

fn file(dir: &Path, index: usize) -> PathBuf {
    dir.join(format!("{index}.txt"))
}

/// Nombre en una sola línea (el encabezado del archivo).
fn header(name: &str) -> String {
    name.replace(['\r', '\n'], " ")
}

/// Reemplaza lo guardado por `items`. Sin nada que guardar, la carpeta queda vacía.
pub fn save_all(dir: &Path, items: &[Saved]) -> std::io::Result<()> {
    clear(dir);
    if items.is_empty() {
        return Ok(());
    }
    std::fs::create_dir_all(dir)?;
    for item in items {
        std::fs::write(file(dir, item.index), format!("{}\n{}", header(&item.name), item.text))?;
    }
    Ok(())
}

/// El texto guardado de la sesión `index` llamada `name` y cuándo se guardó (segundos Unix).
pub fn load(dir: &Path, index: usize, name: &str) -> Option<(String, Option<i64>)> {
    let path = file(dir, index);
    let raw = std::fs::read_to_string(&path).ok()?;
    let (saved_name, text) = raw.split_once('\n')?;
    if saved_name != header(name) {
        return None;
    }
    let saved = std::fs::metadata(&path)
        .and_then(|m| m.modified())
        .ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .and_then(|d| i64::try_from(d.as_secs()).ok());
    Some((text.to_owned(), saved))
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

    fn saved(index: usize, name: &str, text: &str) -> Saved {
        Saved {
            index,
            name: name.into(),
            text: text.into(),
        }
    }

    #[test]
    fn guarda_lee_y_limpia() {
        let dir = tmp("ida-vuelta");
        save_all(
            &dir,
            &[saved(0, "PowerShell", "PS C:\\> dir"), saved(2, "api", "hola\nmundo")],
        )
        .unwrap();
        let (text, when) = load(&dir, 2, "api").unwrap();
        assert_eq!(text, "hola\nmundo");
        assert!(when.is_some());
        assert!(load(&dir, 1, "api").is_none());
        // Guardar de nuevo reemplaza: lo que ya no está se borra.
        save_all(&dir, &[saved(1, "web", "nuevo")]).unwrap();
        assert!(load(&dir, 0, "PowerShell").is_none() && load(&dir, 1, "web").is_some());
        clear(&dir);
        assert!(!dir.exists());
    }

    #[test]
    fn otra_sesion_en_la_misma_posicion_no_ve_el_texto() {
        let dir = tmp("otra-sesion");
        save_all(&dir, &[saved(1, "proyecto-b", "secreto de B")]).unwrap();
        // Se cerró la pestaña B sin volver a guardar: en la posición 1 ahora abre C.
        assert!(load(&dir, 1, "proyecto-c").is_none());
        assert!(load(&dir, 1, "proyecto-b").is_some());
        clear(&dir);
    }

    #[test]
    fn nombre_con_saltos_de_linea() {
        let dir = tmp("saltos");
        save_all(&dir, &[saved(0, "a\nb", "texto")]).unwrap();
        assert_eq!(load(&dir, 0, "a\nb").unwrap().0, "texto");
        clear(&dir);
    }

    #[test]
    fn carpeta_local() {
        assert_eq!(
            dir_in(Path::new(r"C:\Users\Ana\AppData\Local\Kuntur")),
            PathBuf::from(r"C:\Users\Ana\AppData\Local\Kuntur\pantallas")
        );
    }
}

//! Respaldo de lo no guardado en el editor (como el *hot exit* de VS Code): mientras un archivo
//! tiene cambios sin guardar, su texto se copia cada poco a una carpeta de Kuntur. Si Kuntur se
//! cierra de golpe (corte de luz, cuelgue), al volver a abrirlo se recupera. Guardar o descartar
//! borra el respaldo.
//!
//! Un respaldo por archivo (`<hash de la ruta>.kbak`), texto plano:
//!
//! ```text
//! kuntur-respaldo 1
//! C:\proyecto\.env
//! UTF-8 · CRLF
//! 1766180000.123456789 512      ← fecha y tamaño del archivo en disco al hacer el respaldo ("-" sin dato)
//! ---
//! (el texto del editor, con \n)
//! ```

use std::hash::{DefaultHasher, Hash as _, Hasher as _};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use crate::edit::{Encoding, FileStamp, LineEnding, TextFormat, write_atomic};

const MAGIC: &str = "kuntur-respaldo 1";
const EXT: &str = "kbak";

/// Un respaldo: de qué archivo, con qué formato y el texto sin guardar.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Backup {
    pub path: PathBuf,
    pub text: String,
    pub format: TextFormat,
    /// Fecha y tamaño del archivo en disco cuando se editaba (para saber si cambió después).
    pub stamp: Option<FileStamp>,
}

/// Archivo de respaldo de `path` dentro de `dir` (uno por archivo; mayúsculas indistintas).
pub fn backup_file(dir: &Path, path: &Path) -> PathBuf {
    let mut h = DefaultHasher::new();
    path.to_string_lossy().to_lowercase().hash(&mut h);
    dir.join(format!("{:016x}.{EXT}", h.finish()))
}

fn encoding_from_label(label: &str) -> Option<Encoding> {
    [
        Encoding::Utf8,
        Encoding::Utf8Bom,
        Encoding::Utf16Le,
        Encoding::Utf16Be,
        Encoding::Windows1252,
    ]
    .into_iter()
    .find(|e| e.label() == label)
}

fn line_ending_from_label(label: &str) -> Option<LineEnding> {
    [LineEnding::Lf, LineEnding::Crlf]
        .into_iter()
        .find(|l| l.label() == label)
}

fn stamp_to_text(stamp: Option<FileStamp>) -> String {
    match stamp {
        Some(FileStamp { modified: Some(t), len }) => {
            let d = t.duration_since(SystemTime::UNIX_EPOCH).unwrap_or_default();
            format!("{}.{:09} {len}", d.as_secs(), d.subsec_nanos())
        }
        Some(FileStamp { modified: None, len }) => format!("- {len}"),
        None => "-".to_owned(),
    }
}

fn stamp_from_text(text: &str) -> Option<FileStamp> {
    let (time, len) = text.split_once(' ')?;
    let len = len.parse().ok()?;
    let modified = match time.split_once('.') {
        Some((secs, nanos)) => {
            let d = Duration::new(secs.parse().ok()?, nanos.parse().ok()?);
            Some(SystemTime::UNIX_EPOCH + d)
        }
        None => None,
    };
    Some(FileStamp { modified, len })
}

/// Contenido del archivo de respaldo.
pub fn to_text(b: &Backup) -> String {
    format!(
        "{MAGIC}\n{}\n{} · {}\n{}\n---\n{}",
        b.path.display(),
        b.format.encoding.label(),
        b.format.line_ending.label(),
        stamp_to_text(b.stamp),
        b.text
    )
}

/// Lee un respaldo (`None` si no tiene el formato esperado).
pub fn from_text(s: &str) -> Option<Backup> {
    let mut parts = s.splitn(6, '\n');
    if parts.next()? != MAGIC {
        return None;
    }
    let path = PathBuf::from(parts.next()?);
    let (enc, eol) = parts.next()?.split_once(" · ")?;
    let format = TextFormat {
        encoding: encoding_from_label(enc)?,
        line_ending: line_ending_from_label(eol)?,
    };
    let stamp = stamp_from_text(parts.next()?);
    if parts.next()? != "---" {
        return None;
    }
    Some(Backup {
        path,
        text: parts.next().unwrap_or_default().to_owned(),
        format,
        stamp,
    })
}

/// Escribe (o reemplaza) el respaldo del archivo.
pub fn write(dir: &Path, backup: &Backup) -> std::io::Result<()> {
    std::fs::create_dir_all(dir)?;
    write_atomic(&backup_file(dir, &backup.path), to_text(backup).as_bytes())
}

/// Borra el respaldo del archivo (si no había, no pasa nada).
pub fn remove(dir: &Path, path: &Path) {
    let _ = std::fs::remove_file(backup_file(dir, path));
}

/// Todos los respaldos de la carpeta. Los que no se pueden leer se ignoran (y quedan ahí).
pub fn read_all(dir: &Path) -> Vec<Backup> {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut out: Vec<Backup> = entries
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|x| x == EXT))
        .filter_map(|p| from_text(&std::fs::read_to_string(p).ok()?))
        .collect();
    out.sort_by(|a, b| a.path.cmp(&b.path));
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ejemplo(path: &Path) -> Backup {
        Backup {
            path: path.to_path_buf(),
            text: "CLAVE=1\n# nota\n---\nfin".to_owned(),
            format: TextFormat {
                encoding: Encoding::Windows1252,
                line_ending: LineEnding::Crlf,
            },
            stamp: Some(FileStamp {
                modified: Some(SystemTime::UNIX_EPOCH + Duration::new(1_766_180_000, 123_456_789)),
                len: 512,
            }),
        }
    }

    #[test]
    fn ida_y_vuelta_del_formato() {
        let b = ejemplo(Path::new(r"C:\proyecto\año\.env"));
        assert_eq!(from_text(&to_text(&b)), Some(b.clone()));
        let sin_fecha = Backup { stamp: None, ..b };
        assert_eq!(from_text(&to_text(&sin_fecha)), Some(sin_fecha));
        assert_eq!(from_text("otra cosa"), None);
    }

    #[test]
    fn escribir_leer_y_borrar() {
        let dir = tempfile::tempdir().unwrap();
        let respaldos = dir.path().join("respaldos");
        let a = ejemplo(Path::new(r"C:\x\a.txt"));
        let b = Backup {
            text: "otro".into(),
            ..ejemplo(Path::new(r"C:\x\b.txt"))
        };
        write(&respaldos, &a).unwrap();
        write(&respaldos, &b).unwrap();
        // Reemplaza el anterior del mismo archivo (sin importar mayúsculas).
        let a2 = Backup {
            text: "nuevo".into(),
            ..ejemplo(Path::new(r"C:\X\A.TXT"))
        };
        write(&respaldos, &a2).unwrap();
        let all = read_all(&respaldos);
        assert_eq!(all.len(), 2);
        assert!(all.iter().any(|x| x.text == "nuevo"));
        remove(&respaldos, Path::new(r"C:\x\a.txt"));
        assert_eq!(read_all(&respaldos), vec![b]);
        assert!(read_all(&dir.path().join("no-existe")).is_empty());
    }
}

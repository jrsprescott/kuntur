//! Historial local de versiones de un archivo (como la línea de tiempo de VS Code): una copia
//! comprimida cada vez que lo guardo, cada vez que un agente u otro programa lo cambia mientras
//! está abierto en Kuntur, y la versión original al empezar a editarlo. Independiente de git y del
//! agente: sirve también para archivos sin commit o ignorados (`.env`).
//!
//! En disco: `<raíz>/<hash de la ruta>/ruta.txt` (la ruta original) y una copia por versión,
//! `<milisegundos Unix>-<origen>.zst` (zstd). Se guardan como mucho [`MAX_PER_FILE`] versiones por
//! archivo y se borran las de más de [`KEEP_DAYS`] días (conservando siempre las
//! [`ALWAYS_KEEP`] más nuevas).

use std::hash::{DefaultHasher, Hash as _, Hasher as _};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

pub const MAX_PER_FILE: usize = 50;
pub const KEEP_DAYS: u64 = 7;
pub const ALWAYS_KEEP: usize = 10;
const EXT: &str = "zst";

/// Quién hizo la versión.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Origin {
    /// Cómo estaba al empezar a editarlo.
    Original,
    /// Guardada por mí en Kuntur.
    Mine,
    /// Cambiada por un agente (Kuntur vio su `Edit`/`Write`).
    Agent,
    /// Cambiada por otro programa.
    External,
}

impl Origin {
    fn tag(self) -> &'static str {
        match self {
            Origin::Original => "original",
            Origin::Mine => "yo",
            Origin::Agent => "agente",
            Origin::External => "externo",
        }
    }

    fn from_tag(tag: &str) -> Option<Self> {
        [Origin::Original, Origin::Mine, Origin::Agent, Origin::External]
            .into_iter()
            .find(|o| o.tag() == tag)
    }
}

/// Una versión guardada.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    pub time: SystemTime,
    pub origin: Origin,
    pub file: PathBuf,
}

/// Carpeta del historial de `path`.
pub fn dir_for(root: &Path, path: &Path) -> PathBuf {
    let mut h = DefaultHasher::new();
    path.to_string_lossy().to_lowercase().hash(&mut h);
    root.join(format!("{:016x}", h.finish()))
}

fn millis(t: SystemTime) -> u128 {
    t.duration_since(SystemTime::UNIX_EPOCH).unwrap_or_default().as_millis()
}

fn parse_name(file: &Path) -> Option<Entry> {
    if file.extension()? != EXT {
        return None;
    }
    let stem = file.file_stem()?.to_str()?;
    let (ms, tag) = stem.split_once('-')?;
    let ms: u64 = ms.parse().ok()?;
    Some(Entry {
        time: SystemTime::UNIX_EPOCH + Duration::from_millis(ms),
        origin: Origin::from_tag(tag)?,
        file: file.to_path_buf(),
    })
}

/// Versiones de `path`, la más nueva primero.
pub fn list(root: &Path, path: &Path) -> Vec<Entry> {
    let Ok(rd) = std::fs::read_dir(dir_for(root, path)) else {
        return Vec::new();
    };
    let mut out: Vec<Entry> = rd.flatten().filter_map(|e| parse_name(&e.path())).collect();
    out.sort_by_key(|e| std::cmp::Reverse(e.time));
    out
}

/// El texto de una versión.
pub fn read(entry: &Entry) -> std::io::Result<String> {
    let bytes = zstd::decode_all(std::fs::File::open(&entry.file)?)?;
    String::from_utf8(bytes).map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))
}

/// Guarda una versión de `path` (si no es igual a la última). `min_gap`: si la última versión del
/// mismo origen es más nueva que eso, no guarda otra (el autoguardado no llena el disco).
pub fn record(
    root: &Path,
    path: &Path,
    text: &str,
    origin: Origin,
    now: SystemTime,
    min_gap: Duration,
) -> std::io::Result<bool> {
    let dir = dir_for(root, path);
    let entries = list(root, path);
    if let Some(last) = entries.first()
        && read(last).is_ok_and(|t| t == text)
    {
        return Ok(false);
    }
    if !min_gap.is_zero()
        && entries
            .iter()
            .find(|e| e.origin == origin)
            .is_some_and(|e| now.duration_since(e.time).unwrap_or_default() < min_gap)
    {
        return Ok(false);
    }
    std::fs::create_dir_all(&dir)?;
    let index = dir.join("ruta.txt");
    if !index.exists() {
        std::fs::write(&index, path.to_string_lossy().as_bytes())?;
    }
    // Dos versiones en el mismo milisegundo: se corre al siguiente.
    let mut ms = millis(now);
    let file = loop {
        let f = dir.join(format!("{ms}-{}.{EXT}", origin.tag()));
        if !f.exists() {
            break f;
        }
        ms += 1;
    };
    std::fs::write(&file, zstd::encode_all(text.as_bytes(), 3)?)?;
    prune(&dir, now);
    Ok(true)
}

/// Borra las versiones viejas de una carpeta (ver el comienzo del módulo).
fn prune(dir: &Path, now: SystemTime) {
    let Ok(rd) = std::fs::read_dir(dir) else {
        return;
    };
    let mut entries: Vec<Entry> = rd.flatten().filter_map(|e| parse_name(&e.path())).collect();
    entries.sort_by_key(|e| std::cmp::Reverse(e.time));
    let old = Duration::from_secs(KEEP_DAYS * 24 * 3600);
    for (i, e) in entries.iter().enumerate() {
        let expired = i >= ALWAYS_KEEP && now.duration_since(e.time).unwrap_or_default() > old;
        if i >= MAX_PER_FILE || expired {
            let _ = std::fs::remove_file(&e.file);
        }
    }
}

/// Limpieza general (al arrancar, en segundo plano): poda cada archivo y borra las carpetas que
/// quedaron vacías.
pub fn prune_all(root: &Path, now: SystemTime) {
    let Ok(rd) = std::fs::read_dir(root) else {
        return;
    };
    for dir in rd.flatten().map(|e| e.path()).filter(|p| p.is_dir()) {
        prune(&dir, now);
        let empty = std::fs::read_dir(&dir).is_ok_and(|mut r| r.all(|e| e.is_ok_and(|e| e.file_name() == "ruta.txt")));
        if empty {
            let _ = std::fs::remove_dir_all(&dir);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(secs: u64) -> SystemTime {
        SystemTime::UNIX_EPOCH + Duration::from_secs(1_766_000_000 + secs)
    }

    #[test]
    fn guarda_lee_y_no_repite() {
        let dir = tempfile::tempdir().unwrap();
        let file = Path::new(r"C:\proyecto\.env");
        assert!(record(dir.path(), file, "A=1\n", Origin::Original, at(0), Duration::ZERO).unwrap());
        // Igual a la última: no se guarda.
        assert!(!record(dir.path(), file, "A=1\n", Origin::Mine, at(5), Duration::ZERO).unwrap());
        assert!(record(dir.path(), file, "A=2\n", Origin::Agent, at(10), Duration::ZERO).unwrap());
        let l = list(dir.path(), file);
        assert_eq!(
            l.iter().map(|e| e.origin).collect::<Vec<_>>(),
            [Origin::Agent, Origin::Original]
        );
        assert_eq!(read(&l[0]).unwrap(), "A=2\n");
        assert_eq!(read(&l[1]).unwrap(), "A=1\n");
        // Otra ruta, otro historial (mayúsculas indistintas: la misma).
        assert!(list(dir.path(), Path::new(r"C:\otro.txt")).is_empty());
        assert_eq!(list(dir.path(), Path::new(r"C:\PROYECTO\.ENV")).len(), 2);
    }

    #[test]
    fn el_autoguardado_respeta_la_pausa() {
        let dir = tempfile::tempdir().unwrap();
        let f = Path::new("a.txt");
        let gap = Duration::from_secs(300);
        assert!(record(dir.path(), f, "1", Origin::Mine, at(0), gap).unwrap());
        assert!(!record(dir.path(), f, "2", Origin::Mine, at(60), gap).unwrap());
        // Otro origen no espera.
        assert!(record(dir.path(), f, "3", Origin::Agent, at(61), gap).unwrap());
        assert!(record(dir.path(), f, "4", Origin::Mine, at(400), gap).unwrap());
    }

    #[test]
    fn poda_las_viejas_y_el_maximo() {
        let dir = tempfile::tempdir().unwrap();
        let f = Path::new("b.txt");
        for i in 0..60u64 {
            record(dir.path(), f, &i.to_string(), Origin::Mine, at(i), Duration::ZERO).unwrap();
        }
        assert_eq!(list(dir.path(), f).len(), MAX_PER_FILE);
        // Ocho días después solo quedan las más nuevas que siempre se conservan (+ la nueva).
        record(dir.path(), f, "nueva", Origin::Mine, at(8 * 24 * 3600), Duration::ZERO).unwrap();
        assert_eq!(list(dir.path(), f).len(), ALWAYS_KEEP);
        prune_all(dir.path(), at(9 * 24 * 3600));
        assert_eq!(list(dir.path(), f).len(), ALWAYS_KEEP);
    }
}

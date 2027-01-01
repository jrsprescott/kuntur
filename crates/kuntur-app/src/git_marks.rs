//! Marcas de git por archivo para el panel "Archivos": qué letra lleva cada uno (M, A, U, D, R, !) y
//! qué carpetas tienen algo cambiado dentro.
//!
//! Lógica pura (leer `git status --porcelain=v2 -z`) más la lectura en sí, que bloquea: se llama
//! siempre fuera del hilo de la interfaz.

use std::collections::{HashMap, HashSet};
use std::path::Path;
use std::time::Duration;

use crate::git_status::run_git;
use crate::i18n::T;

/// Cambios que se guardan como mucho (un repositorio recién creado puede tener decenas de miles).
const MAX_MARKS: usize = 5_000;

/// Qué le pasó a un archivo respecto del último commit.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mark {
    Modified,
    Added,
    Untracked,
    Deleted,
    Renamed,
    Conflict,
}

impl Mark {
    /// Letra de la fila, como en VS Code.
    pub fn letter(self) -> &'static str {
        match self {
            Self::Modified => "M",
            Self::Added => "A",
            Self::Untracked => "U",
            Self::Deleted => "D",
            Self::Renamed => "R",
            Self::Conflict => "!",
        }
    }

    /// Nombre para el texto de ayuda.
    pub fn label(self) -> T {
        match self {
            Self::Modified => T::MarkModified,
            Self::Added => T::MarkAdded,
            Self::Untracked => T::MarkUntracked,
            Self::Deleted => T::MarkDeleted,
            Self::Renamed => T::MarkRenamed,
            Self::Conflict => T::MarkConflict,
        }
    }

    /// Según las dos letras de git (lo preparado y el árbol de trabajo).
    fn from_xy(xy: &str) -> Self {
        if xy.contains('D') {
            Self::Deleted
        } else if xy.starts_with('A') {
            Self::Added
        } else {
            Self::Modified
        }
    }
}

/// Los cambios de un repositorio.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FileMarks {
    /// Ruta completa y marca, en orden alfabético.
    list: Vec<(String, Mark)>,
    by_path: HashMap<String, Mark>,
    /// Carpetas con algún cambio dentro.
    dirs: HashSet<String>,
}

/// Forma comparable de una ruta: con `/`, en minúsculas y sin la barra final.
fn key(path: &str) -> String {
    path.replace('\\', "/").trim_end_matches('/').to_lowercase()
}

impl FileMarks {
    /// Lee la salida de `git status --porcelain=v2 -z`; `root` es la raíz del repositorio.
    pub fn parse(root: &Path, text: &str) -> Self {
        let root = root.to_string_lossy();
        let root = root.trim_end_matches(['/', '\\']);
        let root_key = key(root);
        let mut out = Self::default();
        let mut entries = text.split('\0');
        while let Some(entry) = entries.next() {
            if out.list.len() >= MAX_MARKS {
                break;
            }
            let Some((kind, rest)) = entry.split_once(' ') else {
                continue;
            };
            let xy = rest.split(' ').next().unwrap_or("");
            // La ruta es lo que queda tras los campos fijos (puede llevar espacios).
            let (relative, mark) = match kind {
                "1" => (rest.splitn(8, ' ').nth(7), Mark::from_xy(xy)),
                "2" => {
                    // El nombre anterior viene en la entrada siguiente.
                    entries.next();
                    (rest.splitn(9, ' ').nth(8), Mark::Renamed)
                }
                "u" => (rest.splitn(10, ' ').nth(9), Mark::Conflict),
                "?" => (Some(rest), Mark::Untracked),
                _ => continue,
            };
            let Some(relative) = relative.filter(|r| !r.is_empty()) else {
                continue;
            };
            let path = if cfg!(windows) {
                format!("{root}\\{}", relative.replace('/', "\\"))
            } else {
                format!("{root}/{relative}")
            };
            let path_key = key(&path);
            let mut parent = path_key.as_str();
            while let Some((dir, _)) = parent.rsplit_once('/') {
                if dir.len() < root_key.len() || !out.dirs.insert(dir.to_string()) {
                    break;
                }
                parent = dir;
            }
            out.by_path.insert(path_key, mark);
            out.list.push((path, mark));
        }
        out.list.sort_by_cached_key(|(path, _)| key(path));
        out
    }

    /// Marca de un archivo.
    pub fn of(&self, path: &str) -> Option<Mark> {
        self.by_path.get(&key(path)).copied()
    }

    /// ¿La carpeta tiene algo cambiado dentro?
    pub fn dir_changed(&self, path: &str) -> bool {
        self.dirs.contains(&key(path))
    }

    /// Los archivos cambiados, en orden.
    pub fn iter(&self) -> impl Iterator<Item = &(String, Mark)> {
        self.list.iter()
    }

    pub fn len(&self) -> usize {
        self.list.len()
    }
}

/// Cambios dentro de `dir` (bloquea: llamar en segundo plano). `None` si no es un repositorio, no hay
/// `git` o tardó demasiado.
pub fn read(dir: &Path, timeout: Duration) -> Option<FileMarks> {
    let root = kuntur_agents::worktree::find_repo_root(dir)?;
    let args = ["status", "--porcelain=v2", "-z", "--untracked-files=all", "--", "."];
    let text = run_git(dir, &args, timeout).ok()??;
    Some(FileMarks::parse(&root, &text))
}

#[cfg(test)]
mod tests {
    use super::*;

    const STATUS: &str = "1 .M N... 100644 100644 100644 aaa bbb src/mi archivo.rs\0\
        1 A. N... 000000 100644 100644 000 bbb src/nuevo.rs\0\
        2 R. N... 100644 100644 100644 aaa bbb R100 docs/b.md\0docs/a.md\0\
        1 .D N... 100644 100644 000000 aaa bbb viejo.txt\0\
        u UU N... 100644 100644 100644 100644 a b c Cargo.toml\0\
        ? datos/x y.csv\0";

    fn root() -> &'static Path {
        Path::new(if cfg!(windows) { r"C:\Demo" } else { "/Demo" })
    }

    fn at(relative: &str) -> String {
        root().join(relative).to_string_lossy().into_owned()
    }

    #[test]
    fn lee_cada_clase_de_cambio() {
        let m = FileMarks::parse(root(), STATUS);
        assert_eq!(m.len(), 6, "el nombre anterior de un renombrado no cuenta");
        assert_eq!(m.of(&at("src/mi archivo.rs")), Some(Mark::Modified));
        assert_eq!(m.of(&at("src/nuevo.rs")), Some(Mark::Added));
        assert_eq!(m.of(&at("docs/b.md")), Some(Mark::Renamed));
        assert_eq!(m.of(&at("docs/a.md")), None);
        assert_eq!(m.of(&at("viejo.txt")), Some(Mark::Deleted));
        assert_eq!(m.of(&at("Cargo.toml")), Some(Mark::Conflict));
        assert_eq!(m.of(&at("datos/x y.csv")), Some(Mark::Untracked));
    }

    #[test]
    fn marca_las_carpetas_hasta_la_raiz() {
        let m = FileMarks::parse(root(), "? a/b/c.txt\0? a/d.txt\0");
        for dir in ["a", "a/b"] {
            assert!(m.dir_changed(&at(dir)), "{dir}");
        }
        assert!(m.dir_changed(&root().to_string_lossy()));
        assert!(!m.dir_changed(&at("z")));
    }

    #[test]
    fn compara_sin_mayusculas_ni_barra_final() {
        let m = FileMarks::parse(root(), "? SRC/Main.rs\0");
        assert_eq!(m.of(&at("src/main.rs")), Some(Mark::Untracked));
        assert!(m.dir_changed(&format!("{}/", at("src"))));
    }

    #[test]
    fn una_salida_rota_no_falla() {
        assert_eq!(FileMarks::parse(root(), ""), FileMarks::default());
        assert_eq!(FileMarks::parse(root(), "1 .M\0?\0# x\0").len(), 0);
    }
}

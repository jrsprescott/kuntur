//! Formatear al guardar (0.7.0): pasa el texto por el formateador del lenguaje, si está instalado,
//! por la entrada estándar. Nunca instala nada ni lo baja de internet: si el programa no está en el
//! `PATH` (o, para `prettier`, en el `node_modules\.bin` del proyecto), no se formatea.
//!
//! El formateador corre sin ventana de consola, en la carpeta del archivo (así encuentra su
//! configuración: `rustfmt.toml`, `.prettierrc`, `pyproject.toml`…) y con un tiempo máximo.

use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

/// Tiempo máximo de un formateador.
pub const TIMEOUT: Duration = Duration::from_secs(10);
/// Salida máxima que se acepta (el texto formateado).
const MAX_OUTPUT: u64 = 32 * 1024 * 1024;

/// Error al formatear: el texto se guarda sin formatear y se avisa.
#[derive(Debug, thiserror::Error)]
pub enum FormatError {
    #[error("{program} tardó más de {} s", TIMEOUT.as_secs())]
    Timeout { program: String },
    #[error("{program}: {message}")]
    Failed { program: String, message: String },
    #[error("no se pudo ejecutar {program}: {source}")]
    Spawn {
        program: String,
        #[source]
        source: std::io::Error,
    },
}

/// Un formateador: el programa y sus argumentos (lee de stdin y escribe en stdout).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Formatter {
    /// Nombre para los avisos.
    pub name: &'static str,
    pub program: PathBuf,
    pub args: Vec<String>,
}

/// Qué formateadores sirven para un archivo, en orden de preferencia (por extensión).
fn candidates(path: &Path) -> Vec<(&'static str, Vec<String>)> {
    let ext = path
        .extension()
        .map(|e| e.to_string_lossy().to_ascii_lowercase())
        .unwrap_or_default();
    let file = path.to_string_lossy().into_owned();
    match ext.as_str() {
        "rs" => vec![(
            "rustfmt",
            vec!["--emit".into(), "stdout".into(), "--edition".into(), "2024".into()],
        )],
        "js" | "jsx" | "mjs" | "cjs" | "ts" | "tsx" | "mts" | "cts" | "json" | "jsonc" | "json5" | "css" | "scss"
        | "less" | "html" | "htm" | "vue" | "svelte" | "md" | "markdown" | "mdx" | "yaml" | "yml" | "graphql"
        | "gql" | "hbs" => vec![("prettier", vec!["--stdin-filepath".into(), file])],
        "py" | "pyi" => vec![
            (
                "ruff",
                vec!["format".into(), "--stdin-filename".into(), file, "-".into()],
            ),
            ("black", vec!["-q".into(), "-".into()]),
        ],
        "go" => vec![("gofmt", Vec::new())],
        "toml" => vec![("taplo", vec!["fmt".into(), "-".into()])],
        "c" | "h" | "cpp" | "cc" | "cxx" | "hpp" | "hh" | "hxx" | "m" | "mm" | "java" | "proto" => {
            vec![("clang-format", vec![format!("--assume-filename={file}")])]
        }
        _ => Vec::new(),
    }
}

/// Extensiones con las que se busca un programa en Windows.
#[cfg(windows)]
const EXTS: &[&str] = &["exe", "cmd", "bat"];
#[cfg(not(windows))]
const EXTS: &[&str] = &[""];

/// Busca `name` en una carpeta (con las extensiones de Windows).
fn in_dir(dir: &Path, name: &str) -> Option<PathBuf> {
    EXTS.iter()
        .map(|ext| {
            if ext.is_empty() {
                dir.join(name)
            } else {
                dir.join(format!("{name}.{ext}"))
            }
        })
        .find(|p| p.is_file())
}

/// Busca un programa: primero en `node_modules\.bin` desde la carpeta del archivo hacia arriba
/// (el `prettier` del proyecto manda), después en el `PATH`.
///
/// Ojo: el `prettier` del proyecto es código de ese repositorio y corre al guardar. Por eso la
/// opción viene apagada y su descripción en Ajustes lo dice.
fn find_program(name: &str, from: Option<&Path>, path_var: Option<&std::ffi::OsStr>) -> Option<PathBuf> {
    if name == "prettier" {
        let local = from
            .into_iter()
            .flat_map(Path::ancestors)
            .find_map(|d| in_dir(&d.join("node_modules").join(".bin"), name));
        if local.is_some() {
            return local;
        }
    }
    std::env::split_paths(path_var?).find_map(|d| in_dir(&d, name))
}

/// El formateador instalado para `path`, si hay alguno.
pub fn formatter_for(path: &Path) -> Option<Formatter> {
    let path_var = std::env::var_os("PATH");
    candidates(path).into_iter().find_map(|(name, args)| {
        find_program(name, path.parent(), path_var.as_deref()).map(|program| Formatter { name, program, args })
    })
}

/// Formatea `text` con el formateador de `path`. `Ok(None)`: no hay formateador instalado.
/// La salida vuelve con saltos de línea `\n` (el guardado pone los del archivo).
pub fn format(path: &Path, text: &str) -> Result<Option<String>, FormatError> {
    let Some(f) = formatter_for(path) else {
        return Ok(None);
    };
    run(&f, path.parent(), text).map(Some)
}

/// Ejecuta el formateador con `text` por stdin y devuelve su stdout.
pub fn run(f: &Formatter, dir: Option<&Path>, text: &str) -> Result<String, FormatError> {
    let program = f.name.to_string();
    let mut cmd = Command::new(&f.program);
    cmd.args(&f.args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    if let Some(dir) = dir.filter(|d| d.is_dir()) {
        cmd.current_dir(dir);
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt as _;
        /// Sin ventana de consola.
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    let mut child = cmd.spawn().map_err(|source| FormatError::Spawn {
        program: program.clone(),
        source,
    })?;
    // La entrada y las salidas en hilos aparte: un texto grande llenaría las tuberías.
    let input = text.as_bytes().to_vec();
    let mut stdin = child.stdin.take();
    let writer = std::thread::spawn(move || {
        if let Some(s) = stdin.as_mut() {
            let _ = s.write_all(&input);
        }
    });
    let reader = |pipe: Option<Box<dyn Read + Send>>| {
        std::thread::spawn(move || {
            let mut buf = Vec::new();
            if let Some(p) = pipe {
                let _ = p.take(MAX_OUTPUT).read_to_end(&mut buf);
            }
            buf
        })
    };
    let out = reader(child.stdout.take().map(|s| Box::new(s) as Box<dyn Read + Send>));
    let err = reader(child.stderr.take().map(|s| Box::new(s) as Box<dyn Read + Send>));
    let start = Instant::now();
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) if start.elapsed() < TIMEOUT => std::thread::sleep(Duration::from_millis(20)),
            Ok(None) => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(FormatError::Timeout { program });
            }
            Err(source) => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(FormatError::Spawn { program, source });
            }
        }
    };
    let _ = writer.join();
    let stdout = out.join().unwrap_or_default();
    let stderr = err.join().unwrap_or_default();
    if !status.success() {
        let message = String::from_utf8_lossy(&stderr);
        let first = message
            .lines()
            .map(str::trim)
            .find(|l| !l.is_empty())
            .unwrap_or("error");
        return Err(FormatError::Failed {
            program,
            message: first.chars().take(200).collect(),
        });
    }
    let formatted = String::from_utf8(stdout).map_err(|_| FormatError::Failed {
        program: program.clone(),
        message: "la salida no es UTF-8".into(),
    })?;
    if formatted.trim().is_empty() && !text.trim().is_empty() {
        return Err(FormatError::Failed {
            program,
            message: "no devolvió texto".into(),
        });
    }
    Ok(formatted.replace("\r\n", "\n"))
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use crate::format::{candidates, find_program, in_dir};

    #[test]
    fn formateador_por_extension() {
        let names = |p: &str| candidates(Path::new(p)).into_iter().map(|(n, _)| n).collect::<Vec<_>>();
        assert_eq!(names("a.rs"), ["rustfmt"]);
        assert_eq!(names("C:/web/App.TSX"), ["prettier"]);
        assert_eq!(names("x.py"), ["ruff", "black"]);
        assert_eq!(names("Cargo.toml"), ["taplo"]);
        assert!(names("notas.txt").is_empty());
        let (_, args) = &candidates(Path::new("C:/web/a.json"))[0];
        assert_eq!(args, &["--stdin-filepath", "C:/web/a.json"]);
    }

    #[test]
    fn prettier_del_proyecto_antes_que_el_del_path() {
        let root = std::env::temp_dir().join(format!("kuntur-formato-{}", std::process::id()));
        let bin = root.join("node_modules").join(".bin");
        let src = root.join("src");
        std::fs::create_dir_all(&bin).unwrap();
        std::fs::create_dir_all(&src).unwrap();
        let name = if cfg!(windows) { "prettier.cmd" } else { "prettier" };
        std::fs::write(bin.join(name), "").unwrap();
        assert_eq!(find_program("prettier", Some(&src), None), Some(bin.join(name)));
        // Otro programa no se busca en node_modules, y sin PATH no hay nada.
        assert_eq!(find_program("rustfmt", Some(&src), None), None);
        assert_eq!(in_dir(&src, "prettier"), None);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    #[cfg(windows)]
    fn formatea_con_un_programa_de_verdad() {
        // `sort` de Windows lee stdin y escribe stdout: sirve de "formateador" de prueba.
        let f = crate::format::Formatter {
            name: "sort",
            program: "C:/Windows/System32/sort.exe".into(),
            args: Vec::new(),
        };
        let out = crate::format::run(&f, None, "b\r\na\r\n").unwrap();
        assert_eq!(out, "a\nb\n");
    }

    #[test]
    fn rustfmt_si_esta_instalado() {
        let path = std::env::temp_dir().join("kuntur-formato.rs");
        if crate::format::formatter_for(&path).is_none() {
            return;
        }
        let out = crate::format::format(&path, "fn  main( ){let x=1;}").unwrap().unwrap();
        assert_eq!(out, "fn main() {\n    let x = 1;\n}\n");
        // Código con error de sintaxis: falla y se avisa (se guarda sin formatear).
        assert!(crate::format::format(&path, "fn main( {").is_err());
    }
}

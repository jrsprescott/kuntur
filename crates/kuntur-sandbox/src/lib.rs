//! Modo aislado para agentes en Windows nativo (experimental, Fase 3).
//!
//! El agente corre con **integridad baja** (Mandatory Integrity Control): Windows no lo deja
//! escribir en nada de integridad media o mayor, es decir, en casi todo el disco. Las carpetas
//! permitidas (la del proyecto, la de configuración del agente y una temporal en `LocalLow`) se
//! marcan como de integridad baja con herencia. El árbol de procesos va en un Job Object con
//! límites opcionales de memoria y CPU. Ver `docs/sandbox.md`.
//!
//! - [`policy`]: qué carpetas se permiten (lógica pura).
//! - [`cmdline`]: los argumentos del envoltorio `kuntur-hook.exe aislar` (lógica pura).
//! - [`label`]: etiquetas de integridad en SDDL (lógica pura).
//! - [`record`]: registro de las carpetas marcadas, para quitar las marcas después.
//! - `win`: token, etiquetas, Job Object y el proceso aislado (solo Windows).

pub mod cmdline;
pub mod label;
pub mod policy;
pub mod record;
#[cfg(windows)]
pub mod win;

use std::io::Write;
use std::path::{Path, PathBuf};

pub use cmdline::{Limits, Request, RunSpec, parse_args, wrapper_args};
pub use policy::{Rejected, Roots, WritePlan, write_plan};

/// Subcomando de `kuntur-hook.exe` que abre un programa aislado.
pub const SUBCOMMAND: &str = "aislar";
/// Variable que ve el agente aislado (y sus hijos): `1`.
pub const ENV_MARK: &str = "KUNTUR_AISLADO";

/// Lo que hace `kuntur-hook.exe aislar …` (los argumentos que siguen a `aislar`). Devuelve el código
/// de salida del proceso.
pub fn cli_main(args: &[String]) -> i32 {
    let mut err = std::io::stderr().lock();
    let request = match parse_args(args) {
        Ok(r) => r,
        Err(e) => {
            let _ = writeln!(err, "kuntur-hook aislar: {e}");
            return 2;
        }
    };
    match request {
        Request::Unmark(dirs) => {
            let (done, failed) = unmark_all(&dirs);
            for (dir, e) in &failed {
                let _ = writeln!(err, "No se pudo quitar la marca de {}: {e}", dir.display());
            }
            if let Some(path) = record::record_path() {
                let _ = record::remove(&path, &done);
            }
            i32::from(!failed.is_empty())
        }
        Request::Run(spec) => match run(&spec, &mut err) {
            Ok(code) => i32::from_ne_bytes(code.to_ne_bytes()),
            Err(e) => {
                let _ = writeln!(err, "Kuntur: no se pudo abrir el modo aislado: {e}");
                let _ = writeln!(err, "(ver docs/sandbox.md; pulse Enter para cerrar)");
                let _ = std::io::stdin().read_line(&mut String::new());
                1
            }
        },
    }
}

/// Quita la marca de cada carpeta (validada otra vez: nunca se recorre una carpeta "grande").
/// Devuelve las que se pudieron y las que no, con el error.
pub fn unmark_all(dirs: &[PathBuf]) -> (Vec<PathBuf>, Vec<(PathBuf, String)>) {
    let roots = Roots::from_env();
    let mut done = Vec::new();
    let mut failed = Vec::new();
    for dir in dirs {
        let result = policy::check_writable(dir, &roots)
            .map_err(|e| e.to_string())
            .and_then(|d| unmark_one(&d).map_err(|e| e.to_string()));
        match result {
            Ok(()) => done.push(dir.clone()),
            // Si ya no existe, no queda nada que quitar.
            Err(_) if !dir.exists() => done.push(dir.clone()),
            Err(e) => failed.push((dir.clone(), e)),
        }
    }
    (done, failed)
}

#[cfg(windows)]
fn unmark_one(dir: &Path) -> std::io::Result<()> {
    win::unmark(dir)
}

#[cfg(not(windows))]
fn unmark_one(_dir: &Path) -> std::io::Result<()> {
    Err(std::io::Error::other("el modo aislado es solo para Windows"))
}

#[cfg(windows)]
fn run(spec: &RunSpec, err: &mut dyn Write) -> std::io::Result<u32> {
    let roots = Roots::from_env();
    let home = roots
        .home
        .clone()
        .ok_or_else(|| std::io::Error::other("no se conoce la carpeta personal"))?;
    let mut marked: Vec<PathBuf> = Vec::new();
    for dir in &spec.dirs {
        let dir = policy::check_writable(dir, &roots).map_err(std::io::Error::other)?;
        if !dir.is_dir() {
            continue;
        }
        if win::read_label(&dir)? != (label::Label::Low { inherits: true }) {
            let _ = writeln!(err, "Kuntur: preparando {} para el modo aislado…", dir.display());
        }
        win::mark_dir(&dir)?;
        marked.push(dir);
    }
    for file in &spec.files {
        if file.parent().is_some_and(|p| policy::is_within(p, &home)) && file.is_file() {
            win::mark_file(file)?;
            marked.push(file.clone());
        }
    }
    if let Some(path) = record::record_path() {
        let _ = record::add(&path, &marked);
    }
    let base = policy::low_base(&home);
    let temp = base.join("tmp");
    let cache = base.join("cache");
    std::fs::create_dir_all(&temp)?;
    std::fs::create_dir_all(&cache)?;
    let env = policy::sandbox_env(&temp, &cache);
    win::run_isolated(&spec.program, &env, spec.limits)
}

#[cfg(not(windows))]
fn run(_spec: &RunSpec, _err: &mut dyn Write) -> std::io::Result<u32> {
    Err(std::io::Error::other("el modo aislado es solo para Windows"))
}

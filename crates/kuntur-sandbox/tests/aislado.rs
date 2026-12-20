//! Pruebas de integración del modo aislado en %TEMP%: un proceso aislado NO puede escribir fuera de
//! la carpeta permitida y SÍ dentro. No hacen falta privilegios de administrador.
//! Las rutas de %TEMP% no llevan espacios: `cmd /c` no entiende comillas escapadas con barra invertida.
#![cfg(windows)]

use std::path::{Path, PathBuf};

use kuntur_sandbox::Limits;
use kuntur_sandbox::label::Label;
use kuntur_sandbox::win::{mark_dir, read_label, run_isolated, unmark};

struct TempDir(PathBuf);

impl TempDir {
    fn new(name: &str) -> Self {
        let dir = std::env::temp_dir().join(format!("kuntur-aislado-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("carpeta temporal de la prueba");
        Self(dir)
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn cmd(script: &str) -> Vec<String> {
    vec!["cmd.exe".into(), "/d".into(), "/c".into(), script.into()]
}

fn write_script(target: &Path) -> String {
    format!("echo hola> {}", target.display())
}

#[test]
fn escribe_dentro_y_no_fuera() {
    let root = TempDir::new("dentro-fuera");
    let allowed = root.0.join("proyecto");
    let denied = root.0.join("otra");
    std::fs::create_dir_all(allowed.join("sub")).unwrap();
    std::fs::create_dir_all(&denied).unwrap();
    // Un archivo que ya existía antes de marcar también se puede reescribir.
    std::fs::write(allowed.join("sub").join("viejo.txt"), "antes").unwrap();

    assert!(mark_dir(&allowed).unwrap(), "la primera vez se marca");
    assert!(!mark_dir(&allowed).unwrap(), "la segunda ya estaba marcada");
    assert_eq!(read_label(&allowed).unwrap(), Label::Low { inherits: true });

    let inside = allowed.join("sub").join("nuevo.txt");
    let old = allowed.join("sub").join("viejo.txt");
    let outside = denied.join("fuera.txt");
    let code = run_isolated(&cmd(&write_script(&inside)), &[], Limits::default()).unwrap();
    assert_eq!(code, 0);
    assert!(inside.is_file(), "dentro de la carpeta permitida se puede escribir");
    run_isolated(&cmd(&write_script(&old)), &[], Limits::default()).unwrap();
    assert!(std::fs::read_to_string(&old).unwrap().contains("hola"));

    let code = run_isolated(&cmd(&write_script(&outside)), &[], Limits::default()).unwrap();
    assert_ne!(code, 0, "cmd falla al no poder escribir");
    assert!(!outside.exists(), "fuera de la carpeta permitida NO se puede escribir");

    // Tampoco puede borrar ni crear carpetas fuera.
    std::fs::write(denied.join("mio.txt"), "x").unwrap();
    let del = format!(
        "del /q {} & mkdir {}",
        denied.join("mio.txt").display(),
        denied.join("nueva").display()
    );
    run_isolated(&cmd(&del), &[], Limits::default()).unwrap();
    assert!(denied.join("mio.txt").is_file(), "no puede borrar fuera");
    assert!(!denied.join("nueva").exists(), "no puede crear carpetas fuera");

    // Al quitar la marca vuelve a ser una carpeta normal: el aislado ya no puede escribir.
    unmark(&allowed).unwrap();
    assert_eq!(read_label(&allowed).unwrap(), Label::None);
    let again = allowed.join("otra-vez.txt");
    run_isolated(&cmd(&write_script(&again)), &[], Limits::default()).unwrap();
    assert!(!again.exists(), "sin la marca, el aislado no escribe");
    assert_eq!(read_label(&allowed.join("sub")).unwrap(), Label::None);
}

#[test]
fn codigo_de_salida_entorno_y_limites() {
    let root = TempDir::new("salida");
    mark_dir(&root.0).unwrap();
    let out = root.0.join("env.txt");
    let env = vec![("KUNTUR_AISLADO".to_string(), "1".to_string())];
    let limits = Limits {
        memory_mb: Some(512),
        cpu_percent: Some(50),
    };
    let script = format!("(echo valor=%KUNTUR_AISLADO%)> {} & exit /b 7", out.display());
    let code = run_isolated(&cmd(&script), &env, limits).unwrap();
    assert_eq!(code, 7);
    assert_eq!(std::fs::read_to_string(&out).unwrap().trim(), "valor=1");
    unmark(&root.0).unwrap();
}

#[test]
fn el_proceso_aislado_tiene_integridad_baja() {
    let root = TempDir::new("integridad");
    mark_dir(&root.0).unwrap();
    let out = root.0.join("whoami.txt");
    // Ruta completa: con Git en el PATH, `whoami` puede ser el de Git (no entiende `/groups`).
    let script = format!(
        "%SystemRoot%\\System32\\whoami.exe /groups /fo list > {}",
        out.display()
    );
    run_isolated(&cmd(&script), &[], Limits::default()).unwrap();
    // La salida viene en la página de códigos de la consola (con tildes en español): no es UTF-8.
    let text = String::from_utf8_lossy(&std::fs::read(&out).unwrap()).into_owned();
    assert!(text.contains("S-1-16-4096"), "nivel obligatorio bajo: {text}");
    unmark(&root.0).unwrap();
}

//! Línea de comandos del envoltorio `kuntur-hook.exe aislar` (lógica pura): armarla desde Kuntur,
//! leerla en el envoltorio y juntar el programa del agente en una línea de Windows.

use std::path::PathBuf;

/// Límites opcionales del Job Object del agente (`None` = sin límite).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Limits {
    /// Memoria total del árbol de procesos, en MB.
    pub memory_mb: Option<u32>,
    /// Porcentaje máximo de CPU (de todos los núcleos), 1–100.
    pub cpu_percent: Option<u8>,
}

impl Limits {
    /// Desde los valores de la configuración (0 = sin límite; la CPU se recorta a 100).
    pub fn from_settings(memory_mb: u32, cpu_percent: u32) -> Self {
        Self {
            memory_mb: (memory_mb > 0).then_some(memory_mb),
            cpu_percent: (cpu_percent > 0).then(|| u8::try_from(cpu_percent.min(100)).unwrap_or(100)),
        }
    }
}

/// Qué hace el envoltorio.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Request {
    /// Marcar las carpetas y abrir el programa aislado; sale con su código.
    Run(RunSpec),
    /// Quitar la marca de integridad baja de estas carpetas.
    Unmark(Vec<PathBuf>),
}

/// Programa aislado y lo que puede escribir.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RunSpec {
    /// Carpetas escribibles (con herencia).
    pub dirs: Vec<PathBuf>,
    /// Archivos sueltos escribibles.
    pub files: Vec<PathBuf>,
    pub limits: Limits,
    /// Programa y argumentos (el primero es el programa).
    pub program: Vec<String>,
}

/// Error al leer los argumentos del envoltorio.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum ArgError {
    #[error("falta el valor de {0}")]
    MissingValue(String),
    #[error("valor inválido para {0}: {1}")]
    BadValue(String, String),
    #[error("opción desconocida: {0}")]
    Unknown(String),
    #[error("falta el programa después de --")]
    NoProgram,
}

/// Argumentos para `kuntur-hook.exe` (sin el ejecutable): `aislar --escribir D… -- programa args…`.
pub fn wrapper_args(spec: &RunSpec) -> Vec<String> {
    let mut out = vec![crate::SUBCOMMAND.to_string()];
    for d in &spec.dirs {
        out.push("--escribir".into());
        out.push(d.display().to_string());
    }
    for f in &spec.files {
        out.push("--archivo".into());
        out.push(f.display().to_string());
    }
    if let Some(mb) = spec.limits.memory_mb {
        out.push("--memoria-mb".into());
        out.push(mb.to_string());
    }
    if let Some(cpu) = spec.limits.cpu_percent {
        out.push("--cpu".into());
        out.push(cpu.to_string());
    }
    out.push("--".into());
    out.extend(spec.program.iter().cloned());
    out
}

/// Lee los argumentos que siguen a `aislar`.
pub fn parse_args(args: &[String]) -> Result<Request, ArgError> {
    let mut spec = RunSpec::default();
    let mut unmark: Vec<PathBuf> = Vec::new();
    let mut it = args.iter();
    while let Some(arg) = it.next() {
        let mut value = || it.next().cloned().ok_or_else(|| ArgError::MissingValue(arg.clone()));
        match arg.as_str() {
            "--escribir" => spec.dirs.push(PathBuf::from(value()?)),
            "--archivo" => spec.files.push(PathBuf::from(value()?)),
            "--quitar" => unmark.push(PathBuf::from(value()?)),
            "--memoria-mb" => {
                let v = value()?;
                let mb = v.parse::<u32>().ok().filter(|m| *m > 0);
                spec.limits.memory_mb = Some(mb.ok_or_else(|| ArgError::BadValue(arg.clone(), v))?);
            }
            "--cpu" => {
                let v = value()?;
                let pct = v.parse::<u8>().ok().filter(|p| (1..=100).contains(p));
                spec.limits.cpu_percent = Some(pct.ok_or_else(|| ArgError::BadValue(arg.clone(), v))?);
            }
            "--" => {
                spec.program = it.cloned().collect();
                break;
            }
            other => return Err(ArgError::Unknown(other.to_string())),
        }
    }
    if !unmark.is_empty() {
        return Ok(Request::Unmark(unmark));
    }
    if spec.program.is_empty() {
        return Err(ArgError::NoProgram);
    }
    Ok(Request::Run(spec))
}

/// Un argumento con las comillas que entiende `CommandLineToArgvW` (y el CRT de C/Rust/Node): las
/// barras invertidas solo se duplican antes de una comilla.
pub fn quote_arg(arg: &str) -> String {
    if !arg.is_empty() && !arg.contains([' ', '\t', '\n', '\u{b}', '"']) {
        return arg.to_string();
    }
    let mut out = String::with_capacity(arg.len() + 2);
    out.push('"');
    let mut backslashes = 0usize;
    for c in arg.chars() {
        match c {
            '\\' => backslashes += 1,
            '"' => {
                out.extend(std::iter::repeat_n('\\', backslashes * 2 + 1));
                out.push('"');
                backslashes = 0;
            }
            c => {
                out.extend(std::iter::repeat_n('\\', backslashes));
                out.push(c);
                backslashes = 0;
            }
        }
    }
    out.extend(std::iter::repeat_n('\\', backslashes * 2));
    out.push('"');
    out
}

/// Línea de comandos de Windows para `CreateProcess`.
pub fn join_command_line(program: &[String]) -> String {
    program.iter().map(|a| quote_arg(a)).collect::<Vec<_>>().join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn s(v: &[&str]) -> Vec<String> {
        v.iter().map(ToString::to_string).collect()
    }

    #[test]
    fn ida_y_vuelta_de_los_argumentos() {
        let spec = RunSpec {
            dirs: vec![PathBuf::from(r"D:\mi proyecto"), PathBuf::from(r"C:\Users\Ana\.claude")],
            files: vec![PathBuf::from(r"C:\Users\Ana\.claude.json")],
            limits: Limits {
                memory_mb: Some(2048),
                cpu_percent: Some(50),
            },
            program: s(&["pwsh.exe", "-NoLogo", "--", "-x"]),
        };
        let args = wrapper_args(&spec);
        assert_eq!(args[0], "aislar");
        assert_eq!(parse_args(&args[1..]), Ok(Request::Run(spec)));
    }

    #[test]
    fn quitar_marcas() {
        assert_eq!(
            parse_args(&s(&["--quitar", r"D:\a", "--quitar", r"D:\b"])),
            Ok(Request::Unmark(vec![PathBuf::from(r"D:\a"), PathBuf::from(r"D:\b")]))
        );
    }

    #[test]
    fn errores_de_argumentos() {
        assert_eq!(
            parse_args(&s(&["--escribir"])),
            Err(ArgError::MissingValue("--escribir".into()))
        );
        assert_eq!(parse_args(&s(&["--escribir", r"D:\a"])), Err(ArgError::NoProgram));
        assert_eq!(parse_args(&s(&["--escribir", r"D:\a", "--"])), Err(ArgError::NoProgram));
        assert_eq!(parse_args(&s(&["--nada"])), Err(ArgError::Unknown("--nada".into())));
        assert!(matches!(
            parse_args(&s(&["--cpu", "0", "--", "x"])),
            Err(ArgError::BadValue(..))
        ));
        assert!(matches!(
            parse_args(&s(&["--cpu", "101", "--", "x"])),
            Err(ArgError::BadValue(..))
        ));
        assert!(matches!(
            parse_args(&s(&["--memoria-mb", "mucho", "--", "x"])),
            Err(ArgError::BadValue(..))
        ));
    }

    #[test]
    fn limites_desde_la_configuracion() {
        assert_eq!(Limits::from_settings(0, 0), Limits::default());
        assert_eq!(
            Limits::from_settings(1024, 250),
            Limits {
                memory_mb: Some(1024),
                cpu_percent: Some(100)
            }
        );
    }

    #[test]
    fn comillas_de_windows() {
        assert_eq!(quote_arg("claude"), "claude");
        assert_eq!(quote_arg(""), "\"\"");
        assert_eq!(quote_arg("hola mundo"), "\"hola mundo\"");
        assert_eq!(quote_arg(r"C:\Program Files\"), r#""C:\Program Files\\""#);
        assert_eq!(quote_arg(r#"di "hola""#), r#""di \"hola\"""#);
        assert_eq!(quote_arg(r#"a\"b"#), r#""a\\\"b""#);
        assert_eq!(quote_arg(r"C:\sin\espacios"), r"C:\sin\espacios");
        assert_eq!(
            join_command_line(&s(&["pwsh.exe", "-Command", "Write-Host 'hola'"])),
            r#"pwsh.exe -Command "Write-Host 'hola'""#
        );
    }
}

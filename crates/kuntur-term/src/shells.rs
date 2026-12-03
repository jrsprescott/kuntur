//! Shells que se pueden abrir en una sesión: PowerShell 7, Windows PowerShell, cmd, Git Bash y cada
//! distribución de WSL. El shell de una sesión se guarda como **una línea de comando** (texto en
//! `config.toml`, como antes): `wsl.exe -d Ubuntu`, `"C:\Program Files\Git\bin\bash.exe" --login -i`.
//! Las rutas con espacios van entre comillas; una ruta vieja sin comillas que existe se acepta tal
//! cual.

use std::path::{Path, PathBuf};

/// Un shell para elegir: nombre para mostrar y línea de comando a guardar.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ShellChoice {
    pub label: String,
    pub command: String,
}

/// Parte una línea de comando en palabras: separa por espacios, salvo entre comillas dobles.
pub fn split_command_line(line: &str) -> Vec<String> {
    let mut words = Vec::new();
    let mut word = String::new();
    let mut quoted = false;
    let mut started = false;
    for c in line.chars() {
        match c {
            '"' => {
                quoted = !quoted;
                started = true;
            }
            c if c.is_whitespace() && !quoted => {
                if started {
                    words.push(std::mem::take(&mut word));
                    started = false;
                }
            }
            c => {
                word.push(c);
                started = true;
            }
        }
    }
    if started {
        words.push(word);
    }
    words
}

/// Una palabra para una línea de comando: entre comillas si tiene espacios.
fn quote(word: &str) -> String {
    if word.contains(char::is_whitespace) {
        format!("\"{word}\"")
    } else {
        word.to_string()
    }
}

/// Programa y argumentos de una línea de comando. Si la línea entera (sin comillas) es un archivo
/// que existe, es un programa sin argumentos (configuraciones anteriores: rutas con espacios sin
/// comillas).
pub fn program_and_args(line: &str, is_file: impl Fn(&Path) -> bool) -> (String, Vec<String>) {
    let whole = line.trim().trim_matches('"');
    if whole.contains(char::is_whitespace) && is_file(Path::new(whole)) {
        return (whole.to_string(), Vec::new());
    }
    let mut words = split_command_line(line).into_iter();
    let program = words.next().unwrap_or_default();
    (program, words.collect())
}

/// Distribuciones de `wsl.exe -l -q` (sale en UTF-16LE). Sin las internas de Docker Desktop.
pub fn parse_wsl_list(raw: &[u8]) -> Vec<String> {
    let units: Vec<u16> = raw.as_chunks::<2>().0.iter().map(|b| u16::from_le_bytes(*b)).collect();
    String::from_utf16_lossy(&units)
        .lines()
        .map(|l| l.trim_matches(|c: char| c.is_whitespace() || c == '\u{feff}' || c == '\0'))
        .filter(|l| !l.is_empty() && !l.starts_with("docker-desktop"))
        .map(str::to_string)
        .collect()
}

/// Dónde buscar cada shell (inyectable para las pruebas).
pub struct Probe<'a> {
    /// ¿Está el ejecutable en el `PATH`?
    pub in_path: &'a dyn Fn(&str) -> bool,
    pub is_file: &'a dyn Fn(&Path) -> bool,
    /// `C:\Program Files`.
    pub program_files: Option<PathBuf>,
    pub wsl: Vec<String>,
}

/// Las funciones de búsqueda no se pueden mostrar: solo los datos.
impl std::fmt::Debug for Probe<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Probe")
            .field("program_files", &self.program_files)
            .field("wsl", &self.wsl)
            .finish_non_exhaustive()
    }
}

/// Los shells instalados, en el orden del menú.
pub fn available_shells(probe: &Probe<'_>) -> Vec<ShellChoice> {
    let mut out = Vec::new();
    let mut add = |label: &str, command: String| {
        out.push(ShellChoice {
            label: label.to_string(),
            command,
        });
    };
    let installed = |sub: &str| {
        probe
            .program_files
            .as_ref()
            .map(|pf| pf.join(sub))
            .filter(|p| (probe.is_file)(p))
    };
    if (probe.in_path)("pwsh.exe") {
        add("PowerShell 7", "pwsh.exe".into());
    } else if let Some(p) = installed(r"PowerShell\7\pwsh.exe") {
        add("PowerShell 7", quote(&p.to_string_lossy()));
    }
    if (probe.in_path)("powershell.exe") {
        add("Windows PowerShell", "powershell.exe".into());
    }
    if (probe.in_path)("cmd.exe") {
        add("cmd", "cmd.exe".into());
    }
    if let Some(p) = installed(r"Git\bin\bash.exe") {
        add("Git Bash", format!("{} --login -i", quote(&p.to_string_lossy())));
    }
    for distro in &probe.wsl {
        add(&format!("WSL: {distro}"), format!("wsl.exe -d {}", quote(distro)));
    }
    out
}

/// Los shells instalados en esta PC (lento: puede ejecutar `wsl.exe`; llamarlo en segundo plano).
pub fn detect_shells() -> Vec<ShellChoice> {
    let in_path = |exe: &str| in_path(exe);
    let is_file = |p: &Path| p.is_file();
    let probe = Probe {
        in_path: &in_path,
        is_file: &is_file,
        program_files: std::env::var_os("ProgramFiles").map(PathBuf::from),
        wsl: wsl_distros(),
    };
    let mut shells = available_shells(&probe);
    // Linux/Mac: el shell del usuario y los habituales que estén instalados.
    if !cfg!(windows) {
        for name in ["bash", "zsh", "fish", "nu"] {
            if in_path(name) {
                shells.push(ShellChoice {
                    label: name.to_string(),
                    command: name.to_string(),
                });
            }
        }
    }
    shells
}

fn in_path(exe: &str) -> bool {
    std::env::var_os("PATH").is_some_and(|p| std::env::split_paths(&p).any(|d| d.join(exe).is_file()))
}

/// Distribuciones de WSL instaladas (vacío si WSL no está).
#[cfg(windows)]
fn wsl_distros() -> Vec<String> {
    use std::os::windows::process::CommandExt;
    /// Sin ventana de consola: Kuntur es una app de ventana.
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    if !in_path("wsl.exe") {
        return Vec::new();
    }
    match std::process::Command::new("wsl.exe")
        .args(["-l", "-q"])
        .creation_flags(CREATE_NO_WINDOW)
        .output()
    {
        Ok(out) if out.status.success() => parse_wsl_list(&out.stdout),
        _ => Vec::new(),
    }
}

#[cfg(not(windows))]
fn wsl_distros() -> Vec<String> {
    Vec::new()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(windows)]
    #[test]
    fn en_esta_pc_hay_cmd_y_windows_powershell() {
        let found: Vec<String> = detect_shells().into_iter().map(|s| s.command).collect();
        assert!(found.iter().any(|c| c == "cmd.exe"), "{found:?}");
        assert!(found.iter().any(|c| c == "powershell.exe"), "{found:?}");
    }

    #[test]
    fn partir_respeta_las_comillas() {
        assert_eq!(split_command_line("wsl.exe -d Ubuntu"), ["wsl.exe", "-d", "Ubuntu"]);
        assert_eq!(
            split_command_line(r#""C:\Program Files\Git\bin\bash.exe" --login -i"#),
            [r"C:\Program Files\Git\bin\bash.exe", "--login", "-i"]
        );
        assert_eq!(split_command_line("  cmd.exe  "), ["cmd.exe"]);
        assert!(split_command_line("   ").is_empty());
    }

    #[test]
    fn ruta_vieja_sin_comillas() {
        let bash = r"C:\Program Files\Git\bin\bash.exe";
        let exists = |p: &Path| p == Path::new(bash);
        assert_eq!(program_and_args(bash, exists), (bash.to_string(), Vec::new()));
        assert_eq!(
            program_and_args("wsl.exe -d Debian", exists),
            ("wsl.exe".to_string(), vec!["-d".to_string(), "Debian".to_string()])
        );
    }

    #[test]
    fn lista_de_wsl_en_utf16() {
        let text = "\u{feff}Ubuntu-24.04\r\ndocker-desktop\r\nDebian\r\n\r\n";
        let raw: Vec<u8> = text.encode_utf16().flat_map(u16::to_le_bytes).collect();
        assert_eq!(parse_wsl_list(&raw), ["Ubuntu-24.04", "Debian"]);
        assert!(parse_wsl_list(b"").is_empty());
    }

    #[test]
    fn shells_instalados_en_orden() {
        let git = PathBuf::from(r"C:\Program Files\Git\bin\bash.exe");
        let in_path = |exe: &str| matches!(exe, "pwsh.exe" | "powershell.exe" | "cmd.exe");
        let is_file = |p: &Path| p == git;
        let probe = Probe {
            in_path: &in_path,
            is_file: &is_file,
            program_files: Some(PathBuf::from(r"C:\Program Files")),
            wsl: vec!["Ubuntu".into()],
        };
        let got: Vec<(String, String)> = available_shells(&probe)
            .into_iter()
            .map(|s| (s.label, s.command))
            .collect();
        assert_eq!(
            got,
            [
                ("PowerShell 7".to_string(), "pwsh.exe".to_string()),
                ("Windows PowerShell".to_string(), "powershell.exe".to_string()),
                ("cmd".to_string(), "cmd.exe".to_string()),
                (
                    "Git Bash".to_string(),
                    r#""C:\Program Files\Git\bin\bash.exe" --login -i"#.to_string()
                ),
                ("WSL: Ubuntu".to_string(), "wsl.exe -d Ubuntu".to_string()),
            ]
        );
    }

    #[test]
    fn powershell_7_fuera_del_path() {
        let pwsh = PathBuf::from(r"C:\Program Files\PowerShell\7\pwsh.exe");
        let in_path = |exe: &str| exe == "cmd.exe";
        let is_file = |p: &Path| p == pwsh;
        let probe = Probe {
            in_path: &in_path,
            is_file: &is_file,
            program_files: Some(PathBuf::from(r"C:\Program Files")),
            wsl: Vec::new(),
        };
        let first = &available_shells(&probe)[0];
        assert_eq!(first.label, "PowerShell 7");
        assert_eq!(first.command, r#""C:\Program Files\PowerShell\7\pwsh.exe""#);
    }
}

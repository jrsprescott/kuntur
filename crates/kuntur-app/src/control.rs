//! Fase 3 · CLI / API local (lógica pura): lo que Kuntur hace con los pedidos de
//! `kuntur-hook <subcomando>` (protocolo en `kuntur_hook::ctl`). La vista y los enganches están en
//! `workspace/control_view.rs`.

use kuntur_hook::ctl::SessionRef;
use kuntur_term::shells::{ShellChoice, split_command_line};
use serde_json::{Value, json};

/// Una sesión tal como la muestra `kuntur list`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SessionInfo {
    pub id: u64,
    pub name: String,
    pub cwd: Option<String>,
    /// Shell (nombre para mostrar).
    pub shell: String,
    /// Agente que corre en su terminal principal (id del catálogo).
    pub agent: Option<String>,
    pub active: bool,
    pub remote: bool,
    /// Insignia puesta por la CLI.
    pub badge: Option<String>,
}

/// `kuntur list`: las sesiones en el orden de las pestañas, con su número (1, 2…).
pub fn list_json(sessions: &[SessionInfo]) -> Value {
    Value::Array(
        sessions
            .iter()
            .enumerate()
            .map(|(i, s)| {
                json!({
                    "number": i + 1,
                    "id": s.id,
                    "name": s.name,
                    "cwd": s.cwd,
                    "shell": s.shell,
                    "agent": s.agent,
                    "active": s.active,
                    "remote": s.remote,
                    "badge": s.badge,
                })
            })
            .collect(),
    )
}

/// Id de la sesión pedida entre `ids` (en el orden de las pestañas).
pub fn resolve(target: SessionRef, ids: &[u64]) -> Option<u64> {
    match target {
        SessionRef::Number(n) => n.checked_sub(1).and_then(|i| ids.get(i)).copied(),
        SessionRef::Id(id) => ids.contains(&id).then_some(id),
    }
}

/// Programa de una línea de comando de shell, sin carpeta ni extensión y en minúsculas
/// (`"C:\Program Files\Git\bin\bash.exe" --login -i` → `bash`).
fn program_stem(command: &str) -> String {
    let words = split_command_line(command);
    let program = words.first().map_or("", String::as_str);
    let file = program.rsplit(['\\', '/']).next().unwrap_or(program);
    let stem = file.rsplit_once('.').map_or(file, |(stem, _)| stem);
    stem.to_lowercase()
}

/// Shell que pide `--shell` entre los instalados: por su nombre exacto ("PowerShell 7", "cmd"),
/// por su programa (`pwsh`, `powershell`, `bash`, `wsl`) o por parte del nombre ("ubuntu").
/// Nunca un programa que Kuntur no detectó: la CLI no puede abrir un ejecutable cualquiera.
pub fn match_shell(query: &str, choices: &[ShellChoice]) -> Option<usize> {
    let q = query.trim().to_lowercase();
    if q.is_empty() {
        return None;
    }
    let q_stem = q.strip_suffix(".exe").unwrap_or(&q);
    choices
        .iter()
        .position(|c| c.label.to_lowercase() == q)
        .or_else(|| choices.iter().position(|c| program_stem(&c.command) == q_stem))
        .or_else(|| choices.iter().position(|c| c.label.to_lowercase().contains(&q)))
}

/// Texto de `send` para una terminal **sin** pegado entre corchetes (bracketed paste): ahí cada salto
/// de línea sería un Enter, así que se vuelven espacios. Con él, el texto va tal cual (un solo bloque).
pub fn flatten_lines(text: &str, bracketed: bool) -> String {
    if bracketed {
        return text.to_string();
    }
    text.split(['\r', '\n'])
        .filter(|l| !l.is_empty())
        .collect::<Vec<_>>()
        .join(" ")
}

/// ¿Texto oscuro sobre una insignia de este color (0xRRGGBB)? Sí si el color es claro (luminancia
/// relativa alta: amarillo, cian, verde claro); si no, texto blanco.
pub fn badge_text_dark(color: u32) -> bool {
    let channel = |shift: u32| {
        let c = f64::from((color >> shift) & 0xff) / 255.0;
        if c <= 0.039_28 {
            c / 12.92
        } else {
            ((c + 0.055) / 1.055).powf(2.4)
        }
    };
    let luminance = 0.2126 * channel(16) + 0.7152 * channel(8) + 0.0722 * channel(0);
    luminance > 0.35
}

/// Un proceso vigilado (`kuntur badge --pid`): se abre su handle al poner la insignia, así un PID
/// reutilizado por otro proceso no la mantiene viva. Se mira en cada lectura del monitor (cada 2 a
/// 5 s, sin hilos propios).
#[cfg(windows)]
#[derive(Debug)]
pub struct ProcessWatch(windows_sys::Win32::Foundation::HANDLE);

// SAFETY: el HANDLE es de este proceso y no está atado a un hilo; solo se consulta y se cierra.
#[cfg(windows)]
unsafe impl Send for ProcessWatch {}

#[cfg(windows)]
impl ProcessWatch {
    /// `None` si el proceso no existe (o no se puede abrir).
    pub fn open(pid: u32) -> Option<Self> {
        use windows_sys::Win32::System::Threading::{OpenProcess, PROCESS_SYNCHRONIZE};
        // SAFETY: sin precondiciones; con un PID inválido devuelve un handle nulo.
        let h = unsafe { OpenProcess(PROCESS_SYNCHRONIZE, 0, pid) };
        (!h.is_null()).then_some(Self(h))
    }

    /// ¿Sigue vivo?
    pub fn alive(&self) -> bool {
        use windows_sys::Win32::Foundation::WAIT_TIMEOUT;
        use windows_sys::Win32::System::Threading::WaitForSingleObject;
        // SAFETY: `self.0` es el handle abierto en `open` (con SYNCHRONIZE); espera 0 ms.
        unsafe { WaitForSingleObject(self.0, 0) == WAIT_TIMEOUT }
    }
}

#[cfg(windows)]
impl Drop for ProcessWatch {
    fn drop(&mut self) {
        // SAFETY: `self.0` es un handle válido abierto en `open` y solo se cierra aquí.
        unsafe { windows_sys::Win32::Foundation::CloseHandle(self.0) };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn shells() -> Vec<ShellChoice> {
        let s = |label: &str, command: &str| ShellChoice {
            label: label.into(),
            command: command.into(),
        };
        vec![
            s("PowerShell 7", "pwsh.exe"),
            s("Windows PowerShell", "powershell.exe"),
            s("cmd", "cmd.exe"),
            s("Git Bash", r#""C:\Program Files\Git\bin\bash.exe" --login -i"#),
            s("WSL: Ubuntu", "wsl.exe -d Ubuntu"),
        ]
    }

    #[test]
    fn elige_el_shell_por_nombre_programa_o_parte() {
        let all = shells();
        assert_eq!(match_shell("cmd", &all), Some(2));
        assert_eq!(match_shell("pwsh", &all), Some(0));
        assert_eq!(match_shell("powershell", &all), Some(1));
        assert_eq!(match_shell("PowerShell 7", &all), Some(0));
        assert_eq!(match_shell("bash.exe", &all), Some(3));
        assert_eq!(match_shell("ubuntu", &all), Some(4));
        assert_eq!(match_shell("wsl", &all), Some(4));
    }

    #[test]
    fn no_abre_programas_que_kuntur_no_detecto() {
        let all = shells();
        assert_eq!(match_shell(r"C:\malo.exe", &all), None);
        assert_eq!(match_shell("python", &all), None);
        assert_eq!(match_shell("  ", &all), None);
    }

    #[test]
    fn resuelve_numero_de_pestana_e_id() {
        let ids = [7, 3, 9];
        assert_eq!(resolve(SessionRef::Number(1), &ids), Some(7));
        assert_eq!(resolve(SessionRef::Number(3), &ids), Some(9));
        assert_eq!(resolve(SessionRef::Number(4), &ids), None);
        assert_eq!(resolve(SessionRef::Number(0), &ids), None);
        assert_eq!(resolve(SessionRef::Id(3), &ids), Some(3));
        assert_eq!(resolve(SessionRef::Id(4), &ids), None);
    }

    #[test]
    fn sin_bracketed_paste_los_saltos_son_espacios() {
        assert_eq!(flatten_lines("git add .\ngit commit", false), "git add . git commit");
        assert_eq!(flatten_lines("a\r\n\r\nb", false), "a b");
        assert_eq!(flatten_lines("a\nb", true), "a\nb");
    }

    #[cfg(windows)]
    #[test]
    fn vigila_si_el_proceso_sigue_vivo() {
        let me = ProcessWatch::open(std::process::id()).expect("el propio proceso existe");
        assert!(me.alive());
        let mut child = std::process::Command::new("cmd.exe")
            .args(["/c", "exit"])
            .spawn()
            .expect("cmd.exe existe en Windows");
        let watch = ProcessWatch::open(child.id()).expect("recién lanzado");
        let _ = child.wait();
        assert!(!watch.alive());
    }

    #[test]
    fn texto_legible_sobre_la_insignia() {
        assert!(badge_text_dark(0x00e8_b730), "amarillo: texto oscuro");
        assert!(badge_text_dark(0x00ff_ffff));
        assert!(!badge_text_dark(0x00e5_484d), "rojo: texto blanco");
        assert!(!badge_text_dark(0x004e_a1ff), "azul: texto blanco");
        assert!(!badge_text_dark(0));
    }

    #[test]
    fn la_lista_numera_desde_uno() {
        let list = list_json(&[
            SessionInfo {
                id: 4,
                name: "api".into(),
                active: true,
                ..SessionInfo::default()
            },
            SessionInfo {
                id: 8,
                name: "web".into(),
                badge: Some("tests".into()),
                ..SessionInfo::default()
            },
        ]);
        assert_eq!(list[0]["number"], 1);
        assert_eq!(list[0]["id"], 4);
        assert_eq!(list[0]["active"], true);
        assert_eq!(list[1]["number"], 2);
        assert_eq!(list[1]["badge"], "tests");
        assert!(list[1]["cwd"].is_null());
    }
}

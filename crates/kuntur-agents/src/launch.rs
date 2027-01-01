//! Línea que se escribe en la terminal para abrir un agente ("clic en un agente instalado", §3):
//! el comando y sus argumentos con comillas seguras según el shell de la sesión.

/// Familia del shell que recibe la línea.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ShellFlavor {
    /// PowerShell 7 o Windows PowerShell (el predeterminado de Kuntur).
    PowerShell,
    Cmd,
    /// bash, zsh, sh, WSL…
    Posix,
}

impl ShellFlavor {
    /// Según el programa del shell (`None` = el predeterminado, PowerShell).
    pub fn from_program(program: Option<&str>) -> Self {
        let Some(program) = program else {
            return ShellFlavor::PowerShell;
        };
        match program_stem(program).to_ascii_lowercase().as_str() {
            "pwsh" | "powershell" => ShellFlavor::PowerShell,
            "cmd" => ShellFlavor::Cmd,
            _ => ShellFlavor::Posix,
        }
    }
}

/// Nombre del ejecutable de la línea de comando de un shell, sin carpeta ni `.exe`:
/// `"C:\Program Files\Git\bin\bash.exe" --login -i` → `bash`, `wsl.exe -d Debian` → `wsl`. Una ruta
/// sin comillas que termina en `.exe` (configuraciones anteriores) se toma entera.
pub fn program_stem(line: &str) -> &str {
    let line = line.trim();
    let program = if let Some(rest) = line.strip_prefix('"') {
        rest.split('"').next().unwrap_or(rest)
    } else if line.to_ascii_lowercase().ends_with(".exe") {
        line
    } else {
        line.split_whitespace().next().unwrap_or(line)
    };
    let file = program.rsplit(['\\', '/']).next().unwrap_or(program);
    match file.len().checked_sub(4) {
        Some(i) if file.is_char_boundary(i) && file[i..].eq_ignore_ascii_case(".exe") => &file[..i],
        _ => file,
    }
}

/// Comando + argumentos listos para escribir (sin el Enter). Lo que no es un "token simple" va
/// entre comillas, para que el shell no interprete nada (variables, `;`, `&`, `|`…).
pub fn launch_line(command: &str, args: &[String], shell: ShellFlavor) -> String {
    let program = quote(command, shell);
    let mut parts = Vec::with_capacity(args.len() + 2);
    // En PowerShell, un programa entre comillas es solo un texto: hace falta `&` para ejecutarlo.
    if shell == ShellFlavor::PowerShell && program != command {
        parts.push("&".to_string());
    }
    parts.push(program);
    parts.extend(args.iter().map(|a| quote(a, shell)));
    parts.join(" ")
}

/// Argumentos para abrir el agente `id` con un encargo ya escrito, o `None` si no se sabe cómo. El
/// texto queda en una línea, sin guiones al comienzo (no es una opción) y con las comillas dobles
/// como tipográficas: Windows `PowerShell` 5 las pierde al pasarlas a un programa.
pub fn prompt_args(id: &str, prompt: &str) -> Option<Vec<String>> {
    let text = prompt
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .replace('"', "”");
    let text = text.trim_start_matches(['-', ' ']).to_string();
    if text.is_empty() {
        return None;
    }
    match id {
        "claude" | "codex" | "droid" => Some(vec![text]),
        "gemini" | "qwen" | "copilot" => Some(vec!["-i".into(), text]),
        "opencode" => Some(vec!["--prompt".into(), text]),
        _ => None,
    }
}

fn is_plain(text: &str, extra: &str) -> bool {
    !text.is_empty()
        && text
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || "-_./\\:".contains(c) || extra.contains(c))
}

/// Un argumento listo para el shell: tal cual si es un "token simple"; si no, entre comillas.
pub fn quote_arg(text: &str, shell: ShellFlavor) -> String {
    quote(text, shell)
}

fn quote(text: &str, shell: ShellFlavor) -> String {
    match shell {
        ShellFlavor::PowerShell if is_plain(text, "=") => text.to_string(),
        // Entre comillas simples PowerShell no expande nada; la comilla simple se duplica.
        // También las tipográficas: PowerShell las toma por comillas simples.
        ShellFlavor::PowerShell => {
            let mut out = String::with_capacity(text.len() + 2);
            out.push('\'');
            for c in text.chars() {
                out.push(c);
                if matches!(c, '\'' | '‘' | '’' | '‚' | '‛') {
                    out.push(c);
                }
            }
            out.push('\'');
            out
        }
        ShellFlavor::Cmd if is_plain(text, "+@") => text.to_string(),
        // cmd no tiene escape para `"` dentro de comillas: se quita. `%VAR%` se sigue expandiendo
        // en la línea interactiva (cmd no permite evitarlo); es raro en argumentos de agentes.
        ShellFlavor::Cmd => format!("\"{}\"", text.replace('"', "")),
        ShellFlavor::Posix if is_plain(text, "=+@,%") => text.to_string(),
        ShellFlavor::Posix => format!("'{}'", text.replace('\'', r"'\''")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(a: &[&str]) -> Vec<String> {
        a.iter().map(std::string::ToString::to_string).collect()
    }

    #[test]
    fn encargo_como_argumento() {
        let args = prompt_args("claude", "--peligro  arregla\n\"el total\"").unwrap();
        assert_eq!(args, ["peligro arregla ”el total”"]);
        assert_eq!(prompt_args("gemini", "hola").unwrap(), ["-i", "hola"]);
        assert_eq!(prompt_args("claude", " \n "), None);
        assert_eq!(prompt_args("desconocido", "hola"), None);
    }

    /// Una comilla tipográfica no puede cerrar el texto en PowerShell.
    #[test]
    fn comillas_tipograficas_en_powershell() {
        let line = launch_line("claude", &["d’accord; calc".into()], ShellFlavor::PowerShell);
        assert_eq!(line, "claude 'd’’accord; calc'");
    }

    #[test]
    fn familia_del_shell() {
        assert_eq!(ShellFlavor::from_program(None), ShellFlavor::PowerShell);
        assert_eq!(ShellFlavor::from_program(Some("pwsh.exe")), ShellFlavor::PowerShell);
        assert_eq!(
            ShellFlavor::from_program(Some(r"C:\Windows\System32\WindowsPowerShell\v1.0\PowerShell.exe")),
            ShellFlavor::PowerShell
        );
        assert_eq!(ShellFlavor::from_program(Some("cmd.exe")), ShellFlavor::Cmd);
        assert_eq!(ShellFlavor::from_program(Some("wsl.exe")), ShellFlavor::Posix);
        assert_eq!(ShellFlavor::from_program(Some("/bin/bash")), ShellFlavor::Posix);
        // Líneas de comando del menú de shells: ruta entre comillas y argumentos.
        let pwsh7 = r#""C:\Program Files\PowerShell\7\pwsh.exe""#;
        assert_eq!(ShellFlavor::from_program(Some(pwsh7)), ShellFlavor::PowerShell);
        assert_eq!(
            ShellFlavor::from_program(Some("powershell.exe -NoProfile")),
            ShellFlavor::PowerShell
        );
        assert_eq!(ShellFlavor::from_program(Some("cmd.exe /k")), ShellFlavor::Cmd);
        assert_eq!(ShellFlavor::from_program(Some("wsl.exe -d Debian")), ShellFlavor::Posix);
    }

    #[test]
    fn comandos_simples_sin_comillas() {
        assert_eq!(launch_line("claude", &[], ShellFlavor::PowerShell), "claude");
        assert_eq!(
            launch_line(
                "codex",
                &args(&["--model", "gpt-5", "-c", "x=1"]),
                ShellFlavor::PowerShell
            ),
            "codex --model gpt-5 -c x=1"
        );
        assert_eq!(
            launch_line("antigravity", &args(&["."]), ShellFlavor::Cmd),
            "antigravity ."
        );
    }

    #[test]
    fn powershell_comillas_y_ampersand() {
        assert_eq!(
            launch_line(
                r"C:\Program Files\Agente\agente.exe",
                &args(&["hola mundo"]),
                ShellFlavor::PowerShell
            ),
            r"& 'C:\Program Files\Agente\agente.exe' 'hola mundo'"
        );
        // Nada se expande ni se encadena.
        assert_eq!(
            launch_line(
                "aider",
                &args(&["$env:SECRETO", "a;b", "it's"]),
                ShellFlavor::PowerShell
            ),
            "aider '$env:SECRETO' 'a;b' 'it''s'"
        );
    }

    #[test]
    fn cmd_y_posix() {
        assert_eq!(
            launch_line(r"C:\Program Files\a.exe", &args(&["x & y", "q\"t"]), ShellFlavor::Cmd),
            r#""C:\Program Files\a.exe" "x & y" "qt""#
        );
        assert_eq!(
            launch_line("aider", &args(&["$HOME", "it's", "--x=1"]), ShellFlavor::Posix),
            r"aider '$HOME' 'it'\''s' --x=1"
        );
        assert_eq!(launch_line("aider", &args(&[""]), ShellFlavor::Posix), "aider ''");
    }
}

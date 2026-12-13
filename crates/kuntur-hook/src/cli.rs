//! Fase 3 · Subcomandos de `kuntur-hook.exe` para controlar Kuntur desde scripts y agentes
//! (`new-session`, `send`, `notify`, `badge`, `list`). Aquí solo la lógica pura: leer los
//! argumentos y elegir la instancia de Kuntur; el envío está en `main.rs` (ver `docs/cli.md`).

use crate::ctl::{Op, SessionRef};

/// Ayuda completa (`kuntur-hook help`).
pub const USAGE: &str = "\
Controla Kuntur desde scripts y agentes (docs/cli.md).

Uso: kuntur-hook <subcomando> [opciones]

  new-session [--dir D] [--shell S] [--agent A]
        Abre una pestaña nueva (shell y agente entre los que Kuntur conoce). Escribe su número e id.
  send (--session N | --id ID) [--enter] TEXTO
        Escribe TEXTO en la terminal de esa sesión. Sin --enter no se ejecuta: queda escrito.
        TEXTO = - lo lee de la entrada estándar.
  notify [--title T] MENSAJE
        Aviso flotante dentro de Kuntur.
  badge --text T [--color C] [--pid P] [--session N | --id ID]
        Insignia en la pestaña de la terminal que lo llama (o la indicada). Con --pid se borra sola
        cuando ese proceso termina. Colores: #rrggbb, rojo, verde, azul, amarillo, naranja,
        morado, rosa, cian, gris.
  badge --clear [--session N | --id ID]
        Quita la insignia.
  list
        Sesiones abiertas en JSON.

Opción común: --kuntur PID elige la instancia de Kuntur si hay varias abiertas.
";

/// Subcomandos que entiende la CLI (lo demás es el gancho de Claude Code).
pub const SUBCOMMANDS: [&str; 7] = ["new-session", "send", "notify", "badge", "list", "help", "--help"];

/// ¿El primer argumento es un subcomando de la CLI?
pub fn is_cli(first: &str) -> bool {
    SUBCOMMANDS.contains(&first) || first == "-h"
}

/// Lo que pide la línea de comando.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Cli {
    Help,
    Run {
        op: Op,
        /// `--kuntur PID`.
        instance: Option<u32>,
        /// El texto (de `send` o `notify`) es `-`: se lee de la entrada estándar.
        stdin_text: bool,
    },
}

/// Error en los argumentos.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum CliError {
    #[error("falta el subcomando")]
    NoCommand,
    #[error("subcomando desconocido: {0}")]
    UnknownCommand(String),
    #[error("opción desconocida para {command}: {option}")]
    UnknownOption { command: &'static str, option: String },
    #[error("falta el valor de {0}")]
    MissingValue(String),
    #[error("valor inválido para {option}: {value}")]
    BadValue { option: String, value: String },
    #[error("{0} no lleva argumentos sueltos")]
    UnexpectedArgument(&'static str),
    #[error("falta el texto")]
    MissingText,
    #[error("send necesita --session N o --id ID")]
    MissingSession,
    #[error("usa --session o --id, no los dos")]
    BothSessions,
    #[error("badge necesita --text T o --clear")]
    BadgeWhat,
    #[error("--clear no va con --text, --color ni --pid")]
    ClearWithText,
    #[error("Kuntur no está abierto")]
    NotRunning,
    #[error("hay varias instancias de Kuntur abiertas ({0}): elige una con --kuntur PID")]
    Ambiguous(String),
}

/// Argumentos de un subcomando ya separados: opciones con valor, interruptores y sueltos.
#[derive(Default)]
struct Args {
    values: Vec<(String, String)>,
    flags: Vec<String>,
    loose: Vec<String>,
}

impl Args {
    fn value(&self, name: &str) -> Option<&str> {
        self.values
            .iter()
            .rev()
            .find(|(k, _)| k == name)
            .map(|(_, v)| v.as_str())
    }

    fn flag(&self, name: &str) -> bool {
        self.flags.iter().any(|f| f == name)
    }
}

/// Separa `rest`: `--opción valor`, `--opción=valor`, interruptores (`flags`) y argumentos sueltos.
/// `--` termina las opciones (lo que sigue es texto, aunque empiece con `-`).
fn split(command: &'static str, rest: &[String], with_value: &[&str], flags: &[&str]) -> Result<Args, CliError> {
    let mut out = Args::default();
    let mut it = rest.iter();
    while let Some(arg) = it.next() {
        if arg == "--" {
            out.loose.extend(it.by_ref().cloned());
            break;
        }
        if !arg.starts_with("--") {
            out.loose.push(arg.clone());
            continue;
        }
        let (name, inline) = match arg.split_once('=') {
            Some((n, v)) => (n, Some(v.to_string())),
            None => (arg.as_str(), None),
        };
        if name == "--kuntur" || with_value.contains(&name) {
            let value = match inline {
                Some(v) => v,
                None => it
                    .next()
                    .cloned()
                    .ok_or_else(|| CliError::MissingValue(name.to_string()))?,
            };
            out.values.push((name.to_string(), value));
        } else if flags.contains(&name) && inline.is_none() {
            out.flags.push(name.to_string());
        } else {
            return Err(CliError::UnknownOption {
                command,
                option: arg.clone(),
            });
        }
    }
    Ok(out)
}

fn number<T: std::str::FromStr>(args: &Args, option: &str) -> Result<Option<T>, CliError> {
    args.value(option)
        .map(|v| {
            v.trim().parse::<T>().map_err(|_| CliError::BadValue {
                option: option.to_string(),
                value: v.to_string(),
            })
        })
        .transpose()
}

/// `--session N` o `--id ID` (como mucho uno).
fn session(args: &Args) -> Result<Option<SessionRef>, CliError> {
    let n = number::<usize>(args, "--session")?;
    let id = number::<u64>(args, "--id")?;
    match (n, id) {
        (Some(_), Some(_)) => Err(CliError::BothSessions),
        (Some(n), None) => Ok(Some(SessionRef::Number(n))),
        (None, Some(id)) => Ok(Some(SessionRef::Id(id))),
        (None, None) => Ok(None),
    }
}

/// El texto suelto (varias palabras se unen con espacios). `-` = de la entrada estándar.
fn text(args: &Args) -> Result<(String, bool), CliError> {
    if args.loose.is_empty() {
        return Err(CliError::MissingText);
    }
    let joined = args.loose.join(" ");
    let stdin = joined == "-";
    Ok((if stdin { String::new() } else { joined }, stdin))
}

fn non_empty(v: Option<&str>) -> Option<String> {
    v.map(str::trim).filter(|s| !s.is_empty()).map(str::to_string)
}

/// Lee la línea de comando (sin el nombre del programa).
pub fn parse(args: &[String]) -> Result<Cli, CliError> {
    let Some((first, rest)) = args.split_first() else {
        return Err(CliError::NoCommand);
    };
    let (op, parsed, stdin_text) = match first.as_str() {
        "help" | "--help" | "-h" => return Ok(Cli::Help),
        "new-session" => {
            let a = split("new-session", rest, &["--dir", "--shell", "--agent"], &[])?;
            if !a.loose.is_empty() {
                return Err(CliError::UnexpectedArgument("new-session"));
            }
            let op = Op::NewSession {
                dir: non_empty(a.value("--dir")),
                shell: non_empty(a.value("--shell")),
                agent: non_empty(a.value("--agent")),
            };
            (op, a, false)
        }
        "send" => {
            let a = split("send", rest, &["--session", "--id"], &["--enter"])?;
            let session = session(&a)?.ok_or(CliError::MissingSession)?;
            let (text, stdin) = text(&a)?;
            let op = Op::Send {
                session,
                text,
                enter: a.flag("--enter"),
            };
            (op, a, stdin)
        }
        "notify" => {
            let a = split("notify", rest, &["--title"], &[])?;
            let (message, stdin) = text(&a)?;
            let op = Op::Notify {
                message,
                title: non_empty(a.value("--title")),
            };
            (op, a, stdin)
        }
        "badge" => {
            let a = split(
                "badge",
                rest,
                &["--text", "--color", "--pid", "--session", "--id"],
                &["--clear"],
            )?;
            if !a.loose.is_empty() {
                return Err(CliError::UnexpectedArgument("badge"));
            }
            let clear = a.flag("--clear");
            let text = a.value("--text").map(str::to_string);
            let color = non_empty(a.value("--color"));
            let pid = number::<u32>(&a, "--pid")?;
            if clear && (text.is_some() || color.is_some() || pid.is_some()) {
                return Err(CliError::ClearWithText);
            }
            if !clear && text.is_none() {
                return Err(CliError::BadgeWhat);
            }
            let op = Op::Badge {
                session: session(&a)?,
                text,
                color,
                pid,
            };
            (op, a, false)
        }
        "list" => {
            let a = split("list", rest, &[], &[])?;
            if !a.loose.is_empty() {
                return Err(CliError::UnexpectedArgument("list"));
            }
            (Op::List, a, false)
        }
        other => return Err(CliError::UnknownCommand(other.to_string())),
    };
    Ok(Cli::Run {
        op,
        instance: number::<u32>(&parsed, "--kuntur")?,
        stdin_text,
    })
}

/// PID de una instancia de Kuntur a partir del nombre de su pipe (`kuntur-1234`). Los pipes de
/// respuesta (`kuntur-cli-…`, `kuntur-guard-…`) no cuentan.
pub fn parse_instance(pipe_file_name: &str) -> Option<u32> {
    let digits = pipe_file_name.strip_prefix("kuntur-")?;
    if digits.is_empty() || !digits.chars().all(|c| c.is_ascii_digit()) {
        return None;
    }
    digits.parse().ok()
}

/// Pipe de la instancia a la que se le habla: la de `--kuntur PID`; si no, la de la terminal de
/// Kuntur desde la que se llama (`KUNTUR_PIPE`); si no, la única abierta.
pub fn pick_pipe(instance: Option<u32>, env_pipe: Option<&str>, found: &[u32]) -> Result<String, CliError> {
    if let Some(pid) = instance {
        return Ok(crate::pipe_name(pid));
    }
    if let Some(p) = env_pipe.filter(|p| !p.trim().is_empty()) {
        return Ok(p.to_string());
    }
    match found {
        [] => Err(CliError::NotRunning),
        [pid] => Ok(crate::pipe_name(*pid)),
        many => Err(CliError::Ambiguous(
            many.iter().map(u32::to_string).collect::<Vec<_>>().join(", "),
        )),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(line: &str) -> Vec<String> {
        line.split_whitespace().map(str::to_string).collect()
    }

    fn op(line: &str) -> Op {
        match parse(&args(line)) {
            Ok(Cli::Run { op, .. }) => op,
            other => panic!("no es un pedido: {other:?}"),
        }
    }

    #[test]
    fn sesion_nueva_con_sus_opciones() {
        assert_eq!(
            op("new-session --dir C:\\demo --shell pwsh --agent=claude"),
            Op::NewSession {
                dir: Some("C:\\demo".into()),
                shell: Some("pwsh".into()),
                agent: Some("claude".into()),
            }
        );
        assert_eq!(
            op("new-session"),
            Op::NewSession {
                dir: None,
                shell: None,
                agent: None
            }
        );
    }

    #[test]
    fn send_sin_enter_por_defecto() {
        assert_eq!(
            op("send --session 2 cargo test"),
            Op::Send {
                session: SessionRef::Number(2),
                text: "cargo test".into(),
                enter: false,
            }
        );
        assert_eq!(
            op("send --id 7 --enter ls"),
            Op::Send {
                session: SessionRef::Id(7),
                text: "ls".into(),
                enter: true,
            }
        );
    }

    #[test]
    fn send_necesita_sesion_y_texto() {
        assert_eq!(parse(&args("send hola")), Err(CliError::MissingSession));
        assert_eq!(parse(&args("send --session 1")), Err(CliError::MissingText));
        assert_eq!(parse(&args("send --session 1 --id 2 x")), Err(CliError::BothSessions));
        assert!(matches!(
            parse(&args("send --session dos x")),
            Err(CliError::BadValue { .. })
        ));
    }

    #[test]
    fn el_guion_lee_de_la_entrada_estandar() {
        assert_eq!(
            parse(&args("send --session 1 -")),
            Ok(Cli::Run {
                op: Op::Send {
                    session: SessionRef::Number(1),
                    text: String::new(),
                    enter: false
                },
                instance: None,
                stdin_text: true,
            })
        );
    }

    #[test]
    fn doble_guion_permite_texto_con_guiones() {
        assert_eq!(
            op("send --session 1 -- --version"),
            Op::Send {
                session: SessionRef::Number(1),
                text: "--version".into(),
                enter: false,
            }
        );
    }

    #[test]
    fn notify_con_titulo() {
        assert_eq!(
            op("notify --title Build listo"),
            Op::Notify {
                message: "listo".into(),
                title: Some("Build".into()),
            }
        );
        assert_eq!(parse(&args("notify")), Err(CliError::MissingText));
    }

    #[test]
    fn badge_poner_y_quitar() {
        assert_eq!(
            op("badge --text tests --color verde --pid 42"),
            Op::Badge {
                session: None,
                text: Some("tests".into()),
                color: Some("verde".into()),
                pid: Some(42),
            }
        );
        assert_eq!(
            op("badge --clear --session 3"),
            Op::Badge {
                session: Some(SessionRef::Number(3)),
                text: None,
                color: None,
                pid: None,
            }
        );
        assert_eq!(parse(&args("badge")), Err(CliError::BadgeWhat));
        assert_eq!(parse(&args("badge --clear --text x")), Err(CliError::ClearWithText));
    }

    #[test]
    fn opciones_desconocidas_y_valores_faltantes() {
        assert!(matches!(
            parse(&args("list --json")),
            Err(CliError::UnknownOption { .. })
        ));
        assert_eq!(
            parse(&args("new-session --dir")),
            Err(CliError::MissingValue("--dir".into()))
        );
        assert_eq!(parse(&args("borrar")), Err(CliError::UnknownCommand("borrar".into())));
        assert_eq!(parse(&[]), Err(CliError::NoCommand));
        assert_eq!(parse(&args("--help")), Ok(Cli::Help));
    }

    #[test]
    fn instancia_explicita() {
        assert!(matches!(
            parse(&args("list --kuntur 1234")),
            Ok(Cli::Run {
                op: Op::List,
                instance: Some(1234),
                ..
            })
        ));
    }

    #[test]
    fn reconoce_los_subcomandos() {
        assert!(is_cli("send"));
        assert!(is_cli("-h"));
        assert!(!is_cli("statusline"));
        assert!(!is_cli("enviar"));
    }

    #[test]
    fn solo_los_pipes_de_instancia_cuentan() {
        assert_eq!(parse_instance("kuntur-1234"), Some(1234));
        assert_eq!(parse_instance("kuntur-cli-1-2"), None);
        assert_eq!(parse_instance("kuntur-guard-1-2"), None);
        assert_eq!(parse_instance("kuntur-"), None);
        assert_eq!(parse_instance("otro-12"), None);
    }

    #[test]
    fn eleccion_de_la_instancia() {
        assert_eq!(pick_pipe(Some(5), Some("x"), &[1, 2]), Ok(crate::pipe_name(5)));
        assert_eq!(
            pick_pipe(None, Some(r"\\.\pipe\kuntur-9"), &[1, 2]),
            Ok(r"\\.\pipe\kuntur-9".into())
        );
        assert_eq!(pick_pipe(None, None, &[3]), Ok(crate::pipe_name(3)));
        assert_eq!(pick_pipe(None, None, &[]), Err(CliError::NotRunning));
        assert_eq!(
            pick_pipe(None, Some(" "), &[1, 2]),
            Err(CliError::Ambiguous("1, 2".into()))
        );
    }
}

//! Parseo de la línea de comando de tmux: opciones globales (`-V`, `-L`, `-S`…), varios comandos
//! separados por `;` y, de cada comando, sus banderas (agrupadas `-hP`, con el valor pegado `-t%1` o
//! aparte `-t %1`) y sus argumentos. Solo se entienden los comandos que usa Claude Code; los
//! cosméticos (`resize-pane`, `select-layout`, `set-option`…) se aceptan sin hacer nada.

use std::fmt;

use serde::{Deserialize, Serialize};

use crate::keys;

/// Panel al que apunta `-t`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Target {
    /// Sin `-t` (o uno que no se entiende): el panel de quien llama (`TMUX_PANE`).
    #[default]
    Current,
    /// `%N`, también dentro de `sesion:%N` o `sesion:ventana.%N`.
    Pane(u32),
    /// `sesion:ventana.N`: el N-ésimo panel de la ventana (desde 0).
    Index(usize),
}

/// Lee un destino de `-t`.
pub fn parse_target(s: &str) -> Target {
    let s = s.trim();
    if let Some(pos) = s.rfind('%') {
        let digits: String = s[pos + 1..].chars().take_while(char::is_ascii_digit).collect();
        return digits.parse().map_or(Target::Current, Target::Pane);
    }
    if let Some((_, after)) = s.rsplit_once('.')
        && !after.is_empty()
        && after.chars().all(|c| c.is_ascii_digit())
    {
        return after.parse().map_or(Target::Current, Target::Index);
    }
    Target::Current
}

/// `split-window` (o `new-window`, que Kuntur trata igual: una pestaña nueva).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Split {
    pub target: Target,
    /// `-c`: carpeta inicial.
    pub cwd: Option<String>,
    /// Comando del panel (los argumentos que siguen a las banderas, unidos con espacios).
    pub command: Option<String>,
    /// `-h`: al lado (si no, debajo). Kuntur abre una pestaña igual; se informa por si sirve.
    pub horizontal: bool,
    /// `-P`: imprimir el panel nuevo.
    pub print: bool,
    /// `-F`: formato de lo que se imprime.
    pub format: Option<String>,
    /// `-e NOMBRE=valor` (puede repetirse).
    pub env: Vec<(String, String)>,
    /// `-d`: no le da el foco al panel nuevo (Kuntur nunca se lo da).
    pub detached: bool,
    /// `-n` de `new-window`: nombre.
    pub name: Option<String>,
}

/// Un comando de tmux ya entendido.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Command {
    Split(Split),
    SendKeys {
        target: Target,
        keys: Vec<u8>,
    },
    ListPanes {
        target: Target,
        format: Option<String>,
    },
    KillPane {
        target: Target,
    },
    /// `display-message`; solo con `-p` se imprime algo.
    Display {
        target: Target,
        format: Option<String>,
        print: bool,
    },
    SelectPane {
        target: Target,
        title: Option<String>,
    },
    /// `has-session`: hay "servidor" si Kuntur responde.
    HasSession,
    /// Comando aceptado que no hace nada en Kuntur (el nombre, para los registros).
    Ignored(String),
}

/// Lo que pidió la línea de comando entera.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Invocation {
    /// `-V`: solo imprimir la versión.
    pub version: bool,
    pub commands: Vec<Command>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ParseError {
    UnknownCommand(String),
    /// Comando de tmux que Kuntur no ofrece (p. ej. `new-session`, `attach`).
    Unsupported(String),
    MissingValue {
        command: String,
        flag: char,
    },
    UnknownFlag {
        command: String,
        flag: char,
    },
    BadValue {
        command: String,
        flag: char,
        value: String,
    },
}

impl fmt::Display for ParseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ParseError::UnknownCommand(c) => write!(f, "unknown command: {c}"),
            ParseError::Unsupported(c) => write!(f, "kuntur-tmux: '{c}' no está disponible en Kuntur"),
            ParseError::MissingValue { command, flag } => {
                write!(f, "command {command}: -{flag} expects an argument")
            }
            ParseError::UnknownFlag { command, flag } => write!(f, "command {command}: unknown flag -{flag}"),
            ParseError::BadValue { command, flag, value } => {
                write!(f, "command {command}: invalid value for -{flag}: {value}")
            }
        }
    }
}

impl std::error::Error for ParseError {}

/// Qué se hace con cada nombre de comando.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    Split,
    NewWindow,
    SendKeys,
    ListPanes,
    KillPane,
    Display,
    SelectPane,
    HasSession,
    Ignored,
    Unsupported,
}

/// (nombre, alias, tipo, banderas que llevan valor, banderas sin valor).
type Spec = (&'static str, &'static str, Kind, &'static str, &'static str);

const SPECS: &[Spec] = &[
    ("split-window", "splitw", Kind::Split, "celtFp", "bdfhIPvZ"),
    ("new-window", "neww", Kind::NewWindow, "ceFnt", "abdkPS"),
    ("send-keys", "send", Kind::SendKeys, "cNt", "FHKlMRX"),
    ("list-panes", "lsp", Kind::ListPanes, "Fft", "as"),
    ("kill-pane", "killp", Kind::KillPane, "t", "a"),
    ("display-message", "display", Kind::Display, "cdFt", "aIlNpv"),
    ("select-pane", "selectp", Kind::SelectPane, "PTt", "DdeLlMmRUZ"),
    ("has-session", "has", Kind::HasSession, "t", ""),
    // Cosméticos o de mantenimiento: se aceptan sin hacer nada.
    ("resize-pane", "resizep", Kind::Ignored, "txyl", "DLMRTUZ"),
    ("select-layout", "selectl", Kind::Ignored, "t", "Enop"),
    ("set-option", "set", Kind::Ignored, "t", "aFgopqsuUw"),
    ("set-window-option", "setw", Kind::Ignored, "t", "aFgoqu"),
    ("set-environment", "setenv", Kind::Ignored, "t", "Fghru"),
    ("set-hook", "", Kind::Ignored, "t", "agpRuw"),
    ("show-options", "show", Kind::Ignored, "t", "AgHpqsvw"),
    ("refresh-client", "refresh", Kind::Ignored, "AcCfltB", "DLRSUr"),
    ("rename-window", "renamew", Kind::Ignored, "t", ""),
    ("rename-session", "rename", Kind::Ignored, "t", ""),
    ("select-window", "selectw", Kind::Ignored, "t", "lnpT"),
    ("last-pane", "lastp", Kind::Ignored, "t", "deZ"),
    ("break-pane", "breakp", Kind::Ignored, "Fnst", "abdP"),
    ("join-pane", "joinp", Kind::Ignored, "lst", "bdfhv"),
    ("swap-pane", "swapp", Kind::Ignored, "st", "dDUZ"),
    ("capture-pane", "capturep", Kind::Ignored, "bEST", "aCeJNpPqM"),
    ("list-windows", "lsw", Kind::Ignored, "Fft", "a"),
    ("list-sessions", "ls", Kind::Ignored, "Ff", ""),
    ("kill-session", "", Kind::Ignored, "t", "aC"),
    ("kill-server", "", Kind::Ignored, "", ""),
    ("kill-window", "killw", Kind::Ignored, "t", "a"),
    ("wait-for", "wait", Kind::Ignored, "", "LSU"),
    ("source-file", "source", Kind::Ignored, "t", "Fnqv"),
    ("bind-key", "bind", Kind::Ignored, "NTt", "nr"),
    ("unbind-key", "unbind", Kind::Ignored, "T", "anq"),
    // Abrirían otra "sesión" de tmux: Kuntur no las ofrece.
    ("new-session", "new", Kind::Unsupported, "cefFnstxyX", "AdDEPX"),
    ("attach-session", "attach", Kind::Unsupported, "cft", "dErx"),
    ("switch-client", "switchc", Kind::Unsupported, "cTt", "ElnprZ"),
];

fn spec(name: &str) -> Option<&'static Spec> {
    SPECS.iter().find(|s| s.0 == name || (!s.1.is_empty() && s.1 == name))
}

/// Banderas y argumentos de un comando.
#[derive(Debug, Default)]
struct Flags {
    flags: Vec<(char, Option<String>)>,
    args: Vec<String>,
}

impl Flags {
    fn has(&self, flag: char) -> bool {
        self.flags.iter().any(|(f, _)| *f == flag)
    }

    /// Último valor de la bandera (tmux toma el último si se repite).
    fn value(&self, flag: char) -> Option<String> {
        self.flags
            .iter()
            .rev()
            .find(|(f, _)| *f == flag)
            .and_then(|(_, v)| v.clone())
    }

    fn values(&self, flag: char) -> impl Iterator<Item = &str> {
        self.flags
            .iter()
            .filter(move |(f, _)| *f == flag)
            .filter_map(|(_, v)| v.as_deref())
    }

    fn target(&self) -> Target {
        self.value('t').as_deref().map_or(Target::Current, parse_target)
    }
}

/// Lee las banderas de un comando según su especificación. Una bandera desconocida es un error
/// (como en tmux), salvo en los comandos que se ignoran: ahí se toma sin valor.
fn parse_flags(name: &str, args: &[String], with_value: &str, plain: &str, lenient: bool) -> Result<Flags, ParseError> {
    let mut out = Flags::default();
    let mut i = 0;
    while i < args.len() {
        let arg = &args[i];
        if arg == "--" {
            i += 1;
            break;
        }
        if !arg.starts_with('-') || arg == "-" {
            break;
        }
        for (pos, flag) in arg[1..].char_indices() {
            if with_value.contains(flag) {
                let rest = &arg[1 + pos + flag.len_utf8()..];
                let value = if rest.is_empty() {
                    i += 1;
                    args.get(i).cloned().ok_or(ParseError::MissingValue {
                        command: name.to_string(),
                        flag,
                    })?
                } else {
                    rest.to_string()
                };
                out.flags.push((flag, Some(value)));
                break;
            } else if plain.contains(flag) || lenient {
                out.flags.push((flag, None));
            } else {
                return Err(ParseError::UnknownFlag {
                    command: name.to_string(),
                    flag,
                });
            }
        }
        i += 1;
    }
    out.args = args[i.min(args.len())..].to_vec();
    Ok(out)
}

/// `-e NOMBRE=valor` → (nombre, valor). Sin `=`, valor vacío.
fn env_pair(text: &str) -> (String, String) {
    match text.split_once('=') {
        Some((k, v)) => (k.to_string(), v.to_string()),
        None => (text.to_string(), String::new()),
    }
}

/// Comando del panel: los argumentos que quedan, unidos con espacios (como hace tmux).
fn joined(args: &[String]) -> Option<String> {
    let text = args.join(" ");
    (!text.trim().is_empty()).then_some(text)
}

fn parse_one(words: &[String]) -> Result<Command, ParseError> {
    let Some((name, rest)) = words.split_first() else {
        return Ok(Command::Ignored(String::new()));
    };
    let Some(&(canonical, _, kind, with_value, plain)) = spec(name) else {
        return Err(ParseError::UnknownCommand(name.clone()));
    };
    let lenient = kind == Kind::Ignored;
    let f = parse_flags(canonical, rest, with_value, plain, lenient)?;
    Ok(match kind {
        Kind::Split | Kind::NewWindow => Command::Split(Split {
            target: f.target(),
            cwd: f.value('c'),
            command: joined(&f.args),
            horizontal: f.has('h'),
            print: f.has('P'),
            format: f.value('F'),
            env: f.values('e').map(env_pair).collect(),
            detached: f.has('d'),
            name: f.value('n'),
        }),
        Kind::SendKeys => {
            let repeat = match f.value('N') {
                Some(v) => v.parse::<usize>().map_err(|_| ParseError::BadValue {
                    command: canonical.into(),
                    flag: 'N',
                    value: v.clone(),
                })?,
                None => 1,
            };
            // -X (comandos del modo copia) y -M (mouse) no escriben nada en el panel.
            let keys = if f.has('X') || f.has('M') {
                Vec::new()
            } else if f.has('H') {
                keys::hex_bytes(&f.args)
            } else {
                keys::keys_to_bytes(&f.args, f.has('l'))
            };
            Command::SendKeys {
                target: f.target(),
                keys: keys.repeat(repeat.clamp(1, keys::MAX_REPEAT)),
            }
        }
        Kind::ListPanes => Command::ListPanes {
            target: f.target(),
            format: f.value('F'),
        },
        Kind::KillPane => Command::KillPane { target: f.target() },
        Kind::Display => Command::Display {
            target: f.target(),
            format: joined(&f.args).or_else(|| f.value('F')),
            print: f.has('p'),
        },
        Kind::SelectPane => Command::SelectPane {
            target: f.target(),
            title: f.value('T'),
        },
        Kind::HasSession => Command::HasSession,
        Kind::Ignored => Command::Ignored(canonical.to_string()),
        Kind::Unsupported => return Err(ParseError::Unsupported(canonical.to_string())),
    })
}

/// Opciones globales con valor (`-L socket`, `-S ruta`, `-f archivo`, `-T funciones`).
const GLOBAL_WITH_VALUE: &str = "LSfT";
/// Opciones globales sin valor.
const GLOBAL_PLAIN: &str = "2uvlCDN";

/// Parte la línea de comando (sin el nombre del programa).
pub fn parse(args: &[String]) -> Result<Invocation, ParseError> {
    let mut inv = Invocation::default();
    let mut i = 0;
    while let Some(arg) = args.get(i) {
        if arg == "--" {
            i += 1;
            break;
        }
        if !arg.starts_with('-') || arg.len() < 2 {
            break;
        }
        // `-c comando` ejecuta un comando de shell: no tiene sentido aquí.
        if arg == "-c" {
            return Err(ParseError::Unsupported("-c".into()));
        }
        for (pos, flag) in arg[1..].char_indices() {
            if flag == 'V' {
                inv.version = true;
            } else if GLOBAL_WITH_VALUE.contains(flag) {
                if arg[1 + pos + flag.len_utf8()..].is_empty() {
                    i += 1;
                    if args.get(i).is_none() {
                        return Err(ParseError::MissingValue {
                            command: "tmux".into(),
                            flag,
                        });
                    }
                }
                break;
            } else if !GLOBAL_PLAIN.contains(flag) {
                return Err(ParseError::UnknownFlag {
                    command: "tmux".into(),
                    flag,
                });
            }
        }
        i += 1;
    }
    if inv.version {
        return Ok(inv);
    }
    let rest = &args[i.min(args.len())..];
    if rest.is_empty() {
        // tmux sin comando = new-session.
        return Err(ParseError::Unsupported("new-session".into()));
    }
    for words in split_commands(rest) {
        if !words.is_empty() {
            inv.commands.push(parse_one(&words)?);
        }
    }
    Ok(inv)
}

/// Separa los comandos encadenados con `;` (un argumento suelto `;` o `\;`, o uno que termina en
/// `\;`).
fn split_commands(args: &[String]) -> Vec<Vec<String>> {
    let mut out = vec![Vec::new()];
    for arg in args {
        if arg == ";" || arg == "\\;" {
            out.push(Vec::new());
        } else if let Some(word) = arg.strip_suffix("\\;") {
            if let Some(last) = out.last_mut() {
                last.push(word.to_string());
            }
            out.push(Vec::new());
        } else if let Some(last) = out.last_mut() {
            last.push(arg.clone());
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn v(args: &[&str]) -> Vec<String> {
        args.iter().map(|s| (*s).to_string()).collect()
    }

    fn one(args: &[&str]) -> Command {
        let inv = parse(&v(args)).unwrap();
        assert_eq!(inv.commands.len(), 1, "un solo comando en {args:?}");
        inv.commands.into_iter().next().unwrap()
    }

    #[test]
    fn version_con_menos_v_mayuscula() {
        let inv = parse(&v(&["-V"])).unwrap();
        assert!(inv.version);
        assert!(inv.commands.is_empty());
    }

    #[test]
    fn opciones_globales_antes_del_comando() {
        let inv = parse(&v(&["-L", "claude-swarm-123", "-2u", "list-panes"])).unwrap();
        assert_eq!(inv.commands.len(), 1);
        let inv = parse(&v(&["-Lsocket", "has-session"])).unwrap();
        assert_eq!(inv.commands, vec![Command::HasSession]);
    }

    #[test]
    fn sin_comando_es_new_session_y_no_se_ofrece() {
        assert_eq!(parse(&[]), Err(ParseError::Unsupported("new-session".into())));
        assert!(matches!(
            parse(&v(&["new-session", "-d", "-s", "claude-swarm"])),
            Err(ParseError::Unsupported(_))
        ));
        assert!(matches!(parse(&v(&["-c", "ls"])), Err(ParseError::Unsupported(_))));
    }

    #[test]
    fn split_window_como_lo_llama_claude_code() {
        let c = one(&["split-window", "-t", "%1", "-h", "-l", "70%", "-P", "-F", "#{pane_id}"]);
        let Command::Split(s) = c else { panic!("esperaba split") };
        assert_eq!(s.target, Target::Pane(1));
        assert!(s.horizontal && s.print);
        assert_eq!(s.format.as_deref(), Some("#{pane_id}"));
        assert_eq!(s.command, None);
    }

    #[test]
    fn split_con_banderas_agrupadas_y_valor_pegado() {
        let Command::Split(s) = one(&["splitw", "-dhPF#{pane_id}", "-t%3", "-cC:\\repo"]) else {
            panic!("esperaba split")
        };
        assert!(s.detached && s.horizontal && s.print);
        assert_eq!(s.format.as_deref(), Some("#{pane_id}"));
        assert_eq!(s.target, Target::Pane(3));
        assert_eq!(s.cwd.as_deref(), Some("C:\\repo"));
    }

    #[test]
    fn split_con_comando_y_entorno() {
        let Command::Split(s) = one(&[
            "split-window",
            "-v",
            "-e",
            "CLAUDE_CODE_TEAM_NAME=equipo",
            "-e",
            "SIN_VALOR",
            "claude",
            "--agent-name",
            "investigador",
        ]) else {
            panic!("esperaba split")
        };
        assert!(!s.horizontal);
        assert_eq!(s.command.as_deref(), Some("claude --agent-name investigador"));
        assert_eq!(
            s.env,
            vec![
                ("CLAUDE_CODE_TEAM_NAME".into(), "equipo".into()),
                ("SIN_VALOR".into(), String::new())
            ]
        );
    }

    #[test]
    fn new_window_es_un_split_con_nombre() {
        let Command::Split(s) = one(&["neww", "-n", "revisor", "-P", "-F", "#{pane_id}"]) else {
            panic!("esperaba split")
        };
        assert_eq!(s.name.as_deref(), Some("revisor"));
        assert!(s.print);
    }

    #[test]
    fn split_sin_valor_de_bandera_es_error() {
        assert_eq!(
            parse(&v(&["split-window", "-t"])),
            Err(ParseError::MissingValue {
                command: "split-window".into(),
                flag: 't'
            })
        );
    }

    #[test]
    fn bandera_desconocida_es_error_en_comandos_reales() {
        assert!(matches!(
            parse(&v(&["kill-pane", "-q"])),
            Err(ParseError::UnknownFlag { flag: 'q', .. })
        ));
    }

    #[test]
    fn comando_desconocido_es_error() {
        assert_eq!(
            parse(&v(&["hacer-magia"])),
            Err(ParseError::UnknownCommand("hacer-magia".into()))
        );
    }

    #[test]
    fn send_keys_con_enter() {
        assert_eq!(
            one(&["send-keys", "-t", "%2", "echo hola", "Enter"]),
            Command::SendKeys {
                target: Target::Pane(2),
                keys: b"echo hola\r".to_vec()
            }
        );
    }

    #[test]
    fn send_keys_literal_no_traduce_enter() {
        assert_eq!(
            one(&["send", "-l", "-t", "%2", "Enter"]),
            Command::SendKeys {
                target: Target::Pane(2),
                keys: b"Enter".to_vec()
            }
        );
    }

    #[test]
    fn send_keys_repite_con_n() {
        assert_eq!(
            one(&["send-keys", "-N", "3", "-t", "%1", "Down"]),
            Command::SendKeys {
                target: Target::Pane(1),
                keys: b"\x1b[B\x1b[B\x1b[B".to_vec()
            }
        );
        assert!(matches!(
            parse(&v(&["send-keys", "-N", "x", "a"])),
            Err(ParseError::BadValue { flag: 'N', .. })
        ));
    }

    #[test]
    fn send_keys_hexadecimal_y_modo_copia() {
        assert_eq!(
            one(&["send-keys", "-H", "41", "0d"]),
            Command::SendKeys {
                target: Target::Current,
                keys: b"A\r".to_vec()
            }
        );
        assert_eq!(
            one(&["send-keys", "-X", "cancel"]),
            Command::SendKeys {
                target: Target::Current,
                keys: Vec::new()
            }
        );
    }

    #[test]
    fn send_keys_doble_guion_corta_las_banderas() {
        assert_eq!(
            one(&["send-keys", "-t", "%4", "--", "-n", "Enter"]),
            Command::SendKeys {
                target: Target::Pane(4),
                keys: b"-n\r".to_vec()
            }
        );
    }

    #[test]
    fn list_panes_con_formato() {
        assert_eq!(
            one(&["list-panes", "-t", "claude-swarm:0", "-F", "#{pane_id}"]),
            Command::ListPanes {
                target: Target::Current,
                format: Some("#{pane_id}".into())
            }
        );
        assert_eq!(
            one(&["lsp", "-a"]),
            Command::ListPanes {
                target: Target::Current,
                format: None
            }
        );
    }

    #[test]
    fn kill_pane_y_select_pane_con_titulo() {
        assert_eq!(
            one(&["kill-pane", "-t", "%7"]),
            Command::KillPane {
                target: Target::Pane(7)
            }
        );
        assert_eq!(
            one(&["select-pane", "-t", "%7", "-T", "investigador", "-P", "bg=default"]),
            Command::SelectPane {
                target: Target::Pane(7),
                title: Some("investigador".into())
            }
        );
    }

    #[test]
    fn display_message_imprime_el_formato() {
        assert_eq!(
            one(&["display-message", "-p", "#{session_name}"]),
            Command::Display {
                target: Target::Current,
                format: Some("#{session_name}".into()),
                print: true
            }
        );
        assert_eq!(
            one(&["display", "-p", "-t", "%2", "-F", "#{pane_id}"]),
            Command::Display {
                target: Target::Pane(2),
                format: Some("#{pane_id}".into()),
                print: true
            }
        );
    }

    #[test]
    fn cosmeticos_se_aceptan_aunque_traigan_banderas_raras() {
        assert_eq!(
            one(&["resize-pane", "-t", "%1", "-x", "30%"]),
            Command::Ignored("resize-pane".into())
        );
        assert_eq!(
            one(&["select-layout", "main-vertical"]),
            Command::Ignored("select-layout".into())
        );
        assert_eq!(
            one(&["set", "-p", "-t", "%2", "pane-border-style", "fg=blue"]),
            Command::Ignored("set-option".into())
        );
        assert_eq!(one(&["set-option", "-Qz", "x"]), Command::Ignored("set-option".into()));
    }

    #[test]
    fn varios_comandos_separados_por_punto_y_coma() {
        let inv = parse(&v(&[
            "select-pane",
            "-t",
            "%1",
            ";",
            "select-layout",
            "tiled",
            "\\;",
            "kill-pane",
            "-t",
            "%2\\;",
            "has",
        ]))
        .unwrap();
        assert_eq!(inv.commands.len(), 4);
        assert_eq!(
            inv.commands[2],
            Command::KillPane {
                target: Target::Pane(2)
            }
        );
        assert_eq!(inv.commands[3], Command::HasSession);
    }

    #[test]
    fn destinos() {
        assert_eq!(parse_target("%12"), Target::Pane(12));
        assert_eq!(parse_target("default:%3"), Target::Pane(3));
        assert_eq!(parse_target("claude-swarm:0.%5"), Target::Pane(5));
        assert_eq!(parse_target("sesion:0.2"), Target::Index(2));
        assert_eq!(parse_target(":.1"), Target::Index(1));
        assert_eq!(parse_target("claude-swarm"), Target::Current);
        assert_eq!(parse_target("%"), Target::Current);
        assert_eq!(parse_target("{last}"), Target::Current);
    }

    #[test]
    fn mensajes_de_error_como_tmux() {
        assert_eq!(ParseError::UnknownCommand("x".into()).to_string(), "unknown command: x");
        assert_eq!(
            ParseError::MissingValue {
                command: "kill-pane".into(),
                flag: 't'
            }
            .to_string(),
            "command kill-pane: -t expects an argument"
        );
    }
}

//! Qué hace el cliente con cada comando: responderlo solo (sin Kuntur), o pedirle algo a Kuntur e
//! imprimir la respuesta con el formato pedido.

use crate::command::{Command, Target};
use crate::format::{self, LIST_DEFAULT, SPLIT_DEFAULT};
use crate::protocol::{MAX_COMMAND, MAX_KEYS, Op, Response};

/// Qué se imprime con la respuesta de Kuntur.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Output {
    Nothing,
    /// El primer panel con este formato.
    First(String),
    /// Cada panel, una línea con este formato.
    Each(String),
}

/// Plan de un comando.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Plan {
    /// Se resuelve sin Kuntur (no hace nada).
    Local,
    Remote(Op, Output),
}

/// Plan de un comando ya entendido.
pub fn plan(cmd: &Command) -> Plan {
    match cmd {
        Command::Split(s) => {
            let output = if s.print {
                Output::First(s.format.clone().unwrap_or_else(|| SPLIT_DEFAULT.to_string()))
            } else {
                Output::Nothing
            };
            let command = s.command.as_ref().map(|c| clip(c, MAX_COMMAND));
            Plan::Remote(
                Op::Split {
                    target: s.target,
                    cwd: s.cwd.clone(),
                    command,
                    horizontal: s.horizontal,
                    env: s.env.clone(),
                    name: s.name.clone(),
                },
                output,
            )
        }
        Command::SendKeys { target, keys } => {
            if keys.is_empty() {
                return Plan::Local;
            }
            let mut keys = keys.clone();
            keys.truncate(MAX_KEYS);
            Plan::Remote(Op::SendKeys { target: *target, keys }, Output::Nothing)
        }
        Command::ListPanes { target, format } => Plan::Remote(
            Op::ListPanes { target: *target },
            Output::Each(format.clone().unwrap_or_else(|| LIST_DEFAULT.to_string())),
        ),
        Command::KillPane { target } => Plan::Remote(Op::KillPane { target: *target }, Output::Nothing),
        Command::Display { target, format, print } => {
            if !*print {
                // Sin -p, tmux lo muestra en su barra de estado: aquí no hay nada que mostrar.
                return Plan::Local;
            }
            Plan::Remote(
                Op::Describe { target: *target },
                Output::First(format.clone().unwrap_or_default()),
            )
        }
        Command::SelectPane { target, title } => match title {
            Some(t) => Plan::Remote(
                Op::SelectPane {
                    target: *target,
                    title: Some(t.clone()),
                },
                Output::Nothing,
            ),
            // Cambiar el panel activo no le quita el foco al usuario: no hace nada.
            None => Plan::Local,
        },
        Command::HasSession => Plan::Remote(Op::Ping, Output::Nothing),
        Command::Ignored(_) => Plan::Local,
    }
}

/// Texto que imprime el cliente con la respuesta (con su salto de línea final, o vacío).
pub fn render(output: &Output, resp: &Response) -> String {
    match output {
        Output::Nothing => String::new(),
        Output::First(fmt) => resp
            .panes
            .first()
            .map(|p| format!("{}\n", format::expand(fmt, p)))
            .unwrap_or_default(),
        Output::Each(fmt) => resp.panes.iter().fold(String::new(), |mut out, p| {
            out.push_str(&format::expand(fmt, p));
            out.push('\n');
            out
        }),
    }
}

/// ¿El comando necesita saber quién llama? (todos los que apuntan a `Current`).
pub fn uses_caller(cmd: &Command) -> bool {
    let t = match cmd {
        Command::Split(s) => s.target,
        Command::SendKeys { target, .. }
        | Command::ListPanes { target, .. }
        | Command::KillPane { target }
        | Command::Display { target, .. }
        | Command::SelectPane { target, .. } => *target,
        Command::HasSession | Command::Ignored(_) => return false,
    };
    t == Target::Current
}

/// Recorta a `max` bytes sin partir un carácter.
fn clip(s: &str, max: usize) -> String {
    if s.len() <= max {
        return s.to_string();
    }
    let mut end = max;
    while !s.is_char_boundary(end) {
        end -= 1;
    }
    s[..end].to_string()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::command::parse;
    use crate::protocol::PaneInfo;

    fn cmd(args: &[&str]) -> Command {
        let args: Vec<String> = args.iter().map(|s| (*s).to_string()).collect();
        parse(&args).unwrap().commands.remove(0)
    }

    fn pane(id: u32, index: usize) -> PaneInfo {
        PaneInfo {
            id,
            index,
            width: 120,
            height: 40,
            session: "líder".into(),
            window_panes: 2,
            ..Default::default()
        }
    }

    #[test]
    fn split_con_p_imprime_el_id() {
        let c = cmd(&["split-window", "-h", "-P", "-F", "#{pane_id}"]);
        let Plan::Remote(op, out) = plan(&c) else {
            panic!("split va a Kuntur")
        };
        assert!(matches!(op, Op::Split { horizontal: true, .. }));
        assert_eq!(render(&out, &Response::ok(vec![pane(5, 1)])), "%5\n");
    }

    #[test]
    fn split_sin_p_no_imprime_y_con_p_usa_el_formato_por_defecto() {
        let Plan::Remote(_, out) = plan(&cmd(&["split-window"])) else {
            panic!("split va a Kuntur")
        };
        assert_eq!(out, Output::Nothing);
        let Plan::Remote(_, out) = plan(&cmd(&["split-window", "-P"])) else {
            panic!("split va a Kuntur")
        };
        assert_eq!(render(&out, &Response::ok(vec![pane(5, 1)])), "líder:0.1\n");
    }

    #[test]
    fn list_panes_imprime_una_linea_por_panel() {
        let Plan::Remote(op, out) = plan(&cmd(&["list-panes", "-F", "#{pane_id} #{pane_index}"])) else {
            panic!("list va a Kuntur")
        };
        assert_eq!(
            op,
            Op::ListPanes {
                target: Target::Current
            }
        );
        assert_eq!(
            render(&out, &Response::ok(vec![pane(1, 0), pane(2, 1)])),
            "%1 0\n%2 1\n"
        );
    }

    #[test]
    fn display_sin_p_es_local() {
        assert_eq!(plan(&cmd(&["display-message", "hola"])), Plan::Local);
        let Plan::Remote(op, out) = plan(&cmd(&["display-message", "-p", "#{pane_id}"])) else {
            panic!("display -p va a Kuntur")
        };
        assert_eq!(
            op,
            Op::Describe {
                target: Target::Current
            }
        );
        assert_eq!(render(&out, &Response::ok(vec![pane(3, 0)])), "%3\n");
    }

    #[test]
    fn select_pane_solo_va_con_titulo() {
        assert_eq!(plan(&cmd(&["select-pane", "-t", "%1"])), Plan::Local);
        assert!(matches!(
            plan(&cmd(&["select-pane", "-t", "%1", "-T", "revisor"])),
            Plan::Remote(Op::SelectPane { title: Some(_), .. }, Output::Nothing)
        ));
    }

    #[test]
    fn cosmeticos_y_send_keys_vacio_son_locales() {
        assert_eq!(plan(&cmd(&["select-layout", "tiled"])), Plan::Local);
        assert_eq!(plan(&cmd(&["send-keys", "-X", "cancel"])), Plan::Local);
    }

    #[test]
    fn send_keys_se_recorta() {
        let big = "x".repeat(MAX_KEYS + 10);
        let Plan::Remote(Op::SendKeys { keys, .. }, _) = plan(&cmd(&["send-keys", "-l", &big])) else {
            panic!("send-keys va a Kuntur")
        };
        assert_eq!(keys.len(), MAX_KEYS);
    }

    #[test]
    fn respuesta_vacia_no_imprime() {
        assert_eq!(render(&Output::First("#{pane_id}".into()), &Response::default()), "");
    }

    #[test]
    fn quien_llama_importa_sin_destino() {
        assert!(uses_caller(&cmd(&["split-window"])));
        assert!(!uses_caller(&cmd(&["split-window", "-t", "%1"])));
        assert!(!uses_caller(&cmd(&["has-session"])));
    }

    #[test]
    fn recorta_sin_partir_caracteres() {
        assert_eq!(clip("añb", 2), "a");
        assert_eq!(clip("abc", 5), "abc");
    }
}

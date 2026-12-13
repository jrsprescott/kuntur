//! Protocolo entre `kuntur-tmux.exe` y Kuntur: el pedido (una línea JSON) viaja por el named pipe de
//! la compatibilidad tmux de Kuntur, que va en `TMUX`; la respuesta, por un pipe propio del cliente
//! (como el guardarraíl de `kuntur-hook`).
//!
//! `TMUX` tiene la forma de tmux (`<socket>,<pid>,<sesión>`), con el pipe en lugar del socket:
//! `\\.\pipe\kuntur-tmux-<pid>-<nonce>,<pid>,0`. `TMUX_PANE` es el panel de la terminal (`%N`).

use serde::{Deserialize, Serialize};

use crate::command::Target;

/// Variable que indica "estás dentro de tmux" (y el pipe de Kuntur).
pub const ENV_TMUX: &str = "TMUX";
/// Variable con el panel de la terminal (`%N`).
pub const ENV_TMUX_PANE: &str = "TMUX_PANE";
/// Prefijo del pipe de Kuntur (lo demás de `TMUX` se ignora).
pub const PIPE_PREFIX: &str = r"\\.\pipe\kuntur-tmux-";
/// Bytes máximos de un `send-keys` que Kuntur acepta.
pub const MAX_KEYS: usize = 64 * 1024;
/// Largo máximo del comando de un `split-window`.
pub const MAX_COMMAND: usize = 16 * 1024;

/// Nombre del pipe de Kuntur (único por proceso; `nonce` evita adivinarlo de antemano).
pub fn pipe_name(pid: u32, nonce: u64) -> String {
    format!("{PIPE_PREFIX}{pid}-{nonce:x}")
}

/// Valor de `TMUX` para una terminal de Kuntur.
pub fn tmux_env_value(pipe: &str, pid: u32) -> String {
    format!("{pipe},{pid},0")
}

/// Pipe de Kuntur dentro de `TMUX`; `None` si no es de Kuntur (p. ej. un tmux de WSL).
pub fn pipe_from_env(tmux: &str) -> Option<&str> {
    let pipe = tmux.split(',').next()?.trim();
    pipe.starts_with(PIPE_PREFIX).then_some(pipe)
}

/// `%N` de un panel.
pub fn pane_id(n: u32) -> String {
    format!("%{n}")
}

/// Número de `%N`.
pub fn parse_pane_id(s: &str) -> Option<u32> {
    s.trim().strip_prefix('%')?.parse().ok()
}

/// Pipe donde el cliente espera la respuesta (único por proceso y momento).
pub fn reply_pipe_name(pid: u32, nonce: u64) -> String {
    format!(r"\\.\pipe\kuntur-tmux-reply-{pid}-{nonce}")
}

/// Lo que se le pide a Kuntur.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "snake_case")]
pub enum Op {
    /// Panel nuevo (pestaña bajo la del líder).
    Split {
        target: Target,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        cwd: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        command: Option<String>,
        #[serde(default)]
        horizontal: bool,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        env: Vec<(String, String)>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        name: Option<String>,
    },
    SendKeys {
        target: Target,
        keys: Vec<u8>,
    },
    /// Paneles de la "ventana" (el líder y sus compañeros).
    ListPanes {
        target: Target,
    },
    KillPane {
        target: Target,
    },
    /// Datos de un panel (`display-message -p`).
    Describe {
        target: Target,
    },
    SelectPane {
        target: Target,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        title: Option<String>,
    },
    /// ¿Kuntur responde? (`has-session`).
    Ping,
}

/// Un pedido: dónde responder, quién llama (`TMUX_PANE`) y qué.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Request {
    pub reply: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub caller: Option<u32>,
    #[serde(flatten)]
    pub op: Op,
}

impl Request {
    /// Una línea JSON.
    pub fn encode(&self) -> Vec<u8> {
        let mut out = serde_json::to_vec(self).unwrap_or_default();
        out.push(b'\n');
        out
    }

    pub fn decode(bytes: &[u8]) -> Option<Self> {
        serde_json::from_slice(trim_line(bytes)).ok()
    }
}

/// Datos de un panel para los formatos.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct PaneInfo {
    pub id: u32,
    pub index: usize,
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub cwd: String,
    #[serde(default)]
    pub pid: u32,
    #[serde(default)]
    pub active: bool,
    pub width: u16,
    pub height: u16,
    /// Nombre de la "sesión" de tmux: la pestaña del líder.
    #[serde(default)]
    pub session: String,
    pub window_panes: usize,
    /// Programa del panel (el shell).
    #[serde(default)]
    pub command: String,
}

/// Respuesta de Kuntur.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Response {
    /// Mensaje de error (como los de tmux: "can't find pane: %9").
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    /// Paneles: el nuevo (split), el pedido (describe) o todos (list).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub panes: Vec<PaneInfo>,
}

impl Response {
    pub fn ok(panes: Vec<PaneInfo>) -> Self {
        Self { error: None, panes }
    }

    pub fn err(message: impl Into<String>) -> Self {
        Self {
            error: Some(message.into()),
            panes: Vec::new(),
        }
    }

    pub fn encode(&self) -> Vec<u8> {
        let mut out = serde_json::to_vec(self).unwrap_or_default();
        out.push(b'\n');
        out
    }

    pub fn decode(bytes: &[u8]) -> Option<Self> {
        serde_json::from_slice(trim_line(bytes)).ok()
    }
}

fn trim_line(bytes: &[u8]) -> &[u8] {
    let end = bytes
        .iter()
        .rposition(|b| !b.is_ascii_whitespace())
        .map_or(0, |p| p + 1);
    &bytes[..end]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tmux_lleva_el_pipe_y_se_recupera() {
        let pipe = pipe_name(321, 0xabc);
        assert_eq!(pipe, r"\\.\pipe\kuntur-tmux-321-abc");
        let env = tmux_env_value(&pipe, 321);
        assert_eq!(env, r"\\.\pipe\kuntur-tmux-321-abc,321,0");
        assert_eq!(pipe_from_env(&env), Some(pipe.as_str()));
    }

    #[test]
    fn tmux_ajeno_no_es_de_kuntur() {
        assert_eq!(pipe_from_env("/tmp/tmux-1000/default,1234,0"), None);
        assert_eq!(pipe_from_env(""), None);
    }

    #[test]
    fn ids_de_panel() {
        assert_eq!(pane_id(7), "%7");
        assert_eq!(parse_pane_id("%7"), Some(7));
        assert_eq!(parse_pane_id(" %12 "), Some(12));
        assert_eq!(parse_pane_id("7"), None);
        assert_eq!(parse_pane_id("%x"), None);
    }

    #[test]
    fn pedido_ida_y_vuelta() {
        let req = Request {
            reply: reply_pipe_name(1, 2),
            caller: Some(3),
            op: Op::Split {
                target: Target::Pane(3),
                cwd: Some("C:\\repo".into()),
                command: None,
                horizontal: true,
                env: vec![("A".into(), "b".into())],
                name: None,
            },
        };
        let bytes = req.encode();
        assert_eq!(bytes.last(), Some(&b'\n'));
        assert_eq!(Request::decode(&bytes), Some(req));
        let keys = Request {
            reply: "r".into(),
            caller: None,
            op: Op::SendKeys {
                target: Target::Current,
                keys: b"echo \x1b[A\r".to_vec(),
            },
        };
        assert_eq!(Request::decode(&keys.encode()), Some(keys));
    }

    #[test]
    fn pedido_invalido_no_se_lee() {
        assert_eq!(Request::decode(b"{\"pane\":\"k1\",\"kind\":\"stop\"}"), None);
        assert_eq!(Request::decode(b"no es json"), None);
    }

    #[test]
    fn respuesta_ida_y_vuelta() {
        let r = Response::ok(vec![PaneInfo {
            id: 2,
            width: 120,
            height: 40,
            window_panes: 2,
            ..Default::default()
        }]);
        assert_eq!(Response::decode(&r.encode()), Some(r));
        let e = Response::err("can't find pane: %9");
        assert_eq!(Response::decode(&e.encode()), Some(e));
    }
}

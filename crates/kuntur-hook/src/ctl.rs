//! Fase 3 · CLI / API local: pedidos de control que manda `kuntur-hook <subcomando>` (scripts y
//! agentes) a Kuntur por el **mismo named pipe** de los ganchos, y la respuesta que Kuntur escribe en
//! el pipe propio del cliente (como el guardarraíl, ver `ask`).
//!
//! Un pedido es una línea JSON con la clave `ctl` (la versión del protocolo), que lo distingue de
//! los eventos de los ganchos:
//!
//! ```json
//! {"ctl":1,"op":{"op":"send","session":{"number":2},"text":"cargo test","enter":false},
//!  "reply":"\\\\.\\pipe\\kuntur-cli-123-456","caller":"k1"}
//! ```
//!
//! Seguridad: todo se valida aquí antes de usarlo (tamaños, caracteres, nombre del pipe de
//! respuesta); el texto de `send` pierde los caracteres de control (no puede inyectar secuencias de
//! escape ni un Enter al final) y Kuntur nunca pulsa Enter salvo `enter: true`.

use serde::{Deserialize, Serialize};
use serde_json::Value;

/// Versión del protocolo (`ctl`).
pub const VERSION: u32 = 1;
/// Tamaño máximo de un pedido (lo demás se rechaza).
pub const MAX_REQUEST_BYTES: usize = 64 * 1024;
/// Texto máximo de `send` (bytes).
pub const MAX_SEND_TEXT: usize = 32 * 1024;
/// Largo máximo del mensaje de `notify` (caracteres).
pub const MAX_NOTIFY_TEXT: usize = 400;
/// Largo máximo del título de `notify` (caracteres).
pub const MAX_NOTIFY_TITLE: usize = 80;
/// Largo máximo del texto de una insignia (caracteres).
pub const MAX_BADGE_CHARS: usize = 16;
/// Largo máximo de una carpeta (caracteres).
pub const MAX_PATH_CHARS: usize = 1_024;
/// Largo máximo del nombre de un shell o de un agente.
pub const MAX_NAME_CHARS: usize = 64;
/// Segundos que la CLI espera la respuesta de Kuntur.
pub const WAIT_SECS: u64 = 5;
/// Comienzo del nombre de un pipe de respuesta: Kuntur solo escribe en pipes así.
pub const REPLY_PREFIX: &str = r"\\.\pipe\kuntur-cli-";

/// Sesión de destino: su número de pestaña (1, 2…, como Ctrl+1…9) o su id estable (`kuntur list`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SessionRef {
    Number(usize),
    Id(u64),
}

/// Lo que se le pide a Kuntur.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "kebab-case")]
pub enum Op {
    /// Abre una sesión (pestaña) nueva; el shell y el agente se eligen entre los que Kuntur conoce.
    NewSession {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        dir: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        shell: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        agent: Option<String>,
    },
    /// Escribe texto en la terminal principal de una sesión (sin Enter salvo `enter`).
    Send {
        session: SessionRef,
        text: String,
        #[serde(default)]
        enter: bool,
    },
    /// Aviso flotante dentro de Kuntur.
    Notify {
        message: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        title: Option<String>,
    },
    /// Insignia en la pestaña (la de quien llama, o `session`). Sin `text`, la borra. Con `pid`, se
    /// borra sola cuando ese proceso termina.
    Badge {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        session: Option<SessionRef>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        text: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        color: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pid: Option<u32>,
    },
    /// Sesiones abiertas (JSON).
    List,
}

/// Un pedido de control.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Request {
    /// Versión del protocolo ([`VERSION`]).
    pub ctl: u32,
    pub op: Op,
    /// Pipe donde la CLI espera la [`Reply`] (debe empezar con [`REPLY_PREFIX`]).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reply: Option<String>,
    /// Terminal desde la que se llamó (`KUNTUR_SESSION`), si se llamó desde Kuntur.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub caller: Option<String>,
}

/// Por qué se rechaza un pedido.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum CtlError {
    #[error("el pedido es demasiado grande (máximo {MAX_REQUEST_BYTES} bytes)")]
    TooLarge,
    #[error("pedido inválido: {0}")]
    Malformed(String),
    #[error("versión del protocolo no soportada: {0}")]
    Version(u32),
    #[error("nombre de pipe de respuesta inválido")]
    ReplyPipe,
    #[error("identificador de terminal inválido")]
    Caller,
    #[error("{field}: demasiado largo (máximo {max})")]
    TooLong { field: &'static str, max: usize },
    #[error("{0}: no puede estar vacío")]
    Empty(&'static str),
    #[error("{0}: tiene caracteres no permitidos")]
    BadChars(&'static str),
    #[error("color desconocido: {0} (usa #rrggbb o rojo, verde, azul, amarillo, naranja, morado, rosa, cian, gris)")]
    Color(String),
    #[error("el número de sesión empieza en 1")]
    SessionZero,
    #[error("PID inválido")]
    Pid,
}

fn check_len(field: &'static str, s: &str, max: usize) -> Result<(), CtlError> {
    if s.chars().count() > max {
        return Err(CtlError::TooLong { field, max });
    }
    Ok(())
}

fn check_text(field: &'static str, s: &str, max: usize) -> Result<(), CtlError> {
    if s.trim().is_empty() {
        return Err(CtlError::Empty(field));
    }
    check_len(field, s, max)?;
    if s.chars().any(|c| c.is_control() && !matches!(c, '\n' | '\t')) {
        return Err(CtlError::BadChars(field));
    }
    Ok(())
}

fn check_session(r: SessionRef) -> Result<(), CtlError> {
    match r {
        SessionRef::Number(0) => Err(CtlError::SessionZero),
        _ => Ok(()),
    }
}

/// ¿Es un nombre de pipe de respuesta aceptable? `\\.\pipe\kuntur-cli-` + letras, dígitos y guiones.
pub fn valid_reply_pipe(name: &str) -> bool {
    name.strip_prefix(REPLY_PREFIX).is_some_and(|rest| {
        !rest.is_empty() && rest.len() <= 64 && rest.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')
    })
}

impl Request {
    pub fn new(op: Op, reply: Option<String>, caller: Option<String>) -> Self {
        Self {
            ctl: VERSION,
            op,
            reply,
            caller,
        }
    }

    /// Una línea JSON terminada en `\n`.
    pub fn encode(&self) -> Vec<u8> {
        let mut out = serde_json::to_vec(self).unwrap_or_default();
        out.push(b'\n');
        out
    }

    /// Comprueba tamaños y caracteres de todos los campos.
    pub fn validate(&self) -> Result<(), CtlError> {
        if self.ctl != VERSION {
            return Err(CtlError::Version(self.ctl));
        }
        if let Some(reply) = &self.reply
            && !valid_reply_pipe(reply)
        {
            return Err(CtlError::ReplyPipe);
        }
        if let Some(caller) = &self.caller
            && (caller.is_empty() || caller.len() > 32 || !caller.chars().all(|c| c.is_ascii_alphanumeric()))
        {
            return Err(CtlError::Caller);
        }
        match &self.op {
            Op::NewSession { dir, shell, agent } => {
                if let Some(dir) = dir {
                    check_text("--dir", dir, MAX_PATH_CHARS)?;
                }
                if let Some(shell) = shell {
                    check_text("--shell", shell, MAX_NAME_CHARS)?;
                }
                if let Some(agent) = agent {
                    check_text("--agent", agent, MAX_NAME_CHARS)?;
                }
            }
            Op::Send { session, text, .. } => {
                check_session(*session)?;
                if text.is_empty() {
                    return Err(CtlError::Empty("texto"));
                }
                if text.len() > MAX_SEND_TEXT {
                    return Err(CtlError::TooLong {
                        field: "texto",
                        max: MAX_SEND_TEXT,
                    });
                }
            }
            Op::Notify { message, title } => {
                check_text("mensaje", message, MAX_NOTIFY_TEXT)?;
                if let Some(title) = title {
                    check_text("--title", title, MAX_NOTIFY_TITLE)?;
                }
            }
            Op::Badge {
                session,
                text,
                color,
                pid,
            } => {
                if let Some(s) = session {
                    check_session(*s)?;
                }
                if let Some(text) = text {
                    check_text("--text", text, MAX_BADGE_CHARS)?;
                    if text.contains('\n') {
                        return Err(CtlError::BadChars("--text"));
                    }
                }
                if let Some(c) = color
                    && parse_color(c).is_none()
                {
                    return Err(CtlError::Color(c.clone()));
                }
                if *pid == Some(0) {
                    return Err(CtlError::Pid);
                }
            }
            Op::List => {}
        }
        Ok(())
    }
}

/// Pedido de control de un mensaje del pipe: `None` si no lo es (es un evento de un gancho);
/// `Some(Err)` si lo es pero no vale.
pub fn decode_request(bytes: &[u8]) -> Option<Result<Request, CtlError>> {
    // Un pedido empieza con `{"ctl"`: los eventos de los ganchos empiezan con `{"pane"`.
    let start = bytes.iter().position(|b| !b.is_ascii_whitespace())?;
    let head = bytes.get(start..)?;
    if !head.starts_with(b"{\"ctl\"") {
        return None;
    }
    if bytes.len() > MAX_REQUEST_BYTES {
        return Some(Err(CtlError::TooLarge));
    }
    let req = serde_json::from_slice::<Request>(head)
        .map_err(|e| CtlError::Malformed(e.to_string()))
        .and_then(|r| r.validate().map(|()| r));
    Some(req)
}

/// Respuesta de Kuntur a un pedido.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Reply {
    pub ok: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub data: Option<Value>,
}

impl Reply {
    pub fn ok(data: Option<Value>) -> Self {
        Self {
            ok: true,
            error: None,
            data,
        }
    }

    pub fn err(message: impl Into<String>) -> Self {
        Self {
            ok: false,
            error: Some(message.into()),
            data: None,
        }
    }

    pub fn encode(&self) -> Vec<u8> {
        let mut out = serde_json::to_vec(self).unwrap_or_default();
        out.push(b'\n');
        out
    }

    pub fn decode(bytes: &[u8]) -> Option<Self> {
        serde_json::from_slice(bytes.trim_ascii()).ok()
    }
}

/// Nombre del pipe de respuesta de la CLI (único por proceso y momento).
pub fn reply_pipe_name(pid: u32, nonce: u64) -> String {
    format!("{REPLY_PREFIX}{pid}-{nonce}")
}

/// Color de una insignia: `#rgb`, `#rrggbb` o un nombre (en español o en inglés). `0xRRGGBB`.
pub fn parse_color(text: &str) -> Option<u32> {
    let name = text.trim().to_ascii_lowercase();
    if let Some(hex) = name.strip_prefix('#') {
        if !hex.chars().all(|c| c.is_ascii_hexdigit()) {
            return None;
        }
        return match hex.len() {
            6 => u32::from_str_radix(hex, 16).ok(),
            3 => {
                let short = u32::from_str_radix(hex, 16).ok()?;
                // Cada dígito se repite: #f80 = #ff8800 (×17 = 0x11).
                let (red, green, blue) = ((short >> 8) & 0xf, (short >> 4) & 0xf, short & 0xf);
                Some((red * 17) << 16 | (green * 17) << 8 | (blue * 17))
            }
            _ => None,
        };
    }
    let rgb = match name.as_str() {
        "rojo" | "red" => 0xe5_484d,
        "verde" | "green" => 0x3f_b950,
        "azul" | "blue" => 0x4e_a1ff,
        "amarillo" | "yellow" => 0xe8_b730,
        "naranja" | "orange" => 0xf0_883e,
        "morado" | "violeta" | "purple" | "violet" => 0xa3_71f7,
        "rosa" | "pink" => 0xe8_5aad,
        "cian" | "cyan" => 0x2c_c4d4,
        "gris" | "gray" | "grey" => 0x8e_9aaf,
        _ => return None,
    };
    Some(rgb)
}

/// Texto de `send` listo para escribir: sin caracteres de control (ni `ESC`, que podría inyectar
/// secuencias o cerrar el pegado) salvo tabulador y saltos de línea, y sin saltos al final (el
/// Enter lo decide `enter`, nunca el texto).
pub fn clean_send_text(text: &str) -> String {
    let kept: String = text
        .chars()
        .filter(|&c| !c.is_control() || matches!(c, '\t' | '\n' | '\r'))
        .collect();
    kept.trim_end_matches(['\r', '\n']).to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn req(op: Op) -> Request {
        Request::new(op, Some(reply_pipe_name(10, 20)), Some("k1".into()))
    }

    #[test]
    fn ida_y_vuelta_de_un_pedido() {
        let r = req(Op::Send {
            session: SessionRef::Number(2),
            text: "cargo test".into(),
            enter: false,
        });
        let back = decode_request(&r.encode()).expect("es un pedido").expect("válido");
        assert_eq!(back, r);
    }

    #[test]
    fn un_evento_de_gancho_no_es_un_pedido() {
        assert!(decode_request(br#"{"pane":"k1","kind":"stop"}"#).is_none());
        assert!(decode_request(b"").is_none());
    }

    #[test]
    fn rechaza_pedidos_enormes() {
        let mut big = br#"{"ctl":1,"op":{"op":"list"}}"#.to_vec();
        big.resize(MAX_REQUEST_BYTES + 1, b' ');
        assert_eq!(decode_request(&big), Some(Err(CtlError::TooLarge)));
    }

    #[test]
    fn rechaza_otra_version() {
        let bytes = br#"{"ctl":9,"op":{"op":"list"}}"#;
        assert_eq!(decode_request(bytes), Some(Err(CtlError::Version(9))));
    }

    #[test]
    fn el_pipe_de_respuesta_tiene_que_ser_de_la_cli() {
        assert!(valid_reply_pipe(r"\\.\pipe\kuntur-cli-1-2"));
        assert!(!valid_reply_pipe(r"\\.\pipe\kuntur-1234"));
        assert!(!valid_reply_pipe(r"\\.\pipe\kuntur-cli-"));
        assert!(!valid_reply_pipe(r"\\.\pipe\kuntur-cli-..\otro"));
        let mut r = req(Op::List);
        r.reply = Some(r"\\server\pipe\kuntur-cli-1".into());
        assert_eq!(r.validate(), Err(CtlError::ReplyPipe));
    }

    #[test]
    fn valida_tamanos_de_cada_campo() {
        let long = "x".repeat(MAX_BADGE_CHARS + 1);
        let r = req(Op::Badge {
            session: None,
            text: Some(long),
            color: None,
            pid: None,
        });
        assert!(matches!(r.validate(), Err(CtlError::TooLong { .. })));
        let r = req(Op::Send {
            session: SessionRef::Number(1),
            text: "a".repeat(MAX_SEND_TEXT + 1),
            enter: false,
        });
        assert!(matches!(r.validate(), Err(CtlError::TooLong { .. })));
        let r = req(Op::Notify {
            message: "  ".into(),
            title: None,
        });
        assert_eq!(r.validate(), Err(CtlError::Empty("mensaje")));
    }

    #[test]
    fn la_sesion_cero_no_existe() {
        let r = req(Op::Send {
            session: SessionRef::Number(0),
            text: "x".into(),
            enter: false,
        });
        assert_eq!(r.validate(), Err(CtlError::SessionZero));
    }

    #[test]
    fn la_insignia_no_admite_saltos_ni_colores_raros() {
        let r = req(Op::Badge {
            session: None,
            text: Some("a\nb".into()),
            color: None,
            pid: None,
        });
        assert_eq!(r.validate(), Err(CtlError::BadChars("--text")));
        let r = req(Op::Badge {
            session: None,
            text: Some("ok".into()),
            color: Some("fucsia-neon".into()),
            pid: None,
        });
        assert!(matches!(r.validate(), Err(CtlError::Color(_))));
    }

    #[test]
    fn colores_por_nombre_y_hexadecimales() {
        assert_eq!(parse_color("#ff8000"), Some(0x00ff_8000));
        assert_eq!(parse_color("#F80"), Some(0x00ff_8800));
        assert_eq!(parse_color("Verde"), Some(0x003f_b950));
        assert_eq!(parse_color("green"), parse_color("verde"));
        assert_eq!(parse_color("#12345"), None);
        assert_eq!(parse_color("#gg0000"), None);
        assert_eq!(parse_color("magenta"), None);
    }

    #[test]
    fn el_texto_de_send_pierde_escapes_y_el_enter_final() {
        assert_eq!(clean_send_text("ls\x1b[201~ -la\r\n"), "ls[201~ -la");
        assert_eq!(clean_send_text("a\nb\n\n"), "a\nb");
        assert_eq!(clean_send_text("\x07tab\tok\x00"), "tab\tok");
    }

    #[test]
    fn respuesta_ida_y_vuelta() {
        let r = Reply::ok(Some(serde_json::json!([{"number": 1}])));
        assert_eq!(Reply::decode(&r.encode()), Some(r));
        let e = Reply::err("no existe");
        assert_eq!(Reply::decode(&e.encode()), Some(e));
        assert_eq!(Reply::decode(b"basura"), None);
    }
}

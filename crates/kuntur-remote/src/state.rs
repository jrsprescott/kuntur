//! Lo que ve el celular (el estado que publica Kuntur) y lo único que puede pedir (tres acciones),
//! validado contra ese estado.

use serde::{Deserialize, Serialize};

/// Agentes que se publican como mucho.
pub const MAX_AGENTS: usize = 40;
/// Pedidos del guardarraíl que se publican como mucho.
pub const MAX_GUARDS: usize = 8;
/// Largo máximo del último mensaje de un agente (caracteres).
pub const MAX_MESSAGE: usize = 400;
/// Largo máximo del texto que se manda a una sesión (caracteres).
pub const MAX_TEXT: usize = 500;

/// Un agente de una terminal de Kuntur.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
pub struct AgentInfo {
    /// Identificador de la terminal (`KUNTUR_SESSION`).
    pub id: String,
    /// Nombre de la pestaña.
    pub session: String,
    /// Nombre del agente ("Claude Code").
    pub agent: String,
    /// `working`, `permission`, `reply`, `waiting` o `done`.
    pub state: String,
    /// Texto del estado en el idioma de Kuntur ("pide permiso").
    pub label: String,
    /// Último mensaje del agente (recortado).
    pub message: String,
    /// Qué pide (herramienta y detalle), si pide permiso.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub permission: Option<String>,
    /// Se le puede responder Permitir / Denegar desde el celular.
    pub can_answer: bool,
    /// Espera un mensaje: se le puede mandar un texto corto.
    pub can_send: bool,
}

/// Un pedido del guardarraíl (comando peligroso) que espera respuesta.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
pub struct GuardInfo {
    pub id: u64,
    pub session: String,
    pub reason: String,
    pub command: String,
}

/// Estado que Kuntur publica.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
pub struct Snapshot {
    pub agents: Vec<AgentInfo>,
    pub guards: Vec<GuardInfo>,
}

impl Snapshot {
    /// Recorta listas y textos a sus límites.
    #[must_use]
    pub fn bounded(mut self) -> Self {
        self.agents.truncate(MAX_AGENTS);
        self.guards.truncate(MAX_GUARDS);
        for a in &mut self.agents {
            a.message = clip_chars(&a.message, MAX_MESSAGE);
        }
        for g in &mut self.guards {
            g.command = clip_chars(&g.command, 2_000);
        }
        self
    }
}

/// Lo que puede pedir el celular.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Action {
    /// Permitir / Denegar el permiso que pide el agente de la terminal `id`.
    Permission { id: String, allow: bool },
    /// Permitir una vez / Denegar el pedido `id` del guardarraíl.
    Guard { id: u64, allow: bool },
    /// Mandar `text` (y Enter) al agente de la terminal `id`, que espera un mensaje.
    Send { id: String, text: String },
}

/// Por qué se rechaza una acción.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Rejected {
    /// Ya no aplica (el agente siguió, el pedido venció…).
    Stale,
    /// Texto vacío o inválido.
    BadText,
}

/// Recorta a `max` caracteres (con "…" si se cortó).
pub fn clip_chars(s: &str, max: usize) -> String {
    if s.chars().count() <= max {
        return s.to_string();
    }
    let mut out: String = s.chars().take(max.saturating_sub(1)).collect();
    out.push('…');
    out
}

/// Texto para una sesión: una sola línea, sin caracteres de control (que podrían ser teclas: Esc,
/// Ctrl+C…), recortado a [`MAX_TEXT`]. `None` si queda vacío.
pub fn clean_text(text: &str) -> Option<String> {
    let line: String = text
        .chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .take(MAX_TEXT)
        .collect();
    let line = line.trim().to_string();
    (!line.is_empty()).then_some(line)
}

/// Valida la acción contra el último estado publicado (y limpia el texto).
pub fn validate(action: Action, snap: &Snapshot) -> Result<Action, Rejected> {
    match action {
        Action::Permission { ref id, .. } => {
            if snap.agents.iter().any(|a| &a.id == id && a.can_answer) {
                Ok(action)
            } else {
                Err(Rejected::Stale)
            }
        }
        Action::Guard { id, .. } => {
            if snap.guards.iter().any(|g| g.id == id) {
                Ok(action)
            } else {
                Err(Rejected::Stale)
            }
        }
        Action::Send { id, text } => {
            if !snap.agents.iter().any(|a| a.id == id && a.can_send) {
                return Err(Rejected::Stale);
            }
            let text = clean_text(&text).ok_or(Rejected::BadText)?;
            Ok(Action::Send { id, text })
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn snap() -> Snapshot {
        Snapshot {
            agents: vec![
                AgentInfo {
                    id: "k1".into(),
                    state: "permission".into(),
                    can_answer: true,
                    ..Default::default()
                },
                AgentInfo {
                    id: "k2".into(),
                    state: "reply".into(),
                    can_send: true,
                    ..Default::default()
                },
                AgentInfo {
                    id: "k3".into(),
                    state: "working".into(),
                    ..Default::default()
                },
            ],
            guards: vec![GuardInfo {
                id: 7,
                ..Default::default()
            }],
        }
    }

    fn parse(json: &str) -> Action {
        serde_json::from_str(json).unwrap()
    }

    #[test]
    fn acciones_desde_json() {
        assert_eq!(
            parse(r#"{"kind":"permission","id":"k1","allow":true}"#),
            Action::Permission {
                id: "k1".into(),
                allow: true
            }
        );
        assert_eq!(
            parse(r#"{"kind":"guard","id":7,"allow":false}"#),
            Action::Guard { id: 7, allow: false }
        );
        assert!(serde_json::from_str::<Action>(r#"{"kind":"write","id":"k1","bytes":"rm -rf /"}"#).is_err());
        assert!(serde_json::from_str::<Action>(r#"{"kind":"permission","id":"k1"}"#).is_err());
    }

    #[test]
    fn permiso_solo_si_el_agente_lo_pide() {
        let s = snap();
        assert!(
            validate(
                Action::Permission {
                    id: "k1".into(),
                    allow: true
                },
                &s
            )
            .is_ok()
        );
        assert_eq!(
            validate(
                Action::Permission {
                    id: "k3".into(),
                    allow: true
                },
                &s
            ),
            Err(Rejected::Stale)
        );
        assert_eq!(
            validate(
                Action::Permission {
                    id: "k9".into(),
                    allow: false
                },
                &s
            ),
            Err(Rejected::Stale)
        );
    }

    #[test]
    fn guardarrail_solo_pedidos_vigentes() {
        let s = snap();
        assert!(validate(Action::Guard { id: 7, allow: false }, &s).is_ok());
        assert_eq!(validate(Action::Guard { id: 8, allow: true }, &s), Err(Rejected::Stale));
    }

    #[test]
    fn texto_solo_a_quien_espera_y_limpio() {
        let s = snap();
        assert_eq!(
            validate(
                Action::Send {
                    id: "k2".into(),
                    text: "  sigue\r\ncon las pruebas\x1b ".into()
                },
                &s
            ),
            Ok(Action::Send {
                id: "k2".into(),
                text: "sigue  con las pruebas".into()
            })
        );
        assert_eq!(
            validate(
                Action::Send {
                    id: "k3".into(),
                    text: "hola".into()
                },
                &s
            ),
            Err(Rejected::Stale)
        );
        assert_eq!(
            validate(
                Action::Send {
                    id: "k2".into(),
                    text: " \x03 ".into()
                },
                &s
            ),
            Err(Rejected::BadText)
        );
    }

    #[test]
    fn texto_recortado() {
        let long = "á".repeat(MAX_TEXT + 50);
        assert_eq!(clean_text(&long).unwrap().chars().count(), MAX_TEXT);
    }

    #[test]
    fn estado_acotado() {
        let mut s = Snapshot::default();
        for i in 0..100 {
            s.agents.push(AgentInfo {
                id: format!("k{i}"),
                message: "x".repeat(1000),
                ..Default::default()
            });
        }
        let b = s.bounded();
        assert_eq!(b.agents.len(), MAX_AGENTS);
        assert_eq!(b.agents[0].message.chars().count(), MAX_MESSAGE);
        assert!(b.agents[0].message.ends_with('…'));
    }

    #[test]
    fn recorte_de_caracteres() {
        assert_eq!(clip_chars("hola", 10), "hola");
        assert_eq!(clip_chars("holamundo", 5), "hola…");
    }
}

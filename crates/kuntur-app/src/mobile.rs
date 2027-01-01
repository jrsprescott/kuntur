//! Control desde el celular (Fase 3): qué se publica de cada agente (estado, último mensaje, si se le
//! puede responder) y la URL del QR. Sin GPUI: se prueba aparte; la vista y el servidor viven en
//! `workspace/mobile_view.rs` y `kuntur-remote`.

use std::collections::HashMap;

use kuntur_hook::{EventKind, HookEvent};
use kuntur_remote::AgentInfo;

use crate::agents_panel::AgentRow;
use crate::sidebar::AgentStatus;

/// Horas sin uso que se ofrecen en Configuración (0 = nunca se apaga solo).
pub const IDLE_HOURS: [u32; 4] = [1, 2, 8, 0];
/// Terminales cuyo último mensaje se recuerda como mucho.
const MAX_MESSAGES: usize = 64;

/// Clave estable del estado (la usa la página para el color).
pub fn state_key(s: AgentStatus) -> &'static str {
    match s {
        AgentStatus::Working => "working",
        AgentStatus::Permission => "permission",
        AgentStatus::Reply => "reply",
        AgentStatus::Waiting => "waiting",
        AgentStatus::Done => "done",
    }
}

/// Lo que se publica de un agente. `token` = su terminal; `label` = el estado en el idioma de la
/// interfaz; `message` = su último mensaje, si se conoce.
pub fn agent_info(row: &AgentRow, token: &str, label: &str, message: Option<&str>) -> AgentInfo {
    let status = AgentStatus::of(row);
    let exact = row.exact.as_ref();
    let permission = exact
        .and_then(|e| e.permission.clone())
        .filter(|_| status == AgentStatus::Permission);
    AgentInfo {
        id: token.to_string(),
        session: row.session_name.clone(),
        agent: row.name.clone(),
        state: state_key(status).to_string(),
        label: label.to_string(),
        message: message.unwrap_or_default().to_string(),
        permission,
        // Solo los agentes cuyas teclas de respuesta se conocen (Claude Code, Codex).
        can_answer: status == AgentStatus::Permission && kuntur_agents::can_answer(&row.agent),
        // Terminó su turno o pidió respuesta: espera un mensaje.
        can_send: matches!(status, AgentStatus::Reply | AgentStatus::Done) && exact.is_some(),
    }
}

/// Últimos mensajes de los agentes principales, por terminal.
#[derive(Debug, Default)]
pub struct LastMessages(HashMap<String, String>);

impl LastMessages {
    /// Anota el mensaje del evento (fin de turno o aviso del agente principal).
    pub fn note(&mut self, ev: &HookEvent) {
        if ev.agent_id.is_some() || !matches!(ev.kind, EventKind::Stop | EventKind::Notification) {
            return;
        }
        let Some(msg) = ev.message.as_deref().map(str::trim).filter(|m| !m.is_empty()) else {
            return;
        };
        if !self.0.contains_key(&ev.pane) && self.0.len() >= MAX_MESSAGES {
            return;
        }
        self.0.insert(
            ev.pane.clone(),
            kuntur_remote::state::clip_chars(msg, kuntur_remote::state::MAX_MESSAGE),
        );
    }

    pub fn get(&self, token: &str) -> Option<&str> {
        self.0.get(token).map(String::as_str)
    }

    /// Olvida las terminales cerradas.
    pub fn retain(&mut self, live: impl Fn(&str) -> bool) {
        self.0.retain(|t, _| live(t));
    }
}

#[cfg(test)]
mod tests {
    use kuntur_agents::{AgentState, ExactState, ExactTracker};

    use super::*;

    /// Estado exacto armado como en Kuntur: con eventos de los ganchos.
    fn row(agent: &str, exact: Option<ExactState>) -> AgentRow {
        let exact = exact.and_then(|state| {
            let mut ev = HookEvent {
                pane: "k1".into(),
                agent: Some(agent.into()),
                ts: 1,
                ..Default::default()
            };
            match state {
                ExactState::Permission => {
                    ev.kind = EventKind::Permission;
                    ev.tool = Some("Bash".into());
                    ev.detail = Some("npm test".into());
                }
                ExactState::Reply => {
                    ev.kind = EventKind::Notification;
                    ev.notification = Some("idle_prompt".into());
                }
                ExactState::Done => ev.kind = EventKind::Stop,
                ExactState::Working => ev.kind = EventKind::Prompt,
            }
            let mut t = ExactTracker::default();
            t.apply(&ev, 1);
            t.get("k1").cloned()
        });
        AgentRow {
            session_id: 1,
            session_name: "api".into(),
            task: None,
            folder: None,
            docked: false,
            agent: agent.into(),
            name: "Claude Code".into(),
            pid: 10,
            state: AgentState::Working,
            started_at: 0,
            exact,
        }
    }

    #[test]
    fn pide_permiso_y_se_puede_responder() {
        let a = agent_info(&row("claude", Some(ExactState::Permission)), "k1", "pide permiso", None);
        assert_eq!(a.state, "permission");
        assert!(a.can_answer && !a.can_send);
        assert_eq!(a.permission.as_deref(), Some("Bash · npm test"));
        assert_eq!(a.session, "api");
    }

    #[test]
    fn agente_sin_teclas_conocidas_no_se_responde() {
        let a = agent_info(&row("aider", Some(ExactState::Permission)), "k1", "", None);
        assert!(!a.can_answer);
    }

    #[test]
    fn espera_respuesta_acepta_texto() {
        let a = agent_info(&row("claude", Some(ExactState::Reply)), "k1", "", Some("¿Sigo?"));
        assert!(a.can_send && !a.can_answer);
        assert_eq!(a.message, "¿Sigo?");
        assert_eq!(a.permission, None, "el detalle del permiso solo mientras lo pide");
        let done = agent_info(&row("claude", Some(ExactState::Done)), "k1", "", None);
        assert!(done.can_send);
    }

    #[test]
    fn trabajando_o_sin_eventos_no_acepta_nada() {
        let a = agent_info(&row("claude", Some(ExactState::Working)), "k1", "", None);
        assert!(!a.can_send && !a.can_answer);
        let mut r = row("claude", None);
        r.state = AgentState::Waiting;
        let a = agent_info(&r, "k1", "", None);
        assert_eq!(a.state, "waiting");
        assert!(!a.can_send, "sin estado exacto no se sabe si espera un mensaje");
    }

    fn ev(kind: EventKind, msg: &str, sub: bool) -> HookEvent {
        HookEvent {
            pane: "k1".into(),
            kind,
            message: Some(msg.into()),
            agent_id: sub.then(|| "sub".into()),
            ..Default::default()
        }
    }

    #[test]
    fn ultimo_mensaje_del_agente_principal() {
        let mut m = LastMessages::default();
        m.note(&ev(EventKind::Stop, "  Listo: 3 pruebas nuevas  ", false));
        assert_eq!(m.get("k1"), Some("Listo: 3 pruebas nuevas"));
        m.note(&ev(EventKind::Stop, "del subagente", true));
        m.note(&ev(EventKind::PreTool, "otra cosa", false));
        assert_eq!(m.get("k1"), Some("Listo: 3 pruebas nuevas"));
        m.note(&ev(EventKind::Notification, "Claude needs your permission", false));
        assert_eq!(m.get("k1"), Some("Claude needs your permission"));
        m.retain(|t| t != "k1");
        assert_eq!(m.get("k1"), None);
    }

    #[test]
    fn mensajes_acotados() {
        let mut m = LastMessages::default();
        for i in 0..200 {
            let mut e = ev(EventKind::Stop, &"x".repeat(2000), false);
            e.pane = format!("k{i}");
            m.note(&e);
        }
        assert_eq!(m.0.len(), MAX_MESSAGES);
        assert!(m.get("k0").unwrap().chars().count() <= kuntur_remote::state::MAX_MESSAGE);
    }
}

//! Estado exacto de los agentes (F5b) a partir de los eventos de los hooks (named pipe) y del
//! OSC 7501: trabajando / esperando permiso / esperando respuesta / terminado, la acción actual,
//! los subagentes con la suya y los comandos que sugirió en su último mensaje. Lógica pura: la UI
//! le pasa los eventos y lee el resultado por terminal (`KUNTUR_SESSION`).

use std::collections::HashMap;

use kuntur_hook::{EventKind, HookEvent, PromptCache};

use crate::running::AgentState;
use crate::suggest::suggested_commands;

/// Subagentes que se recuerdan por agente (los terminados más viejos se olvidan primero).
pub const MAX_SUBAGENTS: usize = 12;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ExactState {
    Working,
    /// Pide permiso para usar una herramienta.
    Permission,
    /// Espera una respuesta del usuario (pregunta, `idle_prompt`).
    Reply,
    /// Terminó su turno.
    Done,
}

impl ExactState {
    /// Estado grueso para filtros, pestañas y alertas.
    pub fn coarse(self) -> AgentState {
        match self {
            ExactState::Working => AgentState::Working,
            _ => AgentState::Waiting,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            ExactState::Working => "trabajando",
            ExactState::Permission => "pide permiso",
            ExactState::Reply => "espera respuesta",
            ExactState::Done => "terminó",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SubAgent {
    pub id: String,
    /// Tipo (`Explore`, `Plan`, `general-purpose`…).
    pub kind: String,
    pub action: Option<String>,
    pub working: bool,
    /// Segundos Unix del último cambio.
    pub since: u64,
    last_ts: u64,
}

/// Pasos que se recuerdan por agente (los últimos).
pub const MAX_STEPS: usize = 3;
/// Largo máximo de la tarea y del resumen que se guardan (caracteres).
const MAX_LINE: usize = 160;

/// Una herramienta que usó (o está usando) el agente.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Step {
    pub tool: String,
    /// Comando, archivo, patrón…
    pub detail: Option<String>,
    /// Qué hace, en palabras del agente.
    pub note: Option<String>,
    pub done: bool,
}

/// Lo que se sabe del agente de una terminal.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PaneAgent {
    /// Id del agente en el catálogo (`claude`…).
    pub agent: String,
    pub state: ExactState,
    /// "Bash · npm test" mientras corre una herramienta.
    pub action: Option<String>,
    /// Qué pide permitir ("Bash · rm -rf dist").
    pub permission: Option<String>,
    pub subagents: Vec<SubAgent>,
    /// Comandos de shell sugeridos en su último mensaje.
    pub suggestions: Vec<String>,
    /// Segundos Unix del último cambio de estado.
    pub since: u64,
    last_ts: u64,
    /// Modelo en uso (línea de estado o cambio de modelo; 0.6.0).
    pub model: Option<String>,
    /// Porcentaje del contexto usado, redondeado (línea de estado).
    pub context_pct: Option<u8>,
    /// Caché del prompt: cuándo vence (línea de estado de Claude Code).
    pub cache: Option<PromptCache>,
    /// El último turno terminó por un error de la API (`rate_limit`, `billing_error`…).
    pub failure: Option<String>,
    /// Tareas de la sesión (`TaskCreated` / `TaskCompleted`, 0.7.0): id y si se completó.
    pub tasks: Vec<(String, bool)>,
    /// Chat del agente y el comienzo de su primer pedido: la tarea mientras no haya título (0.9.0).
    pub chat: Option<String>,
    pub task: Option<String>,
    /// Últimas herramientas del turno, de la más vieja a la actual.
    pub steps: Vec<Step>,
    /// Comando completo que pide permiso.
    pub command: Option<String>,
    /// Primera línea de su último mensaje.
    pub summary: Option<String>,
    /// Costo del chat en centavos de dólar, si lo informa.
    pub cost_cents: Option<u32>,
}

impl PaneAgent {
    fn new(agent: &str, now: u64) -> Self {
        Self {
            agent: agent.to_string(),
            state: ExactState::Done,
            action: None,
            permission: None,
            subagents: Vec::new(),
            suggestions: Vec::new(),
            since: now,
            last_ts: 0,
            model: None,
            context_pct: None,
            cache: None,
            failure: None,
            tasks: Vec::new(),
            chat: None,
            task: None,
            steps: Vec::new(),
            command: None,
            summary: None,
            cost_cents: None,
        }
    }

    /// Anota el chat (uno nuevo empieza sin tarea, costo ni pasos) y, con el primer pedido, la tarea.
    fn note_chat(&mut self, ev: &HookEvent) {
        if ev.chat.is_some() && ev.chat != self.chat {
            if self.chat.is_some() {
                self.task = None;
                self.cost_cents = None;
                self.summary = None;
                self.steps.clear();
            }
            self.chat.clone_from(&ev.chat);
        }
        if ev.kind == EventKind::Prompt && self.task.is_none() {
            self.task = ev.prompt.as_deref().and_then(task_from_prompt);
        }
    }

    /// Anota la herramienta que empieza o termina.
    fn note_step(&mut self, ev: &HookEvent) {
        let Some(tool) = &ev.tool else { return };
        let step = Step {
            tool: tool.clone(),
            detail: ev.detail.clone(),
            note: ev.note.clone(),
            done: ev.kind == EventKind::PostTool,
        };
        if step.done
            && let Some(open) = self
                .steps
                .iter_mut()
                .find(|s| !s.done && s.tool == step.tool && s.detail == step.detail)
        {
            open.done = true;
            return;
        }
        if self.steps.len() >= MAX_STEPS {
            self.steps.remove(0);
        }
        self.steps.push(step);
    }

    /// La herramienta que está usando ahora.
    pub fn current_step(&self) -> Option<&Step> {
        self.steps.iter().rev().find(|s| !s.done)
    }

    /// Evento de un subagente (o compañero del equipo) `id`: actualiza su fila y, si pide permiso o
    /// empieza a trabajar, el estado de la terminal principal. `false` si el evento es viejo.
    fn apply_subagent(&mut self, id: &str, ev: &HookEvent, action: Option<String>, now: u64) -> bool {
        // Un compañero que nunca empezó en esta terminal no gana una fila "libre" vacía.
        if ev.kind == EventKind::TeammateIdle && !self.subagents.iter().any(|s| s.id == id) {
            return false;
        }
        let sub = self.subagent(id, ev.agent_type.as_deref(), now);
        // El pipe puede entregar desordenado: un evento más viejo que el último no cuenta.
        if ev.ts != 0 && ev.ts < sub.last_ts {
            return false;
        }
        sub.last_ts = ev.ts;
        sub.since = now;
        match ev.kind {
            EventKind::SubagentStart => {
                sub.working = true;
                sub.action = None;
            }
            EventKind::PreTool => {
                sub.working = true;
                sub.action.clone_from(&action);
            }
            EventKind::PostTool => sub.action = None,
            EventKind::SubagentStop | EventKind::TeammateIdle => {
                sub.working = false;
                sub.action = None;
            }
            _ => {}
        }
        let kind = sub.kind.clone();
        match ev.kind {
            EventKind::Permission => {
                self.permission = action.map(|a| format!("{kind} · {a}"));
                self.set_state(ExactState::Permission, now);
            }
            EventKind::PreTool | EventKind::SubagentStart if self.state != ExactState::Working => {
                self.set_state(ExactState::Working, now);
            }
            _ => {}
        }
        true
    }

    /// Anota una tarea creada o completada. `false` si no cambió nada.
    fn track_task(&mut self, id: Option<&str>, done: bool) -> bool {
        let Some(id) = id else { return false };
        if let Some(t) = self.tasks.iter_mut().find(|(t, _)| t == id) {
            t.1 = done;
        } else if self.tasks.len() < MAX_TASKS {
            self.tasks.push((id.to_string(), done));
        } else {
            return false;
        }
        true
    }

    fn set_state(&mut self, state: ExactState, now: u64) {
        if self.state != state {
            self.state = state;
            self.since = now;
        }
    }

    /// Subagentes trabajando / total.
    pub fn subagent_counts(&self) -> (usize, usize) {
        (
            self.subagents.iter().filter(|s| s.working).count(),
            self.subagents.len(),
        )
    }

    fn subagent(&mut self, id: &str, kind: Option<&str>, now: u64) -> &mut SubAgent {
        let pos = if let Some(p) = self.subagents.iter().position(|s| s.id == id) {
            p
        } else {
            if self.subagents.len() >= MAX_SUBAGENTS
                && let Some(old) = self
                    .subagents
                    .iter()
                    .enumerate()
                    .filter(|(_, s)| !s.working)
                    .min_by_key(|(_, s)| s.since)
                    .map(|(i, _)| i)
            {
                self.subagents.remove(old);
            }
            self.subagents.push(SubAgent {
                id: id.to_string(),
                kind: kind.unwrap_or("subagente").to_string(),
                action: None,
                working: true,
                since: now,
                last_ts: 0,
            });
            self.subagents.len() - 1
        };
        let sub = &mut self.subagents[pos];
        if let Some(k) = kind {
            sub.kind = k.to_string();
        }
        sub
    }
}

/// La tarea según el pedido del usuario: su primera línea con texto, sin comandos del agente
/// (`/model`) ni etiquetas, recortada.
pub fn task_from_prompt(prompt: &str) -> Option<String> {
    let line = prompt
        .lines()
        .map(str::trim)
        .find(|l| !l.is_empty() && !l.starts_with(['/', '<', '#', '!', '[']))?;
    Some(short_line(line))
}

/// Una línea con espacios simples y hasta [`MAX_LINE`] caracteres.
fn short_line(line: &str) -> String {
    let text = line.split_whitespace().collect::<Vec<_>>().join(" ");
    if text.chars().count() <= MAX_LINE {
        return text;
    }
    let mut cut: String = text.chars().take(MAX_LINE - 1).collect();
    cut.push('…');
    cut
}

/// "Bash · npm test" o solo "Bash".
pub fn action_text(tool: Option<&str>, detail: Option<&str>) -> Option<String> {
    match (tool, detail) {
        (Some(t), Some(d)) => Some(format!("{t} · {d}")),
        (Some(t), None) => Some(t.to_string()),
        (None, Some(d)) => Some(d.to_string()),
        (None, None) => None,
    }
}

/// Estado exacto de cada terminal de Kuntur.
#[derive(Clone, Debug, Default)]
pub struct ExactTracker {
    panes: HashMap<String, PaneAgent>,
}

impl ExactTracker {
    pub fn get(&self, pane: &str) -> Option<&PaneAgent> {
        self.panes.get(pane)
    }

    pub fn panes(&self) -> impl Iterator<Item = (&String, &PaneAgent)> {
        self.panes.iter()
    }

    /// Olvida la terminal (su agente se cerró).
    pub fn forget(&mut self, pane: &str) {
        self.panes.remove(pane);
    }

    /// Olvida las terminales que ya no existen.
    pub fn retain(&mut self, keep: impl Fn(&str) -> bool) {
        self.panes.retain(|k, _| keep(k));
    }

    /// El usuario respondió desde Kuntur (Permitir / Rechazar): vuelve a trabajar hasta el próximo evento.
    pub fn answered(&mut self, pane: &str, now: u64) {
        if let Some(p) = self.panes.get_mut(pane) {
            p.permission = None;
            p.command = None;
            p.set_state(ExactState::Working, now);
        }
    }

    /// Línea de estado: modelo, contexto y caché del agente que ya se conoce (no crea uno).
    fn apply_status_line(&mut self, ev: &HookEvent) -> bool {
        let Some(p) = self.panes.get_mut(&ev.pane) else {
            return false;
        };
        let before = (p.model.clone(), p.context_pct, p.cache, p.cost_cents);
        if let Some(usd) = ev.cost_usd {
            p.cost_cents = Some(cents(usd));
        }
        if ev.model.is_some() {
            p.model.clone_from(&ev.model);
        }
        if let Some(pct) = ev.context_pct {
            p.context_pct = Some(percent(pct));
        }
        // Sin dato (chat nuevo, o la caché apagada) el vencimiento anterior ya no vale.
        p.cache = ev.cache;
        before != (p.model.clone(), p.context_pct, p.cache, p.cost_cents)
    }

    /// Aplica un evento de un hook. `now`: segundos Unix. Devuelve `true` si algo cambió.
    pub fn apply(&mut self, ev: &HookEvent, now: u64) -> bool {
        if ev.pane.is_empty() {
            return false;
        }
        // Línea de estado: modelo y contexto del agente que ya se conoce (no crea uno).
        if ev.kind == EventKind::StatusLine {
            return self.apply_status_line(ev);
        }
        if ev.kind == EventKind::SessionEnd {
            return self.panes.remove(&ev.pane).is_some();
        }
        let agent = ev.agent.as_deref().unwrap_or("claude");
        let p = self
            .panes
            .entry(ev.pane.clone())
            .or_insert_with(|| PaneAgent::new(agent, now));
        p.agent = agent.to_string();
        let action = action_text(ev.tool.as_deref(), ev.detail.as_deref());

        // Eventos de un subagente: actualizan su fila (y el permiso, que se ve en la terminal principal).
        let sub_event = matches!(
            ev.kind,
            EventKind::PreTool
                | EventKind::PostTool
                | EventKind::Permission
                | EventKind::SubagentStart
                | EventKind::SubagentStop
                | EventKind::TeammateIdle
        );
        if let (Some(id), true) = (ev.agent_id.as_deref(), sub_event) {
            return p.apply_subagent(id, ev, action, now);
        }

        if ev.ts != 0 && ev.ts < p.last_ts {
            return false;
        }
        p.last_ts = ev.ts;
        p.note_chat(ev);
        match ev.kind {
            EventKind::SessionStart => {
                p.action = None;
                p.permission = None;
                p.set_state(ExactState::Done, now);
            }
            EventKind::Prompt => {
                p.steps.clear();
                p.summary = None;
                p.command = None;
                p.action = None;
                p.permission = None;
                p.failure = None;
                p.suggestions.clear();
                p.subagents.retain(|s| s.working);
                p.set_state(ExactState::Working, now);
            }
            EventKind::PreTool => {
                p.note_step(ev);
                p.action = action;
                p.permission = None;
                p.command = None;
                p.set_state(ExactState::Working, now);
            }
            EventKind::PostTool => {
                p.note_step(ev);
                p.action = None;
                p.permission = None;
                p.command = None;
                p.set_state(ExactState::Working, now);
            }
            EventKind::Permission => {
                p.permission = action.or_else(|| p.action.clone());
                p.command.clone_from(&ev.command);
                p.set_state(ExactState::Permission, now);
            }
            EventKind::Notification => match ev.notification.as_deref() {
                Some("permission_prompt") => {
                    if p.permission.is_none() {
                        p.permission = p.action.clone();
                    }
                    p.set_state(ExactState::Permission, now);
                }
                Some("idle_prompt" | "elicitation_dialog" | "elicitation_url_dialog" | "agent_needs_input") => {
                    p.set_state(ExactState::Reply, now);
                }
                _ => return false,
            },
            EventKind::Stop => {
                p.action = None;
                p.permission = None;
                for s in &mut p.subagents {
                    s.working = false;
                    s.action = None;
                }
                for s in &mut p.steps {
                    s.done = true;
                }
                p.command = None;
                p.summary = ev.message.as_deref().and_then(task_from_prompt);
                p.suggestions = ev.message.as_deref().map_or_default(suggested_commands);
                p.set_state(ExactState::Done, now);
            }
            EventKind::StopFailure | EventKind::Interrupt => {
                p.action = None;
                p.permission = None;
                for s in &mut p.subagents {
                    s.working = false;
                    s.action = None;
                }
                p.failure = if ev.kind == EventKind::StopFailure {
                    Some(ev.message.clone().unwrap_or_else(|| "unknown".into()))
                } else {
                    None
                };
                p.set_state(ExactState::Done, now);
            }
            EventKind::ModelSwitch => {
                if ev.model.is_none() {
                    return false;
                }
                p.model.clone_from(&ev.model);
            }
            EventKind::Compacted => {
                if p.context_pct.take().is_none() {
                    return false;
                }
            }
            EventKind::TaskCreated | EventKind::TaskCompleted => {
                return p.track_task(ev.detail.as_deref(), ev.kind == EventKind::TaskCompleted);
            }
            // Sin `agent_id`: se ignoran (no hay a quién atribuirlos).
            EventKind::SubagentStart
            | EventKind::SubagentStop
            | EventKind::TeammateIdle
            | EventKind::SessionEnd
            | EventKind::StatusLine => {
                return false;
            }
        }
        true
    }

    /// Aplica un OSC 7501 de la terminal. `state = None` es "el agente se cerró".
    pub fn apply_signal(
        &mut self,
        pane: &str,
        state: Option<ExactState>,
        agent: Option<&str>,
        action: Option<String>,
        now: u64,
    ) {
        let Some(state) = state else {
            self.panes.remove(pane);
            return;
        };
        let p = self
            .panes
            .entry(pane.to_string())
            .or_insert_with(|| PaneAgent::new(agent.unwrap_or("agente"), now));
        if let Some(a) = agent {
            p.agent = a.to_string();
        }
        match state {
            ExactState::Permission => {
                if action.is_some() {
                    p.permission = action;
                }
            }
            ExactState::Working => {
                p.permission = None;
                p.action = action;
            }
            _ => {
                p.permission = None;
                p.action = None;
            }
        }
        p.set_state(state, now);
    }
}

/// Tareas que se recuerdan por agente.
const MAX_TASKS: usize = 200;

/// Dólares a centavos, redondeado (negativos → 0).
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "con `as` satura en los extremos: un costo enorme queda en el máximo"
)]
fn cents(usd: f64) -> u32 {
    (usd * 100.0).round() as u32
}

/// Porcentaje de 0 a 100, redondeado.
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "el valor ya está acotado a 0..=100 y redondeado"
)]
fn percent(p: f64) -> u8 {
    p.clamp(0.0, 100.0).round() as u8
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ev(kind: EventKind, ts: u64) -> HookEvent {
        HookEvent {
            pane: "k1".into(),
            kind,
            ts,
            agent: Some("claude".into()),
            ..HookEvent::default()
        }
    }

    fn tool(kind: EventKind, ts: u64, name: &str, detail: &str) -> HookEvent {
        HookEvent {
            tool: Some(name.into()),
            detail: Some(detail.into()),
            ..ev(kind, ts)
        }
    }

    #[test]
    fn compactado_y_tareas() {
        let mut t = ExactTracker::default();
        assert!(t.apply(&ev(EventKind::Prompt, 1), 100));
        let status = HookEvent {
            context_pct: Some(73.2),
            ..ev(EventKind::StatusLine, 2)
        };
        assert!(t.apply(&status, 101));
        assert_eq!(t.get("k1").unwrap().context_pct, Some(73));
        // Tras compactar, el porcentaje anterior ya no vale.
        assert!(t.apply(&ev(EventKind::Compacted, 3), 102));
        assert_eq!(t.get("k1").unwrap().context_pct, None);
        let task = |kind, ts, id: &str| HookEvent {
            detail: Some(id.into()),
            ..ev(kind, ts)
        };
        assert!(t.apply(&task(EventKind::TaskCreated, 4, "a"), 103));
        assert!(t.apply(&task(EventKind::TaskCreated, 5, "b"), 104));
        assert!(t.apply(&task(EventKind::TaskCompleted, 6, "a"), 105));
        assert_eq!(
            t.get("k1").unwrap().tasks,
            [("a".to_string(), true), ("b".to_string(), false)]
        );
        assert!(!t.apply(&ev(EventKind::TaskCreated, 7), 106));
        // Un compañero del equipo queda libre: su fila deja de trabajar; sin id no hay a quién.
        let mut start = ev(EventKind::SubagentStart, 8);
        start.agent_id = Some("a1".into());
        assert!(t.apply(&start, 107));
        let mut idle = ev(EventKind::TeammateIdle, 9);
        idle.agent_id = Some("a1".into());
        assert!(t.apply(&idle, 108));
        assert!(!t.get("k1").unwrap().subagents.iter().any(|s| s.working));
        assert!(!t.apply(&ev(EventKind::TeammateIdle, 10), 109));
        let mut stranger = ev(EventKind::TeammateIdle, 11);
        stranger.agent_id = Some("desconocido".into());
        assert!(!t.apply(&stranger, 110));
        assert_eq!(t.get("k1").unwrap().subagents.len(), 1, "sin fila fantasma");
    }

    fn sub(mut e: HookEvent, id: &str, kind: &str) -> HookEvent {
        e.agent_id = Some(id.into());
        e.agent_type = Some(kind.into());
        e
    }

    #[test]
    fn cache_de_la_linea_de_estado() {
        let mut t = ExactTracker::default();
        t.apply(&ev(EventKind::Prompt, 1), 100);
        let cache = Some(PromptCache {
            expires_at: 3_700,
            recache_tokens: Some(45_000),
        });
        let line = HookEvent {
            cache,
            ..ev(EventKind::StatusLine, 2)
        };
        assert!(t.apply(&line, 101));
        assert_eq!(t.get("k1").unwrap().cache, cache);
        assert!(!t.apply(&line, 102), "sin cambios no se redibuja");
        // Un chat nuevo todavía no tiene caché.
        assert!(t.apply(&ev(EventKind::StatusLine, 3), 103));
        assert_eq!(t.get("k1").unwrap().cache, None);
    }

    #[test]
    fn tarea_pasos_y_costo_del_chat() {
        let mut t = ExactTracker::default();
        let prompt = |ts, chat: &str, text: &str| HookEvent {
            chat: Some(chat.into()),
            prompt: Some(text.into()),
            ..ev(EventKind::Prompt, ts)
        };
        t.apply(&prompt(1, "c1", "/model\n\nCorrige el   total"), 100);
        t.apply(&prompt(2, "c1", "sí, sigue"), 101);
        assert_eq!(t.get("k1").unwrap().task.as_deref(), Some("Corrige el total"));
        for (i, file) in ["a.rs", "b.rs", "c.rs", "d.rs"].iter().enumerate() {
            let ts = 10 + u64::try_from(i).unwrap() * 2;
            t.apply(&tool(EventKind::PreTool, ts, "Read", file), 102);
            assert_eq!(
                t.get("k1").unwrap().current_step().unwrap().detail.as_deref(),
                Some(*file)
            );
            t.apply(&tool(EventKind::PostTool, ts + 1, "Read", file), 102);
        }
        let p = t.get("k1").unwrap();
        assert_eq!(p.steps.len(), MAX_STEPS, "solo los últimos, sin repetir el que termina");
        assert!(p.current_step().is_none());
        let cost = HookEvent {
            cost_usd: Some(0.416),
            ..ev(EventKind::StatusLine, 30)
        };
        assert!(t.apply(&cost, 103));
        assert_eq!(t.get("k1").unwrap().cost_cents, Some(42));
        // Otro chat en la misma terminal empieza de cero.
        t.apply(&prompt(40, "c2", "Otra cosa"), 104);
        let p = t.get("k1").unwrap();
        assert_eq!((p.task.as_deref(), p.cost_cents), (Some("Otra cosa"), None));
    }

    #[test]
    fn la_tarea_es_la_primera_linea_con_texto() {
        assert_eq!(
            task_from_prompt("<tag>\n  Hola  mundo \nmás"),
            Some("Hola mundo".into())
        );
        assert_eq!(task_from_prompt("/clear"), None);
        assert_eq!(task_from_prompt(&"á".repeat(400)).unwrap().chars().count(), MAX_LINE);
    }

    #[test]
    fn el_permiso_guarda_el_comando_completo_hasta_responder() {
        let mut t = ExactTracker::default();
        let ask = HookEvent {
            command: Some("npm install\n stripe".into()),
            ..tool(EventKind::Permission, 1, "Bash", "npm install …")
        };
        t.apply(&ask, 100);
        assert_eq!(t.get("k1").unwrap().command.as_deref(), Some("npm install\n stripe"));
        t.answered("k1", 101);
        assert_eq!(t.get("k1").unwrap().command, None);
    }

    #[test]
    fn ciclo_de_un_turno() {
        let mut t = ExactTracker::default();
        assert!(t.apply(&ev(EventKind::SessionStart, 1), 100));
        assert_eq!(t.get("k1").unwrap().state, ExactState::Done);
        t.apply(&ev(EventKind::Prompt, 2), 101);
        let p = t.get("k1").unwrap();
        assert_eq!((p.state, p.since), (ExactState::Working, 101));
        t.apply(&tool(EventKind::PreTool, 3, "Bash", "npm test"), 102);
        assert_eq!(t.get("k1").unwrap().action.as_deref(), Some("Bash · npm test"));
        // El estado no cambió: el tiempo sigue contando desde que empezó a trabajar.
        assert_eq!(t.get("k1").unwrap().since, 101);
        t.apply(&tool(EventKind::PostTool, 4, "Bash", "npm test"), 103);
        assert_eq!(t.get("k1").unwrap().action, None);
        let mut stop = ev(EventKind::Stop, 5);
        stop.message = Some("Listo. Para probar:\n```bash\nnpm test\n```".into());
        t.apply(&stop, 104);
        let p = t.get("k1").unwrap();
        assert_eq!(p.state, ExactState::Done);
        assert_eq!(p.state.coarse(), AgentState::Waiting);
        assert_eq!(p.suggestions, ["npm test"]);
        // Un mensaje nuevo limpia las sugerencias.
        t.apply(&ev(EventKind::Prompt, 6), 105);
        assert!(t.get("k1").unwrap().suggestions.is_empty());
        assert!(t.apply(&ev(EventKind::SessionEnd, 7), 106));
        assert!(t.get("k1").is_none());
    }

    #[test]
    fn permisos_y_notificaciones() {
        let mut t = ExactTracker::default();
        t.apply(&ev(EventKind::Prompt, 1), 100);
        t.apply(&tool(EventKind::PreTool, 2, "Bash", "rm -rf dist"), 100);
        t.apply(&tool(EventKind::Permission, 3, "Bash", "rm -rf dist"), 101);
        let p = t.get("k1").unwrap();
        assert_eq!(p.state, ExactState::Permission);
        assert_eq!(p.permission.as_deref(), Some("Bash · rm -rf dist"));
        // Responder desde Kuntur: vuelve a trabajar.
        t.answered("k1", 102);
        assert_eq!(t.get("k1").unwrap().state, ExactState::Working);
        assert_eq!(t.get("k1").unwrap().permission, None);
        // Notification permission_prompt sin PermissionRequest: usa la acción en curso.
        let mut n = ev(EventKind::Notification, 4);
        n.notification = Some("permission_prompt".into());
        t.apply(&n, 103);
        assert_eq!(t.get("k1").unwrap().state, ExactState::Permission);
        assert_eq!(t.get("k1").unwrap().permission.as_deref(), Some("Bash · rm -rf dist"));
        n.notification = Some("idle_prompt".into());
        n.ts = 5;
        t.apply(&n, 104);
        assert_eq!(t.get("k1").unwrap().state, ExactState::Reply);
        // Notificaciones que no son de estado no cambian nada.
        n.notification = Some("auth_success".into());
        n.ts = 6;
        assert!(!t.apply(&n, 105));
        assert_eq!(t.get("k1").unwrap().state, ExactState::Reply);
    }

    #[test]
    fn subagentes_con_su_accion() {
        let mut t = ExactTracker::default();
        t.apply(&ev(EventKind::Prompt, 1), 100);
        t.apply(&sub(ev(EventKind::SubagentStart, 2), "a1", "Explore"), 101);
        t.apply(&sub(ev(EventKind::SubagentStart, 3), "a2", "Plan"), 101);
        t.apply(
            &sub(tool(EventKind::PreTool, 4, "Grep", "\"fn main\""), "a1", "Explore"),
            102,
        );
        t.apply(&sub(tool(EventKind::PreTool, 5, "Read", "main.rs"), "a2", "Plan"), 102);
        let p = t.get("k1").unwrap();
        assert_eq!(p.subagent_counts(), (2, 2));
        assert_eq!(p.subagents[0].action.as_deref(), Some("Grep · \"fn main\""));
        assert_eq!(p.subagents[1].kind, "Plan");
        // La acción del principal no cambia con las de los subagentes.
        assert_eq!(p.action, None);
        t.apply(&sub(ev(EventKind::SubagentStop, 6), "a1", "Explore"), 103);
        assert_eq!(t.get("k1").unwrap().subagent_counts(), (1, 2));
        // Un subagente pide permiso: lo muestra el agente principal.
        t.apply(
            &sub(tool(EventKind::Permission, 7, "Bash", "cargo test"), "a2", "Plan"),
            104,
        );
        let p = t.get("k1").unwrap();
        assert_eq!(p.state, ExactState::Permission);
        assert_eq!(p.permission.as_deref(), Some("Plan · Bash · cargo test"));
        // Stop: todos terminan; el siguiente mensaje olvida los terminados.
        t.apply(&ev(EventKind::Stop, 8), 105);
        assert_eq!(t.get("k1").unwrap().subagent_counts(), (0, 2));
        t.apply(&ev(EventKind::Prompt, 9), 106);
        assert!(t.get("k1").unwrap().subagents.is_empty());
    }

    #[test]
    fn un_evento_viejo_no_pisa_uno_nuevo() {
        let mut t = ExactTracker::default();
        // Llegan al revés: Stop (ts 20) antes que el PreTool (ts 10).
        t.apply(&ev(EventKind::Stop, 20), 100);
        assert!(!t.apply(&tool(EventKind::PreTool, 10, "Bash", "x"), 101));
        assert_eq!(t.get("k1").unwrap().state, ExactState::Done);
        // Igual en un subagente.
        t.apply(&sub(ev(EventKind::SubagentStop, 30), "a", "Explore"), 102);
        assert!(!t.apply(&sub(tool(EventKind::PreTool, 25, "Read", "x"), "a", "Explore"), 103));
        assert!(!t.get("k1").unwrap().subagents[0].working);
    }

    #[test]
    fn limite_de_subagentes_olvida_los_terminados_mas_viejos() {
        let mut t = ExactTracker::default();
        for i in 0..MAX_SUBAGENTS as u64 {
            let id = format!("s{i}");
            t.apply(&sub(ev(EventKind::SubagentStart, i * 2 + 1), &id, "Explore"), 100 + i);
            if i < 3 {
                t.apply(&sub(ev(EventKind::SubagentStop, i * 2 + 2), &id, "Explore"), 100 + i);
            }
        }
        t.apply(&sub(ev(EventKind::SubagentStart, 1000), "nuevo", "Plan"), 500);
        let p = t.get("k1").unwrap();
        assert_eq!(p.subagents.len(), MAX_SUBAGENTS);
        assert!(p.subagents.iter().all(|s| s.id != "s0"));
        assert!(p.subagents.iter().any(|s| s.id == "nuevo"));
    }

    #[test]
    fn senales_osc_7501() {
        let mut t = ExactTracker::default();
        t.apply_signal(
            "k9",
            Some(ExactState::Working),
            Some("codex"),
            Some("compilando".into()),
            10,
        );
        let p = t.get("k9").unwrap();
        assert_eq!((p.agent.as_str(), p.state), ("codex", ExactState::Working));
        assert_eq!(p.action.as_deref(), Some("compilando"));
        t.apply_signal("k9", Some(ExactState::Permission), None, Some("rm x".into()), 11);
        assert_eq!(t.get("k9").unwrap().permission.as_deref(), Some("rm x"));
        assert_eq!(t.get("k9").unwrap().agent, "codex");
        t.apply_signal("k9", None, None, None, 12);
        assert!(t.get("k9").is_none());
        // Eventos sin terminal o de la línea de estado no crean nada.
        let mut e = ev(EventKind::Prompt, 1);
        e.pane.clear();
        assert!(!t.apply(&e, 1));
        assert!(!t.apply(&ev(EventKind::StatusLine, 1), 1));
        assert!(t.get("k1").is_none());
    }
}

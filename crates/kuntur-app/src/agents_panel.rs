//! Lógica del panel de agentes (sin GPUI): filas, filtro Todos / Esperando / Trabajando, búsqueda,
//! tiempos y textos del anillo de límites. El `Workspace` la dibuja.

use kuntur_agents::{AgentState, ExactState, PaneAgent};
use kuntur_usage::codex::Limits;

use crate::command_palette::matches;

/// Desde qué porcentaje de contexto usado se avisa en la fila.
const CONTEXT_ALERT: u8 = 80;

/// Un agente corriendo en una terminal (principal o acoplada) de una sesión, listo para mostrar.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AgentRow {
    pub session_id: u64,
    pub session_name: String,
    /// La tarea: nombre puesto a mano, título del chat o comienzo del pedido (0.9.0). `None` si no se
    /// sabe: se muestra el nombre del agente.
    pub task: Option<String>,
    /// Carpeta donde trabaja (solo el nombre).
    pub folder: Option<String>,
    /// Corre en la terminal acoplada de la sesión.
    pub docked: bool,
    /// Id del agente en el catálogo.
    pub agent: String,
    /// Nombre para mostrar ("Agente" si ya no está en el catálogo).
    pub name: String,
    pub pid: u32,
    pub state: AgentState,
    /// Segundos Unix en que arrancó.
    pub started_at: u64,
    /// Estado exacto (hooks / OSC 7501), acción, subagentes y sugerencias, si llegan eventos. Sin
    /// eventos, `state` sale de la heurística por actividad.
    pub exact: Option<PaneAgent>,
}

impl AgentRow {
    pub fn name(&self) -> &str {
        &self.name
    }

    /// Título de la fila: la tarea o, si no se sabe, el agente.
    pub fn title(&self) -> &str {
        self.task.as_deref().unwrap_or(&self.name)
    }

    /// Qué hace, en palabras, sin la carpeta.
    pub fn status_text(&self) -> String {
        use crate::i18n::{T, t};
        let Some(e) = &self.exact else {
            return t(match self.state {
                AgentState::Working => T::WorkingWorking,
                AgentState::Waiting => T::RowWaits,
            })
            .to_string();
        };
        match e.state {
            ExactState::Working => crate::agent_words::working_text(e),
            ExactState::Permission => t(T::RowAsks).to_string(),
            ExactState::Reply => t(T::RowReply).to_string(),
            ExactState::Done => e
                .failure
                .as_deref()
                .map_or_else(|| t(T::RowDone).to_string(), |f| failure_label(f).to_string()),
        }
    }

    /// Segunda línea de la fila: "kuntur · Editando pago.rs"; si te necesita, solo eso.
    pub fn subtitle(&self) -> String {
        let status = self.status_text();
        match &self.folder {
            Some(folder) if !matches!(self.exact_state(), Some(ExactState::Permission | ExactState::Reply)) => {
                format!("{folder} · {status}")
            }
            _ => status,
        }
    }

    /// Contexto usado cuando ya queda poco.
    pub fn context_alert(&self) -> Option<u8> {
        self.exact.as_ref()?.context_pct.filter(|&p| p >= CONTEXT_ALERT)
    }

    /// "web" o "web · acoplada".
    pub fn place(&self) -> String {
        place(&self.session_name, self.docked)
    }

    /// Clave estable de la fila: el PID del agente, o (sin proceso conocido, solo por eventos) la
    /// terminal.
    pub fn key(&self) -> u64 {
        if self.pid != 0 {
            u64::from(self.pid)
        } else {
            (1 << 40) | (self.session_id << 1) | u64::from(self.docked)
        }
    }

    pub fn exact_state(&self) -> Option<ExactState> {
        self.exact.as_ref().map(|e| e.state)
    }

    /// Texto del estado: el exacto si se conoce ("pide permiso", "espera respuesta", "terminó"…).
    pub fn state_label(&self) -> &'static str {
        match (self.exact_state(), self.state) {
            (Some(e), _) => e.label(),
            (None, AgentState::Working) => "trabajando",
            (None, AgentState::Waiting) => "esperando",
        }
    }

    /// Lo que se ve en la segunda línea después de la sesión: la acción actual mientras trabaja
    /// ("Bash · npm test") o el estado.
    pub fn detail(&self) -> String {
        let main = match &self.exact {
            Some(e) if e.state == ExactState::Working => {
                e.action.clone().unwrap_or_else(|| e.state.label().to_string())
            }
            _ => self.state_label().to_string(),
        };
        match self.extra() {
            Some(extra) => format!("{main} · {extra}"),
            None => main,
        }
    }

    /// Modelo y contexto usado (de la línea de estado de Claude Code), o por qué se detuvo:
    /// "Opus · 23 % ctx", "⚠ límite de uso". `None` si no se sabe nada.
    pub fn extra(&self) -> Option<String> {
        let e = self.exact.as_ref()?;
        let mut parts: Vec<String> = Vec::new();
        if e.state != ExactState::Working
            && let Some(f) = e.failure.as_deref()
        {
            parts.push(failure_label(f).to_string());
        }
        parts.extend(e.model.clone());
        if let Some(pct) = e.context_pct {
            parts.push(format!("{pct} % ctx"));
        }
        // 0.7.0: tareas completadas / creadas.
        if !e.tasks.is_empty() {
            let done = e.tasks.iter().filter(|(_, d)| *d).count();
            parts.push(format!("tareas {done}/{}", e.tasks.len()));
        }
        (!parts.is_empty()).then(|| parts.join(" · "))
    }

    /// La caché del prompt mientras el agente no trabaja (trabajando se renueva sola). `None` si no
    /// se sabe. `now`: segundos Unix.
    pub fn cache(&self, now: u64) -> Option<CacheState> {
        let e = self.exact.as_ref().filter(|e| e.state != ExactState::Working)?;
        let left = e
            .cache?
            .expires_at
            .saturating_sub(i64::try_from(now).unwrap_or(i64::MAX));
        Some(match u64::try_from(left) {
            Ok(secs) if secs > 0 => CacheState::Warm { mins: secs / 60 },
            _ => CacheState::Expired,
        })
    }

    /// ¿El estado pide atención del usuario (permiso o respuesta)? Se muestra en ámbar.
    pub fn needs_user(&self) -> bool {
        match self.exact_state() {
            Some(e) => matches!(e, ExactState::Permission | ExactState::Reply),
            None => self.state == AgentState::Waiting,
        }
    }
}

/// Caché del prompt de un agente detenido.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CacheState {
    /// Sigue activa: minutos enteros que le quedan.
    Warm {
        mins: u64,
    },
    Expired,
}

impl CacheState {
    /// "caché 42 min", "caché <1 min" o "caché vencida".
    pub fn label(self) -> String {
        use crate::i18n::{T, t};
        match self {
            Self::Warm { mins: 0 } => format!("{} <1 min", t(T::Cache)),
            Self::Warm { mins } => format!("{} {}", t(T::Cache), format_elapsed(mins * 60)),
            Self::Expired => t(T::CacheExpired).to_string(),
        }
    }
}

/// Por qué se detuvo el agente (`error` de `StopFailure`).
fn failure_label(error: &str) -> &'static str {
    match error {
        "rate_limit" => "⚠ límite de uso",
        "billing_error" => "⚠ facturación",
        "authentication_failed" => "⚠ sesión vencida",
        "server_error" => "⚠ error del servidor",
        _ => "⚠ se detuvo por un error",
    }
}

/// Dónde corre un agente: el nombre de la sesión, y "· acoplada" si es la terminal acoplada.
pub fn place(session_name: &str, docked: bool) -> String {
    if docked {
        format!("{session_name} · acoplada")
    } else {
        session_name.to_string()
    }
}

/// Filas que pasan la búsqueda (por nombre del agente o de la sesión, o "acoplada"; sin
/// mayúsculas ni tildes; cada palabra debe aparecer).
pub fn filter_rows<'a>(rows: &'a [AgentRow], query: &str) -> Vec<&'a AgentRow> {
    rows.iter()
        .filter(|r| {
            matches(
                query,
                &format!(
                    "{} {} {} {}",
                    r.name(),
                    r.place(),
                    r.title(),
                    r.folder.as_deref().unwrap_or("")
                ),
            )
        })
        .collect()
}

/// Tiempo corriendo, corto: "ahora", "45 s", "12 min", "1 h 05", "3 d".
pub fn format_elapsed(secs: u64) -> String {
    match secs {
        0..5 => "ahora".into(),
        5..60 => format!("{secs} s"),
        60..3600 => format!("{} min", secs / 60),
        3600..86_400 => format!("{} h {:02}", secs / 3600, secs % 3600 / 60),
        _ => format!("{} d", secs / 86_400),
    }
}

/// Porcentaje para el anillo (0–100) si hay dato real: el de la ventana corta (primaria).
pub fn ring_pct(limits: Option<&Limits>) -> Option<f32> {
    limits
        .and_then(|l| l.primary_pct)
        .filter(|p| p.is_finite())
        .map(|p| crate::num::to_f32(p.clamp(0.0, 100.0)))
}

/// Nivel del anillo según el porcentaje usado: decide su color (acento / aviso / error).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RingLevel {
    Normal,
    /// Desde 75 %.
    High,
    /// Desde 90 %.
    Critical,
}

impl RingLevel {
    pub fn from_pct(pct: f32) -> Self {
        if pct >= 90.0 {
            RingLevel::Critical
        } else if pct >= 75.0 {
            RingLevel::High
        } else {
            RingLevel::Normal
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(session: &str, agent: &str, state: AgentState) -> AgentRow {
        AgentRow {
            session_id: 1,
            session_name: session.into(),
            task: None,
            folder: None,
            docked: false,
            agent: agent.into(),
            name: kuntur_agents::Catalog::builtin().get(agent).unwrap().name.clone(),
            pid: 10,
            state,
            started_at: 0,
            exact: None,
        }
    }

    #[test]
    fn la_fila_dice_la_tarea_y_que_hace() {
        let mut r = row("web", "claude", AgentState::Working);
        assert_eq!((r.title(), r.subtitle().as_str()), ("Claude Code", "trabajando"));
        r.task = Some("Corregir el total".into());
        r.folder = Some("api-pagos".into());
        let mut t = kuntur_agents::ExactTracker::default();
        let ev = |kind| kuntur_hook::HookEvent {
            pane: "k".into(),
            kind,
            tool: Some("Edit".into()),
            detail: Some("pago.rs".into()),
            context_pct: Some(81.0),
            ..kuntur_hook::HookEvent::default()
        };
        let mut at = |r: &mut AgentRow, kind| {
            t.apply(&ev(kind), 1);
            r.exact = t.get("k").cloned();
            r.subtitle()
        };
        assert_eq!(
            at(&mut r, kuntur_hook::EventKind::PreTool),
            "api-pagos · Editando pago.rs"
        );
        assert_eq!(r.title(), "Corregir el total");
        assert_eq!(r.context_alert(), None);
        at(&mut r, kuntur_hook::EventKind::StatusLine);
        assert_eq!(r.context_alert(), Some(81));
        assert_eq!(at(&mut r, kuntur_hook::EventKind::Permission), "Te pide permiso");
        assert_eq!(at(&mut r, kuntur_hook::EventKind::Stop), "api-pagos · Terminó");
    }

    fn rows() -> Vec<AgentRow> {
        vec![
            row("web", "claude", AgentState::Working),
            row("api", "codex", AgentState::Waiting),
            row("Documentación", "opencode", AgentState::Waiting),
        ]
    }

    #[test]
    fn busca_por_agente_o_sesion_sin_tildes() {
        let r = rows();
        assert_eq!(filter_rows(&r, "").len(), 3);
        assert_eq!(filter_rows(&r, "codex")[0].session_name, "api");
        assert_eq!(filter_rows(&r, "CLAUDE web").len(), 1);
        assert_eq!(filter_rows(&r, "documentacion")[0].agent, "opencode");
        assert!(filter_rows(&r, "claude api").is_empty());
    }

    #[test]
    fn agentes_de_la_acoplada() {
        let mut r = rows();
        r[1].docked = true;
        assert_eq!(r[1].place(), "api · acoplada");
        assert_eq!(r[0].place(), "web");
        let found = filter_rows(&r, "acoplada");
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].agent, "codex");
    }

    #[test]
    fn tiempos_cortos() {
        assert_eq!(format_elapsed(0), "ahora");
        assert_eq!(format_elapsed(45), "45 s");
        assert_eq!(format_elapsed(60), "1 min");
        assert_eq!(format_elapsed(59 * 60 + 59), "59 min");
        assert_eq!(format_elapsed(3600 + 5 * 60), "1 h 05");
        assert_eq!(format_elapsed(3 * 86_400 + 10), "3 d");
    }

    fn limits(primary: Option<f64>, secondary: Option<f64>) -> Limits {
        Limits {
            primary_pct: primary,
            primary_window_mins: Some(300),
            primary_resets_at: None,
            secondary_pct: secondary,
            secondary_window_mins: Some(10_080),
            secondary_resets_at: None,
            ts: 0,
        }
    }

    #[test]
    fn anillo_solo_con_dato_real() {
        assert_eq!(ring_pct(None), None);
        assert_eq!(ring_pct(Some(&limits(None, Some(40.0)))), None);
        assert_eq!(ring_pct(Some(&limits(Some(12.4), None))), Some(12.4));
        assert_eq!(ring_pct(Some(&limits(Some(130.0), None))), Some(100.0));
        assert_eq!(ring_pct(Some(&limits(Some(f64::NAN), None))), None);
    }

    #[test]
    fn color_del_anillo_por_umbral() {
        assert_eq!(RingLevel::from_pct(0.0), RingLevel::Normal);
        assert_eq!(RingLevel::from_pct(74.9), RingLevel::Normal);
        assert_eq!(RingLevel::from_pct(75.0), RingLevel::High);
        assert_eq!(RingLevel::from_pct(89.9), RingLevel::High);
        assert_eq!(RingLevel::from_pct(90.0), RingLevel::Critical);
        assert_eq!(RingLevel::from_pct(100.0), RingLevel::Critical);
    }

    #[test]
    fn textos_con_estado_exacto() {
        use kuntur_agents::ExactTracker;
        use kuntur_hook::{EventKind, HookEvent};
        let mut r = row("web", "claude", AgentState::Working);
        assert_eq!((r.state_label(), r.detail().as_str()), ("trabajando", "trabajando"));
        let mut t = ExactTracker::default();
        let ev = |kind, tool: Option<&str>, detail: Option<&str>| HookEvent {
            pane: "k1".into(),
            kind,
            tool: tool.map(String::from),
            detail: detail.map(String::from),
            ..HookEvent::default()
        };
        t.apply(&ev(EventKind::PreTool, Some("Bash"), Some("npm test")), 1);
        r.exact = t.get("k1").cloned();
        assert_eq!(r.detail(), "Bash · npm test");
        assert!(!r.needs_user());
        t.apply(&ev(EventKind::Permission, Some("Bash"), Some("rm -rf x")), 2);
        r.exact = t.get("k1").cloned();
        assert_eq!(r.detail(), "pide permiso");
        assert!(r.needs_user());
        t.apply(&ev(EventKind::Stop, None, None), 3);
        r.exact = t.get("k1").cloned();
        assert_eq!(r.state_label(), "terminó");
        assert!(!r.needs_user());
        // Clave: el PID, o la terminal si el agente solo se conoce por eventos.
        assert_eq!(r.key(), 10);
        r.pid = 0;
        r.docked = true;
        assert_ne!(r.key(), row("web", "claude", AgentState::Working).key());
        // 0.6.0: modelo y contexto de la línea de estado; motivo de la detención.
        let line = HookEvent {
            model: Some("Opus".into()),
            context_pct: Some(23.4),
            ..ev(EventKind::StatusLine, None, None)
        };
        t.apply(&line, 4);
        r.exact = t.get("k1").cloned();
        assert_eq!(r.extra().as_deref(), Some("Opus · 23 % ctx"));
        assert_eq!(r.detail(), "terminó · Opus · 23 % ctx");
        // La caché del prompt: solo con el agente detenido y si se sabe cuándo vence.
        assert_eq!(r.cache(100), None);
        t.apply(
            &HookEvent {
                cache: Some(kuntur_hook::PromptCache {
                    expires_at: 3_700,
                    recache_tokens: None,
                }),
                ..line
            },
            4,
        );
        r.exact = t.get("k1").cloned();
        assert_eq!(r.cache(100), Some(CacheState::Warm { mins: 60 }));
        assert_eq!(r.cache(3_699), Some(CacheState::Warm { mins: 0 }));
        assert_eq!(r.cache(3_700), Some(CacheState::Expired));
        t.apply(&ev(EventKind::Prompt, None, None), 5);
        r.exact = t.get("k1").cloned();
        assert_eq!(r.cache(100), None);
        t.apply(
            &HookEvent {
                message: Some("rate_limit".into()),
                ..ev(EventKind::StopFailure, None, None)
            },
            5,
        );
        r.exact = t.get("k1").cloned();
        assert_eq!(r.extra().as_deref(), Some("⚠ límite de uso · Opus · 23 % ctx"));
    }
}

//! Evento compacto que viaja del gancho a Kuntur por el named pipe, y su conversión desde la entrada
//! de los hooks y de la línea de estado de Claude Code (JSON por stdin).
//!
//! Campos de Claude Code (documentación oficial de hooks, 2026-11-23): comunes `session_id`, `cwd`,
//! `hook_event_name` y, dentro de un subagente, `agent_id` / `agent_type`; `PreToolUse` /
//! `PostToolUse` (`tool_name`, `tool_input`, `tool_use_id`); `PermissionRequest`; `Notification`
//! (`message`, `notification_type`); `Stop` / `SubagentStop` (`last_assistant_message`);
//! `SubagentStart`. La línea de estado trae `rate_limits.five_hour` / `seven_day`
//! (`used_percentage`, `resets_at`) y `model.display_name`, `context_window.used_percentage`.

use serde::{Deserialize, Serialize};
use serde_json::Value;

/// Largo máximo del último mensaje del agente que se reenvía (para extraer comandos sugeridos).
pub const MAX_MESSAGE: usize = 16 * 1024;
/// Largo máximo del resumen de una herramienta ("Bash · npm test").
pub const MAX_DETAIL: usize = 160;
/// Largo máximo del comienzo del prompt del usuario que se reenvía (vista previa de su marca en la
/// barra de desplazamiento; Kuntur lo guarda solo en memoria).
pub const MAX_PROMPT: usize = 600;
/// Largo máximo del id de la sesión de Claude Code que se reenvía (es un UUID).
pub const MAX_CHAT_ID: usize = 128;
/// Largo máximo de la ruta de un archivo editado (una más larga no se reenvía).
pub const MAX_PATH: usize = 2_048;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EventKind {
    SessionStart,
    SessionEnd,
    /// El usuario envió un mensaje (`UserPromptSubmit`).
    #[default]
    Prompt,
    /// Empieza una herramienta (`PreToolUse`).
    PreTool,
    /// Terminó una herramienta (`PostToolUse` / `PostToolUseFailure`).
    PostTool,
    /// Pide permiso para una herramienta (`PermissionRequest`).
    Permission,
    Notification,
    /// Terminó su turno (`Stop`).
    Stop,
    SubagentStart,
    SubagentStop,
    /// Datos de la línea de estado (límites de uso, modelo y contexto).
    StatusLine,
    /// El turno terminó por un error de la API (`StopFailure`: límite, facturación…; 0.6.0).
    StopFailure,
    /// El usuario (u otro) interrumpió el turno (`Interrupt`).
    Interrupt,
    /// Cambió el modelo (`PostModelSwitch`).
    ModelSwitch,
    /// Se compactó el contexto (`PostCompact`, 0.7.0): el % de contexto anterior ya no vale.
    Compacted,
    /// Se creó una tarea (`TaskCreated`; `detail` = su id).
    TaskCreated,
    /// Se completó una tarea (`TaskCompleted`; `detail` = su id).
    TaskCompleted,
    /// Un compañero del equipo de agentes va a quedar libre (`TeammateIdle`, 0.7.2).
    TeammateIdle,
}

/// Límites de uso de Claude que llegan por la línea de estado.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct StatusLimits {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub five_hour_pct: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub five_hour_resets_at: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub seven_day_pct: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub seven_day_resets_at: Option<i64>,
}

impl StatusLimits {
    pub fn is_empty(&self) -> bool {
        self.five_hour_pct.is_none() && self.seven_day_pct.is_none()
    }
}

/// Caché del prompt de Claude Code (línea de estado, `prompt_cache`; desde la 2.1.251).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct PromptCache {
    /// Segundos Unix en que vence.
    pub expires_at: i64,
    /// Tokens que el próximo mensaje vuelve a guardar si para entonces venció.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub recache_tokens: Option<u64>,
}

/// Largo máximo del comando completo que viaja en un pedido de permiso.
pub const MAX_COMMAND: usize = 4_000;

/// Un evento de un agente en una terminal de Kuntur.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct HookEvent {
    /// Terminal de Kuntur (`KUNTUR_SESSION`).
    pub pane: String,
    pub kind: EventKind,
    /// Microsegundos Unix en que se generó. El pipe atiende varios ganchos a la vez y puede
    /// entregarlos desordenados: Kuntur descarta un evento más viejo que el último aplicado.
    #[serde(default)]
    pub ts: u64,
    /// Id del agente en el catálogo de Kuntur (`claude`…).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub agent: Option<String>,
    /// Subagente que generó el evento (ausente si es el agente principal).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub agent_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub agent_type: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tool: Option<String>,
    /// Resumen de la entrada de la herramienta (comando, archivo, patrón…).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub detail: Option<String>,
    /// `notification_type` de `Notification` (`permission_prompt`, `idle_prompt`…).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub notification: Option<String>,
    /// Último mensaje del agente (`Stop`), recortado.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub message: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub limits: Option<StatusLimits>,
    /// Id de la sesión (chat) del agente, para reanudarla (`claude --resume <id>`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub chat: Option<String>,
    /// Carpeta del agente (en `SessionStart` y `UserPromptSubmit`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cwd: Option<String>,
    /// Comienzo del prompt del usuario (`UserPromptSubmit`), recortado a [`MAX_PROMPT`].
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub prompt: Option<String>,
    /// Id de la llamada a la herramienta (`tool_use_id` de `PreToolUse`): une el aviso de la
    /// Auditoría con el comando del historial del agente.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tool_use: Option<String>,
    /// Pedido de confirmación del guardarraíl (comando peligroso): el gancho espera la respuesta.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub guard: Option<GuardAsk>,
    /// Modelo: el nuevo en `PostModelSwitch` (`to_model`) o el de la línea de estado
    /// (`model.display_name`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
    /// Porcentaje del contexto usado (línea de estado, `context_window.used_percentage`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub context_pct: Option<f64>,
    /// Caché del prompt (línea de estado). `None` si no se sabe cuándo vence.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cache: Option<PromptCache>,
    /// Ruta completa del archivo que escribió el agente (`PostToolUse` de Write, Edit, `MultiEdit`
    /// o `NotebookEdit`): la vista previa marca la pestaña y su historial (0.6.0).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub file: Option<String>,
    /// Qué hace la herramienta en palabras del agente (`tool_input.description` de Bash; 0.9.0).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
    /// Comando completo que pide permiso (`PermissionRequest`; 0.9.0): se muestra entero.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub command: Option<String>,
    /// Costo de la sesión en dólares (línea de estado, `cost.total_cost_usd`; 0.9.0).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cost_usd: Option<f64>,
}

/// Largo máximo del comando que viaja en un pedido del guardarraíl.
pub const MAX_GUARD_COMMAND: usize = 2_000;

/// Pedido del guardarraíl: el comando, el motivo y el pipe donde el gancho espera la respuesta.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct GuardAsk {
    /// Pipe del gancho (`\\.\pipe\kuntur-guard-…`) donde Kuntur escribe la [`GuardReply`].
    pub reply: String,
    /// Motivo en español ("Borra fuera de la carpeta de la sesión: …").
    pub reason: String,
    /// El comando completo (recortado a [`MAX_GUARD_COMMAND`]).
    pub command: String,
    /// Herramienta (`Bash` / `PowerShell`).
    #[serde(default)]
    pub tool: String,
    /// Carpeta del agente.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cwd: Option<String>,
}

/// Respuesta de Kuntur a un [`GuardAsk`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GuardReply {
    /// "Permitir una vez": el gancho no objeta (el agente sigue con sus propios permisos).
    Allow,
    /// "Denegar": el gancho le responde `deny` a Claude Code con el motivo.
    Deny,
    /// El guardarraíl está apagado en Kuntur: como si no hubiera preguntado.
    Pass,
}

impl GuardReply {
    pub fn encode(self) -> &'static [u8] {
        match self {
            GuardReply::Allow => b"allow\n",
            GuardReply::Deny => b"deny\n",
            GuardReply::Pass => b"pass\n",
        }
    }

    pub fn decode(bytes: &[u8]) -> Option<Self> {
        match std::str::from_utf8(bytes).ok()?.trim() {
            "allow" => Some(GuardReply::Allow),
            "deny" => Some(GuardReply::Deny),
            "pass" => Some(GuardReply::Pass),
            _ => None,
        }
    }
}

/// Salida JSON del gancho `PreToolUse` que rechaza la herramienta (`permissionDecision: deny`); el
/// motivo lo lee el agente.
pub fn deny_output(reason: &str) -> String {
    serde_json::json!({
        "hookSpecificOutput": {
            "hookEventName": "PreToolUse",
            "permissionDecision": "deny",
            "permissionDecisionReason": format!(
                "Kuntur (guardarraíl de comandos peligrosos): el usuario rechazó este comando. Motivo: {reason}. \
                 No lo vuelvas a intentar de otra forma; pregúntale al usuario qué hacer."
            ),
        }
    })
    .to_string()
}

/// Microsegundos Unix de ahora.
pub fn now_micros() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| u64::try_from(d.as_micros()).unwrap_or(u64::MAX))
}

impl HookEvent {
    /// Una línea JSON terminada en `\n`.
    pub fn encode(&self) -> Vec<u8> {
        let mut out = serde_json::to_vec(self).unwrap_or_default();
        out.push(b'\n');
        out
    }
}

/// Eventos de un mensaje del pipe (una línea JSON por evento; las inválidas se ignoran).
pub fn decode(bytes: &[u8]) -> Vec<HookEvent> {
    bytes
        .split(|&b| b == b'\n')
        .filter(|l| !l.iter().all(u8::is_ascii_whitespace))
        .filter_map(|l| serde_json::from_slice(l).ok())
        .collect()
}

/// Recorta a `max` bytes sin partir un carácter; agrega "…" si cortó.
pub fn clip(s: &str, max: usize) -> String {
    if s.len() <= max {
        return s.to_string();
    }
    let mut end = max;
    while !s.is_char_boundary(end) {
        end -= 1;
    }
    format!("{}…", &s[..end])
}

fn text(v: &Value, key: &str) -> Option<String> {
    v.get(key)
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
}

/// Primera línea no vacía, recortada.
fn first_line(s: &str) -> String {
    let line = s.lines().map(str::trim).find(|l| !l.is_empty()).unwrap_or("");
    let more = s.trim().lines().count() > 1;
    let line = clip(line, MAX_DETAIL);
    if more && !line.ends_with('…') {
        format!("{line} …")
    } else {
        line
    }
}

/// Nombre de archivo de una ruta (`C:\a\b.rs` o `/a/b.rs` → `b.rs`).
fn file_name(path: &str) -> String {
    path.rsplit(['\\', '/'])
        .find(|p| !p.is_empty())
        .unwrap_or(path)
        .to_string()
}

/// Resumen de lo que hace una herramienta: el comando de Bash, el archivo de Read/Edit, el patrón de
/// Grep, la URL de `WebFetch`… `None` si no hay nada útil que mostrar.
pub fn tool_detail(tool: &str, input: &Value) -> Option<String> {
    let s = |k: &str| text(input, k);
    let detail = match tool {
        "Bash" | "PowerShell" => s("command").map(|c| first_line(&c)),
        "Read" | "Write" | "Edit" | "MultiEdit" => s("file_path").map(|p| file_name(&p)),
        "NotebookEdit" | "NotebookRead" => s("notebook_path").map(|p| file_name(&p)),
        "Grep" => s("pattern").map(|p| format!("\"{}\"", clip(&p, MAX_DETAIL - 2))),
        "Glob" => s("pattern"),
        "WebFetch" => s("url"),
        "WebSearch" => s("query").map(|q| format!("\"{}\"", clip(&q, MAX_DETAIL - 2))),
        "Agent" | "Task" => s("description").or_else(|| s("subagent_type")),
        "Skill" => s("skill"),
        _ => s("command")
            .or_else(|| s("file_path").map(|p| file_name(&p)))
            .or_else(|| s("description")),
    };
    detail.map(|d| clip(&d, MAX_DETAIL)).filter(|d| !d.is_empty())
}

/// Archivo que cambia una herramienta de edición (`None` para las demás).
pub fn edited_file(tool: &str, input: &Value) -> Option<String> {
    let key = match tool {
        "Write" | "Edit" | "MultiEdit" => "file_path",
        "NotebookEdit" => "notebook_path",
        _ => return None,
    };
    text(input, key).filter(|p| p.len() <= MAX_PATH)
}

/// Convierte la entrada de un hook de Claude Code. `None` para eventos que Kuntur no usa.
pub fn from_claude(input: &Value, pane: &str) -> Option<HookEvent> {
    let kind = match input.get("hook_event_name")?.as_str()? {
        "SessionStart" => EventKind::SessionStart,
        "SessionEnd" => EventKind::SessionEnd,
        "UserPromptSubmit" => EventKind::Prompt,
        "PreToolUse" => EventKind::PreTool,
        "PostToolUse" | "PostToolUseFailure" => EventKind::PostTool,
        "PermissionRequest" => EventKind::Permission,
        "Notification" => EventKind::Notification,
        "Stop" => EventKind::Stop,
        "SubagentStart" => EventKind::SubagentStart,
        "SubagentStop" => EventKind::SubagentStop,
        "StopFailure" => EventKind::StopFailure,
        "Interrupt" => EventKind::Interrupt,
        "PostModelSwitch" => EventKind::ModelSwitch,
        "PostCompact" => EventKind::Compacted,
        "TaskCreated" => EventKind::TaskCreated,
        "TaskCompleted" => EventKind::TaskCompleted,
        "TeammateIdle" => EventKind::TeammateIdle,
        _ => return None,
    };
    let tool = text(input, "tool_name");
    let detail = if matches!(kind, EventKind::TaskCreated | EventKind::TaskCompleted) {
        text(input, "task_id").map(|id| clip(&id, MAX_DETAIL))
    } else {
        tool.as_deref()
            .and_then(|t| tool_detail(t, input.get("tool_input").unwrap_or(&Value::Null)))
    };
    let message = match kind {
        EventKind::Stop => text(input, "last_assistant_message").map(|m| clip(&m, MAX_MESSAGE)),
        EventKind::Notification => text(input, "message").map(|m| clip(&m, MAX_DETAIL)),
        // `error`: rate_limit, authentication_failed, billing_error, server_error, unknown.
        EventKind::StopFailure => text(input, "error").map(|m| clip(&m, MAX_DETAIL)),
        _ => None,
    };
    let cwd = matches!(kind, EventKind::SessionStart | EventKind::Prompt)
        .then(|| text(input, "cwd"))
        .flatten();
    let prompt = (kind == EventKind::Prompt)
        .then(|| text(input, "prompt").map(|p| clip(&p, MAX_PROMPT)))
        .flatten();
    let tool_input = |key: &str| input.get("tool_input").and_then(|i| text(i, key));
    let note = matches!(tool.as_deref(), Some("Bash" | "PowerShell"))
        .then(|| tool_input("description").map(|d| first_line(&d)))
        .flatten();
    let command = (kind == EventKind::Permission)
        .then(|| tool_input("command").map(|c| clip(&c, MAX_COMMAND)))
        .flatten();
    Some(HookEvent {
        pane: pane.to_string(),
        kind,
        ts: now_micros(),
        agent: Some("claude".into()),
        agent_id: text(input, "agent_id"),
        agent_type: text(input, "agent_type"),
        detail,
        notification: text(input, "notification_type"),
        message,
        limits: None,
        chat: text(input, "session_id").filter(|s| s.len() <= MAX_CHAT_ID),
        cwd,
        prompt,
        tool_use: (kind == EventKind::PreTool)
            .then(|| text(input, "tool_use_id").filter(|s| s.len() <= MAX_CHAT_ID))
            .flatten(),
        guard: None,
        model: (kind == EventKind::ModelSwitch)
            .then(|| text(input, "to_model").map(|m| clip(&m, MAX_DETAIL)))
            .flatten(),
        context_pct: None,
        cache: None,
        file: (kind == EventKind::PostTool)
            .then(|| {
                tool.as_deref()
                    .and_then(|t| edited_file(t, input.get("tool_input").unwrap_or(&Value::Null)))
            })
            .flatten(),
        tool,
        note,
        command,
        cost_usd: None,
    })
}

/// Límites de la entrada de la línea de estado (`None` si no trae ninguno).
pub fn limits_from_statusline(input: &Value) -> Option<StatusLimits> {
    let rl = input.get("rate_limits")?;
    let pct = |w: &str| rl.get(w)?.get("used_percentage")?.as_f64().filter(|p| p.is_finite());
    let resets = |w: &str| rl.get(w)?.get("resets_at")?.as_i64();
    let limits = StatusLimits {
        five_hour_pct: pct("five_hour"),
        five_hour_resets_at: resets("five_hour"),
        seven_day_pct: pct("seven_day"),
        seven_day_resets_at: resets("seven_day"),
    };
    (!limits.is_empty()).then_some(limits)
}

/// Caché del prompt de la línea de estado. `expires_at` falta o es `null` si la última respuesta no
/// informó tokens de caché.
fn cache_from_statusline(input: &Value) -> Option<PromptCache> {
    let c = input.get("prompt_cache")?;
    Some(PromptCache {
        expires_at: c.get("expires_at")?.as_i64()?,
        recache_tokens: c.get("recache_tokens_if_cold").and_then(Value::as_u64),
    })
}

/// Evento de la línea de estado (`None` si no trae límites, modelo ni contexto).
pub fn from_statusline(input: &Value, pane: &str) -> Option<HookEvent> {
    let limits = limits_from_statusline(input);
    let model = input
        .get("model")
        .and_then(|m| text(m, "display_name"))
        .map(|m| clip(&m, MAX_DETAIL));
    let context_pct = input
        .get("context_window")
        .and_then(|c| c.get("used_percentage"))
        .and_then(Value::as_f64)
        .filter(|p| p.is_finite());
    if limits.is_none() && model.is_none() && context_pct.is_none() {
        return None;
    }
    Some(HookEvent {
        pane: pane.to_string(),
        kind: EventKind::StatusLine,
        ts: now_micros(),
        agent: Some("claude".into()),
        limits,
        model,
        context_pct,
        cache: cache_from_statusline(input),
        cost_usd: input
            .get("cost")
            .and_then(|c| c.get("total_cost_usd"))
            .and_then(Value::as_f64)
            .filter(|c| c.is_finite() && *c >= 0.0),
        ..HookEvent::default()
    })
}

/// Texto corto que se muestra en la línea de estado de Claude Code: "Opus · contexto 23 % · 5 h 40 %".
#[expect(
    clippy::cast_possible_truncation,
    reason = "porcentajes redondeados para mostrar: f64 → i64 con `as` satura"
)]
pub fn statusline_text(input: &Value) -> String {
    let mut parts = Vec::new();
    if let Some(model) = input.get("model").and_then(|m| text(m, "display_name")) {
        parts.push(model);
    }
    if let Some(ctx) = input
        .get("context_window")
        .and_then(|c| c.get("used_percentage"))
        .and_then(Value::as_f64)
    {
        parts.push(format!("contexto {} %", ctx.round() as i64));
    }
    if let Some(l) = limits_from_statusline(input) {
        if let Some(p) = l.five_hour_pct {
            parts.push(format!("5 h {} %", p.round() as i64));
        }
        if let Some(p) = l.seven_day_pct {
            parts.push(format!("semanal {} %", p.round() as i64));
        }
    }
    parts.join(" · ")
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn pre_tool_use_de_bash_con_resumen() {
        let input = json!({
            "session_id": "abc", "cwd": "C:\\x", "hook_event_name": "PreToolUse",
            "tool_name": "Bash", "tool_input": {"command": "npm test\nnpm run lint", "description": "Pruebas"},
            "tool_use_id": "toolu_1"
        });
        let e = from_claude(&input, "k3").unwrap();
        assert_eq!(e.kind, EventKind::PreTool);
        assert_eq!(e.pane, "k3");
        assert_eq!(e.agent.as_deref(), Some("claude"));
        assert_eq!(e.tool.as_deref(), Some("Bash"));
        assert_eq!(e.detail.as_deref(), Some("npm test …"));
        assert_eq!(e.agent_id, None);
        assert_eq!(e.note.as_deref(), Some("Pruebas"));
        assert_eq!(e.command, None, "el comando entero solo viaja al pedir permiso");
    }

    #[test]
    fn el_permiso_lleva_el_comando_completo() {
        let long = format!("npm install \\\n  {}", "paquete ".repeat(60));
        let input = json!({
            "hook_event_name": "PermissionRequest", "tool_name": "Bash",
            "tool_input": {"command": long, "description": "Instala"}
        });
        let e = from_claude(&input, "k").unwrap();
        assert!(e.detail.is_some_and(|d| d.len() < 200), "el resumen sigue corto");
        assert_eq!(e.command.as_deref(), Some(long.trim()));
    }

    #[test]
    fn costo_de_la_linea_de_estado() {
        let line = |cost: Value| json!({"model": {"display_name": "Opus"}, "cost": {"total_cost_usd": cost}});
        assert_eq!(from_statusline(&line(json!(0.42)), "k").unwrap().cost_usd, Some(0.42));
        assert_eq!(from_statusline(&line(json!(null)), "k").unwrap().cost_usd, None);
        assert_eq!(from_statusline(&line(json!(-1)), "k").unwrap().cost_usd, None);
    }

    #[test]
    fn eventos_nuevos_de_claude_code() {
        let e = from_claude(
            &json!({"hook_event_name": "StopFailure", "error": "rate_limit", "last_assistant_message": "x"}),
            "k",
        )
        .unwrap();
        assert_eq!(e.kind, EventKind::StopFailure);
        assert_eq!(e.message.as_deref(), Some("rate_limit"));
        let e = from_claude(
            &json!({"hook_event_name": "PostModelSwitch", "from_model": "a", "to_model": "claude-opus-5-5"}),
            "k",
        )
        .unwrap();
        assert_eq!(
            (e.kind, e.model.as_deref()),
            (EventKind::ModelSwitch, Some("claude-opus-5-5"))
        );
        let e = from_claude(&json!({"hook_event_name": "Interrupt", "source": "user"}), "k").unwrap();
        assert_eq!(e.kind, EventKind::Interrupt);
        let e = from_claude(
            &json!({"hook_event_name": "TaskCompleted", "task_id": "t7", "task_subject": "x"}),
            "k",
        )
        .unwrap();
        assert_eq!((e.kind, e.detail.as_deref()), (EventKind::TaskCompleted, Some("t7")));
        let e = from_claude(
            &json!({"hook_event_name": "TeammateIdle", "teammate_name": "tester", "agent_id": "a1"}),
            "k",
        )
        .unwrap();
        assert_eq!((e.kind, e.agent_id.as_deref()), (EventKind::TeammateIdle, Some("a1")));
        let e = from_claude(&json!({"hook_event_name": "PostCompact", "trigger": "auto"}), "k").unwrap();
        assert_eq!(e.kind, EventKind::Compacted);
        // Sin límites, pero con modelo y contexto: igual hay evento.
        let s = from_statusline(
            &json!({"model": {"display_name": "Opus"}, "context_window": {"used_percentage": 23.5}}),
            "k",
        )
        .unwrap();
        assert_eq!(
            (s.model.as_deref(), s.context_pct, s.limits),
            (Some("Opus"), Some(23.5), None)
        );
        assert!(from_statusline(&json!({}), "k").is_none());
    }

    #[test]
    fn la_edicion_trae_la_ruta_completa() {
        let post = json!({"hook_event_name": "PostToolUse", "tool_name": "Edit",
                          "tool_input": {"file_path": "C:\\repo\\src\\main.rs", "old_string": "a"}});
        let e = from_claude(&post, "k").unwrap();
        assert_eq!(e.file.as_deref(), Some("C:\\repo\\src\\main.rs"));
        assert_eq!(e.detail.as_deref(), Some("main.rs"));
        // Antes de editar, o con una herramienta que no escribe: sin ruta.
        let pre = json!({"hook_event_name": "PreToolUse", "tool_name": "Edit",
                         "tool_input": {"file_path": "C:\\a.rs"}});
        assert_eq!(from_claude(&pre, "k").unwrap().file, None);
        assert_eq!(edited_file("Read", &json!({"file_path": "C:\\a.rs"})), None);
        assert_eq!(
            edited_file("NotebookEdit", &json!({"notebook_path": "/x/n.ipynb"})).as_deref(),
            Some("/x/n.ipynb")
        );
    }

    #[test]
    fn subagentes_y_resumenes_por_herramienta() {
        let e = from_claude(
            &json!({"hook_event_name": "PreToolUse", "agent_id": "a1", "agent_type": "Explore",
                    "tool_name": "Grep", "tool_input": {"pattern": "fn main"}}),
            "k",
        )
        .unwrap();
        assert_eq!(e.agent_id.as_deref(), Some("a1"));
        assert_eq!(e.agent_type.as_deref(), Some("Explore"));
        assert_eq!(e.detail.as_deref(), Some("\"fn main\""));
        let read = json!({"file_path": "C:\\repo\\src\\main.rs"});
        assert_eq!(tool_detail("Read", &read).as_deref(), Some("main.rs"));
        assert_eq!(
            tool_detail("Edit", &json!({"file_path": "/home/x/lib.rs"})).as_deref(),
            Some("lib.rs")
        );
        assert_eq!(
            tool_detail("WebFetch", &json!({"url": "https://example.com"})).as_deref(),
            Some("https://example.com")
        );
        assert_eq!(tool_detail("TodoWrite", &json!({"todos": []})), None);
        let long = "x".repeat(500);
        assert!(tool_detail("Bash", &json!({ "command": long })).unwrap().ends_with('…'));
    }

    #[test]
    fn notificaciones_stop_y_eventos_ignorados() {
        let n = from_claude(
            &json!({"hook_event_name": "Notification", "message": "Claude needs your permission",
                    "notification_type": "permission_prompt"}),
            "k",
        )
        .unwrap();
        assert_eq!(n.kind, EventKind::Notification);
        assert_eq!(n.notification.as_deref(), Some("permission_prompt"));
        let s = from_claude(
            &json!({"hook_event_name": "Stop", "stop_hook_active": false,
                    "last_assistant_message": "Listo. Ejecuta:\n```bash\nnpm test\n```"}),
            "k",
        )
        .unwrap();
        assert_eq!(s.kind, EventKind::Stop);
        assert!(s.message.unwrap().contains("npm test"));
        let big = "é".repeat(MAX_MESSAGE);
        let s = from_claude(&json!({"hook_event_name": "Stop", "last_assistant_message": big}), "k").unwrap();
        assert!(s.message.unwrap().len() <= MAX_MESSAGE + 3);
        assert!(from_claude(&json!({"hook_event_name": "PreCompact"}), "k").is_none());
        assert!(from_claude(&json!({"otra": 1}), "k").is_none());
        let p = from_claude(
            &json!({"hook_event_name": "PostToolUseFailure", "tool_name": "Bash",
                    "tool_input": {"command": "cargo build"}, "error": "x"}),
            "k",
        )
        .unwrap();
        assert_eq!(p.kind, EventKind::PostTool);
    }

    #[test]
    fn codifica_y_decodifica_varias_lineas() {
        let a = from_claude(&json!({"hook_event_name": "UserPromptSubmit", "prompt": "hola"}), "k1").unwrap();
        let b = from_claude(
            &json!({"hook_event_name": "SubagentStart", "agent_id": "x", "agent_type": "Plan"}),
            "k2",
        )
        .unwrap();
        let mut bytes = a.encode();
        bytes.extend(b"basura que no es json\n\n");
        bytes.extend(b.encode());
        assert_eq!(decode(&bytes), vec![a, b]);
    }

    #[test]
    fn prompt_chat_y_carpeta_para_marcas_y_reanudar() {
        let p = from_claude(
            &json!({"hook_event_name": "UserPromptSubmit", "session_id": "0b5c-11",
                    "cwd": "C:\\proy", "prompt": "Arregla el test"}),
            "k1",
        )
        .unwrap();
        assert_eq!(p.kind, EventKind::Prompt);
        assert_eq!(p.prompt.as_deref(), Some("Arregla el test"));
        assert_eq!(p.chat.as_deref(), Some("0b5c-11"));
        assert_eq!(p.cwd.as_deref(), Some("C:\\proy"));
        // Solo el comienzo del prompt viaja.
        let largo = "x".repeat(5_000);
        let p = from_claude(&json!({"hook_event_name": "UserPromptSubmit", "prompt": largo}), "k").unwrap();
        assert!(p.prompt.unwrap().len() <= MAX_PROMPT + 3);
        // Ni el prompt ni la carpeta van en los demás eventos.
        let t = from_claude(
            &json!({"hook_event_name": "PreToolUse", "session_id": "s", "cwd": "C:\\x", "prompt": "no",
                    "tool_name": "Read", "tool_input": {"file_path": "a.rs"}}),
            "k",
        )
        .unwrap();
        assert_eq!((t.prompt, t.cwd, t.chat.as_deref()), (None, None, Some("s")));
        // Un evento viejo (sin estos campos) se sigue leyendo.
        let viejo = decode(br#"{"pane":"k","kind":"prompt","ts":1}"#);
        assert_eq!(viejo[0].prompt, None);
    }

    #[test]
    fn linea_de_estado_con_limites() {
        let input = json!({
            "model": {"display_name": "Opus"},
            "context_window": {"used_percentage": 23.4},
            "rate_limits": {
                "five_hour": {"used_percentage": 40.2, "resets_at": 1_738_425_600},
                "seven_day": {"used_percentage": 12.0, "resets_at": 1_738_857_600}
            }
        });
        let e = from_statusline(&input, "k").unwrap();
        let l = e.limits.unwrap();
        assert_eq!(l.five_hour_pct, Some(40.2));
        assert_eq!(l.seven_day_resets_at, Some(1_738_857_600));
        assert_eq!(
            statusline_text(&input),
            "Opus · contexto 23 % · 5 h 40 % · semanal 12 %"
        );
        // Sin rate_limits (API key, o antes de la primera respuesta): el evento trae solo el modelo.
        let sin = json!({"model": {"display_name": "Sonnet"}});
        let e = from_statusline(&sin, "k").unwrap();
        assert_eq!((e.limits, e.model.as_deref()), (None, Some("Sonnet")));
        assert_eq!(statusline_text(&sin), "Sonnet");
    }

    #[test]
    fn linea_de_estado_con_cache() {
        let with = |cache: Value| {
            let input = json!({"model": {"display_name": "Opus"}, "prompt_cache": cache});
            from_statusline(&input, "k").unwrap()
        };
        let e = with(json!({"warm": true, "ttl": "1h", "expires_at": 1_738_429_200, "recache_tokens_if_cold": 45_000}));
        let cache = PromptCache {
            expires_at: 1_738_429_200,
            recache_tokens: Some(45_000),
        };
        assert_eq!(e.cache, Some(cache));
        assert_eq!(decode(&e.encode()), vec![e]);
        // Sin dato de caché en la última respuesta, o justo después de compactar.
        assert_eq!(with(json!({"warm": false, "expires_at": null})).cache, None);
        let c = with(json!({"expires_at": 5, "recache_tokens_if_cold": null}))
            .cache
            .unwrap();
        assert_eq!(c.recache_tokens, None);
    }

    #[test]
    fn guardarrail_respuestas_y_salida_de_rechazo() {
        for r in [GuardReply::Allow, GuardReply::Deny, GuardReply::Pass] {
            assert_eq!(GuardReply::decode(r.encode()), Some(r));
        }
        assert_eq!(GuardReply::decode(b"otra cosa"), None);
        assert_eq!(GuardReply::decode(&[0xff, 0xfe]), None);
        let out: Value = serde_json::from_str(&deny_output("Borra la raíz de la unidad C:\\")).unwrap();
        let h = &out["hookSpecificOutput"];
        assert_eq!(h["hookEventName"], "PreToolUse");
        assert_eq!(h["permissionDecision"], "deny");
        assert!(h["permissionDecisionReason"].as_str().unwrap().contains("raíz"));
        // El pedido viaja en el evento y vuelve igual.
        let mut e = from_claude(
            &json!({"hook_event_name": "PreToolUse", "tool_name": "Bash", "tool_use_id": "toolu_9",
                    "tool_input": {"command": "rm -rf /"}}),
            "k",
        )
        .unwrap();
        assert_eq!(e.tool_use.as_deref(), Some("toolu_9"));
        e.guard = Some(GuardAsk {
            reply: r"\\.\pipe\kuntur-guard-1-2".into(),
            reason: "Borra la raíz".into(),
            command: "rm -rf /".into(),
            tool: "Bash".into(),
            cwd: None,
        });
        assert_eq!(decode(&e.encode()), vec![e]);
        // Fuera de PreToolUse no viaja el id.
        let p = from_claude(
            &json!({"hook_event_name": "PostToolUse", "tool_name": "Bash", "tool_use_id": "toolu_9"}),
            "k",
        )
        .unwrap();
        assert_eq!(p.tool_use, None);
    }

    #[test]
    fn recorta_sin_partir_caracteres() {
        assert_eq!(clip("hola", 10), "hola");
        assert_eq!(clip("ñandú", 3), "ña…");
        assert_eq!(clip("ñandú", 1), "…");
    }
}

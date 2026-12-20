//! Qué agente llama al gancho (0.7.2) y cómo se traduce su entrada al formato de Claude Code, que es
//! el que entiende [`crate::event::from_claude`].
//!
//! - **Claude Code** (sin argumento) y **Codex** (`codex`): mismo stdin
//!   (<https://developers.openai.com/codex/hooks>).
//! - **Gemini CLI** (`gemini`, <https://geminicli.com/docs/hooks/reference/>): `snake_case` con otros
//!   nombres de evento (`BeforeAgent`, `BeforeTool`, `AfterAgent`…). La salida estándar tiene que ser
//!   JSON: el gancho siempre responde `{}` (o la decisión `deny`).
//! - **Antigravity CLI** (`agy`, <https://antigravity.google/docs/hooks/>): `camelCase`
//!   (`conversationId`, `toolCall {name, args}`, `lastUserInput`). Rechaza con `{"decision":"deny"}`
//!   y salida 0 (un error del gancho se ignora: falla abierto).

use serde_json::{Map, Value, json};

use crate::event::{self, HookEvent};

/// Agente que llamó al gancho.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Source {
    #[default]
    Claude,
    Codex,
    Gemini,
    Antigravity,
}

impl Source {
    /// El agente según el argumento del gancho (`kuntur-hook codex`, `… gemini`, `… agy`).
    pub fn from_arg(arg: Option<&str>) -> Self {
        match arg {
            Some("codex") => Self::Codex,
            Some("gemini") => Self::Gemini,
            Some("agy") => Self::Antigravity,
            _ => Self::Claude,
        }
    }

    /// Argumento con que se registra el gancho de este agente (`None`: Claude Code, sin argumento).
    pub fn arg(self) -> Option<&'static str> {
        match self {
            Self::Claude => None,
            Self::Codex => Some("codex"),
            Self::Gemini => Some("gemini"),
            Self::Antigravity => Some("agy"),
        }
    }

    /// Id del agente en el catálogo de Kuntur.
    pub fn agent_id(self) -> &'static str {
        match self {
            Self::Claude => "claude",
            Self::Codex => "codex",
            Self::Gemini => "gemini",
            Self::Antigravity => "agy",
        }
    }

    /// Evento de Kuntur a partir del stdin del gancho de este agente.
    pub fn event(self, input: &Value, pane: &str) -> Option<HookEvent> {
        let mut ev = match self {
            Self::Claude | Self::Codex => event::from_claude(input, pane),
            Self::Gemini => event::from_claude(&gemini_to_claude(input)?, pane),
            Self::Antigravity => event::from_claude(&antigravity_to_claude(input)?, pane),
        }?;
        ev.agent = Some(self.agent_id().into());
        Some(ev)
    }

    /// Respuesta que rechaza la herramienta, en el formato de este agente.
    pub fn deny_output(self, reason: &str) -> String {
        match self {
            Self::Claude | Self::Codex => event::deny_output(reason),
            Self::Gemini | Self::Antigravity => json!({ "decision": "deny", "reason": reason }).to_string(),
        }
    }

    /// Lo que se escribe cuando el gancho no decide nada: Gemini exige JSON en la salida estándar
    /// (texto suelto lo toma como mensaje); a los demás no se les escribe nada.
    pub fn quiet_output(self) -> Option<&'static str> {
        (self == Self::Gemini).then_some("{}")
    }

    /// El comando de terminal que va a ejecutar una herramienta (para el guardarraíl). En
    /// Antigravity solo se revisa si sus argumentos traen `command` (sus nombres no están
    /// documentados: sin él, decide el agente como siempre).
    pub fn shell_command(self, input: &Value) -> Option<&str> {
        let args = match self {
            Self::Antigravity => input.get("toolCall")?.get("args")?,
            Self::Claude | Self::Codex | Self::Gemini => input.get("tool_input")?,
        };
        args.get("command")?.as_str()
    }

    /// Herramientas de terminal de este agente cuyo `command` revisa el guardarraíl.
    pub fn is_shell_tool(self, tool: &str) -> bool {
        match self {
            Self::Claude | Self::Codex => matches!(tool, "Bash" | "PowerShell"),
            Self::Gemini => tool == "run_shell_command",
            Self::Antigravity => tool == "run_command",
        }
    }
}

/// Copia `input` con `hook_event_name` cambiado (y los campos extra de `more`).
fn with_event(input: &Value, name: &str, more: &[(&str, Option<&Value>)]) -> Value {
    let mut out = input.as_object().cloned().unwrap_or_default();
    out.insert("hook_event_name".into(), Value::from(name));
    for (key, value) in more {
        if let Some(v) = value {
            out.insert((*key).into(), (*v).clone());
        }
    }
    Value::Object(out)
}

/// Gemini CLI → Claude Code. `None` para los eventos que Kuntur no usa (`BeforeModel`…).
pub fn gemini_to_claude(input: &Value) -> Option<Value> {
    let name = input.get("hook_event_name")?.as_str()?;
    let claude = match name {
        "SessionStart" | "SessionEnd" => name,
        "BeforeAgent" => "UserPromptSubmit",
        "AfterAgent" => {
            return Some(with_event(
                input,
                "Stop",
                &[("last_assistant_message", input.get("prompt_response"))],
            ));
        }
        "BeforeTool" => "PreToolUse",
        "AfterTool" => "PostToolUse",
        // Antes de compactar: el % de contexto anterior deja de valer igual que después.
        "PreCompress" => "PostCompact",
        // La única notificación documentada es `ToolPermission`: espera la aprobación del usuario.
        "Notification" if input.get("notification_type").and_then(Value::as_str) == Some("ToolPermission") => {
            return Some(with_event(
                input,
                "Notification",
                &[("notification_type", Some(&Value::from("permission_prompt")))],
            ));
        }
        _ => return None,
    };
    Some(with_event(input, claude, &[]))
}

/// Antigravity CLI → Claude Code. `None` para los eventos que Kuntur no usa (`PostInvocation`).
pub fn antigravity_to_claude(input: &Value) -> Option<Value> {
    let name = match input.get("hookEventName")?.as_str()? {
        "SessionStart" => "SessionStart",
        "PreInvocation" => "UserPromptSubmit",
        "PreToolUse" => "PreToolUse",
        "PostToolUse" => "PostToolUse",
        "Stop" => "Stop",
        _ => return None,
    };
    let call = input.get("toolCall");
    let fields = [
        ("hook_event_name", Some(Value::from(name))),
        ("session_id", input.get("conversationId").cloned()),
        ("cwd", input.get("cwd").cloned()),
        ("prompt", input.get("lastUserInput").cloned()),
        ("tool_name", call.and_then(|c| c.get("name")).cloned()),
        ("tool_input", call.and_then(|c| c.get("args")).cloned()),
        ("tool_use_id", call.and_then(|c| c.get("id")).cloned()),
    ];
    let out: Map<String, Value> = fields
        .into_iter()
        .filter_map(|(k, v)| Some((k.to_string(), v?)))
        .collect();
    Some(Value::Object(out))
}

#[cfg(test)]
mod tests {
    use serde_json::{Value, json};

    use crate::EventKind;
    use crate::source::Source;

    #[test]
    fn argumentos_y_agentes() {
        for s in [Source::Claude, Source::Codex, Source::Gemini, Source::Antigravity] {
            assert_eq!(Source::from_arg(s.arg()), s);
        }
        assert_eq!(Source::from_arg(Some("statusline")), Source::Claude);
        assert!(Source::Gemini.is_shell_tool("run_shell_command"));
        assert!(!Source::Gemini.is_shell_tool("Bash"));
    }

    #[test]
    fn gemini_herramienta_prompt_y_respuesta() {
        let pre = json!({"session_id": "g1", "hook_event_name": "BeforeTool", "cwd": "C:/web",
            "tool_name": "run_shell_command", "tool_input": {"command": "npm test"}});
        let e = Source::Gemini.event(&pre, "k1").unwrap();
        assert_eq!((e.kind, e.agent.as_deref()), (EventKind::PreTool, Some("gemini")));
        assert_eq!(
            (e.tool.as_deref(), e.detail.as_deref()),
            (Some("run_shell_command"), Some("npm test"))
        );

        let prompt = json!({"hook_event_name": "BeforeAgent", "prompt": "arregla el login"});
        let e = Source::Gemini.event(&prompt, "k1").unwrap();
        assert_eq!(
            (e.kind, e.prompt.as_deref()),
            (EventKind::Prompt, Some("arregla el login"))
        );

        let after = json!({"hook_event_name": "AfterAgent", "prompt": "x", "prompt_response": "Listo."});
        let e = Source::Gemini.event(&after, "k1").unwrap();
        assert_eq!((e.kind, e.message.as_deref()), (EventKind::Stop, Some("Listo.")));

        let perm =
            json!({"hook_event_name": "Notification", "notification_type": "ToolPermission", "message": "¿Ejecutar?"});
        let e = Source::Gemini.event(&perm, "k1").unwrap();
        assert_eq!(
            (e.kind, e.notification.as_deref()),
            (EventKind::Notification, Some("permission_prompt"))
        );

        // Eventos que no usa Kuntur (llegan en cada fragmento de la respuesta).
        assert!(
            Source::Gemini
                .event(&json!({"hook_event_name": "AfterModel"}), "k1")
                .is_none()
        );
        let deny: Value = serde_json::from_str(&Source::Gemini.deny_output("peligroso")).unwrap();
        assert_eq!(deny, json!({"decision": "deny", "reason": "peligroso"}));
        assert_eq!(Source::Gemini.quiet_output(), Some("{}"));
        assert_eq!(Source::Claude.quiet_output(), None);
    }

    #[test]
    fn antigravity_camel_case() {
        let pre = json!({"hookEventName": "PreToolUse", "conversationId": "c9", "cwd": "/srv",
            "modelName": "gemini-3-pro", "toolCall": {"id": "t1", "name": "run_command", "args": {"command": "ls"}}, "stepIdx": 3});
        let e = Source::Antigravity.event(&pre, "k2").unwrap();
        assert_eq!(
            (e.kind, e.agent.as_deref(), e.tool.as_deref()),
            (EventKind::PreTool, Some("agy"), Some("run_command"))
        );
        assert_eq!((e.detail.as_deref(), e.chat.as_deref()), (Some("ls"), Some("c9")));

        let prompt = json!({"hookEventName": "PreInvocation", "lastUserInput": "hola", "cwd": "/srv"});
        let e = Source::Antigravity.event(&prompt, "k2").unwrap();
        assert_eq!(
            (e.kind, e.prompt.as_deref(), e.cwd.as_deref()),
            (EventKind::Prompt, Some("hola"), Some("/srv"))
        );
        assert!(
            Source::Antigravity
                .event(&json!({"hookEventName": "PostInvocation"}), "k2")
                .is_none()
        );
        assert_eq!(Source::Antigravity.quiet_output(), None);
    }
}

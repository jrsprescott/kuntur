//! Lo que hace un agente, en palabras (0.9.0): "Editando pago.rs", "Ejecutando un comando", "Leyó
//! src/pago.rs". Sin GPUI.

use kuntur_agents::{PaneAgent, Step};

use crate::i18n::{T, t};

/// Clase de una herramienta, para nombrarla.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    Read,
    Edit,
    Write,
    Run,
    Search,
    Web,
    Delegate,
    Other,
}

fn kind(tool: &str) -> Kind {
    match tool {
        "Read" | "NotebookRead" => Kind::Read,
        "Edit" | "MultiEdit" | "NotebookEdit" => Kind::Edit,
        "Write" => Kind::Write,
        "Bash" | "PowerShell" => Kind::Run,
        "Grep" | "Glob" => Kind::Search,
        "WebFetch" | "WebSearch" => Kind::Web,
        "Agent" | "Task" => Kind::Delegate,
        _ => Kind::Other,
    }
}

/// Qué está haciendo ahora. De un comando, la explicación del agente; el comando entero se ve al
/// pasar el mouse.
pub fn doing(step: &Step) -> String {
    let with = |verb: T| match &step.detail {
        Some(d) => format!("{} {d}", t(verb)),
        None => t(verb).to_string(),
    };
    match kind(&step.tool) {
        Kind::Read => with(T::DoingRead),
        Kind::Edit => with(T::DoingEdit),
        Kind::Write => with(T::DoingWrite),
        Kind::Search => with(T::DoingSearch),
        Kind::Run => step.note.clone().unwrap_or_else(|| t(T::DoingRun).to_string()),
        Kind::Web => t(T::DoingWeb).to_string(),
        Kind::Delegate => t(T::DoingDelegate).to_string(),
        Kind::Other => format!("{} {}", t(T::DoingUse), short_tool(&step.tool)),
    }
}

/// El verbo de un paso en una lista: "Leyó" / "Lee", "Ejecutó" / "Ejecuta"…
pub fn verb(step: &Step) -> &'static str {
    let (now, past) = match kind(&step.tool) {
        Kind::Read => (T::StepRead, T::StepReadDone),
        Kind::Edit => (T::StepEdit, T::StepEditDone),
        Kind::Write => (T::StepWrite, T::StepWriteDone),
        Kind::Run => (T::StepRun, T::StepRunDone),
        Kind::Search | Kind::Web => (T::StepSearch, T::StepSearchDone),
        Kind::Delegate => (T::StepDelegate, T::StepDelegateDone),
        Kind::Other => (T::StepUse, T::StepUseDone),
    };
    t(if step.done { past } else { now })
}

/// Lo que acompaña al verbo: el detalle o, sin él, la herramienta.
pub fn object(step: &Step) -> String {
    match (&step.detail, kind(&step.tool)) {
        (Some(d), Kind::Other) => format!("{} · {d}", short_tool(&step.tool)),
        (Some(d), _) => d.clone(),
        (None, _) => short_tool(&step.tool).to_string(),
    }
}

/// "servidor · herramienta" de MCP sin su prefijo; las demás, tal cual.
fn short_tool(tool: &str) -> &str {
    tool.strip_prefix("mcp__")
        .map_or(tool, |t| t.rsplit("__").next().unwrap_or(t))
}

/// Qué hace el agente mientras trabaja: sus subagentes, la herramienta actual o "Pensando".
pub fn working_text(agent: &PaneAgent) -> String {
    match agent.subagent_counts().0 {
        0 => agent.current_step().map_or_else(
            // Un agente que solo avisa por OSC 7501 manda su acción ya escrita.
            || agent.action.clone().unwrap_or_else(|| t(T::DoingThink).to_string()),
            doing,
        ),
        1 => t(T::OneSubagent).to_string(),
        n => format!("{n} {}", t(T::ManySubagents)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn step(tool: &str, detail: Option<&str>, note: Option<&str>, done: bool) -> Step {
        Step {
            tool: tool.into(),
            detail: detail.map(Into::into),
            note: note.map(Into::into),
            done,
        }
    }

    #[test]
    fn que_hace_en_palabras() {
        assert_eq!(doing(&step("Edit", Some("pago.rs"), None, false)), "Editando pago.rs");
        assert_eq!(
            doing(&step("Bash", Some("cd /d/x; npm t"), None, false)),
            "Ejecutando un comando"
        );
        assert_eq!(
            doing(&step("Bash", Some("npm t"), Some("Corre las pruebas"), false)),
            "Corre las pruebas"
        );
        assert_eq!(
            doing(&step("mcp__github__list_issues", None, None, false)),
            "Usando list_issues"
        );
    }

    #[test]
    fn pasos_en_presente_y_pasado() {
        let now = step("Read", Some("a.rs"), None, false);
        let done = step("Read", Some("a.rs"), None, true);
        assert_eq!((verb(&now), verb(&done)), ("Lee", "Leyó"));
        assert_eq!(object(&done), "a.rs");
        assert_eq!(object(&step("mcp__db__query", Some("x"), None, true)), "query · x");
    }
}

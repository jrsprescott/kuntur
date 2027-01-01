//! Agentes de Claude Code en segundo plano (`claude --bg`, *agent view*): los que corren sin una
//! terminal. Se leen con `claude agents --json`, la interfaz documentada para scripts
//! (<https://code.claude.com/docs/en/agent-view>); aquí solo se interpreta su salida.

use serde_json::Value;

/// Agentes en segundo plano que se muestran como mucho.
const MAX_AGENTS: usize = 50;
/// Largo máximo del nombre.
const MAX_NAME: usize = 120;

/// Estado de un agente en segundo plano.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BackgroundState {
    Working,
    /// Pide permiso para una herramienta.
    Permission,
    /// Espera otra respuesta del usuario.
    Reply,
    Done,
    Failed,
    Stopped,
}

/// Un agente en segundo plano.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BackgroundAgent {
    /// Id corto para `claude attach <id>`: solo letras, números, `-` y `_` (se escribe en un shell).
    pub id: String,
    pub name: Option<String>,
    pub cwd: String,
    pub state: BackgroundState,
}

/// ¿Se puede escribir el id en cualquier shell sin comillas y sin que parezca una opción?
fn safe_id(id: &str) -> bool {
    id.len() <= 64
        && id.starts_with(|c: char| c.is_ascii_alphanumeric())
        && id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
}

fn state_of(v: &Value) -> BackgroundState {
    let field = |k: &str| v.get(k).and_then(Value::as_str);
    let blocked = || {
        if field("waitingFor") == Some("permission prompt") {
            BackgroundState::Permission
        } else {
            BackgroundState::Reply
        }
    };
    match (field("state"), field("status")) {
        (Some("done"), _) => BackgroundState::Done,
        (Some("failed"), _) => BackgroundState::Failed,
        (Some("stopped"), _) => BackgroundState::Stopped,
        (Some("blocked"), _) | (_, Some("waiting")) => blocked(),
        _ => BackgroundState::Working,
    }
}

/// Agentes en segundo plano de la salida de `claude agents --json` (los interactivos ya se ven en su
/// pestaña). `None` si no es la lista esperada (una versión sin esa opción).
pub fn parse(json: &str) -> Option<Vec<BackgroundAgent>> {
    let Value::Array(items) = serde_json::from_str(json.trim()).ok()? else {
        return None;
    };
    let text = |v: &Value, k: &str| v.get(k).and_then(Value::as_str).map(str::to_string);
    Some(
        items
            .iter()
            .filter(|v| v.get("kind").and_then(Value::as_str) == Some("background"))
            .filter_map(|v| {
                Some(BackgroundAgent {
                    id: text(v, "id").filter(|id| safe_id(id))?,
                    name: text(v, "name")
                        .map(|n| {
                            let clean: String = n.chars().filter(|c| !c.is_control()).take(MAX_NAME).collect();
                            clean.trim().to_string()
                        })
                        .filter(|n| !n.is_empty()),
                    cwd: text(v, "cwd").unwrap_or_default(),
                    state: state_of(v),
                })
            })
            .take(MAX_AGENTS)
            .collect(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn solo_los_de_segundo_plano_con_su_estado() {
        let json = r#"[
            {"pid":1,"cwd":"C:\\demo","kind":"interactive","startedAt":1,"sessionId":"s","status":"busy"},
            {"cwd":"C:\\demo\\api","kind":"background","startedAt":2,"id":"7c5dcf5d","state":"working","status":"busy","pid":2,"name":"Arreglar pruebas"},
            {"cwd":"C:\\demo","kind":"background","startedAt":3,"id":"b1","state":"blocked","status":"waiting","waitingFor":"permission prompt"},
            {"cwd":"C:\\demo","kind":"background","startedAt":4,"id":"b2","state":"blocked"},
            {"cwd":"C:\\demo","kind":"background","startedAt":5,"id":"b3","state":"done","status":"idle"},
            {"cwd":"C:\\demo","kind":"background","startedAt":6,"id":"b4","state":"failed"}
        ]"#;
        let got = parse(json).unwrap();
        let states: Vec<_> = got.iter().map(|a| (a.id.as_str(), a.state)).collect();
        assert_eq!(
            states,
            [
                ("7c5dcf5d", BackgroundState::Working),
                ("b1", BackgroundState::Permission),
                ("b2", BackgroundState::Reply),
                ("b3", BackgroundState::Done),
                ("b4", BackgroundState::Failed),
            ]
        );
        assert_eq!(got[0].name.as_deref(), Some("Arreglar pruebas"));
        assert_eq!(got[0].cwd, r"C:\demo\api");
        assert_eq!(got[1].name, None);
    }

    #[test]
    fn un_id_que_no_es_seguro_para_el_shell_se_descarta() {
        for id in ["a; rm -rf /", "$(x)", "--all", "", "a b", "a\nb"] {
            let json = serde_json::json!([{"kind": "background", "id": id, "cwd": "/"}]).to_string();
            assert_eq!(parse(&json), Some(Vec::new()), "{id:?}");
        }
    }

    #[test]
    fn otra_salida_no_es_una_lista() {
        assert_eq!(parse("[]"), Some(Vec::new()));
        assert_eq!(parse("error: unknown option '--json'"), None);
        assert_eq!(parse("{}"), None);
        assert_eq!(parse(""), None);
    }
}

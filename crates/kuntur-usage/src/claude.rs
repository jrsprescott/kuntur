//! Lector del historial de Claude Code: `~/.claude/projects/<carpeta>/*.jsonl` (y subcarpetas).
//!
//! Campos usados (2026-11):
//! - Respuestas: `type:"assistant"`, `message.{id, model, usage{input_tokens, output_tokens,
//!   cache_creation_input_tokens, cache_read_input_tokens}}`, `requestId`, `timestamp` (ISO 8601),
//!   `cwd`, `sessionId`. Una misma respuesta se repite en varias líneas (una por bloque de contenido):
//!   se cuenta una sola vez por (`message.id`, `requestId`).
//! - Títulos: `type:"ai-title"` (`aiTitle`) y `type:"custom-title"` (`customTitle`), con `sessionId`.
//!   El título que pone el usuario (`custom-title`) gana sobre el generado.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

use serde::Deserialize;

use crate::model::{AgentKind, Cost, UsageRecord};

#[derive(Deserialize)]
struct Line {
    #[serde(rename = "type")]
    kind: Option<String>,
    #[serde(rename = "requestId")]
    request_id: Option<String>,
    #[serde(rename = "sessionId")]
    session_id: Option<String>,
    timestamp: Option<String>,
    cwd: Option<String>,
    message: Option<Message>,
    #[serde(rename = "aiTitle")]
    ai_title: Option<String>,
    #[serde(rename = "customTitle")]
    custom_title: Option<String>,
}

#[derive(Deserialize)]
struct Message {
    id: Option<String>,
    model: Option<String>,
    usage: Option<Usage>,
}

#[derive(Deserialize)]
#[expect(clippy::struct_field_names, reason = "nombres del JSON de Claude Code")]
struct Usage {
    #[serde(default)]
    input_tokens: u64,
    #[serde(default)]
    output_tokens: u64,
    #[serde(default)]
    cache_creation_input_tokens: u64,
    #[serde(default)]
    cache_read_input_tokens: u64,
}

/// Estado compartido entre archivos: respuestas ya contadas y títulos por sesión.
#[derive(Default)]
struct Reader {
    seen: HashSet<(String, String)>,
    records: Vec<UsageRecord>,
    ai_titles: HashMap<String, String>,
    custom_titles: HashMap<String, String>,
}

impl Reader {
    fn feed(&mut self, text: &str, project_hint: Option<&str>) {
        for raw in text.lines() {
            // Atajo: la mayoría de las líneas son mensajes del usuario o herramientas.
            if !(raw.contains("\"assistant\"") || raw.contains("-title\"")) {
                continue;
            }
            let Ok(line) = serde_json::from_str::<Line>(raw) else {
                continue;
            };
            match line.kind.as_deref() {
                Some("assistant") => self.assistant(line, project_hint),
                Some("ai-title") => {
                    if let (Some(s), Some(t)) = (line.session_id, line.ai_title) {
                        self.ai_titles.insert(s, t);
                    }
                }
                Some("custom-title") => {
                    if let (Some(s), Some(t)) = (line.session_id, line.custom_title) {
                        self.custom_titles.insert(s, t);
                    }
                }
                _ => {}
            }
        }
    }

    fn assistant(&mut self, line: Line, project_hint: Option<&str>) {
        let Some(message) = line.message else { return };
        let Some(usage) = message.usage else { return };
        let model = message.model.unwrap_or_default();
        // Respuestas que genera el propio cliente (errores, cortes): sin tokens reales.
        if model == "<synthetic>" {
            return;
        }
        let Some(ts) = line.timestamp.as_deref().and_then(crate::parse_iso) else {
            return;
        };
        let key = (message.id.unwrap_or_default(), line.request_id.unwrap_or_default());
        let record_key = (key != (String::new(), String::new())).then(|| format!("{}|{}", key.0, key.1));
        if record_key.is_some() && !self.seen.insert(key) {
            return;
        }
        self.records.push(UsageRecord {
            agent: AgentKind::ClaudeCode,
            model,
            ts,
            input: usage.input_tokens,
            output: usage.output_tokens,
            cache_read: usage.cache_read_input_tokens,
            cache_write: usage.cache_creation_input_tokens,
            session_id: line.session_id.unwrap_or_default(),
            title: None,
            project: line.cwd.or_else(|| project_hint.map(str::to_string)),
            cost: Cost::Unknown,
            key: record_key,
        });
    }

    fn finish(mut self) -> Vec<UsageRecord> {
        for r in &mut self.records {
            r.title = self
                .custom_titles
                .get(&r.session_id)
                .or_else(|| self.ai_titles.get(&r.session_id))
                .cloned();
        }
        self.records
    }
}

/// Lee todos los `*.jsonl` bajo `root` (deduplicando respuestas entre archivos). La carpeta de primer
/// nivel (el proyecto codificado por Claude Code) es la pista de carpeta si una línea no trae `cwd`.
pub fn read_dir(root: &Path) -> Vec<UsageRecord> {
    let mut reader = Reader::default();
    for path in files(root) {
        let Ok(text) = std::fs::read_to_string(&path) else {
            continue;
        };
        reader.feed(&text, hint(root, &path).as_deref());
    }
    reader.finish()
}

/// Cuánto se lee de cada extremo de un chat para buscar su título.
const TITLE_WINDOW: u64 = 512 * 1024;

/// Título guardado de un chat de Claude Code: el que puso el usuario (`custom-title`) o el generado
/// (`ai-title`), el último de cada uno. Lee como mucho el final y el comienzo del archivo, que
/// puede pesar cientos de MB. `None` si el chat no existe o todavía no tiene título.
pub fn chat_title(root: &Path, chat: &str) -> Option<String> {
    // El id va en una ruta: solo letras, números y guiones.
    if chat.is_empty() || !chat.chars().all(|c| c.is_ascii_alphanumeric() || c == '-') {
        return None;
    }
    let name = format!("{chat}.jsonl");
    let path = std::fs::read_dir(root)
        .ok()?
        .filter_map(Result::ok)
        .map(|dir| dir.path().join(&name))
        .find(|p| p.is_file())?;
    title_of(&path)
}

/// Lo mismo, con la ruta del chat ya conocida.
pub(crate) fn title_of(path: &Path) -> Option<String> {
    let mut file = std::fs::File::open(path).ok()?;
    let len = file.metadata().ok()?.len();
    let tail = len.saturating_sub(TITLE_WINDOW);
    let (custom, generated) = titles_in(&read_window(&mut file, tail)?);
    if custom.is_some() || tail == 0 {
        return custom.or(generated);
    }
    let (first_custom, first_generated) = titles_in(&read_window(&mut file, 0)?);
    first_custom.or(generated).or(first_generated)
}

/// Hasta [`TITLE_WINDOW`] bytes desde `start`, como texto (los bytes cortados se reemplazan).
fn read_window(file: &mut std::fs::File, start: u64) -> Option<String> {
    use std::io::{Read, Seek, SeekFrom};
    file.seek(SeekFrom::Start(start)).ok()?;
    let mut bytes = Vec::new();
    file.take(TITLE_WINDOW).read_to_end(&mut bytes).ok()?;
    Some(String::from_utf8_lossy(&bytes).into_owned())
}

/// Últimos títulos del texto: (del usuario, generado). Las líneas cortadas no son JSON y se saltan.
fn titles_in(text: &str) -> (Option<String>, Option<String>) {
    let (mut custom, mut generated) = (None, None);
    for line in text.lines().filter(|l| l.contains("-title\"")) {
        let Ok(v) = serde_json::from_str::<serde_json::Value>(line) else {
            continue;
        };
        let title = |key: &str| {
            let t = v.get(key)?.as_str()?.split_whitespace().collect::<Vec<_>>().join(" ");
            (!t.is_empty()).then(|| t.chars().take(120).collect::<String>())
        };
        match v.get("type").and_then(serde_json::Value::as_str) {
            Some("custom-title") => custom = title("customTitle").or(custom),
            Some("ai-title") => generated = title("aiTitle").or(generated),
            _ => {}
        }
    }
    (custom, generated)
}

/// Archivos de historial bajo `root`, en orden estable.
pub fn files(root: &Path) -> Vec<PathBuf> {
    crate::files_under(root, &[".jsonl"])
}

/// Lee un solo archivo (importación incremental: solo se releen los que cambiaron). Las
/// respuestas repetidas en otros archivos se descartan después, por `key`.
pub fn read_file(root: &Path, path: &Path) -> Vec<UsageRecord> {
    let Ok(text) = std::fs::read_to_string(path) else {
        return Vec::new();
    };
    parse_lines(&text, hint(root, path).as_deref())
}

/// Carpeta de primer nivel bajo `root` (el proyecto codificado por Claude Code).
fn hint(root: &Path, path: &Path) -> Option<String> {
    path.strip_prefix(root)
        .ok()
        .and_then(Path::parent)
        .and_then(|dir| dir.components().next())
        .map(|c| c.as_os_str().to_string_lossy().into_owned())
}

/// Lee el texto de un JSONL. `project_hint` se usa como carpeta si la línea no trae `cwd`.
pub fn parse_lines(text: &str, project_hint: Option<&str>) -> Vec<UsageRecord> {
    let mut reader = Reader::default();
    reader.feed(text, project_hint);
    reader.finish()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn assistant(id: &str, req: &str, session: &str, input: u64, output: u64) -> String {
        format!(
            concat!(
                r#"{{"type":"assistant","requestId":"{req}","sessionId":"{session}","#,
                r#""timestamp":"2026-11-20T10:00:00.000Z","cwd":"C:\\src\\demo","#,
                r#""message":{{"id":"{id}","model":"claude-test-1","role":"assistant","#,
                r#""content":[{{"type":"text","text":"hola"}}],"#,
                r#""usage":{{"input_tokens":{input},"output_tokens":{output},"#,
                r#""cache_creation_input_tokens":7,"cache_read_input_tokens":11}}}}}}"#
            ),
            req = req,
            session = session,
            id = id,
            input = input,
            output = output,
        )
    }

    fn sample() -> String {
        [
            r#"{"type":"user","sessionId":"s1","message":{"role":"user","content":"hola"}}"#.to_string(),
            assistant("msg_1", "req_1", "s1", 3, 40),
            // La misma respuesta repetida (otro bloque de contenido): no se cuenta dos veces.
            assistant("msg_1", "req_1", "s1", 3, 40),
            r#"{"type":"assistant","message":{"id":"#.to_string(),
            assistant("msg_2", "req_2", "s1", 5, 60),
            r#"{"type":"ai-title","sessionId":"s1","aiTitle":"Titulo generado"}"#.to_string(),
        ]
        .join("\n")
    }

    /// El título del usuario gana al generado, aunque el archivo sea más grande que lo que se lee.
    #[test]
    fn titulo_guardado_de_un_chat() {
        let root = std::env::temp_dir().join(format!("kuntur-titulos-{}", std::process::id()));
        let dir = root.join("D--proyecto");
        std::fs::create_dir_all(&dir).unwrap();
        let ai = r#"{"type":"ai-title","sessionId":"a","aiTitle":"Generado"}"#;
        let custom = r#"{"type":"custom-title","sessionId":"a","customTitle":"Mi  título"}"#;
        let filler = format!("{{\"type\":\"user\",\"x\":\"{}\"}}\n", "ñ".repeat(500)).repeat(1_500);
        std::fs::write(dir.join("a.jsonl"), format!("{custom}\n{ai}\n")).unwrap();
        std::fs::write(dir.join("b.jsonl"), format!("{filler}{ai}\n")).unwrap();
        std::fs::write(dir.join("c.jsonl"), format!("{custom}\n{filler}{ai}\n")).unwrap();
        std::fs::write(dir.join("d.jsonl"), &filler).unwrap();
        let title = |chat: &str| chat_title(&root, chat);
        assert_eq!(title("a").as_deref(), Some("Mi título"));
        assert_eq!(title("b").as_deref(), Some("Generado"));
        assert_eq!(title("c").as_deref(), Some("Mi título"));
        assert_eq!(title("d"), None);
        assert_eq!(title("no-existe"), None);
        assert_eq!(title("..\\D--proyecto\\a"), None, "el id nunca sale de la carpeta");
        std::fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn cuenta_cada_respuesta_una_vez_y_asigna_el_titulo() {
        let records = parse_lines(&sample(), Some("pista"));
        assert_eq!(records.len(), 2);
        let input: u64 = records.iter().map(|r| r.input).sum();
        let output: u64 = records.iter().map(|r| r.output).sum();
        assert_eq!((input, output), (8, 100));
        let r = &records[0];
        assert_eq!(r.agent, AgentKind::ClaudeCode);
        assert_eq!(r.model, "claude-test-1");
        assert_eq!(r.cache_write, 7);
        assert_eq!(r.cache_read, 11);
        assert_eq!(r.session_id, "s1");
        assert_eq!(
            r.ts,
            "2026-11-20T10:00:00Z".parse::<jiff::Timestamp>().unwrap().as_second()
        );
        assert_eq!(r.project.as_deref(), Some(r"C:\src\demo"));
        assert!(records.iter().all(|r| r.title.as_deref() == Some("Titulo generado")));
    }

    #[test]
    fn el_titulo_del_usuario_gana_y_la_pista_cubre_la_carpeta() {
        let text = [
            r#"{"type":"custom-title","sessionId":"s2","customTitle":"Mi titulo"}"#.to_string(),
            r#"{"type":"assistant","requestId":"r","sessionId":"s2","timestamp":"2026-11-20T10:00:00Z","message":{"id":"m","model":"claude-x","usage":{"input_tokens":1,"output_tokens":2}}}"#.to_string(),
            r#"{"type":"ai-title","sessionId":"s2","aiTitle":"Generado"}"#.to_string(),
        ]
        .join("\n");
        let records = parse_lines(&text, Some("pista"));
        assert_eq!(records.len(), 1);
        assert_eq!(records[0].title.as_deref(), Some("Mi titulo"));
        assert_eq!(records[0].project.as_deref(), Some("pista"));
        assert_eq!((records[0].cache_read, records[0].cache_write), (0, 0));
    }

    #[test]
    fn lee_una_carpeta_y_deduplica_entre_archivos() {
        let root = std::env::temp_dir().join(format!("kuntur-usage-claude-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(root.join("proyecto").join("sub")).unwrap();
        std::fs::write(root.join("proyecto").join("a.jsonl"), sample()).unwrap();
        // Un archivo hijo que repite una respuesta del principal.
        std::fs::write(
            root.join("proyecto").join("sub").join("b.jsonl"),
            assistant("msg_2", "req_2", "s1", 5, 60),
        )
        .unwrap();
        std::fs::write(root.join("proyecto").join("notas.txt"), "no es jsonl").unwrap();
        let records = read_dir(&root);
        let _ = std::fs::remove_dir_all(&root);
        assert_eq!(records.len(), 2);

        assert!(read_dir(&root).is_empty(), "una carpeta inexistente no falla");
    }
}

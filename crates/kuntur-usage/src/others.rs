//! Lectores de más agentes de código (0.7.0): Gemini CLI, Qwen Code, GitHub Copilot CLI y Factory
//! Droid. Formatos verificados en su código fuente o documentación, y en los lectores de `ccusage`
//! (MIT): cómo se separa la caché de la entrada en cada uno.
//!
//! - **Gemini CLI**: `~/.gemini/tmp/<proyecto>/chats/*.jsonl` (y `.json` viejos). Mensajes
//!   `type: "gemini"` con `tokens {input, output, cached, thoughts, tool}`; `input` incluye la caché.
//! - **Qwen Code**: `~/.qwen/{projects,tmp}/<proyecto>/chats/*.jsonl` (y `chats/archive/`). Registros
//!   `type: "assistant"` con `usageMetadata` (esquema de Google: `promptTokenCount` incluye la caché).
//! - **Copilot CLI**: `~/.copilot/session-state/<id>/events.jsonl`. Eventos `session.usage_record`
//!   con `data.usage {model, inputTokens, outputTokens, cacheReadTokens, cacheWriteTokens}`;
//!   `inputTokens` incluye las dos cachés.
//! - **Factory Droid**: `~/.factory/sessions/**/<id>.settings.json` con `tokenUsage` acumulado de la
//!   sesión (un registro por sesión, con la fecha de `providerLockTimestamp` o la del archivo).

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use serde_json::Value;

use crate::{AgentKind, Cost, UsageRecord, files_under, parse_iso};

/// Número de un campo (o 0).
fn n(v: &Value, key: &str) -> u64 {
    v.get(key).and_then(Value::as_u64).unwrap_or(0)
}

fn s<'a>(v: &'a Value, key: &str) -> Option<&'a str> {
    v.get(key).and_then(Value::as_str).filter(|s| !s.is_empty())
}

/// Nombre de la carpeta del proyecto: el componente que sigue a `marker` en la ruta.
fn component_after(path: &Path, marker: &str) -> Option<String> {
    let parts: Vec<String> = path
        .components()
        .map(|c| c.as_os_str().to_string_lossy().into_owned())
        .collect();
    let i = parts.iter().position(|p| p == marker)?;
    parts.get(i + 1).cloned()
}

fn record(agent: AgentKind, model: &str, ts: i64, session: &str) -> UsageRecord {
    UsageRecord {
        agent,
        model: model.to_string(),
        ts,
        input: 0,
        output: 0,
        cache_read: 0,
        cache_write: 0,
        session_id: session.to_string(),
        title: None,
        project: None,
        cost: Cost::Unknown,
        key: None,
    }
}

/// Archivos de chat (`.json`/`.jsonl` dentro de una carpeta `chats`) bajo `root`.
fn chat_files(root: &Path) -> Vec<PathBuf> {
    files_under(root, &[".jsonl", ".json"])
        .into_iter()
        .filter(|p| p.components().any(|c| c.as_os_str() == "chats"))
        .collect()
}

// ── Gemini CLI ──────────────────────────────────────────────────────────────

/// Archivos de Gemini CLI bajo `~/.gemini/tmp`.
pub fn gemini_files(root: &Path) -> Vec<PathBuf> {
    chat_files(root)
}

/// `~/.gemini/projects.json` → carpeta del proyecto por id corto.
pub fn gemini_projects(gemini_dir: &Path) -> HashMap<String, String> {
    let Ok(text) = std::fs::read_to_string(gemini_dir.join("projects.json")) else {
        return HashMap::new();
    };
    let Ok(v) = serde_json::from_str::<Value>(&text) else {
        return HashMap::new();
    };
    v.get("projects")
        .and_then(Value::as_object)
        .map(|m| {
            m.iter()
                .filter_map(|(path, id)| Some((id.as_str()?.to_string(), path.clone())))
                .collect()
        })
        .unwrap_or_default()
}

/// Carpeta del proyecto de un archivo de Gemini: `tmp/<id corto>/chats/…` → la ruta registrada en
/// `projects.json` (o el id corto, si no está).
pub fn gemini_project<S: std::hash::BuildHasher>(
    root: &Path,
    file: &Path,
    projects: &HashMap<String, String, S>,
) -> Option<String> {
    let rel = file.strip_prefix(root).ok()?;
    let id = rel.components().next()?.as_os_str().to_string_lossy().into_owned();
    Some(projects.get(&id).cloned().unwrap_or(id))
}

/// Un mensaje de Gemini con tokens.
fn gemini_message(m: &Value, session: &str) -> Option<UsageRecord> {
    if s(m, "type") != Some("gemini") {
        return None;
    }
    let t = m.get("tokens")?;
    let (input, cached, thoughts, tool) = (n(t, "input"), n(t, "cached"), n(t, "thoughts"), n(t, "tool"));
    let ts = s(m, "timestamp").and_then(parse_iso)?;
    let mut r = record(AgentKind::Gemini, s(m, "model").unwrap_or("gemini"), ts, session);
    // `input` incluye lo que vino de la caché; las herramientas cuentan como entrada y el
    // razonamiento como salida.
    r.input = input.saturating_sub(cached.min(input)) + tool;
    r.cache_read = cached;
    r.output = n(t, "output") + thoughts;
    if r.input + r.output + r.cache_read == 0 {
        return None;
    }
    r.key = s(m, "id").map(|id| format!("{session}|{id}"));
    Some(r)
}

/// Lee un archivo de sesión de Gemini (JSONL nuevo o JSON viejo). `project`: carpeta del proyecto.
pub fn gemini_read_file(path: &Path, project: Option<&str>) -> Vec<UsageRecord> {
    let Ok(text) = std::fs::read_to_string(path) else {
        return Vec::new();
    };
    let fallback = path
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_default();
    gemini_parse(&text, &fallback, project)
}

pub fn gemini_parse(text: &str, fallback_session: &str, project: Option<&str>) -> Vec<UsageRecord> {
    let mut session = fallback_session.to_string();
    let mut title = None;
    // Por id: la última versión de cada mensaje (índice aparte: sesiones con miles de mensajes).
    let mut messages: Vec<Value> = Vec::new();
    let mut index: HashMap<String, usize> = HashMap::new();
    let mut push = |m: Value, messages: &mut Vec<Value>| {
        if let Some(id) = s(&m, "id") {
            if let Some(&i) = index.get(id) {
                messages[i] = m;
                return;
            }
            index.insert(id.to_string(), messages.len());
        }
        messages.push(m);
    };
    // JSON viejo: un documento con `messages`.
    if let Ok(doc) = serde_json::from_str::<Value>(text)
        && doc.is_object()
        && doc.get("messages").is_some()
    {
        if let Some(id) = s(&doc, "sessionId") {
            session = id.to_string();
        }
        title = s(&doc, "summary").map(str::to_string);
        for m in doc.get("messages").and_then(Value::as_array).into_iter().flatten() {
            push(m.clone(), &mut messages);
        }
    } else {
        for line in text.lines() {
            let Ok(v) = serde_json::from_str::<Value>(line) else {
                continue;
            };
            if let Some(set) = v.get("$set") {
                if let Some(t) = s(set, "summary") {
                    title = Some(t.to_string());
                }
                continue;
            }
            if v.get("$patch").is_some() || v.get("$rewindTo").is_some() {
                continue;
            }
            if s(&v, "type").is_none() {
                // Metadatos de la sesión.
                if let Some(id) = s(&v, "sessionId") {
                    session = id.to_string();
                }
                if let Some(t) = s(&v, "summary") {
                    title = Some(t.to_string());
                }
                continue;
            }
            push(v, &mut messages);
        }
    }
    messages
        .iter()
        .filter_map(|m| gemini_message(m, &session))
        .map(|mut r| {
            r.title.clone_from(&title);
            r.project = project.map(str::to_string);
            r
        })
        .collect()
}

// ── Qwen Code ───────────────────────────────────────────────────────────────

/// Archivos de Qwen Code bajo `~/.qwen` (`projects/*/chats` y `tmp/*/chats`).
pub fn qwen_files(qwen_dir: &Path) -> Vec<PathBuf> {
    let mut out = chat_files(&qwen_dir.join("projects"));
    out.extend(chat_files(&qwen_dir.join("tmp")));
    out.retain(|p| p.extension().is_some_and(|e| e == "jsonl"));
    out
}

pub fn qwen_read_file(path: &Path) -> Vec<UsageRecord> {
    let Ok(text) = std::fs::read_to_string(path) else {
        return Vec::new();
    };
    let fallback = path
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_default();
    qwen_parse(&text, &fallback)
}

pub fn qwen_parse(text: &str, fallback_session: &str) -> Vec<UsageRecord> {
    let mut out = Vec::new();
    let mut title: Option<String> = None;
    for line in text.lines() {
        let Ok(v) = serde_json::from_str::<Value>(line) else {
            continue;
        };
        // Título: registro de sistema `custom_title`.
        if s(&v, "subtype") == Some("custom_title")
            && let Some(t) = ["payload", "systemPayload", "data"]
                .iter()
                .find_map(|k| v.get(*k).and_then(|p| s(p, "customTitle")))
        {
            title = Some(t.to_string());
        }
        if s(&v, "type") != Some("assistant") {
            continue;
        }
        let Some(u) = v.get("usageMetadata") else { continue };
        let Some(ts) = s(&v, "timestamp").and_then(parse_iso) else {
            continue;
        };
        let prompt = n(u, "promptTokenCount");
        let cached = n(u, "cachedContentTokenCount").min(prompt);
        let candidates = n(u, "candidatesTokenCount");
        let total = n(u, "totalTokenCount");
        let thoughts = n(u, "thoughtsTokenCount");
        // El razonamiento puede venir dentro del total o aparte: no se cuenta dos veces.
        let reasoning = if total > 0 {
            thoughts.min(total.saturating_sub(prompt + candidates))
        } else {
            thoughts
        };
        let session = s(&v, "sessionId").unwrap_or(fallback_session);
        let mut r = record(AgentKind::Qwen, s(&v, "model").unwrap_or("qwen"), ts, session);
        r.input = prompt - cached;
        r.cache_read = cached;
        r.output = candidates + reasoning;
        if r.input + r.output + r.cache_read == 0 {
            continue;
        }
        r.project = s(&v, "cwd").map(str::to_string);
        r.key = s(&v, "uuid").map(|id| format!("{session}|{id}"));
        out.push(r);
    }
    if let Some(t) = title {
        for r in &mut out {
            r.title = Some(t.clone());
        }
    }
    out
}

// ── GitHub Copilot CLI ──────────────────────────────────────────────────────

/// `events.jsonl` de cada sesión bajo `~/.copilot/session-state`.
pub fn copilot_files(root: &Path) -> Vec<PathBuf> {
    files_under(root, &["events.jsonl"])
}

pub fn copilot_read_file(path: &Path) -> Vec<UsageRecord> {
    let Ok(text) = std::fs::read_to_string(path) else {
        return Vec::new();
    };
    let fallback = path
        .parent()
        .and_then(Path::file_name)
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_default();
    copilot_parse(&text, &fallback)
}

pub fn copilot_parse(text: &str, fallback_session: &str) -> Vec<UsageRecord> {
    let mut out = Vec::new();
    let mut session = fallback_session.to_string();
    let mut cwd = None;
    for line in text.lines() {
        let Ok(v) = serde_json::from_str::<Value>(line) else {
            continue;
        };
        let data = v.get("data").unwrap_or(&Value::Null);
        match s(&v, "type") {
            Some("session.start") => {
                if let Some(id) = s(data, "sessionId") {
                    session = id.to_string();
                }
                cwd = data.get("context").and_then(|c| s(c, "cwd")).map(str::to_string);
            }
            Some("session.usage_record") => {
                let Some(u) = data.get("usage") else { continue };
                let Some(ts) = s(&v, "timestamp").and_then(parse_iso) else {
                    continue;
                };
                let (read, write) = (n(u, "cacheReadTokens"), n(u, "cacheWriteTokens"));
                let mut r = record(AgentKind::Copilot, s(u, "model").unwrap_or("copilot"), ts, &session);
                // `inputTokens` incluye las dos cachés.
                r.input = n(u, "inputTokens").saturating_sub(read + write);
                r.output = n(u, "outputTokens");
                r.cache_read = read;
                r.cache_write = write;
                if r.input + r.output + r.cache_read + r.cache_write == 0 {
                    continue;
                }
                r.project.clone_from(&cwd);
                r.key = s(u, "apiCallId")
                    .or_else(|| s(&v, "id"))
                    .map(|id| format!("{session}|{id}"));
                out.push(r);
            }
            _ => {}
        }
    }
    out
}

// ── Factory Droid ───────────────────────────────────────────────────────────

/// `<sesión>.settings.json` bajo `~/.factory/sessions`.
pub fn droid_files(root: &Path) -> Vec<PathBuf> {
    files_under(root, &[".settings.json"])
}

pub fn droid_read_file(path: &Path) -> Vec<UsageRecord> {
    let Ok(text) = std::fs::read_to_string(path) else {
        return Vec::new();
    };
    let modified = std::fs::metadata(path)
        .and_then(|m| m.modified())
        .ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .and_then(|d| i64::try_from(d.as_secs()).ok())
        .unwrap_or(0);
    let name = path
        .file_name()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_default();
    let session = name.strip_suffix(".settings.json").unwrap_or(&name).to_string();
    let project = component_after(path, "sessions");
    droid_parse(&text, &session, modified, project)
}

pub fn droid_parse(text: &str, session: &str, modified: i64, project: Option<String>) -> Vec<UsageRecord> {
    let Ok(v) = serde_json::from_str::<Value>(text) else {
        return Vec::new();
    };
    let Some(u) = v.get("tokenUsage") else {
        return Vec::new();
    };
    let ts = s(&v, "providerLockTimestamp").and_then(parse_iso).unwrap_or(modified);
    let mut r = record(AgentKind::Droid, s(&v, "model").unwrap_or("droid"), ts, session);
    r.input = n(u, "inputTokens");
    r.output = n(u, "outputTokens") + n(u, "thinkingTokens");
    r.cache_read = n(u, "cacheReadTokens");
    r.cache_write = n(u, "cacheCreationTokens");
    if r.input + r.output + r.cache_read + r.cache_write == 0 {
        return Vec::new();
    }
    r.project = project;
    r.key = Some(format!("droid|{session}"));
    vec![r]
}

#[cfg(test)]
mod tests {
    use crate::AgentKind;
    use crate::others::{copilot_parse, droid_parse, gemini_parse, qwen_parse};

    #[test]
    fn gemini_jsonl_separa_la_cache_y_toma_la_ultima_version() {
        let text = [
            r#"{"sessionId":"g1","projectHash":"x","startTime":"2026-12-20T10:00:00Z","kind":"main"}"#,
            r#"{"id":"u1","timestamp":"2026-12-20T10:00:01Z","type":"user","content":"hola"}"#,
            r#"{"id":"m1","timestamp":"2026-12-20T10:00:02Z","type":"gemini","model":"gemini-3-pro","tokens":{"input":100,"output":5,"cached":60,"thoughts":3,"tool":2,"total":110}}"#,
            r#"{"id":"m1","timestamp":"2026-12-20T10:00:02Z","type":"gemini","model":"gemini-3-pro","tokens":{"input":100,"output":9,"cached":60,"thoughts":3,"tool":2,"total":114}}"#,
            r#"{"$set":{"summary":"Arreglar el login"}}"#,
        ]
        .join("\n");
        let r = gemini_parse(&text, "archivo", Some("C:/web"));
        assert_eq!(r.len(), 1);
        let r = &r[0];
        assert_eq!((r.agent, r.session_id.as_str()), (AgentKind::Gemini, "g1"));
        assert_eq!((r.input, r.cache_read, r.output), (42, 60, 12));
        assert_eq!(r.title.as_deref(), Some("Arreglar el login"));
        assert_eq!(r.project.as_deref(), Some("C:/web"));
    }

    #[test]
    fn gemini_json_viejo() {
        let text = r#"{"sessionId":"g2","messages":[{"id":"a","timestamp":"2026-12-20T09:00:00Z","type":"gemini","model":"gemini-2.5-flash","tokens":{"input":10,"output":4,"cached":0}}]}"#;
        let r = gemini_parse(text, "x", None);
        assert_eq!((r.len(), r[0].input, r[0].output), (1, 10, 4));
    }

    #[test]
    fn qwen_no_cuenta_dos_veces_el_razonamiento() {
        let text = [
            r#"{"uuid":"a","sessionId":"q1","timestamp":"2026-12-20T10:00:00Z","type":"assistant","cwd":"/srv/app","model":"qwen3-coder-plus","usageMetadata":{"promptTokenCount":1000,"candidatesTokenCount":50,"thoughtsTokenCount":20,"cachedContentTokenCount":400,"totalTokenCount":1070}}"#,
            r#"{"uuid":"b","sessionId":"q1","timestamp":"2026-12-20T10:01:00Z","type":"user"}"#,
            r#"{"uuid":"c","sessionId":"q1","type":"system","subtype":"custom_title","systemPayload":{"customTitle":"Migrar la API"}}"#,
        ]
        .join("\n");
        let r = qwen_parse(&text, "f");
        assert_eq!(r.len(), 1);
        assert_eq!((r[0].input, r[0].cache_read, r[0].output), (600, 400, 70));
        assert_eq!(r[0].project.as_deref(), Some("/srv/app"));
        assert_eq!(r[0].title.as_deref(), Some("Migrar la API"));
    }

    #[test]
    fn copilot_resta_las_caches_de_la_entrada() {
        let text = [
            r#"{"type":"session.start","id":"e0","timestamp":"2026-12-20T10:00:00Z","data":{"sessionId":"c1","context":{"cwd":"C:/repo"}}}"#,
            r#"{"type":"session.usage_record","id":"e1","timestamp":"2026-12-20T10:00:05Z","data":{"usage":{"model":"claude-sonnet-5-5","inputTokens":1500,"outputTokens":80,"cacheReadTokens":1000,"cacheWriteTokens":200,"apiCallId":"k1"}}}"#,
        ]
        .join("\n");
        let r = copilot_parse(&text, "carpeta");
        assert_eq!(r.len(), 1);
        assert_eq!(
            (r[0].input, r[0].output, r[0].cache_read, r[0].cache_write),
            (300, 80, 1000, 200)
        );
        assert_eq!(
            (r[0].session_id.as_str(), r[0].project.as_deref()),
            ("c1", Some("C:/repo"))
        );
    }

    #[test]
    fn droid_un_registro_por_sesion() {
        let text = r#"{"model":"glm-4.7","providerLockTimestamp":"2026-12-20T08:00:00Z","tokenUsage":{"inputTokens":1000,"outputTokens":200,"cacheReadTokens":50,"cacheCreationTokens":5,"thinkingTokens":30}}"#;
        let r = droid_parse(text, "s1", 0, Some("repo".into()));
        assert_eq!(r.len(), 1);
        assert_eq!(
            (r[0].input, r[0].output, r[0].cache_read, r[0].cache_write),
            (1000, 230, 50, 5)
        );
        assert!(droid_parse("{}", "s", 0, None).is_empty());
    }
}

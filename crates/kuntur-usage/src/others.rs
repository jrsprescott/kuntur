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
//! - **Kimi CLI / Kimi Code** (0.7.2): `~/.kimi{,-code}/sessions/<grupo>/<sesión>/[agents/<a>/]wire.jsonl`.
//!   Líneas `usage.record` con `usageScope: "turn"` y `usage {inputOther, output, inputCacheRead,
//!   inputCacheCreation}` (Kimi Code) o `message.type: "StatusUpdate"` con `payload.token_usage`
//!   en `snake_case` (Kimi CLI); `timestamp` en segundos. La caché ya viene aparte de la entrada.
//! - **Amp** (0.7.2): `~/.local/share/amp/threads/*.json`, un JSON por hilo. Los nuevos traen el uso
//!   en cada mensaje del asistente (`usage {inputTokens, outputTokens, cacheCreationInputTokens,
//!   cacheReadInputTokens}`); los viejos, en `usageLedger.events` (`tokens {input, output}`, con la
//!   caché en el mensaje `toMessageId`). Si hay libro de uso, manda él (los dos describen lo mismo).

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

// ── Kimi ────────────────────────────────────────────────────────────────────

/// Modelo de Kimi cuando el registro no lo dice (el plan "Kimi for Coding").
const KIMI_DEFAULT_MODEL: &str = "kimi-for-coding";

/// `wire.jsonl` de las sesiones bajo una carpeta de Kimi (`~/.kimi` o `~/.kimi-code`).
pub fn kimi_files(kimi_dir: &Path) -> Vec<PathBuf> {
    files_under(&kimi_dir.join("sessions"), &["wire.jsonl"])
}

/// Modelo configurado en `config.json` de Kimi (para los registros viejos, que no lo traen).
pub fn kimi_model(kimi_dir: &Path) -> Option<String> {
    let text = std::fs::read_to_string(kimi_dir.join("config.json")).ok()?;
    let v: Value = serde_json::from_str(&text).ok()?;
    s(&v, "model").map(str::to_string)
}

/// Lee un `wire.jsonl`. La sesión es la carpeta que sigue al grupo (`sessions/<grupo>/<sesión>`).
pub fn kimi_read_file(path: &Path, default_model: Option<&str>) -> Vec<UsageRecord> {
    let Ok(text) = std::fs::read_to_string(path) else {
        return Vec::new();
    };
    let session = component_after(path, "sessions")
        .and_then(|group| component_after(path, &group))
        .unwrap_or_default();
    kimi_parse(&text, &session, default_model.unwrap_or(KIMI_DEFAULT_MODEL))
}

pub fn kimi_parse(text: &str, session: &str, default_model: &str) -> Vec<UsageRecord> {
    let mut out = Vec::new();
    for line in text.lines() {
        let Ok(v) = serde_json::from_str::<Value>(line) else {
            continue;
        };
        let usage = if s(&v, "type") == Some("usage.record") {
            if s(&v, "usageScope") != Some("turn") {
                continue;
            }
            v.get("usage").map(|u| {
                (
                    n(u, "inputOther"),
                    n(u, "output"),
                    n(u, "inputCacheRead"),
                    n(u, "inputCacheCreation"),
                )
            })
        } else {
            v.get("message")
                .filter(|m| s(m, "type") == Some("StatusUpdate"))
                .and_then(|m| m.get("payload"))
                .and_then(|p| p.get("token_usage"))
                .map(|u| {
                    (
                        n(u, "input_other"),
                        n(u, "output"),
                        n(u, "input_cache_read"),
                        n(u, "input_cache_creation"),
                    )
                })
        };
        let Some((input, output, cache_read, cache_write)) = usage else {
            continue;
        };
        if input + output + cache_read + cache_write == 0 {
            continue;
        }
        let Some(ts) = v.get("timestamp").and_then(Value::as_f64).and_then(seconds) else {
            continue;
        };
        let mut r = record(AgentKind::Kimi, s(&v, "model").unwrap_or(default_model), ts, session);
        r.input = input;
        r.output = output;
        r.cache_read = cache_read;
        r.cache_write = cache_write;
        // Kimi CLI puede repetir un `StatusUpdate` (sesiones reanudadas): su `message_id` lo delata.
        r.key = v
            .pointer("/message/payload/message_id")
            .and_then(Value::as_str)
            .filter(|id| !id.is_empty())
            .map(|id| format!("{session}|{id}"));
        out.push(r);
    }
    out
}

/// Segundos Unix de una fecha en segundos con decimales; `None` si no cae entre 2000 y 2100 (dato
/// roto o en otra unidad).
#[expect(
    clippy::cast_possible_truncation,
    reason = "acotado a fechas entre 2000 y 2100 antes de convertir: cabe en i64"
)]
fn seconds(v: f64) -> Option<i64> {
    const RANGE: std::ops::RangeInclusive<f64> = 946_684_800.0..=4_102_444_800.0;
    RANGE.contains(&v).then(|| v.trunc() as i64)
}

// ── Amp ─────────────────────────────────────────────────────────────────────

/// Hilos de Amp (`~/.local/share/amp/threads/*.json`).
pub fn amp_files(root: &Path) -> Vec<PathBuf> {
    files_under(root, &[".json"])
}

pub fn amp_read_file(path: &Path) -> Vec<UsageRecord> {
    let Ok(text) = std::fs::read_to_string(path) else {
        return Vec::new();
    };
    let fallback = path
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_default();
    amp_parse(&text, &fallback)
}

/// Id de un mensaje de Amp (número o texto) como texto.
fn amp_id(v: &Value, key: &str) -> Option<String> {
    match v.get(key)? {
        Value::Number(n) => Some(n.to_string()),
        Value::String(t) if !t.is_empty() => Some(t.clone()),
        _ => None,
    }
}

pub fn amp_parse(text: &str, fallback_session: &str) -> Vec<UsageRecord> {
    let Ok(thread) = serde_json::from_str::<Value>(text) else {
        return Vec::new();
    };
    let session = s(&thread, "id").unwrap_or(fallback_session).to_string();
    let title = s(&thread, "title").map(str::to_string);
    let messages: Vec<&Value> = thread
        .get("messages")
        .and_then(Value::as_array)
        .map(|m| m.iter().filter(|m| s(m, "role") == Some("assistant")).collect())
        .unwrap_or_default();
    let events = thread
        .get("usageLedger")
        .and_then(|l| l.get("events"))
        .and_then(Value::as_array)
        .filter(|e| !e.is_empty());
    let mut out = Vec::new();
    if let Some(events) = events {
        // Caché por mensaje, para sumarla a su evento del libro.
        let cache: HashMap<String, (u64, u64)> = messages
            .iter()
            .filter_map(|m| {
                let u = m.get("usage")?;
                Some((
                    amp_id(m, "messageId")?,
                    (n(u, "cacheReadInputTokens"), n(u, "cacheCreationInputTokens")),
                ))
            })
            .collect();
        for e in events {
            let Some(t) = e.get("tokens") else { continue };
            let Some(ts) = s(e, "timestamp").and_then(parse_iso) else {
                continue;
            };
            let mut r = record(AgentKind::Amp, s(e, "model").unwrap_or("amp"), ts, &session);
            r.input = n(t, "input");
            r.output = n(t, "output");
            if let Some(&(read, write)) = amp_id(e, "toMessageId").and_then(|id| cache.get(&id)) {
                r.cache_read = read;
                r.cache_write = write;
            }
            if r.input + r.output + r.cache_read + r.cache_write == 0 {
                continue;
            }
            r.key = s(e, "id").map(|id| format!("{session}|{id}"));
            out.push(r);
        }
    } else {
        for m in messages {
            let Some(u) = m.get("usage") else { continue };
            let model = s(m, "model").or_else(|| s(u, "model")).unwrap_or("amp");
            let Some(ts) = s(m, "timestamp").or_else(|| s(u, "timestamp")).and_then(parse_iso) else {
                continue;
            };
            let mut r = record(AgentKind::Amp, model, ts, &session);
            r.input = n(u, "inputTokens");
            r.output = n(u, "outputTokens");
            r.cache_read = n(u, "cacheReadInputTokens");
            r.cache_write = n(u, "cacheCreationInputTokens");
            if r.input + r.output + r.cache_read + r.cache_write == 0 {
                continue;
            }
            r.key = amp_id(m, "messageId").map(|id| format!("{session}|{id}"));
            out.push(r);
        }
    }
    for r in &mut out {
        r.title.clone_from(&title);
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
    use crate::others::{amp_parse, copilot_parse, droid_parse, gemini_parse, kimi_parse, qwen_parse};

    #[test]
    fn kimi_lee_los_dos_formatos() {
        let text = [
            r#"{"type":"metadata","protocol_version":"1"}"#,
            r#"{"timestamp":1797500000.5,"message":{"type":"StatusUpdate","payload":{"token_usage":{"input_other":100,"output":20,"input_cache_read":300,"input_cache_creation":5}}}}"#,
            r#"{"type":"usage.record","usageScope":"turn","timestamp":1797500100,"model":"kimi-k2.6","usage":{"inputOther":10,"output":2,"inputCacheRead":7,"inputCacheCreation":0}}"#,
            r#"{"type":"usage.record","usageScope":"step","timestamp":1797500101,"usage":{"inputOther":99,"output":99}}"#,
            r#"{"type":"usage.record","usageScope":"turn","usage":{"inputOther":1}}"#,
        ]
        .join("\n");
        let r = kimi_parse(&text, "s1", "kimi-for-coding");
        assert_eq!(r.len(), 2, "sin pasos sueltos ni registros sin fecha");
        assert_eq!(
            (
                r[0].model.as_str(),
                r[0].input,
                r[0].output,
                r[0].cache_read,
                r[0].cache_write
            ),
            ("kimi-for-coding", 100, 20, 300, 5)
        );
        assert_eq!((r[1].model.as_str(), r[1].ts), ("kimi-k2.6", 1_797_500_100));
        assert_eq!(r[0].ts, 1_797_500_000);
        let with_id = r#"{"timestamp":1797500000,"message":{"type":"StatusUpdate","payload":{"message_id":"m1","token_usage":{"input_other":1}}}}"#;
        assert_eq!(kimi_parse(with_id, "s1", "k")[0].key.as_deref(), Some("s1|m1"));
    }

    #[test]
    fn amp_mensajes_y_libro_de_uso() {
        let thread = r#"{"id":"T-1","title":"Migrar","messages":[
            {"role":"user","messageId":0},
            {"role":"assistant","messageId":1,"timestamp":"2026-12-20T10:00:00Z","model":"claude-sonnet-5-5","usage":{"inputTokens":10,"outputTokens":178,"cacheCreationInputTokens":986,"cacheReadInputTokens":11372}}
        ]}"#;
        let r = amp_parse(thread, "f");
        assert_eq!(r.len(), 1);
        assert_eq!(
            (r[0].input, r[0].output, r[0].cache_read, r[0].cache_write),
            (10, 178, 11_372, 986)
        );
        assert_eq!(
            (r[0].session_id.as_str(), r[0].title.as_deref()),
            ("T-1", Some("Migrar"))
        );

        let ledger = r#"{"id":"T-2","usageLedger":{"events":[
            {"id":"e1","timestamp":"2026-12-20T11:00:00Z","model":"gpt-6.2-sol","tokens":{"input":1200,"output":340},"toMessageId":1}
        ]},"messages":[{"role":"assistant","messageId":1,"usage":{"cacheCreationInputTokens":500,"cacheReadInputTokens":7000}}]}"#;
        let r = amp_parse(ledger, "f");
        assert_eq!(r.len(), 1, "el libro manda: el mensaje no se cuenta otra vez");
        assert_eq!(
            (r[0].input, r[0].output, r[0].cache_read, r[0].cache_write),
            (1200, 340, 7000, 500)
        );
    }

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

//! Buscar en los chats guardados de Claude Code, Codex y `OpenCode`: lo que escribió el usuario y lo
//! que contestó el agente (ni herramientas ni sus salidas). Sin índice ni copia: se lee cada archivo
//! por líneas, del chat más reciente al más viejo, y se deja al primer acierto.

use std::fs::File;
use std::io::{BufRead, BufReader, Read};
use std::ops::{ControlFlow, Range};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

use memchr::memmem;
use rusqlite::{Connection, OpenFlags};
use serde_json::Value;

use crate::model::AgentKind;

/// Agentes cuyos chats se pueden buscar y retomar.
pub const SEARCHABLE: [AgentKind; 3] = [AgentKind::ClaudeCode, AgentKind::Codex, AgentKind::OpenCode];

/// El tipo de la línea y el de su contenido van al comienzo: una salida de herramienta puede pesar
/// varios MB y no hace falta mirarla.
const HEAD: usize = 4 * 1024;
/// Letras del fragmento antes y después de la primera coincidencia.
const BEFORE: usize = 50;
const AFTER: usize = 130;
/// Largo del título que sale del primer pedido.
const TITLE_CHARS: usize = 80;

/// Dónde está el historial de cada agente.
#[derive(Clone, Debug)]
pub struct ChatSources {
    pub claude_root: PathBuf,
    pub codex_root: PathBuf,
    pub opencode_db: PathBuf,
}

impl ChatSources {
    /// Carpetas habituales bajo la carpeta personal.
    pub fn under_home(home: &Path) -> Self {
        Self {
            claude_root: home.join(".claude").join("projects"),
            codex_root: home.join(".codex").join("sessions"),
            opencode_db: home.join(".local").join("share").join("opencode").join("opencode.db"),
        }
    }
}

/// Un chat donde aparece lo buscado.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ChatHit {
    pub agent: AgentKind,
    /// Id con el que su agente lo retoma.
    pub chat: String,
    pub title: String,
    pub project: Option<String>,
    /// Última actividad (segundos Unix).
    pub ts: i64,
    /// Parte del mensaje donde está (vacío si solo coincide el título).
    pub snippet: String,
}

/// Palabras buscadas: tienen que estar todas en el mismo mensaje, sin importar mayúsculas ni tildes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Query {
    words: Vec<String>,
}

impl Query {
    /// `None` con menos de dos letras: coincidiría con todo.
    pub fn parse(text: &str) -> Option<Self> {
        let words: Vec<String> = text.split_whitespace().map(fold).collect();
        (words.iter().map(|w| w.chars().count()).sum::<usize>() >= 2).then_some(Self { words })
    }

    /// Posición (en letras) de la primera palabra encontrada, si están todas.
    fn find(&self, text: &str) -> Option<usize> {
        let folded = fold(text);
        let mut first = usize::MAX;
        for w in &self.words {
            first = first.min(folded.find(w.as_str())?);
        }
        folded.get(..first).map(|before| before.chars().count())
    }

    /// Partes de `text` (en bytes) que coinciden, para resaltarlas: en orden y sin encimarse.
    pub fn highlights(&self, text: &str) -> Vec<Range<usize>> {
        let folded = fold(text);
        // `fold` cambia letra por letra: la n-ésima de uno es la n-ésima del otro.
        let starts: Vec<usize> = text.char_indices().map(|(i, _)| i).chain([text.len()]).collect();
        let mut found: Vec<Range<usize>> = Vec::new();
        for w in &self.words {
            let len = w.chars().count();
            for (at, _) in folded.match_indices(w.as_str()) {
                let n = folded[..at].chars().count();
                if let (Some(&a), Some(&b)) = (starts.get(n), starts.get(n + len)) {
                    found.push(a..b);
                }
            }
        }
        found.sort_by_key(|r| (r.start, r.end));
        let mut out: Vec<Range<usize>> = Vec::with_capacity(found.len());
        for r in found {
            match out.last_mut() {
                Some(last) if r.start <= last.end => last.end = last.end.max(r.end),
                _ => out.push(r),
            }
        }
        out
    }
}

/// Minúsculas y sin tildes, siempre una letra por letra.
fn fold(text: &str) -> String {
    text.chars()
        .map(|c| {
            let c = c.to_lowercase().next().unwrap_or(c);
            match c {
                'á' | 'à' | 'ä' | 'â' | 'ã' => 'a',
                'é' | 'è' | 'ë' | 'ê' => 'e',
                'í' | 'ì' | 'ï' | 'î' => 'i',
                'ó' | 'ò' | 'ö' | 'ô' | 'õ' => 'o',
                'ú' | 'ù' | 'ü' | 'û' => 'u',
                'ñ' => 'n',
                'ç' => 'c',
                c => c,
            }
        })
        .collect()
}

/// Busca en los chats de `agent` (`None`: en todos) y llama a `on_hit` con cada uno. Termina cuando
/// `cancel` se pone en verdadero o `on_hit` corta.
pub fn search(
    sources: &ChatSources,
    query: &Query,
    agent: Option<AgentKind>,
    cancel: &AtomicBool,
    mut on_hit: impl FnMut(ChatHit) -> ControlFlow<()>,
) {
    let wants = |a: AgentKind| agent.is_none_or(|x| x == a);
    // La base de OpenCode es una sola y chica: va primero.
    if wants(AgentKind::OpenCode) && opencode(&sources.opencode_db, query, cancel, &mut on_hit).is_break() {
        return;
    }
    let mut files: Vec<(i64, AgentKind, PathBuf)> = Vec::new();
    if wants(AgentKind::ClaudeCode) {
        files.extend(claude_chats(&sources.claude_root).map(|p| (modified(&p), AgentKind::ClaudeCode, p)));
    }
    if wants(AgentKind::Codex) {
        let rollouts = crate::codex::files(&sources.codex_root).into_iter();
        files.extend(rollouts.map(|p| (modified(&p), AgentKind::Codex, p)));
    }
    files.sort_by_key(|f| std::cmp::Reverse(f.0));
    let codex_titles = crate::codex::titles(&sources.codex_root);
    for (ts, kind, path) in files {
        if cancel.load(Ordering::Relaxed) {
            return;
        }
        let Some(mut found) = scan(&path, kind, query, cancel) else {
            continue;
        };
        let saved = match kind {
            AgentKind::Codex => codex_titles.get(&found.chat).cloned(),
            _ => crate::claude::title_of(&path),
        };
        let by_title = saved.as_deref().is_some_and(|t| query.find(t).is_some());
        if found.snippet.is_none() && !by_title {
            continue;
        }
        let title = saved.or_else(|| found.first.take()).unwrap_or_default();
        let hit = ChatHit {
            agent: kind,
            chat: found.chat,
            title,
            project: found.project,
            ts,
            snippet: found.snippet.unwrap_or_default(),
        };
        if on_hit(hit).is_break() {
            return;
        }
    }
}

/// `<raíz>/<proyecto>/<chat>.jsonl`; los de subagentes, más adentro, no se retoman solos.
fn claude_chats(root: &Path) -> impl Iterator<Item = PathBuf> {
    std::fs::read_dir(root)
        .into_iter()
        .flatten()
        .filter_map(Result::ok)
        .filter_map(|dir| std::fs::read_dir(dir.path()).ok())
        .flatten()
        .filter_map(Result::ok)
        .map(|f| f.path())
        .filter(|p| p.extension().is_some_and(|e| e == "jsonl"))
}

fn modified(path: &Path) -> i64 {
    std::fs::metadata(path)
        .and_then(|m| m.modified())
        .ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map_or(0, |d| i64::try_from(d.as_secs()).unwrap_or(i64::MAX))
}

/// Lo que se sabe de un archivo al terminar de leerlo.
#[derive(Default)]
struct Scan {
    chat: String,
    project: Option<String>,
    /// Primer pedido: el título si el chat no tiene.
    first: Option<String>,
    snippet: Option<String>,
}

/// Un mensaje de una línea del historial.
struct Message {
    from_user: bool,
    text: String,
}

fn scan(path: &Path, kind: AgentKind, query: &Query, cancel: &AtomicBool) -> Option<Scan> {
    let file = File::open(path).ok()?;
    let reader: Box<dyn Read> = if path.extension().is_some_and(|e| e == "zst") {
        Box::new(zstd::Decoder::new(file).ok()?)
    } else {
        Box::new(file)
    };
    let mut reader = BufReader::with_capacity(256 * 1024, reader);
    let mut out = Scan {
        chat: path
            .file_name()?
            .to_string_lossy()
            .trim_end_matches(".zst")
            .trim_end_matches(".jsonl")
            .to_string(),
        ..Scan::default()
    };
    let mut line = Vec::new();
    loop {
        line.clear();
        // Un archivo cortado o dañado: se queda con lo que ya se leyó.
        if reader.read_until(b'\n', &mut line).unwrap_or(0) == 0 {
            return Some(out);
        }
        if cancel.load(Ordering::Relaxed) {
            return None;
        }
        let message = match kind {
            AgentKind::Codex => codex_message(&line, &mut out),
            _ => claude_message(&line, &mut out),
        };
        let Some(message) = message else { continue };
        if out.first.is_none() && message.from_user {
            out.first = Some(one_line(&message.text).chars().take(TITLE_CHARS).collect());
        }
        if let Some(at) = query.find(&message.text) {
            out.snippet = Some(snippet(&message.text, at));
            return Some(out);
        }
    }
}

/// ¿Está `needle` al comienzo de la línea?
fn head_has(line: &[u8], needle: &str) -> bool {
    memmem::find(&line[..line.len().min(HEAD)], needle.as_bytes()).is_some()
}

/// Lo que escribió una persona o contestó el agente; no lo que agrega el programa
/// (`<system-reminder>`, `<environment_context>`, las instrucciones del proyecto).
fn is_written(text: &str) -> bool {
    let t = text.trim_start();
    !(t.is_empty() || t.starts_with('<') || t.starts_with("# AGENTS.md") || t.starts_with("Caveat:"))
}

/// Une los textos de una lista de bloques `{"type": <tipo>, "text": …}`.
fn block_texts(content: &Value, kinds: &[&str]) -> String {
    let texts: Vec<&str> = content
        .as_array()
        .into_iter()
        .flatten()
        .filter(|b| b["type"].as_str().is_some_and(|t| kinds.contains(&t)))
        .filter_map(|b| b["text"].as_str())
        .filter(|t| is_written(t))
        .collect();
    texts.join("\n")
}

fn claude_message(line: &[u8], out: &mut Scan) -> Option<Message> {
    let user_text = head_has(line, r#""role":"user","content":""#);
    if !(user_text || head_has(line, r#""type":"text""#)) || head_has(line, r#""tool_use_id""#) {
        return None;
    }
    let v: Value = serde_json::from_slice(line).ok()?;
    if let Some(cwd) = v["cwd"].as_str() {
        out.project = Some(cwd.to_string());
    }
    let added = ["isMeta", "isSidechain", "isCompactSummary"];
    if added.iter().any(|k| v[*k].as_bool() == Some(true)) {
        return None;
    }
    let from_user = v["type"] == "user";
    if !from_user && v["type"] != "assistant" {
        return None;
    }
    let content = &v["message"]["content"];
    let text = match content.as_str() {
        Some(t) if is_written(t) => t.to_string(),
        Some(_) => return None,
        None => block_texts(content, &["text"]),
    };
    (!text.is_empty()).then_some(Message { from_user, text })
}

fn codex_message(line: &[u8], out: &mut Scan) -> Option<Message> {
    let meta = head_has(line, r#""session_meta""#);
    if !(meta || head_has(line, r#""type":"message""#)) {
        return None;
    }
    let v: Value = serde_json::from_slice(line).ok()?;
    let p = &v["payload"];
    if meta && v["type"] == "session_meta" {
        if let Some(id) = p["id"].as_str().or_else(|| p["session_id"].as_str()) {
            out.chat = id.to_string();
        }
        out.project = p["cwd"].as_str().map(str::to_string);
        return None;
    }
    let from_user = p["role"] == "user";
    if p["type"] != "message" || !(from_user || p["role"] == "assistant") {
        return None;
    }
    let text = block_texts(&p["content"], &["input_text", "output_text"]);
    (!text.is_empty()).then_some(Message { from_user, text })
}

/// `OpenCode`: los textos de cada sesión, de la más reciente a la más vieja. Solo lectura; una base
/// con otra forma no aporta nada.
fn opencode(
    db: &Path,
    query: &Query,
    cancel: &AtomicBool,
    on_hit: &mut impl FnMut(ChatHit) -> ControlFlow<()>,
) -> ControlFlow<()> {
    const SQL: &str = "SELECT s.id, s.title, s.directory, s.time_updated, json_extract(p.data, '$.text') \
        FROM session s LEFT JOIN part p ON p.session_id = s.id AND json_extract(p.data, '$.type') = 'text' \
        WHERE s.parent_id IS NULL ORDER BY s.time_updated DESC, s.id, p.time_created";
    if !db.is_file() {
        return ControlFlow::Continue(());
    }
    let flags = OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX;
    let Ok(con) = Connection::open_with_flags(db, flags) else {
        return ControlFlow::Continue(());
    };
    let Ok(mut stmt) = con.prepare(SQL) else {
        return ControlFlow::Continue(());
    };
    let Ok(mut rows) = stmt.query([]) else {
        return ControlFlow::Continue(());
    };
    // La sesión que se está leyendo, y si ya se mostró.
    let mut current: Option<(ChatHit, bool)> = None;
    while let Ok(Some(row)) = rows.next() {
        if cancel.load(Ordering::Relaxed) {
            return ControlFlow::Break(());
        }
        let Ok(id) = row.get::<_, String>(0) else { continue };
        if current.as_ref().is_none_or(|(h, _)| h.chat != id) {
            title_only(current.take(), query, on_hit)?;
            let title: Option<String> = row.get(1).unwrap_or_default();
            let hit = ChatHit {
                agent: AgentKind::OpenCode,
                chat: id,
                title: title.unwrap_or_default(),
                project: row.get(2).unwrap_or_default(),
                ts: row.get::<_, i64>(3).unwrap_or(0) / 1000,
                snippet: String::new(),
            };
            current = Some((hit, false));
        }
        let text: Option<String> = row.get(4).unwrap_or_default();
        if let (Some((hit, shown @ false)), Some(text)) = (&mut current, text)
            && is_written(&text)
            && let Some(at) = query.find(&text)
        {
            hit.snippet = snippet(&text, at);
            *shown = true;
            on_hit(hit.clone())?;
        }
    }
    title_only(current, query, on_hit)
}

/// Una sesión que ya se terminó de leer sin aciertos: cuenta si coincide su título.
fn title_only(
    done: Option<(ChatHit, bool)>,
    query: &Query,
    on_hit: &mut impl FnMut(ChatHit) -> ControlFlow<()>,
) -> ControlFlow<()> {
    match done {
        Some((hit, false)) if query.find(&hit.title).is_some() => on_hit(hit),
        _ => ControlFlow::Continue(()),
    }
}

fn one_line(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// El mensaje alrededor de la letra `at`, en una línea y con "…" donde se cortó.
fn snippet(text: &str, at: usize) -> String {
    let start = at.saturating_sub(BEFORE);
    let mut rest = text.chars().skip(start);
    let part: String = rest.by_ref().take(at - start + AFTER).collect();
    let (before, after) = (
        if start > 0 { "…" } else { "" },
        if rest.next().is_some() { "…" } else { "" },
    );
    format!("{before}{}{after}", one_line(&part))
}

#[cfg(test)]
mod tests {
    use super::*;

    const CLAUDE: &str = concat!(
        r#"{"type":"user","message":{"role":"user","content":"<command-name>/descuento</command-name>"},"cwd":"C:\\api"}"#,
        "\n",
        r#"{"type":"user","message":{"role":"user","content":"Corrige el total"},"cwd":"C:\\api"}"#,
        "\n",
        r#"{"type":"user","message":{"role":"user","content":[{"tool_use_id":"x","type":"tool_result","content":"secreto"}]}}"#,
        "\n",
        r#"{"type":"assistant","message":{"role":"assistant","content":[{"type":"text","text":"El total sale mal cuando hay una OPERACIÓN con descuento mayor"}]},"cwd":"C:\\api"}"#,
        "\n",
        r#"{"type":"ai-title","aiTitle":"Arreglar la caja","sessionId":"abc"}"#,
        "\n",
    );

    fn sources(tag: &str) -> (PathBuf, ChatSources) {
        let home = std::env::temp_dir().join(format!("kuntur-chats-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&home);
        let s = ChatSources::under_home(&home);
        std::fs::create_dir_all(s.claude_root.join("C--api").join("abc").join("subagents")).unwrap();
        std::fs::create_dir_all(s.codex_root.join("2027")).unwrap();
        std::fs::create_dir_all(s.opencode_db.parent().unwrap()).unwrap();
        (home, s)
    }

    fn run(s: &ChatSources, q: &str, agent: Option<AgentKind>) -> Vec<ChatHit> {
        let mut hits = Vec::new();
        search(s, &Query::parse(q).unwrap(), agent, &AtomicBool::new(false), |h| {
            hits.push(h);
            ControlFlow::Continue(())
        });
        hits
    }

    #[test]
    fn encuentra_en_claude_sin_herramientas_ni_subagentes() {
        let (home, s) = sources("claude");
        let dir = s.claude_root.join("C--api");
        std::fs::write(dir.join("abc.jsonl"), CLAUDE).unwrap();
        std::fs::write(dir.join("abc").join("subagents").join("agent-1.jsonl"), CLAUDE).unwrap();
        let hits = run(&s, "operacion descuento", None);
        assert_eq!(hits.len(), 1, "{hits:?}");
        assert_eq!(
            (hits[0].chat.as_str(), hits[0].title.as_str()),
            ("abc", "Arreglar la caja")
        );
        assert_eq!(hits[0].project.as_deref(), Some("C:\\api"));
        assert!(hits[0].snippet.contains("OPERACIÓN con descuento"));
        assert!(run(&s, "secreto", None).is_empty(), "salidas de herramientas");
        assert!(run(&s, "command-name", None).is_empty(), "lo que agrega el programa");
        let by_title = run(&s, "arreglar", None);
        assert_eq!((by_title.len(), by_title[0].snippet.as_str()), (1, ""));
        assert!(run(&s, "total", Some(AgentKind::Codex)).is_empty(), "filtro por agente");
        let _ = std::fs::remove_dir_all(home);
    }

    #[test]
    fn encuentra_en_codex_tambien_comprimido() {
        let (home, s) = sources("codex");
        let text = concat!(
            r#"{"type":"session_meta","payload":{"id":"id-1","cwd":"C:\\web"}}"#,
            "\n",
            r##"{"type":"response_item","payload":{"type":"message","role":"user","content":[{"type":"input_text","text":"# AGENTS.md cupones"}]}}"##,
            "\n",
            r#"{"type":"response_item","payload":{"type":"message","role":"user","content":[{"type":"input_text","text":"Aplica los cupones"}]}}"#,
            "\n",
        );
        let packed = zstd::encode_all(text.as_bytes(), 1).unwrap();
        std::fs::write(s.codex_root.join("2027").join("rollout-1.jsonl.zst"), packed).unwrap();
        let hits = run(&s, "cupones", None);
        assert_eq!(hits.len(), 1);
        assert_eq!(
            (hits[0].chat.as_str(), hits[0].title.as_str()),
            ("id-1", "Aplica los cupones")
        );
        assert_eq!(hits[0].snippet, "Aplica los cupones");
        let _ = std::fs::remove_dir_all(home);
    }

    #[test]
    fn encuentra_en_opencode_una_vez_por_sesion() {
        let (home, s) = sources("opencode");
        let con = Connection::open(&s.opencode_db).unwrap();
        con.execute_batch(
            r#"CREATE TABLE session(id TEXT, parent_id TEXT, title TEXT, directory TEXT, time_updated INTEGER);
            CREATE TABLE part(session_id TEXT, time_created INTEGER, data TEXT);
            INSERT INTO session VALUES('s1', NULL, 'Reporte', 'C:/inf', 2000), ('s2', 's1', 'hijo', 'C:/inf', 3000),
                ('s3', NULL, 'El descuento', 'C:/inf', 1000);
            INSERT INTO part VALUES('s1', 1, '{"type":"text","text":"una columna con el descuento"}'),
                ('s1', 2, '{"type":"text","text":"otro descuento"}'), ('s1', 3, '{"type":"tool","text":"descuento"}'),
                ('s2', 1, '{"type":"text","text":"descuento del hijo"}');"#,
        )
        .unwrap();
        drop(con);
        let hits = run(&s, "descuento", None);
        let ids: Vec<&str> = hits.iter().map(|h| h.chat.as_str()).collect();
        assert_eq!(ids, ["s1", "s3"]);
        assert_eq!(
            (hits[0].ts, hits[0].snippet.as_str()),
            (2, "una columna con el descuento")
        );
        let _ = std::fs::remove_dir_all(home);
    }

    #[test]
    fn se_puede_cortar() {
        let (home, s) = sources("cortar");
        for n in 0..3 {
            std::fs::write(s.claude_root.join("C--api").join(format!("{n}.jsonl")), CLAUDE).unwrap();
        }
        let q = Query::parse("total").unwrap();
        let mut n = 0;
        search(&s, &q, None, &AtomicBool::new(false), |_| {
            n += 1;
            ControlFlow::Break(())
        });
        assert_eq!(n, 1);
        search(&s, &q, None, &AtomicBool::new(true), |_| {
            n += 1;
            ControlFlow::Continue(())
        });
        assert_eq!(n, 1, "cancelada antes de empezar");
        let _ = std::fs::remove_dir_all(home);
    }

    #[test]
    fn resalta_sin_partir_letras() {
        let q = Query::parse("ACCION accion canon").unwrap();
        let text = "¿Acción? cañón";
        let marked: Vec<&str> = q.highlights(text).into_iter().map(|r| &text[r]).collect();
        assert_eq!(marked, ["Acción", "cañón"]);
        assert_eq!(Query::parse(" a "), None);
        assert_eq!(Query::parse(""), None);
    }

    #[test]
    fn el_fragmento_marca_donde_se_corta() {
        let long = format!("{} aguja {}", "a".repeat(300), "b".repeat(300));
        let s = snippet(&long, 301);
        assert!(s.starts_with('…') && s.ends_with('…') && s.contains(" aguja "));
        assert_eq!(snippet("hola\n  aguja", 7), "hola aguja");
    }
}

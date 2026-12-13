//! Registro propio de Kuntur para la Auditoría (Fase 2): lo que decidió el guardarraíl de comandos
//! peligrosos y los archivos con secretos que leyó un agente (eventos de los ganchos). Un archivo
//! JSONL acotado (`guardarrail.jsonl` en la carpeta de configuración); la Auditoría lo une a los
//! comandos de los historiales de los agentes por el id de la llamada (`tool_use_id`).

use std::collections::HashMap;
use std::io::Write as _;
use std::path::Path;
use std::sync::Arc;

use kuntur_usage::AgentKind;
use serde::{Deserialize, Serialize};

use crate::model::{AuditRecord, LOCAL_HOST, clean_command, dedup};

/// Nombre del archivo en la carpeta de configuración.
pub const FILE_NAME: &str = "guardarrail.jsonl";
/// Tamaño a partir del cual el archivo se recorta a su segunda mitad (como mucho [`KEEP_LINES`]
/// líneas).
pub const MAX_BYTES: u64 = 256 * 1024;
pub const KEEP_LINES: usize = 500;

/// Qué decidió el guardarraíl (o qué se registró).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Decision {
    /// El usuario pulsó "Permitir una vez".
    Allowed,
    /// El usuario pulsó "Denegar".
    Denied,
    /// El guardarraíl está en "bloquear": se negó sin preguntar.
    Blocked,
    /// Nadie respondió a tiempo: decidió el agente.
    Expired,
    /// El agente leyó un archivo con secretos.
    SensitiveRead,
}

impl Decision {
    pub fn label(self) -> &'static str {
        match self {
            Decision::Allowed => "permitido una vez",
            Decision::Denied => "denegado",
            Decision::Blocked => "bloqueado",
            Decision::Expired => "sin respuesta",
            Decision::SensitiveRead => "archivo con secretos",
        }
    }
}

/// Una línea del registro.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct GuardEntry {
    /// Segundos Unix.
    pub ts: i64,
    pub decision: Decision,
    /// Herramienta (`Bash`, `PowerShell`, `Read`).
    pub tool: String,
    /// El comando (o "Read <archivo>"), ya sin secretos.
    pub command: String,
    /// Motivo del guardarraíl o aviso.
    #[serde(default)]
    pub reason: String,
    /// Id del chat del agente.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub chat: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cwd: Option<String>,
    /// `tool_use_id` de la llamada.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub key: Option<String>,
}

impl GuardEntry {
    /// Texto del aviso que muestra la Auditoría.
    pub fn alert(&self) -> String {
        match self.decision {
            Decision::SensitiveRead => self.reason.clone(),
            d if self.reason.is_empty() => format!("Guardarraíl: {}", d.label()),
            d => format!("Guardarraíl: {} · {}", d.label(), self.reason),
        }
    }

    /// Una línea JSON con salto de línea.
    pub fn to_line(&self) -> String {
        let mut line = serde_json::to_string(self).unwrap_or_default();
        line.push('\n');
        line
    }
}

/// Entradas de un texto JSONL (las líneas inválidas se ignoran).
pub fn parse(text: &str) -> Vec<GuardEntry> {
    text.lines()
        .filter(|l| !l.trim().is_empty())
        .filter_map(|l| serde_json::from_str(l).ok())
        .collect()
}

/// Lee el archivo (vacío si no existe).
pub fn read(path: &Path) -> Vec<GuardEntry> {
    std::fs::read_to_string(path).map(|t| parse(&t)).unwrap_or_default()
}

/// Agrega una entrada al archivo; si pasó de [`MAX_BYTES`], lo deja con la mitad más nueva de sus
/// líneas (como mucho [`KEEP_LINES`]).
pub fn append(path: &Path, entry: &GuardEntry) -> std::io::Result<()> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let mut f = std::fs::OpenOptions::new().create(true).append(true).open(path)?;
    f.write_all(entry.to_line().as_bytes())?;
    drop(f);
    if std::fs::metadata(path).is_ok_and(|m| m.len() > MAX_BYTES) {
        let text = std::fs::read_to_string(path)?;
        let lines: Vec<&str> = text.lines().collect();
        let keep = &lines[lines.len() - (lines.len() / 2).min(KEEP_LINES)..];
        let tmp = path.with_extension("jsonl.tmp");
        std::fs::write(&tmp, format!("{}\n", keep.join("\n")))?;
        std::fs::rename(&tmp, path)?;
    }
    Ok(())
}

fn static_tool(tool: &str) -> &'static str {
    match tool {
        "Bash" => "Bash",
        "PowerShell" => "PowerShell",
        "Read" => "Read",
        _ => "Kuntur",
    }
}

/// Une las entradas del registro a los comandos: si la llamada ya está (misma `key`), le pone el
/// aviso; si no, la agrega como fila propia. Devuelve la lista sin repetidos, del más nuevo al más
/// viejo.
pub fn merge(mut records: Vec<Arc<AuditRecord>>, entries: &[GuardEntry]) -> Vec<Arc<AuditRecord>> {
    if entries.is_empty() {
        return records;
    }
    let by_key: HashMap<Box<str>, usize> = records
        .iter()
        .enumerate()
        .filter(|(_, r)| r.agent == AgentKind::ClaudeCode)
        .filter_map(|(i, r)| r.key.clone().map(|k| (k, i)))
        .collect();
    for e in entries {
        let alert: Arc<str> = Arc::from(e.alert());
        if let Some(&i) = e.key.as_deref().and_then(|k| by_key.get(k)) {
            let mut r = (*records[i]).clone();
            r.alert = Some(alert);
            records[i] = Arc::new(r);
            continue;
        }
        records.push(Arc::new(AuditRecord {
            ts: e.ts,
            agent: AgentKind::ClaudeCode,
            session: Arc::from(e.chat.as_deref().unwrap_or("")),
            chat: None,
            host: LOCAL_HOST,
            folder: e.cwd.as_deref().map(Arc::from),
            command: clean_command(e.command.clone()),
            tool: static_tool(&e.tool),
            // Sin clave propia: dos avisos del mismo comando son dos filas.
            key: e.key.as_deref().map(|k| format!("kuntur-{k}").into_boxed_str()),
            alert: Some(alert),
        }));
    }
    dedup(records)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(decision: Decision, key: Option<&str>, command: &str) -> GuardEntry {
        GuardEntry {
            ts: 1_000,
            decision,
            tool: "Bash".into(),
            command: command.into(),
            reason: "Borra fuera de la carpeta de la sesión".into(),
            chat: Some("chat-1".into()),
            cwd: Some("C:/proy".into()),
            key: key.map(Into::into),
        }
    }

    fn rec(ts: i64, key: &str, command: &str) -> Arc<AuditRecord> {
        Arc::new(AuditRecord {
            ts,
            agent: AgentKind::ClaudeCode,
            session: "chat-1".into(),
            chat: Some("Limpieza".into()),
            host: LOCAL_HOST,
            folder: None,
            command: command.into(),
            tool: "Bash",
            key: Some(key.into()),
            alert: None,
        })
    }

    #[test]
    fn el_aviso_se_une_al_comando_del_historial() {
        let records = vec![rec(900, "toolu_1", "rm -rf ../otro"), rec(800, "toolu_0", "ls")];
        let merged = merge(
            records,
            &[
                entry(Decision::Denied, Some("toolu_1"), "rm -rf ../otro"),
                entry(Decision::Blocked, None, "git push -f"),
            ],
        );
        assert_eq!(merged.len(), 3);
        // La nueva fila (ts 1000) va primero; el comando del historial conserva su chat.
        assert_eq!(&*merged[0].command, "git push -f");
        assert_eq!(
            merged[0].alert.as_deref(),
            Some("Guardarraíl: bloqueado · Borra fuera de la carpeta de la sesión")
        );
        assert_eq!(merged[1].chat.as_deref(), Some("Limpieza"));
        assert!(merged[1].alert.as_deref().unwrap().contains("denegado"));
        assert_eq!(merged[2].alert, None);
    }

    #[test]
    fn sin_historial_la_fila_es_propia_y_sin_secretos() {
        let mut e = entry(
            Decision::Allowed,
            Some("toolu_7"),
            "curl -H 'Authorization: Bearer abcdefghijklmnop1234' https://x",
        );
        e.cwd = None;
        let merged = merge(Vec::new(), &[e]);
        assert_eq!(merged.len(), 1);
        assert!(merged[0].command.contains("Bearer …[oculto]"), "{}", merged[0].command);
        assert_eq!(merged[0].key.as_deref(), Some("kuntur-toolu_7"));
        let read = GuardEntry {
            decision: Decision::SensitiveRead,
            tool: "Read".into(),
            command: "Read .env".into(),
            reason: "Leyó un archivo con secretos (.env)".into(),
            ..entry(Decision::SensitiveRead, None, "")
        };
        assert_eq!(read.alert(), "Leyó un archivo con secretos (.env)");
        assert_eq!(merge(Vec::new(), &[read])[0].tool, "Read");
    }

    #[test]
    fn archivo_acotado_y_lineas_rotas() {
        let dir = std::env::temp_dir().join(format!("kuntur-guard-log-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let path = dir.join(FILE_NAME);
        let e = entry(Decision::Expired, Some("k"), &"x".repeat(1_000));
        for _ in 0..400 {
            append(&path, &e).unwrap();
        }
        let size = std::fs::metadata(&path).unwrap().len();
        let entries = read(&path);
        let _ = std::fs::remove_dir_all(&dir);
        assert!(size <= MAX_BYTES + 2_000, "{size}");
        assert!(entries.len() <= KEEP_LINES && entries.len() > 50, "{}", entries.len());
        assert_eq!(entries[0], e);
        assert_eq!(parse("basura\n\n{\"ts\":1}\n").len(), 0);
        assert!(read(Path::new("Z:/no/existe.jsonl")).is_empty());
    }
}

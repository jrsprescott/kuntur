//! Uso de los agentes de código: lectores del historial local (Claude Code, Codex, `OpenCode`) y
//! agregaciones por período para la vista "Uso de agentes". Sin UI: la app lo llama en un hilo aparte.

pub mod aggregate;
pub mod chart;
pub mod claude;
pub mod codex;
pub mod export;
pub mod limits_log;
pub mod model;
pub mod opencode;
pub mod pricing;
pub mod store;
pub mod synthetic;

pub use aggregate::{
    AgentShare, AgentToday, ModelRow, Summary, TaskRow, Totals, pct_change, provider_of, summarize, today_by_agent,
    today_start, window_start,
};
pub use limits_log::{LimitsLog, WEEK_SECS};
pub use model::{AgentKind, Cost, Period, UsageRecord, WINDOW_DAYS};
pub use pricing::is_local_model;

use std::path::{Path, PathBuf};

/// El historial local de los agentes con lector (Claude Code, Codex y `OpenCode`) bajo la carpeta
/// personal `home`, desde `since` (segundos Unix). Lo que falte o no se pueda leer simplemente no
/// aporta registros.
pub fn load_local(home: &Path, since: i64) -> Vec<UsageRecord> {
    let mut all = claude::read_dir(&home.join(".claude").join("projects"));
    all.extend(codex::read_dir(&home.join(".codex").join("sessions")));
    all.extend(opencode::read_db(
        &home.join(".local").join("share").join("opencode").join("opencode.db"),
    ));
    all.retain(|r| r.ts >= since);
    for r in &mut all {
        r.key = None;
    }
    all.shrink_to_fit();
    all
}

/// Archivos bajo `root` (recursivo) cuyo nombre termina en alguno de `suffixes`, en orden estable.
/// Una carpeta inexistente o ilegible da una lista vacía.
pub(crate) fn files_under(root: &Path, suffixes: &[&str]) -> Vec<PathBuf> {
    let mut out = Vec::new();
    let mut pending = vec![root.to_path_buf()];
    while let Some(dir) = pending.pop() {
        let Ok(entries) = std::fs::read_dir(&dir) else { continue };
        for entry in entries.flatten() {
            let path = entry.path();
            match entry.file_type() {
                Ok(t) if t.is_dir() => pending.push(path),
                Ok(t) if t.is_file() => {
                    let name = entry.file_name();
                    let name = name.to_string_lossy();
                    if suffixes.iter().any(|s| name.ends_with(s)) {
                        out.push(path);
                    }
                }
                _ => {}
            }
        }
    }
    out.sort();
    out
}

/// Segundos Unix de una fecha ISO 8601 (`2026-11-20T10:00:00.000Z`).
pub(crate) fn parse_iso(s: &str) -> Option<i64> {
    s.parse::<jiff::Timestamp>().ok().map(jiff::Timestamp::as_second)
}

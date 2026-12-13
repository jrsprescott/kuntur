//! Auditoría **sintética** para las pruebas de humo y las capturas (`KUNTUR_SMOKE_AUDIT`): nunca se
//! muestran comandos reales del usuario en una captura. Determinista: la misma fecha da siempre los
//! mismos registros.

use std::sync::Arc;

use kuntur_usage::AgentKind;

use crate::model::{AuditRecord, Interner, LOCAL_HOST, dedup};

/// Días hacia atrás que cubre (la ventana de 30 días y algo más, que la vista no muestra).
pub const DAYS: i64 = 45;

/// Títulos de chats inventados.
const CHATS: [&str; 6] = [
    "Pagos con tarjeta en la tienda",
    "Pruebas de la API de pagos",
    "Arreglar el build de la app",
    "Migrar la base de datos",
    "Revisión del pipeline de CI",
    "Limpieza de dependencias",
];

const CLAUDE_COMMANDS: [&str; 10] = [
    "cargo test --workspace",
    "git status",
    "git diff --stat",
    "Get-ChildItem -Recurse -Filter *.rs | Measure-Object",
    "npm run build",
    "cargo clippy --all-targets -- -D warnings",
    "git log --oneline -5",
    "rg \"TODO\" src",
    "python -m pytest -q",
    "Remove-Item -Recurse -Force .\\target\\tmp",
];
const CODEX_COMMANDS: [&str; 8] = [
    "cargo build --release",
    "ls -la",
    "git add -A && git commit -m \"wip\"",
    "npm test",
    "cat package.json",
    "go test ./...",
    "docker compose up -d",
    "pnpm install",
];
const FOLDERS: [&str; 4] = [
    "C:\\proyectos\\tienda-web",
    "C:\\proyectos\\api-pagos",
    "C:\\proyectos\\app-movil",
    "/srv/demo/backend",
];

struct Rng(u64);

impl Rng {
    fn below(&mut self, n: u64) -> u64 {
        self.0 = self
            .0
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        (self.0 >> 33) % n.max(1)
    }

    /// Índice al azar menor que `len` (consume un número, como `below`).
    fn index(&mut self, len: usize) -> usize {
        let n = u64::try_from(len).expect("las listas sintéticas son cortas");
        usize::try_from(self.below(n)).expect("menor que la longitud de la lista")
    }

    /// Un elemento al azar de la lista.
    fn pick<T: Copy>(&mut self, items: &[T]) -> T {
        items[self.index(items.len())]
    }

    /// Como `below`, para sumar a segundos (`i64`).
    fn below_secs(&mut self, n: u64) -> i64 {
        i64::try_from(self.below(n)).expect("menor que n, que cabe en i64")
    }
}

/// Comandos de los últimos `DAYS` días hasta `now` (ninguno posterior), del más nuevo al más viejo.
pub fn records(now: i64) -> Vec<Arc<AuditRecord>> {
    let mut rng = Rng(0x61_7564_6974);
    let mut shared = Interner::default();
    let mut out = Vec::new();
    for day in 0..DAYS {
        let per_day = 2 + rng.below(9);
        for i in 0..per_day {
            let ts = now - day * 86_400 - rng.below_secs(86_400) - 60;
            let codex = rng.below(100) < 35;
            let (agent, command, tool) = if codex {
                let c = rng.pick(&CODEX_COMMANDS);
                (AgentKind::Codex, c, "shell_command")
            } else {
                let c = rng.pick(&CLAUDE_COMMANDS);
                let tool = if c.contains('-') && c.starts_with(char::is_uppercase) {
                    "PowerShell"
                } else {
                    "Bash"
                };
                (AgentKind::ClaudeCode, c, tool)
            };
            let folder = rng.pick(&FOLDERS);
            let chat = rng.index(CHATS.len());
            out.push(Arc::new(AuditRecord {
                ts,
                agent,
                session: shared.get(&format!("demo-{chat:04x}")),
                chat: Some(shared.get(CHATS[chat])),
                host: LOCAL_HOST,
                folder: Some(shared.get(folder)),
                command: command.into(),
                tool,
                key: Some(format!("demo-{day}-{i}").into()),
                alert: None,
            }));
        }
    }
    dedup(out)
}

/// Comandos SINTÉTICOS con secretos FALSOS (armados con `concat!` para que ningún escáner los tome
/// por reales), un `.env` leído y una decisión del guardarraíl: la prueba de humo de la redacción
/// (`KUNTUR_SMOKE_SECRETS`). Pasan por la misma limpieza que los registros reales.
pub fn secret_demo(now: i64) -> (Vec<Arc<AuditRecord>>, Vec<crate::guard_log::GuardEntry>) {
    use crate::guard_log::{Decision, GuardEntry};
    use crate::model::{clean_command, sensitive_read_alert};
    let commands = [
        concat!(
            "curl https://api.anthropic.com/v1/messages -H \"x-api-key: ",
            "sk-",
            "ant-api03-EJEMPLOfalsoNOesUNAclave0123456789abcdef\""
        ),
        concat!(
            "git remote set-url origin https://",
            "gh",
            "p_EJEMPLOfalsoNOesUNtoken0123456789abcd@github.com/demo/tienda-web.git"
        ),
        "psql postgres://admin:clave-de-prueba@localhost:5432/tienda -c \"select count(*) from pedidos\"",
        concat!("export OPENAI_API_KEY=", "sk-", "proj-EJEMPLOfalso0123456789abcdefgh"),
    ];
    let session: Arc<str> = Arc::from("demo-0001");
    let chat: Arc<str> = Arc::from(CHATS[1]);
    let folder: Arc<str> = Arc::from(FOLDERS[1]);
    let mut out: Vec<Arc<AuditRecord>> = commands
        .iter()
        .zip(1i64..)
        .map(|(c, n)| {
            Arc::new(AuditRecord {
                ts: now - 40 * n,
                agent: AgentKind::ClaudeCode,
                session: Arc::clone(&session),
                chat: Some(Arc::clone(&chat)),
                host: LOCAL_HOST,
                folder: Some(Arc::clone(&folder)),
                command: clean_command((*c).to_string()),
                tool: "Bash",
                key: Some(format!("demo-secreto-{n}").into()),
                alert: None,
            })
        })
        .collect();
    out.push(Arc::new(AuditRecord {
        ts: now - 20,
        agent: AgentKind::ClaudeCode,
        session: Arc::clone(&session),
        chat: Some(Arc::clone(&chat)),
        host: LOCAL_HOST,
        folder: Some(Arc::clone(&folder)),
        command: "Read C:\\proyectos\\api-pagos\\.env".into(),
        tool: "Read",
        key: Some("demo-env".into()),
        alert: Some(Arc::from(sensitive_read_alert(".env"))),
    }));
    let guard = vec![GuardEntry {
        ts: now - 10,
        decision: Decision::Denied,
        tool: "Bash".into(),
        command: "rm -rf C:\\proyectos".into(),
        reason: "Borra fuera de la carpeta de la sesión: C:\\proyectos".into(),
        chat: Some("demo-0001".into()),
        cwd: Some(FOLDERS[1].into()),
        key: Some("demo-guardarrail".into()),
    }];
    (out, guard)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn la_demo_de_secretos_sale_oculta() {
        let (records, guard) = secret_demo(1_795_000_000);
        let merged = crate::guard_log::merge(records, &guard);
        assert_eq!(merged.len(), 6);
        assert!(merged.iter().all(|r| !r.command.contains("EJEMPLOfalso")), "{merged:?}");
        assert!(merged.iter().any(|r| r.command.contains("sk-ant-…[oculto]")));
        assert!(merged.iter().any(|r| r.command.contains("admin:…[oculto]@")));
        assert_eq!(merged.iter().filter(|r| r.alert.is_some()).count(), 2);
    }

    #[test]
    fn deterministas_y_sin_futuro() {
        let now = 1_795_000_000;
        let a = records(now);
        assert_eq!(a, records(now));
        assert!(a.len() > 2 * usize::try_from(DAYS).expect("DAYS es positivo"));
        assert!(a.iter().all(|r| r.ts < now && r.ts > now - (DAYS + 1) * 86_400));
        assert!(a.windows(2).all(|w| w[0].ts >= w[1].ts));
        assert!(a.iter().any(|r| r.agent == AgentKind::Codex));
        assert!(a.iter().any(|r| r.agent == AgentKind::ClaudeCode));
    }
}

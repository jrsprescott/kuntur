//! Restaurar los agentes al reabrir Kuntur (mejora 7, 2026-12): la lógica pura. Qué agentes se
//! pueden reanudar y con qué argumentos (`claude --resume <id>`, `codex resume <id>`, `opencode
//! --session <id>`, o el último chat de la carpeta si no se conoce el id), la línea que se escribe
//! en la sesión, cuándo vale la pena volver a guardar y el texto "hace 2 h". El estado por sesión y
//! el dibujo están en `workspace/agent_resume_view.rs`.

use kuntur_agents::{ShellFlavor, quote_arg};
use kuntur_config::AgentResumeConfig;

use crate::i18n::Lang;

/// Agentes que se saben reanudar.
pub const RESUMABLE: [&str; 3] = ["claude", "codex", "opencode"];
/// Con el agente abierto, la hora en que se lo vio se vuelve a guardar cada tanto (segundos).
pub const SAVE_EVERY: u64 = 10 * 60;

/// Agente que corría en una sesión al cerrar Kuntur.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ResumeOffer {
    /// Id del agente en el catálogo (uno de [`RESUMABLE`]).
    pub agent: String,
    /// Id del chat, si se conoce (ya validado con [`valid_chat_id`]).
    pub chat: Option<String>,
    /// Carpeta donde corría.
    pub dir: Option<String>,
    /// Última vez que se lo vio abierto (segundos Unix).
    pub seen_at: u64,
}

/// ¿Se sabe reanudar este agente?
pub fn resumable(agent: &str) -> bool {
    RESUMABLE.contains(&agent)
}

/// Un id de chat seguro para pasarlo al shell: solo letras, números, `-` y `_` (los ids de Claude
/// Code y Codex son UUID; los de `OpenCode`, `ses_…`).
pub fn valid_chat_id(id: &str) -> bool {
    !id.is_empty() && id.len() <= 128 && id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
}

/// Argumentos para reanudar el chat (o, sin id, el último de la carpeta).
pub fn resume_args(agent: &str, chat: Option<&str>) -> Option<Vec<String>> {
    let chat = chat.filter(|c| valid_chat_id(c));
    let args: Vec<&str> = match (agent, chat) {
        ("claude", Some(id)) => vec!["--resume", id],
        ("claude" | "opencode", None) => vec!["--continue"],
        ("codex", Some(id)) => vec!["resume", id],
        ("codex", None) => vec!["resume", "--last"],
        ("opencode", Some(id)) => vec!["--session", id],
        _ => return None,
    };
    Some(args.into_iter().map(str::to_string).collect())
}

/// Línea para la terminal: ir a la carpeta (si hay) y lanzar el agente, en una sola línea.
pub fn resume_line(dir: Option<&str>, launch: &str, shell: ShellFlavor) -> String {
    let Some(dir) = dir.filter(|d| !d.trim().is_empty()) else {
        return launch.to_string();
    };
    let quoted = quote_arg(dir, shell);
    match shell {
        ShellFlavor::PowerShell => format!("cd {quoted}; {launch}"),
        ShellFlavor::Cmd => format!("cd /d {quoted} && {launch}"),
        ShellFlavor::Posix => format!("cd {quoted} && {launch}"),
    }
}

impl ResumeOffer {
    /// Desde `config.toml`; `None` si el agente no se sabe reanudar. Un id de chat inválido se
    /// descarta (queda "el último chat de la carpeta").
    pub fn from_config(c: &AgentResumeConfig) -> Option<Self> {
        resumable(&c.agent).then(|| Self {
            agent: c.agent.clone(),
            chat: c.chat.clone().filter(|id| valid_chat_id(id)),
            dir: c.dir.clone().filter(|d| !d.trim().is_empty()),
            seen_at: c.seen_at,
        })
    }

    pub fn to_config(&self) -> AgentResumeConfig {
        AgentResumeConfig {
            agent: self.agent.clone(),
            chat: self.chat.clone(),
            dir: self.dir.clone(),
            seen_at: self.seen_at,
        }
    }

    /// ¿Cambió lo que importa respecto de lo guardado? (otro agente, chat o carpeta, o pasó
    /// [`SAVE_EVERY`] desde la hora guardada).
    pub fn differs_from(&self, saved: &ResumeOffer) -> bool {
        self.agent != saved.agent
            || self.chat != saved.chat
            || self.dir != saved.dir
            || self.seen_at.saturating_sub(saved.seen_at) >= SAVE_EVERY
    }
}

/// "hace 5 min", "hace 2 h", "hace 3 d" (o "ahora").
pub fn age_label(now: u64, then: u64, lang: Lang) -> String {
    let secs = now.saturating_sub(then);
    let (n, unit) = match secs {
        0..60 => {
            return match lang {
                Lang::Es => "ahora".into(),
                Lang::En => "just now".into(),
            };
        }
        60..3_600 => (secs / 60, "min"),
        3_600..86_400 => (secs / 3_600, "h"),
        _ => (secs / 86_400, "d"),
    };
    match lang {
        Lang::Es => format!("hace {n} {unit}"),
        Lang::En => format!("{n} {unit} ago"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn argumentos_de_cada_agente() {
        let id = "0b5c9a3e-1111-2222-3333-444455556666";
        let v = |a: &[&str]| Some(a.iter().map(|s| (*s).to_string()).collect::<Vec<_>>());
        assert_eq!(resume_args("claude", Some(id)), v(&["--resume", id]));
        assert_eq!(resume_args("claude", None), v(&["--continue"]));
        assert_eq!(resume_args("codex", Some(id)), v(&["resume", id]));
        assert_eq!(resume_args("codex", None), v(&["resume", "--last"]));
        assert_eq!(resume_args("opencode", Some("ses_4Ab9")), v(&["--session", "ses_4Ab9"]));
        assert_eq!(resume_args("opencode", None), v(&["--continue"]));
        assert_eq!(resume_args("gemini", Some(id)), None);
        // Un id con algo raro nunca llega al shell: queda el último chat de la carpeta.
        for bad in ["a b", "x;rm -rf", "$(calc)", "a'b", &"x".repeat(200)] {
            assert_eq!(resume_args("claude", Some(bad)), v(&["--continue"]), "{bad:?}");
        }
    }

    #[test]
    fn linea_con_carpeta_segun_el_shell() {
        let launch = "claude --resume abc";
        assert_eq!(
            resume_line(Some(r"C:\mis proy\web"), launch, ShellFlavor::PowerShell),
            r"cd 'C:\mis proy\web'; claude --resume abc"
        );
        assert_eq!(
            resume_line(Some(r"C:\proy"), launch, ShellFlavor::Cmd),
            r"cd /d C:\proy && claude --resume abc"
        );
        assert_eq!(
            resume_line(Some("/home/a b"), launch, ShellFlavor::Posix),
            "cd '/home/a b' && claude --resume abc"
        );
        assert_eq!(resume_line(None, launch, ShellFlavor::PowerShell), launch);
        assert_eq!(resume_line(Some("  "), launch, ShellFlavor::PowerShell), launch);
        // La carpeta nunca se interpreta.
        assert_eq!(
            resume_line(Some("C:\\x$(calc)"), "codex resume --last", ShellFlavor::PowerShell),
            "cd 'C:\\x$(calc)'; codex resume --last"
        );
    }

    #[test]
    fn desde_y_hacia_la_configuracion() {
        let c = AgentResumeConfig {
            agent: "claude".into(),
            chat: Some("abc-123".into()),
            dir: Some(r"C:\proy".into()),
            seen_at: 100,
        };
        let o = ResumeOffer::from_config(&c).expect("se reanuda");
        assert_eq!(o.to_config(), c);
        let raro = AgentResumeConfig {
            chat: Some("a;b".into()),
            dir: Some(String::new()),
            ..c.clone()
        };
        let o = ResumeOffer::from_config(&raro).expect("se reanuda");
        assert_eq!((o.chat, o.dir), (None, None));
        let otro = AgentResumeConfig {
            agent: "extra:aider".into(),
            ..c
        };
        assert_eq!(ResumeOffer::from_config(&otro), None);
    }

    #[test]
    fn cuando_volver_a_guardar() {
        let a = ResumeOffer {
            agent: "claude".into(),
            chat: None,
            dir: Some("C:\\p".into()),
            seen_at: 1_000,
        };
        let mismo = ResumeOffer {
            seen_at: 1_000 + SAVE_EVERY - 1,
            ..a.clone()
        };
        assert!(!mismo.differs_from(&a));
        let tarde = ResumeOffer {
            seen_at: 1_000 + SAVE_EVERY,
            ..a.clone()
        };
        assert!(tarde.differs_from(&a));
        let con_chat = ResumeOffer {
            chat: Some("x".into()),
            ..a.clone()
        };
        assert!(con_chat.differs_from(&a));
    }

    #[test]
    fn antiguedad() {
        assert_eq!(age_label(1_000, 990, Lang::Es), "ahora");
        assert_eq!(age_label(1_000, 2_000, Lang::Es), "ahora", "un reloj que retrocede");
        assert_eq!(age_label(10_000, 10_000 - 300, Lang::Es), "hace 5 min");
        assert_eq!(age_label(10_000, 10_000 - 7_200, Lang::Es), "hace 2 h");
        assert_eq!(age_label(400_000, 400_000 - 3 * 86_400, Lang::Es), "hace 3 d");
        assert_eq!(age_label(10_000, 10_000 - 7_200, Lang::En), "2 h ago");
    }
}

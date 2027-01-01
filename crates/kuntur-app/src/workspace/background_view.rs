//! Agentes de Claude Code en segundo plano (`claude --bg`) en la sección Agentes de la barra
//! lateral: se consultan con `claude agents --json` y un clic los abre en una pestaña nueva
//! (`claude attach <id>`).

use std::time::Instant;

use kuntur_agents::background::{self, BackgroundAgent, BackgroundState};

use super::*;
use crate::i18n::{T, t};
use crate::sidebar::{Tone, folder_label};
use crate::worktree_flow::{RunError, run_hidden};

/// Cada cuánto se consulta con la ventana al frente.
const EVERY_FOCUSED: Duration = Duration::from_secs(30);
/// Y en segundo plano: cada consulta abre un proceso.
const EVERY_UNFOCUSED: Duration = Duration::from_secs(120);
/// Tras varios fallos seguidos (o una versión de Claude Code sin esta opción).
const EVERY_FAILING: Duration = Duration::from_secs(600);
const MAX_FAILURES: u32 = 3;
const TIMEOUT: Duration = Duration::from_secs(5);
/// Espera a que arranque el shell de la pestaña nueva.
const SHELL_DELAY: Duration = Duration::from_millis(1_500);

#[derive(Default)]
pub(super) struct BackgroundAgents {
    list: Vec<BackgroundAgent>,
    last: Option<Instant>,
    running: bool,
    failures: u32,
}

/// Resultado de una consulta.
enum Read {
    List(Vec<BackgroundAgent>),
    /// No respondió a tiempo: queda la lista anterior.
    Slow,
    /// `claude` no está o no conoce la opción.
    Unsupported,
}

/// ¿Toca consultar? `since` = tiempo desde la última (`None` = nunca).
fn due(since: Option<Duration>, window_active: bool, failures: u32) -> bool {
    let every = if failures >= MAX_FAILURES {
        EVERY_FAILING
    } else if window_active {
        EVERY_FOCUSED
    } else {
        EVERY_UNFOCUSED
    };
    since.is_none_or(|d| d >= every)
}

/// Consulta a Claude Code (bloquea: llamar en segundo plano).
fn read() -> Read {
    // La instalación por npm en Windows es un `.cmd`.
    let programs: &[&str] = if cfg!(windows) {
        &["claude", "claude.cmd"]
    } else {
        &["claude"]
    };
    let dir = std::env::temp_dir();
    for program in programs {
        match run_hidden(program, &dir, &["agents", "--json"], TIMEOUT) {
            Err(RunError::Missing) => {}
            Err(RunError::Failed) => return Read::Slow,
            Ok(out) if out.ok => return background::parse(&out.stdout).map_or(Read::Unsupported, Read::List),
            Ok(_) => return Read::Unsupported,
        }
    }
    Read::Unsupported
}

fn state_look(state: BackgroundState) -> (T, Tone) {
    match state {
        BackgroundState::Working => (T::BgWorking, Tone::Ok),
        BackgroundState::Permission => (T::BgPermission, Tone::Warn),
        BackgroundState::Reply => (T::BgReply, Tone::Warn),
        BackgroundState::Done => (T::BgDone, Tone::Muted),
        BackgroundState::Failed => (T::BgFailed, Tone::Warn),
        BackgroundState::Stopped => (T::BgStopped, Tone::Muted),
    }
}

impl Workspace {
    /// En cada lectura del monitor: consulta en segundo plano si ya toca y Claude Code está
    /// instalado. En las pruebas de humo, nunca los agentes reales.
    pub(super) fn poll_background(&mut self, cx: &mut Context<Self>) {
        if crate::monitor::in_smoke_test() {
            self.smoke_background(cx);
            return;
        }
        let since = self.background.last.map(|l| l.elapsed());
        if self.background.running
            || !self.installed.iter().any(|id| id == "claude")
            || !due(since, self.window_active, self.background.failures)
        {
            return;
        }
        self.background.running = true;
        cx.spawn(async move |this, cx| {
            let read = cx.background_executor().spawn(async { read() }).await;
            let _ = this.update(cx, |w, cx| {
                let b = &mut w.background;
                b.running = false;
                b.last = Some(Instant::now());
                let list = match read {
                    Read::List(list) => {
                        b.failures = 0;
                        list
                    }
                    Read::Slow => {
                        b.failures = b.failures.saturating_add(1);
                        return;
                    }
                    Read::Unsupported => {
                        b.failures = MAX_FAILURES;
                        Vec::new()
                    }
                };
                if b.list != list {
                    b.list = list;
                    cx.notify();
                }
            });
        })
        .detach();
    }

    /// Prueba de humo (`KUNTUR_SMOKE_BACKGROUND` = archivo JSON): una lista SINTÉTICA.
    fn smoke_background(&mut self, cx: &mut Context<Self>) {
        if self.background.last.is_some() {
            return;
        }
        self.background.last = Some(Instant::now());
        if let Some(list) = std::env::var_os("KUNTUR_SMOKE_BACKGROUND")
            .and_then(|p| std::fs::read_to_string(p).ok())
            .and_then(|s| background::parse(&s))
        {
            self.background.list = list;
            cx.notify();
        }
    }

    /// Filas de los agentes en segundo plano que pasan el filtro y la búsqueda, con su subtítulo.
    pub(super) fn sidebar_background(&self, query: &str, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let c = &self.colors;
        let mut rows: Vec<AnyElement> = self
            .background
            .list
            .iter()
            .filter(|a| {
                let waiting = matches!(a.state, BackgroundState::Permission | BackgroundState::Reply);
                match self.agent_filter {
                    AgentFilter::All => true,
                    AgentFilter::Waiting => waiting,
                    AgentFilter::Working => a.state == BackgroundState::Working,
                }
            })
            .filter(|a| {
                let name = a.name.as_deref().unwrap_or_default();
                crate::command_palette::matches(query, &format!("claude {name} {}", a.cwd))
            })
            .enumerate()
            .map(|(i, a)| {
                let (label, tone) = state_look(a.state);
                let folder = folder_label(&a.cwd);
                let name = a.name.clone().unwrap_or_else(|| a.id.clone());
                let tip: SharedString = format!("{name}\n{}\n{}", a.cwd, t(T::BgTip)).into();
                let agent = a.clone();
                let hover = c.hover;
                let line = |size: f32| {
                    div()
                        .min_w_0()
                        .text_size(px(size))
                        .whitespace_nowrap()
                        .overflow_hidden()
                        .text_ellipsis()
                };
                h_flex()
                    .id(("agent-bg", i))
                    .py(px(5.))
                    .px(px(10.))
                    .gap(px(9.))
                    .items_start()
                    .rounded(px(7.))
                    .cursor_pointer()
                    .hover(move |s| s.bg(hover))
                    .tooltip(move |window, cx| Tooltip::new(tip.clone()).build(window, cx))
                    .on_click(cx.listener(move |this, _, window, cx| this.attach_background(&agent, window, cx)))
                    .child(div().pt(px(1.)).child(self.agent_badge("claude", 18., 5.)))
                    .child(
                        v_flex()
                            .flex_1()
                            .min_w_0()
                            .child(
                                h_flex()
                                    .min_w_0()
                                    .gap(px(6.))
                                    .child(
                                        line(12.5)
                                            .font_weight(FontWeight::MEDIUM)
                                            .text_color(c.text)
                                            .child(name),
                                    )
                                    .child(
                                        div()
                                            .ml_auto()
                                            .flex_shrink_0()
                                            .text_size(px(11.))
                                            .text_color(self.tone_color(tone))
                                            .child(t(label)),
                                    ),
                            )
                            .child(line(11.5).text_color(c.muted).child(folder)),
                    )
                    .into_any_element()
            })
            .collect();
        if !rows.is_empty() {
            rows.insert(0, self.side_subtitle(t(T::BgTitle)).into_any_element());
        }
        rows
    }

    /// Abre el agente en una pestaña nueva, en su carpeta.
    fn attach_background(&mut self, agent: &BackgroundAgent, window: &mut Window, cx: &mut Context<Self>) {
        let dir = Some(PathBuf::from(&agent.cwd)).filter(|d| d.is_dir());
        let previous = std::mem::replace(&mut self.exact.next_session_dir, dir);
        self.new_session_with(None, window, cx);
        self.exact.next_session_dir = previous;
        let Some(sid) = self.sessions.active_id() else {
            return;
        };
        if let Some(view) = self.terminal(sid, false) {
            // `parse` solo deja ids de letras, números, `-` y `_`: no hacen falta comillas.
            view.read(cx)
                .send_line(format!("claude attach {}", agent.id), SHELL_DELAY);
        }
        self.busy.insert((sid, false));
    }
}

#[cfg(test)]
mod tests {
    // Sin `super::*`: GPUI exporta su propio atributo `test`, que taparía el de Rust.
    use super::{MAX_FAILURES, due};
    use std::time::Duration;

    #[test]
    fn se_consulta_menos_en_segundo_plano_y_tras_fallar() {
        let secs = |s| Some(Duration::from_secs(s));
        assert!(due(None, false, 0));
        assert!(!due(secs(29), true, 0));
        assert!(due(secs(30), true, 0));
        assert!(!due(secs(30), false, 0));
        assert!(due(secs(120), false, 0));
        assert!(!due(secs(120), true, MAX_FAILURES));
        assert!(due(secs(600), true, MAX_FAILURES));
    }
}

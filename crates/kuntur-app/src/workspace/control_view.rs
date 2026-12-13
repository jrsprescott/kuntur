//! Fase 3 · CLI / API local: lo que hace Kuntur con los pedidos de `kuntur-hook <subcomando>`
//! (`new-session`, `send`, `notify`, `badge`, `list`) que llegan por el named pipe de los ganchos,
//! y las insignias que ponen los scripts en las pestañas. Protocolo en `kuntur_hook::ctl`; lógica
//! pura en `crate::control`; documentación en `docs/cli.md`.
//!
//! Nada se ejecuta sin que se vea: `send` deja el texto escrito (Enter solo con `--enter`),
//! `new-session` abre una pestaña visible con un shell y un agente que Kuntur ya conoce.

use std::sync::OnceLock;

use kuntur_hook::ctl::{CtlError, Op, Reply, Request, SessionRef, clean_send_text, parse_color};

use super::toast_view::{Toast, ToastAction, ToastButton, ToastIcon};
use super::*;
use crate::control::{self, SessionInfo};
use crate::i18n::{T, t};

/// Color de una insignia sin `--color` (el azul de los íconos de PowerShell).
const DEFAULT_BADGE: u32 = 0x004e_a1ff;
/// Espera antes de escribir el agente en una pestaña recién abierta (que su shell arranque).
const AGENT_DELAY: Duration = Duration::from_millis(1_500);

/// Insignia puesta por un script (`kuntur badge`).
pub(super) struct CliBadge {
    pub text: String,
    pub color: u32,
    /// Proceso que la mantiene (`--pid`): al terminar, la insignia se va.
    #[cfg(windows)]
    watch: Option<control::ProcessWatch>,
}

/// Estado de la CLI dentro del `Workspace`.
#[derive(Default)]
pub(super) struct CliState {
    /// Sesión → su insignia (una por pestaña; la nueva reemplaza a la anterior).
    pub badges: HashMap<u64, CliBadge>,
}

/// Ruta de `kuntur-hook.exe` (junto a `kuntur.exe`), si existe. Se mira una sola vez.
pub(super) fn cli_path() -> Option<String> {
    static PATH: OnceLock<Option<String>> = OnceLock::new();
    PATH.get_or_init(|| {
        let exe = std::env::current_exe().ok()?;
        let cli = exe.with_file_name(if cfg!(windows) {
            "kuntur-hook.exe"
        } else {
            "kuntur-hook"
        });
        cli.is_file().then(|| cli.to_string_lossy().into_owned())
    })
    .clone()
}

impl Workspace {
    /// Atiende un pedido de la CLI y le responde en su pipe (en segundo plano).
    pub(super) fn apply_control(
        &mut self,
        request: Result<Request, CtlError>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        // Un pedido inválido no trae un pipe de respuesta confiable: la CLI ya valida lo mismo
        // antes de mandarlo, así que solo se descarta.
        let Ok(request) = request else { return };
        let reply = self.run_control(&request, window, cx);
        if let Some(pipe) = request.reply {
            cx.background_executor()
                .spawn(async move {
                    let _ = kuntur_hook::send(&pipe, &reply.encode());
                })
                .detach();
        }
    }

    /// Sesión de la terminal que llama (`KUNTUR_SESSION`).
    fn caller_session(&self, caller: Option<&str>) -> Option<u64> {
        let token = caller?;
        self.live_terminals().get(token).map(|&(session, _)| session)
    }

    fn session_ids(&self) -> Vec<u64> {
        self.sessions.iter().map(|e| e.id).collect()
    }

    fn run_control(&mut self, request: &Request, window: &mut Window, cx: &mut Context<Self>) -> Reply {
        match &request.op {
            Op::NewSession { dir, shell, agent } => {
                self.cli_new_session(dir.as_deref(), shell.as_deref(), agent.as_deref(), window, cx)
            }
            Op::Send { session, text, enter } => self.cli_send(*session, text, *enter, cx),
            Op::Notify { message, title } => {
                let caller = self.caller_session(request.caller.as_deref());
                self.cli_notify(message, title.as_deref(), caller, cx);
                Reply::ok(None)
            }
            Op::Badge {
                session,
                text,
                color,
                pid,
            } => {
                let target = match session {
                    Some(r) => control::resolve(*r, &self.session_ids()),
                    None => self.caller_session(request.caller.as_deref()),
                };
                let Some(target) = target else {
                    return Reply::err(match session {
                        Some(_) => "esa sesión no existe (kuntur-hook list)".to_string(),
                        None => {
                            "no se sabe qué pestaña: llama desde una terminal de Kuntur o usa --session".to_string()
                        }
                    });
                };
                self.cli_badge(target, text.as_deref(), color.as_deref(), *pid, cx)
            }
            Op::List => Reply::ok(Some(control::list_json(&self.cli_sessions(cx)))),
        }
    }

    fn cli_new_session(
        &mut self,
        dir: Option<&str>,
        shell: Option<&str>,
        agent: Option<&str>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Reply {
        let shell = match shell {
            None => None,
            Some(_) if self.shells.is_empty() => {
                return Reply::err("Kuntur todavía está buscando los shells instalados: prueba en unos segundos");
            }
            Some(q) => {
                let Some(i) = control::match_shell(q, &self.shells) else {
                    let known: Vec<&str> = self.shells.iter().map(|s| s.label.as_str()).collect();
                    return Reply::err(format!("shell desconocido: {q} (instalados: {})", known.join(", ")));
                };
                self.shells.get(i).map(|s| s.command.clone())
            }
        };
        let agent = match agent {
            None => None,
            Some(id) => match self.catalog.get(id) {
                Some(def) => Some(def.clone()),
                None => return Reply::err(format!("agente desconocido: {id}")),
            },
        };
        let dir = match dir {
            None => None,
            Some(d) if Path::new(d).is_dir() => Some(PathBuf::from(d)),
            Some(d) => return Reply::err(format!("la carpeta no existe: {d}")),
        };
        let previous = std::mem::replace(&mut self.exact.next_session_dir, dir);
        self.new_session_with(shell.clone(), window, cx);
        self.exact.next_session_dir = previous;
        let Some(sid) = self.sessions.active_id() else {
            return Reply::err("no se pudo abrir la sesión");
        };
        if let Some(def) = agent {
            let line = self.agent_launch_line(sid, &def, ShellFlavor::from_program(shell.as_deref()), cx);
            if let Some(view) = self.terminal(sid, false) {
                view.read(cx).send_line(line, AGENT_DELAY);
            }
            self.busy.insert((sid, false));
        }
        let number = self.sessions.iter().position(|e| e.id == sid).map_or(0, |i| i + 1);
        Reply::ok(Some(serde_json::json!({ "id": sid, "number": number })))
    }

    fn cli_send(&mut self, session: SessionRef, text: &str, enter: bool, cx: &mut Context<Self>) -> Reply {
        let Some(sid) = control::resolve(session, &self.session_ids()) else {
            return Reply::err("esa sesión no existe (kuntur-hook list)");
        };
        let text = clean_send_text(text);
        if text.is_empty() && !enter {
            return Reply::err("el texto quedó vacío");
        }
        let Some(view) = self.terminal(sid, false) else {
            return Reply::err("esa sesión no tiene terminal");
        };
        view.read(cx).send_cli_text(&text, enter);
        Reply::ok(None)
    }

    fn cli_notify(&mut self, message: &str, title: Option<&str>, caller: Option<u64>, cx: &mut Context<Self>) {
        let (title, body) = match title {
            Some(title) => (title.to_string(), Some(message.to_string())),
            None => (t(T::CliNotice).to_string(), Some(message.to_string())),
        };
        let mut buttons = Vec::new();
        if let Some(session) = caller {
            buttons.push(ToastButton {
                label: t(T::ToastGoToTab).to_string(),
                action: ToastAction::GoTo { session, docked: false },
                primary: true,
            });
        }
        buttons.push(ToastButton {
            label: t(T::ToastDismiss).to_string(),
            action: ToastAction::Dismiss,
            primary: buttons.is_empty(),
        });
        let toast = Toast {
            icon: ToastIcon::Bell,
            title,
            body,
            mono: false,
            buttons,
            // Prueba de humo: que siga en pantalla para la captura.
            sticky: std::env::var_os("KUNTUR_SMOKE_CLI").is_some(),
        };
        self.show_toast(toast, cx);
    }

    fn cli_badge(
        &mut self,
        session: u64,
        text: Option<&str>,
        color: Option<&str>,
        pid: Option<u32>,
        cx: &mut Context<Self>,
    ) -> Reply {
        let Some(text) = text.map(str::trim) else {
            self.cli.badges.remove(&session);
            cx.notify();
            return Reply::ok(None);
        };
        #[cfg(windows)]
        let watch = match pid {
            None => None,
            Some(p) => match control::ProcessWatch::open(p) {
                Some(w) => Some(w),
                None => return Reply::err(format!("el proceso {p} no existe")),
            },
        };
        #[cfg(not(windows))]
        let _ = pid;
        let color = color.and_then(parse_color).unwrap_or(DEFAULT_BADGE);
        self.cli.badges.insert(
            session,
            CliBadge {
                text: text.to_string(),
                color,
                #[cfg(windows)]
                watch,
            },
        );
        cx.notify();
        Reply::ok(None)
    }

    /// Sesiones para `kuntur list`.
    fn cli_sessions(&self, cx: &App) -> Vec<SessionInfo> {
        let active = self.sessions.active_id();
        self.sessions
            .iter()
            .map(|e| SessionInfo {
                id: e.id,
                name: e.name.clone(),
                cwd: e.value.view.read(cx).cwd().map(|p| p.display().to_string()),
                shell: crate::sessions::shell_label(e.value.shell.as_deref()),
                agent: self
                    .running
                    .iter()
                    .find(|(s, docked, _)| *s == e.id && !docked)
                    .map(|(_, _, a)| a.agent.clone()),
                active: active == Some(e.id),
                remote: e.value.remote.is_some(),
                badge: self.cli.badges.get(&e.id).map(|b| b.text.clone()),
            })
            .collect()
    }

    /// En cada lectura del monitor: se van las insignias de pestañas cerradas y las de procesos
    /// (`--pid`) que terminaron.
    pub(super) fn prune_cli_badges(&mut self, cx: &mut Context<Self>) {
        if self.cli.badges.is_empty() {
            return;
        }
        let ids: HashSet<u64> = self.sessions.iter().map(|e| e.id).collect();
        let before = self.cli.badges.len();
        self.cli.badges.retain(|id, b| {
            #[cfg(windows)]
            let alive = b.watch.as_ref().is_none_or(control::ProcessWatch::alive);
            #[cfg(not(windows))]
            let alive = {
                let _ = b;
                true
            };
            ids.contains(id) && alive
        });
        if self.cli.badges.len() != before {
            cx.notify();
        }
    }

    /// Insignia de la CLI en la pestaña (texto corto sobre su color).
    pub(super) fn cli_badge_chip(&self, session: u64) -> Option<Div> {
        let badge = self.cli.badges.get(&session)?;
        let fg = if control::badge_text_dark(badge.color) {
            rgb(0x001f_1f1f)
        } else {
            rgb(0x00ff_ffff)
        };
        Some(
            div()
                .flex_shrink_0()
                .h(px(16.))
                .px(px(6.))
                .rounded(px(8.))
                .flex()
                .items_center()
                .bg(rgb(badge.color))
                .text_color(fg)
                .text_size(px(10.5))
                .font_weight(FontWeight::SEMIBOLD)
                .line_height(px(16.))
                .whitespace_nowrap()
                .child(badge.text.clone()),
        )
    }
}

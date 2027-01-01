//! Mejora 7 (2026-12) · Restaurar los agentes al reabrir Kuntur. Mientras un agente (Claude Code,
//! Codex u `OpenCode`) corre en una sesión, se recuerda en `config.toml` (`agente_abierto`: el
//! agente, el id del chat que dan los hooks y su carpeta). Al volver a abrir Kuntur NO se relanza
//! solo: la bienvenida de esa sesión muestra "Reanudar Claude Code · chat de hace 2 h" (clic =
//! `claude --resume <id>` en su carpeta) y, si hay varios, "Reanudar N agentes". Se apaga en
//! Configuración (`ofrecer_reanudar = false`). La oferta se olvida al reanudar, al descartarla o
//! cuando se va la bienvenida (el usuario empezó a hacer otra cosa en esa sesión).
//!
//! Ligero: no agrega sondeos; se actualiza en la lectura del monitor que ya existe y solo vuelve a
//! guardar la configuración cuando algo cambia (o cada [`crate::agent_resume::SAVE_EVERY`]).

use kuntur_config::AgentResumeConfig;
use kuntur_hook::{EventKind, HookEvent};

use super::*;
use crate::agent_resume::{ResumeOffer, age_label, resumable, resume_args, resume_line};
use crate::i18n::{T, t};

/// Chat y carpeta que informaron los hooks de una terminal.
#[derive(Clone, Debug, Default)]
struct ChatSeen {
    agent: String,
    chat: Option<String>,
    cwd: Option<String>,
}

/// Estado de la mejora 7 dentro del `Workspace`.
#[derive(Default)]
pub(super) struct ResumeState {
    /// Ofertas de la sesión anterior (se ven en la bienvenida).
    pending: HashMap<u64, ResumeOffer>,
    /// Agente que corre ahora en cada sesión.
    live: HashMap<u64, ResumeOffer>,
    /// Terminal (`KUNTUR_SESSION`) → chat y carpeta de su agente, según los hooks.
    chats: HashMap<String, ChatSeen>,
    /// Lo último que se guardó en `config.toml`.
    saved: HashMap<u64, ResumeOffer>,
}

impl Workspace {
    /// Al restaurar una sesión guardada: su agente abierto pasa a ser una oferta.
    pub(super) fn restore_resume(&mut self, id: u64, saved: &SessionConfig) {
        if !self.settings.resume_agents || saved.is_remote() {
            return;
        }
        if let Some(offer) = saved.agent.as_ref().and_then(ResumeOffer::from_config) {
            self.resume.saved.insert(id, offer.clone());
            self.resume.pending.insert(id, offer);
        }
    }

    /// Lo que se guarda de la sesión en `config.toml`.
    pub(super) fn resume_saved(&self, id: u64) -> Option<AgentResumeConfig> {
        if !self.settings.resume_agents {
            return None;
        }
        self.resume
            .live
            .get(&id)
            .or_else(|| self.resume.pending.get(&id))
            .map(ResumeOffer::to_config)
    }

    /// Evento de un hook: anota el id del chat y la carpeta del agente de esa terminal.
    pub(super) fn note_resume_event(&mut self, ev: &HookEvent) {
        if ev.kind == EventKind::SessionEnd {
            self.resume.chats.remove(&ev.pane);
            return;
        }
        if ev.chat.is_none() && ev.cwd.is_none() {
            return;
        }
        let agent = ev.agent.clone().unwrap_or_else(|| "claude".into());
        let seen = self.resume.chats.entry(ev.pane.clone()).or_default();
        if seen.agent != agent {
            *seen = ChatSeen {
                agent,
                ..ChatSeen::default()
            };
        }
        if let Some(chat) = &ev.chat {
            seen.chat = Some(chat.clone());
        }
        if let Some(cwd) = &ev.cwd {
            seen.cwd = Some(cwd.clone());
        }
    }

    /// En cada lectura del monitor: qué agente corre en cada sesión, y guardar si cambió.
    pub(super) fn sync_resume(&mut self, cx: &mut Context<Self>) {
        if !self.settings.resume_agents {
            let had = !self.resume.pending.is_empty() || !self.resume.saved.is_empty();
            self.resume = ResumeState::default();
            if had {
                self.persist();
            }
            return;
        }
        let now = now_secs();
        // Se fue la bienvenida (el usuario hizo otra cosa en esa sesión): ya no se ofrece.
        let before = self.resume.pending.len();
        let open: Vec<u64> = self.resume.pending.keys().copied().collect();
        for id in open {
            if !self.welcome_visible(id) {
                self.resume.pending.remove(&id);
            }
        }
        if self.resume.pending.len() != before {
            cx.notify();
        }
        let mut live = HashMap::new();
        let mut tokens = HashSet::new();
        for e in self.sessions.iter() {
            for docked in [false, true] {
                if let Some(token) = self.token_of(e.id, docked) {
                    tokens.insert(token.clone());
                }
            }
            if e.value.remote.is_some() {
                continue;
            }
            // La principal antes que la acoplada.
            let Some((docked, agent)) = self
                .running
                .iter()
                .filter(|(sid, _, r)| *sid == e.id && resumable(&r.agent))
                .min_by_key(|(_, docked, _)| *docked)
                .map(|(_, docked, r)| (*docked, r.agent.clone()))
            else {
                continue;
            };
            let seen = self
                .token_of(e.id, docked)
                .and_then(|t| self.resume.chats.get(t))
                .filter(|c| c.agent == agent);
            let dir = seen.and_then(|c| c.cwd.clone()).or_else(|| {
                self.terminal(e.id, docked)
                    .and_then(|v| v.read(cx).cwd())
                    .map(|p| p.to_string_lossy().into_owned())
            });
            let offer = ResumeOffer {
                chat: seen
                    .and_then(|c| c.chat.clone())
                    .filter(|c| crate::agent_resume::valid_chat_id(c)),
                agent,
                dir,
                seen_at: now,
            };
            live.insert(e.id, offer);
        }
        self.resume.chats.retain(|t, _| tokens.contains(t));
        for id in live.keys() {
            // Abrió otro agente en esa sesión: la oferta vieja ya no corresponde.
            self.resume.pending.remove(id);
        }
        self.resume.live = live;
        let current: HashMap<u64, ResumeOffer> = self
            .resume
            .pending
            .iter()
            .chain(self.resume.live.iter())
            .map(|(id, o)| (*id, o.clone()))
            .collect();
        let changed = current.len() != self.resume.saved.len()
            || current
                .iter()
                .any(|(id, o)| self.resume.saved.get(id).is_none_or(|s| o.differs_from(s)));
        if changed {
            self.resume.saved = current;
            self.persist();
        }
    }

    /// Clic en "Reanudar": el agente con su chat en la terminal principal de la sesión, en su
    /// carpeta.
    fn resume_agent(&mut self, id: u64, window: &mut Window, cx: &mut Context<Self>) {
        let Some(offer) = self.resume.pending.remove(&id) else {
            return;
        };
        self.dismiss_welcome(id, cx);
        if let Some(chat) = offer.chat.as_deref().filter(|_| offer.agent == "claude") {
            self.note_resumed_chat(id, chat, cx);
        }
        // Mientras no se sabe qué hay instalado (primeros segundos), se intenta igual.
        let installed = self.installed.is_empty() || self.installed.contains(&offer.agent);
        let Some(mut def) = self.catalog.get(&offer.agent).cloned().filter(|_| installed) else {
            let name = self.agent_name(&offer.agent);
            self.show_notice(format!("{name} {}", t(T::ResumeNotInstalled)), cx);
            return;
        };
        let Some(args) = resume_args(&offer.agent, offer.chat.as_deref()) else {
            return;
        };
        def.args.extend(args);
        let shell = ShellFlavor::from_program(self.sessions.get(id).and_then(|e| e.value.shell.as_deref()));
        let launch = self.agent_launch_line(id, &def, shell, cx);
        // La carpeta solo si todavía existe (si no, se abre donde esté la sesión).
        let dir = offer.dir.as_deref().filter(|d| std::path::Path::new(d).is_dir());
        let line = resume_line(dir, &launch, shell);
        if let Some(view) = self.terminal(id, false) {
            view.read(cx).send_line(line, Duration::ZERO);
        }
        self.busy.insert((id, false));
        self.sessions.activate(id);
        self.focus_active(window, cx);
        cx.notify();
    }

    /// "Reanudar N agentes": todas las ofertas, cada una en su sesión.
    fn resume_all(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let active = self.sessions.active_id();
        let ids: Vec<u64> = self
            .sessions
            .iter()
            .map(|e| e.id)
            .filter(|id| self.resume.pending.contains_key(id))
            .collect();
        for id in ids {
            self.resume_agent(id, window, cx);
        }
        if let Some(active) = active {
            self.sessions.activate(active);
            self.focus_active(window, cx);
        }
    }

    /// "×": no reanudar (se olvida la oferta de esa sesión).
    fn discard_resume(&mut self, id: u64, cx: &mut Context<Self>) {
        if self.resume.pending.remove(&id).is_some() {
            cx.notify();
        }
    }

    /// Prueba de humo: ofertas SINTÉTICAS en las primeras sesiones (Claude Code con chat de hace 2 h,
    /// Codex de ayer) y la bienvenida abierta en todas. Nunca usa datos reales y no guarda nada.
    pub(super) fn smoke_resume(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if std::env::var_os("KUNTUR_SMOKE_RESUME").is_none() {
            return;
        }
        self.config_path = None;
        self.record_folders = false;
        let now = now_secs();
        let dir = std::env::var("KUNTUR_SMOKE_RESUME")
            .ok()
            .filter(|d| !d.trim().is_empty());
        let offers = [
            ResumeOffer {
                agent: "claude".into(),
                chat: Some("0b5c9a3e-0000-4000-8000-00000000demo".into()),
                dir: dir.clone(),
                seen_at: now.saturating_sub(2 * 3_600),
            },
            ResumeOffer {
                agent: "codex".into(),
                chat: None,
                dir,
                seen_at: now.saturating_sub(26 * 3_600),
            },
        ];
        let ids: Vec<u64> = self.sessions.iter().map(|e| e.id).collect();
        for (id, offer) in ids.iter().zip(offers) {
            self.resume.pending.insert(*id, offer);
        }
        for id in ids {
            self.open_welcome(id, window, cx);
        }
    }

    // ── Dibujo ──────────────────────────────────────────────────────────────

    /// Lo que va en la bienvenida de la sesión `id`: la fila "Reanudar …" de su agente y, si hay
    /// ofertas en otras sesiones, "Reanudar N agentes".
    pub(super) fn render_resume_offers(&self, id: u64, cx: &mut Context<Self>) -> Option<AnyElement> {
        if !self.settings.resume_agents || self.resume.pending.is_empty() {
            return None;
        }
        let c = &self.colors;
        let total = self.resume.pending.len();
        let own = self.resume.pending.get(&id);
        let mut card = v_flex()
            .id(("resume-offers", id))
            .w_full()
            .max_w(px(620.))
            .gap(px(6.))
            .p(px(10.))
            .rounded(px(12.))
            .bg(c.surface_2)
            .border_1()
            .border_color(c.accent.opacity(0.45));
        if total > 1 {
            let others = total - usize::from(own.is_some());
            card = card.child(self.resume_all_row(total, others, cx));
        }
        if let Some(offer) = own {
            card = card.child(self.resume_row(id, offer, cx));
        }
        Some(card.into_any_element())
    }

    fn resume_all_row(&self, total: usize, others: usize, cx: &mut Context<Self>) -> Div {
        let c = &self.colors;
        let accent = c.accent;
        h_flex()
            .px(px(6.))
            .gap(px(10.))
            .items_center()
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .text_size(px(12.))
                    .text_color(c.muted)
                    .whitespace_nowrap()
                    .overflow_hidden()
                    .text_ellipsis()
                    .child(if others == total {
                        format!("{total} {}", t(T::ResumeWereOpen))
                    } else {
                        format!("{total} {} · {others} {}", t(T::ResumeWereOpen), t(T::ResumeInOthers))
                    }),
            )
            .child(
                div()
                    .id("resume-all")
                    .flex_shrink_0()
                    .h(px(26.))
                    .px(px(12.))
                    .flex()
                    .items_center()
                    .rounded(px(6.))
                    .bg(accent.opacity(0.85))
                    .hover(move |s| s.bg(accent))
                    .text_color(c.on_accent)
                    .font_weight(FontWeight::MEDIUM)
                    .cursor_pointer()
                    .child(format!("{} {total} {}", t(T::ResumeAllPrefix), t(T::ResumeAllAgents)))
                    .on_click(cx.listener(|this, _, window, cx| this.resume_all(window, cx))),
            )
    }

    fn resume_row(&self, id: u64, offer: &ResumeOffer, cx: &mut Context<Self>) -> Stateful<Div> {
        let c = &self.colors;
        let (hover, accent) = (c.hover, c.accent);
        let name = self.agent_name(&offer.agent);
        let age = age_label(now_secs(), offer.seen_at, crate::i18n::current());
        let mut detail = if offer.chat.is_some() {
            format!("{} {age}", t(T::ResumeChatFrom))
        } else {
            format!("{} · {age}", t(T::ResumeLastChat))
        };
        if let Some(dir) = &offer.dir {
            let shown = kuntur_files::display_path(std::path::Path::new(dir), self.home.as_deref());
            detail = format!("{detail} · {shown}");
        }
        let tip: SharedString = match &offer.chat {
            Some(chat) => format!("{} · {chat}", t(T::ResumeTip)).into(),
            None => t(T::ResumeTip).into(),
        };
        h_flex()
            .id(("resume-row", id))
            .h(px(46.))
            .gap(px(10.))
            .px(px(8.))
            .items_center()
            .rounded(px(8.))
            .cursor_pointer()
            .hover(move |s| s.bg(hover))
            .tooltip(move |window, cx| Tooltip::new(tip.clone()).build(window, cx))
            .on_click(cx.listener(move |this, _, window, cx| this.resume_agent(id, window, cx)))
            .child(self.agent_badge(&offer.agent, 26., 7.))
            .child(
                v_flex()
                    .flex_1()
                    .min_w_0()
                    .child(
                        div()
                            .font_weight(FontWeight::MEDIUM)
                            .whitespace_nowrap()
                            .overflow_hidden()
                            .text_ellipsis()
                            .child(format!("{} {name}", t(T::ResumeAction))),
                    )
                    .child(
                        div()
                            .text_size(px(12.))
                            .text_color(c.muted)
                            .whitespace_nowrap()
                            .overflow_hidden()
                            .text_ellipsis()
                            .child(detail),
                    ),
            )
            .child(
                div()
                    .flex_shrink_0()
                    .h(px(24.))
                    .px(px(10.))
                    .flex()
                    .items_center()
                    .rounded(px(6.))
                    .border_1()
                    .border_color(accent.opacity(0.6))
                    .text_size(px(12.))
                    .text_color(accent)
                    .child(t(T::ResumeAction)),
            )
            .child(
                div()
                    .id(("resume-discard", id))
                    .flex_shrink_0()
                    .p(px(4.))
                    .rounded(px(5.))
                    .text_color(c.muted)
                    .hover(move |s| s.bg(hover))
                    .tooltip(|window, cx| Tooltip::new(t(T::ResumeDiscard)).build(window, cx))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        cx.stop_propagation();
                        this.discard_resume(id, cx);
                    }))
                    .child(Icon::new(IconName::Close).size(px(12.))),
            )
    }
}

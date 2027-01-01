//! Guardarraíl de comandos peligrosos (Fase 2, 2026-12): el gancho `PreToolUse` de Claude Code
//! (`kuntur-hook`) analiza el comando de Bash/PowerShell (`kuntur_hook::guard`) y, si es peligroso,
//! le pregunta a Kuntur y espera. Aquí: el pedido en la fila del agente y en un aviso abajo a la
//! derecha ("Permitir una vez" / "Denegar", con el motivo), la respuesta por el pipe del gancho y el
//! registro para la Auditoría (`kuntur_audit::guard_log`). También anota en ese registro cuando un
//! agente lee un archivo con secretos (`.env`, `id_rsa`, `*.pem`).
//!
//! Ajuste "Guardarraíl de comandos peligrosos" (`guardarrail`): preguntar (por defecto), bloquear o
//! desactivado. **No bloquea si Kuntur no está**: el gancho no recibe respuesta y deja decidir al
//! agente; lo mismo si nadie responde en `kuntur_hook::ask::WAIT_SECS` (el pedido se va solo).

use std::collections::VecDeque;

use kuntur_audit::guard_log::{self, Decision, GuardEntry};
use kuntur_config::GuardMode;
use kuntur_hook::{EventKind, GuardAsk, GuardReply, HookEvent};

use super::*;
use crate::i18n::{T, t};

/// Pedidos a la vez como máximo (más allá, se responde "sin objeción" y decide el agente).
const MAX_PENDING: usize = 8;
/// Entradas del registro que se guardan en memoria (para la Auditoría de esta sesión).
const MAX_RECENT: usize = 100;

/// Un pedido del guardarraíl que espera la decisión del usuario.
struct Pending {
    id: u64,
    /// Terminal del agente (`KUNTUR_SESSION`).
    token: String,
    /// Subagente que lo pidió (`None` = el agente principal).
    agent_id: Option<String>,
    ask: GuardAsk,
    chat: Option<String>,
    tool_use: Option<String>,
}

#[derive(Default)]
pub(super) struct GuardState {
    pending: Vec<Pending>,
    next_id: u64,
    /// Últimas entradas del registro (la Auditoría las une a los historiales).
    recent: VecDeque<GuardEntry>,
}

impl GuardState {
    /// Entradas del registro de esta sesión de Kuntur.
    pub(super) fn recent(&self) -> Vec<GuardEntry> {
        self.recent.iter().cloned().collect()
    }
}

fn wait_secs() -> u64 {
    kuntur_hook::ask::WAIT_SECS
}

/// Primera línea del comando, para mostrarla en una fila.
fn first_line(command: &str) -> String {
    let mut lines = command.lines().map(str::trim).filter(|l| !l.is_empty());
    let first = lines.next().unwrap_or_default().to_string();
    if lines.next().is_some() {
        format!("{first} …")
    } else {
        first
    }
}

/// ¿Este evento muestra que el agente (o subagente) del pedido siguió adelante? Entonces el gancho ya
/// no espera (se rindió o lo cortó Claude Code).
fn moves_on(ev: &HookEvent, p: &Pending) -> bool {
    ev.pane == p.token
        && ev.agent_id == p.agent_id
        && ev.guard.is_none()
        && matches!(
            ev.kind,
            EventKind::PreTool | EventKind::PostTool | EventKind::Stop | EventKind::Prompt | EventKind::SessionEnd
        )
}

/// Ruta del registro: junto a `config.toml` (sin configuración, como en las pruebas de humo, nada se
/// escribe).
fn log_path(config: Option<&PathBuf>) -> Option<PathBuf> {
    config?.parent().map(|d| d.join(guard_log::FILE_NAME))
}

impl Workspace {
    // ── Eventos ─────────────────────────────────────────────────────────────

    /// Cada evento de los ganchos pasa por aquí (desde `apply_hook_events`).
    pub(super) fn note_guard_event(&mut self, ev: &HookEvent, cx: &mut Context<Self>) {
        // Lectura de un archivo con secretos: aviso en la Auditoría.
        if ev.kind == EventKind::PreTool
            && ev.tool.as_deref() == Some("Read")
            && let Some(file) = ev
                .detail
                .as_deref()
                .filter(|f| kuntur_audit::redact::is_sensitive_file(f))
        {
            self.log_guard(GuardEntry {
                ts: now_secs_i64(),
                decision: Decision::SensitiveRead,
                tool: "Read".into(),
                command: format!("Read {file}"),
                reason: kuntur_audit::model::sensitive_read_alert(file),
                chat: ev.chat.clone(),
                cwd: None,
                key: ev.tool_use.clone(),
            });
        }
        let Some(ask) = ev.guard.clone() else {
            // El agente siguió: el pedido viejo de esa terminal ya no espera respuesta.
            let before = self.guard.pending.len();
            let gone: Vec<Pending> = self.guard.pending.extract_if(.., |p| moves_on(ev, p)).collect();
            for p in gone {
                self.log_decision(&p, Decision::Expired);
            }
            if self.guard.pending.len() != before {
                cx.notify();
            }
            return;
        };
        let mode = self.settings.guard;
        if mode == GuardMode::Off || self.guard.pending.len() >= MAX_PENDING {
            Self::send_guard_reply(&ask.reply, GuardReply::Pass, cx);
            return;
        }
        self.guard.next_id += 1;
        let p = Pending {
            id: self.guard.next_id,
            token: ev.pane.clone(),
            agent_id: ev.agent_id.clone(),
            ask,
            chat: ev.chat.clone(),
            tool_use: ev.tool_use.clone(),
        };
        if mode == GuardMode::Block {
            Self::send_guard_reply(&p.ask.reply, GuardReply::Deny, cx);
            self.log_decision(&p, Decision::Blocked);
            self.show_notice(format!("{}: {}", t(T::GuardBlockedNotice), p.ask.reason), cx);
            return;
        }
        let id = p.id;
        self.guard.pending.push(p);
        // Sin respuesta, el gancho se rinde a los `WAIT_SECS`: el pedido se va solo.
        cx.spawn(async move |this, cx| {
            cx.background_executor()
                .timer(Duration::from_secs(wait_secs() + 1))
                .await;
            let _ = this.update(cx, |w, cx| {
                if let Some(pos) = w.guard.pending.iter().position(|p| p.id == id) {
                    let p = w.guard.pending.remove(pos);
                    w.log_decision(&p, Decision::Expired);
                    cx.notify();
                }
            });
        })
        .detach();
        cx.notify();
    }

    /// Escribe la respuesta en el pipe del gancho (fuera del hilo de la UI: puede reintentar ~1 s).
    fn send_guard_reply(reply: &str, answer: GuardReply, cx: &mut Context<Self>) {
        let reply = reply.to_string();
        cx.background_executor()
            .spawn(async move {
                // Si el gancho ya se rindió, el pipe no existe: no pasa nada.
                let _ = kuntur_hook::send(&reply, answer.encode());
            })
            .detach();
    }

    /// Clic en "Permitir una vez" o "Denegar".
    pub(super) fn answer_guard(&mut self, id: u64, answer: GuardReply, cx: &mut Context<Self>) {
        let Some(pos) = self.guard.pending.iter().position(|p| p.id == id) else {
            return;
        };
        let p = self.guard.pending.remove(pos);
        Self::send_guard_reply(&p.ask.reply, answer, cx);
        let (decision, notice) = match answer {
            GuardReply::Deny => (Decision::Denied, T::GuardDeniedNotice),
            _ => (Decision::Allowed, T::GuardAllowedNotice),
        };
        self.log_decision(&p, decision);
        self.show_notice(t(notice), cx);
        cx.notify();
    }

    /// Pedidos que esperan respuesta: `(id, terminal, motivo, comando)` (Fase 3: el celular).
    pub(super) fn guard_pending(&self) -> Vec<(u64, String, String, String)> {
        self.guard
            .pending
            .iter()
            .map(|p| (p.id, p.token.clone(), p.ask.reason.clone(), p.ask.command.clone()))
            .collect()
    }

    fn log_decision(&mut self, p: &Pending, decision: Decision) {
        self.log_guard(GuardEntry {
            ts: now_secs_i64(),
            decision,
            tool: p.ask.tool.clone(),
            command: kuntur_audit::redact::redact_text(&p.ask.command).into_owned(),
            reason: p.ask.reason.clone(),
            chat: p.chat.clone(),
            cwd: p.ask.cwd.clone(),
            key: p.tool_use.clone(),
        });
    }

    /// Guarda la entrada en memoria y la agrega al archivo (en segundo plano).
    fn log_guard(&mut self, entry: GuardEntry) {
        if self.guard.recent.len() >= MAX_RECENT {
            self.guard.recent.pop_front();
        }
        self.guard.recent.push_back(entry.clone());
        if let Some(path) = log_path(self.config_path.as_ref()) {
            std::thread::spawn(move || {
                let _ = guard_log::append(&path, &entry);
            });
        }
    }

    /// Registro del guardarraíl para la Auditoría: el archivo si hay configuración; si no (pruebas de
    /// humo), lo de esta sesión.
    pub(super) fn guard_log_source(&self) -> (Option<PathBuf>, Vec<GuardEntry>) {
        match log_path(self.config_path.as_ref()) {
            Some(path) => (Some(path), Vec::new()),
            None => (None, self.guard.recent()),
        }
    }

    /// Terminal (sesión, ¿acoplada?) de un identificador `KUNTUR_SESSION`.
    fn guard_place(&self, token: &str) -> Option<(u64, bool)> {
        self.sessions.iter().find_map(|e| {
            [false, true]
                .into_iter()
                .find(|&d| self.token_of(e.id, d).is_some_and(|t| t == token))
                .map(|d| (e.id, d))
        })
    }

    // ── Dibujo ──────────────────────────────────────────────────────────────

    fn guard_button(&self, id: SharedString, label: &'static str, primary: bool) -> Stateful<Div> {
        let c = &self.colors;
        let hover = c.hover;
        let error = c.error;
        div()
            .id(id)
            .flex_shrink_0()
            .h(px(24.))
            .px(px(10.))
            .rounded(px(6.))
            .flex()
            .items_center()
            .text_size(px(12.))
            .cursor_pointer()
            .map(|this| {
                if primary {
                    this.bg(error.opacity(0.9))
                        .text_color(c.on_accent)
                        .font_weight(FontWeight::MEDIUM)
                        .hover(move |s| s.bg(error))
                } else {
                    this.bg(c.hover.opacity(0.7))
                        .text_color(c.text)
                        .hover(move |s| s.bg(hover))
                }
            })
            .child(label)
    }

    fn guard_buttons(&self, id: u64, tag: &str, cx: &mut Context<Self>) -> impl IntoElement {
        h_flex()
            .gap(px(6.))
            .child(
                self.guard_button(format!("guard-deny-{tag}-{id}").into(), t(T::GuardDeny), true)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        cx.stop_propagation();
                        this.answer_guard(id, GuardReply::Deny, cx);
                    })),
            )
            .child(
                self.guard_button(format!("guard-allow-{tag}-{id}").into(), t(T::GuardAllowOnce), false)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        cx.stop_propagation();
                        this.answer_guard(id, GuardReply::Allow, cx);
                    })),
            )
    }

    /// Bajo la fila de un agente: su pedido pendiente (comando, motivo y botones).
    pub(super) fn render_guard_bar(&self, r: &AgentRow, cx: &mut Context<Self>) -> Option<AnyElement> {
        let token = self.token_of(r.session_id, r.docked)?;
        let p = self.guard.pending.iter().find(|p| &p.token == token)?;
        let c = &self.colors;
        let tip: SharedString = format!("{}\n{}", p.ask.command, p.ask.reason).into();
        Some(
            v_flex()
                .id(SharedString::from(format!("guard-row-{}", p.id)))
                .mx(px(8.))
                .mb(px(6.))
                .p(px(8.))
                .gap(px(5.))
                .rounded(px(6.))
                .bg(c.error.opacity(0.08))
                .border_1()
                .border_color(c.error.opacity(0.35))
                .tooltip(move |window, cx| Tooltip::new(tip.clone()).build(window, cx))
                .child(
                    h_flex()
                        .gap(px(5.))
                        .items_center()
                        .text_size(px(11.))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(c.error)
                        .child(Icon::new(IconName::CircleAlert).size(px(12.)))
                        .child(t(T::GuardTitle)),
                )
                .child(
                    div()
                        .text_size(px(11.))
                        .font_family(self.mono_font.clone())
                        .text_color(c.text)
                        .whitespace_nowrap()
                        .overflow_hidden()
                        .text_ellipsis()
                        .child(format!("$ {}", first_line(&p.ask.command))),
                )
                .child(
                    div()
                        .text_size(px(11.))
                        .text_color(c.muted)
                        .whitespace_nowrap()
                        .overflow_hidden()
                        .text_ellipsis()
                        .child(p.ask.reason.clone()),
                )
                .child(self.guard_buttons(p.id, "row", cx))
                .into_any_element(),
        )
    }

    /// Aviso abajo a la derecha con el pedido más viejo (se ve aunque el panel de agentes esté
    /// cerrado).
    pub(super) fn render_guard_overlay(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let p = self.guard.pending.first()?;
        let c = &self.colors;
        let place = self.guard_place(&p.token).and_then(|(sid, docked)| {
            let name = self.sessions.get(sid)?.name.clone();
            Some(crate::agents_panel::place(&name, docked))
        });
        let title = match place {
            Some(place) => format!("{} · Claude Code · {place}", t(T::GuardTitle)),
            None => format!("{} · Claude Code", t(T::GuardTitle)),
        };
        let more = self.guard.pending.len() - 1;
        // Sin temporizador que redibuje: el plazo completo (el pedido se va solo al vencer).
        let note = t(T::GuardWaitNote).replace("{s}", &wait_secs().to_string());
        let command: Vec<AnyElement> = p
            .ask
            .command
            .lines()
            .take(4)
            .map(|l| {
                div()
                    .whitespace_nowrap()
                    .overflow_hidden()
                    .text_ellipsis()
                    .child(l.to_string())
                    .into_any_element()
            })
            .collect();
        let card = v_flex()
            .id("guard-card")
            .w(px(460.))
            .max_w(relative(0.9))
            .p(px(14.))
            .gap(px(8.))
            .rounded(px(10.))
            .bg(c.popover)
            .border_1()
            .border_color(c.error.opacity(0.55))
            .shadow(crate::motion::popover_shadow(c.light))
            .occlude()
            .child(
                h_flex()
                    .gap(px(7.))
                    .items_center()
                    .text_size(px(13.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(c.error)
                    .child(Icon::new(IconName::CircleAlert).size(px(15.)))
                    .child(
                        div()
                            .min_w_0()
                            .overflow_hidden()
                            .text_ellipsis()
                            .whitespace_nowrap()
                            .child(title),
                    ),
            )
            .child(
                v_flex()
                    .px(px(10.))
                    .py(px(7.))
                    .rounded(px(6.))
                    .bg(c.terminal)
                    .border_1()
                    .border_color(c.border)
                    .font_family(self.mono_font.clone())
                    .text_size(px(12.))
                    .text_color(c.text)
                    .children(command),
            )
            .child(div().text_size(px(12.)).text_color(c.text).child(p.ask.reason.clone()))
            .child(
                h_flex()
                    .gap(px(10.))
                    .items_center()
                    .child(self.guard_buttons(p.id, "card", cx))
                    .when(more > 0, |this| {
                        this.child(
                            div()
                                .text_size(px(11.))
                                .text_color(c.muted)
                                .child(format!("+{more} {}", t(T::GuardMore))),
                        )
                    }),
            )
            .child(div().text_size(px(11.)).text_color(c.muted).child(note));
        Some(
            deferred(
                div()
                    .absolute()
                    .right(px(14.))
                    .bottom(px(STATUS_LINE + 10.))
                    .child(crate::motion::appear(card, "guard-appear")),
            )
            .with_priority(3)
            .into_any_element(),
        )
    }
}

#[cfg(test)]
mod tests {
    // Sin `super::*`: GPUI exporta su propio `test`, que taparía el de Rust.
    use super::{Pending, first_line, moves_on};
    use kuntur_hook::{EventKind, GuardAsk, HookEvent};

    fn pending(agent_id: Option<&str>) -> Pending {
        Pending {
            id: 1,
            token: "k1".into(),
            agent_id: agent_id.map(Into::into),
            ask: GuardAsk::default(),
            chat: None,
            tool_use: None,
        }
    }

    fn ev(pane: &str, kind: EventKind, agent_id: Option<&str>) -> HookEvent {
        HookEvent {
            pane: pane.into(),
            kind,
            agent_id: agent_id.map(Into::into),
            ..HookEvent::default()
        }
    }

    #[test]
    fn el_pedido_se_va_cuando_el_mismo_agente_sigue() {
        let p = pending(None);
        assert!(moves_on(&ev("k1", EventKind::PostTool, None), &p));
        assert!(moves_on(&ev("k1", EventKind::Stop, None), &p));
        // Otra terminal, un subagente en paralelo o un evento que no muestra avance: sigue esperando.
        assert!(!moves_on(&ev("k2", EventKind::PostTool, None), &p));
        assert!(!moves_on(&ev("k1", EventKind::PostTool, Some("a1")), &p));
        assert!(!moves_on(&ev("k1", EventKind::Notification, None), &p));
        let mut otro = ev("k1", EventKind::PreTool, None);
        otro.guard = Some(GuardAsk::default());
        assert!(!moves_on(&otro, &p));
        assert!(moves_on(
            &ev("k1", EventKind::PreTool, Some("a1")),
            &pending(Some("a1"))
        ));
    }

    #[test]
    fn comando_en_una_linea() {
        assert_eq!(first_line("rm -rf /"), "rm -rf /");
        assert_eq!(first_line("\n cd x\nrm -rf ..\n"), "cd x …");
    }
}

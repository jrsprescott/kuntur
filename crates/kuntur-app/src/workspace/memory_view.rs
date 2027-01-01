//! Memoria por sesión (0.10.0): un clic en "Kuntur · N MB" abre una tarjeta con lo que ocupa cada
//! una (su shell y todo lo que corre adentro) y deja cerrar las que no se usan. Se mide solo con la
//! tarjeta abierta.

use super::*;
use kuntur_agents::ExactState;

use crate::close_guard::Activity;
use crate::i18n::{T, t};

const WIDTH: f32 = 372.;
/// Sin salida durante este tiempo, una sesión quieta cuenta como "sin uso".
const UNUSED_AFTER: Duration = Duration::from_mins(30);

#[derive(Default)]
pub(super) struct MemoryState {
    pub(super) open: bool,
    /// Bytes por sesión (`None`: todavía no se midió).
    used: Option<HashMap<u64, u64>>,
    /// Ya se pidió cerrar las sin uso: falta confirmarlo.
    confirm: bool,
}

/// En qué está una sesión, para decidir si se ofrece cerrarla.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Use {
    Working,
    NeedsYou,
    /// Un programa corriendo (un servidor, por ejemplo) aunque no escriba nada.
    Program,
    Recent,
    Unused(Duration),
}

fn use_of(activity: Option<Activity>, needs_you: bool, quiet: Duration) -> Use {
    match activity {
        _ if needs_you => Use::NeedsYou,
        Some(Activity::AgentWorking) => Use::Working,
        Some(Activity::Process) => Use::Program,
        Some(Activity::AgentWaiting) | None if quiet >= UNUSED_AFTER => Use::Unused(quiet),
        Some(Activity::AgentWaiting) | None => Use::Recent,
    }
}

/// "612 MB", "1,6 GB".
fn size_text(bytes: u64) -> String {
    let mb = crate::num::round_u64(bytes as f64 / (1024. * 1024.));
    if mb < 1_000 {
        return format!("{mb} MB");
    }
    let tenths = crate::num::round_u64(mb as f64 / 102.4);
    format!("{},{} GB", tenths / 10, tenths % 10)
}

impl Workspace {
    pub(super) fn toggle_memory(&mut self, cx: &mut Context<Self>) {
        self.memory = MemoryState {
            open: !self.memory.open,
            ..MemoryState::default()
        };
        cx.notify();
    }

    /// Lo que midió el monitor (solo con la tarjeta abierta).
    pub(super) fn memory_on_sample(&mut self, used: Option<HashMap<u64, u64>>, cx: &mut Context<Self>) {
        if self.memory.open && used.is_some() && self.memory.used != used {
            self.memory.used = used;
            cx.notify();
        }
    }

    /// Memoria de todas las sesiones y de Kuntur, si se está midiendo.
    pub(super) fn memory_total(&self) -> Option<String> {
        let used = self.memory.used.as_ref()?;
        Some(size_text(used.values().sum::<u64>() + self.ram.unwrap_or(0)))
    }

    fn session_use(&self, id: u64, rows: &[AgentRow], cx: &App) -> Use {
        let needs = rows
            .iter()
            .any(|r| r.session_id == id && matches!(r.exact_state(), Some(ExactState::Permission | ExactState::Reply)));
        let quiet = [false, true]
            .into_iter()
            .filter_map(|docked| Some(self.terminal(id, docked)?.read(cx).last_output_age()))
            .min()
            .unwrap_or_default();
        // La que se está viendo no se ofrece.
        let quiet = if self.shown_sessions().contains(&id) {
            Duration::ZERO
        } else {
            quiet
        };
        use_of(self.session_activity(id, cx), needs, quiet)
    }

    fn unused_sessions(&self, cx: &App) -> Vec<u64> {
        let rows = self.agent_rows(cx);
        let ids = self.sessions.iter().map(|e| e.id);
        ids.filter(|&id| matches!(self.session_use(id, &rows, cx), Use::Unused(_)))
            .collect()
    }

    /// Cierra las que siguen sin uso en este momento (pudo cambiar desde que se dibujó el botón).
    fn close_unused(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.memory.confirm {
            self.memory.confirm = true;
            cx.notify();
            return;
        }
        self.memory.confirm = false;
        for id in self.unused_sessions(cx) {
            self.close_session(id, window, cx);
        }
        cx.notify();
    }

    pub(super) fn render_memory(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        if !self.memory.open {
            return None;
        }
        let c = &self.colors;
        let rows = self.agent_rows(cx);
        let used = self.memory.used.as_ref();
        let mut sessions: Vec<(u64, u64)> = self
            .sessions
            .iter()
            .filter(|e| e.value.remote.is_none())
            .map(|e| (e.id, used.and_then(|u| u.get(&e.id)).copied().unwrap_or(0)))
            .collect();
        sessions.sort_by_key(|&(id, bytes)| (std::cmp::Reverse(bytes), id));
        let unused = self.unused_sessions(cx);
        let list = sessions
            .into_iter()
            .map(|(id, bytes)| self.memory_row(id, used.map(|_| bytes), &rows, cx))
            .collect::<Vec<_>>();
        let own = crate::idle::ram_mb(self.ram).map(|mb| format!("Kuntur · {mb} MB"));
        let close_label = match (self.memory.confirm, unused.len()) {
            (true, n) => format!("{} {n}", t(T::MemoryConfirm)),
            (false, n) => format!("{} {n} {}", t(T::MemoryCloseThe), t(T::MemoryUnusedOnes)),
        };
        let close_button = (!unused.is_empty()).then(|| {
            self.small_button("memory-close-unused".into(), close_label, true)
                .on_click(cx.listener(|this, _, window, cx| this.close_unused(window, cx)))
        });
        let card = v_flex()
            .id("memory-card")
            .w(px(WIDTH))
            .max_h(relative(0.7))
            .p(px(16.))
            .gap(px(2.))
            .bg(c.popover)
            .border_1()
            .border_color(c.border)
            .rounded(px(12.))
            .shadow(crate::motion::popover_shadow(c.light))
            .occlude()
            .text_size(px(13.))
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .child(
                h_flex()
                    .pb(px(8.))
                    .justify_between()
                    .child(div().font_weight(FontWeight::SEMIBOLD).child(t(T::MemoryTitle)))
                    .child(
                        div()
                            .text_color(c.muted)
                            .child(self.memory_total().unwrap_or_else(|| t(T::MemoryMeasuring).into())),
                    ),
            )
            .child(
                v_flex()
                    .id("memory-list")
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .children(list),
            )
            .child(
                h_flex()
                    .pt(px(12.))
                    .justify_between()
                    .items_center()
                    .border_t_1()
                    .border_color(c.border)
                    .text_size(px(12.))
                    .text_color(c.muted)
                    .child(own.unwrap_or_default())
                    .children(close_button),
            )
            .when(self.memory.confirm, |d| {
                d.child(
                    div()
                        .pt(px(8.))
                        .text_size(px(12.))
                        .text_color(c.muted)
                        .child(t(T::MemoryConfirmHint)),
                )
            });
        let backdrop = div()
            .id("memory-backdrop")
            .absolute()
            .inset_0()
            .flex()
            .items_end()
            .justify_end()
            .pr(px(12.))
            .pb(px(STATUS_LINE + 6.))
            .on_mouse_down(MouseButton::Left, cx.listener(|this, _, _, cx| this.toggle_memory(cx)))
            .child(crate::motion::appear(card, "memory-appear"));
        Some(deferred(backdrop).with_priority(1).into_any_element())
    }

    fn memory_row(&self, id: u64, bytes: Option<u64>, rows: &[AgentRow], cx: &mut Context<Self>) -> AnyElement {
        let c = &self.colors;
        let state = self.session_use(id, rows, cx);
        let (text, color) = match state {
            Use::Working => (t(T::MemoryWorking).to_string(), c.ok),
            Use::NeedsYou => (t(T::MemoryNeeds).to_string(), c.warn),
            Use::Program => (t(T::MemoryProgram).to_string(), c.muted),
            Use::Recent => (t(T::MemoryInUse).to_string(), c.muted),
            Use::Unused(quiet) => (
                format!(
                    "{} {}",
                    t(T::MemoryUnused),
                    crate::usage_format::duration(quiet.as_secs())
                ),
                c.muted,
            ),
        };
        let agent = rows.iter().find(|r| r.session_id == id);
        let mark = match agent {
            Some(r) => self.agent_mark(&r.agent, 16.),
            None => Icon::new(IconName::SquareTerminal)
                .size(px(16.))
                .text_color(c.muted)
                .into_any_element(),
        };
        h_flex()
            .id(("memory-row", id))
            .py(px(8.))
            .gap(px(10.))
            .items_center()
            .border_t_1()
            .border_color(c.border)
            .child(mark)
            .child(
                v_flex()
                    .flex_1()
                    .min_w_0()
                    .child(
                        div()
                            .whitespace_nowrap()
                            .overflow_hidden()
                            .text_ellipsis()
                            .font_weight(FontWeight::MEDIUM)
                            .child(self.tab_label(id, cx)),
                    )
                    .child(div().text_size(px(11.5)).text_color(color).child(text)),
            )
            .children(bytes.map(|b| {
                div()
                    .flex_shrink_0()
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(size_text(b))
            }))
            .when(matches!(state, Use::Unused(_)), |d| {
                d.child(
                    self.small_button(format!("memory-close-{id}").into(), t(T::MemoryClose), false)
                        .on_click(cx.listener(move |this, _, window, cx| this.request_close_session(id, window, cx))),
                )
            })
            .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::{Activity, Duration, UNUSED_AFTER, Use, size_text, use_of};

    #[test]
    fn solo_se_ofrece_cerrar_lo_que_nadie_usa() {
        let (now, long) = (Duration::from_secs(5), UNUSED_AFTER * 4);
        assert_eq!(use_of(None, false, long), Use::Unused(long));
        assert_eq!(use_of(Some(Activity::AgentWaiting), false, long), Use::Unused(long));
        assert_eq!(use_of(None, false, now), Use::Recent);
        assert_eq!(use_of(Some(Activity::AgentWorking), false, long), Use::Working);
        assert_eq!(use_of(Some(Activity::AgentWaiting), true, long), Use::NeedsYou);
        assert_eq!(
            use_of(Some(Activity::Process), false, long),
            Use::Program,
            "un servidor callado sigue en uso"
        );
    }

    #[test]
    fn tamanos() {
        const MB: u64 = 1024 * 1024;
        assert_eq!(size_text(612 * MB), "612 MB");
        assert_eq!(size_text(1_639 * MB), "1,6 GB");
        assert_eq!(size_text(0), "0 MB");
    }
}

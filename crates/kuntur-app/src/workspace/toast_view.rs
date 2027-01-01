//! Avisos flotantes dentro de Kuntur (estilo macOS): una pila arriba a la derecha, debajo de la
//! barra de título. Llegan cuando un agente de otra pestaña termina, espera o pide permiso, cuando
//! termina un comando largo en otra pestaña, y como confirmación corta ("Salida copiada").
//!
//! Como mucho [`MAX_TOASTS`] a la vez (se va el más viejo); cada uno se va solo a los
//! [`TOAST_LIFE`] (la cuenta se detiene con el mouse encima) o al usar una de sus acciones.
//! Al irse se desliza a la derecha mientras se desvanece, y los de abajo suben con suavidad
//! (`crate::motion::slide_out`); con "reducir movimiento" se va de una.

use std::collections::HashMap;
use std::time::Instant;

use kuntur_agents::Alert;
use kuntur_term::BlockText;

use super::block_menu_view::duration_label;
use super::*;
use crate::dock::Slot;
use crate::i18n::{Lang, T, t, tr};

/// Avisos a la vez, como mucho.
pub(super) const MAX_TOASTS: usize = 3;
/// Lo que dura un aviso en pantalla (sin el mouse encima).
pub(super) const TOAST_LIFE: Duration = Duration::from_secs(6);
/// Desde cuánto un comando cuenta como largo.
pub(super) const LONG_COMMAND: Duration = Duration::from_secs(30);
/// Solo se mira el último bloque de las terminales con salida reciente (terminar un comando
/// escribe el prompt): las quietas no cuestan nada en cada lectura del monitor.
const RECENT_OUTPUT: Duration = Duration::from_secs(15);

const TOAST_WIDTH: f32 = 360.0;
/// Separación entre avisos, y de la pila con la barra de título.
const TOAST_GAP: f32 = 10.0;
const TILE: f32 = 32.0;

/// Ícono de un aviso.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum ToastIcon {
    /// Insignia del agente (id del catálogo).
    Agent(String),
    /// Un comando largo: rojo si falló.
    Command { failed: bool },
    /// Confirmación corta (visto verde, sin acciones).
    Done,
    /// Aviso de un script o agente (`kuntur notify`, Fase 3).
    Bell,
}

/// Lo que hace un botón del aviso (todos lo cierran).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum ToastAction {
    /// Ir a la pestaña (y a su terminal acoplada, si el aviso es de ahí).
    GoTo {
        session: u64,
        docked: bool,
    },
    /// Pasarle la salida del último comando al agente de la sesión (como el menú del bloque).
    AskAgent {
        session: u64,
        docked: bool,
    },
    /// Quitar las marcas del modo aislado de las carpetas que ya no se usan (Fase 3).
    UnmarkIsolated,
    Dismiss,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct ToastButton {
    pub label: String,
    pub action: ToastAction,
    /// Relleno con el acento (la acción principal).
    pub primary: bool,
}

/// Un aviso.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Toast {
    pub icon: ToastIcon,
    pub title: String,
    pub body: Option<String>,
    /// El cuerpo en la fuente de la terminal (un comando).
    pub mono: bool,
    pub buttons: Vec<ToastButton>,
    /// No se va solo (capturas de las pruebas de humo).
    pub sticky: bool,
}

impl Toast {
    /// Confirmación corta sin acciones ("Salida copiada").
    pub fn confirm(text: impl Into<String>) -> Self {
        Self {
            icon: ToastIcon::Done,
            title: text.into(),
            body: None,
            mono: false,
            buttons: Vec::new(),
            sticky: false,
        }
    }

    pub fn sticky(self) -> Self {
        Self { sticky: true, ..self }
    }
}

fn button(label: T, action: ToastAction, primary: bool) -> ToastButton {
    ToastButton {
        label: t(label).to_string(),
        action,
        primary,
    }
}

struct Entry {
    id: u64,
    toast: Toast,
    born: Instant,
    /// Lo que le queda en pantalla, contado desde `since` (congelado mientras hay pausa).
    left: Duration,
    since: Instant,
    /// Se está yendo (la animación de salida) desde este momento.
    leaving: Option<Instant>,
}

/// La pila de avisos: cuáles se ven y cuándo se va cada uno. Sin GPUI: se prueba aparte.
#[derive(Default)]
pub(super) struct ToastStack {
    /// Del más viejo al más nuevo.
    items: Vec<Entry>,
    next_id: u64,
    /// El mouse está sobre la pila: la cuenta se detiene.
    paused: bool,
    /// Lo que dura la salida de un aviso (cero: se va de una).
    leave: Duration,
}

impl ToastStack {
    /// Agrega un aviso (si ya hay [`MAX_TOASTS`], se va el más viejo). Devuelve su id.
    pub fn push(&mut self, toast: Toast, now: Instant) -> u64 {
        self.push_born(toast, now, now)
    }

    /// Como [`Self::push`], pero llegado en `born` (para la hora relativa).
    fn push_born(&mut self, toast: Toast, born: Instant, now: Instant) -> u64 {
        self.next_id += 1;
        self.items.push(Entry {
            id: self.next_id,
            toast,
            born,
            left: TOAST_LIFE,
            since: now,
            leaving: None,
        });
        let staying = self.items.iter().filter(|e| e.leaving.is_none()).count();
        let extra = staying.saturating_sub(MAX_TOASTS);
        let oldest: Vec<u64> = self
            .items
            .iter()
            .filter(|e| e.leaving.is_none())
            .take(extra)
            .map(|e| e.id)
            .collect();
        for id in oldest {
            self.start_leaving(id, now);
        }
        self.next_id
    }

    /// Cuánto dura la salida de un aviso (cero con "reducir movimiento").
    pub fn set_leave(&mut self, leave: Duration) {
        self.leave = leave;
    }

    /// El aviso `id` empieza a irse (o se va de una, sin animación de salida). `false` si ya no
    /// estaba o ya se estaba yendo.
    fn start_leaving(&mut self, id: u64, now: Instant) -> bool {
        let Some(i) = self.items.iter().position(|e| e.id == id && e.leaving.is_none()) else {
            return false;
        };
        if self.leave.is_zero() {
            self.items.remove(i);
        } else {
            self.items[i].leaving = Some(now);
        }
        self.forget_pause();
        true
    }

    /// Cierra un aviso. `false` si ya no estaba.
    pub fn dismiss(&mut self, id: u64) -> bool {
        self.dismiss_at(id, Instant::now())
    }

    fn dismiss_at(&mut self, id: u64, now: Instant) -> bool {
        self.start_leaving(id, now)
    }

    /// El mouse entra (`true`) o sale de la pila.
    pub fn set_paused(&mut self, paused: bool, now: Instant) {
        if paused == self.paused {
            return;
        }
        for e in &mut self.items {
            if paused {
                e.left = e.left.saturating_sub(now.saturating_duration_since(e.since));
            } else {
                e.since = now;
            }
        }
        self.paused = paused;
    }

    /// Los que ya cumplieron su tiempo empiezan a irse, y se quitan los que terminaron de irse.
    /// `true` si cambió algo.
    pub fn expire(&mut self, now: Instant) -> bool {
        let before = self.items.len();
        let leave = self.leave;
        self.items
            .retain(|e| e.leaving.is_none_or(|at| now.saturating_duration_since(at) < leave));
        let mut changed = self.items.len() != before;
        if !self.paused {
            let due: Vec<u64> = self
                .items
                .iter()
                .filter(|e| e.leaving.is_none() && !e.toast.sticky)
                .filter(|e| now.saturating_duration_since(e.since) >= e.left)
                .map(|e| e.id)
                .collect();
            for id in due {
                changed |= self.start_leaving(id, now);
            }
        }
        self.forget_pause();
        changed
    }

    /// Cuánto falta para el próximo cambio: que uno empiece a irse o que termine de irse
    /// (`None` = ninguno se va solo por ahora).
    pub fn next_expiry(&self, now: Instant) -> Option<Duration> {
        let leaving = self
            .items
            .iter()
            .filter_map(|e| e.leaving)
            .map(|at| self.leave.saturating_sub(now.saturating_duration_since(at)));
        let staying = self
            .items
            .iter()
            .filter(|e| !self.paused && e.leaving.is_none() && !e.toast.sticky)
            .map(|e| e.left.saturating_sub(now.saturating_duration_since(e.since)));
        leaving.chain(staying).min()
    }

    /// Los avisos, el más nuevo primero: (id, aviso, hace cuánto llegó, si se está yendo).
    pub fn visible(&self, now: Instant) -> impl Iterator<Item = (u64, &Toast, Duration, bool)> {
        self.items.iter().rev().map(move |e| {
            (
                e.id,
                &e.toast,
                now.saturating_duration_since(e.born),
                e.leaving.is_some(),
            )
        })
    }

    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }

    /// Un aviso que sigue en pantalla (no uno que se está yendo: sus botones ya no hacen nada).
    fn get(&self, id: u64) -> Option<&Toast> {
        self.items
            .iter()
            .find(|e| e.id == id && e.leaving.is_none())
            .map(|e| &e.toast)
    }

    /// Sin avisos no hay mouse encima: si se cerró el último con el mouse ahí, no llega el "salió"
    /// y el siguiente quedaría congelado.
    fn forget_pause(&mut self) {
        if self.items.iter().all(|e| e.leaving.is_some()) {
            self.paused = false;
        }
    }
}

/// "ahora", "hace 3 min", "hace 2 h".
pub(super) fn relative_label(age: Duration, lang: Lang) -> String {
    let min = age.as_secs() / 60;
    match (min, lang) {
        (0, Lang::Es) => "ahora".into(),
        (0, Lang::En) => "now".into(),
        (1..60, Lang::Es) => format!("hace {min} min"),
        (1..60, Lang::En) => format!("{min} min ago"),
        (_, Lang::Es) => format!("hace {} h", min / 60),
        (_, Lang::En) => format!("{} h ago", min / 60),
    }
}

/// "cargo test · código 101 · 3 min 12 s": la primera línea del comando, el código si falló y lo
/// que tardó.
pub(super) fn command_summary(block: &BlockText, lang: Lang) -> String {
    let mut parts = vec![block.command.lines().next().unwrap_or_default().trim().to_string()];
    if let Some(code) = block.exit.filter(|&c| c != 0) {
        parts.push(format!("{} {code}", tr(lang, T::BlockExitCode)));
    }
    if let Some(d) = block.duration {
        parts.push(duration_label(d));
    }
    parts.join(" · ")
}

/// Lo que distingue un bloque de otro: comando, código y duración.
type BlockSig = (String, Option<i32>, Option<Duration>);

/// Último comando visto de cada terminal (sesión, ¿acoplada?): avisa una sola vez de cada uno.
#[derive(Default)]
pub(super) struct CommandWatch {
    seen: HashMap<(u64, bool), BlockSig>,
}

impl CommandWatch {
    /// ¿Es un comando largo que terminó desde la última lectura? Lo recuerda (largo o no).
    pub fn is_new_long(&mut self, terminal: (u64, bool), block: &BlockText) -> bool {
        let sig = (block.command.clone(), block.exit, block.duration);
        if self.seen.get(&terminal) == Some(&sig) {
            return false;
        }
        self.seen.insert(terminal, sig);
        block.duration.is_some_and(|d| d >= LONG_COMMAND)
    }

    /// Olvida las sesiones cerradas.
    pub fn retain(&mut self, open: impl Fn(u64) -> bool) {
        self.seen.retain(|&(id, _), _| open(id));
    }
}

/// Estado de los avisos del `Workspace`.
#[derive(Default)]
pub(super) struct ToastState {
    pub stack: ToastStack,
    pub watch: CommandWatch,
    /// Turno del temporizador: uno viejo que despierta con otro turno no hace nada.
    timer: u64,
}

impl Workspace {
    /// Muestra un aviso flotante arriba a la derecha.
    pub(super) fn show_toast(&mut self, toast: Toast, cx: &mut Context<Self>) {
        self.toast.stack.push(toast, Instant::now());
        self.schedule_toasts(cx);
        cx.notify();
    }

    /// Despierta cuando se tiene que ir el próximo aviso.
    fn schedule_toasts(&mut self, cx: &mut Context<Self>) {
        self.toast.timer = self.toast.timer.wrapping_add(1);
        let Some(wait) = self.toast.stack.next_expiry(Instant::now()) else {
            return;
        };
        let turn = self.toast.timer;
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(wait).await;
            let _ = this.update(cx, |w, cx| {
                if w.toast.timer != turn {
                    return;
                }
                if w.toast.stack.expire(Instant::now()) {
                    cx.notify();
                }
                w.schedule_toasts(cx);
            });
        })
        .detach();
    }

    /// Aviso de un agente de otra pestaña: "Claude terminó" · "Pestaña 2 · «título» · 4 min".
    pub(super) fn agent_toast(&self, alert: &Alert, cx: &App) -> Toast {
        let (session, docked) = (alert.key.session, alert.key.docked);
        let what = match alert.kind {
            AlertKind::Waiting => t(T::ToastWaiting),
            AlertKind::Permission => t(T::ToastPermission),
            AlertKind::Finished => t(T::ToastFinished),
        };
        let tab = self.sessions.iter().position(|e| e.id == session).map_or(0, |i| i + 1);
        let place = crate::agents_panel::place(&self.tab_label(session, cx), docked);
        let mut body = format!("{} {tab} · «{place}»", t(T::ToastTab));
        let started = self
            .running
            .iter()
            .find(|(s, d, a)| *s == session && *d == docked && a.pid == alert.key.pid)
            .map(|(_, _, a)| a.started_at);
        if let Some(since) = started {
            let elapsed = crate::agents_panel::format_elapsed(now_secs().saturating_sub(since));
            body = format!("{body} · {elapsed}");
        }
        Toast {
            icon: ToastIcon::Agent(alert.agent.clone()),
            title: format!("{} {what}", self.agent_name(&alert.agent)),
            body: Some(body),
            mono: false,
            buttons: vec![
                button(T::ToastGoToTab, ToastAction::GoTo { session, docked }, true),
                button(T::ToastDismiss, ToastAction::Dismiss, false),
            ],
            sticky: false,
        }
    }

    /// Aviso de un comando largo que terminó en otra pestaña.
    fn command_toast(&self, session: u64, docked: bool, block: &BlockText) -> Toast {
        let failed = block.exit.is_some_and(|c| c != 0);
        let go = ToastAction::GoTo { session, docked };
        let buttons = if failed {
            let mut b = vec![button(T::ToastSeeOutput, go, true)];
            if self.agent_for_output(session, docked).is_some() {
                b.push(button(
                    T::ToastAskAgent,
                    ToastAction::AskAgent { session, docked },
                    false,
                ));
            } else {
                b.push(button(T::ToastDismiss, ToastAction::Dismiss, false));
            }
            b
        } else {
            vec![
                button(T::ToastGoToTab, go, true),
                button(T::ToastDismiss, ToastAction::Dismiss, false),
            ]
        };
        Toast {
            icon: ToastIcon::Command { failed },
            title: t(if failed { T::ToastLongFailed } else { T::ToastLongDone }).to_string(),
            body: Some(command_summary(block, crate::i18n::current())),
            mono: true,
            buttons,
            sticky: false,
        }
    }

    /// Cada lectura del monitor: ¿terminó un comando largo en una terminal que no se ve? Con Kuntur
    /// al frente, aviso flotante; en segundo plano, la notificación de Windows.
    pub(super) fn check_long_commands(&mut self, cx: &mut Context<Self>) {
        let mut finished = Vec::new();
        for e in self.sessions.iter() {
            for docked in [false, true] {
                let Some(view) = self.terminal(e.id, docked) else {
                    continue;
                };
                let view = view.read(cx);
                if view.last_output_age() > RECENT_OUTPUT {
                    continue;
                }
                if let Some(block) = view.last_block_text() {
                    finished.push((e.id, docked, block));
                }
            }
        }
        let open: HashSet<u64> = self.sessions.iter().map(|e| e.id).collect();
        self.toast.watch.retain(|id| open.contains(&id));
        for (session, docked, block) in finished {
            if !self.toast.watch.is_new_long((session, docked), &block)
                || self.session_visible(session)
                || !self.settings.alerts
                || self.is_quiet()
            {
                continue;
            }
            let toast = self.command_toast(session, docked, &block);
            if self.window_active {
                self.show_toast(toast, cx);
            } else if crate::notify::toasts_allowed_now(self.settings.alerts) {
                crate::notify::show_toast(toast.title, toast.body.unwrap_or_default());
            }
        }
    }

    /// Clic en el botón `n` del aviso `id`.
    fn run_toast_button(&mut self, id: u64, n: usize, window: &mut Window, cx: &mut Context<Self>) {
        let action = self
            .toast
            .stack
            .get(id)
            .and_then(|toast| toast.buttons.get(n))
            .map(|b| b.action);
        self.toast.stack.dismiss(id);
        match action {
            Some(ToastAction::GoTo { session, docked }) => self.go_to_terminal(session, docked, window, cx),
            Some(ToastAction::AskAgent { session, docked }) => {
                let block = self
                    .terminal(session, docked)
                    .and_then(|v| v.read(cx).last_block_text());
                if let Some(block) = block {
                    self.send_output_to_agent(session, docked, &block, window, cx);
                }
            }
            Some(ToastAction::UnmarkIsolated) => self.unmark_isolated(cx),
            Some(ToastAction::Dismiss) | None => {}
        }
        self.schedule_toasts(cx);
        cx.notify();
    }

    /// Muestra la pestaña y le da el teclado a la terminal del aviso.
    pub(super) fn go_to_terminal(&mut self, session: u64, docked: bool, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(e) = self.sessions.get_mut(session) {
            e.value
                .dock_state
                .set_focus(if docked { Slot::Dock } else { Slot::Main });
        }
        self.hide_views();
        self.sessions.activate(session);
        self.focus_active(window, cx);
    }

    /// Prueba de humo (`KUNTUR_SMOKE_TOAST`): los avisos del diseño, fijos para poder capturarlos.
    pub(super) fn smoke_toasts(&mut self, cx: &mut Context<Self>) {
        if std::env::var_os("KUNTUR_SMOKE_TOAST").is_none() {
            return;
        }
        let session = self
            .sessions
            .iter()
            .nth(1)
            .or_else(|| self.sessions.iter().next())
            .map_or(0, |e| e.id);
        let block = BlockText {
            command: "cargo test".into(),
            output: String::new(),
            exit: Some(101),
            duration: Some(Duration::from_secs(192)),
        };
        let failed = self.command_toast(session, false, &block).sticky();
        let agent = Toast {
            icon: ToastIcon::Agent("claude".into()),
            title: format!("Claude {}", t(T::ToastFinished)),
            body: Some(format!("{} 2 · «Agregar pruebas al parser» · 4 min", t(T::ToastTab))),
            mono: false,
            buttons: vec![
                button(T::ToastGoToTab, ToastAction::GoTo { session, docked: false }, true),
                button(T::ToastDismiss, ToastAction::Dismiss, false),
            ],
            sticky: true,
        };
        let now = Instant::now();
        self.toast
            .stack
            .push(Toast::confirm(t(T::ToastOutputCopied)).sticky(), now);
        // Como en el diseño: el del comando llegó hace un minuto.
        let earlier = now.checked_sub(Duration::from_secs(61)).unwrap_or(now);
        self.toast.stack.push_born(failed, earlier, now);
        self.toast.stack.push(agent, now);
        cx.notify();
    }

    pub(super) fn render_toasts(&mut self, cx: &mut Context<Self>) -> Option<AnyElement> {
        // La salida dura lo que la animación; con "reducir movimiento", nada.
        let leave = if cx.reduce_motion() {
            Duration::ZERO
        } else {
            crate::motion::LEAVE
        };
        self.toast.stack.set_leave(leave);
        if self.toast.stack.is_empty() {
            return None;
        }
        let now = Instant::now();
        let lang = crate::i18n::current();
        let cards: Vec<AnyElement> = self
            .toast
            .stack
            .visible(now)
            .map(|(id, toast, age, leaving)| {
                let card = self.render_toast(id, toast, &relative_label(age, lang), cx);
                if leaving {
                    // Alto aproximado del aviso: lo que se achica el lugar mientras se va.
                    let height = if toast.icon == ToastIcon::Done { 56. } else { 150. };
                    crate::motion::slide_out(div().w_full().child(card), ("toast-leave", id), height, TOAST_GAP)
                        .into_any_element()
                } else {
                    crate::motion::appear(div().w_full().child(card), ("toast-appear", id)).into_any_element()
                }
            })
            .collect();
        Some(
            deferred(
                v_flex()
                    .id("toasts")
                    .absolute()
                    .top(TITLE_BAR_HEIGHT + px(TOAST_GAP))
                    .right(px(crate::motion::CARD_GAP + TOAST_GAP))
                    .w(px(TOAST_WIDTH))
                    .gap(px(TOAST_GAP))
                    .on_hover(cx.listener(|this, hovered: &bool, _, cx| {
                        this.toast.stack.set_paused(*hovered, Instant::now());
                        this.schedule_toasts(cx);
                    }))
                    .children(cards),
            )
            .with_priority(1)
            .into_any_element(),
        )
    }

    fn render_toast(&self, id: u64, toast: &Toast, when: &str, cx: &mut Context<Self>) -> AnyElement {
        let c = &self.colors;
        let card = h_flex()
            .id(("toast", id))
            .w_full()
            .gap(px(12.))
            .px(px(14.))
            .bg(c.popover)
            .border_1()
            .border_color(c.border)
            .rounded(px(12.))
            .shadow(crate::motion::popover_shadow(c.light))
            .occlude()
            .text_size(px(13.))
            .text_color(c.text);
        let card = if toast.icon == ToastIcon::Done {
            // Confirmación: una línea; un clic la cierra.
            card.py(px(10.))
                .items_center()
                .cursor_pointer()
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.toast.stack.dismiss(id);
                    this.schedule_toasts(cx);
                    cx.notify();
                }))
                .child(self.toast_tile(&toast.icon))
                .child(div().flex_1().min_w_0().truncate().child(toast.title.clone()))
        } else {
            card.py(px(12.))
                .items_start()
                .child(self.toast_tile(&toast.icon))
                .child(self.toast_text(id, toast, when, cx))
        };
        card.into_any_element()
    }

    /// Título y hora, cuerpo y botones de un aviso.
    fn toast_text(&self, id: u64, toast: &Toast, when: &str, cx: &mut Context<Self>) -> Div {
        let c = &self.colors;
        let buttons: Vec<AnyElement> = toast
            .buttons
            .iter()
            .enumerate()
            .map(|(n, b)| self.toast_button(id, n, b, cx))
            .collect();
        v_flex()
            .flex_1()
            .min_w_0()
            .gap(px(3.))
            .child(
                h_flex()
                    .gap(px(8.))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(toast.title.clone()),
                    )
                    .child(
                        div()
                            .flex_shrink_0()
                            .text_size(px(12.))
                            .text_color(c.muted)
                            .child(when.to_string()),
                    ),
            )
            .when_some(toast.body.clone(), |el, body| {
                el.child(
                    div()
                        .text_color(c.text.opacity(0.82))
                        // Un comando en una línea; el texto (título largo de la pestaña), en dos.
                        .map(|d| {
                            if toast.mono {
                                d.truncate().font_family(self.mono_font.clone()).text_size(px(12.))
                            } else {
                                d.line_clamp(2)
                            }
                        })
                        .child(body),
                )
            })
            .when(!buttons.is_empty(), |el| {
                el.child(h_flex().gap(px(8.)).mt(px(6.)).children(buttons))
            })
    }

    /// Cuadro de 32 px con el ícono del aviso (la confirmación, solo el visto verde).
    fn toast_tile(&self, icon: &ToastIcon) -> AnyElement {
        let c = &self.colors;
        let solid = |bg: Hsla, name: IconName| {
            div()
                .size(px(TILE))
                .flex_shrink_0()
                .rounded(px(8.))
                .flex()
                .items_center()
                .justify_center()
                .bg(bg)
                .child(Icon::new(name).size(px(16.)).text_color(c.on_accent))
                .into_any_element()
        };
        match icon {
            ToastIcon::Agent(agent) => self.agent_badge(agent, TILE, 8.).into_any_element(),
            ToastIcon::Command { failed: true } => solid(c.error, IconName::Close),
            ToastIcon::Command { failed: false } => solid(c.accent, IconName::SquareTerminal),
            ToastIcon::Bell => solid(c.accent, IconName::Bell),
            ToastIcon::Done => Icon::new(IconName::CircleCheck)
                .size(px(18.))
                .text_color(c.ok)
                .into_any_element(),
        }
    }

    fn toast_button(&self, id: u64, n: usize, b: &ToastButton, cx: &mut Context<Self>) -> AnyElement {
        let c = &self.colors;
        let (bg, hover, fg) = if b.primary {
            (c.accent, c.accent.opacity(0.85), c.on_accent)
        } else {
            (c.hover, c.text.opacity(0.14), c.text)
        };
        div()
            .id(("toast-button", n))
            .px(px(12.))
            .py(px(4.))
            .rounded(px(6.))
            .bg(bg)
            .hover(move |s| s.bg(hover))
            .text_size(px(12.5))
            .text_color(fg)
            .when(b.primary, |d| d.font_weight(FontWeight::MEDIUM))
            .cursor_pointer()
            .on_click(cx.listener(move |this, _, window, cx| this.run_toast_button(id, n, window, cx)))
            .child(b.label.clone())
            .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use std::time::{Duration, Instant};

    use kuntur_term::BlockText;

    use super::{
        CommandWatch, LONG_COMMAND, MAX_TOASTS, TOAST_LIFE, Toast, ToastIcon, ToastStack, command_summary,
        relative_label,
    };
    use crate::i18n::Lang;

    fn aviso(title: &str) -> Toast {
        Toast::confirm(title)
    }

    fn titulos(stack: &ToastStack, now: Instant) -> Vec<String> {
        stack.visible(now).map(|(_, t, _, _)| t.title.clone()).collect()
    }

    fn bloque(command: &str, exit: Option<i32>, secs: u64) -> BlockText {
        BlockText {
            command: command.into(),
            output: String::new(),
            exit,
            duration: Some(Duration::from_secs(secs)),
        }
    }

    #[test]
    fn como_mucho_tres_y_se_va_el_mas_viejo() {
        let mut stack = ToastStack::default();
        let t0 = Instant::now();
        for n in 1..=4 {
            stack.push(aviso(&format!("aviso {n}")), t0);
        }
        assert_eq!(MAX_TOASTS, 3);
        // El más nuevo arriba.
        assert_eq!(titulos(&stack, t0), ["aviso 4", "aviso 3", "aviso 2"]);
    }

    #[test]
    fn se_van_solos_a_los_seis_segundos() {
        let mut stack = ToastStack::default();
        let t0 = Instant::now();
        stack.push(aviso("viejo"), t0);
        stack.push(aviso("nuevo"), t0 + Duration::from_secs(2));
        assert_eq!(TOAST_LIFE, Duration::from_secs(6));
        assert_eq!(
            stack.next_expiry(t0 + Duration::from_secs(1)),
            Some(Duration::from_secs(5))
        );
        assert!(!stack.expire(t0 + Duration::from_secs(5)));
        assert!(stack.expire(t0 + Duration::from_secs(6)));
        assert_eq!(titulos(&stack, t0 + Duration::from_secs(6)), ["nuevo"]);
        assert!(stack.expire(t0 + Duration::from_secs(8)));
        assert!(stack.is_empty());
        assert_eq!(stack.next_expiry(t0 + Duration::from_secs(8)), None);
    }

    #[test]
    fn con_el_mouse_encima_no_se_van() {
        let mut stack = ToastStack::default();
        let t0 = Instant::now();
        stack.push(aviso("a"), t0);
        // A los 4 s el mouse entra: quedan 2 s, congelados.
        stack.set_paused(true, t0 + Duration::from_secs(4));
        assert_eq!(stack.next_expiry(t0 + Duration::from_secs(30)), None);
        assert!(!stack.expire(t0 + Duration::from_secs(30)));
        // Sale a los 30 s: se va a los 32 s.
        stack.set_paused(false, t0 + Duration::from_secs(30));
        assert_eq!(
            stack.next_expiry(t0 + Duration::from_secs(30)),
            Some(Duration::from_secs(2))
        );
        assert!(!stack.expire(t0 + Duration::from_secs(31)));
        assert!(stack.expire(t0 + Duration::from_secs(32)));
    }

    #[test]
    fn al_vaciarse_se_olvida_la_pausa() {
        // Si el aviso se cierra con el mouse encima, no llega el "salió": el siguiente no debe
        // quedar congelado.
        let mut stack = ToastStack::default();
        let t0 = Instant::now();
        let id = stack.push(aviso("a"), t0);
        stack.set_paused(true, t0);
        assert!(stack.dismiss(id));
        assert!(!stack.dismiss(id), "ya no estaba");
        stack.push(aviso("b"), t0);
        assert_eq!(stack.next_expiry(t0), Some(TOAST_LIFE));
    }

    /// Con animación, el aviso que se va sigue un rato en pantalla (deslizándose) y después se
    /// quita; el que llega no cuenta al que se va para el máximo.
    #[test]
    fn al_irse_se_desliza_y_despues_se_quita() {
        let mut stack = ToastStack::default();
        let leave = Duration::from_millis(260);
        stack.set_leave(leave);
        let t0 = Instant::now();
        let id = stack.push(aviso("a"), t0);
        assert!(stack.dismiss_at(id, t0));
        assert!(!stack.dismiss_at(id, t0), "ya se estaba yendo");
        assert!(stack.get(id).is_none(), "sus botones ya no hacen nada");
        let yendo: Vec<bool> = stack.visible(t0).map(|(_, _, _, l)| l).collect();
        assert_eq!(yendo, [true]);
        assert_eq!(stack.next_expiry(t0), Some(leave), "despierta para quitarlo");
        assert!(!stack.expire(t0 + Duration::from_millis(100)));
        assert!(stack.expire(t0 + leave));
        assert!(stack.is_empty());

        // Al cumplir su tiempo también se va deslizándose.
        stack.push(aviso("b"), t0);
        assert!(stack.expire(t0 + TOAST_LIFE));
        assert_eq!(titulos(&stack, t0 + TOAST_LIFE), ["b"], "todavía se ve mientras se va");
        assert!(stack.expire(t0 + TOAST_LIFE + leave));
        assert!(stack.is_empty());

        // El máximo cuenta solo los que se quedan.
        for n in 1..=4 {
            stack.push(aviso(&format!("aviso {n}")), t0);
        }
        let quedan = stack.visible(t0).filter(|(_, _, _, l)| !l).count();
        assert_eq!(quedan, MAX_TOASTS);
        assert_eq!(stack.visible(t0).count(), MAX_TOASTS + 1, "el más viejo se está yendo");
    }

    #[test]
    fn los_fijos_no_se_van_solos() {
        let mut stack = ToastStack::default();
        let t0 = Instant::now();
        stack.push(aviso("fijo").sticky(), t0);
        assert_eq!(stack.next_expiry(t0), None);
        assert!(!stack.expire(t0 + Duration::from_secs(600)));
        assert_eq!(titulos(&stack, t0), ["fijo"]);
    }

    #[test]
    fn la_edad_se_cuenta_desde_que_llego() {
        let mut stack = ToastStack::default();
        let t0 = Instant::now();
        stack.push(aviso("a").sticky(), t0);
        let edades: Vec<Duration> = stack
            .visible(t0 + Duration::from_secs(90))
            .map(|(_, _, a, _)| a)
            .collect();
        assert_eq!(edades, [Duration::from_secs(90)]);
    }

    #[test]
    fn hace_cuanto_llego() {
        let s = Duration::from_secs;
        assert_eq!(relative_label(s(0), Lang::Es), "ahora");
        assert_eq!(relative_label(s(59), Lang::Es), "ahora");
        assert_eq!(relative_label(s(60), Lang::Es), "hace 1 min");
        assert_eq!(relative_label(s(59 * 60), Lang::Es), "hace 59 min");
        assert_eq!(relative_label(s(2 * 3600), Lang::Es), "hace 2 h");
        assert_eq!(relative_label(s(10), Lang::En), "now");
        assert_eq!(relative_label(s(180), Lang::En), "3 min ago");
        assert_eq!(relative_label(s(3600), Lang::En), "1 h ago");
    }

    #[test]
    fn resumen_del_comando() {
        assert_eq!(
            command_summary(&bloque("cargo test\n--release", Some(101), 192), Lang::Es),
            "cargo test · código 101 · 3 min 12 s"
        );
        // Sin error no se muestra el código.
        assert_eq!(
            command_summary(&bloque("  npm run build ", Some(0), 45), Lang::Es),
            "npm run build · 45 s"
        );
        assert_eq!(
            command_summary(&bloque("make", Some(2), 45), Lang::En),
            "make · exit code 2 · 45 s"
        );
    }

    #[test]
    fn avisa_una_vez_por_comando_largo() {
        let mut watch = CommandWatch::default();
        assert_eq!(LONG_COMMAND, Duration::from_secs(30));
        let largo = bloque("cargo test", Some(0), 31);
        assert!(watch.is_new_long((1, false), &largo));
        // La siguiente lectura ve el mismo bloque: no vuelve a avisar.
        assert!(!watch.is_new_long((1, false), &largo));
        // Uno corto no avisa, pero se recuerda.
        let corto = bloque("dir", Some(0), 2);
        assert!(!watch.is_new_long((1, false), &corto));
        // El mismo comando otra vez (otra duración) es otro bloque.
        assert!(watch.is_new_long((1, false), &bloque("cargo test", Some(0), 40)));
        // La acoplada es otra terminal.
        assert!(watch.is_new_long((1, true), &largo));
        // Sin duración conocida, no avisa.
        let sin = BlockText {
            duration: None,
            ..bloque("x", None, 0)
        };
        assert!(!watch.is_new_long((2, false), &sin));
    }

    #[test]
    fn olvida_las_terminales_cerradas() {
        let mut watch = CommandWatch::default();
        let largo = bloque("cargo test", Some(0), 31);
        assert!(watch.is_new_long((1, false), &largo));
        watch.retain(|id| id != 1);
        assert!(watch.is_new_long((1, false), &largo));
    }

    #[test]
    fn iconos_de_cada_aviso() {
        assert_eq!(Toast::confirm("Salida copiada").icon, ToastIcon::Done);
        assert!(Toast::confirm("x").buttons.is_empty());
        assert!(Toast::confirm("x").body.is_none());
    }
}

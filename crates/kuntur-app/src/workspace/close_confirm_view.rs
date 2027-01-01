//! Avisar antes de cerrar (Fase 1): cerrar una pestaña (×, clic medio, menú, Ctrl+Shift+W, paleta)
//! o la ventana (× de la barra, Alt+F4) con un agente trabajando o esperando, o un programa en
//! marcha, pregunta antes con un diálogo de Kuntur: "Cerrar igual" / "Cancelar". Al cerrar la
//! ventana se listan las sesiones activas, cada una con un botón para ir a ella. Con
//! `confirmar_cierre = false` se cierra sin preguntar. La lógica está en `close_guard.rs`.

use super::*;
use crate::close_guard::{Activity, CloseTarget, activity, must_confirm};
use crate::i18n::{T, t};

const DIALOG_WIDTH: f32 = 460.0;

#[derive(Debug, Default)]
pub(super) struct CloseConfirmState {
    /// Lo que se quiere cerrar, con el diálogo abierto.
    target: Option<CloseTarget>,
    /// "Cerrar igual" en la ventana: el aviso de cierre que sigue ya no pregunta.
    allow_window: bool,
}

impl CloseConfirmState {
    pub fn is_open(&self) -> bool {
        self.target.is_some()
    }
}

impl Workspace {
    /// Qué tiene en marcha la sesión: su agente (también el sintético de la prueba de humo) o un
    /// programa en su terminal principal o en la acoplada: un proceso hijo del shell (lectura del
    /// monitor) o un comando corriendo según la integración del shell (OSC 133, como `Start-Sleep`,
    /// que no crea proceso). Nada nuevo se lee: es el estado que ya se tiene.
    pub(super) fn session_activity(&self, id: u64, cx: &App) -> Option<Activity> {
        let running = |docked: bool| {
            self.busy.contains(&(id, docked))
                || self
                    .terminal(id, docked)
                    .is_some_and(|v| v.read(cx).shell_summary().0 == kuntur_term::ShellPhase::Running)
        };
        activity(self.switcher_state(id, cx), running(false) || running(true))
    }

    /// Sesiones con algo en marcha, en el orden de las pestañas.
    fn active_work(&self, cx: &App) -> Vec<(u64, Activity)> {
        self.sessions
            .iter()
            .filter_map(|e| self.session_activity(e.id, cx).map(|a| (e.id, a)))
            .collect()
    }

    /// Cerrar una pestaña desde la interfaz: pregunta si tiene algo en marcha. (Cuando el shell
    /// termina solo, la pestaña se cierra sin preguntar: ya no hay nada que perder.)
    pub(super) fn request_close_session(&mut self, id: u64, window: &mut Window, cx: &mut Context<Self>) {
        let active = usize::from(self.session_activity(id, cx).is_some());
        if must_confirm(self.settings.confirmar_cierre, active) {
            self.open_close_confirm(CloseTarget::Session(id), window, cx);
        } else {
            self.close_session(id, window, cx);
        }
    }

    /// Windows va a cerrar la ventana (× de la barra o Alt+F4): `false` la detiene y pregunta.
    pub(super) fn window_may_close(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        // Ya confirmado (diálogo o "Salir"): las pantallas se guardaron ahí.
        if self.close_confirm.allow_window {
            return true;
        }
        // Fase 3: en el modo bandeja, el × solo oculta la ventana (ver `tray_view.rs`).
        if self.tray_takes_close(window, cx) {
            return false;
        }
        // Archivos editados sin guardar en la vista previa: preguntar antes.
        if !self.preview_may_close_window(cx) {
            return false;
        }
        if !must_confirm(self.settings.confirmar_cierre, self.active_work(cx).len()) {
            // Idea 20: solo cuando la ventana se cierra de verdad (no al ocultarla en la bandeja
            // ni si el usuario cancela), para que el texto no quede en disco con Kuntur abierto.
            self.save_screens(cx);
            return true;
        }
        self.open_close_confirm(CloseTarget::Window, window, cx);
        false
    }

    /// "Salir" desde el ícono de la bandeja (Fase 3): pregunta si hay algo en marcha; si no, cierra.
    pub(super) fn request_quit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.preview_may_close_window(cx) {
            return;
        }
        if must_confirm(self.settings.confirmar_cierre, self.active_work(cx).len()) {
            self.open_close_confirm(CloseTarget::Window, window, cx);
        } else {
            self.save_screens(cx);
            self.close_confirm.allow_window = true;
            window.remove_window();
        }
    }

    /// Engancha el aviso de cierre de la ventana (una vez, al crearla).
    pub(super) fn watch_window_close(window: &mut Window, cx: &mut Context<Self>) {
        let this = cx.entity().downgrade();
        window.on_window_should_close(cx, move |window, cx| {
            this.update(cx, |w, cx| w.window_may_close(window, cx)).unwrap_or(true)
        });
    }

    fn open_close_confirm(&mut self, target: CloseTarget, window: &mut Window, cx: &mut Context<Self>) {
        self.palette = None;
        self.overview = None;
        self.ctrl_tab.switcher = None;
        self.close_confirm.target = Some(target);
        window.focus(&self.focus, cx);
        cx.notify();
    }

    fn cancel_close(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.close_confirm.target = None;
        self.focus_active(window, cx);
        cx.notify();
    }

    fn confirm_close(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        match self.close_confirm.target.take() {
            Some(CloseTarget::Session(id)) => self.close_session(id, window, cx),
            Some(CloseTarget::Window) => {
                self.save_screens(cx);
                self.close_confirm.allow_window = true;
                window.remove_window();
            }
            None => {}
        }
        cx.notify();
    }

    /// "Ir" en la lista: cierra el diálogo y va a esa sesión.
    fn close_confirm_go(&mut self, id: u64, window: &mut Window, cx: &mut Context<Self>) {
        self.close_confirm.target = None;
        self.activate(id, window, cx);
        self.focus_active(window, cx);
        cx.notify();
    }

    /// Teclado con el diálogo abierto: Enter cierra igual, Esc cancela; nada llega a la terminal.
    pub(super) fn close_confirm_key(&mut self, ev: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) -> bool {
        if !self.close_confirm.is_open() {
            return false;
        }
        match ev.keystroke.key.as_str() {
            "escape" => self.cancel_close(window, cx),
            "enter" => self.confirm_close(window, cx),
            _ => {}
        }
        true
    }

    /// Texto de lo que corre en la sesión: "Claude Code · trabajando", "programa en marcha"…
    fn activity_label(&self, id: u64, what: Activity) -> String {
        let agent = self
            .running
            .iter()
            .find(|(sid, _, _)| *sid == id)
            .map_or_else(|| t(T::CloseAgent).to_string(), |(_, _, a)| self.agent_name(&a.agent));
        match what {
            Activity::AgentWaiting => format!("{agent} · {}", t(T::SwitcherWaiting)),
            Activity::AgentWorking => format!("{agent} · {}", t(T::SwitcherWorking)),
            Activity::Process => t(T::CloseProcess).to_string(),
        }
    }

    fn render_close_row(&self, id: u64, what: Activity, go: bool, cx: &mut Context<Self>) -> AnyElement {
        let c = &self.colors;
        let icon = self.tab_icon_of(id, self.remote_label(id).is_some());
        let color = match what {
            Activity::AgentWaiting => c.warn,
            Activity::AgentWorking | Activity::Process => c.accent,
        };
        h_flex()
            .px(px(10.))
            .py(px(7.))
            .gap(px(10.))
            .items_center()
            .rounded(px(7.))
            .bg(c.hover.opacity(0.5))
            .child(
                Icon::new(icon.icon)
                    .size(px(16.))
                    .flex_shrink_0()
                    .text_color(rgb(icon.color)),
            )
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
                            .text_color(c.text)
                            .child(self.tab_label(id, cx)),
                    )
                    .when_some(self.session_folder(id, cx), |this, f| {
                        this.child(
                            div()
                                .whitespace_nowrap()
                                .overflow_hidden()
                                .text_ellipsis()
                                .text_size(px(11.))
                                .text_color(c.muted)
                                .child(f),
                        )
                    }),
            )
            .child(
                h_flex()
                    .flex_shrink_0()
                    .gap(px(5.))
                    .items_center()
                    .text_size(px(11.5))
                    .text_color(color)
                    .child(div().size(px(7.)).rounded_full().bg(color))
                    .child(self.activity_label(id, what)),
            )
            .when(go, |this| {
                this.child(
                    dialog_button(("close-go", id), t(T::CloseGoTo), c, ButtonKind::Plain)
                        .on_click(cx.listener(move |this, _, window, cx| this.close_confirm_go(id, window, cx))),
                )
            })
            .into_any_element()
    }

    /// El diálogo (debajo de la barra de título, como el instalador de ganchos).
    pub(super) fn render_close_confirm(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let target = self.close_confirm.target?;
        let c = self.colors.clone();
        let (title, body, rows): (String, &str, Vec<(u64, Activity)>) = match target {
            CloseTarget::Session(id) => (
                format!("{} «{}»?", t(T::CloseTabTitle), self.tab_label(id, cx)),
                t(T::CloseTabBody),
                self.session_activity(id, cx).map(|a| (id, a)).into_iter().collect(),
            ),
            CloseTarget::Window => (
                t(T::CloseWindowTitle).to_string(),
                t(T::CloseWindowBody),
                self.active_work(cx),
            ),
        };
        let go = target == CloseTarget::Window;
        let list: Vec<AnyElement> = rows
            .into_iter()
            .map(|(id, what)| self.render_close_row(id, what, go, cx))
            .collect();
        let footer = h_flex()
            .px(px(18.))
            .py(px(12.))
            .gap(px(8.))
            .items_center()
            .border_t_1()
            .border_color(c.border)
            .child(div().text_size(px(11.)).text_color(c.muted).child(t(T::CloseHint)))
            .child(div().flex_1())
            .child(
                dialog_button("close-cancel", t(T::ButtonCancel), &c, ButtonKind::Plain)
                    .on_click(cx.listener(|this, _, window, cx| this.cancel_close(window, cx))),
            )
            .child(
                dialog_button("close-anyway", t(T::CloseAnyway), &c, ButtonKind::Danger)
                    .on_click(cx.listener(|this, _, window, cx| this.confirm_close(window, cx))),
            );
        // Fase 3: en una ventana baja, sube y la lista se desplaza por dentro.
        let top = crate::fit::dialog_top(self.viewport_h, 60.);
        let max_h = crate::fit::dialog_max(self.viewport_h, top);
        let panel = v_flex()
            .id("close-confirm")
            .max_h(px(max_h))
            .track_focus(&self.focus)
            .w(px(DIALOG_WIDTH))
            .max_w(relative(0.94))
            .bg(c.popover)
            .border_1()
            .border_color(c.border)
            .rounded(px(10.))
            .shadow(crate::motion::popover_shadow(c.light))
            .overflow_hidden()
            .occlude()
            .font_family(self.ui_font.clone())
            .text_size(px(UI_TEXT))
            .child(
                v_flex()
                    .px(px(18.))
                    .pt(px(16.))
                    .gap(px(4.))
                    .child(
                        div()
                            .text_size(px(14.))
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(c.text)
                            .child(title),
                    )
                    .child(div().text_size(px(12.)).text_color(c.muted).child(body)),
            )
            .child(
                v_flex()
                    .id("close-confirm-list")
                    .min_h_0()
                    .overflow_y_scroll()
                    .px(px(14.))
                    .py(px(12.))
                    .gap(px(4.))
                    .children(list),
            )
            .child(footer.flex_shrink_0());
        Some(
            deferred(
                div()
                    .id("close-confirm-backdrop")
                    .absolute()
                    .top(TITLE_BAR_HEIGHT)
                    .left_0()
                    .right_0()
                    .bottom_0()
                    .flex()
                    .items_start()
                    .justify_center()
                    .pt(px(top))
                    .bg(hsla(0., 0., 0., 0.25))
                    .occlude()
                    .child(crate::motion::appear(panel, "close-confirm-appear")),
            )
            .with_priority(4)
            .into_any_element(),
        )
    }

    /// Prueba de humo (`KUNTUR_SMOKE_CLOSE`): "tab" pregunta por la pestaña activa y "window" por
    /// la ventana; la tercera sesión figura con su agente esperando (SINTÉTICO).
    pub(super) fn smoke_close_confirm(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Ok(mode) = std::env::var("KUNTUR_SMOKE_CLOSE") else {
            return;
        };
        self.config_path = None;
        cx.spawn_in(window, async move |this, cx| {
            // Después de la primera lectura del monitor (los programas en marcha).
            cx.background_executor().timer(Duration::from_millis(6_000)).await;
            let _ = this.update_in(cx, |w, window, cx| {
                let ids: Vec<u64> = w.sessions.iter().map(|e| e.id).collect();
                w.ctrl_tab.smoke_waiting = ids.get(2).copied();
                if mode == "tab" {
                    if let Some(id) = w.sessions.active_id() {
                        w.request_close_session(id, window, cx);
                    }
                } else if !w.window_may_close(window, cx) {
                    cx.notify();
                }
            });
        })
        .detach();
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum ButtonKind {
    Plain,
    Danger,
}

/// Botón del diálogo: neutro o rojo (la acción que se pierde).
fn dialog_button(id: impl Into<ElementId>, label: &'static str, c: &UiColors, kind: ButtonKind) -> Stateful<Div> {
    let hover = c.hover;
    let danger = c.error;
    div()
        .id(id)
        .flex_shrink_0()
        .h(px(28.))
        .px(px(12.))
        .rounded(px(6.))
        .flex()
        .items_center()
        .text_size(px(12.5))
        .cursor_pointer()
        .map(|this| match kind {
            ButtonKind::Danger => this
                .bg(danger.opacity(0.85))
                .text_color(c.on_accent)
                .font_weight(FontWeight::MEDIUM)
                .hover(move |s| s.bg(danger)),
            ButtonKind::Plain => this
                .bg(hover.opacity(0.6))
                .text_color(c.text)
                .border_1()
                .border_color(c.border)
                .hover(move |s| s.bg(hover)),
        })
        .child(label)
}

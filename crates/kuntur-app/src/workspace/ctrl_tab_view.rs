//! Ctrl+Tab por uso reciente (Fase 1): mientras se mantiene Ctrl, una ventanita centrada con las
//! sesiones de la usada más recientemente a la más vieja (ícono, nombre, carpeta y si un agente
//! espera); Tab / Shift+Tab mueven la selección, soltar Ctrl va a la elegida y Esc cancela. Un
//! Ctrl+Tab rápido vuelve a la anterior sin que la ventanita llegue a verse. Con Ctrl mantenido
//! solo, las pestañas muestran su número (Ctrl+1…9). Con `ctrl_tab_reciente = false`, Ctrl+Tab
//! sigue el orden de las pestañas como antes. El orden está en `recent_tabs.rs`.

use kuntur_agents::AgentState;

use super::*;
use crate::i18n::{T, t};
use crate::recent_tabs::{RecentOrder, Switcher};

/// Ctrl mantenido este tiempo después de Ctrl+Tab: recién ahí se dibuja la ventanita.
const SHOW_DELAY: Duration = Duration::from_millis(160);
/// Ctrl mantenido solo este tiempo: aparecen los números de las pestañas.
const NUMBERS_DELAY: Duration = Duration::from_millis(550);
const SWITCHER_WIDTH: f32 = 480.0;
const ROW_HEIGHT: f32 = 42.0;

#[derive(Debug, Default)]
pub(super) struct CtrlTabState {
    pub recent: RecentOrder,
    pub switcher: Option<Switcher>,
    /// Números 1–9 sobre las pestañas (Ctrl mantenido solo).
    numbers: bool,
    /// Sube con cada cambio de teclas: el temporizador de una pulsación vieja no enciende nada.
    hold: u64,
    /// Prueba de humo: la ventanita se queda abierta aunque no llegue el soltar Ctrl.
    pinned: bool,
    /// Prueba de humo: sesión que figura con su agente esperando (dato SINTÉTICO).
    pub smoke_waiting: Option<u64>,
}

impl Workspace {
    /// Antes de dibujar: la pestaña activa pasa a ser la más reciente (cubre todos los caminos que
    /// activan una sesión: clic, Ctrl+1…9, paleta, panel lateral, agentes…).
    pub(super) fn note_recent_tab(&mut self) {
        if let Some(id) = self.sessions.active_id() {
            self.ctrl_tab.recent.touch(id);
        }
    }

    pub(super) fn open_session_ids(&self) -> Vec<u64> {
        self.sessions.iter().map(|e| e.id).collect()
    }

    /// Antes de cerrar `id`: si es la activa y Ctrl+Tab va por uso reciente, la sesión usada antes
    /// (a la que se vuelve en vez de a la vecina).
    pub(super) fn successor_after_close(&self, id: u64) -> Option<u64> {
        // 0.9.0: en una división, la vecina.
        if self.sessions.active_id() == Some(id)
            && let Some(near) = self.split_panes(id).into_iter().find(|&p| p != id)
        {
            return Some(near);
        }
        if !self.settings.ctrl_tab_reciente || self.sessions.active_id() != Some(id) {
            return None;
        }
        let open: Vec<u64> = self.open_session_ids().into_iter().filter(|&x| x != id).collect();
        self.ctrl_tab.recent.previous(&open, Some(id))
    }

    /// Después de cerrar `id`: se olvida y se activa `next` (ver `successor_after_close`).
    pub(super) fn forget_closed_tab(&mut self, id: u64, next: Option<u64>) {
        self.ctrl_tab.recent.remove(id);
        if let Some(s) = self.ctrl_tab.switcher.as_mut() {
            s.forget(id);
            if s.order.len() < 2 {
                self.ctrl_tab.switcher = None;
            }
        }
        if let Some(next) = next {
            self.sessions.activate(next);
        }
    }

    /// Ctrl+Tab (`backwards` = con Shift).
    pub(super) fn ctrl_tab(&mut self, backwards: bool, window: &mut Window, cx: &mut Context<Self>) {
        if !self.settings.ctrl_tab_reciente {
            self.cycle(!backwards, window, cx);
            return;
        }
        if let Some(s) = self.ctrl_tab.switcher.as_mut() {
            s.step(if backwards { -1 } else { 1 });
            cx.notify();
            return;
        }
        let order = self.ctrl_tab.recent.order(&self.open_session_ids());
        let Some(switcher) = Switcher::open(order, backwards) else {
            return;
        };
        self.ctrl_tab.switcher = Some(switcher);
        // Un temporizador de una sola vez (no un sondeo): si Ctrl sigue apretado, se dibuja.
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(SHOW_DELAY).await;
            let _ = this.update(cx, |w, cx| {
                if let Some(s) = w.ctrl_tab.switcher.as_mut().filter(|s| !s.visible) {
                    s.visible = true;
                    cx.notify();
                }
            });
        })
        .detach();
    }

    /// Va a la sesión elegida y cierra la ventanita.
    fn commit_switcher(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(s) = self.ctrl_tab.switcher.take() else {
            return;
        };
        if let Some(id) = s.chosen() {
            self.activate(id, window, cx);
        }
        cx.notify();
    }

    fn hide_tab_numbers(&mut self, cx: &mut Context<Self>) {
        self.ctrl_tab.hold = self.ctrl_tab.hold.wrapping_add(1);
        if self.ctrl_tab.numbers {
            self.ctrl_tab.numbers = false;
            cx.notify();
        }
    }

    /// Primera parada del teclado: cualquier tecla apaga los números de las pestañas; con la
    /// ventanita abierta, Tab / flechas mueven, Enter va y Esc cancela (todo se queda aquí).
    pub(super) fn ctrl_tab_key(&mut self, ev: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) -> bool {
        self.hide_tab_numbers(cx);
        let Some(s) = self.ctrl_tab.switcher.as_mut() else {
            return false;
        };
        let m = ev.keystroke.modifiers;
        match ev.keystroke.key.as_str() {
            "tab" => s.step(if m.shift { -1 } else { 1 }),
            "down" | "right" => s.step(1),
            "up" | "left" => s.step(-1),
            "escape" => self.ctrl_tab.switcher = None,
            "enter" => self.commit_switcher(window, cx),
            // Sin Ctrl (se perdió el soltar): cuenta como soltarlo.
            _ if !m.control => self.commit_switcher(window, cx),
            _ => {}
        }
        cx.notify();
        true
    }

    /// Cambio de Shift/Ctrl/Alt (`on_modifiers_changed` de la raíz): soltar Ctrl elige; Ctrl
    /// mantenido solo muestra los números de las pestañas después de un momento.
    pub(super) fn on_ctrl_modifiers(
        &mut self,
        ev: &ModifiersChangedEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let m = ev.modifiers;
        if self.ctrl_tab.pinned {
            return;
        }
        if !m.control {
            self.hide_tab_numbers(cx);
            self.commit_switcher(window, cx);
            return;
        }
        if m.shift || m.alt || m.platform {
            self.hide_tab_numbers(cx);
            return;
        }
        if self.ctrl_tab.numbers || self.sessions.iter().nth(1).is_none() {
            return;
        }
        self.ctrl_tab.hold = self.ctrl_tab.hold.wrapping_add(1);
        let hold = self.ctrl_tab.hold;
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(NUMBERS_DELAY).await;
            let _ = this.update(cx, |w, cx| {
                if w.ctrl_tab.hold == hold {
                    w.ctrl_tab.numbers = true;
                    cx.notify();
                }
            });
        })
        .detach();
    }

    /// La ventana perdió el foco: el soltar Ctrl ya no llega, así que se cancela todo.
    pub(super) fn ctrl_tab_blur(&mut self, cx: &mut Context<Self>) {
        if self.ctrl_tab.pinned {
            return;
        }
        self.hide_tab_numbers(cx);
        self.ctrl_tab.switcher = None;
    }

    /// Número (1–9) que se dibuja sobre la pestaña `index` mientras se mantiene Ctrl.
    pub(super) fn tab_number_chip(&self, index: usize) -> Option<Div> {
        let showing = self.ctrl_tab.numbers || self.ctrl_tab.switcher.as_ref().is_some_and(|s| s.visible);
        if !showing || index >= 9 {
            return None;
        }
        let c = &self.colors;
        Some(
            div()
                .absolute()
                .left(px(6.))
                .top(relative(0.5))
                .mt(px(-9.))
                .size(px(18.))
                .rounded(px(5.))
                .flex()
                .items_center()
                .justify_center()
                .bg(c.accent)
                .text_color(c.on_accent)
                .text_size(px(11.))
                .font_weight(FontWeight::SEMIBOLD)
                .child((index + 1).to_string()),
        )
    }

    /// Estado del agente de la sesión para la ventanita (con el sintético de la prueba de humo).
    pub(super) fn switcher_state(&self, id: u64, cx: &App) -> Option<AgentState> {
        if self.ctrl_tab.smoke_waiting == Some(id) {
            return Some(AgentState::Waiting);
        }
        self.exact_session_state(id, cx)
    }

    /// Carpeta de la sesión para mostrar (la remota con su conexión).
    pub(super) fn session_folder(&self, id: u64, cx: &App) -> Option<String> {
        let e = self.sessions.get(id)?;
        let cwd = e.value.view.read(cx).cwd()?;
        Some(match self.remote_label(id) {
            Some(r) => format!("{r}:{}", cwd.display()),
            None => kuntur_files::display_path(&cwd, self.home.as_deref()),
        })
    }

    fn render_switcher_row(&self, index: usize, id: u64, selected: bool, cx: &mut Context<Self>) -> AnyElement {
        let c = &self.colors;
        let hover = c.hover;
        let icon = self.tab_icon_of(id, self.remote_label(id).is_some());
        let folder = self.session_folder(id, cx);
        let state = self.switcher_state(id, cx);
        let status = state.map(|s| match s {
            AgentState::Waiting => (t(T::SwitcherWaiting), c.warn),
            AgentState::Working => (t(T::SwitcherWorking), c.accent),
        });
        h_flex()
            .id(("ctrl-tab-row", id))
            .relative()
            .h(px(ROW_HEIGHT))
            .px(px(10.))
            .gap(px(10.))
            .items_center()
            .rounded(px(7.))
            .cursor_pointer()
            .map(|this| {
                if selected {
                    this.bg(c.accent.opacity(0.18)).text_color(c.text)
                } else {
                    this.text_color(c.muted).hover(move |s| s.bg(hover))
                }
            })
            .on_click(cx.listener(move |this, _, window, cx| {
                this.ctrl_tab.switcher = None;
                this.ctrl_tab.pinned = false;
                this.activate(id, window, cx);
            }))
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
                            .text_color(c.text)
                            .when(selected, |this| this.font_weight(FontWeight::MEDIUM))
                            .child(self.tab_label(id, cx)),
                    )
                    .when_some(folder, |this, f| {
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
            .when_some(status, |this, (label, color)| {
                this.child(
                    h_flex()
                        .flex_shrink_0()
                        .gap(px(5.))
                        .items_center()
                        .text_size(px(11.5))
                        .text_color(color)
                        .child(div().size(px(7.)).rounded_full().bg(color))
                        .child(label),
                )
            })
            .when(index == 0, |this| {
                this.child(
                    div()
                        .flex_shrink_0()
                        .text_size(px(11.))
                        .text_color(c.muted)
                        .child(t(T::SwitcherCurrent)),
                )
            })
            .into_any_element()
    }

    /// La ventanita, centrada sobre la ventana.
    pub(super) fn render_ctrl_tab(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let s = self.ctrl_tab.switcher.as_ref().filter(|s| s.visible)?;
        let c = &self.colors;
        let rows: Vec<AnyElement> = s
            .order
            .iter()
            .enumerate()
            .map(|(i, &id)| self.render_switcher_row(i, id, i == s.selected, cx))
            .collect();
        let header = h_flex()
            .px(px(14.))
            .pt(px(11.))
            .pb(px(5.))
            .gap(px(10.))
            .items_center()
            .child(
                div()
                    .text_size(px(12.))
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(c.text)
                    .child(t(T::SwitcherTitle)),
            )
            .child(div().flex_1())
            .child(div().text_size(px(11.)).text_color(c.muted).child(t(T::SwitcherHint)));
        let panel = v_flex()
            .id("ctrl-tab")
            .w(px(SWITCHER_WIDTH))
            .max_w(relative(0.9))
            .bg(c.popover)
            .border_1()
            .border_color(c.border)
            .rounded(px(10.))
            .shadow(crate::motion::popover_shadow(c.light))
            .overflow_hidden()
            .occlude()
            .font_family(self.ui_font.clone())
            .text_size(px(UI_TEXT))
            .child(header)
            .child(v_flex().p(px(6.)).gap(px(2.)).children(rows));
        Some(
            deferred(
                div()
                    .absolute()
                    .top(TITLE_BAR_HEIGHT)
                    .left_0()
                    .right_0()
                    .bottom_0()
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(panel),
            )
            .with_priority(3)
            .into_any_element(),
        )
    }

    /// Prueba de humo (`KUNTUR_SMOKE_CTRL_TAB`): con 3 o más sesiones, las activa en otro orden que
    /// el de las pestañas (2, 4, 1), marca la tercera como "esperando" (SINTÉTICO) y deja la
    /// ventanita abierta y quieta para la captura.
    pub(super) fn smoke_ctrl_tab(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if std::env::var_os("KUNTUR_SMOKE_CTRL_TAB").is_none() {
            return;
        }
        self.config_path = None;
        cx.spawn_in(window, async move |this, cx| {
            cx.background_executor().timer(Duration::from_millis(3_500)).await;
            let _ = this.update_in(cx, |w, window, cx| {
                let ids = w.open_session_ids();
                for i in [1, 3, 0] {
                    if let Some(&id) = ids.get(i) {
                        w.activate(id, window, cx);
                        w.note_recent_tab();
                    }
                }
                w.ctrl_tab.smoke_waiting = ids.get(2).copied();
                w.ctrl_tab.pinned = true;
                let order = w.ctrl_tab.recent.order(&ids);
                w.ctrl_tab.switcher = Switcher::open(order, false).map(|mut s| {
                    s.visible = true;
                    s
                });
                cx.notify();
            });
        })
        .detach();
    }
}

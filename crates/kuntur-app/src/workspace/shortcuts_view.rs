//! Fase 3 · Hoja de atajos (Ctrl+/ o "Ver todos" en la bienvenida): todos los atajos agrupados en
//! dos columnas, con un buscador (escribir filtra por lo que hace o por las teclas). Esc o Ctrl+/
//! la cierran. Se achica con la ventana y se desplaza por dentro. La lista está en
//! `crate::shortcut_sheet`.

use super::*;
use crate::i18n::{T, current, t, tr};
use crate::shortcut_sheet::{self, Group};

const SHEET_WIDTH: f32 = 720.0;
const SHEET_TOP: f32 = 48.0;
const SEARCH_H: f32 = 48.0;
const LIST_PREF: f32 = 520.0;

#[derive(Default)]
pub(super) struct ShortcutsState {
    pub(super) open: bool,
    query: String,
}

/// ¿Es Ctrl+/? (En teclados donde "/" va con Shift, como el español, también Ctrl+Shift+7.)
pub(super) fn is_sheet_key(ev: &KeyDownEvent) -> bool {
    let ks = &ev.keystroke;
    let m = ks.modifiers;
    if !m.control || m.alt || m.platform {
        return false;
    }
    ks.key == "/" || (m.shift && ks.key == "7") || ks.key_char.as_deref() == Some("/")
}

impl Workspace {
    pub(super) fn open_shortcuts(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.palette = None;
        self.overview = None;
        self.inbox.open = false;
        self.settings_panel.open = false;
        self.shortcuts.open = true;
        self.shortcuts.query.clear();
        window.focus(&self.focus, cx);
        cx.notify();
    }

    fn close_shortcuts(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.shortcuts.open = false;
        self.focus_active(window, cx);
        cx.notify();
    }

    pub(super) fn toggle_shortcuts(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.shortcuts.open {
            self.close_shortcuts(window, cx);
        } else {
            self.open_shortcuts(window, cx);
        }
    }

    /// Teclado con la hoja abierta: todo se queda en ella. `true` si estaba abierta.
    pub(super) fn shortcuts_key(&mut self, ev: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) -> bool {
        if !self.shortcuts.open {
            return false;
        }
        if is_sheet_key(ev) {
            self.close_shortcuts(window, cx);
            return true;
        }
        let ks = &ev.keystroke;
        let m = ks.modifiers;
        let q = &mut self.shortcuts.query;
        match ks.key.as_str() {
            "escape" if !q.is_empty() => q.clear(),
            "escape" => {
                self.close_shortcuts(window, cx);
                return true;
            }
            "backspace" if m.control => q.clear(),
            "backspace" => {
                q.pop();
            }
            // AltGr llega como Ctrl+Alt: también escribe.
            _ if !m.control || m.alt => {
                if let Some(text) = ks.key_char.as_deref()
                    && q.chars().count() < 40
                {
                    q.extend(text.chars().filter(|c| !c.is_control()));
                }
            }
            _ => {}
        }
        cx.notify();
        true
    }

    fn render_shortcut_group(&self, group: Group, items: &[shortcut_sheet::Shortcut]) -> Div {
        let c = &self.colors;
        let lang = current();
        v_flex()
            .gap(px(1.))
            .child(
                div()
                    .px(px(8.))
                    .pt(px(10.))
                    .pb(px(4.))
                    .text_size(px(10.5))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(c.muted)
                    .child(tr(lang, group.title()).to_uppercase()),
            )
            .children(items.iter().map(|s| {
                h_flex()
                    .h(px(28.))
                    .px(px(8.))
                    .gap(px(10.))
                    .items_center()
                    .rounded(px(6.))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .whitespace_nowrap()
                            .overflow_hidden()
                            .text_ellipsis()
                            .child(tr(lang, s.what)),
                    )
                    .child(super::palette_view::key_chip(s.keys.label(lang), c.border, c.text))
            }))
    }

    pub(super) fn render_shortcuts(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        if !self.shortcuts.open {
            return None;
        }
        let c = &self.colors;
        let q = &self.shortcuts.query;
        let groups = shortcut_sheet::filtered(q, current());
        // Dos columnas: los grupos se reparten para que queden parejas.
        let (mut left, mut right) = (Vec::new(), Vec::new());
        let (mut hl, mut hr) = (0usize, 0usize);
        for (g, items) in &groups {
            if hl <= hr {
                hl += items.len() + 1;
                left.push(self.render_shortcut_group(*g, items));
            } else {
                hr += items.len() + 1;
                right.push(self.render_shortcut_group(*g, items));
            }
        }
        // + 24: el borde, el relleno de la lista y la línea de estado de abajo, que no se tapa.
        let fit = crate::fit::fit(self.viewport_h, SHEET_TOP, SEARCH_H + 24., LIST_PREF);
        let body = if groups.is_empty() {
            div()
                .py(px(22.))
                .text_center()
                .text_color(c.muted)
                .child(t(T::KeysNone))
                .into_any_element()
        } else {
            h_flex()
                .items_start()
                .gap(px(16.))
                .child(v_flex().flex_1().min_w_0().children(left))
                .child(v_flex().flex_1().min_w_0().children(right))
                .into_any_element()
        };
        let caret = div().w(px(2.)).h(px(18.)).flex_shrink_0().rounded(px(1.)).bg(c.accent);
        let field = h_flex()
            .h(px(SEARCH_H))
            .flex_shrink_0()
            .px(px(16.))
            .gap(px(10.))
            .items_center()
            .border_b_1()
            .border_color(c.border)
            .child(Icon::new(IconName::Keyboard).size(px(18.)).text_color(c.muted))
            .child(
                h_flex()
                    .flex_1()
                    .min_w_0()
                    .items_center()
                    .text_size(px(15.))
                    .map(|this| {
                        if q.is_empty() {
                            this.child(caret)
                                .child(div().ml(px(2.)).text_color(c.muted).child(t(T::KeysSearch)))
                        } else {
                            this.child(div().text_color(c.text).child(q.clone())).child(caret)
                        }
                    }),
            )
            .child(
                div()
                    .text_size(px(13.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(t(T::KeyShortcuts)),
            )
            .child(super::palette_view::key_chip("Esc", c.border, c.muted));
        let panel = v_flex()
            .id("shortcuts")
            .track_focus(&self.focus)
            .w(px(SHEET_WIDTH))
            .max_w(relative(0.94))
            .bg(c.popover)
            .border_1()
            .border_color(c.border)
            .rounded(px(14.))
            .shadow(crate::motion::popover_shadow(c.light))
            .overflow_hidden()
            .occlude()
            .font_family(self.ui_font.clone())
            .text_size(px(UI_TEXT))
            .text_color(c.text)
            .child(field)
            .child(
                div()
                    .id("shortcuts-list")
                    .max_h(px(fit.list_max))
                    .overflow_y_scroll()
                    .px(px(10.))
                    .pb(px(10.))
                    .child(body),
            );
        let dim = black().opacity(if c.light { 0.08 } else { 0.25 });
        Some(
            deferred(
                div()
                    .id("shortcuts-backdrop")
                    .absolute()
                    .top(TITLE_BAR_HEIGHT)
                    .left_0()
                    .right_0()
                    .bottom_0()
                    .flex()
                    .items_start()
                    .justify_center()
                    .pt(px(fit.top))
                    .bg(dim)
                    .occlude()
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|this, _, window, cx| this.close_shortcuts(window, cx)),
                    )
                    .child(crate::motion::appear(panel, "shortcuts-appear")),
            )
            .with_priority(1)
            .into_any_element(),
        )
    }

    /// Prueba de humo (`KUNTUR_SMOKE_SHORTCUTS`): la hoja abierta, con ese texto en el buscador.
    pub(super) fn smoke_shortcuts(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Ok(query) = std::env::var("KUNTUR_SMOKE_SHORTCUTS") else {
            return;
        };
        self.config_path = None;
        cx.spawn_in(window, async move |this, cx| {
            cx.background_executor().timer(Duration::from_millis(2_500)).await;
            let _ = this.update_in(cx, |w, window, cx| {
                w.open_shortcuts(window, cx);
                w.shortcuts.query = query.trim().to_string();
            });
        })
        .detach();
    }
}

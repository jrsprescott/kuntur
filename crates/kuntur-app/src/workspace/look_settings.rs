//! Apariencia de la 0.9.0 en Configuración: opciones con dibujo (estilo de pestaña, pareja de letra y
//! dónde se ve el uso) y la transparencia del vidrio.

use super::settings_view::Row;
use super::*;
use crate::i18n::{T, t};

/// Estilos de pestaña y sitios del uso, en el orden de sus tarjetas.
pub(super) const TAB_STYLES: [TabStyle; 4] = [TabStyle::Halo, TabStyle::Pill, TabStyle::Joined, TabStyle::AgentColor];
pub(super) const USAGE_PLACES: [UsagePlace; 2] = [UsagePlace::Top, UsagePlace::Bottom];

/// Paso de la transparencia del vidrio y cuántos hay de 0 a 100.
const GLASS_STEP: u8 = 5;
const GLASS_STEPS: u8 = 100 / GLASS_STEP;
/// Alto del dibujo de una opción.
const SKETCH_H: f32 = 58.0;

/// Una opción con dibujo.
struct Choice {
    label: SharedString,
    current: bool,
    sketch: AnyElement,
}

type Pick = fn(&mut Workspace, usize, &mut Context<Workspace>);

impl Workspace {
    /// Enter / ←→ en una fila de este archivo.
    pub(super) fn change_look(&mut self, row: Row, forward: bool, cx: &mut Context<Self>) {
        match row {
            Row::Glass => {
                let now = self.settings.glass;
                let next = if forward {
                    now.saturating_add(GLASS_STEP)
                } else {
                    now.saturating_sub(GLASS_STEP)
                };
                self.set_glass(next, cx);
            }
            Row::TabStyle => {
                self.settings.tab_style = crate::keynav::cycle(&TAB_STYLES, self.settings.tab_style, forward);
                self.persist();
            }
            Row::FontPair => self.cycle_font_pair(forward, cx),
            Row::UsagePlace => {
                self.settings.usage_place = crate::keynav::cycle(&USAGE_PLACES, self.settings.usage_place, forward);
                self.persist();
            }
            Row::Marquee => {
                self.settings.marquesina = !self.settings.marquesina;
                self.persist();
            }
            _ => {}
        }
    }

    /// Fila con sus opciones como tarjetas: el dibujo arriba y el nombre abajo; la actual, con el
    /// borde del acento.
    fn choice_row(&self, row: Row, choices: Vec<Choice>, pick: Pick, cx: &mut Context<Self>) -> AnyElement {
        let c = &self.colors;
        let marked = self.settings_panel.keyboard_on(row);
        let (label, hint) = row.texts();
        let cards = choices.into_iter().enumerate().map(|(i, choice)| {
            let hover = c.hover;
            v_flex()
                .id(SharedString::from(format!("choice-{}-{i}", row.index())))
                .flex_1()
                .min_w_0()
                .gap(px(8.))
                .p(px(10.))
                .rounded(px(10.))
                .bg(c.card)
                .border_1()
                .border_color(if choice.current { c.accent } else { c.border })
                .cursor_pointer()
                .hover(move |s| s.bg(hover))
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.settings_panel.select(row);
                    pick(this, i, cx);
                    cx.notify();
                }))
                .child(div().h(px(SKETCH_H)).w_full().overflow_hidden().child(choice.sketch))
                .child(
                    h_flex()
                        .gap(px(7.))
                        .items_center()
                        .child(radio(c, choice.current))
                        .child(
                            div()
                                .min_w_0()
                                .overflow_hidden()
                                .text_ellipsis()
                                .whitespace_nowrap()
                                .text_size(px(12.))
                                .when(choice.current, |d| d.font_weight(FontWeight::MEDIUM))
                                .child(choice.label),
                        ),
                )
        });
        v_flex()
            .px(px(16.))
            .py(px(12.))
            .gap(px(10.))
            .when(marked, |d| d.bg(c.hover))
            .child(
                v_flex()
                    .gap(px(2.))
                    .child(div().child(t(label)))
                    .children(hint.map(|h| div().text_size(px(12.)).text_color(c.muted).child(t(h)))),
            )
            .child(h_flex().w_full().gap(px(10.)).children(cards))
            .into_any_element()
    }

    /// Los cuatro estilos de pestaña, cada uno dibujado con los colores del tema.
    pub(super) fn tab_style_row(&self, cx: &mut Context<Self>) -> AnyElement {
        let choices = TAB_STYLES
            .iter()
            .zip([T::TabHalo, T::TabPill, T::TabJoined, T::TabAgentColor])
            .map(|(&style, label)| Choice {
                label: t(label).into(),
                current: self.settings.tab_style == style,
                sketch: self.tab_sketch(style),
            })
            .collect();
        let pick: Pick = |this, i, _| {
            if let Some(&style) = TAB_STYLES.get(i) {
                this.settings.tab_style = style;
                this.persist();
            }
        };
        self.choice_row(Row::TabStyle, choices, pick, cx)
    }

    /// Dos pestañas (la primera, activa) sobre un trozo de terminal.
    fn tab_sketch(&self, style: TabStyle) -> AnyElement {
        let c = &self.colors;
        let agent = |id: &str| side_panel::brand(self.catalog.get(id).map_or(0x8a_8f98, |a| a.color));
        let (first, second) = (agent("claude"), agent("codex"));
        let tab = |color: Hsla, active: bool| {
            h_flex()
                .h(px(24.))
                .px(px(8.))
                .gap(px(6.))
                .items_center()
                .child(div().size(px(8.)).flex_shrink_0().rounded_full().bg(color))
                .child(
                    div()
                        .w(px(if active { 34. } else { 28. }))
                        .h(px(4.))
                        .rounded_full()
                        .bg(c.text.opacity(if active { 0.85 } else { 0.35 })),
                )
        };
        let active = title_bar::tab_look(tab(first, true), style, first, c);
        let tabs = h_flex()
            .items_center()
            .gap(px(4.))
            .child(active)
            .child(tab(second, false));
        let joined = style == TabStyle::Joined;
        v_flex()
            .w_full()
            .h_full()
            .justify_center()
            .when(!joined, |d| d.gap(px(6.)))
            .child(match style {
                TabStyle::Pill => h_flex().child(title_bar::tab_track(tabs.p(px(2.)), c)),
                // Dentro de la parte recta de la tarjeta de abajo.
                TabStyle::Joined => tabs.pl(px(8.)),
                TabStyle::Halo | TabStyle::AgentColor => tabs,
            })
            .child(div().w_full().h(px(18.)).rounded(px(5.)).bg(c.terminal))
            .into_any_element()
    }

    /// Las parejas de letra, cada una escrita con sus fuentes.
    pub(super) fn font_pair_row(&self, cx: &mut Context<Self>) -> AnyElement {
        let c = &self.colors;
        let current = self.font_pair();
        let choices = crate::fonts::PAIRS
            .iter()
            .enumerate()
            .map(|(i, &(ui, mono))| Choice {
                label: format!("{ui} + {mono}").into(),
                current: current == Some(i),
                sketch: v_flex()
                    .h_full()
                    .justify_center()
                    .gap(px(4.))
                    .whitespace_nowrap()
                    .child(
                        div()
                            .font_family(ui)
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_size(px(15.))
                            .child(t(T::FontPairSample)),
                    )
                    .child(
                        div()
                            .font_family(mono)
                            .text_size(px(12.5))
                            .text_color(c.muted)
                            .child("let total = 0;"),
                    )
                    .into_any_element(),
            })
            .collect();
        let pick: Pick = |this, i, cx| {
            if let Some(&(ui, mono)) = crate::fonts::PAIRS.get(i) {
                this.set_font_pair(ui, mono, cx);
            }
        };
        self.choice_row(Row::FontPair, choices, pick, cx)
    }

    /// La pareja en uso, si las dos fuentes son de la misma.
    fn font_pair(&self) -> Option<usize> {
        crate::fonts::PAIRS
            .iter()
            .position(|&(ui, mono)| self.ui_font.eq_ignore_ascii_case(ui) && self.mono_font.eq_ignore_ascii_case(mono))
    }

    /// ← / → en "Letra": la pareja anterior o siguiente.
    pub(super) fn cycle_font_pair(&mut self, forward: bool, cx: &mut Context<Self>) {
        let now = self.font_pair().unwrap_or(0);
        let all = crate::fonts::PAIRS;
        let (ui, mono) = crate::keynav::cycle(&all, all[now], forward);
        self.set_font_pair(ui, mono, cx);
    }

    /// Dónde se ven los límites: arriba en la barra o abajo a la izquierda.
    pub(super) fn usage_place_row(&self, cx: &mut Context<Self>) -> AnyElement {
        let c = &self.colors;
        let choices = USAGE_PLACES
            .iter()
            .zip([T::UsageTop, T::UsageBottom])
            .map(|(&place, label)| Choice {
                label: t(label).into(),
                current: self.settings.usage_place == place,
                sketch: usage_sketch(c, place),
            })
            .collect();
        let pick: Pick = |this, i, _| {
            if let Some(&place) = USAGE_PLACES.get(i) {
                this.settings.usage_place = place;
                this.persist();
            }
        };
        self.choice_row(Row::UsagePlace, choices, pick, cx)
    }

    /// Transparencia del vidrio: una barra que se arrastra o se toca, de 5 en 5.
    pub(super) fn glass_row(&self, cx: &mut Context<Self>) -> AnyElement {
        let c = &self.colors;
        let enabled = !self.row_disabled(Row::Glass);
        let value = self.settings.glass;
        let fraction = f32::from(value) / 100.0;
        // Franjas que reciben el mouse, una por paso, centradas en su valor.
        let cells = (0..=GLASS_STEPS).map(|n| {
            let glass = n * GLASS_STEP;
            div()
                .id(("glass-step", usize::from(n)))
                .h_full()
                .map(|d| {
                    if n == 0 || n == GLASS_STEPS {
                        d.w(relative(0.5 / f32::from(GLASS_STEPS)))
                    } else {
                        d.flex_1()
                    }
                })
                .when(enabled, |d| {
                    d.cursor_pointer()
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(move |this, _, _, cx| {
                                this.settings_panel.select(Row::Glass);
                                this.set_glass(glass, cx);
                            }),
                        )
                        .on_mouse_move(cx.listener(move |this, ev: &MouseMoveEvent, _, cx| {
                            if ev.dragging() {
                                this.set_glass(glass, cx);
                            }
                        }))
                })
        });
        let control = h_flex()
            .flex_shrink_0()
            .gap(px(12.))
            .items_center()
            .child(
                div()
                    .relative()
                    .w(px(200.))
                    .h(px(20.))
                    .child(
                        div()
                            .absolute()
                            .top(px(8.))
                            .w_full()
                            .h(px(4.))
                            .rounded_full()
                            .bg(c.text.opacity(0.2)),
                    )
                    .child(
                        div()
                            .absolute()
                            .top(px(8.))
                            .w(relative(fraction))
                            .h(px(4.))
                            .rounded_full()
                            .bg(c.accent),
                    )
                    .child(
                        div()
                            .absolute()
                            .top(px(3.))
                            .left(relative(fraction))
                            .ml(px(-7.))
                            .size(px(14.))
                            .rounded_full()
                            .bg(gpui_kit::white())
                            .border_1()
                            .border_color(gpui_kit::black().opacity(0.12)),
                    )
                    .child(h_flex().absolute().inset_0().children(cells)),
            )
            .child(
                div()
                    .w(px(40.))
                    .text_right()
                    .text_size(px(12.))
                    .child(format!("{value} %")),
            )
            .into_any_element();
        self.setting_row(Row::Glass, None, control, cx)
    }
}

/// Círculo de opción: con un visto en el acento si es la actual.
fn radio(c: &UiColors, on: bool) -> Div {
    div()
        .size(px(14.))
        .flex_shrink_0()
        .rounded_full()
        .border_1()
        .flex()
        .items_center()
        .justify_center()
        .map(|d| {
            if on {
                d.border_color(c.accent)
                    .child(Icon::new(IconName::Check).size(px(9.)).text_color(c.accent))
            } else {
                d.border_color(c.muted)
            }
        })
}

/// Ventana en miniatura con las dos barritas de uso arriba o abajo a la izquierda.
fn usage_sketch(c: &UiColors, place: UsagePlace) -> AnyElement {
    let bar = |color: Hsla, used: f32| {
        h_flex()
            .gap(px(4.))
            .items_center()
            .child(div().size(px(6.)).rounded_full().bg(color))
            .child(
                div()
                    .w(px(24.))
                    .h(px(3.))
                    .rounded_full()
                    .bg(c.text.opacity(0.2))
                    .child(div().h_full().rounded_full().w(relative(used)).bg(color)),
            )
    };
    let top = place == UsagePlace::Top;
    let bars = || [bar(c.ok, 0.42), bar(c.warn, 0.81)];
    v_flex()
        .size_full()
        .rounded(px(6.))
        .border_1()
        .border_color(c.border)
        .bg(c.terminal)
        .child(
            h_flex()
                .h(px(14.))
                .px(px(6.))
                .gap(px(8.))
                .items_center()
                .justify_end()
                .border_b_1()
                .border_color(c.border)
                .when(top, |d| d.children(bars())),
        )
        .child(
            v_flex()
                .flex_1()
                .w(relative(0.3))
                .p(px(6.))
                .gap(px(5.))
                .justify_end()
                .border_r_1()
                .border_color(c.border)
                .when(!top, |d| d.children(bars())),
        )
        .into_any_element()
}

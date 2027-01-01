//! Lo de ahora mismo en la página "Uso de agentes": los límites de cada agente y quién espera al
//! usuario. No depende del historial: se ve aunque todavía se esté leyendo.

use kuntur_usage::codex::Limits;

use super::usage_card::{UsageCard, bar, date_text, level_color, no_data_text, pct_text, time_text};
use super::usage_view::section;
use super::*;
use crate::agents_panel::RingLevel;
use crate::i18n::{T, t};

/// Ancho de la tarjeta "Te necesitan" (el mismo que la de agentes, más abajo).
const NEEDS_WIDTH: f32 = 320.0;
/// Agentes que se listan como mucho; el resto está en la bandeja.
const MAX_NEEDS: usize = 4;

/// El porcentaje más alto de las dos ventanas: el que decide el aviso.
fn worst_pct(limits: &Limits) -> Option<f64> {
    [limits.primary_pct, limits.secondary_pct]
        .into_iter()
        .flatten()
        .filter(|p| p.is_finite())
        .max_by(f64::total_cmp)
}

impl Workspace {
    /// Límites a la izquierda y, a la derecha, los agentes que esperan.
    pub(super) fn render_usage_now(&self, cx: &mut Context<Self>) -> Div {
        h_flex()
            .flex_shrink_0()
            .items_stretch()
            .gap(px(12.))
            .child(self.render_limits_now())
            .child(self.render_needs_you(cx))
    }

    fn render_limits_now(&self) -> Div {
        let c = &self.colors;
        let cards: Vec<Div> = self
            .installed
            .iter()
            .filter_map(|id| self.usage_card(id))
            .filter(|card| matches!(card.usage, Some(AgentKind::ClaudeCode | AgentKind::Codex)))
            .map(|card| limit_card(c, &card))
            .collect();
        let empty = cards.is_empty();
        h_flex()
            .flex_1()
            .min_w_0()
            .items_stretch()
            .gap(px(12.))
            .children(cards)
            .when(empty, |this| {
                this.child(
                    section(c, t(T::UsageLimits), None)
                        .flex_1()
                        .child(note(c, t(T::UsageNoLimits))),
                )
            })
    }

    fn render_needs_you(&self, cx: &mut Context<Self>) -> Div {
        let c = &self.colors;
        let hover = c.hover;
        let waiting: Vec<_> = self.agent_rows(cx).into_iter().filter(AgentRow::needs_user).collect();
        let total = waiting.len();
        let count = (total > 0).then(|| {
            div()
                .text_size(px(12.))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(c.warn)
                .child(total.to_string())
                .into_any_element()
        });
        let rows = waiting.into_iter().take(MAX_NEEDS).enumerate().map(|(i, row)| {
            let session = row.session_id;
            h_flex()
                .id(("needs-you", i))
                .gap(px(10.))
                .items_center()
                .mx(px(-6.))
                .px(px(6.))
                .py(px(4.))
                .rounded(px(7.))
                .cursor_pointer()
                .hover(move |s| s.bg(hover))
                .on_click(cx.listener(move |this, _, window, cx| this.activate(session, window, cx)))
                .child(self.agent_badge(&row.agent, 22., 6.))
                .child(
                    v_flex()
                        .flex_1()
                        .min_w_0()
                        .child(one_line(row.name().to_string()).text_size(px(12.5)).text_color(c.text))
                        .child(one_line(row.place()).text_size(px(11.5)).text_color(c.muted)),
                )
                .child(
                    div()
                        .flex_shrink_0()
                        .text_size(px(11.5))
                        .text_color(c.warn)
                        .child(row.state_label()),
                )
        });
        section(c, t(T::UsageNeedsYou), count)
            .w(px(NEEDS_WIDTH))
            .when(total == 0, |this| this.child(note(c, t(T::UsageNobodyWaits))))
            .child(v_flex().gap(px(2.)).children(rows))
            .when(total > MAX_NEEDS, |this| {
                this.child(
                    div()
                        .id("needs-more")
                        .cursor_pointer()
                        .text_size(px(11.5))
                        .text_color(c.accent)
                        .on_click(cx.listener(|this, _, window, cx| this.open_inbox(window, cx)))
                        .child(t(T::UsageSeeAll)),
                )
            })
    }
}

/// Texto de una línea con elipsis.
fn one_line(text: String) -> Div {
    div()
        .min_w_0()
        .whitespace_nowrap()
        .overflow_hidden()
        .text_ellipsis()
        .child(text)
}

fn note(c: &UiColors, text: &'static str) -> Div {
    div().text_size(px(12.)).text_color(c.muted).child(text)
}

/// Límites de un agente: la sesión de 5 h y la semana. Cerca del límite, el borde y el aviso toman
/// el color del nivel.
fn limit_card(c: &UiColors, card: &UsageCard) -> Div {
    let worst = card.limits.as_ref().and_then(worst_pct);
    let level = worst.map(|p| RingLevel::from_pct(crate::num::to_f32(p)));
    let (alert, color) = match level {
        Some(RingLevel::Critical) => (Some(T::UsageAlmostOut), c.error),
        Some(RingLevel::High) => (Some(T::UsageNearLimit), c.warn),
        Some(RingLevel::Normal) | None => (None, c.border),
    };
    let header = h_flex()
        .gap(px(8.))
        .items_center()
        .child(side_panel::icon_badge(card.icon, card.letter, card.color, 22., 6.))
        .child(
            one_line(card.name.to_string())
                .flex_1()
                .text_size(px(13.))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(c.text),
        )
        .children(alert.map(|text| {
            div()
                .flex_shrink_0()
                .px(px(7.))
                .py(px(1.))
                .rounded_full()
                .bg(color.opacity(0.14))
                .text_size(px(11.))
                .text_color(color)
                .child(t(text))
        }));
    let body = v_flex().gap(px(12.)).map(|this| match &card.limits {
        Some(l) => this
            .children(l.primary_pct.map(|p| {
                let reset = l.primary_resets_at.map(time_text);
                limit_row(c, t(T::UsageFiveHours), p, reset)
            }))
            .children(l.secondary_pct.map(|p| {
                let reset = l.secondary_resets_at.map(date_text);
                limit_row(c, t(T::UsageWeek), p, reset)
            })),
        None => this.children(no_data_text(card.usage).map(|text| note(c, text))),
    });
    v_flex()
        .flex_1()
        .min_w_0()
        .gap(px(14.))
        .p(px(16.))
        .rounded(px(10.))
        .bg(c.surface_2)
        .border_1()
        .border_color(if alert.is_some() { color.opacity(0.55) } else { color })
        .child(header)
        .child(body)
}

/// Una ventana de límite: nombre, reinicio y porcentaje sobre su barra.
fn limit_row(c: &UiColors, label: &'static str, pct: f64, reset: Option<String>) -> Div {
    let pct = if pct.is_finite() { pct.clamp(0.0, 100.0) } else { 0.0 };
    v_flex()
        .gap(px(6.))
        .child(
            h_flex()
                .gap(px(8.))
                .items_baseline()
                .text_size(px(12.))
                .child(div().text_color(c.text).child(label))
                .child(
                    one_line(reset.map_or_default(|r| format!("{} {r}", t(T::UsageResets))))
                        .flex_1()
                        .text_size(px(11.))
                        .text_color(c.muted),
                )
                .child(
                    div()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(c.text)
                        .child(pct_text(pct)),
                ),
        )
        .child(bar(pct, level_color(pct, c), c))
}

#[cfg(test)]
mod tests {
    // Sin `super::*`: GPUI exporta su propio atributo `test`, que taparía el de Rust.
    use super::{Limits, worst_pct};

    fn limits(primary: Option<f64>, secondary: Option<f64>) -> Limits {
        Limits {
            primary_pct: primary,
            primary_window_mins: None,
            primary_resets_at: None,
            secondary_pct: secondary,
            secondary_window_mins: None,
            secondary_resets_at: None,
            ts: 0,
        }
    }

    #[test]
    fn avisa_la_ventana_mas_gastada() {
        assert_eq!(worst_pct(&limits(Some(10.0), Some(96.0))), Some(96.0));
        assert_eq!(worst_pct(&limits(Some(80.0), None)), Some(80.0));
        assert_eq!(worst_pct(&limits(Some(f64::NAN), Some(5.0))), Some(5.0));
        assert_eq!(worst_pct(&limits(None, None)), None);
    }
}

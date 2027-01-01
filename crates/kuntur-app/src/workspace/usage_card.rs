//! Tarjeta de uso de un agente instalado, al pasar el mouse por su ícono del panel izquierdo: lo
//! que queda de la semana (grande, con barra), cuándo se reinicia, el gráfico de la semana con la
//! proyección al ritmo actual, y la sesión de 5 h. Los datos vienen de `kuntur_usage::LimitsLog`.
//! Debajo (0.6.0), el uso de hoy de los registros locales: tokens, costo estimado, mensajes y
//! modelo; ese no depende de los ganchos.

use jiff::Timestamp;
use jiff::tz::TimeZone;
use kuntur_agents::AgentKind;
use kuntur_usage::WEEK_SECS;
use kuntur_usage::codex::Limits;
use kuntur_usage::limits_log::projected_pct;

use super::side_panel::icon_badge;
use super::*;
use crate::agent_icons::AgentIcon;
use crate::agents_panel::RingLevel;
use crate::usage_format::{compact, usd};
use kuntur_usage::AgentToday;

/// Ancho de la tarjeta.
const CARD_WIDTH: f32 = 272.0;
/// Alto del gráfico de la semana.
const CHART_HEIGHT: f32 = 64.0;
/// Días de la semana, de lunes a domingo (como los numera `jiff`).
const WEEKDAYS: [&str; 7] = ["L", "M", "X", "J", "V", "S", "D"];
const MONTHS: [&str; 12] = [
    "ene", "feb", "mar", "abr", "may", "jun", "jul", "ago", "sep", "oct", "nov", "dic",
];

/// Lo que muestra la tarjeta (una foto: se arma al abrirla).
#[derive(Clone)]
pub(super) struct UsageCard {
    pub(super) name: SharedString,
    pub(super) icon: Option<AgentIcon>,
    pub(super) letter: char,
    pub(super) color: u32,
    /// Qué agente es, para el texto de "sin datos".
    pub(super) usage: Option<AgentKind>,
    /// Límites vigentes (ver `limits_log::current`).
    pub(super) limits: Option<Limits>,
    /// % semanal usado en la ventana actual, en orden.
    pub(super) series: Vec<(i64, f64)>,
    pub(super) now: i64,
    /// Qué hace un clic en el ícono.
    pub(super) action: &'static str,
    pub(super) colors: UiColors,
    /// Uso de hoy (se lee al pasar el mouse; la tarjeta se redibuja al llegar).
    pub(super) today: Entity<super::usage_today::TodayUsage>,
}

impl UsageCard {
    /// La tarjeta como vista del tooltip: se redibuja cuando llega el uso de hoy.
    pub(super) fn view(&self, cx: &mut App) -> AnyView {
        let card = self.clone();
        cx.new(|cx| {
            cx.observe(&card.today, |_, _, cx| cx.notify()).detach();
            card
        })
        .into()
    }
}

impl Render for UsageCard {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let c = &self.colors;
        let header = h_flex()
            .gap(px(8.))
            .items_center()
            .child(icon_badge(self.icon, self.letter, self.color, 22., 6.))
            .child(
                div()
                    .flex_1()
                    .text_size(px(14.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(self.name.clone()),
            )
            .children(
                self.limits
                    .as_ref()
                    .map(|l| div().text_color(c.muted).child(age_text(self.now - l.ts))),
            );

        let today = self.today_section(cx);
        let body = match &self.limits {
            Some(limits) => v_flex()
                .gap(px(10.))
                .children(self.week_section(limits))
                .children(self.session_section(limits))
                .children(today.map(|t| div().pt(px(8.)).border_t_1().border_color(c.border).child(t)))
                .into_any_element(),
            None => v_flex()
                .gap(px(10.))
                .children(today)
                .children(no_data_text(self.usage).map(|t| div().text_size(px(11.)).text_color(c.muted).child(t)))
                .into_any_element(),
        };

        let card = v_flex()
            .w(px(CARD_WIDTH))
            .p(px(12.))
            .gap(px(10.))
            .rounded(px(10.))
            .bg(c.popover)
            .border_1()
            .border_color(c.border)
            .shadow(crate::motion::popover_shadow(c.light))
            .text_size(px(12.))
            .text_color(c.text)
            .child(header)
            .child(body)
            .child(div().text_size(px(11.)).text_color(c.muted).child(self.action));
        crate::motion::appear(card, "usage-card-appear")
    }
}

impl UsageCard {
    /// Uso de hoy de los registros locales (`None` si este agente no tiene registros que Kuntur lea).
    fn today_section(&self, cx: &App) -> Option<AnyElement> {
        let c = &self.colors;
        let kind = self.usage?;
        let state = self.today.read(cx);
        let Some(t) = state.get(kind) else {
            let text = if state.loaded {
                "Sin uso hoy."
            } else {
                "Leyendo el uso de hoy…"
            };
            return Some(div().text_color(c.muted).child(text).into_any_element());
        };
        Some(today_view(t, self.now, c))
    }

    /// La semana: % disponible, barra, usado y reinicio, gráfico y proyección.
    fn week_section(&self, limits: &Limits) -> Option<AnyElement> {
        let c = &self.colors;
        let used = limits.secondary_pct.filter(|p| p.is_finite())?.clamp(0.0, 100.0);
        let available = 100.0 - used;
        let reset = limits
            .secondary_resets_at
            .map(|r| format!("Se reinicia {}", date_text(r)));
        let projection = limits
            .secondary_resets_at
            .and_then(|end| projected_pct(used, end, self.now))
            .map(pace_text);
        let chart = limits.secondary_resets_at.map(|end| self.week_chart(end, used));
        Some(
            v_flex()
                .gap(px(6.))
                .child(
                    h_flex()
                        .gap(px(6.))
                        .items_baseline()
                        .child(
                            div()
                                .text_size(px(30.))
                                .font_weight(FontWeight::MEDIUM)
                                .child(pct_text(available)),
                        )
                        .child(div().text_color(c.muted).child("disponible esta semana")),
                )
                .child(bar(available, level_color(used, c), c))
                .child(
                    h_flex()
                        .justify_between()
                        .text_color(c.muted)
                        .child(format!("{} usado", pct_text(used)))
                        .children(reset),
                )
                .children(chart)
                .children(projection.map(|t| div().text_color(c.muted).child(t)))
                .into_any_element(),
        )
    }

    /// La sesión de 5 h: usado, barra y hora de reinicio.
    fn session_section(&self, limits: &Limits) -> Option<AnyElement> {
        let c = &self.colors;
        let used = limits.primary_pct.filter(|p| p.is_finite())?.clamp(0.0, 100.0);
        let reset = limits
            .primary_resets_at
            .map(|r| format!("se reinicia {}", time_text(r)));
        Some(
            v_flex()
                .gap(px(4.))
                .pt(px(8.))
                .border_t_1()
                .border_color(c.border)
                .child(
                    h_flex()
                        .justify_between()
                        .child(div().font_weight(FontWeight::MEDIUM).child("Sesión de 5 h"))
                        .child(div().text_color(c.muted).child(format!("{} usado", pct_text(used)))),
                )
                .child(bar(used, level_color(used, c), c))
                .children(reset.map(|t| div().text_color(c.muted).child(t)))
                .into_any_element(),
        )
    }

    /// Gráfico de la ventana semanal: una columna por día, el uso hasta ahora (línea llena) y, al
    /// ritmo medio, hasta el reinicio (punteada).
    fn week_chart(&self, end: i64, used_now: f64) -> AnyElement {
        let c = self.colors.clone();
        let start = end - WEEK_SECS;
        let mut points: Vec<(f32, f32)> = self
            .series
            .iter()
            .map(|&(ts, pct)| (week_fraction(ts, start), pct_fraction(pct)))
            .collect();
        let now_x = week_fraction(self.now, start);
        points.push((now_x, pct_fraction(used_now)));
        let projected = projected_pct(used_now, end, self.now).map(pct_fraction);

        let chart = canvas(
            |_, _, _| {},
            move |bounds, (), window, _| {
                let at = |x: f32, y: f32| {
                    point(
                        bounds.origin.x + bounds.size.width * x,
                        bounds.origin.y + bounds.size.height * (1.0 - y),
                    )
                };
                // Columnas de los días y el techo (100 %).
                for day in 1..7 {
                    let x = bounds.origin.x + bounds.size.width * (day as f32 / 7.0);
                    window.paint_quad(fill(
                        Bounds::new(point(x, bounds.origin.y), size(px(1.), bounds.size.height)),
                        c.border.opacity(0.6),
                    ));
                }
                let mut ceiling = PathBuilder::stroke(px(1.)).dash_array(&[px(2.), px(3.)]);
                ceiling.move_to(at(0.0, 1.0));
                ceiling.line_to(at(1.0, 1.0));
                if let Ok(path) = ceiling.build() {
                    window.paint_path(path, c.border);
                }
                // Proyección: del punto de ahora al reinicio.
                if let (Some(&(x, y)), Some(target)) = (points.last(), projected) {
                    let mut dashed = PathBuilder::stroke(px(1.5)).dash_array(&[px(2.), px(3.)]);
                    dashed.move_to(at(x, y));
                    dashed.line_to(at(1.0, target));
                    if let Ok(path) = dashed.build() {
                        window.paint_path(path, c.muted);
                    }
                }
                // Uso hasta ahora y el punto actual.
                let mut line = PathBuilder::stroke(px(2.));
                if let Some(&(x, _)) = points.first() {
                    line.move_to(at(x, 0.0));
                }
                for &(x, y) in &points {
                    line.line_to(at(x, y));
                }
                if let Ok(path) = line.build() {
                    window.paint_path(path, c.ok);
                }
                if let Some(&(x, y)) = points.last() {
                    let dot = px(6.);
                    let center = at(x, y);
                    window.paint_quad(
                        fill(
                            Bounds::new(point(center.x - dot / 2., center.y - dot / 2.), size(dot, dot)),
                            c.ok,
                        )
                        .corner_radii(dot / 2.),
                    );
                }
            },
        )
        .w_full()
        .h(px(CHART_HEIGHT));

        let today = i64::from(days_between(start, self.now));
        let letters = (0..7).map(|day| {
            let index = weekday_index(start + day * 24 * 60 * 60);
            let is_today = day == today;
            div()
                .flex_1()
                .flex()
                .justify_center()
                .text_color(if is_today { self.colors.text } else { self.colors.muted })
                .when(is_today, |d| d.font_weight(FontWeight::SEMIBOLD))
                .child(index.map_or("", |i| WEEKDAYS[i]))
        });
        v_flex()
            .gap(px(4.))
            .pt(px(4.))
            .child(chart)
            .child(h_flex().w_full().children(letters))
            .into_any_element()
    }
}

/// Barra de progreso (`pct` de 0 a 100).
pub(super) fn bar(pct: f64, color: Hsla, c: &UiColors) -> Div {
    div()
        .w_full()
        .h(px(5.))
        .rounded_full()
        .bg(c.muted.opacity(0.25))
        .child(div().h_full().rounded_full().bg(color).w(relative(pct_fraction(pct))))
}

/// Verde, amarillo o rojo según lo usado (como el anillo).
pub(super) fn level_color(used: f64, c: &UiColors) -> Hsla {
    match RingLevel::from_pct(crate::num::to_f32(used)) {
        RingLevel::Normal => c.ok,
        RingLevel::High => c.warn,
        RingLevel::Critical => c.error,
    }
}

fn pct_fraction(pct: f64) -> f32 {
    crate::num::to_f32(pct.clamp(0.0, 100.0) / 100.0)
}

/// Parte de la semana (0 a 1) en la que cae `ts`.
fn week_fraction(ts: i64, start: i64) -> f32 {
    crate::num::to_f32(((ts - start) as f64 / WEEK_SECS as f64).clamp(0.0, 1.0))
}

/// "80 %" (sin decimales).
pub(super) fn pct_text(pct: f64) -> String {
    format!("{} %", pct.round())
}

/// "A este ritmo, 86 % usado al reiniciar" o, si pasaría del límite, el aviso.
fn pace_text(projected: f64) -> String {
    if projected >= 100.0 {
        "A este ritmo, llegarías al límite antes del reinicio".to_string()
    } else {
        format!("A este ritmo, {} usado al reiniciar", pct_text(projected))
    }
}

/// Antigüedad del dato: "ahora", "hace 5 min", "hace 2 h", "hace 3 d".
fn age_text(secs: i64) -> String {
    match secs.max(0) {
        s if s < 60 => "ahora".to_string(),
        s if s < 3_600 => format!("hace {} min", s / 60),
        s if s < 86_400 => format!("hace {} h", s / 3_600),
        s => format!("hace {} d", s / 86_400),
    }
}

/// Qué decir sin datos de límite, según el agente.
pub(super) fn no_data_text(usage: Option<AgentKind>) -> Option<&'static str> {
    match usage {
        Some(AgentKind::ClaudeCode) => Some(
            "Límites semanal y de 5 h: instala los ganchos (Ctrl+Shift+P → «Claude Code: instalar ganchos de Kuntur») y reinicia Claude Code.",
        ),
        Some(AgentKind::Codex) => Some("Límites: aparecen después de usar Codex."),
        Some(_) => None,
        None => Some("Este agente no informa su uso."),
    }
}

/// "Hoy": tokens (grande), detalle, costo estimado, mensajes y sesiones, últimas 5 h y modelo.
fn today_view(t: &AgentToday, now: i64, c: &UiColors) -> AnyElement {
    let row = |label: &'static str, value: String| {
        h_flex()
            .justify_between()
            .gap(px(8.))
            .child(div().text_color(c.muted).child(label))
            .child(
                div()
                    .min_w_0()
                    .overflow_hidden()
                    .text_ellipsis()
                    .whitespace_nowrap()
                    .child(value),
            )
    };
    let cost = match (t.cost_micros, t.cost_partial) {
        (0, true) => "sin precio".to_string(),
        (m, true) => format!("{} o más", usd(m)),
        (m, false) => usd(m),
    };
    let cache = format!("{} leída · {} escrita", compact(t.cache_read), compact(t.cache_write));
    v_flex()
        .gap(px(4.))
        .child(
            h_flex()
                .justify_between()
                .child(div().font_weight(FontWeight::MEDIUM).child("Hoy"))
                .when(t.last_ts > 0, |this| {
                    this.child(
                        div()
                            .text_color(c.muted)
                            .child(format!("último {}", age_text((now - t.last_ts).max(0)))),
                    )
                }),
        )
        .child(
            h_flex()
                .gap(px(6.))
                .items_baseline()
                .child(
                    div()
                        .text_size(px(24.))
                        .font_weight(FontWeight::MEDIUM)
                        .child(compact(t.input + t.output)),
                )
                .child(div().text_color(c.muted).child("tokens (entrada + salida)")),
        )
        .child(row("Entrada", compact(t.input)))
        .child(row("Salida", compact(t.output)))
        .child(row("Caché", cache))
        .child(row("Costo estimado (API)", cost))
        .child(row("Mensajes · sesiones", format!("{} · {}", t.turns, t.sessions)))
        .child(row("Últimas 5 h", format!("{} tokens", compact(t.last_5h))))
        .children(t.top_model.clone().map(|m| row("Modelo", m)))
        .into_any_element()
}

fn zoned(ts: i64) -> Option<jiff::ZonedDateTime> {
    Timestamp::from_second(ts)
        .ok()
        .map(|t| t.to_zoned_datetime(TimeZone::system()))
}

/// "03 dic · 04:20" en la hora local.
pub(super) fn date_text(ts: i64) -> String {
    zoned(ts).map_or_else(String::new, |z| {
        let month = MONTHS
            .get(usize::from(z.month().unsigned_abs()).saturating_sub(1))
            .copied()
            .unwrap_or("");
        format!("{:02} {month} · {:02}:{:02}", z.day(), z.hour(), z.minute())
    })
}

/// "14:32" en la hora local.
pub(super) fn time_text(ts: i64) -> String {
    zoned(ts).map_or_else(String::new, |z| format!("{:02}:{:02}", z.hour(), z.minute()))
}

/// Día de la semana (0 = lunes) en la hora local.
fn weekday_index(ts: i64) -> Option<usize> {
    zoned(ts).and_then(|z| usize::try_from(z.weekday().to_monday_zero_offset()).ok())
}

/// Días enteros desde `start` hasta `ts` (para marcar la columna de hoy).
fn days_between(start: i64, ts: i64) -> i32 {
    i32::try_from((ts - start).div_euclid(24 * 60 * 60)).unwrap_or(-1)
}

#[cfg(test)]
mod tests {
    // Sin `super::*`: GPUI exporta su propio atributo `test`, que taparía el de Rust.
    use super::{age_text, days_between, pace_text, pct_fraction, pct_text, week_fraction};
    use kuntur_usage::WEEK_SECS;

    #[test]
    fn textos_de_porcentaje_y_ritmo() {
        assert_eq!(pct_text(79.6), "80 %");
        assert_eq!(pace_text(86.2), "A este ritmo, 86 % usado al reiniciar");
        assert_eq!(pace_text(140.0), "A este ritmo, llegarías al límite antes del reinicio");
    }

    #[test]
    fn antiguedad_del_dato() {
        assert_eq!(age_text(10), "ahora");
        assert_eq!(age_text(5 * 60), "hace 5 min");
        assert_eq!(age_text(2 * 3_600 + 10), "hace 2 h");
        assert_eq!(age_text(3 * 86_400), "hace 3 d");
        assert_eq!(age_text(-5), "ahora", "un reloj adelantado no da negativos");
    }

    #[test]
    fn posiciones_del_grafico() {
        assert_eq!(week_fraction(0, 0), 0.0);
        assert!((week_fraction(WEEK_SECS / 2, 0) - 0.5).abs() < 1e-6);
        assert_eq!(
            week_fraction(WEEK_SECS * 2, 0),
            1.0,
            "fuera de la semana queda en el borde"
        );
        assert_eq!(pct_fraction(150.0), 1.0);
        assert_eq!(pct_fraction(-3.0), 0.0);
        assert_eq!(days_between(0, 24 * 3_600 * 2 + 5), 2);
    }
}

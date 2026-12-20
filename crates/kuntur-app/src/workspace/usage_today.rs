//! Uso de hoy por agente (tokens, costo estimado, mensajes, modelo), para la tarjeta que se abre al
//! pasar el mouse por un agente instalado (0.6.0). Sale de los registros locales de cada agente
//! (`~/.claude/projects`, Codex, `OpenCode`…) con el almacén incremental de la vista de uso: no
//! necesita los ganchos. Se lee en segundo plano, solo al pasar el mouse y como mucho cada 30 s.

use std::time::{Duration, Instant};

use jiff::tz::TimeZone;
use kuntur_usage::pricing::PriceTable;
use kuntur_usage::{AgentKind, AgentToday, today_by_agent, today_start};

use super::*;

/// Tiempo mínimo entre dos lecturas.
const REFRESH: Duration = Duration::from_secs(30);

/// Lo último leído. Vive en una entidad para que la tarjeta abierta se actualice al llegar.
#[derive(Default)]
pub(super) struct TodayUsage {
    agents: Vec<(AgentKind, AgentToday)>,
    /// Ya terminó al menos una lectura.
    pub(super) loaded: bool,
    at: Option<Instant>,
    loading: bool,
    /// Prueba de humo: la tarjeta de Claude Code abierta sin pasar el mouse.
    smoke: bool,
}

impl TodayUsage {
    pub(super) fn get(&self, kind: AgentKind) -> Option<&AgentToday> {
        self.agents.iter().find(|(k, _)| *k == kind).map(|(_, t)| t)
    }
}

/// Pruebas de humo: el historial sintético usa los días hábiles de 8 a 20 h, así que antes de las
/// 10 h las capturas muestran hoy a las 18 h.
fn smoke_now(now: i64, tz: &TimeZone) -> i64 {
    let start = today_start(now, tz);
    if now < start + 10 * 3_600 {
        start + 18 * 3_600
    } else {
        now
    }
}

/// Pruebas de humo: el último día hábil del historial sintético, trasladado a hoy (un sábado o un
/// domingo casi no tienen uso).
fn smoke_records(now: i64, tz: &TimeZone) -> Vec<kuntur_usage::UsageRecord> {
    let weekday = jiff::Timestamp::from_second(now)
        .map_or(0, |t| t.to_zoned_datetime(tz.clone()).weekday().to_monday_zero_offset());
    let shift = i64::from((weekday - 4).max(0)) * 86_400;
    let mut all = kuntur_usage::synthetic::records(now - shift, tz);
    for r in &mut all {
        r.ts += shift;
    }
    all.retain(|r| r.ts >= today_start(now, tz).min(now - 5 * 3_600));
    all
}

impl Workspace {
    /// Prueba de humo (`KUNTUR_SMOKE_USAGE_CARD`): lee el uso de hoy (sintético) y deja abierta la
    /// tarjeta de Claude Code junto a su ícono, como si el mouse estuviera encima.
    pub(super) fn smoke_usage_card(&mut self, cx: &mut Context<Self>) {
        if std::env::var_os("KUNTUR_SMOKE_USAGE_CARD").is_none() {
            return;
        }
        self.today_usage.update(cx, |t, _| t.smoke = true);
        self.refresh_today_usage(cx);
    }

    pub(super) fn render_smoke_usage_card(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        if !self.today_usage.read(cx).smoke {
            return None;
        }
        let card = self.usage_card("claude")?;
        Some(
            div()
                .absolute()
                .left(px(14.))
                .bottom(px(70.))
                .child(card.view(cx))
                .into_any_element(),
        )
    }

    /// Relee el uso de hoy si pasaron más de 30 s (al pasar el mouse por un agente instalado).
    pub(super) fn refresh_today_usage(&mut self, cx: &mut Context<Self>) {
        let entity = self.today_usage.clone();
        {
            let t = entity.read(cx);
            if t.loading || t.at.is_some_and(|at| at.elapsed() < REFRESH) {
                return;
            }
        }
        entity.update(cx, |t, _| t.loading = true);
        let home = self.home.clone();
        // Las pruebas de humo nunca muestran el historial real.
        let synthetic = std::env::vars_os().any(|(k, _)| k.to_string_lossy().starts_with("KUNTUR_SMOKE"));
        cx.spawn(async move |_, cx| {
            let agents = cx
                .background_executor()
                .spawn(async move {
                    let tz = TimeZone::system();
                    let mut now = now_secs_i64();
                    let (prices, mut records) = if synthetic {
                        now = smoke_now(now, &tz);
                        (PriceTable::builtin(), smoke_records(now, &tz))
                    } else {
                        let since = today_start(now, &tz).min(now - 5 * 3_600);
                        let records = home
                            .as_deref()
                            .map(|h| super::usage_view::load_real(h, since))
                            .unwrap_or_default();
                        (super::usage_view::load_prices().0, records)
                    };
                    prices.apply(&mut records);
                    today_by_agent(&records, now, &tz)
                })
                .await;
            entity.update(cx, |t, cx| {
                t.agents = agents;
                t.loaded = true;
                t.loading = false;
                t.at = Some(Instant::now());
                cx.notify();
            });
        })
        .detach();
    }
}

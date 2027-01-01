//! Agregaciones de la vista "Uso de agentes".

use std::collections::HashMap;

use jiff::civil::Date;
use jiff::tz::TimeZone;

use crate::model::{AgentKind, Cost, Period, UsageRecord};

/// Totales de un período.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Totals {
    pub input: u64,
    pub output: u64,
    pub cache_read: u64,
    pub cache_write: u64,
    /// Registros (turnos).
    pub turns: u64,
    /// Sesiones distintas (por agente + id).
    pub sessions: u64,
    pub agent_time_secs: u64,
    /// Costo conocido (real + estimado), en micro-dólares.
    pub cost_micros: u64,
    /// Parte del costo que informó la propia fuente (`OpenCode`).
    pub real_cost_micros: u64,
    /// Turnos de modelos sin precio (no suman al costo).
    pub unpriced_turns: u64,
}

impl Totals {
    /// Tokens de entrada de la tarjeta: entrada + caché (lectura y escritura).
    pub fn input_with_cache(&self) -> u64 {
        self.input + self.cache_read + self.cache_write
    }

    /// Porcentaje de la entrada (con caché) que vino de la caché; `None` si no hubo entrada.
    pub fn cache_share(&self) -> Option<f64> {
        let all = self.input_with_cache();
        (all > 0).then(|| (self.cache_read + self.cache_write) as f64 / all as f64 * 100.0)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ModelRow {
    pub model: String,
    pub provider: &'static str,
    pub input: u64,
    pub output: u64,
    pub turns: u64,
    /// Costo conocido en micro-dólares; `None` si ningún turno de este modelo tiene precio.
    pub cost_micros: Option<u64>,
}

/// Participación de un agente.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AgentShare {
    pub agent: AgentKind,
    /// Entrada + salida.
    pub total: u64,
    /// Costo conocido en micro-dólares (0 si ninguno de sus modelos tiene precio).
    pub cost_micros: u64,
}

/// Uso de una carpeta de proyecto.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProjectRow {
    pub path: String,
    /// Entrada + salida.
    pub total: u64,
    /// Costo conocido en micro-dólares.
    pub cost_micros: u64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TaskRow {
    pub title: String,
    /// Id de la sesión del agente (para reanudar el chat).
    pub session_id: String,
    pub project: Option<String>,
    pub model: String,
    pub agent: AgentKind,
    pub total: u64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Summary {
    /// Inicio del período (segundos Unix).
    pub start: i64,
    /// Fin exclusivo del período: comienzo de mañana en la zona local.
    pub end: i64,
    pub totals: Totals,
    /// Mismo largo inmediatamente antes (para el % de cambio). `None` cuando el historial no llega
    /// hasta el inicio de ese período anterior (siempre en "30 días": solo se cargan 30 días).
    pub previous: Option<Totals>,
    /// Un elemento por día local del período, con los días vacíos en cero: (día, entrada, salida).
    pub by_day: Vec<(Date, u64, u64)>,
    /// (entrada, salida) por hora local del día (0–23), sumando todos los días del período: en
    /// "Hoy" son las barras del gráfico.
    pub by_hour: [(u64, u64); 24],
    /// Turnos por día de la semana (lunes = 0) y hora local.
    pub heatmap: [[u64; 24]; 7],
    /// Ordenado por entrada + salida, de mayor a menor.
    pub models: Vec<ModelRow>,
    /// Entrada + salida (y costo) por agente, de mayor a menor.
    pub agents: Vec<AgentShare>,
    /// Uso por agente de cada barra del gráfico: por hora en "Hoy" (24) y por día en los demás (los
    /// mismos días que `by_day`). Cada barra, en el orden fijo de los agentes.
    pub slots: Vec<Vec<AgentShare>>,
    /// Uso por proyecto, del que más costó al que menos (los turnos sin carpeta no cuentan).
    pub projects: Vec<ProjectRow>,
    /// Las 10 sesiones con más tokens.
    pub top_tasks: Vec<TaskRow>,
}

/// Pausa máxima entre dos turnos de una sesión que todavía cuenta como tiempo de agente.
const MAX_GAP_SECS: i64 = 5 * 60;
/// Cantidad de filas de "Tareas que más tokens usaron".
const TOP_TASKS: usize = 10;

/// Proveedor según el prefijo del modelo. Si el nombre no lo dice, mira un prefijo `proveedor/`
/// (como los de `OpenCode`: `anthropic/claude-…`).
pub fn provider_of(model: &str) -> &'static str {
    if crate::pricing::is_local_model(model) {
        return "Local";
    }
    let lower = model.to_ascii_lowercase();
    let (vendor, name) = match lower.rsplit_once('/') {
        Some((vendor, name)) => (vendor, name),
        None => ("", lower.as_str()),
    };
    match provider_by_name(name) {
        "Otros" => match vendor.rsplit('/').next().unwrap_or("") {
            "anthropic" => "Anthropic",
            "openai" => "OpenAI",
            "google" => "Google",
            other => provider_by_name(other),
        },
        found => found,
    }
}

fn provider_by_name(name: &str) -> &'static str {
    let mut chars = name.chars();
    let o_digit = chars.next() == Some('o') && chars.next().is_some_and(|c| c.is_ascii_digit());
    if name.starts_with("claude") {
        "Anthropic"
    } else if name.starts_with("gpt") || name.starts_with("codex") || o_digit {
        "OpenAI"
    } else if name.starts_with("gemini") {
        "Google"
    } else if name.starts_with("deepseek") {
        "DeepSeek"
    } else if name.starts_with("qwen") {
        "Qwen"
    } else {
        "Otros"
    }
}

/// Porcentaje de cambio de `current` respecto de `previous` (`None` si no hay base).
pub fn pct_change(current: u64, previous: u64) -> Option<f64> {
    (previous > 0).then_some((current as f64 - previous as f64) / previous as f64 * 100.0)
}

fn zoned(ts: i64, tz: &TimeZone) -> jiff::ZonedDateTime {
    jiff::Timestamp::from_second(ts)
        .unwrap_or(jiff::Timestamp::UNIX_EPOCH)
        .to_zoned_datetime(tz.clone())
}

/// Comienzo (segundos Unix) de hoy en la zona `tz`.
pub fn today_start(now: i64, tz: &TimeZone) -> i64 {
    day_start(zoned(now, tz).date(), tz)
}

/// Comienzo (segundos Unix) del día local `date`.
fn day_start(date: Date, tz: &TimeZone) -> i64 {
    date.to_zoned_datetime(tz.clone())
        .map_or(0, |z| z.timestamp().as_second())
}

fn next_day(date: Date) -> Date {
    date.tomorrow().unwrap_or(date)
}

/// Primer día local de un período de `days` días que termina hoy.
fn first_day_of(days: i64, now: i64, tz: &TimeZone) -> Date {
    use jiff::ToSpan;
    zoned(now, tz).date().saturating_sub((days - 1).days())
}

/// Inicio (segundos Unix) de la ventana que Kuntur carga: el comienzo del primero de los últimos
/// [`crate::model::WINDOW_DAYS`] días locales. Lo anterior no se lee.
pub fn window_start(now: i64, tz: &TimeZone) -> i64 {
    day_start(first_day_of(crate::model::WINDOW_DAYS, now, tz), tz)
}

/// Resume `records` en el período que termina hoy (zona `tz`). Los períodos son días locales
/// completos: "7 días" = hoy y los 6 días anteriores.
pub fn summarize(records: &[UsageRecord], period: Period, now: i64, tz: &TimeZone) -> Summary {
    summarize_agent(records, period, None, now, tz)
}

/// Como [`summarize`], solo con los registros de `agent` (`None` = todos).
pub fn summarize_agent(
    records: &[UsageRecord],
    period: Period,
    agent: Option<AgentKind>,
    now: i64,
    tz: &TimeZone,
) -> Summary {
    use jiff::ToSpan;

    let records = || records.iter().filter(move |r| agent.is_none_or(|a| a == r.agent));

    let today = zoned(now, tz).date();
    let end = day_start(next_day(today), tz);
    let first_day = first_day_of(period.days(), now, tz);
    let prev_first = first_day.saturating_sub(period.days().days());
    let previous_range = Some((day_start(prev_first, tz), day_start(first_day, tz)));
    let start = day_start(first_day, tz);

    let current: Vec<&UsageRecord> = records().filter(|r| r.ts >= start && r.ts < end).collect();
    // Solo se compara si el historial cubre el período anterior completo: si el registro más viejo
    // es posterior a su inicio (historial recortado, como los 30 días que guarda Claude Code por
    // defecto), el % de cambio sería engañoso.
    let oldest = records().map(|r| r.ts).min();
    let previous_range = previous_range.filter(|&(from, _)| oldest.is_some_and(|o| o <= from));
    let previous = previous_range.map(|(from, to)| {
        let prev: Vec<&UsageRecord> = records().filter(|r| r.ts >= from && r.ts < to).collect();
        totals(&prev)
    });

    // Por día y mapa de calor (zona local).
    let mut per_day: HashMap<Date, (u64, u64)> = HashMap::new();
    let mut heatmap = [[0u64; 24]; 7];
    let mut by_hour = [(0u64, 0u64); 24];
    let mut slot_records: HashMap<usize, Vec<&UsageRecord>> = HashMap::new();
    for r in &current {
        let z = zoned(r.ts, tz);
        let day = per_day.entry(z.date()).or_default();
        day.0 += r.input;
        day.1 += r.output;
        let hour = usize::try_from(z.hour()).expect("la hora va de 0 a 23");
        by_hour[hour].0 += r.input;
        by_hour[hour].1 += r.output;
        let slot = match period {
            Period::Today => hour,
            Period::Days7 | Period::Days30 => z
                .date()
                .since(first_day)
                .ok()
                .and_then(|span| usize::try_from(span.get_days()).ok())
                .unwrap_or(0),
        };
        slot_records.entry(slot).or_default().push(r);
        let weekday = usize::try_from(z.weekday().to_monday_zero_offset()).expect("el día va de 0 a 6");
        heatmap[weekday][hour] += 1;
    }
    let mut by_day = Vec::new();
    let mut day = first_day;
    while day <= today {
        let (input, output) = per_day.get(&day).copied().unwrap_or_default();
        by_day.push((day, input, output));
        if day == next_day(day) {
            break;
        }
        day = next_day(day);
    }

    let slot_count = match period {
        Period::Today => by_hour.len(),
        Period::Days7 | Period::Days30 => by_day.len(),
    };
    let slots = (0..slot_count)
        .map(|i| {
            let mut shares = slot_records.get(&i).map_or_default(|records| agents(records));
            shares.sort_by_key(|a| a.agent);
            shares
        })
        .collect();

    Summary {
        start,
        end,
        totals: totals(&current),
        previous,
        by_day,
        by_hour,
        heatmap,
        models: models(&current),
        agents: agents(&current),
        slots,
        projects: projects(&current),
        top_tasks: top_tasks(&current),
    }
}

fn totals(records: &[&UsageRecord]) -> Totals {
    let mut t = Totals::default();
    let mut sessions: HashMap<(AgentKind, &str), Vec<i64>> = HashMap::new();
    for r in records {
        t.input += r.input;
        t.output += r.output;
        t.cache_read += r.cache_read;
        t.cache_write += r.cache_write;
        t.turns += 1;
        match r.cost {
            Cost::Unknown => t.unpriced_turns += 1,
            Cost::Estimated(m) => t.cost_micros += m,
            Cost::Real(m) => {
                t.cost_micros += m;
                t.real_cost_micros += m;
            }
        }
        sessions.entry((r.agent, r.session_id.as_str())).or_default().push(r.ts);
    }
    t.sessions = sessions.len() as u64;
    t.agent_time_secs = sessions
        .into_values()
        .map(|mut times| {
            times.sort_unstable();
            times
                .windows(2)
                .map(|w| w[1] - w[0])
                .filter(|&gap| gap <= MAX_GAP_SECS)
                .sum::<i64>()
                .try_into()
                .unwrap_or(0)
        })
        .sum();
    t
}

fn models(records: &[&UsageRecord]) -> Vec<ModelRow> {
    let mut map: HashMap<&str, ModelRow> = HashMap::new();
    for r in records {
        let row = map.entry(r.model.as_str()).or_insert_with(|| ModelRow {
            model: r.model.clone(),
            provider: provider_of(&r.model),
            input: 0,
            output: 0,
            turns: 0,
            cost_micros: None,
        });
        row.input += r.input;
        row.output += r.output;
        row.turns += 1;
        if let Some(m) = r.cost.micros() {
            row.cost_micros = Some(row.cost_micros.unwrap_or(0) + m);
        }
    }
    let mut rows: Vec<ModelRow> = map.into_values().collect();
    rows.sort_by(|a, b| {
        (b.input + b.output)
            .cmp(&(a.input + a.output))
            .then_with(|| a.model.cmp(&b.model))
    });
    rows
}

fn agents(records: &[&UsageRecord]) -> Vec<AgentShare> {
    let mut map: HashMap<AgentKind, (u64, u64)> = HashMap::new();
    for r in records {
        let e = map.entry(r.agent).or_default();
        e.0 += r.total();
        e.1 += r.cost.micros().unwrap_or(0);
    }
    let mut rows: Vec<AgentShare> = map
        .into_iter()
        .map(|(agent, (total, cost_micros))| AgentShare {
            agent,
            total,
            cost_micros,
        })
        .collect();
    rows.sort_by(|a, b| b.total.cmp(&a.total).then_with(|| a.agent.cmp(&b.agent)));
    rows
}

fn projects(records: &[&UsageRecord]) -> Vec<ProjectRow> {
    let mut map: HashMap<&str, (u64, u64)> = HashMap::new();
    for r in records {
        let Some(path) = r.project.as_deref().filter(|p| !p.is_empty()) else {
            continue;
        };
        let e = map.entry(path).or_default();
        e.0 += r.total();
        e.1 += r.cost.micros().unwrap_or(0);
    }
    let mut rows: Vec<ProjectRow> = map
        .into_iter()
        .map(|(path, (total, cost_micros))| ProjectRow {
            path: path.to_string(),
            total,
            cost_micros,
        })
        .collect();
    rows.sort_by(|a, b| {
        (b.cost_micros, b.total)
            .cmp(&(a.cost_micros, a.total))
            .then_with(|| a.path.cmp(&b.path))
    });
    rows
}

fn top_tasks(records: &[&UsageRecord]) -> Vec<TaskRow> {
    #[derive(Default)]
    struct Acc<'a> {
        title: Option<&'a str>,
        project: Option<&'a str>,
        models: HashMap<&'a str, u64>,
        total: u64,
    }
    let mut map: HashMap<(AgentKind, &str), Acc> = HashMap::new();
    for r in records {
        let acc = map.entry((r.agent, r.session_id.as_str())).or_default();
        acc.title = acc.title.or(r.title.as_deref());
        acc.project = acc.project.or(r.project.as_deref());
        *acc.models.entry(r.model.as_str()).or_default() += r.total();
        acc.total += r.total();
    }
    let mut rows: Vec<TaskRow> = map
        .into_iter()
        .map(|((agent, session), acc)| {
            let model = acc
                .models
                .iter()
                .max_by(|a, b| a.1.cmp(b.1).then_with(|| b.0.cmp(a.0)))
                .map_or_default(|(m, _)| m.to_string());
            TaskRow {
                title: acc.title.unwrap_or("Sin título").to_string(),
                session_id: session.to_string(),
                project: acc.project.map(str::to_string),
                model,
                agent,
                total: acc.total,
            }
        })
        .collect();
    rows.sort_by(|a, b| b.total.cmp(&a.total).then_with(|| a.title.cmp(&b.title)));
    rows.truncate(TOP_TASKS);
    rows
}

/// Uso de hoy de un agente, para la tarjeta al pasar el mouse por su ícono (0.6.0).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct AgentToday {
    /// Entrada (sin caché), salida, lectura y escritura de caché.
    pub input: u64,
    pub output: u64,
    pub cache_read: u64,
    pub cache_write: u64,
    /// Costo en micro-dólares (estimado con precios de API, o real si la fuente lo trae).
    pub cost_micros: u64,
    /// `true` si algún turno no tiene precio conocido (el costo es una cota inferior).
    pub cost_partial: bool,
    /// Turnos (respuestas) y sesiones distintas.
    pub turns: u64,
    pub sessions: u64,
    /// Modelo con más tokens hoy.
    pub top_model: Option<String>,
    /// Entrada + salida en las últimas 5 horas (la ventana de sesión de Claude Code).
    pub last_5h: u64,
    /// Segundos Unix del último turno.
    pub last_ts: i64,
}

/// Acumulado de un agente: su uso, tokens por modelo y sesiones vistas.
type TodayAcc<'a> = (AgentToday, HashMap<&'a str, u64>, Vec<&'a str>);

/// Uso de hoy (día local) de cada agente, del que más tokens gastó al que menos. `last_5h` también
/// cuenta lo de antes de medianoche si cae en las últimas 5 horas.
pub fn today_by_agent(records: &[UsageRecord], now: i64, tz: &TimeZone) -> Vec<(AgentKind, AgentToday)> {
    let today = zoned(now, tz).date();
    let start = day_start(today, tz);
    let five_hours_ago = now - 5 * 3600;
    let mut by_agent: HashMap<AgentKind, TodayAcc<'_>> = HashMap::new();
    for r in records
        .iter()
        .filter(|r| r.ts >= start.min(five_hours_ago) && r.ts <= now)
    {
        let (t, models, sessions) = by_agent.entry(r.agent).or_default();
        if r.ts >= five_hours_ago {
            t.last_5h += r.total();
        }
        // Antes de medianoche: solo cuenta para las últimas 5 h.
        if r.ts < start {
            continue;
        }
        t.input += r.input;
        t.output += r.output;
        t.cache_read += r.cache_read;
        t.cache_write += r.cache_write;
        match r.cost.micros() {
            Some(m) => t.cost_micros += m,
            None => t.cost_partial = true,
        }
        t.turns += 1;
        t.last_ts = t.last_ts.max(r.ts);
        *models.entry(r.model.as_str()).or_default() += r.total();
        if !sessions.contains(&r.session_id.as_str()) {
            sessions.push(r.session_id.as_str());
        }
    }
    let mut out: Vec<(AgentKind, AgentToday)> = by_agent
        .into_iter()
        .map(|(agent, (mut t, models, sessions))| {
            t.sessions = sessions.len() as u64;
            t.top_model = models
                .into_iter()
                .max_by(|a, b| a.1.cmp(&b.1).then_with(|| b.0.cmp(a.0)))
                .map(|(m, _)| m.to_string());
            (agent, t)
        })
        .collect();
    out.sort_by_key(|(agent, t)| (std::cmp::Reverse(t.input + t.output), *agent));
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ts(s: &str) -> i64 {
        s.parse::<jiff::Timestamp>().unwrap().as_second()
    }

    fn lima() -> TimeZone {
        TimeZone::fixed(jiff::tz::offset(-5))
    }

    /// Lunes 23 de noviembre de 2026, mediodía en UTC-5.
    fn now() -> i64 {
        ts("2026-11-23T12:00:00-05:00")
    }

    fn rec(session: &str, model: &str, at: &str, input: u64, output: u64) -> UsageRecord {
        UsageRecord {
            agent: AgentKind::ClaudeCode,
            model: model.into(),
            ts: ts(at),
            input,
            output,
            cache_read: 0,
            cache_write: 0,
            session_id: session.into(),
            title: None,
            project: None,
            cost: Cost::Unknown,
            key: None,
        }
    }

    fn date(s: &str) -> Date {
        s.parse().unwrap()
    }

    /// Las barras por agente suman lo mismo que el total, y el filtro deja solo a uno.
    #[test]
    fn barras_por_agente_proyectos_y_filtro() {
        let now = now();
        let mut records = crate::synthetic::records(now, &lima());
        crate::pricing::PriceTable::builtin().apply(&mut records);
        for period in Period::ALL {
            let s = summarize(&records, period, now, &lima());
            let total: u64 = s.slots.iter().flatten().map(|a| a.total).sum();
            let cost: u64 = s.slots.iter().flatten().map(|a| a.cost_micros).sum();
            assert_eq!(total, s.totals.input + s.totals.output, "{period:?}");
            assert_eq!(cost, s.totals.cost_micros, "{period:?}");
        }
        let all = summarize(&records, Period::Days30, now, &lima());
        assert_eq!(all.slots.len(), all.by_day.len());
        assert!(all.projects.is_sorted_by(|a, b| a.cost_micros >= b.cost_micros));
        let one = summarize_agent(&records, Period::Days30, Some(AgentKind::Codex), now, &lima());
        assert!(one.agents.iter().all(|a| a.agent == AgentKind::Codex));
        assert_eq!(
            Some(one.totals.cost_micros),
            all.agents
                .iter()
                .find(|a| a.agent == AgentKind::Codex)
                .map(|a| a.cost_micros)
        );
    }

    #[test]
    fn el_total_del_periodo_excluye_lo_de_fuera() {
        let records = vec![
            rec("a", "claude-x", "2026-11-23T10:00:00-05:00", 100, 10),
            rec("a", "claude-x", "2026-11-17T00:30:00-05:00", 20, 2),
            // Fuera: un minuto antes del primer día local del período de 7 días.
            rec("b", "claude-x", "2026-11-16T23:59:00-05:00", 1000, 1000),
            rec("c", "claude-x", "2026-11-01T09:00:00-05:00", 5000, 5000),
        ];
        let s = summarize(&records, Period::Days7, now(), &lima());
        assert_eq!(s.totals.input, 120);
        assert_eq!(s.totals.output, 12);
        assert_eq!(s.totals.turns, 2);
        assert_eq!(s.totals.sessions, 1);
        assert_eq!(s.start, ts("2026-11-17T00:00:00-05:00"));
        assert_eq!(s.end, ts("2026-11-24T00:00:00-05:00"));

        let s30 = summarize(&records, Period::Days30, now(), &lima());
        assert_eq!(s30.totals.turns, 4);
        assert_eq!(s30.totals.sessions, 3);
    }

    #[test]
    fn rellena_los_dias_vacios() {
        let records = vec![
            rec("a", "claude-x", "2026-11-20T08:00:00-05:00", 5, 1),
            rec("a", "claude-x", "2026-11-20T09:00:00-05:00", 5, 1),
            rec("a", "claude-x", "2026-11-23T08:00:00-05:00", 7, 3),
        ];
        let s = summarize(&records, Period::Days7, now(), &lima());
        assert_eq!(s.by_day.len(), 7);
        assert_eq!(s.by_day[0], (date("2026-11-17"), 0, 0));
        assert_eq!(s.by_day[1], (date("2026-11-18"), 0, 0));
        assert_eq!(s.by_day[3], (date("2026-11-20"), 10, 2));
        assert_eq!(s.by_day[6], (date("2026-11-23"), 7, 3));

        let s30 = summarize(&records, Period::Days30, now(), &lima());
        assert_eq!(s30.by_day.len(), 30);

        let vacio = summarize(&[], Period::Today, now(), &lima());
        assert_eq!(vacio.by_day, vec![(date("2026-11-23"), 0, 0)]);
        assert_eq!(vacio.totals, Totals::default());
    }

    #[test]
    fn el_mapa_de_calor_usa_la_hora_local() {
        // 03:30 UTC del lunes = domingo 22:30 en UTC-5.
        let records = vec![rec("a", "claude-x", "2026-11-23T03:30:00Z", 1, 1)];
        let s = summarize(&records, Period::Days7, now(), &lima());
        assert_eq!(s.heatmap[6][22], 1);
        assert_eq!(s.heatmap[0][3], 0);
        assert_eq!(s.heatmap.iter().flatten().sum::<u64>(), 1);
    }

    #[test]
    fn proveedor_por_prefijo_del_modelo() {
        assert_eq!(provider_of("claude-opus-4-7"), "Anthropic");
        // Modelos servidos en la PC (LM Studio, Ollama…): "Local", aunque el nombre sea de otra marca.
        assert_eq!(provider_of("lmstudio/qwen2.5-coder-7b"), "Local");
        assert_eq!(provider_of("ollama/deepseek-r1:8b"), "Local");
        assert_eq!(provider_of("qwen2.5-coder-7b"), "Qwen");
        assert_eq!(provider_of("anthropic/claude-sonnet-4"), "Anthropic");
        assert_eq!(provider_of("gpt-5.1-codex"), "OpenAI");
        assert_eq!(provider_of("o3"), "OpenAI");
        assert_eq!(provider_of("o4-mini"), "OpenAI");
        assert_eq!(provider_of("codex-mini-latest"), "OpenAI");
        assert_eq!(provider_of("gemini-2.5-pro"), "Google");
        assert_eq!(provider_of("deepseek-chat"), "DeepSeek");
        assert_eq!(provider_of("Qwen3-Coder"), "Qwen");
        assert_eq!(provider_of("ollama-llama3"), "Otros");
        assert_eq!(provider_of(""), "Otros");
    }

    #[test]
    fn modelos_y_agentes_ordenados_por_total() {
        let mut records = vec![
            rec("a", "claude-x", "2026-11-23T08:00:00-05:00", 10, 10),
            rec("a", "claude-x", "2026-11-23T08:01:00-05:00", 10, 10),
            rec("b", "gpt-5", "2026-11-23T08:00:00-05:00", 100, 0),
        ];
        records[2].agent = AgentKind::Codex;
        records[0].cost = Cost::Real(100);
        records[2].cost = Cost::Estimated(500);
        let s = summarize(&records, Period::Days7, now(), &lima());
        assert_eq!(
            s.models,
            vec![
                ModelRow {
                    model: "gpt-5".into(),
                    provider: "OpenAI",
                    input: 100,
                    output: 0,
                    turns: 1,
                    cost_micros: Some(500),
                },
                ModelRow {
                    model: "claude-x".into(),
                    provider: "Anthropic",
                    input: 20,
                    output: 20,
                    turns: 2,
                    cost_micros: Some(100),
                },
            ]
        );
        assert_eq!(
            s.agents,
            vec![
                AgentShare {
                    agent: AgentKind::Codex,
                    total: 100,
                    cost_micros: 500
                },
                AgentShare {
                    agent: AgentKind::ClaudeCode,
                    total: 40,
                    cost_micros: 100
                },
            ]
        );
        // Costo total: real + estimado; el turno sin costo se cuenta aparte.
        assert_eq!(s.totals.cost_micros, 600);
        assert_eq!(s.totals.real_cost_micros, 100);
        assert_eq!(s.totals.unpriced_turns, 1);
    }

    #[test]
    fn top_tareas_agrupa_por_sesion_y_ordena() {
        let mut records = vec![
            rec("a", "claude-x", "2026-11-23T08:00:00-05:00", 100, 0),
            rec("a", "claude-x", "2026-11-23T08:01:00-05:00", 0, 50),
            rec("b", "claude-y", "2026-11-23T09:00:00-05:00", 200, 100),
            rec("c", "claude-x", "2026-11-23T10:00:00-05:00", 1, 1),
        ];
        records[1].title = Some("Arreglar el lector".into());
        records[1].project = Some("C:/src/proyecto".into());
        let s = summarize(&records, Period::Days7, now(), &lima());
        assert_eq!(s.top_tasks.len(), 3);
        assert_eq!(s.top_tasks[0].total, 300);
        assert_eq!(s.top_tasks[0].title, "Sin título");
        assert_eq!(s.top_tasks[0].model, "claude-y");
        assert_eq!(s.top_tasks[1].total, 150);
        assert_eq!(s.top_tasks[1].title, "Arreglar el lector");
        assert_eq!(s.top_tasks[1].project.as_deref(), Some("C:/src/proyecto"));
        assert_eq!(s.top_tasks[1].agent, AgentKind::ClaudeCode);

        let muchas: Vec<_> = (0..12)
            .map(|i| rec(&format!("s{i}"), "claude-x", "2026-11-23T08:00:00-05:00", i, 0))
            .collect();
        let s = summarize(&muchas, Period::Days7, now(), &lima());
        assert_eq!(s.top_tasks.len(), 10);
        assert_eq!(s.top_tasks[0].total, 11);
    }

    #[test]
    fn el_tiempo_de_agente_ignora_pausas_largas() {
        let records = vec![
            rec("a", "claude-x", "2026-11-23T08:00:00-05:00", 1, 1),
            rec("a", "claude-x", "2026-11-23T08:01:00-05:00", 1, 1),
            rec("a", "claude-x", "2026-11-23T08:02:00-05:00", 1, 1),
            // Pausa de 14 min 40 s: no cuenta.
            rec("a", "claude-x", "2026-11-23T08:16:40-05:00", 1, 1),
            rec("a", "claude-x", "2026-11-23T08:18:20-05:00", 1, 1),
            // Otra sesión intercalada no se mezcla con la anterior.
            rec("b", "claude-x", "2026-11-23T08:00:30-05:00", 1, 1),
            rec("b", "claude-x", "2026-11-23T08:05:30-05:00", 1, 1),
        ];
        let s = summarize(&records, Period::Days7, now(), &lima());
        assert_eq!(s.totals.agent_time_secs, 60 + 60 + 100 + 300);
    }

    #[test]
    fn cambio_porcentual_contra_el_periodo_anterior() {
        let records = vec![
            rec("a", "claude-x", "2026-11-22T08:00:00-05:00", 150, 30),
            // Período anterior de 7 días: 10 al 16 de noviembre.
            rec("b", "claude-x", "2026-11-10T00:00:00-05:00", 100, 40),
            rec("c", "claude-x", "2026-11-09T23:00:00-05:00", 999, 999),
        ];
        let s = summarize(&records, Period::Days7, now(), &lima());
        let prev = s.previous.clone().expect("hay período anterior");
        assert_eq!(prev.input, 100);
        assert_eq!(prev.output, 40);
        assert_eq!(prev.turns, 1);
        assert_eq!(pct_change(s.totals.input, prev.input), Some(50.0));
        assert_eq!(pct_change(s.totals.output, prev.output), Some(-25.0));
        assert_eq!(pct_change(5, 0), None);

        // "30 días" nunca se compara: solo se cargan 30 días.
        assert_eq!(summarize(&records, Period::Days30, now(), &lima()).previous, None);
    }

    #[test]
    fn hoy_es_solo_el_dia_local_y_se_compara_con_ayer() {
        let records = vec![
            // Hoy (lunes 23, hora local) desde la medianoche.
            rec("a", "claude-x", "2026-11-23T00:00:00-05:00", 10, 1),
            rec("a", "claude-x", "2026-11-23T11:59:00-05:00", 20, 2),
            // Domingo 23:30 local (= lunes 04:30 UTC): ya es ayer.
            rec("b", "claude-x", "2026-11-23T04:30:00Z", 100, 10),
            // Anteayer: fuera de ambos.
            rec("c", "claude-x", "2026-11-21T12:00:00-05:00", 999, 999),
        ];
        let s = summarize(&records, Period::Today, now(), &lima());
        assert_eq!(s.start, ts("2026-11-23T00:00:00-05:00"));
        assert_eq!(s.end, ts("2026-11-24T00:00:00-05:00"));
        assert_eq!((s.totals.input, s.totals.output, s.totals.turns), (30, 3, 2));
        assert_eq!(s.by_day, vec![(date("2026-11-23"), 30, 3)]);
        assert_eq!(s.by_hour[0], (10, 1));
        assert_eq!(s.by_hour[11], (20, 2));
        assert_eq!(s.by_hour.iter().map(|h| h.0).sum::<u64>(), 30);
        let prev = s.previous.expect("ayer es el período anterior");
        assert_eq!((prev.input, prev.output, prev.turns), (100, 10, 1));
    }

    #[test]
    fn la_ventana_son_los_ultimos_30_dias_locales() {
        // Hoy es lunes 23 nov 2026 (UTC-5): la ventana empieza el martes 25 oct a las 00:00.
        assert_eq!(window_start(now(), &lima()), ts("2026-10-25T00:00:00-05:00"));
        let s = summarize(&[], Period::Days30, now(), &lima());
        assert_eq!(s.start, window_start(now(), &lima()));
    }

    #[test]
    fn sin_historial_completo_no_se_compara() {
        // 7 días: el período anterior empieza el 10 nov a las 00:00 (UTC-5).
        let parcial = vec![
            rec("a", "claude-x", "2026-11-22T08:00:00-05:00", 100, 10),
            rec("b", "claude-x", "2026-11-12T08:00:00-05:00", 5, 1),
        ];
        assert_eq!(summarize(&parcial, Period::Days7, now(), &lima()).previous, None);

        let completo = vec![
            rec("a", "claude-x", "2026-11-22T08:00:00-05:00", 100, 10),
            rec("b", "claude-x", "2026-11-12T08:00:00-05:00", 5, 1),
            rec("c", "claude-x", "2026-11-10T00:00:00-05:00", 1, 1),
        ];
        let prev = summarize(&completo, Period::Days7, now(), &lima()).previous;
        assert_eq!(prev.map(|p| p.input), Some(6));
        assert_eq!(summarize(&[], Period::Days7, now(), &lima()).previous, None);
    }

    #[test]
    fn la_entrada_de_la_tarjeta_incluye_la_cache() {
        let t = Totals {
            input: 25,
            cache_read: 60,
            cache_write: 15,
            ..Totals::default()
        };
        assert_eq!(t.input_with_cache(), 100);
        assert_eq!(t.cache_share(), Some(75.0));
        assert_eq!(Totals::default().cache_share(), None);
    }

    #[test]
    fn periodos_del_selector_en_orden() {
        let labels: Vec<_> = Period::ALL.iter().map(|p| p.label()).collect();
        assert_eq!(labels, ["Hoy", "7 días", "30 días"]);
        let days: Vec<_> = Period::ALL.iter().map(|p| p.days()).collect();
        assert_eq!(days, [1, 7, 30]);
    }

    #[test]
    fn uso_de_hoy_por_agente() {
        let mut ayer = rec("s0", "claude-opus-5-5", "2026-11-22T20:00:00-05:00", 999, 999);
        ayer.cost = Cost::Estimated(1);
        let mut a = rec("s1", "claude-opus-5-5", "2026-11-23T06:00:00-05:00", 100, 50);
        a.cache_read = 1_000;
        a.cost = Cost::Estimated(2_000);
        let mut b = rec("s2", "claude-sonnet-5-5", "2026-11-23T11:00:00-05:00", 10, 5);
        b.cost = Cost::Estimated(500);
        let c = rec("s2", "claude-opus-5-5", "2026-11-23T11:30:00-05:00", 20, 10);
        let mut codex = rec("c1", "gpt-5", "2026-11-23T09:00:00-05:00", 1, 1);
        codex.agent = AgentKind::Codex;
        let out = today_by_agent(&[ayer, a, b, c, codex], now(), &lima());
        assert_eq!(out.len(), 2);
        let (agent, t) = &out[0];
        assert_eq!(*agent, AgentKind::ClaudeCode);
        assert_eq!((t.input, t.output, t.cache_read), (130, 65, 1_000));
        assert_eq!((t.turns, t.sessions), (3, 2));
        assert_eq!((t.cost_micros, t.cost_partial), (2_500, true));
        assert_eq!(t.top_model.as_deref(), Some("claude-opus-5-5"));
        // Últimas 5 h (desde las 7:00): solo b y c.
        assert_eq!(t.last_5h, 45);
        assert_eq!(out[1].0, AgentKind::Codex);
    }
}

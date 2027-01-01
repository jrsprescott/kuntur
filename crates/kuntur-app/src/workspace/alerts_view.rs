//! Avisos de la 0.9.0: horas de silencio, responder un permiso desde la notificación de Windows,
//! aviso del gasto del mes y no suspender la PC mientras un agente trabaja. Sus filas de
//! Configuración → Notificaciones también están aquí.

use jiff::tz::TimeZone;
use kuntur_agents::{Alert, Answer, ExactState, can_answer};
use kuntur_usage::UsageRecord;

use super::settings_view::Row;
use super::toast_view::{Toast, ToastIcon};
use super::*;
use crate::i18n::{T, t};
use crate::notify::{SystemToast, ToastChoice, fits_in_toast, show_system_toast};

/// Cada cuánto se vuelve a sumar el gasto del mes.
const SPEND_CHECK: Duration = Duration::from_mins(10);
/// Horas de silencio que se ofrecen (otras se pueden escribir en `config.toml`).
const QUIET_HOURS: [(u8, u8); 4] = [(21, 7), (22, 7), (23, 8), (0, 8)];
/// Montos mensuales que se ofrecen, en dólares.
const SPEND_LIMITS: [u32; 5] = [20, 50, 100, 200, 500];

/// Respuesta a un permiso desde la notificación. Lleva lo que se estaba pidiendo: si mientras tanto
/// cambió, no se contesta nada.
struct ToastReply {
    session: u64,
    docked: bool,
    agent: String,
    /// Cuándo pidió permiso y para qué comando.
    asked: Option<(u64, Option<String>)>,
    choice: ToastChoice,
}

#[derive(Default)]
pub(super) struct AlertingState {
    replies: Option<smol::channel::Sender<ToastReply>>,
    listener: Option<Task<()>>,
    awake: bool,
    spend_at: Option<Instant>,
}

/// Aviso de gasto que corresponde mostrar: el nivel (80 o 100 %) y la marca para no repetirlo. La
/// marca lleva el mes y el monto: al cambiar cualquiera se vuelve a avisar.
fn spend_alert(month: &str, cost_micros: u64, limit_usd: u32, notified: &str) -> Option<(u32, String)> {
    let limit = u64::from(limit_usd) * 1_000_000;
    if limit == 0 {
        return None;
    }
    let level = match cost_micros.saturating_mul(100) / limit {
        0..80 => return None,
        80..100 => 80,
        _ => 100,
    };
    let prefix = format!("{month} {limit_usd} ");
    let before = notified
        .strip_prefix(&prefix)
        .and_then(|l| l.parse::<u32>().ok())
        .unwrap_or(0);
    (level > before).then(|| (level, format!("{prefix}{level}")))
}

/// Costo de los registros, en micro-dólares.
fn total_cost(records: &[UsageRecord]) -> u64 {
    records.iter().filter_map(|r| r.cost.micros()).sum()
}

/// Comienzo del mes local (segundos Unix) y su nombre ("2027-01").
fn month_start(now: i64, tz: &TimeZone) -> Option<(i64, String)> {
    let date = jiff::Timestamp::from_second(now)
        .ok()?
        .to_zoned_datetime(tz.clone())
        .date();
    let first = date.first_of_month().to_zoned_datetime(tz.clone()).ok()?;
    Some((
        first.timestamp().as_second(),
        format!("{:04}-{:02}", date.year(), date.month()),
    ))
}

fn hours_label((from, to): (u8, u8)) -> SharedString {
    format!("{from}:00 – {to}:00").into()
}

impl Workspace {
    /// ¿Son horas de silencio? No se muestra ningún aviso; las insignias siguen contando.
    pub(super) fn is_quiet(&self) -> bool {
        jiff::Timestamp::from_second(now_secs_i64())
            .ok()
            .and_then(|now| u8::try_from(now.to_zoned_datetime(TimeZone::system()).hour()).ok())
            .is_some_and(|hour| self.settings.notifications.is_quiet_at(hour))
    }

    // ── Responder desde la notificación ─────────────────────────────────────

    /// Recibe las respuestas de los avisos de Windows mientras Kuntur esté abierto.
    pub(super) fn listen_toast_replies(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let (tx, rx) = smol::channel::unbounded::<ToastReply>();
        self.alerting.replies = Some(tx);
        self.alerting.listener = Some(cx.spawn_in(window, async move |this, cx| {
            while let Ok(reply) = rx.recv().await {
                if this
                    .update_in(cx, |w, window, cx| w.on_toast_reply(&reply, window, cx))
                    .is_err()
                {
                    break;
                }
            }
        }));
    }

    fn on_toast_reply(&mut self, reply: &ToastReply, window: &mut Window, cx: &mut Context<Self>) {
        let (session, docked) = (reply.session, reply.docked);
        if self.sessions.get(session).is_none() {
            return;
        }
        let answer = match reply.choice {
            ToastChoice::Allow => Answer::Allow,
            ToastChoice::Deny => Answer::Deny,
            ToastChoice::Open => {
                self.show_from_tray(window, cx);
                self.go_to_terminal(session, docked, window, cx);
                return;
            }
        };
        // Solo si sigue pidiendo lo mismo que decía el aviso.
        if reply.asked.is_some() && self.asked_permission(session, docked) == reply.asked {
            self.answer_permission(session, docked, &reply.agent, answer, cx);
        } else {
            self.show_notice(t(T::ToastStale), cx);
        }
    }

    /// El permiso que pide la terminal ahora: desde cuándo y para qué comando.
    fn asked_permission(&self, session: u64, docked: bool) -> Option<(u64, Option<String>)> {
        self.exact_agent(session, docked)
            .filter(|p| p.state == ExactState::Permission)
            .map(|p| (p.since, p.command.clone()))
    }

    /// Notificación de Windows de un agente; si pide permiso, con el comando y los botones.
    pub(super) fn system_toast(&self, alert: &Alert, cx: &App) {
        let (session, docked) = (alert.key.session, alert.key.docked);
        let what = match alert.kind {
            AlertKind::Waiting => t(T::ToastWaiting),
            AlertKind::Permission => t(T::ToastPermission),
            AlertKind::Finished => t(T::ToastFinished),
        };
        let place = crate::agents_panel::place(&self.tab_label(session, cx), docked);
        let asked = (alert.kind == AlertKind::Permission)
            .then(|| self.asked_permission(session, docked))
            .flatten();
        let command = asked.as_ref().and_then(|(_, command)| command.clone());
        let can_reply = self.settings.notifications.reply
            && can_answer(&alert.agent)
            && command.as_deref().is_some_and(fits_in_toast);
        let toast = SystemToast {
            title: format!("{} {what}", self.agent_name(&alert.agent)),
            body: format!("{} «{place}»", t(T::ToastSession)),
            command,
            buttons: can_reply.then(|| [t(T::ToastAllowOnce), t(T::WorkingDeny)]),
        };
        let (replies, agent) = (self.alerting.replies.clone(), alert.agent.clone());
        show_system_toast(toast, move |choice| {
            if let Some(tx) = &replies {
                // Sin receptor, Kuntur se está cerrando: no hay a quién contestar.
                let _ = tx.try_send(ToastReply {
                    session,
                    docked,
                    agent: agent.clone(),
                    asked: asked.clone(),
                    choice,
                });
            }
        });
    }

    // ── No suspender ────────────────────────────────────────────────────────

    /// En cada lectura del monitor: con el ajuste encendido y algún agente trabajando, Windows no
    /// suspende la PC.
    pub(super) fn sync_keep_awake(&mut self, cx: &App) {
        let wanted = self.settings.keep_awake
            && self
                .agent_rows(cx)
                .iter()
                .any(|r| crate::sidebar::AgentStatus::of(r) == crate::sidebar::AgentStatus::Working);
        if wanted != self.alerting.awake {
            self.alerting.awake = wanted;
            crate::keep_awake::set(wanted);
        }
    }

    // ── Gasto del mes ───────────────────────────────────────────────────────

    /// Cada diez minutos, con el aviso encendido: suma el gasto estimado del mes fuera del hilo de la
    /// interfaz. Solo avisa; no detiene a ningún agente.
    pub(super) fn check_spend(&mut self, cx: &mut Context<Self>) {
        let due = self.alerting.spend_at.is_none_or(|at| at.elapsed() >= SPEND_CHECK);
        if !self.settings.alerts || !self.settings.notifications.spend || !due || crate::monitor::in_smoke_test() {
            return;
        }
        let Some(home) = self.home.clone() else { return };
        self.alerting.spend_at = Some(Instant::now());
        cx.spawn(async move |this, cx| {
            let spent = cx
                .background_executor()
                .spawn(async move {
                    let (since, month) = month_start(now_secs_i64(), &TimeZone::system())?;
                    let mut records = usage_view::load_real(&home, since);
                    usage_view::load_prices().0.apply(&mut records);
                    Some((month, total_cost(&records)))
                })
                .await;
            if let Some((month, cost)) = spent {
                let _ = this.update(cx, |w, cx| w.show_spend_alert(&month, cost, cx));
            }
        })
        .detach();
    }

    fn show_spend_alert(&mut self, month: &str, cost_micros: u64, cx: &mut Context<Self>) {
        // En silencio no se anota: se avisa en la primera lectura después.
        if self.is_quiet() {
            return;
        }
        let prefs = &self.settings.notifications;
        let Some((level, mark)) = spend_alert(month, cost_micros, prefs.spend_usd, &prefs.spend_notified) else {
            return;
        };
        let title = t(if level >= 100 { T::SpendReached } else { T::SpendNear }).to_string();
        let body = format!(
            "{} {} US$ {}",
            crate::usage_format::usd(cost_micros),
            t(T::WorkingOf),
            prefs.spend_usd
        );
        let system = !self.window_active || !prefs.only_background;
        self.settings.notifications.spend_notified = mark;
        self.persist();
        if system && crate::notify::toasts_allowed_now(true) {
            crate::notify::show_toast(title.clone(), body.clone());
        }
        if self.window_active {
            let toast = Toast {
                icon: ToastIcon::Agent(String::new()),
                title,
                body: Some(body),
                mono: false,
                buttons: Vec::new(),
                sticky: false,
            };
            self.show_toast(toast, cx);
        }
    }

    // ── Configuración ───────────────────────────────────────────────────────

    /// Cambia una fila de esta parte (clic en el interruptor, Enter o ←/→).
    pub(super) fn change_alerting(&mut self, row: Row, forward: bool, cx: &mut Context<Self>) {
        let n = &mut self.settings.notifications;
        match row {
            Row::Quiet => n.quiet = !n.quiet,
            Row::QuietHours => {
                (n.quiet_from, n.quiet_to) = crate::keynav::cycle(&QUIET_HOURS, (n.quiet_from, n.quiet_to), forward);
            }
            Row::Spend => {
                n.spend = !n.spend;
                self.alerting.spend_at = None;
            }
            Row::SpendLimit => {
                n.spend_usd = crate::keynav::cycle(&SPEND_LIMITS, n.spend_usd, forward);
                self.alerting.spend_at = None;
            }
            Row::Reply => n.reply = !n.reply,
            _ => self.settings.keep_awake = !self.settings.keep_awake,
        }
        self.persist();
        self.sync_keep_awake(cx);
    }

    /// Dibuja una fila de esta parte.
    pub(super) fn alerting_row(&self, row: Row, cx: &mut Context<Self>) -> AnyElement {
        let n = &self.settings.notifications;
        let alerts = self.settings.alerts;
        match row {
            Row::Quiet => self.switch_row(row, n.quiet, alerts, cx),
            Row::QuietHours => {
                let now = (n.quiet_from, n.quiet_to);
                let options = QUIET_HOURS.iter().map(|&h| (hours_label(h), h == now)).collect();
                let pick = |this: &mut Self, i: usize, _: &mut Window, _: &mut Context<Self>| {
                    let n = &mut this.settings.notifications;
                    (n.quiet_from, n.quiet_to) = QUIET_HOURS[i];
                    this.persist();
                };
                let control = self.segmented(row, options, pick, alerts && n.quiet, cx);
                self.setting_row(row, None, control, cx)
            }
            Row::Spend => self.switch_row(row, n.spend, alerts, cx),
            Row::SpendLimit => {
                let options = SPEND_LIMITS
                    .iter()
                    .map(|&v| (format!("US$ {v}").into(), v == n.spend_usd))
                    .collect();
                let pick = |this: &mut Self, i: usize, _: &mut Window, _: &mut Context<Self>| {
                    this.settings.notifications.spend_usd = SPEND_LIMITS[i];
                    this.alerting.spend_at = None;
                    this.persist();
                };
                let control = self.segmented(row, options, pick, alerts && n.spend, cx);
                self.setting_row(row, None, control, cx)
            }
            Row::Reply => self.switch_row(row, n.reply, alerts, cx),
            _ => self.switch_row(row, self.settings.keep_awake, true, cx),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{TimeZone, month_start, spend_alert};

    #[test]
    fn avisa_al_80_y_al_llegar_una_vez_por_mes() {
        assert_eq!(spend_alert("2027-01", 39_000_000, 50, ""), None);
        let (level, mark) = spend_alert("2027-01", 40_000_000, 50, "").unwrap();
        assert_eq!((level, mark.as_str()), (80, "2027-01 50 80"));
        assert_eq!(spend_alert("2027-01", 45_000_000, 50, &mark), None, "no se repite");
        let (level, full) = spend_alert("2027-01", 51_000_000, 50, &mark).unwrap();
        assert_eq!(level, 100);
        assert_eq!(spend_alert("2027-01", 90_000_000, 50, &full), None);
        // Otro mes u otro monto empiezan de nuevo.
        assert!(spend_alert("2027-02", 51_000_000, 50, &full).is_some());
        assert!(spend_alert("2027-01", 90_000_000, 100, &full).is_some());
        assert_eq!(spend_alert("2027-01", 90_000_000, 0, ""), None);
    }

    #[test]
    fn el_mes_empieza_a_medianoche_local() {
        let lima = TimeZone::fixed(jiff::tz::offset(-5));
        // 1 de febrero, 02:00 UTC = 31 de enero, 21:00 en Lima.
        let now = "2027-02-01T02:00:00Z".parse::<jiff::Timestamp>().unwrap().as_second();
        let (start, month) = month_start(now, &lima).unwrap();
        assert_eq!(month, "2027-01");
        let first = "2027-01-01T05:00:00Z".parse::<jiff::Timestamp>().unwrap().as_second();
        assert_eq!(start, first);
    }
}

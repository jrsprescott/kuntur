//! Avisos de límite de uso: pasa cada lectura por `crate::limit_alerts` y muestra el aviso (dentro
//! de Kuntur con la ventana al frente; de Windows en segundo plano).

use super::toast_view::{Toast, ToastIcon};
use super::*;
use crate::i18n::{T, t};
use crate::limit_alerts::LimitAlert;

/// "límite de 5 h", "límite semanal" o "límite de uso".
fn window_label(mins: Option<u64>) -> String {
    match mins {
        Some(10_080) => t(T::LimitWeekly).to_string(),
        Some(m) if m >= 60 => format!("{} {} h", t(T::LimitHours), m / 60),
        _ => t(T::LimitAny).to_string(),
    }
}

impl Workspace {
    /// Lo ya avisado antes de cerrar Kuntur (el último dato guardado) no se repite al abrir.
    pub(super) fn seed_limit_alerts(&mut self) {
        let now = now_secs_i64();
        let saved = [
            (AgentKind::Codex, self.codex_limits.clone()),
            (AgentKind::ClaudeCode, self.exact.claude_limits.clone()),
        ];
        for (kind, limits) in saved {
            if let Some(l) = limits {
                let _ = self.limit_alerts.check(kind, &l, now);
            }
        }
    }

    /// Una lectura nueva de los límites de `kind`: avisa si pasó el 80 % o el 95 %.
    pub(super) fn check_limits(&mut self, kind: AgentKind, limits: &Limits, cx: &mut Context<Self>) {
        for alert in self.limit_alerts.check(kind, limits, now_secs_i64()) {
            self.show_limit_alert(&alert, cx);
        }
    }

    fn show_limit_alert(&mut self, alert: &LimitAlert, cx: &mut Context<Self>) {
        let prefs = &self.settings.notifications;
        if !self.settings.alerts || !prefs.limits || self.is_quiet() {
            return;
        }
        let system = !self.window_active || !prefs.only_background;
        let agent = self.catalog.by_usage(alert.agent);
        let title = format!(
            "{}: {} · {} %",
            agent.map_or("Agente", |a| a.name.as_str()),
            window_label(alert.window_mins),
            crate::num::round_u64(alert.pct)
        );
        let body = alert.resets_at.map(|r| {
            let weekly = alert.window_mins.is_some_and(|m| m > 24 * 60);
            let when = if weekly {
                super::usage_card::date_text(r)
            } else {
                super::usage_card::time_text(r)
            };
            format!("{} {when}", t(T::LimitResets))
        });
        let id = agent.map_or_default(|a| a.id.clone());
        if system && crate::notify::toasts_allowed_now(true) {
            crate::notify::show_toast(title.clone(), body.clone().unwrap_or_default());
        }
        if self.window_active {
            let toast = Toast {
                icon: ToastIcon::Agent(id),
                title,
                body,
                mono: false,
                buttons: Vec::new(),
                sticky: false,
            };
            self.show_toast(toast, cx);
        }
    }
}

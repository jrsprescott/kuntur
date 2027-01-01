//! Aviso antes de llegar al límite de uso de un agente (Claude Code, Codex): una vez al pasar el
//! 80 % y otra al pasar el 95 % de cada ventana (5 h, semanal). Lógica pura; los datos son los
//! mismos del anillo y el aviso lo muestra `workspace/limits_view.rs`.

use std::collections::HashMap;

use kuntur_agents::AgentKind;
use kuntur_usage::codex::Limits;

/// Porcentajes que avisan, de menor a mayor.
pub const THRESHOLDS: [f64; 2] = [80.0, 95.0];

/// Dos horas de reinicio que difieren en menos que esto son de la misma ventana.
const SAME_WINDOW_SECS: i64 = 10 * 60;

/// Un límite que acaba de pasar un umbral.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LimitAlert {
    pub agent: AgentKind,
    /// Porcentaje usado.
    pub pct: f64,
    /// Duración de la ventana en minutos (300 = 5 h, 10 080 = semanal), si se conoce.
    pub window_mins: Option<u64>,
    /// Segundos Unix en que se reinicia.
    pub resets_at: Option<i64>,
}

/// Lo último avisado de una ventana.
#[derive(Clone, Copy, Debug, Default)]
struct Seen {
    resets_at: Option<i64>,
    /// Umbrales ya pasados (0 = ninguno).
    level: usize,
}

/// Recuerda qué se avisó, para no repetirlo en cada lectura.
#[derive(Debug, Default)]
pub struct LimitAlerts {
    /// (agente, ¿ventana secundaria?) → lo avisado.
    seen: HashMap<(AgentKind, bool), Seen>,
}

impl LimitAlerts {
    /// Umbrales recién pasados con esta lectura. `now`: segundos Unix.
    ///
    /// Cada terminal de Claude Code manda su propia lectura y una quieta puede traer un porcentaje
    /// viejo: dentro de la misma ventana el nivel solo sube, y una ventana anterior no cuenta.
    pub fn check(&mut self, agent: AgentKind, limits: &Limits, now: i64) -> Vec<LimitAlert> {
        let windows = [
            (
                false,
                limits.primary_pct,
                limits.primary_window_mins,
                limits.primary_resets_at,
            ),
            (
                true,
                limits.secondary_pct,
                limits.secondary_window_mins,
                limits.secondary_resets_at,
            ),
        ];
        let mut out = Vec::new();
        for (secondary, pct, window_mins, resets_at) in windows {
            let Some(pct) = pct.filter(|p| p.is_finite()) else {
                continue;
            };
            // La ventana ya se reinició: el porcentaje es de la anterior.
            if resets_at.is_some_and(|r| r <= now) {
                continue;
            }
            let level = THRESHOLDS.iter().filter(|&&t| pct >= t).count();
            let seen = self.seen.entry((agent, secondary)).or_default();
            match (seen.resets_at, resets_at) {
                (Some(old), Some(new)) if new < old - SAME_WINDOW_SECS => continue,
                (Some(old), Some(new)) if new <= old + SAME_WINDOW_SECS => {}
                // Sin hora de reinicio, solo una bajada dice que la ventana es otra.
                (None, None) if level > 0 => {}
                _ => seen.level = 0,
            }
            seen.resets_at = resets_at;
            if level > seen.level {
                seen.level = level;
                out.push(LimitAlert {
                    agent,
                    pct,
                    window_mins,
                    resets_at,
                });
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const NOW: i64 = 1_800_000_000;
    const RESET: i64 = NOW + 3 * 3600;

    fn limits(five: f64, five_reset: Option<i64>, week: f64) -> Limits {
        Limits {
            primary_pct: Some(five),
            primary_window_mins: Some(300),
            primary_resets_at: five_reset,
            secondary_pct: Some(week),
            secondary_window_mins: Some(10_080),
            secondary_resets_at: Some(NOW + 86_400),
            ts: NOW,
        }
    }

    fn count(a: &mut LimitAlerts, l: &Limits) -> usize {
        a.check(AgentKind::ClaudeCode, l, NOW).len()
    }

    #[test]
    fn avisa_una_vez_por_umbral() {
        let mut a = LimitAlerts::default();
        assert_eq!(count(&mut a, &limits(79.9, Some(RESET), 10.0)), 0);
        let got = a.check(AgentKind::ClaudeCode, &limits(80.0, Some(RESET), 10.0), NOW);
        assert_eq!(got.len(), 1);
        assert_eq!((got[0].window_mins, got[0].resets_at), (Some(300), Some(RESET)));
        assert_eq!(count(&mut a, &limits(90.0, Some(RESET), 10.0)), 0);
        assert_eq!(count(&mut a, &limits(96.0, Some(RESET), 10.0)), 1);
        assert_eq!(count(&mut a, &limits(100.0, Some(RESET), 10.0)), 0);
        // La semanal cuenta aparte, y cada agente también.
        assert_eq!(count(&mut a, &limits(100.0, Some(RESET), 85.0)), 1);
        assert_eq!(
            a.check(AgentKind::Codex, &limits(85.0, Some(RESET), 10.0), NOW).len(),
            1
        );
    }

    #[test]
    fn de_golpe_a_95_es_un_solo_aviso() {
        let mut a = LimitAlerts::default();
        assert_eq!(count(&mut a, &limits(97.0, Some(RESET), 0.0)), 1);
        assert_eq!(count(&mut a, &limits(97.0, Some(RESET), 0.0)), 0);
    }

    #[test]
    fn una_lectura_vieja_no_repite_el_aviso() {
        let mut a = LimitAlerts::default();
        assert_eq!(count(&mut a, &limits(85.0, Some(RESET), 0.0)), 1);
        // Otra terminal, quieta, con un porcentaje anterior (y la hora corrida unos segundos).
        assert_eq!(count(&mut a, &limits(60.0, Some(RESET - 30), 0.0)), 0);
        assert_eq!(count(&mut a, &limits(86.0, Some(RESET), 0.0)), 0);
    }

    #[test]
    fn una_ventana_nueva_vuelve_a_avisar() {
        let mut a = LimitAlerts::default();
        assert_eq!(count(&mut a, &limits(85.0, Some(RESET), 0.0)), 1);
        let next = Some(RESET + 5 * 3600);
        assert_eq!(count(&mut a, &limits(5.0, next, 0.0)), 0);
        // La lectura de la ventana anterior ya no cuenta.
        assert_eq!(count(&mut a, &limits(99.0, Some(RESET), 0.0)), 0);
        assert_eq!(count(&mut a, &limits(81.0, next, 0.0)), 1);
        // Ventana ya reiniciada: el dato guardado es viejo.
        let mut b = LimitAlerts::default();
        assert_eq!(count(&mut b, &limits(99.0, Some(NOW - 1), 0.0)), 0);
    }

    #[test]
    fn sin_hora_de_reinicio() {
        let mut a = LimitAlerts::default();
        assert_eq!(count(&mut a, &limits(85.0, None, 0.0)), 1);
        assert_eq!(count(&mut a, &limits(86.0, None, 0.0)), 0);
        assert_eq!(count(&mut a, &limits(3.0, None, 0.0)), 0);
        assert_eq!(count(&mut a, &limits(85.0, None, 0.0)), 1);
        assert_eq!(count(&mut a, &limits(f64::NAN, None, 0.0)), 0);
    }
}

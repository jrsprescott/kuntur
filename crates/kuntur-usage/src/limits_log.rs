//! Historial de los límites de uso de cada agente (sesión de 5 h y semana): el último dato se
//! guarda para mostrar el anillo del panel desde el arranque, y la serie de la semana dibuja el
//! gráfico de la tarjeta de uso. Un archivo JSON Lines pequeño: una línea por lectura, como mucho
//! una cada [`MIN_GAP_SECS`] por agente si el porcentaje no cambió, y nada de más de [`KEEP_SECS`].

use std::fs::{self, OpenOptions};
use std::io::{self, Write as _};
use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use crate::codex::Limits;
use crate::model::AgentKind;

/// Largo de la ventana semanal (s).
pub const WEEK_SECS: i64 = 7 * 24 * 60 * 60;
/// Lo que se conserva: una semana y un día (la ventana anterior completa no hace falta).
const KEEP_SECS: i64 = WEEK_SECS + 24 * 60 * 60;
/// Sin cambio de porcentaje, una lectura por agente cada 10 minutos alcanza para el gráfico.
const MIN_GAP_SECS: i64 = 10 * 60;

/// Una lectura de los límites de un agente (`limits.ts` = cuándo se leyó).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Sample {
    #[serde(rename = "agente")]
    pub agent: AgentKind,
    #[serde(rename = "limites")]
    pub limits: Limits,
}

/// Historial en memoria y su archivo.
#[derive(Debug)]
pub struct LimitsLog {
    path: PathBuf,
    samples: Vec<Sample>,
}

impl LimitsLog {
    /// Lee el archivo (si no existe o tiene líneas rotas, las ignora) y descarta lo viejo. Si
    /// descartó algo, reescribe el archivo.
    pub fn open(path: PathBuf, now: i64) -> Self {
        let text = fs::read_to_string(&path).unwrap_or_default();
        let read: Vec<Sample> = text.lines().filter_map(|l| serde_json::from_str(l).ok()).collect();
        let total = read.len();
        let samples: Vec<Sample> = read.into_iter().filter(|s| now - s.limits.ts <= KEEP_SECS).collect();
        let log = Self { path, samples };
        if log.samples.len() != total {
            // Mejor esfuerzo: si no se puede reescribir, el archivo solo queda más largo.
            let _ = log.rewrite();
        }
        log
    }

    /// Última lectura del agente.
    pub fn latest(&self, agent: AgentKind) -> Option<&Limits> {
        self.samples.iter().rev().find(|s| s.agent == agent).map(|s| &s.limits)
    }

    /// Guarda la lectura si cambió algún porcentaje o pasaron [`MIN_GAP_SECS`] desde la anterior.
    /// Devuelve si la guardó.
    ///
    /// # Errors
    ///
    /// Si no se puede escribir el archivo (la lectura queda igual en memoria).
    pub fn record(&mut self, agent: AgentKind, limits: &Limits) -> io::Result<bool> {
        let due = self.latest(agent).is_none_or(|last| {
            last.primary_pct != limits.primary_pct
                || last.secondary_pct != limits.secondary_pct
                || limits.ts - last.ts >= MIN_GAP_SECS
        });
        if !due {
            return Ok(false);
        }
        let sample = Sample {
            agent,
            limits: limits.clone(),
        };
        let line = serde_json::to_string(&sample).map_err(io::Error::other)?;
        self.samples.push(sample);
        if let Some(dir) = self.path.parent() {
            fs::create_dir_all(dir)?;
        }
        let mut file = OpenOptions::new().create(true).append(true).open(&self.path)?;
        writeln!(file, "{line}")?;
        Ok(true)
    }

    /// Porcentaje semanal usado en la ventana que termina en `window_end`: (segundos Unix, %),
    /// en orden.
    pub fn week_series(&self, agent: AgentKind, window_end: i64) -> Vec<(i64, f64)> {
        let start = window_end - WEEK_SECS;
        let mut series: Vec<(i64, f64)> = self
            .samples
            .iter()
            .filter(|s| s.agent == agent)
            .filter(|s| s.limits.secondary_resets_at == Some(window_end) && s.limits.ts >= start)
            .filter_map(|s| s.limits.secondary_pct.map(|p| (s.limits.ts, p)))
            .collect();
        series.sort_by_key(|&(ts, _)| ts);
        series
    }

    fn rewrite(&self) -> io::Result<()> {
        let mut text = String::new();
        for s in &self.samples {
            text.push_str(&serde_json::to_string(s).map_err(io::Error::other)?);
            text.push('\n');
        }
        let tmp = self.path.with_extension("jsonl.tmp");
        fs::write(&tmp, text)?;
        fs::rename(&tmp, &self.path)
    }
}

/// Los límites vigentes en `now`: una ventana que ya se reinició vuelve a 0 % (el dato guardado es
/// de la anterior) y deja de tener hora de reinicio conocida.
pub fn current(limits: &Limits, now: i64) -> Limits {
    let mut out = limits.clone();
    if out.primary_resets_at.is_some_and(|r| r <= now) {
        out.primary_pct = Some(0.0);
        out.primary_resets_at = None;
    }
    if out.secondary_resets_at.is_some_and(|r| r <= now) {
        out.secondary_pct = Some(0.0);
        out.secondary_resets_at = None;
    }
    out
}

/// Uso semanal proyectado al reiniciar si sigue el ritmo medio desde que empezó la ventana.
/// `None` antes de que pase una hora (con tan poco, la proyección no dice nada).
pub fn projected_pct(used_pct: f64, window_end: i64, now: i64) -> Option<f64> {
    const MIN_ELAPSED_SECS: i64 = 60 * 60;
    let elapsed = now - (window_end - WEEK_SECS);
    if !(MIN_ELAPSED_SECS..WEEK_SECS).contains(&elapsed) || !used_pct.is_finite() {
        return None;
    }
    let ratio = f64::from(u32::try_from(WEEK_SECS).ok()?) / f64::from(u32::try_from(elapsed).ok()?);
    Some(used_pct * ratio)
}

#[cfg(test)]
mod tests {
    use super::*;

    const NOW: i64 = 1_800_000_000;

    fn limits(ts: i64, five_hour: f64, week: f64) -> Limits {
        Limits {
            primary_pct: Some(five_hour),
            primary_window_mins: Some(300),
            primary_resets_at: Some(NOW + 3_600),
            secondary_pct: Some(week),
            secondary_window_mins: Some(10_080),
            secondary_resets_at: Some(NOW + 2 * 24 * 3_600),
            ts,
        }
    }

    fn temp_path(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("kuntur-limits-{}-{name}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        dir.join("limites.jsonl")
    }

    #[test]
    fn guarda_y_vuelve_a_leer_el_ultimo_dato() {
        let path = temp_path("leer");
        let mut log = LimitsLog::open(path.clone(), NOW);
        assert!(log.latest(AgentKind::ClaudeCode).is_none());
        assert!(
            log.record(AgentKind::ClaudeCode, &limits(NOW, 30.0, 20.0))
                .expect("escribir")
        );
        assert!(log.record(AgentKind::Codex, &limits(NOW, 5.0, 1.0)).expect("escribir"));

        let log = LimitsLog::open(path, NOW + 60);
        assert_eq!(log.latest(AgentKind::ClaudeCode), Some(&limits(NOW, 30.0, 20.0)));
        assert_eq!(log.latest(AgentKind::Codex).and_then(|l| l.primary_pct), Some(5.0));
    }

    #[test]
    fn sin_cambios_espera_diez_minutos_para_volver_a_guardar() {
        let mut log = LimitsLog::open(temp_path("espaciar"), NOW);
        assert!(
            log.record(AgentKind::ClaudeCode, &limits(NOW, 30.0, 20.0))
                .expect("escribir")
        );
        assert!(
            !log.record(AgentKind::ClaudeCode, &limits(NOW + 60, 30.0, 20.0))
                .expect("escribir")
        );
        assert!(
            log.record(AgentKind::ClaudeCode, &limits(NOW + 120, 31.0, 20.0))
                .expect("escribir"),
            "cambió el %"
        );
        assert!(
            log.record(AgentKind::ClaudeCode, &limits(NOW + 120 + MIN_GAP_SECS, 31.0, 20.0))
                .expect("escribir")
        );
    }

    #[test]
    fn descarta_lo_viejo_y_las_lineas_rotas() {
        let path = temp_path("viejo");
        let mut log = LimitsLog::open(path.clone(), NOW);
        log.record(AgentKind::ClaudeCode, &limits(NOW - KEEP_SECS - 1, 10.0, 5.0))
            .expect("escribir");
        log.record(AgentKind::ClaudeCode, &limits(NOW, 30.0, 20.0))
            .expect("escribir");
        let mut file = OpenOptions::new().append(true).open(&path).expect("abrir");
        writeln!(file, "esto no es json").expect("escribir");

        let log = LimitsLog::open(path.clone(), NOW);
        assert_eq!(log.samples.len(), 1);
        assert_eq!(
            fs::read_to_string(&path).expect("leer").lines().count(),
            1,
            "se reescribió"
        );
    }

    #[test]
    fn serie_de_la_semana_en_orden_y_solo_de_esa_ventana() {
        let mut log = LimitsLog::open(temp_path("serie"), NOW);
        let end = NOW + 2 * 24 * 3_600;
        log.record(AgentKind::ClaudeCode, &limits(NOW - 3_600, 30.0, 10.0))
            .expect("escribir");
        log.record(AgentKind::ClaudeCode, &limits(NOW, 30.0, 15.0))
            .expect("escribir");
        let mut other_week = limits(NOW + 60, 30.0, 99.0);
        other_week.secondary_resets_at = Some(end + WEEK_SECS);
        log.record(AgentKind::ClaudeCode, &other_week).expect("escribir");
        log.record(AgentKind::Codex, &limits(NOW, 1.0, 50.0)).expect("escribir");

        assert_eq!(
            log.week_series(AgentKind::ClaudeCode, end),
            vec![(NOW - 3_600, 10.0), (NOW, 15.0)]
        );
    }

    #[test]
    fn una_ventana_vencida_vuelve_a_cero() {
        let l = limits(NOW, 80.0, 40.0);
        let later = current(&l, NOW + 3_600);
        assert_eq!(later.primary_pct, Some(0.0), "la sesión de 5 h se reinició");
        assert_eq!(later.primary_resets_at, None);
        assert_eq!(later.secondary_pct, Some(40.0), "la semana sigue");
        assert_eq!(current(&l, NOW), l);
    }

    #[test]
    fn proyeccion_al_ritmo_medio() {
        let end = NOW + 3 * 24 * 3_600 + 12 * 3_600; // pasó la mitad de la semana
        let p = projected_pct(20.0, end, NOW).expect("hay proyección");
        assert!((p - 40.0).abs() < 1e-9, "{p}");
        assert_eq!(
            projected_pct(20.0, NOW + WEEK_SECS - 60, NOW),
            None,
            "menos de una hora"
        );
        assert_eq!(projected_pct(20.0, NOW, NOW), None, "la ventana ya terminó");
    }
}

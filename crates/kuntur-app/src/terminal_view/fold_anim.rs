//! Plegar y desplegar la salida de un comando con animación: en vez de desaparecer de golpe, la
//! salida se cierra (o se abre) línea a línea en 180 ms, con una curva que frena al final.
//!
//! La terminal es una cuadrícula: no se puede achicar una fila a la mitad. Lo que se anima es
//! cuántas líneas de la salida se ven (`kuntur_term::fold::partially_hidden`); con 180 ms y una
//! pantalla de unas 40 filas, eso se ve como un cierre suave. Con "reducir movimiento" se pliega de
//! una, como antes.
//!
//! `KUNTUR_SMOKE_FOLD_FREEZE=0.5` (prueba de humo) deja la animación quieta en ese punto, para
//! poder capturarla.

use std::time::{Duration, Instant};

use gpui_kit::*;
use kuntur_term::fold::Folding;

use super::TerminalView;

/// Lo que tarda en plegarse o desplegarse.
const FOLD_TIME: Duration = Duration::from_millis(180);

/// Un pliegue en curso.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct FoldAnim {
    /// La salida que se pliega o despliega.
    first: i64,
    last: i64,
    /// `true` = se está plegando (la salida se cierra).
    folding: bool,
    started: Instant,
    /// Prueba de humo: quieta en este punto (0 → 1).
    frozen: Option<f32>,
}

/// Curva que arranca rápido y frena al final.
fn ease_out_cubic(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    1.0 - (1.0 - t).powi(3)
}

impl FoldAnim {
    pub(super) fn new(first: i64, last: i64, folding: bool, started: Instant) -> Self {
        Self {
            first,
            last,
            folding,
            started,
            frozen: None,
        }
    }

    /// El pliegue a dibujar en `now`, o `None` si ya terminó (se dibuja el estado final).
    pub(super) fn frame(&self, now: Instant) -> Option<Folding> {
        let t = if let Some(t) = self.frozen {
            t
        } else {
            let elapsed = now.saturating_duration_since(self.started);
            if elapsed >= FOLD_TIME {
                return None;
            }
            elapsed.as_secs_f32() / FOLD_TIME.as_secs_f32()
        };
        let p = ease_out_cubic(t);
        let open = if self.folding { 1.0 - p } else { p };
        Some(Folding {
            first: self.first,
            last: self.last,
            visible: crate::num::round_u32(f64::from(open.clamp(0.0, 1.0) * 1000.0)),
        })
    }
}

impl TerminalView {
    /// Se acaba de plegar o desplegar el comando que empieza en `start`: anima el cambio.
    pub(super) fn fold_toggled(&mut self, start: i64, cx: &App) {
        self.fold_anim = None;
        if cx.reduce_motion() {
            return;
        }
        let Some(block) = self
            .pane
            .block_at_line(start)
            .filter(|b| b.start == start && b.output <= b.end)
        else {
            return;
        };
        let mut anim = FoldAnim::new(block.output, block.end, block.folded, Instant::now());
        anim.frozen = std::env::var("KUNTUR_SMOKE_FOLD_FREEZE")
            .ok()
            .and_then(|v| v.parse::<f32>().ok())
            .map(|t| t.clamp(0.0, 1.0));
        self.fold_anim = Some(anim);
    }

    /// El pliegue a dibujar en este cuadro; mientras dura, pide el siguiente.
    pub(super) fn fold_frame(&mut self, window: &mut Window) -> Option<Folding> {
        let frame = self.fold_anim?.frame(Instant::now());
        match frame {
            Some(_) if self.fold_anim.is_some_and(|a| a.frozen.is_none()) => window.request_animation_frame(),
            Some(_) => {}
            None => self.fold_anim = None,
        }
        frame
    }
}

#[cfg(test)]
mod tests {
    use std::time::{Duration, Instant};

    use super::{FOLD_TIME, FoldAnim, ease_out_cubic};

    #[test]
    fn plegar_cierra_la_salida_y_desplegar_la_abre() {
        let t0 = Instant::now();
        let plegar = FoldAnim::new(10, 19, true, t0);
        let abrir = FoldAnim::new(10, 19, false, t0);
        let visible = |a: &FoldAnim, ms| a.frame(t0 + Duration::from_millis(ms)).map(|f| f.visible);
        assert_eq!(visible(&plegar, 0), Some(1000), "empieza toda a la vista");
        assert_eq!(visible(&abrir, 0), Some(0), "empieza plegada");
        let (p, a) = (visible(&plegar, 90), visible(&abrir, 90));
        assert!(
            p.is_some_and(|v| v < 500),
            "a la mitad del tiempo ya se cerró más de la mitad"
        );
        assert!(a.is_some_and(|v| v > 500));
        assert_eq!(visible(&plegar, 180), None, "terminó: se dibuja el estado final");
        let f = plegar.frame(t0).map(|f| (f.first, f.last));
        assert_eq!(f, Some((10, 19)));
    }

    #[test]
    fn dura_menos_de_un_quinto_de_segundo() {
        assert!(FOLD_TIME <= Duration::from_millis(200));
    }

    #[test]
    fn la_curva_va_de_cero_a_uno_y_frena_al_final() {
        assert!(ease_out_cubic(0.0).abs() < f32::EPSILON);
        assert!((ease_out_cubic(1.0) - 1.0).abs() < f32::EPSILON);
        assert!((ease_out_cubic(2.0) - 1.0).abs() < f32::EPSILON);
        assert!(ease_out_cubic(0.5) > 0.5);
    }

    #[test]
    fn quieta_para_la_prueba_de_humo() {
        let t0 = Instant::now();
        let mut a = FoldAnim::new(0, 9, true, t0);
        a.frozen = Some(0.5);
        let later = t0 + Duration::from_secs(5);
        assert!(a.frame(later).is_some(), "no termina");
    }
}

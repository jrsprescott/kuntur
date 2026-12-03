//! Cursor que se desliza (como Neovide y Ghostty): al escribir, borrar o moverse con las flechas el
//! cursor viaja a su celda nueva en vez de saltar. Solo dentro de la misma fila o a la siguiente:
//! un salto largo (limpiar la pantalla, salida rápida) es inmediato para que no "persiga" al texto.
//! Con "reducir movimiento" (Windows → Accesibilidad → Efectos de animación) no se anima.

use std::time::{Duration, Instant};

/// Lo que tarda en llegar.
const SLIDE: Duration = Duration::from_millis(90);

/// Estado del deslizamiento entre cuadros.
#[derive(Clone, Copy, Debug, Default)]
pub(super) struct CursorSlide {
    /// Celda (columna, fila) a la que va.
    target: Option<(usize, usize)>,
    /// Desde dónde salió (en celdas, puede ser fraccionario si se cambió de destino a mitad).
    from: (f32, f32),
    start: Option<Instant>,
}

impl CursorSlide {
    /// Posición (en celdas) donde dibujar el cursor para `target` en el instante `now`, y si sigue
    /// en movimiento (hay que pedir otro cuadro).
    pub(super) fn update(&mut self, target: (usize, usize), now: Instant, animate: bool) -> ((f32, f32), bool) {
        if self.target != Some(target) {
            let here = self.position(now);
            let near = self.target.is_some_and(|(_, row)| row.abs_diff(target.1) <= 1);
            self.from = if animate && near { here } else { cells(target) };
            self.target = Some(target);
            self.start = Some(now);
        }
        let pos = self.position(now);
        (pos, pos != cells(target))
    }

    /// Olvida el recorrido (cursor oculto): al volver aparece donde esté, sin viajar.
    pub(super) fn reset(&mut self) {
        *self = Self::default();
    }

    fn position(&self, now: Instant) -> (f32, f32) {
        let (Some(target), Some(start)) = (self.target, self.start) else {
            return self.from;
        };
        let to = cells(target);
        let t = (now.saturating_duration_since(start).as_secs_f32() / SLIDE.as_secs_f32()).min(1.0);
        if t >= 1.0 {
            return to;
        }
        // Sale rápido y frena al llegar (ease-out cúbico).
        let e = 1.0 - (1.0 - t).powi(3);
        (
            self.from.0 + (to.0 - self.from.0) * e,
            self.from.1 + (to.1 - self.from.1) * e,
        )
    }
}

fn cells((col, row): (usize, usize)) -> (f32, f32) {
    (col as f32, row as f32)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn aparece_en_su_lugar_la_primera_vez() {
        let mut s = CursorSlide::default();
        let now = Instant::now();
        assert_eq!(s.update((4, 2), now, true), ((4.0, 2.0), false));
    }

    #[test]
    fn se_desliza_a_la_celda_nueva() {
        let mut s = CursorSlide::default();
        let t0 = Instant::now();
        s.update((4, 2), t0, true);
        let t1 = t0 + Duration::from_millis(500);
        // Recién movido: todavía en la celda vieja.
        assert_eq!(s.update((8, 2), t1, true), ((4.0, 2.0), true));
        // A mitad de camino: entre las dos, más cerca de la nueva (frena al llegar).
        let ((x, y), moving) = s.update((8, 2), t1 + SLIDE / 2, true);
        assert!(moving && x > 6.0 && x < 8.0 && (y - 2.0).abs() < f32::EPSILON, "{x}");
        // Al terminar: en la nueva y quieto.
        assert_eq!(s.update((8, 2), t1 + SLIDE, true), ((8.0, 2.0), false));
    }

    #[test]
    fn salta_si_no_hay_que_animar_o_si_el_salto_es_largo() {
        let mut s = CursorSlide::default();
        let t0 = Instant::now();
        s.update((4, 2), t0, true);
        assert_eq!(s.update((9, 2), t0, false), ((9.0, 2.0), false), "reducir movimiento");
        assert_eq!(s.update((0, 20), t0, true), ((0.0, 20.0), false), "salto largo");
        // Pasar a la línea siguiente (Enter, ajuste de línea) sí se anima.
        assert!(s.update((0, 21), t0, true).1);
    }

    #[test]
    fn cambiar_de_destino_a_mitad_sigue_desde_donde_iba() {
        let mut s = CursorSlide::default();
        let t0 = Instant::now();
        s.update((0, 0), t0, true);
        s.update((10, 0), t0, true);
        let mid = t0 + SLIDE / 2;
        let ((x, _), _) = s.update((10, 0), mid, true);
        // Nuevo destino: arranca en la posición intermedia, no salta a 10 ni vuelve a 0.
        assert_eq!(s.update((12, 0), mid, true).0, (x, 0.0));
    }

    #[test]
    fn despues_de_ocultarse_aparece_sin_viajar() {
        let mut s = CursorSlide::default();
        let t0 = Instant::now();
        s.update((4, 2), t0, true);
        s.reset();
        assert_eq!(s.update((5, 2), t0, true), ((5.0, 2.0), false));
    }
}

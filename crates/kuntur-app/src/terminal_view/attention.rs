//! Avisos visuales de la terminal:
//! - **Campana visual**: BEL (`\a`) hace parpadear el borde de la terminal (Windows Terminal,
//!   `WezTerm`). Sin sonido. Con "reducir movimiento" el borde se ve fijo un instante, sin fundido.
//! - **Panel sin foco atenuado**: con la terminal principal y la acoplada a la vista, la que no
//!   tiene el teclado se ve más apagada, así se sabe dónde se escribe (`WezTerm`, Ghostty).

use std::time::{Duration, Instant};

use gpui_kit::*;

use super::TerminalView;

/// Cuánto dura el parpadeo.
pub(super) const BELL: Duration = Duration::from_millis(350);
/// Cuánto se apaga la terminal sin foco (opacidad del velo del color de fondo).
const DIM: f32 = 0.35;

#[derive(Clone, Copy, Debug, Default)]
pub(super) struct Attention {
    /// Campanas recibidas (cada una reinicia el parpadeo).
    bells: u64,
    bell_until: Option<Instant>,
    /// Hay otra terminal de la sesión a la vista (principal + acoplada).
    split: bool,
}

impl Attention {
    /// Sonó la campana en `now`: devuelve su número (identifica la animación).
    pub(super) fn ring(&mut self, now: Instant) -> u64 {
        self.bells += 1;
        self.bell_until = Some(now + BELL);
        self.bells
    }

    /// El número de la campana que está parpadeando en `now`, si hay.
    pub(super) fn flashing(&self, now: Instant) -> Option<u64> {
        self.bell_until.filter(|&until| now < until).map(|_| self.bells)
    }

    /// ¿Cambió? (para no redibujar por nada).
    pub(super) fn set_split(&mut self, split: bool) -> bool {
        std::mem::replace(&mut self.split, split) != split
    }

    /// Se atenúa la terminal que no tiene el teclado si la otra está a la vista.
    pub(super) fn dimmed(&self, focused: bool) -> bool {
        self.split && !focused
    }
}

impl TerminalView {
    /// La sesión muestra (o deja de mostrar) las dos terminales a la vez.
    pub fn set_split(&mut self, split: bool, cx: &mut Context<Self>) {
        if self.attention.set_split(split) {
            cx.notify();
        }
    }

    /// Si sonó la campana, arranca el parpadeo y agenda el redibujo que lo quita.
    pub(super) fn check_bell(&mut self, cx: &mut Context<Self>) {
        if !self.pane.take_bell() {
            return;
        }
        self.attention.ring(Instant::now());
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(BELL).await;
            let _ = this.update(cx, |_, cx| cx.notify());
        })
        .detach();
    }

    /// Velos sobre la terminal: atenuado sin foco y el borde de la campana.
    pub(super) fn render_attention(&self, focused: bool, cx: &App) -> Vec<AnyElement> {
        let mut out = Vec::new();
        if self.attention.dimmed(focused) {
            let veil = super::to_color(self.palette.bg).opacity(DIM);
            out.push(div().absolute().inset_0().bg(veil).into_any_element());
        }
        if let Some(n) = self.attention.flashing(Instant::now()) {
            let color = super::to_color(self.palette.cursor);
            let flash = div()
                .absolute()
                .inset_0()
                .border_2()
                .border_color(color)
                .bg(color.opacity(0.06));
            out.push(if cx.reduce_motion() {
                flash.into_any_element()
            } else {
                flash
                    .with_animation(("bell", n), Animation::new(BELL).with_easing(ease_in_out), |el, t| {
                        el.opacity(1.0 - t)
                    })
                    .into_any_element()
            });
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::{Attention, BELL};
    use std::time::{Duration, Instant};

    #[test]
    fn la_campana_parpadea_un_rato() {
        let mut a = Attention::default();
        let t0 = Instant::now();
        assert_eq!(a.flashing(t0), None);
        assert_eq!(a.ring(t0), 1);
        assert_eq!(a.flashing(t0 + BELL / 2), Some(1));
        assert_eq!(a.flashing(t0 + BELL), None, "ya terminó");
        // Otra campana reinicia el parpadeo con otro número (otra animación).
        assert_eq!(a.ring(t0 + Duration::from_secs(1)), 2);
        assert_eq!(a.flashing(t0 + Duration::from_secs(1)), Some(2));
    }

    #[test]
    fn solo_se_atenua_sin_foco_y_con_la_otra_terminal_a_la_vista() {
        let mut a = Attention::default();
        assert!(!a.dimmed(false), "sola en la sesión: nunca");
        assert!(a.set_split(true));
        assert!(!a.set_split(true), "sin cambio");
        assert!(a.dimmed(false));
        assert!(!a.dimmed(true), "la que tiene el teclado se ve normal");
    }
}

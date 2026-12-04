//! Sombra del encabezado fijo (Ronda 2): debajo de la barra del comando que queda pegada arriba, una
//! franja de pocos píxeles que va del color de sombra a transparente, para que se note que flota
//! sobre la salida que pasa por debajo. GPUI no tiene aquí una sombra usable para lo que se pinta a
//! mano en el lienzo de la terminal: se imita con un degradado.

use gpui_kit::*;
use kuntur_term::Rgb8;

/// Alto de la franja.
const HEIGHT: f32 = 10.0;
/// Cuánto entra la franja por los lados (no asoma bajo las esquinas redondeadas).
const INSET: f32 = 4.0;

/// Luminancia relativa aproximada (0 negro, 1 blanco) de un color de fondo.
fn luminance(c: Rgb8) -> f32 {
    (0.2126 * f32::from(c.r) + 0.7152 * f32::from(c.g) + 0.0722 * f32::from(c.b)) / 255.0
}

/// Opacidad de la sombra sobre un fondo `bg`: marcada en los temas oscuros (si no, no se ve) y
/// suave en los claros (si no, ensucia).
pub(super) fn alpha(bg: Rgb8) -> f32 {
    if luminance(bg) < 0.5 { 0.7 } else { 0.2 }
}

/// Color de la sombra sobre un fondo `bg`.
pub(super) fn color(bg: Rgb8) -> Hsla {
    black().opacity(alpha(bg))
}

/// Dónde va la franja debajo de `bar`.
pub(super) fn strip(bar: Bounds<Pixels>) -> Bounds<Pixels> {
    Bounds::new(
        point(bar.origin.x + px(INSET), bar.origin.y + bar.size.height),
        size((bar.size.width - px(INSET * 2.0)).max(px(0.)), px(HEIGHT)),
    )
}

/// Pinta la sombra debajo de `bar` (antes que la barra, que tapa el comienzo).
pub(super) fn paint(bar: Bounds<Pixels>, shadow: Hsla, window: &mut Window) {
    // 180°: de arriba (sombra) hacia abajo (transparente, del mismo tono para no agrisar).
    let gradient = linear_gradient(
        180.0,
        linear_color_stop(shadow, 0.0),
        linear_color_stop(shadow.opacity(0.0), 1.0),
    );
    window.paint_quad(fill(strip(bar), gradient));
}

#[cfg(test)]
mod tests {
    use super::{HEIGHT, INSET, alpha, strip};
    use gpui_kit::{Bounds, point, px, size};
    use kuntur_term::Rgb8;

    #[test]
    fn mas_marcada_en_los_temas_oscuros() {
        let dark = Rgb8 { r: 22, g: 22, b: 24 };
        let light = Rgb8 { r: 250, g: 250, b: 250 };
        assert!(alpha(dark) > alpha(light));
        assert!(alpha(light) > 0.0, "en el claro también se ve");
    }

    #[test]
    fn la_franja_va_justo_debajo_y_entra_por_los_lados() {
        let bar = Bounds::new(point(px(10.), px(4.)), size(px(200.), px(18.)));
        let s = strip(bar);
        assert_eq!(s.origin, point(px(10. + INSET), px(22.)));
        assert_eq!(s.size, size(px(200. - 2.0 * INSET), px(HEIGHT)));
        // Una barra angosta no da una franja de ancho negativo.
        let tiny = Bounds::new(point(px(0.), px(0.)), size(px(4.), px(18.)));
        assert_eq!(strip(tiny).size.width, px(0.));
    }
}

//! Movimiento de la interfaz: si se anima o no, y las animaciones compartidas (aparecer de los menús
//! y la paleta) con sus sombras.
//!
//! GPUI respeta `App::reduce_motion` en `with_animation`, pero en Windows no lo lee del sistema:
//! [`install`] lo toma de "Efectos de animación" (Configuración → Accesibilidad), como hacen las
//! apps nativas. `KUNTUR_REDUCE_MOTION=1` o `0` lo fuerza (pruebas de humo).

use std::time::Duration;

use gpui_kit::{
    Animation, AnimationElement, AnimationExt as _, App, BoxShadow, ElementId, Hsla, IntoElement, Styled,
    ease_out_quint, hsla, point, px,
};

/// Lo que tarda en aparecer un menú o panel flotante.
const APPEAR: Duration = Duration::from_millis(140);
/// Cuánto sube (px) mientras aparece.
const RISE: f32 = 6.0;

/// Opacidad y desplazamiento hacia abajo (px) de lo que aparece, en el punto `t` (0 → 1) de la
/// animación ya con su curva.
fn appear_frame(t: f32) -> (f32, f32) {
    let t = t.clamp(0.0, 1.0);
    (t, RISE * (1.0 - t))
}

/// Fundido y leve subida al aparecer (menús, paleta, Configuración, tarjetas). Con "reducir
/// movimiento" aparece de una: GPUI dibuja directamente el final.
pub fn appear<E: Styled + IntoElement + 'static>(el: E, id: impl Into<ElementId>) -> AnimationElement<E> {
    el.with_animation(id, Animation::new(APPEAR).with_easing(ease_out_quint()), |el, t| {
        let (opacity, dy) = appear_frame(t);
        el.opacity(opacity).mt(px(dy))
    })
}

/// Lo que tarda en encenderse el fondo de la pestaña activa.
const HIGHLIGHT: Duration = Duration::from_millis(180);

/// `color` con su opacidad multiplicada por `t` (0 → 1).
fn faded(color: Hsla, t: f32) -> Hsla {
    Hsla {
        a: color.a * t.clamp(0.0, 1.0),
        ..color
    }
}

/// El fondo `color` se enciende con un fundido corto (la pestaña recién elegida).
pub fn highlight<E: Styled + IntoElement + 'static>(
    el: E,
    id: impl Into<ElementId>,
    color: Hsla,
) -> AnimationElement<E> {
    el.with_animation(
        id,
        Animation::new(HIGHLIGHT).with_easing(ease_out_quint()),
        move |el, t| el.bg(faded(color, t)),
    )
}

/// Esquinas de la tarjeta de la terminal (y de su vista, que pinta su propio fondo).
pub const CARD_RADIUS: f32 = 10.0;
/// Separación entre la tarjeta y los bordes del área central.
pub const CARD_GAP: f32 = 8.0;

/// Sombra de la tarjeta de la terminal: baja y suave (los menús flotan más alto).
pub fn card_shadow(light: bool) -> Vec<BoxShadow> {
    let k = if light { 0.08 } else { 0.3 };
    vec![BoxShadow {
        color: hsla(0.0, 0.0, 0.0, k),
        offset: point(px(0.0), px(4.0)),
        blur_radius: px(16.0),
        spread_radius: px(-2.0),
        inset: false,
    }]
}

/// Sombra en dos capas de lo que flota sobre la ventana, como macOS: una cercana y nítida que marca
/// el borde y otra lejana y difusa que da altura. Más suave sobre un tema claro.
pub fn popover_shadow(light: bool) -> Vec<BoxShadow> {
    let k = if light { 0.12 } else { 0.4 };
    vec![
        BoxShadow {
            color: hsla(0.0, 0.0, 0.0, k),
            offset: point(px(0.0), px(1.0)),
            blur_radius: px(3.0),
            spread_radius: px(0.0),
            inset: false,
        },
        BoxShadow {
            color: hsla(0.0, 0.0, 0.0, k * 0.9),
            offset: point(px(0.0), px(14.0)),
            blur_radius: px(36.0),
            spread_radius: px(-6.0),
            inset: false,
        },
    ]
}

/// `reduce_motion` según la variable de entorno (si está) o el sistema.
fn reduce_motion_from(env: Option<&str>, system: bool) -> bool {
    match env.map(str::trim) {
        Some("1" | "true") => true,
        Some("0" | "false") => false,
        _ => system,
    }
}

/// Aplica la preferencia del sistema a GPUI. Llamar una vez al iniciar.
pub fn install(cx: &mut App) {
    let env = std::env::var("KUNTUR_REDUCE_MOTION").ok();
    cx.set_reduce_motion(reduce_motion_from(env.as_deref(), system_reduce_motion()));
}

/// "Efectos de animación" apagado en Windows.
#[cfg(windows)]
fn system_reduce_motion() -> bool {
    use windows_sys::Win32::UI::WindowsAndMessaging::{SPI_GETCLIENTAREAANIMATION, SystemParametersInfoW};
    let mut enabled: i32 = 1;
    // SAFETY: SPI_GETCLIENTAREAANIMATION escribe un BOOL (i32) en `pvParam`, que apunta a
    // `enabled`, vivo durante la llamada; `uiParam` y `fWinIni` deben ser 0.
    let ok = unsafe { SystemParametersInfoW(SPI_GETCLIENTAREAANIMATION, 0, (&raw mut enabled).cast(), 0) };
    ok != 0 && enabled == 0
}

#[cfg(not(windows))]
fn system_reduce_motion() -> bool {
    false
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui_kit::Pixels;

    #[test]
    fn la_variable_de_entorno_manda_sobre_el_sistema() {
        assert!(reduce_motion_from(Some("1"), false));
        assert!(!reduce_motion_from(Some("0"), true));
        assert!(reduce_motion_from(None, true));
        assert!(!reduce_motion_from(Some("x"), false), "valor raro: lo del sistema");
    }

    #[test]
    fn aparece_desde_abajo_y_transparente() {
        assert_eq!(appear_frame(0.0), (0.0, RISE));
        assert_eq!(appear_frame(1.0), (1.0, 0.0));
        let (o, dy) = appear_frame(0.5);
        assert!((o - 0.5).abs() < f32::EPSILON && (dy - RISE / 2.0).abs() < f32::EPSILON);
        // Las curvas que se pasan de 1 no lo dejan más arriba de su lugar.
        assert_eq!(appear_frame(1.2), (1.0, 0.0));
    }

    #[test]
    fn el_fondo_se_enciende_sin_cambiar_de_color() {
        let c = hsla(0.6, 0.5, 0.5, 0.4);
        assert!(faded(c, 0.0).a.abs() < f32::EPSILON);
        assert!((faded(c, 0.5).a - 0.2).abs() < f32::EPSILON);
        assert!((faded(c, 1.3).a - 0.4).abs() < f32::EPSILON, "no pasa de su opacidad");
        assert!((faded(c, 0.5).h - c.h).abs() < f32::EPSILON);
    }

    /// La tarjeta de la terminal está más baja que los menús: su sombra es más corta y suave,
    /// así un menú abierto encima se ve por delante.
    #[test]
    fn la_tarjeta_flota_menos_que_los_menus() {
        for light in [false, true] {
            let card = card_shadow(light);
            let menu = popover_shadow(light);
            let max_blur = |s: &[BoxShadow]| s.iter().map(|b| b.blur_radius).fold(px(0.0), Pixels::max);
            let max_alpha = |s: &[BoxShadow]| s.iter().map(|b| b.color.a).fold(0.0, f32::max);
            assert!(max_blur(&card) < max_blur(&menu));
            assert!(max_alpha(&card) <= max_alpha(&menu));
        }
    }

    #[test]
    fn sombra_cercana_y_lejana() {
        for light in [false, true] {
            let [near, far] = popover_shadow(light).try_into().expect("dos capas");
            assert!(far.blur_radius > near.blur_radius && far.offset.y > near.offset.y);
            assert!(!near.inset && !far.inset);
        }
        // Sobre blanco una sombra fuerte se ve sucia: más suave en el tema claro.
        assert!(popover_shadow(true)[0].color.a < popover_shadow(false)[0].color.a);
    }

    #[cfg(windows)]
    #[test]
    fn lee_la_preferencia_de_windows_sin_fallar() {
        // El valor depende de la PC; solo se comprueba que la llamada funciona.
        let _ = system_reduce_motion();
    }
}

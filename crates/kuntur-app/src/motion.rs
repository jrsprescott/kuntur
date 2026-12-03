//! Movimiento de la interfaz: si se anima o no, y las animaciones compartidas (aparecer de los menús
//! y la paleta) con sus sombras.
//!
//! GPUI respeta `App::reduce_motion` en `with_animation`, pero en Windows no lo lee del sistema:
//! [`install`] lo toma de "Efectos de animación" (Configuración → Accesibilidad), como hacen las
//! apps nativas. `KUNTUR_REDUCE_MOTION=1` o `0` lo fuerza (pruebas de humo).

use gpui_kit::App;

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

    #[test]
    fn la_variable_de_entorno_manda_sobre_el_sistema() {
        assert!(reduce_motion_from(Some("1"), false));
        assert!(!reduce_motion_from(Some("0"), true));
        assert!(reduce_motion_from(None, true));
        assert!(!reduce_motion_from(Some("x"), false), "valor raro: lo del sistema");
    }

    #[cfg(windows)]
    #[test]
    fn lee_la_preferencia_de_windows_sin_fallar() {
        // El valor depende de la PC; solo se comprueba que la llamada funciona.
        let _ = system_reduce_motion();
    }
}

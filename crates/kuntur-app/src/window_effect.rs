//! Fondo y marco de la ventana en Windows 11, como las apps nativas y Windows Terminal:
//! - **Mica** (toma el color del escritorio) o **Mica Alt** (más teñida, la de las apps con pestañas)
//!   detrás del degradado del tema, que queda translúcido ([`window_alpha`]).
//! - Modo oscuro o claro del marco según el tema: Mica se tiñe oscura en Blue/Dark y clara en White.
//! - Borde de la ventana del color de acento del tema.
//!
//! - **Vidrio** (0.9.0): el acrílico nativo de Windows 11, el escritorio desenfocado y teñido con el
//!   modo del marco. Cuánto se ve lo elige el usuario ([`glass_alpha`]).
//!
//! Los tres existen desde Windows 11 22H2 (build 22621): antes la ventana queda opaca
//! ([`effective`]); si no, se vería el escritorio sin desenfoque.

use gpui_kit::{Window, WindowBackgroundAppearance};
use kuntur_config::WindowEffect;

/// Primer build con `DWMWA_SYSTEMBACKDROP_TYPE` (Mica).
const MICA_BUILD: u32 = 22_621;

/// El efecto que de verdad se puede usar en este Windows (`build`; `None` = otro sistema).
pub fn effective(effect: WindowEffect, build: Option<u32>) -> WindowEffect {
    if effect != WindowEffect::None && build.is_some_and(|b| b >= MICA_BUILD) {
        effect
    } else {
        WindowEffect::None
    }
}

/// Opacidad del degradado con el vidrio al 100 % de transparencia: lo menos que pasa la prueba de
/// contraste en todos los temas.
pub const GLASS_MIN_ALPHA: f32 = 0.79;

/// Opacidad del degradado con el vidrio a `glass` (0–100) de transparencia.
pub fn glass_alpha(glass: u8) -> f32 {
    1.0 - f32::from(glass.min(100)) / 100.0 * (1.0 - GLASS_MIN_ALPHA)
}

/// Opacidad del degradado del tema: lo justo para que el efecto se note sin perder contraste.
/// `glass`: transparencia elegida para el vidrio (0–100).
pub fn window_alpha(effect: WindowEffect, glass: u8) -> f32 {
    match effect {
        WindowEffect::None => 1.0,
        WindowEffect::Acrylic => glass_alpha(glass),
        // La prueba de contraste pasa hasta el 60 %; 75 % deja margen.
        WindowEffect::Mica | WindowEffect::MicaAlt => 0.75,
    }
}

fn appearance(effect: WindowEffect) -> WindowBackgroundAppearance {
    match effect {
        WindowEffect::None => WindowBackgroundAppearance::Opaque,
        WindowEffect::Mica => WindowBackgroundAppearance::MicaBackdrop,
        WindowEffect::MicaAlt => WindowBackgroundAppearance::MicaAltBackdrop,
        WindowEffect::Acrylic => WindowBackgroundAppearance::Blurred,
    }
}

/// `0xRRGGBB` a `COLORREF` (`0x00BBGGRR`), el formato de DWM.
fn colorref(rgb: u32) -> u32 {
    let (r, g, b) = ((rgb >> 16) & 0xff, (rgb >> 8) & 0xff, rgb & 0xff);
    (b << 16) | (g << 8) | r
}

/// El efecto elegido, si este Windows lo tiene.
pub fn supported(effect: WindowEffect) -> WindowEffect {
    effective(effect, windows_build())
}

/// Aplica el efecto, el modo del marco y el borde de acento (`0xRRGGBB`) a la ventana.
pub fn apply(window: &Window, effect: WindowEffect, accent: u32, light: bool) {
    let effect = supported(effect);
    window.set_background_appearance(appearance(effect));
    #[cfg(windows)]
    imp::frame(window, colorref(accent), light);
    #[cfg(not(windows))]
    let _ = (accent, light);
}

#[cfg(windows)]
fn windows_build() -> Option<u32> {
    imp::build()
}

#[cfg(not(windows))]
fn windows_build() -> Option<u32> {
    None
}

#[cfg(windows)]
mod imp {
    use std::ffi::c_void;

    use gpui_kit::Window;
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    use windows::Wdk::System::SystemServices::RtlGetVersion;
    use windows::Win32::Foundation::HWND;
    use windows::Win32::Graphics::Dwm::{DWMWA_BORDER_COLOR, DWMWA_USE_IMMERSIVE_DARK_MODE, DwmSetWindowAttribute};
    use windows::Win32::System::SystemInformation::OSVERSIONINFOW;

    /// Tamaño de un valor de 32 bits para `DwmSetWindowAttribute`.
    const U32_SIZE: u32 = 4;

    pub(super) fn build() -> Option<u32> {
        let mut info = OSVERSIONINFOW {
            dwOSVersionInfoSize: u32::try_from(size_of::<OSVERSIONINFOW>()).ok()?,
            ..OSVERSIONINFOW::default()
        };
        // SAFETY: `info` es un `OSVERSIONINFOW` válido con su tamaño puesto, como pide la función;
        // solo escribe en él durante la llamada.
        let status = unsafe { RtlGetVersion(&raw mut info) };
        status.is_ok().then_some(info.dwBuildNumber)
    }

    /// Modo oscuro del marco (tiñe Mica) y color del borde. Un error (Windows 10 no tiene el
    /// borde de color) se ignora: es solo apariencia.
    pub(super) fn frame(window: &Window, border: u32, light: bool) {
        let Ok(handle) = HasWindowHandle::window_handle(window) else {
            return;
        };
        let RawWindowHandle::Win32(h) = handle.as_raw() else {
            return;
        };
        let hwnd = HWND(h.hwnd.get() as *mut c_void);
        let dark: i32 = i32::from(!light);
        // SAFETY: `hwnd` es la ventana de GPUI, viva mientras dure esta llamada; el atributo
        // espera un BOOL (i32) y se le pasa un puntero a `dark` con su tamaño.
        let _ =
            unsafe { DwmSetWindowAttribute(hwnd, DWMWA_USE_IMMERSIVE_DARK_MODE, (&raw const dark).cast(), U32_SIZE) };
        // SAFETY: igual que arriba; el atributo espera un COLORREF (u32).
        let _ = unsafe { DwmSetWindowAttribute(hwnd, DWMWA_BORDER_COLOR, (&raw const border).cast(), U32_SIZE) };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cada_efecto_desde_su_version_de_windows() {
        // Windows 11 24H2.
        assert_eq!(effective(WindowEffect::Mica, Some(26_100)), WindowEffect::Mica);
        assert_eq!(effective(WindowEffect::MicaAlt, Some(22_621)), WindowEffect::MicaAlt);
        // Windows 11 21H2 y Windows 10: sin Mica (la ventana quedaría transparente sin desenfoque).
        assert_eq!(effective(WindowEffect::Mica, Some(22_000)), WindowEffect::None);
        assert_eq!(effective(WindowEffect::MicaAlt, Some(19_045)), WindowEffect::None);
        // Otros sistemas.
        assert_eq!(effective(WindowEffect::Mica, None), WindowEffect::None);
        assert_eq!(effective(WindowEffect::None, Some(26_100)), WindowEffect::None);
    }

    #[test]
    fn el_degradado_solo_es_translucido_con_efecto() {
        assert!((window_alpha(WindowEffect::None, 60) - 1.0).abs() < f32::EPSILON);
        for effect in [WindowEffect::Mica, WindowEffect::MicaAlt] {
            let a = window_alpha(effect, 60);
            assert!(a > 0.6 && a < 1.0, "{effect:?}: {a}");
        }
        assert_eq!(appearance(WindowEffect::None), WindowBackgroundAppearance::Opaque);
        assert_eq!(appearance(WindowEffect::Mica), WindowBackgroundAppearance::MicaBackdrop);
        assert_eq!(
            appearance(WindowEffect::MicaAlt),
            WindowBackgroundAppearance::MicaAltBackdrop
        );
    }

    #[test]
    fn la_transparencia_del_vidrio_va_de_opaco_al_minimo() {
        assert!((glass_alpha(0) - 1.0).abs() < f32::EPSILON);
        assert!((glass_alpha(100) - GLASS_MIN_ALPHA).abs() < 1e-6);
        assert!(glass_alpha(30) > glass_alpha(60));
        assert!(
            (glass_alpha(255) - GLASS_MIN_ALPHA).abs() < 1e-6,
            "fuera de rango, al extremo"
        );
        assert_eq!(effective(WindowEffect::Acrylic, Some(22_000)), WindowEffect::None);
        assert_eq!(appearance(WindowEffect::Acrylic), WindowBackgroundAppearance::Blurred);
    }

    #[test]
    fn color_del_borde_en_formato_de_windows() {
        assert_eq!(colorref(0x11_22_33), 0x33_22_11);
        assert_eq!(colorref(0x5e_ea_fd), 0xfd_ea_5e);
    }

    #[cfg(windows)]
    #[test]
    fn lee_la_version_de_windows() {
        assert!(windows_build().is_some_and(|b| b >= 10_240), "{:?}", windows_build());
    }
}

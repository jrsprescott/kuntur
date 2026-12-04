//! Modo claro/oscuro de las apps y color de acento de Windows (Ronda 2: tema automático).
//!
//! Solo se **lee** el registro del usuario (`HKCU`), nunca se escribe:
//! - `Software\Microsoft\Windows\CurrentVersion\Themes\Personalize\AppsUseLightTheme` (1 = claro).
//! - `Software\Microsoft\Windows\DWM\AccentColor` (`0xAABBGGRR`); si falta, `ColorizationColor`
//!   (`0xAARRGGBB`).
//!
//! El cambio de modo llega en vivo: GPUI escucha `WM_SETTINGCHANGE` "`ImmersiveColorSet`" y avisa con
//! `observe_window_appearance`. El acento no tiene aviso en GPUI: se vuelve a leer cada
//! [`POLL_EVERY`] (dos lecturas del registro, solo si alguna de las dos opciones está encendida).
//!
//! En otros sistemas no hay nada que leer: [`read`] devuelve todo en `None` y el tema queda el
//! elegido.
//!
//! Pruebas de humo: `KUNTUR_SMOKE_SYSTEM_MODE` (`light` / `dark`) y `KUNTUR_SMOKE_ACCENT`
//! (`#rrggbb`) reemplazan lo que dice Windows, sin tocar su configuración.

use std::time::Duration;

use kuntur_term::Rgb8;

/// Cada cuánto se vuelve a leer el registro (por el acento; el modo además llega con aviso).
pub const POLL_EVERY: Duration = Duration::from_secs(5);

/// Lo que dice el sistema.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SystemLook {
    /// Apps en modo claro (`None` = no se sabe).
    pub light: Option<bool>,
    /// Color de acento.
    pub accent: Option<Rgb8>,
}

/// `AccentColor` de DWM (`0xAABBGGRR`) a color.
pub fn from_abgr(v: u32) -> Rgb8 {
    let [_, b, g, r] = v.to_be_bytes();
    Rgb8 { r, g, b }
}

/// `ColorizationColor` de DWM (`0xAARRGGBB`) a color.
pub fn from_argb(v: u32) -> Rgb8 {
    let [_, r, g, b] = v.to_be_bytes();
    Rgb8 { r, g, b }
}

/// `light` / `dark` de la prueba de humo.
fn parse_mode(v: &str) -> Option<bool> {
    match v.trim().to_ascii_lowercase().as_str() {
        "light" | "claro" => Some(true),
        "dark" | "oscuro" => Some(false),
        _ => None,
    }
}

/// `#rrggbb` de la prueba de humo.
fn parse_hex(v: &str) -> Option<Rgb8> {
    let hex = v.trim().strip_prefix('#')?;
    if hex.len() != 6 {
        return None;
    }
    u32::from_str_radix(hex, 16).ok().map(Rgb8::hex)
}

/// Lee el modo y el acento del sistema (o los de la prueba de humo).
pub fn read() -> SystemLook {
    let smoke_mode = std::env::var("KUNTUR_SMOKE_SYSTEM_MODE")
        .ok()
        .and_then(|v| parse_mode(&v));
    let smoke_accent = std::env::var("KUNTUR_SMOKE_ACCENT").ok().and_then(|v| parse_hex(&v));
    SystemLook {
        light: smoke_mode.or_else(imp::apps_use_light_theme),
        accent: smoke_accent.or_else(imp::accent_color),
    }
}

#[cfg(windows)]
mod imp {
    use kuntur_term::Rgb8;
    use windows_sys::Win32::Foundation::ERROR_SUCCESS;
    use windows_sys::Win32::System::Registry::{HKEY_CURRENT_USER, RRF_RT_REG_DWORD, RegGetValueW};

    const PERSONALIZE: &str = r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize";
    const DWM: &str = r"Software\Microsoft\Windows\DWM";

    fn wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(std::iter::once(0)).collect()
    }

    /// Un DWORD de `HKCU\{key}\{value}` (solo lectura).
    fn dword(key: &str, value: &str) -> Option<u32> {
        let (key, value) = (wide(key), wide(value));
        let mut data: u32 = 0;
        let mut size = u32::try_from(size_of::<u32>()).ok()?;
        // SAFETY: `key` y `value` terminan en 0 y viven durante la llamada; `data` es un u32 y
        // `size` dice su tamaño, como pide `RRF_RT_REG_DWORD`; no se pide el tipo (puntero nulo).
        let status = unsafe {
            RegGetValueW(
                HKEY_CURRENT_USER,
                key.as_ptr(),
                value.as_ptr(),
                RRF_RT_REG_DWORD,
                std::ptr::null_mut(),
                (&raw mut data).cast(),
                &raw mut size,
            )
        };
        (status == ERROR_SUCCESS).then_some(data)
    }

    pub(super) fn apps_use_light_theme() -> Option<bool> {
        dword(PERSONALIZE, "AppsUseLightTheme").map(|v| v != 0)
    }

    pub(super) fn accent_color() -> Option<Rgb8> {
        dword(DWM, "AccentColor")
            .map(super::from_abgr)
            .or_else(|| dword(DWM, "ColorizationColor").map(super::from_argb))
    }
}

#[cfg(not(windows))]
mod imp {
    use kuntur_term::Rgb8;

    pub(super) fn apps_use_light_theme() -> Option<bool> {
        None
    }

    pub(super) fn accent_color() -> Option<Rgb8> {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::{from_abgr, from_argb, parse_hex, parse_mode};
    use kuntur_term::Rgb8;

    #[test]
    fn colores_de_dwm() {
        // Azul de Windows #0078d4: AccentColor = 0xffd47800, ColorizationColor = 0xc40078d4.
        assert_eq!(from_abgr(0xff_d4_78_00), Rgb8::hex(0x00_78_d4));
        assert_eq!(from_argb(0xc4_00_78_d4), Rgb8::hex(0x00_78_d4));
    }

    #[test]
    fn valores_de_la_prueba_de_humo() {
        assert_eq!(parse_mode("light"), Some(true));
        assert_eq!(parse_mode(" Dark "), Some(false));
        assert_eq!(parse_mode("rosa"), None);
        assert_eq!(parse_hex("#ff8800"), Some(Rgb8::hex(0x00ff_8800)));
        assert_eq!(parse_hex("ff8800"), None);
        assert_eq!(parse_hex("#ff88"), None);
        assert_eq!(parse_hex("#gg8800"), None);
    }

    /// Solo lee el registro real (no lo cambia): en Windows el modo de las apps siempre existe o
    /// falta, nunca falla de otra forma.
    #[cfg(windows)]
    #[test]
    fn lee_el_registro_sin_fallar() {
        let _ = super::imp::apps_use_light_theme();
        let _ = super::imp::accent_color();
    }
}

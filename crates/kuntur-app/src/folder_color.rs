//! Color propio por carpeta o sesión (Fase 3, pulido): sale del nombre de la carpeta (siempre el
//! mismo para el mismo nombre) o lo elige el usuario desde el menú de la pestaña. Se ve en la
//! pestaña, en la fila de la barra lateral y en la bienvenida. Lógica pura, sin GPUI: elegir el
//! color, la clave con que se guarda y el ajuste de contraste (≥ 3:1 contra el fondo, WCAG 1.4.11).

use std::collections::BTreeMap;

/// Colores para elegir (y para el automático): bien distintos entre sí.
pub const PALETTE: [u32; 10] = [
    0x003B_82F6, // azul
    0x0010_B981, // verde esmeralda
    0x00F5_9E0B, // ámbar
    0x00EF_4444, // rojo
    0x008B_5CF6, // violeta
    0x0006_B6D4, // cian
    0x00EC_4899, // rosa
    0x0084_CC16, // lima
    0x00F9_7316, // naranja
    0x0014_B8A6, // verde azulado
];

/// Contraste mínimo del color contra el fondo (elementos gráficos, WCAG 1.4.11).
pub const MIN_CONTRAST: f32 = 3.0;

/// Clave con que se guarda el color: la carpeta (sin la barra final, en minúsculas: Windows no
/// distingue) o, sin carpeta, `sesion:<nombre>`.
pub fn key(folder: Option<&str>, session_name: &str) -> String {
    match folder
        .map(|f| f.trim().trim_end_matches(['\\', '/']))
        .filter(|f| !f.is_empty())
    {
        Some(f) => f.to_lowercase(),
        None => format!("sesion:{}", session_name.trim().to_lowercase()),
    }
}

/// Último tramo de la clave (el nombre de la carpeta): el color automático depende solo de él, así
/// `C:\a\api` y `D:\b\api` se ven iguales.
fn name_of(key: &str) -> &str {
    let key = key.strip_prefix("sesion:").unwrap_or(key);
    key.rsplit(['\\', '/']).next().unwrap_or(key)
}

/// Color automático de la clave (FNV-1a del nombre, estable entre versiones).
pub fn auto_color(key: &str) -> u32 {
    let mut hash: u32 = 0x811c_9dc5;
    for b in name_of(key).bytes() {
        hash ^= u32::from(b);
        hash = hash.wrapping_mul(0x0100_0193);
    }
    let i = usize::try_from(hash).unwrap_or(0) % PALETTE.len();
    PALETTE[i]
}

/// `#rrggbb` → color.
pub fn parse_hex(text: &str) -> Option<u32> {
    let hex = text.trim().strip_prefix('#')?;
    if hex.len() != 6 {
        return None;
    }
    u32::from_str_radix(hex, 16).ok()
}

/// Color → `#rrggbb`.
pub fn to_hex(color: u32) -> String {
    format!("#{:06x}", color & 0x00FF_FFFF)
}

/// El color de la clave: el elegido a mano o el automático.
pub fn color_for(key: &str, chosen: &BTreeMap<String, String>) -> u32 {
    chosen
        .get(key)
        .and_then(|c| parse_hex(c))
        .unwrap_or_else(|| auto_color(key))
}

fn channels(color: u32) -> [f32; 3] {
    [(color >> 16) & 0xFF, (color >> 8) & 0xFF, color & 0xFF].map(|c| f32::from(u8::try_from(c).unwrap_or(0)) / 255.)
}

/// Luminancia relativa (WCAG).
pub fn luminance(color: u32) -> f32 {
    let lin = |c: f32| {
        if c <= 0.039_28 {
            c / 12.92
        } else {
            ((c + 0.055) / 1.055).powf(2.4)
        }
    };
    let [r, g, b] = channels(color).map(lin);
    0.2126 * r + 0.7152 * g + 0.0722 * b
}

/// Contraste entre dos colores (1 a 21).
pub fn contrast(a: u32, b: u32) -> f32 {
    let (la, lb) = (luminance(a), luminance(b));
    let (hi, lo) = if la > lb { (la, lb) } else { (lb, la) };
    (hi + 0.05) / (lo + 0.05)
}

/// Mezcla `color` con `toward` (0 = `color`, 1 = `toward`).
fn mix(color: u32, toward: u32, amount: f32) -> u32 {
    let [a, b] = [channels(color), channels(toward)];
    let ch = |i: usize| {
        let v = (a[i] + (b[i] - a[i]) * amount).clamp(0., 1.) * 255.;
        u32::from(crate::num::round_u8(v))
    };
    (ch(0) << 16) | (ch(1) << 8) | ch(2)
}

/// `color` con al menos [`MIN_CONTRAST`] contra `background`: lo aclara (fondo oscuro) u oscurece
/// (fondo claro) de a poco hasta llegar.
pub fn readable(color: u32, background: u32) -> u32 {
    if contrast(color, background) >= MIN_CONTRAST {
        return color;
    }
    let toward = if luminance(background) < 0.5 {
        0x00FF_FFFF
    } else {
        0x0000_0000
    };
    let mut step = 1u8;
    while step <= 20 {
        let candidate = mix(color, toward, f32::from(step) * 0.05);
        if contrast(candidate, background) >= MIN_CONTRAST {
            return candidate;
        }
        step += 1;
    }
    toward
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use super::{MIN_CONTRAST, PALETTE, auto_color, color_for, contrast, key, parse_hex, readable, to_hex};

    #[test]
    fn la_clave_es_la_carpeta_sin_mayusculas_o_la_sesion() {
        assert_eq!(key(Some(r"C:\Demo\API\"), "x"), r"c:\demo\api");
        assert_eq!(key(None, "Mi Sesión"), "sesion:mi sesión");
        assert_eq!(key(Some("  "), "pwsh 1"), "sesion:pwsh 1");
    }

    #[test]
    fn el_automatico_sale_del_nombre_y_es_estable() {
        let a = auto_color(r"c:\uno\api");
        assert_eq!(a, auto_color(r"d:\otro\api"), "mismo nombre, mismo color");
        assert_eq!(a, auto_color(r"c:\uno\api"));
        assert!(PALETTE.contains(&a));
        // Nombres distintos reparten colores distintos (no todos iguales).
        let names = ["api", "web", "docs", "kuntur", "tienda", "blog", "infra", "app"];
        let mut colors: Vec<u32> = names.iter().map(|n| auto_color(n)).collect();
        colors.dedup();
        assert!(colors.len() > 3, "{colors:?}");
    }

    #[test]
    fn el_elegido_a_mano_gana() {
        let mut chosen = BTreeMap::new();
        chosen.insert("c:\\demo\\api".to_string(), "#123456".to_string());
        assert_eq!(color_for("c:\\demo\\api", &chosen), 0x0012_3456);
        chosen.insert("c:\\demo\\web".to_string(), "rojo".to_string());
        assert_eq!(
            color_for("c:\\demo\\web", &chosen),
            auto_color("c:\\demo\\web"),
            "un valor roto usa el automático"
        );
    }

    #[test]
    fn hexadecimal_ida_y_vuelta() {
        assert_eq!(parse_hex("#3b82f6"), Some(0x003B_82F6));
        assert_eq!(parse_hex("3b82f6"), None);
        assert_eq!(parse_hex("#3b82f"), None);
        assert_eq!(to_hex(0x003B_82F6), "#3b82f6");
    }

    #[test]
    fn contraste_de_al_menos_3_a_1_en_fondos_claros_y_oscuros() {
        for bg in [0x001E_1E1E, 0x0010_1418, 0x00FF_FFFF, 0x00F3_F3F3, 0x002B_2D31] {
            for &c in &PALETTE {
                let r = readable(c, bg);
                assert!(contrast(r, bg) >= MIN_CONTRAST, "{c:06x} sobre {bg:06x}: {r:06x}");
            }
        }
        // Si ya alcanza, no se toca.
        assert_eq!(readable(0x003B_82F6, 0x001E_1E1E), 0x003B_82F6);
        assert!((contrast(0x0000_0000, 0x00FF_FFFF) - 21.).abs() < 0.01);
    }
}

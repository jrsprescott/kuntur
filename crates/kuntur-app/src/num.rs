//! Conversiones numéricas con nombre para dibujar y mostrar: de decimal a entero al redondear
//! píxeles, porcentajes o MB, y de `f64` a `f32` para GPUI.
//!
//! En Rust, `as` de decimal a entero satura en los extremos y convierte NaN en 0: nunca desborda.
//! Aquí eso es justo lo buscado; estas funciones dejan escrita la intención en un solo lugar.
#![expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "decimal → entero con `as` satura (y NaN → 0): es el redondeo buscado; f64 → f32 basta para dibujar"
)]

/// Redondea a `u64` (negativos → 0).
pub fn round_u64(x: f64) -> u64 {
    x.round() as u64
}

/// Redondea a `i64`.
pub fn round_i64(x: f64) -> i64 {
    x.round() as i64
}

/// Redondea a `u32` (negativos → 0).
pub fn round_u32(x: f64) -> u32 {
    x.round() as u32
}

/// Redondea a `usize` (negativos → 0).
pub fn round_usize(x: f64) -> usize {
    x.round() as usize
}

/// Redondea a `i32`.
pub fn round_i32(x: f32) -> i32 {
    x.round() as i32
}

/// Redondea a `u8` (fuera de 0–255 queda en el extremo).
pub fn round_u8(x: f32) -> u8 {
    x.round() as u8
}

/// Parte entera hacia abajo, como índice (negativos → 0).
pub fn floor_usize(x: f32) -> usize {
    x.floor() as usize
}

/// `f64` → `f32` (GPUI dibuja en `f32`; la precisión que se pierde no se ve).
pub fn to_f32(x: f64) -> f32 {
    x as f32
}

#[cfg(test)]
mod tests {
    use super::{floor_usize, round_u8, round_u64, to_f32};

    #[test]
    fn redondea_y_satura() {
        assert_eq!(round_u64(2.5), 3);
        assert_eq!(round_u64(-4.0), 0, "negativo → 0");
        assert_eq!(round_u64(f64::NAN), 0, "NaN → 0");
        assert_eq!(round_u8(300.0), 255, "satura en el máximo");
        assert_eq!(floor_usize(3.9), 3);
        assert!((to_f32(0.25) - 0.25).abs() < f32::EPSILON);
    }
}

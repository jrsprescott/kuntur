//! Lo que se veía en la terminal al cerrar Kuntur, para mostrarlo al reabrir la sesión (idea 20,
//! como «restaurar el búfer» de Windows Terminal). Se guarda **texto plano** (sin secuencias de
//! escape): al reabrir se escribe atenuado antes de que arranque el shell, con una línea que separa
//! lo anterior de lo nuevo, y queda en el historial como cualquier salida.

/// Líneas que se guardan como mucho por sesión (las últimas).
pub const MAX_LINES: usize = 2_000;

/// Texto plano de lo que se guardó: las últimas [`MAX_LINES`] líneas no vacías del final, sin
/// espacios al final de cada línea. `None` si no queda nada.
pub fn trim_saved(text: &str) -> Option<String> {
    let lines: Vec<&str> = text.lines().map(str::trim_end).collect();
    let end = lines.iter().rposition(|l| !l.is_empty())? + 1;
    let start = end.saturating_sub(MAX_LINES);
    let first = lines[start..end].iter().position(|l| !l.is_empty())? + start;
    Some(lines[first..end].join("\n"))
}

/// Bytes que se le dan al emulador antes del shell: el texto guardado atenuado y una línea
/// separadora con `label` (por ejemplo, «sesión anterior · 20-12-2026 18:40»). Los caracteres de
/// control del texto se quitan: un archivo modificado no puede inyectar secuencias en la terminal.
pub fn preamble(text: &str, label: &str) -> Vec<u8> {
    let clean = |s: &str| -> String { s.chars().filter(|c| !c.is_control()).collect() };
    let mut out = String::from("\x1b[2m");
    for line in text.lines() {
        out.push_str(&clean(line));
        out.push_str("\r\n");
    }
    out.push_str("\x1b[0m\x1b[2;3m── ");
    out.push_str(&clean(label));
    out.push_str(" ──\x1b[0m\r\n");
    out.into_bytes()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Emulator, GridSize, Palette, Screen};

    #[test]
    fn recorta_vacios_y_espacios() {
        assert_eq!(
            trim_saved("\n\n  hola   \nmundo\n\n   \n").as_deref(),
            Some("  hola\nmundo")
        );
        assert_eq!(trim_saved("   \n\n"), None);
        let long = (0..MAX_LINES + 50)
            .map(|i| i.to_string())
            .collect::<Vec<_>>()
            .join("\n");
        let kept = trim_saved(&long).unwrap();
        assert_eq!(kept.lines().count(), MAX_LINES);
        assert!(kept.starts_with("50\n"));
    }

    #[test]
    fn preambulo_atenuado_sin_secuencias_inyectadas() {
        let bytes = preamble("PS C:\\> dir\n\x1b]0;titulo\x07malo", "sesión anterior");
        let text = String::from_utf8(bytes.clone()).unwrap();
        assert!(
            !text.contains("\x1b]") && !text.contains('\x07'),
            "sin OSC ni BEL del texto: {text:?}"
        );
        let mut emu = Emulator::new(GridSize::new(40, 5));
        emu.feed(&bytes);
        let s = Screen::capture(&emu, &Palette::dark());
        assert_eq!(s.row_text(0), "PS C:\\> dir");
        assert_eq!(s.row_text(2), "── sesión anterior ──");
        assert_eq!(s.cursor, Some((0, 3)), "el shell escribe debajo");
    }
}

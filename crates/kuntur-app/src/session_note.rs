//! Notas por sesión (Fase 3, pulido): un texto corto que se guarda con la sesión, se ve plegado
//! sobre la terminal (la primera línea) y en la tarjeta de la vista general. Lógica pura; la vista
//! está en `workspace/session_note_view.rs`.

/// Largo máximo de una nota (caracteres).
pub const MAX_NOTE: usize = 500;
/// Líneas que se ven con la nota desplegada (más, con "…").
pub const MAX_LINES: usize = 6;

/// La nota que se guarda: sin espacios sobrantes, cortada a [`MAX_NOTE`]; vacía = sin nota.
pub fn clean(text: &str) -> Option<String> {
    let text: String = text.trim().chars().take(MAX_NOTE).collect();
    let text = text.trim_end().to_string();
    (!text.is_empty()).then_some(text)
}

/// La primera línea con texto (para la nota plegada y la tarjeta), con "…" si hay más.
pub fn summary(text: &str) -> String {
    let mut lines = text.lines().map(str::trim).filter(|l| !l.is_empty());
    let first = lines.next().unwrap_or_default().to_string();
    if lines.next().is_some() {
        format!("{first} …")
    } else {
        first
    }
}

/// Las líneas de la nota desplegada (como mucho [`MAX_LINES`]; la última con "…" si sobran).
pub fn shown_lines(text: &str) -> Vec<String> {
    let all: Vec<&str> = text.lines().collect();
    let mut out: Vec<String> = all.iter().take(MAX_LINES).map(|l| (*l).to_string()).collect();
    if all.len() > MAX_LINES
        && let Some(last) = out.last_mut()
    {
        last.push_str(" …");
    }
    out
}

/// Cuántos caracteres más entran en una nota que ya tiene `text`.
pub fn room(text: &str) -> usize {
    MAX_NOTE.saturating_sub(text.chars().count())
}

#[cfg(test)]
mod tests {
    use super::{MAX_LINES, MAX_NOTE, clean, room, shown_lines, summary};

    #[test]
    fn vacia_es_sin_nota_y_se_recorta() {
        assert_eq!(clean("   \n  "), None);
        assert_eq!(clean("  revisar el login \n"), Some("revisar el login".into()));
        let long = "a".repeat(MAX_NOTE + 50);
        assert_eq!(clean(&long).map(|t| t.chars().count()), Some(MAX_NOTE));
        assert_eq!(room(&long), 0);
        assert_eq!(room("abc"), MAX_NOTE - 3);
    }

    #[test]
    fn plegada_se_ve_la_primera_linea() {
        assert_eq!(summary("uno"), "uno");
        assert_eq!(summary("\n  uno \ndos"), "uno …");
        assert_eq!(summary(""), "");
    }

    #[test]
    fn desplegada_se_acota() {
        let text = (1..=9).map(|i| format!("línea {i}")).collect::<Vec<_>>().join("\n");
        let lines = shown_lines(&text);
        assert_eq!(lines.len(), MAX_LINES);
        assert!(lines[MAX_LINES - 1].ends_with('…'));
        assert_eq!(shown_lines("a\nb"), vec!["a".to_string(), "b".to_string()]);
    }
}

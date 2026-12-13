//! Marcas de los prompts enviados a un agente (mejora 6, 2026-12): la línea absoluta donde estaba el
//! cursor cuando el usuario mandó un mensaje al agente (evento `UserPromptSubmit` de los hooks, o un
//! OSC 7501 con `prompt=`) y el comienzo del texto, para dibujarlas en la barra de desplazamiento
//! con su vista previa. Lista acotada: se olvidan las más viejas.

use std::collections::VecDeque;

/// Marcas que se recuerdan por terminal.
pub const MAX_PROMPT_MARKS: usize = 200;
/// Largo máximo (en caracteres) del texto que se guarda de cada prompt.
pub const MAX_PROMPT_TEXT: usize = 280;

/// Un prompt enviado al agente.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PromptMark {
    /// Línea absoluta (como las de [`crate::ScrollMap`]).
    pub line: i64,
    /// Comienzo del prompt en una sola línea (vacío si no se conoce).
    pub text: String,
}

/// Texto del prompt listo para la vista previa: una sola línea (los saltos pasan a " ⏎ "), sin
/// controles ni espacios de más, recortado a [`MAX_PROMPT_TEXT`] caracteres con "…".
pub fn preview_text(text: &str) -> String {
    let lines: Vec<String> = text
        .lines()
        .map(|l| {
            l.chars()
                .map(|c| if c.is_control() { ' ' } else { c })
                .collect::<String>()
                .split_whitespace()
                .collect::<Vec<_>>()
                .join(" ")
        })
        .filter(|l| !l.is_empty())
        .collect();
    let joined = lines.join(" ⏎ ");
    if joined.chars().count() <= MAX_PROMPT_TEXT {
        return joined;
    }
    let cut: String = joined.chars().take(MAX_PROMPT_TEXT).collect();
    format!("{}…", cut.trim_end())
}

/// Las marcas de una terminal.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PromptMarks {
    marks: VecDeque<PromptMark>,
}

impl PromptMarks {
    /// Agrega una marca. Dos prompts en la misma línea (el agente redibuja su caja de entrada en
    /// el mismo lugar) dejan solo el último; las marcas posteriores a `line` (de un historial que
    /// se borró, por ejemplo con `cls`) se descartan.
    pub fn push(&mut self, line: i64, text: &str) {
        let text = preview_text(text);
        while self.marks.back().is_some_and(|m| m.line >= line) {
            self.marks.pop_back();
        }
        if self.marks.len() >= MAX_PROMPT_MARKS {
            self.marks.pop_front();
        }
        self.marks.push_back(PromptMark { line, text });
    }

    pub fn iter(&self) -> impl Iterator<Item = &PromptMark> {
        self.marks.iter()
    }

    pub fn len(&self) -> usize {
        self.marks.len()
    }

    pub fn is_empty(&self) -> bool {
        self.marks.is_empty()
    }

    /// La marca de la línea `line`, si hay una.
    pub fn at_line(&self, line: i64) -> Option<&PromptMark> {
        self.marks.iter().find(|m| m.line == line)
    }

    pub fn last(&self) -> Option<&PromptMark> {
        self.marks.back()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn texto_de_una_linea_y_recortado() {
        assert_eq!(
            preview_text("  Arregla\tel   test\n\n y súbelo  "),
            "Arregla el test ⏎ y súbelo"
        );
        assert_eq!(preview_text("\x1b[31mrojo\x07"), "[31mrojo");
        let largo = "á".repeat(400);
        let p = preview_text(&largo);
        assert_eq!(p.chars().count(), MAX_PROMPT_TEXT + 1);
        assert!(p.ends_with('…'));
        assert_eq!(preview_text(""), "");
    }

    #[test]
    fn lista_acotada_y_en_orden() {
        let mut m = PromptMarks::default();
        for i in 0..(MAX_PROMPT_MARKS + 50) {
            m.push(i64::try_from(i).unwrap() * 3, &format!("prompt {i}"));
        }
        assert_eq!(m.len(), MAX_PROMPT_MARKS);
        assert_eq!(m.iter().next().unwrap().text, "prompt 50", "se olvidan las más viejas");
        assert_eq!(m.last().unwrap().text, format!("prompt {}", MAX_PROMPT_MARKS + 49));
    }

    #[test]
    fn misma_linea_o_historial_borrado() {
        let mut m = PromptMarks::default();
        m.push(10, "uno");
        m.push(20, "dos");
        m.push(20, "dos bis");
        assert_eq!(m.len(), 2);
        assert_eq!(m.at_line(20).unwrap().text, "dos bis");
        // `cls`: el cursor vuelve arriba; las marcas de más abajo ya no existen.
        m.push(5, "después de cls");
        assert_eq!(m.len(), 1);
        assert_eq!(m.last().unwrap().line, 5);
        assert!(m.at_line(10).is_none());
    }
}

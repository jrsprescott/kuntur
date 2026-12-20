//! Búsqueda en la salida (pantalla + historial), como Ctrl+Shift+F en Windows Terminal o VS Code.
//!
//! Busca el texto tal cual (no es una expresión regular) y distingue mayúsculas solo si la búsqueda
//! tiene alguna (como `RegexSearch` de alacritty). Guarda todas las coincidencias para mostrar
//! "3/17" y resaltarlas; la elegida se cuenta desde la última (la más reciente), así sigue siendo la
//! misma aunque llegue salida nueva.

use alacritty_terminal::grid::Dimensions;
use alacritty_terminal::index::{Column, Direction, Point};
use alacritty_terminal::term::search::{Match, RegexIter, RegexSearch};

use super::Emulator;

/// Tope de coincidencias que se guardan (un historial de 10 000 líneas no llega).
const MAX_MATCHES: usize = 9_999;

pub(super) struct Search {
    regex: RegexSearch,
    matches: Vec<Match>,
    /// Coincidencia elegida, contada desde la última: 0 = la más reciente.
    current_from_end: usize,
    /// Llegó salida desde la última vez que se buscó.
    dirty: bool,
    /// Último recálculo (para [`Emulator::search_refresh_throttled`]).
    refreshed: Option<std::time::Instant>,
}

/// Con salida continua (un build, un agente), la búsqueda se recalcula a lo sumo una vez cada
/// este tiempo al dibujar: recorrer todo el historial con la regex se hace con el emulador
/// bloqueado y frenaría al lector del PTY.
const REFRESH_EVERY: std::time::Duration = std::time::Duration::from_millis(120);

/// Cuántas coincidencias hay y cuál está elegida.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SearchStatus {
    pub total: usize,
    /// Posición de la elegida, desde 1 (la más antigua) hasta `total`.
    pub current: Option<usize>,
}

/// Tramo resaltado de una fila visible.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Highlight {
    pub row: usize,
    pub first_col: usize,
    /// Inclusiva.
    pub last_col: usize,
    /// Es la coincidencia elegida.
    pub current: bool,
}

/// El texto como expresión regular literal.
fn escape_literal(text: &str) -> String {
    let mut out = String::with_capacity(text.len() * 2);
    for c in text.chars() {
        if "\\.+*?()|[]{}^$#&-~".contains(c) {
            out.push('\\');
        }
        out.push(c);
    }
    out
}

impl Emulator {
    /// Busca `query` en toda la salida y muestra la coincidencia más reciente. Vacío = sin búsqueda.
    pub fn search(&mut self, query: &str) -> SearchStatus {
        if query.is_empty() {
            self.search = None;
            return SearchStatus::default();
        }
        let Ok(regex) = RegexSearch::new(&escape_literal(query)) else {
            self.search = None;
            return SearchStatus::default();
        };
        self.search = Some(Search {
            regex,
            matches: Vec::new(),
            current_from_end: 0,
            dirty: true,
            refreshed: None,
        });
        self.search_refresh();
        self.scroll_to_current();
        self.search_status()
    }

    /// Elige la coincidencia anterior (`older`, hacia arriba) o la siguiente, dando la vuelta.
    pub fn search_step(&mut self, older: bool) -> SearchStatus {
        self.search_refresh();
        if let Some(s) = &mut self.search {
            let n = s.matches.len();
            if n > 0 {
                s.current_from_end = if older {
                    (s.current_from_end + 1) % n
                } else {
                    (s.current_from_end + n - 1) % n
                };
            }
        }
        self.scroll_to_current();
        self.search_status()
    }

    pub fn search_clear(&mut self) {
        self.search = None;
    }

    pub fn search_status(&self) -> SearchStatus {
        let Some(s) = &self.search else {
            return SearchStatus::default();
        };
        let total = s.matches.len();
        SearchStatus {
            total,
            current: (total > 0).then(|| total - s.current_from_end.min(total - 1)),
        }
    }

    /// Hubo salida: la búsqueda abierta se recalcula antes de dibujar ([`Self::search_refresh`]).
    pub(super) fn search_mark_dirty(&mut self) {
        if let Some(s) = &mut self.search {
            s.dirty = true;
        }
    }

    /// Recalcula las coincidencias si llegó salida desde la última búsqueda. Llamarlo antes de
    /// [`crate::Screen::capture`].
    pub fn search_refresh(&mut self) {
        let Some(s) = &mut self.search else { return };
        if !s.dirty {
            return;
        }
        s.refreshed = Some(std::time::Instant::now());
        let term = &self.term;
        let start = Point::new(term.topmost_line(), Column(0));
        let end = Point::new(term.bottommost_line(), term.last_column());
        s.matches = RegexIter::new(start, end, Direction::Right, term, &mut s.regex)
            .take(MAX_MATCHES)
            .collect();
        s.current_from_end = s.current_from_end.min(s.matches.len().saturating_sub(1));
        s.dirty = false;
    }

    /// Como [`Self::search_refresh`], pero no más de una vez cada [`REFRESH_EVERY`] mientras
    /// sigue llegando salida (lo usa el dibujo; los cuadros siguientes ponen al día los resaltes).
    pub fn search_refresh_throttled(&mut self) {
        if self
            .search
            .as_ref()
            .and_then(|s| s.refreshed)
            .is_some_and(|t| t.elapsed() < REFRESH_EVERY)
        {
            return;
        }
        self.search_refresh();
    }

    fn scroll_to_current(&mut self) {
        let Some(s) = &self.search else { return };
        let Some(m) = s
            .matches
            .len()
            .checked_sub(s.current_from_end + 1)
            .and_then(|i| s.matches.get(i))
        else {
            return;
        };
        let point = *m.start();
        self.term.scroll_to_point(point);
    }

    /// Tramos a resaltar en la pantalla visible.
    pub fn search_highlights(&self) -> Vec<Highlight> {
        let Some(s) = &self.search else {
            return Vec::new();
        };
        let offset = i32::try_from(self.term.grid().display_offset()).unwrap_or(i32::MAX);
        let rows = i32::try_from(self.term.screen_lines()).unwrap_or(i32::MAX);
        let last_col = self.term.last_column().0;
        let current = s.matches.len().checked_sub(s.current_from_end + 1);
        let mut out = Vec::new();
        for (i, m) in s.matches.iter().enumerate() {
            let (a, b) = (*m.start(), *m.end());
            // Filas visibles: de `-offset` a `rows - 1 - offset`.
            let top = a.line.0.max(-offset);
            let bottom = b.line.0.min(rows - 1 - offset);
            for line in top..=bottom {
                let Ok(row) = usize::try_from(line + offset) else {
                    continue;
                };
                out.push(Highlight {
                    row,
                    first_col: if line == a.line.0 { a.column.0 } else { 0 },
                    last_col: if line == b.line.0 { b.column.0 } else { last_col },
                    current: Some(i) == current,
                });
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::size::GridSize;

    #[test]
    fn literal_escapa_lo_especial() {
        assert_eq!(escape_literal("a.b*(c)"), r"a\.b\*\(c\)");
        assert_eq!(escape_literal(r"C:\x"), r"C:\\x");
    }

    #[test]
    fn busca_en_el_historial_y_recorre() {
        let mut emu = Emulator::new(GridSize::new(30, 3));
        for i in 0..10 {
            emu.feed(format!("linea {i} error\r\n").as_bytes());
        }
        emu.feed(b"ultima");
        let st = emu.search("error");
        assert_eq!(st.total, 10);
        assert_eq!(st.current, Some(10), "empieza por la más reciente");
        let st = emu.search_step(true);
        assert_eq!(st.current, Some(9));
        // Hacia arriba desde la primera da la vuelta.
        for _ in 0..9 {
            emu.search_step(true);
        }
        assert_eq!(emu.search_status().current, Some(10));
        assert_eq!(
            emu.search_step(false).current,
            Some(1),
            "hacia abajo desde la última, la primera"
        );
        // La primera quedó a la vista (el historial se desplazó hasta ella).
        assert!(emu.display_offset() > 0);
        let hl = emu.search_highlights();
        assert!(hl.iter().any(|h| h.current), "la elegida está resaltada");
    }

    #[test]
    fn mayusculas_y_texto_especial() {
        let mut emu = Emulator::new(GridSize::new(40, 4));
        emu.feed(b"Error grave\r\nerror leve\r\nruta C:\\x.txt");
        assert_eq!(emu.search("error").total, 2, "en minúsculas no distingue");
        assert_eq!(emu.search("Error").total, 1, "con mayúscula sí");
        assert_eq!(emu.search("x.txt").total, 1, "el punto es un punto");
        assert_eq!(emu.search("").total, 0);
        assert!(emu.search_highlights().is_empty());
    }

    #[test]
    fn la_salida_nueva_se_cuenta_y_la_elegida_se_mantiene() {
        let mut emu = Emulator::new(GridSize::new(30, 5));
        emu.feed(b"hola 1\r\nhola 2\r\n");
        assert_eq!(emu.search("hola").total, 2);
        emu.search_step(true);
        assert_eq!(emu.search_status().current, Some(1));
        emu.feed(b"hola 3\r\n");
        emu.search_refresh();
        let st = emu.search_status();
        assert_eq!(st.total, 3);
        assert_eq!(st.current, Some(2), "sigue en la misma (la segunda desde el final)");
    }
}

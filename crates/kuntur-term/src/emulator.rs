use std::sync::{Arc, Mutex};
use std::time::Instant;

use alacritty_terminal::event::{Event, EventListener};
use alacritty_terminal::grid::{Dimensions, Scroll};
use alacritty_terminal::index::{Column, Line, Point, Side};
use alacritty_terminal::selection::{Selection, SelectionType};
use alacritty_terminal::term::cell::Flags;
use alacritty_terminal::term::{Config, Osc52, Term, TermMode, viewport_to_point};
use alacritty_terminal::vte::ansi::{Processor, StdSyncHandler};

mod search;

pub use search::{Highlight, SearchStatus};

use crate::mouse::{MouseMode, MouseReporting};
use crate::shell::AbsPoint;
use crate::size::GridSize;

/// Apaga el seguimiento del mouse (1000 clics, 1002 arrastre, 1003 todo movimiento) y sus formatos
/// (1005, 1006 SGR, 1015). Un programa que se cierra mal (o una conexión que se corta) puede dejarlo
/// encendido, y entonces cada movimiento del mouse le llega al shell como texto (`ESC[<35;…M`).
pub const MOUSE_OFF: &[u8] = b"\x1b[?1000l\x1b[?1002l\x1b[?1003l\x1b[?1005l\x1b[?1006l\x1b[?1015l";

/// Estado limpio para una conexión nueva (ajustes v0.2.2): mouse apagado, sin avisos de foco ni
/// bracketed paste (el shell nuevo los vuelve a pedir si los usa), pantalla principal, teclas de
/// cursor y teclado numérico normales, cursor visible y colores por defecto. Como `reset`, pero sin
/// borrar la pantalla ni el historial.
pub const MODES_RESET: &[u8] = b"\x1b[?1000l\x1b[?1002l\x1b[?1003l\x1b[?1005l\x1b[?1006l\x1b[?1015l\x1b[?1004l\x1b[?2004l\x1b[?1049l\x1b[?1l\x1b>\x1b[?25h\x1b[0m";

/// Recibe los eventos que emite el emulador (respuestas a la terminal, portapapeles, título…).
#[derive(Debug, Clone, Default)]
pub struct EventSink(Arc<Mutex<Vec<Event>>>);

impl EventListener for EventSink {
    fn send_event(&self, event: Event) {
        self.0
            .lock()
            .expect("mutex envenenado: otro hilo entró en pánico")
            .push(event);
    }
}

impl EventSink {
    pub fn drain(&self) -> Vec<Event> {
        std::mem::take(&mut *self.0.lock().expect("mutex envenenado: otro hilo entró en pánico"))
    }
}

/// Tipo de selección con el ratón.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SelectionKind {
    /// Arrastrar.
    Simple,
    /// Doble clic: palabra.
    Word,
    /// Triple clic: línea.
    Line,
    /// Alt + arrastrar: bloque rectangular.
    Block,
}

/// Emulador VT: estado de la grilla + parser de secuencias de escape.
pub struct Emulator {
    term: Term<EventSink>,
    parser: Processor<StdSyncHandler>,
    events: EventSink,
    /// Búsqueda abierta (Ctrl+Shift+F), ver `search.rs`.
    search: Option<search::Search>,
}

/// El estado de alacritty no implementa `Debug`: se muestra el tamaño de la grilla.
impl std::fmt::Debug for Emulator {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Emulator")
            .field("columns", &self.term.columns())
            .field("lines", &self.term.screen_lines())
            .finish_non_exhaustive()
    }
}

impl Emulator {
    pub fn new(size: GridSize) -> Self {
        let events = EventSink::default();
        let config = Config {
            osc52: Osc52::OnlyCopy,
            ..Config::default()
        };
        let term = Term::new(config, &size, events.clone());
        Self {
            term,
            parser: Processor::new(),
            events,
            search: None,
        }
    }

    /// Procesa bytes que llegan del programa (salida del PTY).
    pub fn feed(&mut self, bytes: &[u8]) {
        self.parser.advance(&mut self.term, bytes);
        self.search_mark_dirty();
    }

    /// Cuándo vence la actualización sincronizada abierta (modo 2026, `CSI ? 2026 h`), si hay una.
    /// Mientras está abierta, el parser guarda la salida sin dibujarla.
    pub fn sync_deadline(&self) -> Option<Instant> {
        self.parser.sync_timeout().sync_timeout()
    }

    /// Si la actualización sincronizada venció (el programa no la cerró a tiempo), procesa lo
    /// guardado. Devuelve si hizo algo. Sin esto, la pantalla quedaría congelada hasta la próxima
    /// salida del programa.
    pub fn flush_expired_sync(&mut self) -> bool {
        match self.sync_deadline() {
            Some(deadline) if Instant::now() >= deadline => {
                self.parser.stop_sync(&mut self.term);
                self.search_mark_dirty();
                true
            }
            _ => false,
        }
    }

    /// Apaga el seguimiento del mouse si un programa lo dejó encendido. Se usa al volver el prompt
    /// del shell (OSC 133;A): ahí ningún programa lo pidió. Devuelve si estaba encendido.
    pub fn mouse_off_if_on(&mut self) -> bool {
        if self.mouse_mode().report == MouseReporting::Off {
            return false;
        }
        self.feed(MOUSE_OFF);
        true
    }

    pub fn resize(&mut self, size: GridSize) {
        self.term.resize(size);
    }

    pub fn take_events(&self) -> Vec<Event> {
        self.events.drain()
    }

    pub fn term(&self) -> &Term<EventSink> {
        &self.term
    }

    pub fn mode(&self) -> TermMode {
        *self.term.mode()
    }

    /// Modo de mouse que pidió el programa (nvim, htop, opencode…).
    pub fn mouse_mode(&self) -> MouseMode {
        let m = self.mode();
        let report = if m.contains(TermMode::MOUSE_MOTION) {
            MouseReporting::Motion
        } else if m.contains(TermMode::MOUSE_DRAG) {
            MouseReporting::Drag
        } else if m.contains(TermMode::MOUSE_REPORT_CLICK) {
            MouseReporting::Click
        } else {
            MouseReporting::Off
        };
        MouseMode {
            report,
            sgr: m.contains(TermMode::SGR_MOUSE),
        }
    }

    /// Texto de una fila visible (sin scroll), sin espacios al final.
    pub fn line_text(&self, row: usize) -> String {
        let grid = self.term.grid();
        let cols = self.term.grid().columns();
        let line = &grid[Line(i32::try_from(row).unwrap_or(i32::MAX))];
        let s: String = (0..cols).map(|c| line[Column(c)].c).collect();
        s.trim_end().to_string()
    }

    /// Texto de las líneas absolutas `first..=last` (ver [`Self::cursor_abs`]), incluido el historial.
    /// Una línea cortada por el ancho se une con la siguiente; sin espacios al final de cada línea.
    pub fn text_of_lines(&self, first: i64, last: i64) -> String {
        self.text_from(crate::shell::AbsPoint { line: first, col: 0 }, last)
    }

    /// Como [`Self::text_of_lines`], desde la columna `from.col` de la primera línea (por ejemplo,
    /// lo escrito después del prompt).
    pub fn text_from(&self, from: crate::shell::AbsPoint, last: i64) -> String {
        let first = from.line;
        let grid = self.term.grid();
        let cols = grid.columns();
        let history = to_i64(grid.history_size());
        let top = -history;
        let bottom = to_i64(self.term.screen_lines()) - 1;
        let mut out = String::new();
        let mut line = String::new();
        for abs in first.max(0)..=last {
            let rel = abs - history;
            if rel < top || rel > bottom {
                continue;
            }
            let row = &grid[Line(i32::try_from(rel).unwrap_or(i32::MAX))];
            let skip = if abs == first { from.col.min(cols) } else { 0 };
            for c in skip..cols {
                let cell = &row[Column(c)];
                if !cell.flags.contains(Flags::WIDE_CHAR_SPACER) {
                    line.push(if cell.c == '\0' { ' ' } else { cell.c });
                }
            }
            if !row[Column(cols - 1)].flags.contains(Flags::WRAPLINE) || abs == last {
                out.push_str(line.trim_end());
                out.push('\n');
                line.clear();
            }
        }
        // Sin líneas vacías al final.
        out.truncate(out.trim_end().len());
        out
    }

    /// La última línea absoluta (la de abajo de la pantalla sin desplazar).
    pub fn last_abs_line(&self) -> i64 {
        to_i64(self.term.grid().history_size()) + to_i64(self.term.screen_lines()) - 1
    }

    /// Línea absoluta que está arriba de la pantalla.
    pub fn top_abs_line(&self) -> i64 {
        to_i64(self.term.grid().history_size()) - to_i64(self.display_offset())
    }

    /// Desplaza el historial para que la línea absoluta `line` quede arriba de la pantalla (lo más
    /// cerca posible).
    pub fn scroll_to_abs_line(&mut self, line: i64) {
        let row = self.abs_to_row(line);
        self.scroll(i32::try_from(-row).unwrap_or(0));
    }

    /// ¿Alguna fila visible contiene este texto? (útil en pruebas)
    pub fn contains_text(&self, needle: &str) -> bool {
        (0..self.term.screen_lines()).any(|r| self.line_text(r).contains(needle))
    }

    /// Lo que necesita la barra de desplazamiento: líneas en total (historial + pantalla), la de
    /// arriba de la pantalla, las filas visibles y, de cada comando (`starts`: línea absoluta de su
    /// inicio y código de salida), los que siguen en el historial.
    pub fn scroll_map(&self, starts: &[(i64, Option<i32>)]) -> ScrollMap {
        let rows = self.term.screen_lines();
        let history = self.term.grid().history_size();
        let total = history + rows;
        let marks = starts
            .iter()
            .filter_map(|&(line, exit)| usize::try_from(line).ok().filter(|&l| l < total).map(|l| (l, exit)))
            .collect();
        ScrollMap {
            total,
            top: history.saturating_sub(self.display_offset()),
            rows,
            marks,
            prompts: Vec::new(),
        }
    }

    /// Desplaza el historial (positivo = hacia arriba).
    pub fn scroll(&mut self, lines: i32) {
        self.term.scroll_display(Scroll::Delta(lines));
    }

    pub fn display_offset(&self) -> usize {
        self.term.grid().display_offset()
    }

    fn grid_point(&self, col: usize, row: usize) -> Point {
        viewport_to_point(self.display_offset(), Point::new(row, Column(col)))
    }

    pub fn start_selection(&mut self, kind: SelectionKind, col: usize, row: usize, side: Side) {
        let ty = match kind {
            SelectionKind::Simple => SelectionType::Simple,
            SelectionKind::Word => SelectionType::Semantic,
            SelectionKind::Line => SelectionType::Lines,
            SelectionKind::Block => SelectionType::Block,
        };
        let p = self.grid_point(col, row);
        self.term.selection = Some(Selection::new(ty, p, side));
    }

    pub fn update_selection(&mut self, col: usize, row: usize, side: Side) {
        let p = self.grid_point(col, row);
        if let Some(sel) = self.term.selection.as_mut() {
            sel.update(p, side);
        }
    }

    /// Como [`Self::start_selection`], con la línea absoluta (con comandos plegados, las filas de
    /// la pantalla no son seguidas).
    pub fn start_selection_at(&mut self, kind: SelectionKind, col: usize, line: i64, side: Side) {
        let ty = match kind {
            SelectionKind::Simple => SelectionType::Simple,
            SelectionKind::Word => SelectionType::Semantic,
            SelectionKind::Line => SelectionType::Lines,
            SelectionKind::Block => SelectionType::Block,
        };
        let p = self.abs_point(col, line);
        self.term.selection = Some(Selection::new(ty, p, side));
    }

    /// Como [`Self::update_selection`], con la línea absoluta.
    pub fn update_selection_at(&mut self, col: usize, line: i64, side: Side) {
        let p = self.abs_point(col, line);
        if let Some(sel) = self.term.selection.as_mut() {
            sel.update(p, side);
        }
    }

    fn abs_point(&self, col: usize, line: i64) -> Point {
        let first = -to_i64(self.term.grid().history_size());
        let rel = (line - to_i64(self.term.grid().history_size())).clamp(first, to_i64(self.term.screen_lines()) - 1);
        Point::new(Line(i32::try_from(rel).unwrap_or(0)), Column(col))
    }

    pub fn clear_selection(&mut self) {
        self.term.selection = None;
    }

    /// Texto seleccionado, sin códigos ANSI y uniendo las líneas cortadas solo por el ancho.
    /// Sin salto de línea final: así, al pegar un comando copiado, no se ejecuta solo.
    pub fn selection_text(&self) -> Option<String> {
        let text = self.term.selection_to_string()?;
        let text = text.strip_suffix('\n').unwrap_or(&text).to_string();
        (!text.is_empty()).then_some(text)
    }

    pub fn has_selection(&self) -> bool {
        self.term.selection.is_some()
    }

    /// Posición del cursor en coordenadas absolutas (no cambian al desplazarse el historial).
    pub fn cursor_abs(&self) -> AbsPoint {
        let grid = self.term.grid();
        let p = grid.cursor.point;
        AbsPoint {
            line: i64::from(p.line.0) + to_i64(grid.history_size()),
            col: p.column.0,
        }
    }

    /// Fila de la pantalla visible para una línea absoluta (negativa o mayor que el alto si no se ve).
    pub fn abs_to_row(&self, line: i64) -> i64 {
        line - to_i64(self.term.grid().history_size()) + to_i64(self.display_offset())
    }

    /// Lo escrito desde `start` (marca `B` de OSC 133) hasta el cursor, si se puede leer con
    /// seguridad: sin pantalla alterna, sin historial desplazado y en una sola línea lógica (las
    /// filas intermedias deben estar cortadas solo por el ancho).
    pub fn input_since(&self, start: AbsPoint) -> Option<InputLine> {
        if self.mode().contains(TermMode::ALT_SCREEN) || self.display_offset() > 0 {
            return None;
        }
        let grid = self.term.grid();
        let cols = grid.columns();
        let history = to_i64(grid.history_size());
        let cursor = self.cursor_abs();
        if start > cursor || start.line < 0 || start.col > cols || cursor.line - start.line > 8 {
            return None;
        }
        let row_of = |abs: i64| Line(i32::try_from(abs - history).unwrap_or(i32::MAX));
        let mut text = String::new();
        for abs in start.line..=cursor.line {
            let row = &grid[row_of(abs)];
            let from = if abs == start.line { start.col } else { 0 };
            let to = if abs == cursor.line { cursor.col.min(cols) } else { cols };
            if abs != cursor.line && !row[Column(cols - 1)].flags.contains(Flags::WRAPLINE) {
                return None;
            }
            for c in from..to {
                let cell = &row[Column(c)];
                if cell.flags.contains(Flags::WIDE_CHAR_SPACER) {
                    continue;
                }
                text.push(if cell.c == '\0' { ' ' } else { cell.c });
            }
        }
        let row = &grid[row_of(cursor.line)];
        let at_end = !row[Column(cols - 1)].flags.contains(Flags::WRAPLINE)
            && (cursor.col..cols).all(|c| matches!(row[Column(c)].c, ' ' | '\0'));
        Some(InputLine {
            text,
            cursor_col: cursor.col,
            cursor_row: usize::try_from(cursor.line - history).unwrap_or(0),
            at_end,
        })
    }
}

/// Lo que el usuario lleva escrito en el prompt.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct InputLine {
    pub text: String,
    /// Posición del cursor en la pantalla visible.
    pub cursor_col: usize,
    pub cursor_row: usize,
    /// No hay nada escrito a la derecha del cursor.
    pub at_end: bool,
}

/// Cantidad de filas como `i64` (las coordenadas absolutas): el historial nunca se acerca a
/// `i64::MAX`, así que el tope solo cubre un caso imposible.
fn to_i64(n: usize) -> i64 {
    i64::try_from(n).unwrap_or(i64::MAX)
}

/// Para dibujar la barra de desplazamiento con una marca por comando (ver [`Emulator::scroll_map`]).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ScrollMap {
    /// Líneas en total: historial + pantalla.
    pub total: usize,
    /// Línea (desde la más vieja del historial) que está arriba de la pantalla.
    pub top: usize,
    pub rows: usize,
    /// Inicio de cada comando y su código de salida.
    pub marks: Vec<(usize, Option<i32>)>,
    /// Línea de cada prompt enviado a un agente (ver [`crate::prompt_marks`]).
    pub prompts: Vec<usize>,
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Barra de desplazamiento: 30 líneas escritas en una pantalla de 5 → 26 en el historial.
    #[test]
    fn mapa_de_la_barra_de_desplazamiento() {
        let mut emu = Emulator::new(GridSize::new(20, 5));
        for n in 0..30 {
            emu.feed(format!("linea {n}\r\n").as_bytes());
        }
        let starts = [(3, Some(0)), (20, Some(1)), (-4, None), (99, None)];
        let map = emu.scroll_map(&starts);
        assert_eq!((map.total, map.rows, map.top), (31, 5, 26), "{map:?}");
        // Las marcas fuera del historial (borradas o futuras) no se dibujan.
        assert_eq!(map.marks, vec![(3, Some(0)), (20, Some(1))]);
        emu.scroll(10);
        assert_eq!(emu.scroll_map(&[]).top, 16);
        // Sin historial no hay barra.
        let empty = Emulator::new(GridSize::new(20, 5));
        assert_eq!(empty.scroll_map(&[]).total, 5);
    }

    #[test]
    fn el_estado_limpio_apaga_el_mouse_y_la_pantalla_alterna() {
        let mut emu = Emulator::new(GridSize::new(20, 4));
        // Un programa (htop, vim, claude…) pide pantalla alterna y todo movimiento del mouse en SGR.
        emu.feed(b"\x1b[?1049h\x1b[?1003h\x1b[?1006h\x1b[?2004h\x1b[?25l");
        assert_eq!(emu.mouse_mode().report, MouseReporting::Motion);
        assert!(emu.mode().contains(TermMode::ALT_SCREEN));
        emu.feed(MODES_RESET);
        let m = emu.mode();
        assert_eq!(emu.mouse_mode().report, MouseReporting::Off);
        assert!(!emu.mouse_mode().sgr);
        assert!(!m.contains(TermMode::ALT_SCREEN));
        assert!(!m.contains(TermMode::BRACKETED_PASTE));
        assert!(m.contains(TermMode::SHOW_CURSOR));
    }

    #[test]
    fn apaga_el_mouse_solo_si_quedo_encendido() {
        let mut emu = Emulator::new(GridSize::new(20, 4));
        assert!(!emu.mouse_off_if_on(), "sin mouse no hace nada");
        emu.feed(b"\x1b[?1002h\x1b[?1006h");
        assert_eq!(emu.mouse_mode().report, MouseReporting::Drag);
        assert!(emu.mouse_off_if_on());
        assert_eq!(emu.mouse_mode().report, MouseReporting::Off);
        assert!(!emu.mouse_mode().sgr);
    }

    #[test]
    fn escribe_texto_plano() {
        let mut emu = Emulator::new(GridSize::new(20, 4));
        emu.feed(b"hola\r\nmundo");
        assert_eq!(emu.line_text(0), "hola");
        assert_eq!(emu.line_text(1), "mundo");
    }

    #[test]
    fn respeta_colores_ansi() {
        use alacritty_terminal::vte::ansi::{Color, NamedColor};
        let mut emu = Emulator::new(GridSize::new(20, 2));
        emu.feed(b"\x1b[31mR\x1b[0mN");
        let grid = emu.term().grid();
        assert_eq!(grid[Line(0)][Column(0)].fg, Color::Named(NamedColor::Red));
        assert_eq!(grid[Line(0)][Column(1)].fg, Color::Named(NamedColor::Foreground));
    }

    #[test]
    fn responde_consulta_de_posicion_del_cursor() {
        // ConPTY manda ESC[6n al arrancar y espera esta respuesta.
        let mut emu = Emulator::new(GridSize::new(20, 4));
        emu.feed(b"ab\x1b[6n");
        let respuestas: Vec<String> = emu
            .take_events()
            .into_iter()
            .filter_map(|e| if let Event::PtyWrite(s) = e { Some(s) } else { None })
            .collect();
        assert_eq!(respuestas, vec!["\x1b[1;3R".to_string()]);
    }

    #[test]
    fn selecciona_y_copia_texto() {
        let mut emu = Emulator::new(GridSize::new(20, 3));
        emu.feed(b"git status\r\nlimpio");
        emu.start_selection(SelectionKind::Simple, 0, 0, Side::Left);
        emu.update_selection(2, 0, Side::Right);
        assert_eq!(emu.selection_text().as_deref(), Some("git"));
    }

    #[test]
    fn une_lineas_cortadas_por_el_ancho() {
        let mut emu = Emulator::new(GridSize::new(5, 3));
        emu.feed(b"abcdefgh");
        emu.start_selection(SelectionKind::Line, 0, 0, Side::Left);
        emu.update_selection(4, 1, Side::Right);
        assert_eq!(emu.selection_text().as_deref(), Some("abcdefgh"));
    }

    #[test]
    fn modo_bracketed_paste() {
        let mut emu = Emulator::new(GridSize::new(10, 2));
        assert!(!emu.mode().contains(TermMode::BRACKETED_PASTE));
        emu.feed(b"\x1b[?2004h");
        assert!(emu.mode().contains(TermMode::BRACKETED_PASTE));
    }

    #[test]
    fn osc52_entrega_texto_al_portapapeles() {
        let mut emu = Emulator::new(GridSize::new(10, 2));
        // "hola" en base64 = aG9sYQ==
        emu.feed(b"\x1b]52;c;aG9sYQ==\x07");
        let copiado: Vec<String> = emu
            .take_events()
            .into_iter()
            .filter_map(|e| {
                if let Event::ClipboardStore(_, s) = e {
                    Some(s)
                } else {
                    None
                }
            })
            .collect();
        assert_eq!(copiado, vec!["hola".to_string()]);
    }

    #[test]
    fn lee_lo_escrito_desde_la_marca() {
        let mut emu = Emulator::new(GridSize::new(10, 3));
        emu.feed(b"PS> ");
        let start = emu.cursor_abs();
        emu.feed(b"cd C:\\Win");
        let l = emu.input_since(start).unwrap();
        assert_eq!(l.text, "cd C:\\Win");
        assert_eq!((l.cursor_col, l.cursor_row), (3, 1));
        assert!(l.at_end);
        // Cursor movido a la izquierda: ya no está al final.
        emu.feed(b"\x1b[2D");
        let l = emu.input_since(start).unwrap();
        assert_eq!(l.text, "cd C:\\W");
        assert!(!l.at_end);
    }

    #[test]
    fn la_marca_sobrevive_al_desplazamiento() {
        let mut emu = Emulator::new(GridSize::new(20, 2));
        emu.feed(b"> ");
        let start = emu.cursor_abs();
        emu.feed(b"abc");
        assert_eq!(emu.input_since(start).unwrap().text, "abc");
        emu.feed(b"\r\nsalida\r\nmas");
        assert_eq!(emu.input_since(start), None, "un salto real termina la entrada");
        emu.feed(b"\r\n> ");
        let start = emu.cursor_abs();
        emu.feed(b"x");
        assert_eq!(emu.input_since(start).unwrap().text, "x");
        // Una entrada larga que se corta por el ancho y desplaza la pantalla.
        emu.feed(b"123456789012345678901234");
        assert_eq!(emu.input_since(start).unwrap().text, "x123456789012345678901234");
        emu.feed(b"\x1b[?1049h");
        assert_eq!(emu.input_since(start), None, "pantalla alterna: nada");
    }

    #[test]
    fn detecta_modo_de_mouse() {
        let mut emu = Emulator::new(GridSize::new(10, 2));
        assert_eq!(
            emu.mouse_mode(),
            MouseMode {
                report: MouseReporting::Off,
                sgr: false
            }
        );
        emu.feed(b"\x1b[?1002h\x1b[?1006h");
        assert_eq!(
            emu.mouse_mode(),
            MouseMode {
                report: MouseReporting::Drag,
                sgr: true
            }
        );
    }

    /// Modo 2026: lo que llega dentro de una actualización sincronizada no se dibuja hasta que el
    /// programa la cierra; si no la cierra, se dibuja al vencer el plazo (150 ms).
    #[test]
    fn la_actualizacion_sincronizada_vence() {
        let mut emu = Emulator::new(GridSize::new(40, 5));
        emu.feed(b"[?2026hsincronizado");
        assert!(!emu.contains_text("sincronizado"), "se guarda sin dibujar");
        assert!(emu.sync_deadline().is_some());
        assert!(!emu.flush_expired_sync(), "todavía no venció");
        std::thread::sleep(std::time::Duration::from_millis(200));
        assert!(emu.flush_expired_sync());
        assert!(emu.contains_text("sincronizado"));
        assert!(emu.sync_deadline().is_none());

        // Cerrada a tiempo: se dibuja de una vez y no queda nada pendiente.
        emu.feed(b"[?2026h listo[?2026l");
        assert!(emu.contains_text("listo"));
        assert!(emu.sync_deadline().is_none());
    }

    #[test]
    fn texto_de_lineas_une_las_cortadas_por_el_ancho() {
        let mut emu = Emulator::new(GridSize::new(10, 4));
        emu.feed(b"uno\r\n0123456789abc\r\ntres   ");
        // "0123456789abc" ocupa las filas 1 y 2 (10 columnas).
        assert_eq!(emu.text_of_lines(0, 3), "uno\n0123456789abc\ntres");
        assert_eq!(emu.text_of_lines(1, 2), "0123456789abc");
        // Cortando en medio de una línea larga, queda solo esa parte.
        assert_eq!(emu.text_of_lines(1, 1), "0123456789");
        assert_eq!(emu.text_of_lines(3, 2), "");
    }

    /// Seleccionar por línea absoluta (lo que usa la pantalla con comandos plegados).
    #[test]
    fn selecciona_por_linea_absoluta() {
        let mut emu = Emulator::new(GridSize::new(10, 3));
        emu.feed(b"uno\r\ndos\r\ntres\r\ncuatro");
        // 4 líneas en 3 filas: "uno" quedó en el historial (línea absoluta 0).
        assert_eq!(emu.last_abs_line(), 3);
        emu.start_selection_at(SelectionKind::Simple, 0, 0, Side::Left);
        emu.update_selection_at(2, 0, Side::Right);
        assert_eq!(emu.selection_text().as_deref(), Some("uno"));
        emu.start_selection_at(SelectionKind::Simple, 0, 3, Side::Left);
        emu.update_selection_at(5, 3, Side::Right);
        assert_eq!(emu.selection_text().as_deref(), Some("cuatro"));
    }
}

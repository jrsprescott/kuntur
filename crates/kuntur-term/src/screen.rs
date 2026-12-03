use alacritty_terminal::grid::Dimensions;
use alacritty_terminal::term::cell::Flags;
use alacritty_terminal::vte::ansi::CursorShape;

use crate::emulator::Emulator;
use crate::palette::{Palette, Rgb8};

/// Fondo de las coincidencias de la búsqueda y de la elegida (como VS Code: amarillo y naranja),
/// iguales en los tres temas; el texto va oscuro para leerse sobre ambos.
const SEARCH_MATCH_BG: Rgb8 = Rgb8 {
    r: 0xf2,
    g: 0xcc,
    b: 0x60,
};
const SEARCH_CURRENT_BG: Rgb8 = Rgb8 {
    r: 0xff,
    g: 0x96,
    b: 0x32,
};
const SEARCH_FG: Rgb8 = Rgb8 {
    r: 0x1a,
    g: 0x1a,
    b: 0x1a,
};

/// Una celda lista para dibujar (colores ya resueltos a RGB).
#[derive(Clone, Copy, Debug, PartialEq)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "atributos independientes de una celda (negrita, cursiva, subrayado…)"
)]
pub struct CellView {
    pub ch: char,
    pub fg: Rgb8,
    pub bg: Rgb8,
    pub bold: bool,
    pub italic: bool,
    pub underline: bool,
    /// Ocupa dos columnas (CJK, emoji).
    pub wide: bool,
    pub selected: bool,
    /// Hipervínculo OSC 8 de la celda: índice en [`Screen::hyperlinks`].
    pub link: Option<u16>,
}

/// Forma del cursor que pidió el programa (DECSCUSR); la de siempre es el bloque.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum CursorKind {
    #[default]
    Block,
    Underline,
    /// Barra vertical (vim en inserción, fish, la mayoría de los agentes).
    Beam,
}

impl CursorKind {
    fn from_shape(shape: CursorShape) -> Self {
        match shape {
            CursorShape::Underline => Self::Underline,
            CursorShape::Beam => Self::Beam,
            CursorShape::Block | CursorShape::HollowBlock | CursorShape::Hidden => Self::Block,
        }
    }
}

/// Foto de la parte visible de la terminal. La UI solo lee esto: no toca el emulador.
#[derive(Clone, Debug)]
pub struct Screen {
    pub cols: usize,
    pub rows: usize,
    pub cells: Vec<CellView>,
    /// URIs de los hipervínculos OSC 8 visibles (sin repetir).
    pub hyperlinks: Vec<String>,
    /// (columna, fila) del cursor si está visible.
    pub cursor: Option<(usize, usize)>,
    pub cursor_shape: CursorKind,
    pub default_bg: Rgb8,
}

impl Screen {
    pub fn capture(emu: &Emulator, pal: &Palette) -> Screen {
        let term = emu.term();
        let cols = term.columns();
        let rows = term.screen_lines();
        let blank = CellView {
            ch: ' ',
            fg: pal.fg,
            bg: pal.bg,
            bold: false,
            italic: false,
            underline: false,
            wide: false,
            selected: false,
            link: None,
        };
        let mut cells = vec![blank; cols * rows];
        let mut hyperlinks: Vec<String> = Vec::new();

        let content = term.renderable_content();
        let offset = i32::try_from(content.display_offset).unwrap_or(i32::MAX);
        let selection = content.selection;
        let cursor = content.cursor;

        for indexed in content.display_iter {
            let col = indexed.point.column.0;
            let Ok(row) = usize::try_from(indexed.point.line.0 + offset) else {
                continue;
            };
            if row >= rows || col >= cols {
                continue;
            }
            let cell = indexed.cell;
            let flags = cell.flags;
            let mut fg = pal.resolve(cell.fg);
            let mut bg = pal.resolve(cell.bg);
            if flags.contains(Flags::INVERSE) {
                std::mem::swap(&mut fg, &mut bg);
            }
            let selected = selection.is_some_and(|s| s.contains(indexed.point));
            if selected {
                bg = pal.selection_bg;
            }
            let ch = if flags.contains(Flags::WIDE_CHAR_SPACER) {
                ' '
            } else {
                cell.c
            };
            // OSC 8: las rutas y URLs que el programa marcó; se subrayan si se pueden abrir.
            let hyperlink = cell.hyperlink();
            let openable = hyperlink
                .as_ref()
                .is_some_and(|h| crate::links::osc8_target(h.uri()).is_some());
            let link = hyperlink.and_then(|h| {
                let uri = h.uri();
                let i = hyperlinks.iter().position(|u| u == uri).unwrap_or_else(|| {
                    hyperlinks.push(uri.to_string());
                    hyperlinks.len() - 1
                });
                u16::try_from(i).ok()
            });
            cells[row * cols + col] = CellView {
                ch,
                fg,
                bg,
                bold: flags.contains(Flags::BOLD),
                italic: flags.contains(Flags::ITALIC),
                underline: openable || flags.intersects(Flags::ALL_UNDERLINES),
                wide: flags.contains(Flags::WIDE_CHAR),
                selected,
                link,
            };
        }

        // Coincidencias de la búsqueda (Ctrl+Shift+F); la selección tiene prioridad.
        for h in emu.search_highlights() {
            if h.row >= rows {
                continue;
            }
            let bg = if h.current { SEARCH_CURRENT_BG } else { SEARCH_MATCH_BG };
            for col in h.first_col..=h.last_col.min(cols - 1) {
                let cell = &mut cells[h.row * cols + col];
                if !cell.selected {
                    cell.bg = bg;
                    cell.fg = SEARCH_FG;
                }
            }
        }

        let cursor_pos = (cursor.shape != CursorShape::Hidden)
            .then(|| (cursor.point.column.0, cursor.point.line.0 + offset))
            .and_then(|(c, r)| usize::try_from(r).ok().map(|r| (c, r)))
            .filter(|&(c, r)| r < rows && c < cols);

        Screen {
            cols,
            rows,
            cells,
            hyperlinks,
            cursor: cursor_pos,
            cursor_shape: CursorKind::from_shape(cursor.shape),
            default_bg: pal.bg,
        }
    }

    pub fn cell(&self, col: usize, row: usize) -> &CellView {
        &self.cells[row * self.cols + col]
    }

    pub fn row_text(&self, row: usize) -> String {
        let s: String = (0..self.cols).map(|c| self.cell(c, row).ch).collect();
        s.trim_end().to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::size::GridSize;

    #[test]
    fn captura_texto_colores_y_cursor() {
        let pal = Palette::dark();
        let mut emu = Emulator::new(GridSize::new(10, 3));
        emu.feed(b"\x1b[31mhola\x1b[0m");
        let s = Screen::capture(&emu, &pal);
        assert_eq!(s.row_text(0), "hola");
        assert_eq!(s.cell(0, 0).fg, pal.ansi[1]);
        assert_eq!(s.cursor, Some((4, 0)));
    }

    /// DECSCUSR (`CSI n SP q`): vim en modo inserción, fish, `PSReadLine` y los agentes piden barra o
    /// subrayado; 0 vuelve a la forma por defecto (bloque).
    #[test]
    fn forma_del_cursor_que_pide_el_programa() {
        let pal = Palette::dark();
        let mut emu = Emulator::new(GridSize::new(10, 3));
        assert_eq!(Screen::capture(&emu, &pal).cursor_shape, CursorKind::Block);
        emu.feed(b"\x1b[6 q");
        assert_eq!(Screen::capture(&emu, &pal).cursor_shape, CursorKind::Beam);
        emu.feed(b"\x1b[4 q");
        assert_eq!(Screen::capture(&emu, &pal).cursor_shape, CursorKind::Underline);
        emu.feed(b"\x1b[0 q");
        assert_eq!(Screen::capture(&emu, &pal).cursor_shape, CursorKind::Block);
    }

    #[test]
    fn marca_la_seleccion() {
        let pal = Palette::dark();
        let mut emu = Emulator::new(GridSize::new(10, 2));
        emu.feed(b"abc");
        emu.start_selection(
            crate::SelectionKind::Simple,
            0,
            0,
            alacritty_terminal::index::Side::Left,
        );
        emu.update_selection(1, 0, alacritty_terminal::index::Side::Right);
        let s = Screen::capture(&emu, &pal);
        assert!(s.cell(0, 0).selected && s.cell(1, 0).selected);
        assert!(!s.cell(2, 0).selected);
        assert_eq!(s.cell(0, 0).bg, pal.selection_bg);
    }

    #[test]
    fn video_inverso() {
        let pal = Palette::dark();
        let mut emu = Emulator::new(GridSize::new(10, 2));
        emu.feed(b"\x1b[7mX");
        let s = Screen::capture(&emu, &pal);
        assert_eq!(s.cell(0, 0).fg, pal.bg);
        assert_eq!(s.cell(0, 0).bg, pal.fg);
    }
}

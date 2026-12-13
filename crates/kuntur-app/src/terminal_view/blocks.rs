//! Bloques (OSC 133), estilo Warp: cada comando enviado desde el prompt, con su salida, va en un
//! recuadro redondeado. El encabezado (la línea del prompt con el comando) lleva a la izquierda el
//! estado (✓, ✗ o en curso) y a la derecha la duración, el código si falló y la flecha para plegar
//! la salida (ver `kuntur_term::fold`). No ocupa filas ni columnas de la terminal: se dibuja debajo
//! del texto y en el margen izquierdo.
//!
//! - Clic en la etiqueta de la derecha: pliega o despliega la salida.
//! - Clic en el margen izquierdo (el ícono): menú del comando (copiar, enviar al agente…).

use std::cell::RefCell;
use std::rc::Rc;
use std::time::{Duration, Instant};

use gpui_kit::*;
use kuntur_term::{Block, BlockText, Rgb8, TermMode};

use super::{Metrics, TerminalView};

/// Margen izquierdo de la terminal: ahí van el borde del recuadro y el ícono de estado.
pub(super) const GUTTER: f32 = 30.0;
/// Cuánto sale el recuadro a la izquierda de la cuadrícula.
const FRAME_LEFT: f32 = 24.0;
const RADIUS: f32 = 6.0;
/// Separación vertical entre recuadros (la mitad arriba y la mitad abajo de cada uno).
const GAP: f32 = 3.0;

/// Cómo terminó (o si sigue corriendo) un comando.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Status {
    Ok,
    Failed(i32),
    Running,
}

/// Lo que se ve de un bloque en la pantalla.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Segment {
    /// Primera línea absoluta del bloque (lo identifica).
    pub start: i64,
    /// Filas de la pantalla que ocupa (las de su salida plegada no cuentan).
    pub top: usize,
    pub bottom: usize,
    /// Filas visibles del encabezado (prompt + comando).
    pub header: Option<(usize, usize)>,
    pub status: Status,
    /// Líneas de salida ocultas (0 si no está plegado).
    pub hidden: i64,
    /// Tuvo salida: se puede plegar.
    pub foldable: bool,
    pub duration: Option<Duration>,
}

/// Rango de filas (primera, última) en que `lines` muestra líneas de `first..=last`.
fn rows_of(lines: &[Option<i64>], first: i64, last: i64) -> Option<(usize, usize)> {
    let mut rows = lines
        .iter()
        .enumerate()
        .filter(|(_, l)| l.is_some_and(|l| (first..=last).contains(&l)))
        .map(|(r, _)| r);
    let top = rows.next()?;
    Some((top, rows.next_back().unwrap_or(top)))
}

/// Los bloques que se ven en una pantalla que muestra `lines` (una línea absoluta por fila).
/// `running`: el comando en curso (su primera línea y cuánto lleva); llega hasta `cursor_line`.
pub(super) fn segments(
    lines: &[Option<i64>],
    blocks: &[Block],
    running: Option<(i64, Duration)>,
    cursor_line: Option<i64>,
) -> Vec<Segment> {
    let mut out: Vec<Segment> = blocks
        .iter()
        .filter_map(|b| {
            let (top, bottom) = rows_of(lines, b.start, b.end)?;
            Some(Segment {
                start: b.start,
                top,
                bottom,
                header: rows_of(lines, b.start, b.output - 1),
                status: match b.exit {
                    Some(c) if c != 0 => Status::Failed(c),
                    _ => Status::Ok,
                },
                hidden: if b.folded { b.end - b.output + 1 } else { 0 },
                foldable: b.output <= b.end,
                duration: b.duration,
            })
        })
        .collect();
    if let Some((start, elapsed)) = running {
        let end = cursor_line.unwrap_or(start).max(start);
        if let Some((top, bottom)) = rows_of(lines, start, end) {
            out.push(Segment {
                start,
                top,
                bottom,
                header: rows_of(lines, start, start),
                status: Status::Running,
                hidden: 0,
                foldable: false,
                duration: Some(elapsed),
            });
        }
    }
    out
}

/// Duración legible: "850 ms", "2,5 s", "42 s", "1 min 05 s", "1 h 02 min" (coma decimal en
/// español).
pub(crate) fn duration_label(d: Duration) -> String {
    let ms = d.as_millis();
    let secs = d.as_secs();
    let decimal = if es() { "," } else { "." };
    match secs {
        0 => format!("{ms} ms"),
        1..=9 => format!("{secs}{decimal}{} s", (ms % 1000) / 100),
        10..=59 => format!("{secs} s"),
        60..=3599 => format!("{} min {:02} s", secs / 60, secs % 60),
        _ => format!("{} h {:02} min", secs / 3600, (secs % 3600) / 60),
    }
}

fn es() -> bool {
    crate::i18n::current() == crate::i18n::Lang::Es
}

/// Texto de la etiqueta de la derecha del encabezado (sin la flecha).
pub(super) fn label(seg: &Segment) -> String {
    let mut parts: Vec<String> = Vec::new();
    match seg.status {
        Status::Running => {
            parts.push(if es() { "corriendo" } else { "running" }.to_string());
            if let Some(d) = seg.duration {
                // Mientras corre, de a segundos (sin decimales que cambien a cada cuadro).
                let s = d.as_secs();
                parts.push(if s < 60 {
                    format!("{s} s")
                } else {
                    duration_label(Duration::from_secs(s))
                });
            }
        }
        Status::Ok | Status::Failed(_) => {
            if let Some(d) = seg.duration {
                parts.push(duration_label(d));
            }
            if let Status::Failed(c) = seg.status {
                parts.push(format!("{} {c}", if es() { "código" } else { "exit" }));
            }
        }
    }
    if seg.hidden > 0 {
        let n = seg.hidden;
        parts.push(match (es(), n) {
            (true, 1) => "1 línea oculta".to_string(),
            (true, _) => format!("{n} líneas ocultas"),
            (false, 1) => "1 hidden line".to_string(),
            (false, _) => format!("{n} hidden lines"),
        });
    }
    parts.join(" · ")
}

/// Colores de los recuadros (de la paleta de la terminal).
pub struct BlockColors {
    pub fg: Hsla,
    pub ok: Hsla,
    pub error: Hsla,
    pub running: Hsla,
    /// Fondo opaco de la etiqueta (tapa el texto de la terminal que pase por debajo).
    pub label_bg: Hsla,
    /// Sombra del encabezado fijo (ver `sticky_shadow.rs`).
    pub shadow: Hsla,
}

impl BlockColors {
    /// (encabezado, borde) según el estado.
    fn of(&self, status: Status) -> (Hsla, Hsla) {
        match status {
            Status::Ok => (self.fg.opacity(0.055), self.fg.opacity(0.11)),
            Status::Failed(_) => (self.error.opacity(0.14), self.error.opacity(0.4)),
            Status::Running => (self.running.opacity(0.1), self.running.opacity(0.5)),
        }
    }
}

/// `a` con un `t` de `b` (0 = `a`, 1 = `b`).
fn mix(a: Rgb8, b: Rgb8, t: f32) -> Rgb8 {
    let ch = |x: u8, y: u8| crate::num::round_u8(f32::from(x) + (f32::from(y) - f32::from(x)) * t);
    Rgb8 {
        r: ch(a.r, b.r),
        g: ch(a.g, b.g),
        b: ch(a.b, b.b),
    }
}

fn row_y(bounds: Bounds<Pixels>, m: Metrics, row: usize) -> Pixels {
    bounds.origin.y + m.line_h * row as f32
}

/// Fondo, borde y encabezado de cada recuadro: se dibuja antes que el texto.
pub(super) fn paint_back(
    segs: &[Segment],
    bounds: Bounds<Pixels>,
    m: Metrics,
    colors: &BlockColors,
    window: &mut Window,
) {
    let x0 = bounds.origin.x - px(FRAME_LEFT);
    let width = bounds.size.width + px(FRAME_LEFT) - px(2.);
    let half = px(GAP / 2.0);
    for seg in segs {
        let (head, border) = colors.of(seg.status);
        let y0 = row_y(bounds, m, seg.top) + half;
        let y1 = row_y(bounds, m, seg.bottom + 1) - half;
        let frame = Bounds::new(point(x0, y0), size(width, y1 - y0));
        window.paint_quad(
            fill(frame, colors.fg.opacity(0.03))
                .corner_radii(px(RADIUS))
                .border_widths(px(1.))
                .border_color(border),
        );
        if let Some((h0, h1)) = seg.header {
            let top = if h0 == seg.top { y0 } else { row_y(bounds, m, h0) };
            let bottom = if h1 == seg.bottom { y1 } else { row_y(bounds, m, h1 + 1) };
            let round = |edge: bool| if edge { px(RADIUS) } else { px(0.) };
            let corners = Corners {
                top_left: round(h0 == seg.top),
                top_right: round(h0 == seg.top),
                bottom_right: round(h1 == seg.bottom),
                bottom_left: round(h1 == seg.bottom),
            };
            window.paint_quad(fill(Bounds::new(point(x0, top), size(width, bottom - top)), head).corner_radii(corners));
        }
    }
}

/// Estilo del texto de las etiquetas.
pub(super) struct LabelStyle {
    pub family: SharedString,
    pub size: Pixels,
}

/// Encabezado fijo (como las secciones de una lista de macOS): el bloque de arriba de la pantalla
/// cuyo encabezado ya subió fuera de la vista. Solo si del bloque se ven al menos dos filas.
pub(super) fn sticky(segs: &[Segment]) -> Option<&Segment> {
    segs.iter().find(|s| s.top == 0 && s.header.is_none() && s.bottom > 0)
}

/// Encabezado fijo a dibujar: el bloque y la línea de su comando.
pub(super) struct Pinned {
    pub seg: Segment,
    pub command: String,
}

/// Qué hace un clic en lo dibujado encima del texto.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Hit {
    /// La etiqueta: pliega o despliega el bloque que empieza en esa línea.
    Fold(i64),
    /// El encabezado fijo: lleva al comienzo del comando.
    Top(i64),
}

impl Hit {
    fn start(self) -> i64 {
        match self {
            Self::Fold(s) | Self::Top(s) => s,
        }
    }
}

/// Ícono de estado y etiqueta de cada encabezado, y el encabezado fijo: se dibuja encima del texto.
/// Devuelve dónde quedó lo que responde al clic (lo primero gana).
#[expect(
    clippy::too_many_arguments,
    reason = "pintado de GPUI: ventana, contexto, medidas y estilos van juntos"
)]
pub(super) fn paint_front(
    segs: &[Segment],
    pinned: Option<&Pinned>,
    bounds: Bounds<Pixels>,
    m: Metrics,
    colors: &BlockColors,
    style: &LabelStyle,
    window: &mut Window,
    cx: &mut App,
) -> Vec<(Bounds<Pixels>, Hit)> {
    let mut hits = Vec::new();
    for seg in segs {
        let Some((h0, _)) = seg.header else { continue };
        let cy = row_y(bounds, m, h0) + m.line_h / 2.0;
        paint_status(seg.status, point(bounds.origin.x - px(14.), cy), colors, window);
        if let Some(pill) = paint_label(seg, h0, bounds, m, colors, style, window, cx) {
            hits.push((pill, Hit::Fold(seg.start)));
        }
    }
    if let Some(p) = pinned {
        hits.extend(paint_pinned(p, bounds, m, colors, style, window, cx));
    }
    hits
}

/// La barra del encabezado fijo, sobre la primera fila.
fn paint_pinned(
    p: &Pinned,
    bounds: Bounds<Pixels>,
    m: Metrics,
    colors: &BlockColors,
    style: &LabelStyle,
    window: &mut Window,
    cx: &mut App,
) -> Vec<(Bounds<Pixels>, Hit)> {
    let (head, border) = colors.of(p.seg.status);
    let x0 = bounds.origin.x - px(FRAME_LEFT);
    let width = bounds.size.width + px(FRAME_LEFT) - px(2.);
    let bar = Bounds::new(
        point(x0, bounds.origin.y + px(GAP / 2.0)),
        size(width, m.line_h - px(GAP / 2.0)),
    );
    super::sticky_shadow::paint(bar, colors.shadow, window);
    // Opaca (tapa el texto que pasa por debajo), con el tono del encabezado.
    window.paint_quad(fill(bar, colors.label_bg).corner_radii(px(RADIUS)));
    window.paint_quad(
        fill(bar, head)
            .corner_radii(px(RADIUS))
            .border_widths(px(1.))
            .border_color(border),
    );
    let cy = bounds.origin.y + m.line_h / 2.0;
    paint_status(p.seg.status, point(bounds.origin.x - px(14.), cy), colors, window);
    let command: String = p.command.lines().next().unwrap_or_default().trim_end().to_string();
    if !command.is_empty() {
        let run = TextRun {
            len: command.len(),
            font: super::terminal_font(style.family.clone()),
            color: colors.fg,
            background_color: None,
            underline: None,
            strikethrough: None,
        };
        let line = window
            .text_system()
            .shape_line(command.into(), style.size, &[run], None);
        let _ = line.paint(
            point(bounds.origin.x, bounds.origin.y),
            m.line_h,
            TextAlign::Left,
            None,
            window,
            cx,
        );
    }
    let mut hits = Vec::new();
    if let Some(pill) = paint_label(&p.seg, 0, bounds, m, colors, style, window, cx) {
        hits.push((pill, Hit::Fold(p.seg.start)));
    }
    hits.push((bar, Hit::Top(p.seg.start)));
    hits
}

/// La etiqueta de la derecha de un encabezado (duración, código, líneas ocultas y flecha) en la
/// fila `row`. Devuelve su recuadro si pliega.
#[expect(
    clippy::too_many_arguments,
    reason = "pintado de GPUI: ventana, contexto, medidas y estilos van juntos"
)]
fn paint_label(
    seg: &Segment,
    row: usize,
    bounds: Bounds<Pixels>,
    m: Metrics,
    colors: &BlockColors,
    style: &LabelStyle,
    window: &mut Window,
    cx: &mut App,
) -> Option<Bounds<Pixels>> {
    let text = label(seg);
    if text.is_empty() && !seg.foldable {
        return None;
    }
    let cy = row_y(bounds, m, row) + m.line_h / 2.0;
    let text_size = style.size * 0.85;
    let color = colors.fg.opacity(0.62);
    let run = TextRun {
        len: text.len(),
        font: super::terminal_font(style.family.clone()),
        color,
        background_color: None,
        underline: None,
        strikethrough: None,
    };
    let line = window.text_system().shape_line(text.into(), text_size, &[run], None);
    let chevron = if seg.foldable { px(12.) } else { px(0.) };
    let pad = px(6.);
    let w = line.width + chevron + pad * 2.0;
    let h = m.line_h - px(4.);
    let right = bounds.origin.x + bounds.size.width - px(8.);
    let pill = Bounds::new(point(right - w, cy - h / 2.0), size(w, h));
    window.paint_quad(fill(pill, colors.label_bg).corner_radii(px(4.)));
    let _ = line.paint(
        point(pill.origin.x + pad, row_y(bounds, m, row)),
        m.line_h,
        TextAlign::Left,
        None,
        window,
        cx,
    );
    if !seg.foldable {
        return None;
    }
    let at = point(pill.origin.x + pad + line.width + px(6.), cy);
    paint_chevron(at, seg.hidden > 0, color, window);
    Some(pill)
}

/// ✓ en un círculo (bien), ✗ (falló) o un punto con anillo (en curso), centrado en `c`.
fn paint_status(status: Status, c: Point<Pixels>, colors: &BlockColors, window: &mut Window) {
    let (color, r) = match status {
        Status::Ok => (colors.ok, px(5.5)),
        Status::Failed(_) => (colors.error, px(5.5)),
        Status::Running => (colors.running, px(5.5)),
    };
    let ring = Bounds::new(point(c.x - r, c.y - r), size(r * 2.0, r * 2.0));
    window.paint_quad(outline(ring, color, BorderStyle::default()).corner_radii(r));
    let mut path = PathBuilder::stroke(px(1.4));
    match status {
        Status::Ok => {
            path.move_to(point(c.x - px(2.6), c.y + px(0.2)));
            path.line_to(point(c.x - px(0.7), c.y + px(2.1)));
            path.line_to(point(c.x + px(2.7), c.y - px(1.9)));
        }
        Status::Failed(_) => {
            path.move_to(point(c.x - px(2.2), c.y - px(2.2)));
            path.line_to(point(c.x + px(2.2), c.y + px(2.2)));
            path.move_to(point(c.x + px(2.2), c.y - px(2.2)));
            path.line_to(point(c.x - px(2.2), c.y + px(2.2)));
        }
        Status::Running => {
            let dot = Bounds::new(point(c.x - px(2.), c.y - px(2.)), size(px(4.), px(4.)));
            window.paint_quad(fill(dot, color).corner_radii(px(2.)));
            return;
        }
    }
    if let Ok(path) = path.build() {
        window.paint_path(path, color);
    }
}

/// Flecha de plegado: ▸ plegado, ▾ abierto.
fn paint_chevron(at: Point<Pixels>, folded: bool, color: Hsla, window: &mut Window) {
    let mut path = PathBuilder::stroke(px(1.3));
    if folded {
        path.move_to(point(at.x, at.y - px(3.)));
        path.line_to(point(at.x + px(3.), at.y));
        path.line_to(point(at.x, at.y + px(3.)));
    } else {
        path.move_to(point(at.x - px(1.), at.y - px(1.5)));
        path.line_to(point(at.x + px(2.), at.y + px(1.5)));
        path.line_to(point(at.x + px(5.), at.y - px(1.5)));
    }
    if let Ok(path) = path.build() {
        window.paint_path(path, color);
    }
}

/// Dónde quedaron las etiquetas que pliegan en el último cuadro.
pub(super) type FoldHits = Rc<RefCell<Vec<(Bounds<Pixels>, Hit)>>>;

/// Pedidos de la terminal al `Workspace` sobre un bloque (un comando terminado).
#[derive(Clone, Debug)]
pub enum BlockEvent {
    /// Clic en el margen de un bloque: menú (copiar comando o salida, enviar la salida al agente) en
    /// esa posición de la ventana.
    Menu(BlockText, Point<Pixels>, Option<BlockFold>),
}

/// Plegado de un comando con salida, para el menú del bloque.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BlockFold {
    /// Primera línea del bloque (lo identifica).
    pub start: i64,
    pub folded: bool,
}

impl BlockFold {
    /// `None` si el comando no tuvo salida (no hay qué plegar).
    pub(super) fn of(block: &Block) -> Option<Self> {
        (block.output <= block.end).then_some(Self {
            start: block.start,
            folded: block.folded,
        })
    }
}

impl EventEmitter<BlockEvent> for TerminalView {}

impl TerminalView {
    /// ¿`pos` está en el margen izquierdo de una fila con bloque?
    fn block_under(&self, pos: Point<Pixels>, window: &mut Window) -> Option<kuntur_term::Block> {
        let b = self.bounds.get();
        if pos.x >= b.origin.x || pos.x < b.origin.x - px(FRAME_LEFT) || pos.y < b.origin.y {
            return None;
        }
        let m = self.metrics(window);
        let (_, row, _) = self.cell_at(pos, m);
        self.pane.block_at_line(self.line_of_row(row))
    }

    /// La etiqueta o el encabezado fijo bajo `pos`, si hay.
    fn hit_under(&self, pos: Point<Pixels>) -> Option<Hit> {
        self.fold_hits
            .borrow()
            .iter()
            .find(|(b, _)| b.contains(&pos))
            .map(|&(_, h)| h)
    }

    /// El encabezado fijo del cuadro actual, si hace falta.
    pub(super) fn pinned_header(&self, segs: &[Segment]) -> Option<Pinned> {
        let seg = sticky(segs)?.clone();
        let command = self.pane.with_emulator(|e| e.text_of_lines(seg.start, seg.start));
        Some(Pinned { seg, command })
    }

    /// Clic en la etiqueta (pliega) o en el margen (menú) de un bloque. `true` si lo usó.
    pub(super) fn block_click(&mut self, ev: &MouseDownEvent, window: &mut Window, cx: &mut Context<Self>) -> bool {
        if ev.button == MouseButton::Left
            && let Some(hit) = self.hit_under(ev.position)
        {
            match hit {
                Hit::Fold(start) => {
                    self.pane.toggle_fold(start);
                    self.fold_toggled(start, cx);
                }
                Hit::Top(start) => self.pane.with_emulator(|e| e.scroll_to_abs_line(start)),
            }
            cx.notify();
            return true;
        }
        if !matches!(ev.button, MouseButton::Left | MouseButton::Right) {
            return false;
        }
        let Some(block) = self.block_under(ev.position, window) else {
            return false;
        };
        let text = self.pane.block_text(&block);
        cx.emit(BlockEvent::Menu(text, ev.position, BlockFold::of(&block)));
        true
    }

    /// Pliega o despliega la salida del comando que empieza en `start` (menú del bloque).
    pub fn toggle_fold(&mut self, start: i64, cx: &mut Context<Self>) {
        if self.pane.toggle_fold(start).is_some() {
            self.fold_toggled(start, cx);
            cx.notify();
        }
    }

    /// Pliega o despliega todos los comandos (paleta).
    pub fn set_all_folded(&mut self, folded: bool, cx: &mut Context<Self>) {
        self.pane.set_all_folded(folded);
        cx.notify();
    }

    /// El mouse pasó por el margen o por una etiqueta: mano.
    pub(super) fn update_block_hover(&mut self, pos: Point<Pixels>, window: &mut Window, cx: &mut Context<Self>) {
        let over = self
            .hit_under(pos)
            .map(Hit::start)
            .or_else(|| self.block_under(pos, window).map(|b| b.start));
        if over != self.hover_block {
            self.hover_block = over;
            cx.notify();
        }
    }

    /// Ctrl+Shift+↑ / ↓: el comando anterior o el siguiente arriba de la pantalla. No en pantalla
    /// alterna (un programa a pantalla completa usa sus teclas). `true` si lo usó.
    pub(super) fn jump_block(&mut self, older: bool, cx: &mut Context<Self>) -> bool {
        if self.pane.with_emulator(|e| e.mode().contains(TermMode::ALT_SCREEN)) {
            return false;
        }
        if self.pane.jump_to_block(older) {
            cx.notify();
        }
        true
    }

    /// Prueba de humo (`KUNTUR_SMOKE_BLOCK_MENU`): abre el menú del último bloque, junto a su ícono.
    pub fn smoke_block_menu(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(block) = self.pane.last_block() else { return };
        let m = self.metrics(window);
        let row = self.row_of_line(block.start).unwrap_or(0);
        let b = self.bounds.get();
        let pos = point(b.origin.x - px(14.), b.origin.y + m.line_h * (row as f32 + 1.0));
        let text = self.pane.block_text(&block);
        cx.emit(BlockEvent::Menu(text, pos, BlockFold::of(&block)));
    }

    /// Prueba de humo (`KUNTUR_SMOKE_FOLD`): pliega el primer comando con salida.
    pub fn smoke_fold(&mut self, cx: &mut Context<Self>) {
        let (blocks, _) = self.pane.blocks_and_running();
        if let Some(b) = blocks.iter().find(|b| b.output <= b.end) {
            self.toggle_fold(b.start, cx);
        }
    }

    /// Dónde empieza el último comando terminado (OSC 133): cambia cada vez que termina uno.
    pub fn last_block_start(&self) -> Option<i64> {
        self.pane.last_block().map(|b| b.start)
    }

    /// Comando y salida del último comando terminado (para la paleta).
    pub fn last_block_text(&self) -> Option<BlockText> {
        let block = self.pane.last_block()?;
        Some(self.pane.block_text(&block))
    }

    /// Línea absoluta de la fila `row` del último cuadro (debajo del final: la última que existe).
    pub(super) fn line_of_row(&self, row: usize) -> i64 {
        match self.view_lines.get(row).copied().flatten() {
            Some(line) => line,
            None => self.view_lines.iter().rev().find_map(|l| *l).unwrap_or_else(|| {
                self.pane
                    .with_emulator(|e| e.top_abs_line() + i64::try_from(row).unwrap_or(0))
            }),
        }
    }

    /// Fila del último cuadro que muestra la línea absoluta `line`.
    pub(super) fn row_of_line(&self, line: i64) -> Option<usize> {
        self.view_lines.iter().position(|&l| l == Some(line))
    }

    /// Colores de los recuadros, de la paleta de la terminal.
    pub(super) fn block_colors(&self) -> BlockColors {
        let p = &self.palette;
        BlockColors {
            fg: super::to_color(p.fg),
            ok: super::to_color(p.ansi[2]),
            error: super::to_color(p.ansi[1]),
            running: super::to_color(p.cursor),
            label_bg: super::to_color(mix(p.bg, p.fg, 0.07)),
            shadow: super::sticky_shadow::color(p.bg),
        }
    }

    /// Recuadros a dibujar en este cuadro. Mientras un comando corre, se redibuja cada segundo
    /// (su tiempo avanza).
    pub(super) fn block_segments(&mut self, screen: &kuntur_term::Screen, cx: &mut Context<Self>) -> Vec<Segment> {
        if self.pane.with_emulator(|e| e.mode().contains(TermMode::ALT_SCREEN)) {
            return Vec::new();
        }
        let (blocks, running) = self.pane.blocks_and_running();
        let cursor_line = self.pane.with_emulator(|e| e.cursor_abs().line);
        let segs = segments(&screen.lines, &blocks, running, Some(cursor_line));
        let now = Instant::now();
        if segs.iter().any(|s| s.status == Status::Running) && self.block_tick.is_none_or(|t| now >= t) {
            self.block_tick = Some(now + Duration::from_secs(1));
            cx.spawn(async move |this, cx| {
                cx.background_executor().timer(Duration::from_secs(1)).await;
                let _ = this.update(cx, |_, cx| cx.notify());
            })
            .detach();
        }
        segs
    }
}

#[cfg(test)]
mod tests {
    // Sin `use super::*`: gpui-kit exporta su propio `test`.
    use super::{Segment, Status, duration_label, label, segments, sticky};
    use kuntur_term::Block;
    use std::time::Duration;

    fn block(start: i64, output: i64, end: i64, exit: Option<i32>, folded: bool) -> Block {
        Block {
            start,
            output,
            end,
            exit,
            command: None,
            input: None,
            duration: Some(Duration::from_millis(3100)),
            folded,
        }
    }

    fn all(lines: std::ops::RangeInclusive<i64>) -> Vec<Option<i64>> {
        lines.map(Some).collect()
    }

    #[test]
    fn recuadros_de_los_bloques_visibles() {
        // Pantalla con las líneas 10..=19. Bloque A: 8..=12 (empieza arriba, fuera de la vista);
        // bloque B: 13..=16, encabezado 13, falló; bloque C: 30.. no se ve.
        let blocks = [
            block(8, 9, 12, Some(0), false),
            block(13, 14, 16, Some(2), false),
            block(30, 31, 32, Some(0), false),
        ];
        let segs = segments(&all(10..=19), &blocks, None, None);
        assert_eq!(segs.len(), 2);
        assert_eq!((segs[0].top, segs[0].bottom, segs[0].header), (0, 2, None));
        assert_eq!((segs[1].top, segs[1].bottom, segs[1].header), (3, 6, Some((3, 3))));
        assert_eq!(segs[1].status, Status::Failed(2));
        assert!(segs[1].foldable);
    }

    #[test]
    fn un_bloque_plegado_ocupa_solo_su_encabezado() {
        // Líneas 14..=16 plegadas: la pantalla salta de 13 a 17.
        let lines = vec![Some(12), Some(13), Some(17), Some(18)];
        let segs = segments(&lines, &[block(13, 14, 16, Some(0), true)], None, None);
        assert_eq!((segs[0].top, segs[0].bottom, segs[0].hidden), (1, 1, 3));
    }

    /// Encabezado fijo: un comando largo cuyo encabezado subió fuera de la pantalla deja su
    /// encabezado pegado arriba mientras se ve su salida.
    #[test]
    fn el_encabezado_que_salio_por_arriba_queda_fijo() {
        // Pantalla 10..=19; el bloque 5..=15 empezó arriba (encabezado 5, fuera de la vista).
        let segs = segments(&all(10..=19), &[block(5, 6, 15, Some(0), false)], None, None);
        assert_eq!(sticky(&segs).map(|s| s.start), Some(5));
        // Con el encabezado a la vista no hace falta.
        let segs = segments(&all(0..=9), &[block(5, 6, 15, Some(0), false)], None, None);
        assert_eq!(sticky(&segs), None);
        // Si del bloque queda una sola fila, taparla no tiene sentido.
        let segs = segments(&all(15..=24), &[block(5, 6, 15, Some(0), false)], None, None);
        assert_eq!(sticky(&segs), None);
    }

    #[test]
    fn el_comando_en_curso_llega_hasta_el_cursor() {
        let segs = segments(&all(0..=9), &[], Some((4, Duration::from_secs(7))), Some(6));
        assert_eq!(segs.len(), 1);
        assert_eq!((segs[0].top, segs[0].bottom, segs[0].header), (4, 6, Some((4, 4))));
        assert_eq!(segs[0].status, Status::Running);
    }

    #[test]
    fn etiqueta_del_encabezado() {
        crate::i18n::set(crate::i18n::Lang::Es);
        let mut seg = Segment {
            start: 0,
            top: 0,
            bottom: 3,
            header: Some((0, 0)),
            status: Status::Ok,
            hidden: 0,
            foldable: true,
            duration: Some(Duration::from_millis(3100)),
        };
        assert_eq!(label(&seg), "3,1 s");
        seg.status = Status::Failed(101);
        assert_eq!(label(&seg), "3,1 s · código 101");
        seg.hidden = 214;
        assert_eq!(label(&seg), "3,1 s · código 101 · 214 líneas ocultas");
        seg.status = Status::Running;
        seg.hidden = 0;
        seg.duration = Some(Duration::from_millis(7900));
        assert_eq!(label(&seg), "corriendo · 7 s");
        assert_eq!(duration_label(Duration::from_secs(65)), "1 min 05 s");
    }
}

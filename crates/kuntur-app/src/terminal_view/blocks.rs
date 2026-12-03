//! Bloques (OSC 133): cada comando enviado desde el prompt, con su salida, se marca con una raya
//! fina en el margen izquierdo. Tenue si terminó bien; roja si terminó con error (color solo para
//! estado). No ocupa columnas de la terminal: se dibuja en el relleno izquierdo.

use gpui_kit::*;
use kuntur_term::{BlockText, TermMode};

use super::{Metrics, TerminalView};

/// Ancho de la raya y separación desde el texto.
const BAR_W: f32 = 2.0;
const BAR_GAP: f32 = 7.0;

pub struct BlockColors {
    pub ok: Hsla,
    pub error: Hsla,
}

/// `blocks`: (fila inicial, fila final, código de salida) ya recortados a la pantalla.
pub(super) fn paint(
    blocks: &[(usize, usize, Option<i32>)],
    bounds: Bounds<Pixels>,
    m: Metrics,
    colors: &BlockColors,
    window: &mut Window,
) {
    for &(top, bottom, exit) in blocks {
        let color = match exit {
            Some(0) | None => colors.ok,
            Some(_) => colors.error,
        };
        let origin = point(
            bounds.origin.x - px(BAR_GAP),
            bounds.origin.y + m.line_h * top as f32 + px(2.),
        );
        let height = m.line_h * (bottom - top + 1) as f32 - px(4.);
        window.paint_quad(fill(Bounds::new(origin, size(px(BAR_W), height)), color));
    }
}

/// Pedidos de la terminal al `Workspace` sobre un bloque (un comando terminado).
#[derive(Clone, Debug)]
pub enum BlockEvent {
    /// Clic en la raya del margen: menú (copiar comando o salida, enviar la salida al agente) en esa
    /// posición de la ventana.
    Menu(BlockText, Point<Pixels>),
}

impl EventEmitter<BlockEvent> for TerminalView {}

impl TerminalView {
    /// ¿`pos` está sobre la raya de un bloque (el margen izquierdo de una fila con bloque)?
    fn block_under(&self, pos: Point<Pixels>, window: &mut Window) -> Option<kuntur_term::Block> {
        let b = self.bounds.get();
        if pos.x >= b.origin.x || pos.x < b.origin.x - px(BAR_GAP + 6.) || pos.y < b.origin.y {
            return None;
        }
        let m = self.metrics(window);
        let (_, row, _) = self.cell_at(pos, m);
        self.pane.block_at_row(row)
    }

    /// Clic (izquierdo o derecho) en la raya de un bloque: pide el menú. `true` si lo usó.
    pub(super) fn block_click(&mut self, ev: &MouseDownEvent, window: &mut Window, cx: &mut Context<Self>) -> bool {
        if !matches!(ev.button, MouseButton::Left | MouseButton::Right) {
            return false;
        }
        let Some(block) = self.block_under(ev.position, window) else {
            return false;
        };
        let text = self.pane.block_text(&block);
        cx.emit(BlockEvent::Menu(text, ev.position));
        true
    }

    /// El mouse pasó por el margen: mano sobre la raya de un bloque.
    pub(super) fn update_block_hover(&mut self, pos: Point<Pixels>, window: &mut Window, cx: &mut Context<Self>) {
        let over = self.block_under(pos, window).map(|b| b.start);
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

    /// Prueba de humo (`KUNTUR_SMOKE_BLOCK_MENU`): abre el menú del último bloque, junto a su raya.
    pub fn smoke_block_menu(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(block) = self.pane.last_block() else { return };
        let m = self.metrics(window);
        let row = self.pane.with_emulator(|e| e.abs_to_row(block.start)).max(0);
        let b = self.bounds.get();
        let pos = point(b.origin.x - px(BAR_GAP), b.origin.y + m.line_h * (row as f32 + 1.0));
        let text = self.pane.block_text(&block);
        cx.emit(BlockEvent::Menu(text, pos));
    }

    /// Comando y salida del último comando terminado (para la paleta).
    pub fn last_block_text(&self) -> Option<BlockText> {
        let block = self.pane.last_block()?;
        Some(self.pane.block_text(&block))
    }
}

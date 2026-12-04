//! Acciones al pasar el mouse por un comando (Ronda 2): con el mouse sobre un bloque (OSC 133) su
//! encabezado muestra una barrita de botones, sin abrir el menú del margen: copiar el comando o la
//! salida, volver a ejecutarlo, plegar la salida y enviarla al agente de la sesión. Si el comando
//! falló, la primera acción es "Pedir ayuda a …" (le manda comando, código y salida al agente y lo
//! envía). Sin agente en la sesión, los botones del agente quedan desactivados con su motivo.
//!
//! La barra va a la izquierda de la etiqueta del encabezado (duración, código, plegar), o en el
//! encabezado fijo si el del bloque ya subió fuera de la vista. Plegar y volver a ejecutar los hace
//! la terminal; el resto (portapapeles con aviso, el agente) lo hace el `Workspace`, con el mismo
//! código que el menú del bloque (ver `workspace/block_menu_view.rs`).

use std::sync::Arc;
use std::time::Duration;

use gpui_kit::assets::IconName;
use gpui_kit::component::{Icon, h_flex, tooltip::Tooltip};
use gpui_kit::*;
use kuntur_term::{Block, BlockText};

use super::blocks::{self, BlockFold, Segment, Status};
use super::{Metrics, TerminalView};
use crate::i18n::{T, t};

/// Espera entre pegar el pedido de ayuda y el Enter que lo envía (el agente termina de recibir el
/// pegado antes de la tecla).
const SUBMIT_AFTER: Duration = Duration::from_millis(300);
/// Separación entre la barra y la etiqueta de la derecha.
const BAR_GAP: f32 = 6.0;

/// Lo que hace un botón de la barra (o un ítem del menú del bloque).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BlockAction {
    CopyCommand,
    CopyOutput,
    /// Vuelve a escribir el comando en el prompt, con Enter.
    Rerun,
    ToggleFold,
    /// Pega la salida en el agente de la sesión, sin Enter (el usuario agrega su pedido).
    SendToAgent,
    /// Le pide ayuda al agente con un comando que falló: pega comando y salida y lo envía.
    AskHelp,
}

/// Pedido de la barra al `Workspace` (las acciones que no resuelve la terminal sola).
#[derive(Clone, Debug)]
pub struct BlockActionEvent {
    pub action: BlockAction,
    pub text: BlockText,
    pub fold: Option<BlockFold>,
}

impl EventEmitter<BlockActionEvent> for TerminalView {}

/// Estado de la barra en una terminal.
#[derive(Default)]
pub(super) struct BlockHover {
    /// Posición del mouse sobre la terminal (`None` si salió).
    mouse: Option<Point<Pixels>>,
    /// Recuadros del último cuadro: con ellos se sabe sobre qué bloque está el mouse.
    segs: Vec<Segment>,
    /// Bloque con la barra a la vista (su primera línea), para redibujar solo si cambia.
    shown: Option<i64>,
    /// Agente de la sesión al que se le puede pasar la salida (su nombre), lo informa el `Workspace`.
    agent: Option<SharedString>,
    /// Prueba de humo: la posición del mouse queda fija (el mouse real está en otra pantalla).
    smoke: bool,
}

/// Un botón de la barra: qué hace y si se puede usar (si no, el motivo va en su globo).
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Button {
    pub action: BlockAction,
    pub enabled: bool,
}

/// Lo que se sabe del bloque bajo el mouse para armar la barra.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct BarContext {
    pub failed: bool,
    /// Volver a ejecutar: `None` si no se conoce el comando limpio (sin el prompt); si no, si el
    /// prompt está libre (no corre nada y no hay nada escrito).
    pub rerun: Option<bool>,
    pub foldable: bool,
    pub agent: bool,
}

/// Los botones de la barra, en orden. "Pedir ayuda" va primero si el comando falló.
pub(super) fn buttons(c: &BarContext) -> Vec<Button> {
    let mut out = Vec::new();
    let on = |action, enabled| Button { action, enabled };
    if c.failed {
        out.push(on(BlockAction::AskHelp, c.agent));
    }
    out.push(on(BlockAction::CopyCommand, true));
    out.push(on(BlockAction::CopyOutput, true));
    if let Some(free) = c.rerun {
        out.push(on(BlockAction::Rerun, free));
    }
    if c.foldable {
        out.push(on(BlockAction::ToggleFold, true));
    }
    out.push(on(BlockAction::SendToAgent, c.agent));
    out
}

/// El comando a volver a ejecutar: solo si se sabe sin el prompt (Kuntur vio el Enter o el shell
/// marcó dónde empezaba lo escrito) y es de una sola línea.
pub(super) fn rerun_command(block: &Block, text: &BlockText) -> Option<String> {
    if block.command.is_none() && block.input.is_none() {
        return None;
    }
    let cmd = text.command.trim();
    (!cmd.is_empty() && !cmd.contains('\n')).then(|| cmd.to_string())
}

/// El recuadro (terminado) que ocupa la fila `row`.
pub(super) fn segment_at(segs: &[Segment], row: usize) -> Option<&Segment> {
    segs.iter()
        .find(|s| s.status != Status::Running && (s.top..=s.bottom).contains(&row))
}

/// Fila donde va la barra: la del encabezado del bloque o, si subió fuera de la vista, la del
/// encabezado fijo (la primera) cuando el fijo es este bloque.
pub(super) fn bar_row(seg: &Segment, pinned: Option<i64>) -> Option<usize> {
    match seg.header {
        Some((h0, _)) => Some(h0),
        None => (pinned == Some(seg.start)).then_some(0),
    }
}

/// Texto del globo de un botón.
fn tip(b: &Button, agent: Option<&str>, folded: bool) -> SharedString {
    if !b.enabled {
        return match b.action {
            BlockAction::Rerun => t(T::BlockRerunBusy).into(),
            _ => t(T::BlockNoAgent).into(),
        };
    }
    let agent = agent.unwrap_or_default();
    match b.action {
        BlockAction::CopyCommand => t(T::BlockCopyCommand).into(),
        BlockAction::CopyOutput => t(T::BlockCopyOutput).into(),
        BlockAction::Rerun => t(T::BlockRerun).into(),
        BlockAction::ToggleFold => t(if folded { T::BlockUnfold } else { T::BlockFold }).into(),
        BlockAction::SendToAgent => format!("{} {agent}", t(T::BlockSendToAgent)).into(),
        BlockAction::AskHelp => t(T::BlockAskHelpTip).replace("{agent}", agent).into(),
    }
}

/// Texto del botón "Pedir ayuda a …".
pub(super) fn help_label(agent: Option<&str>) -> String {
    match agent {
        Some(name) => t(T::BlockAskHelp).replace("{agent}", name),
        None => t(T::BlockAskHelpNoAgent).to_string(),
    }
}

fn icon_of(action: BlockAction, folded: bool) -> IconName {
    match action {
        BlockAction::CopyCommand => IconName::SquareTerminal,
        BlockAction::CopyOutput => IconName::Copy,
        BlockAction::Rerun => IconName::RefreshCw,
        BlockAction::ToggleFold if folded => IconName::ChevronDown,
        BlockAction::ToggleFold => IconName::ChevronUp,
        BlockAction::SendToAgent | BlockAction::AskHelp => IconName::Bot,
    }
}

impl TerminalView {
    /// El `Workspace` informa el agente de la sesión al que esta terminal le puede pasar salidas.
    pub fn set_block_agent(&mut self, agent: Option<SharedString>, cx: &mut Context<Self>) {
        if self.block_hover.agent != agent {
            self.block_hover.agent = agent;
            if self.block_hover.shown.is_some() {
                cx.notify();
            }
        }
    }

    /// Fila de la terminal bajo `pos` (con el margen izquierdo); `None` fuera de ella.
    fn hover_row(&self, pos: Point<Pixels>, m: Metrics) -> Option<usize> {
        let b = self.bounds.get();
        let inside = pos.x >= b.origin.x - px(super::blocks::GUTTER)
            && pos.x < b.origin.x + b.size.width
            && pos.y >= b.origin.y
            && pos.y < b.origin.y + b.size.height;
        inside.then(|| crate::num::floor_usize(f32::from(pos.y - b.origin.y) / f32::from(m.line_h)))
    }

    /// Bloque al que le corresponde la barra con el mouse en `pos`, según `segs`.
    fn hover_target(&self, segs: &[Segment], m: Metrics) -> Option<i64> {
        let row = self.hover_row(self.block_hover.mouse?, m)?;
        segment_at(segs, row).map(|s| s.start)
    }

    /// El mouse se movió sobre la terminal: si cambia el bloque de la barra, redibuja.
    pub(super) fn track_block_mouse(&mut self, pos: Point<Pixels>, window: &mut Window, cx: &mut Context<Self>) {
        if self.block_hover.smoke {
            return;
        }
        self.block_hover.mouse = Some(pos);
        let m = self.metrics(window);
        let target = self.hover_target(&self.block_hover.segs, m);
        if target != self.block_hover.shown {
            cx.notify();
        }
    }

    /// El mouse salió de la terminal (o la tapó un menú): la barra se va.
    pub(super) fn leave_block_mouse(&mut self, cx: &mut Context<Self>) {
        if self.block_hover.smoke {
            return;
        }
        self.block_hover.mouse = None;
        if self.block_hover.shown.is_some() {
            cx.notify();
        }
    }

    /// Prueba de humo (`KUNTUR_SMOKE_BLOCK_HOVER`): el mouse "sobre" el encabezado del último
    /// comando terminado (no se mueve el mouse del sistema).
    pub fn smoke_block_hover(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(block) = self.pane.last_block() else { return };
        let m = self.metrics(window);
        let row = self.row_of_line(block.start).unwrap_or(0);
        let b = self.bounds.get();
        let pos = point(
            b.origin.x + b.size.width / 2.0,
            b.origin.y + m.line_h * (row as f32 + 0.5),
        );
        self.block_hover.mouse = Some(pos);
        self.block_hover.smoke = true;
        cx.notify();
    }

    /// Ejecuta una acción de la barra: plegar y volver a ejecutar aquí; el resto, el `Workspace`.
    fn run_hover_action(&mut self, start: i64, action: BlockAction, cx: &mut Context<Self>) {
        let Some(block) = self.pane.block_at_line(start).filter(|b| b.start == start) else {
            return;
        };
        let text = self.pane.block_text(&block);
        match action {
            BlockAction::ToggleFold => self.toggle_fold(start, cx),
            BlockAction::Rerun => {
                if let Some(cmd) = rerun_command(&block, &text) {
                    self.rerun(cmd);
                }
            }
            _ => cx.emit(BlockActionEvent {
                action,
                text,
                fold: BlockFold::of(&block),
            }),
        }
    }

    /// Escribe `command` en el prompt con Enter, como si se tecleara (queda como bloque nuevo).
    fn rerun(&self, command: String) {
        let pane = Arc::clone(&self.pane);
        std::thread::spawn(move || {
            pane.mark_command_start();
            let _ = pane.write(format!("{command}\r").as_bytes());
        });
    }

    /// Pega `text` (respeta bracketed paste) y, al rato, Enter: un pedido para el agente.
    pub fn paste_and_submit(&self, text: String) {
        let pane = Arc::clone(&self.pane);
        std::thread::spawn(move || {
            let _ = pane.paste(&text);
            std::thread::sleep(SUBMIT_AFTER);
            let _ = pane.write(b"\r");
        });
    }

    /// La barra del bloque bajo el mouse, si hay. `segs` y `pinned` son los del cuadro actual.
    pub(super) fn render_block_actions(
        &mut self,
        segs: &[Segment],
        pinned: Option<i64>,
        metrics: Metrics,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        self.block_hover.segs = segs.to_vec();
        let target = if self.selecting {
            None
        } else {
            self.hover_target(segs, metrics)
        };
        let seg = target.and_then(|start| segs.iter().find(|s| s.start == start));
        let placed = seg.and_then(|s| Some((s, bar_row(s, pinned)?)));
        self.block_hover.shown = placed.map(|(s, _)| s.start);
        let (seg, row) = placed?;
        let block = self.pane.block_at_line(seg.start).filter(|b| b.start == seg.start)?;
        let text = self.pane.block_text(&block);
        let agent = self.block_hover.agent.clone();
        let ctx = BarContext {
            failed: matches!(seg.status, Status::Failed(_)),
            rerun: rerun_command(&block, &text)
                .map(|_| self.pane.prompt_input().is_some_and(|l| l.text.trim().is_empty())),
            foldable: seg.foldable,
            agent: agent.is_some(),
        };
        let folded = block.folded;
        let right = self.label_left(seg, window) - px(BAR_GAP);
        let b = self.bounds.get();
        let btn = (metrics.line_h - px(4.)).max(px(18.));
        let bar_h = btn + px(4.);
        let cy = b.origin.y + metrics.line_h * (row as f32 + 0.5);
        let colors = self.block_colors();
        let fg = colors.fg;
        let hover = fg.opacity(0.12);
        let accent = super::to_color(self.palette.ansi[4]);
        let on_accent = if accent.l < 0.6 { white() } else { black() };
        let start = seg.start;
        let mut bar = h_flex()
            .id("block-actions")
            .h(bar_h)
            .p(px(1.))
            .gap(px(2.))
            .items_center()
            .rounded(px(7.))
            .bg(colors.label_bg)
            .border_1()
            .border_color(fg.opacity(0.16))
            .shadow_md()
            // Los clics en la barra no seleccionan texto ni abren el menú del bloque.
            .on_any_mouse_down(|_, _, cx| cx.stop_propagation());
        for (n, button) in buttons(&ctx).into_iter().enumerate() {
            let tip_text = tip(&button, agent.as_deref(), folded);
            let action = button.action;
            let base = div()
                .id(("block-action", n))
                .h(btn)
                .flex()
                .items_center()
                .justify_center()
                .gap(px(5.))
                .rounded(px(5.))
                .tooltip(move |window, cx| Tooltip::new(tip_text.clone()).build(window, cx));
            let base = if action == BlockAction::AskHelp {
                base.px(px(8.))
                    .bg(accent)
                    .text_color(on_accent)
                    .text_size(px(11.5))
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(Icon::new(IconName::Bot).size(px(12.)))
                    .child(help_label(agent.as_deref()))
            } else {
                base.w(btn)
                    .text_color(fg.opacity(0.8))
                    .child(Icon::new(icon_of(action, folded)).size(px(13.)))
            };
            let base = if button.enabled {
                base.cursor_pointer()
                    .hover(move |s| {
                        if action == BlockAction::AskHelp {
                            s.opacity(0.88)
                        } else {
                            s.bg(hover)
                        }
                    })
                    .on_click(cx.listener(move |this, _, _, cx| this.run_hover_action(start, action, cx)))
            } else {
                base.opacity(0.4)
            };
            bar = bar.child(base);
        }
        Some(
            anchored()
                .position(point(right, cy - bar_h / 2.0))
                .anchor(Anchor::TopRight)
                .child(bar)
                .into_any_element(),
        )
    }

    /// Borde izquierdo de la etiqueta de la derecha del encabezado (mismo cálculo que
    /// `blocks::paint_label`): la barra va justo antes.
    fn label_left(&self, seg: &Segment, window: &mut Window) -> Pixels {
        let b = self.bounds.get();
        let right = b.origin.x + b.size.width - px(8.);
        let text = blocks::label(seg);
        if text.is_empty() && !seg.foldable {
            return right;
        }
        let run = TextRun {
            len: text.len(),
            font: super::terminal_font(self.font_family.clone()),
            color: black(),
            background_color: None,
            underline: None,
            strikethrough: None,
        };
        let line = window
            .text_system()
            .shape_line(text.into(), px(self.font_size) * 0.85, &[run], None);
        let chevron = if seg.foldable { px(12.) } else { px(0.) };
        right - (line.width + chevron + px(12.))
    }
}

#[cfg(test)]
mod tests {
    // Sin `use super::*`: gpui-kit exporta su propio `test`.
    use super::{BarContext, BlockAction, Button, bar_row, buttons, rerun_command, segment_at};
    use crate::terminal_view::blocks::{Segment, Status};
    use kuntur_term::{Block, BlockText};

    fn ctx() -> BarContext {
        BarContext {
            failed: false,
            rerun: Some(true),
            foldable: true,
            agent: true,
        }
    }

    fn actions(c: &BarContext) -> Vec<BlockAction> {
        buttons(c).into_iter().map(|b| b.action).collect()
    }

    #[test]
    fn barra_de_un_comando_que_termino_bien() {
        use BlockAction::*;
        assert_eq!(
            actions(&ctx()),
            [CopyCommand, CopyOutput, Rerun, ToggleFold, SendToAgent]
        );
        // Sin salida no hay qué plegar; sin el comando limpio no se puede repetir.
        let c = BarContext {
            foldable: false,
            rerun: None,
            ..ctx()
        };
        assert_eq!(actions(&c), [CopyCommand, CopyOutput, SendToAgent]);
    }

    #[test]
    fn si_fallo_lo_primero_es_pedir_ayuda() {
        let c = BarContext { failed: true, ..ctx() };
        assert_eq!(
            buttons(&c).first(),
            Some(&Button {
                action: BlockAction::AskHelp,
                enabled: true
            })
        );
    }

    #[test]
    fn sin_agente_o_con_el_prompt_ocupado_se_desactivan() {
        let c = BarContext {
            failed: true,
            agent: false,
            rerun: Some(false),
            ..ctx()
        };
        let off: Vec<BlockAction> = buttons(&c)
            .into_iter()
            .filter(|b| !b.enabled)
            .map(|b| b.action)
            .collect();
        assert_eq!(
            off,
            [BlockAction::AskHelp, BlockAction::Rerun, BlockAction::SendToAgent]
        );
    }

    fn block(command: Option<&str>) -> Block {
        Block {
            start: 0,
            output: 1,
            end: 3,
            exit: Some(0),
            command: command.map(str::to_string),
            input: None,
            duration: None,
            folded: false,
        }
    }

    fn text(command: &str) -> BlockText {
        BlockText {
            command: command.into(),
            output: String::new(),
            exit: Some(0),
            duration: None,
        }
    }

    #[test]
    fn volver_a_ejecutar_solo_con_el_comando_limpio() {
        assert_eq!(
            rerun_command(&block(Some("git status")), &text(" git status ")),
            Some("git status".to_string())
        );
        // Leído de la pantalla sin marca de entrada: traería el prompt.
        assert_eq!(rerun_command(&block(None), &text("PS C:\\> git status")), None);
        // Varias líneas o vacío: no.
        assert_eq!(rerun_command(&block(Some("a")), &text("a\nb")), None);
        assert_eq!(rerun_command(&block(Some("")), &text("  ")), None);
    }

    fn seg(start: i64, top: usize, bottom: usize, header: Option<(usize, usize)>, status: Status) -> Segment {
        Segment {
            start,
            top,
            bottom,
            header,
            status,
            hidden: 0,
            foldable: true,
            duration: None,
        }
    }

    #[test]
    fn la_barra_va_en_el_encabezado_o_en_el_fijo() {
        let segs = [
            seg(5, 0, 3, None, Status::Ok),
            seg(20, 4, 7, Some((4, 4)), Status::Failed(1)),
            seg(30, 8, 9, Some((8, 8)), Status::Running),
        ];
        // El mouse en la salida del segundo: la barra va en su encabezado (fila 4).
        let s = segment_at(&segs, 6).map(|s| s.start);
        assert_eq!(s, Some(20));
        assert_eq!(bar_row(&segs[1], None), Some(4));
        // El primero subió: solo hay barra si su encabezado quedó fijo arriba.
        assert_eq!(bar_row(&segs[0], Some(5)), Some(0));
        assert_eq!(bar_row(&segs[0], None), None);
        // El que corre no tiene barra.
        assert_eq!(segment_at(&segs, 9), None);
    }
}

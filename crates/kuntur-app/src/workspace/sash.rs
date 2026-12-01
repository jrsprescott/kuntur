//! Separador vertical que se arrastra con el mouse para cambiar el ancho de un panel (panel
//! izquierdo, vista previa). El valor `drag` viaja mientras se arrastra: el contenedor lo recibe en
//! `on_drag_move` (para calcular el ancho) y en `on_drop` (para guardarlo).

use gpui_kit::*;

/// Ancho de la franja que se toma con el mouse; la línea visible mide 1 px.
pub(super) const HIT_WIDTH: f32 = 7.0;
/// Alto del agarre que aparece en el medio al pasar el mouse.
const GRIP_HEIGHT: f32 = 32.0;
/// Ancho del agarre.
const GRIP_WIDTH: f32 = 4.0;

/// Colores del separador.
#[derive(Clone, Copy, Debug)]
pub(super) struct SashColors {
    /// Fondo de la franja (el del panel que separa).
    pub(super) background: Hsla,
    /// Línea en reposo.
    pub(super) line: Hsla,
    /// Línea y agarre al pasar el mouse.
    pub(super) accent: Hsla,
}

/// Separador vertical con cursor de cambio de ancho y un agarre visible al pasar el mouse.
pub(super) fn vertical_sash<D: Clone + Render>(id: &'static str, drag: D, colors: SashColors) -> Stateful<Div> {
    let group = SharedString::from(format!("{id}-group"));
    div()
        .id(id)
        .group(group.clone())
        .relative()
        .w(px(HIT_WIDTH))
        .h_full()
        .flex_shrink_0()
        .flex()
        .justify_center()
        .cursor_ew_resize()
        .bg(colors.background)
        .on_drag(drag, |drag, _, _, cx| {
            cx.stop_propagation();
            cx.new(|_| drag.clone())
        })
        .child(
            div()
                .w(px(1.))
                .h_full()
                .bg(colors.line)
                .group_hover(group.clone(), move |s| s.w(px(2.)).bg(colors.accent)),
        )
        .child(
            div()
                .absolute()
                .top(relative(0.5))
                .mt(px(-GRIP_HEIGHT / 2.))
                .left(px((HIT_WIDTH - GRIP_WIDTH) / 2.))
                .w(px(GRIP_WIDTH))
                .h(px(GRIP_HEIGHT))
                .rounded_full()
                .group_hover(group, move |s| s.bg(colors.accent)),
        )
}

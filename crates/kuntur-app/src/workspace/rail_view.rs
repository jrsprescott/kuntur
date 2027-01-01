//! Riel izquierdo: una columna fina de íconos, siempre visible, con las vistas de Kuntur (uso,
//! auditoría, bases de datos, conexiones, MCP) arriba y la configuración abajo. Con el panel compacto lleva en medio
//! los agentes (ver `side_panel.rs`).

use super::*;
use crate::i18n::{T, t};

/// Lado del botón de un riel y sus esquinas (px).
const BUTTON: f32 = 32.0;
const BUTTON_RADIUS: f32 = 9.0;

/// Botón de un riel; encendido, con el acento suave.
pub(super) fn rail_button(
    c: &UiColors,
    id: &'static str,
    icon: IconName,
    tip: &'static str,
    on: bool,
) -> Stateful<Div> {
    icon_button(id, icon, c, tip)
        .relative()
        .size(px(BUTTON))
        .rounded(px(BUTTON_RADIUS))
        .when(on, |this| this.bg(c.selected).text_color(c.accent))
}

impl Workspace {
    /// El riel con `middle` entre las vistas y la configuración.
    pub(super) fn render_rail(&self, middle: AnyElement, cx: &mut Context<Self>) -> Div {
        let c = &self.colors;
        v_flex()
            .h_full()
            .w(px(PANEL_COMPACT))
            .flex_shrink_0()
            .items_center()
            .pt(px(crate::motion::CARD_GAP))
            .pb(px(crate::motion::CARD_GAP))
            .gap(px(4.))
            .bg(c.surface)
            .child(
                rail_button(c, "usage", IconName::ChartColumn, t(T::TipUsage), self.usage.open)
                    .on_click(cx.listener(|this, _, window, cx| this.toggle_usage(window, cx))),
            )
            .child(
                rail_button(c, "audit", IconName::ScrollText, t(T::TipAudit), self.audit.open)
                    .on_click(cx.listener(|this, _, window, cx| this.toggle_audit(window, cx))),
            )
            .child(
                rail_button(c, "database", IconName::Database, t(T::TipDatabase), self.database.open)
                    .on_click(cx.listener(|this, _, window, cx| this.toggle_database(window, cx))),
            )
            .child(
                rail_button(
                    c,
                    "connections",
                    IconName::Server,
                    t(T::TipConnections),
                    self.connections.open,
                )
                .on_click(cx.listener(|this, _, window, cx| this.toggle_connections(window, cx))),
            )
            .child(
                rail_button(c, "mcp", IconName::Plug, t(T::TipMcp), self.mcp.open)
                    .on_click(cx.listener(|this, _, window, cx| this.toggle_mcp(window, cx))),
            )
            .child(middle)
            .child(
                rail_button(
                    c,
                    "settings",
                    IconName::Settings,
                    t(T::SettingsTip),
                    self.settings_panel.open,
                )
                .on_click(cx.listener(|this, _, window, cx| this.toggle_settings(None, window, cx))),
            )
    }
}

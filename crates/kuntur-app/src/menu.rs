//! Menús flotantes al estilo macOS, iguales en toda la app (pestaña, bloque, shells, enlace,
//! archivos, IA local): panel redondeado con sombra en dos capas y filas de 30 px con ícono, texto y
//! atajo a la derecha. La fila bajo el mouse (o elegida con el teclado) se pinta con el color de
//! acento y el texto en blanco.
//!
//! Cada menú arma su lista con [`panel`], [`Row`], [`separator`], [`header`] y [`section`], y
//! la hace aparecer con `crate::motion::appear`; las acciones, la posición y el teclado siguen en
//! cada menú.

use gpui_kit::assets::IconName;
use gpui_kit::component::{Icon, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use crate::theme_bridge::UiColors;

/// Alto de una fila con la densidad en uso (30 px, o 22 px en la compacta; Fase 3).
pub fn row_h() -> f32 {
    crate::density::metrics().menu_row
}

/// Margen interior del panel con la densidad en uso.
pub fn pad() -> f32 {
    crate::density::metrics().menu_pad
}
/// Alto que ocupa un separador (la raya de 1 px y su aire).
pub const SEP_H: f32 = 9.0;
/// Esquinas del panel.
const RADIUS: f32 = 10.0;
/// Esquinas de la fila resaltada.
const ROW_RADIUS: f32 = 6.0;
/// Tamaño del texto de las filas.
const TEXT: f32 = 13.0;
/// Grupo de cada fila: el ícono y el atajo se ponen blancos cuando la fila se resalta.
const ROW_GROUP: &str = "menu-row";

/// Estado de una fila.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RowState {
    Normal,
    /// Bajo el mouse o elegida con el teclado.
    Active,
    /// No aplica: en gris y sin clic.
    Disabled,
}

/// Colores de una fila según su estado.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RowLook {
    pub bg: Option<Hsla>,
    pub text: Hsla,
    pub icon: Hsla,
    pub hint: Hsla,
}

/// Colores de una fila: la activa, en el acento con texto e ícono blancos (como macOS).
pub fn row_look(c: &UiColors, state: RowState) -> RowLook {
    match state {
        RowState::Normal => RowLook {
            bg: None,
            text: c.text,
            icon: c.text,
            hint: c.muted,
        },
        RowState::Active => RowLook {
            bg: Some(c.accent),
            text: white(),
            icon: white(),
            hint: white().opacity(0.75),
        },
        RowState::Disabled => {
            let dim = c.muted.opacity(0.6);
            RowLook {
                bg: None,
                text: dim,
                icon: dim,
                hint: dim,
            }
        }
    }
}

/// Panel del menú: fondo, borde, sombra y margen; los clics dentro no cierran el menú.
pub fn panel(id: impl Into<ElementId>, c: &UiColors) -> Stateful<Div> {
    v_flex()
        .id(id)
        .p(px(pad()))
        .bg(c.popover)
        .border_1()
        .border_color(c.border)
        .rounded(px(RADIUS))
        .shadow(crate::motion::popover_shadow(c.light))
        .occlude()
        .text_size(px(TEXT))
        .text_color(c.text)
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .on_mouse_down(MouseButton::Right, |_, _, cx| cx.stop_propagation())
}

/// Raya entre grupos de opciones.
pub fn separator(c: &UiColors) -> Div {
    div().h(px(1.)).my(px((SEP_H - 1.) / 2.)).mx(px(6.)).bg(c.border)
}

/// Encabezado del menú: de qué es (el comando, el enlace, el modelo), en gris y con elipsis. Quien
/// lo usa le pone el texto (o varias partes, con `.flex()`).
pub fn header(c: &UiColors) -> Div {
    div()
        .px(px(9.))
        .pt(px(3.))
        .pb(px(4.))
        .text_size(px(11.5))
        .text_color(c.muted)
        .whitespace_nowrap()
        .overflow_hidden()
        .text_ellipsis()
}

/// Título de una sección, en mayúsculas chicas.
pub fn section(c: &UiColors, text: &str) -> Div {
    div()
        .px(px(9.))
        .pt(px(4.))
        .pb(px(3.))
        .text_size(px(10.5))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(c.muted)
        .whitespace_nowrap()
        .child(text.to_uppercase())
}

/// Una opción: ícono de 14 px, texto, atajo a la derecha y ▸ si abre un submenú. Quien la usa le
/// pone el clic (y lo que haga falta, como un tooltip).
pub struct Row {
    id: ElementId,
    label: SharedString,
    icon: Option<IconName>,
    hint: Option<SharedString>,
    submenu: bool,
    state: RowState,
    /// Se resalta al pasar el mouse por su cuenta (sin [`Self::tracked`]).
    css_hover: bool,
}

impl Row {
    pub fn new(id: impl Into<ElementId>, label: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            icon: None,
            hint: None,
            submenu: false,
            state: RowState::Normal,
            css_hover: true,
        }
    }

    pub fn icon(mut self, icon: IconName) -> Self {
        self.icon = Some(icon);
        self
    }

    /// Atajo de teclado (o dato) en gris a la derecha.
    pub fn hint(mut self, hint: impl Into<SharedString>) -> Self {
        self.hint = Some(hint.into());
        self
    }

    /// Abre un submenú: lleva ▸ al final.
    pub fn submenu(mut self, submenu: bool) -> Self {
        self.submenu = submenu;
        self
    }

    /// Resaltada aunque el mouse no esté encima (elegida con el teclado o con su submenú abierto).
    pub fn selected(mut self, selected: bool) -> Self {
        if selected && self.state == RowState::Normal {
            self.state = RowState::Active;
        }
        self
    }

    /// Fila de un menú que se maneja con el teclado (`crate::menu_nav`): se resalta solo si está
    /// `selected`, así el mouse y el teclado no marcan dos filas a la vez. Quien la usa le pone un
    /// `on_hover` que la elige.
    pub fn tracked(mut self, selected: bool) -> Self {
        self.css_hover = false;
        self.selected(selected)
    }

    /// Opción que no aplica: en gris y sin resaltar al pasar el mouse.
    pub fn enabled(mut self, enabled: bool) -> Self {
        if !enabled {
            self.state = RowState::Disabled;
        }
        self
    }

    pub fn render(self, c: &UiColors) -> Stateful<Div> {
        let look = row_look(c, self.state);
        let active = row_look(c, RowState::Active);
        let enabled = self.state != RowState::Disabled;
        let css_hover = enabled && self.css_hover;
        let accent = c.accent;
        // Ícono, atajo y ▸ toman su color de la fila: blancos cuando se resalta.
        let tinted = move |el: Div, color: Hsla, lit: Hsla| {
            el.flex_shrink_0()
                .text_color(color)
                .when(css_hover, |d| d.group_hover(ROW_GROUP, move |s| s.text_color(lit)))
        };
        h_flex()
            .id(self.id)
            .group(ROW_GROUP)
            .h(px(row_h()))
            .flex_shrink_0()
            .px(px(9.))
            .gap(px(9.))
            .items_center()
            .rounded(px(ROW_RADIUS))
            .text_color(look.text)
            .when_some(look.bg, Styled::bg)
            .when(enabled, Styled::cursor_pointer)
            .when(css_hover, |this| {
                this.hover(move |s| s.bg(accent).text_color(active.text))
            })
            .when_some(self.icon, |this, icon| {
                this.child(tinted(div(), look.icon, active.icon).child(Icon::new(icon).size(px(14.))))
            })
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .whitespace_nowrap()
                    .overflow_hidden()
                    .text_ellipsis()
                    .child(self.label),
            )
            .when_some(self.hint.filter(|h| !h.is_empty()), |this, hint| {
                this.child(
                    tinted(div(), look.hint, active.hint)
                        .pl(px(12.))
                        .text_size(px(11.5))
                        .child(hint),
                )
            })
            .when(self.submenu, |this| {
                this.child(tinted(div(), look.hint, active.hint).child(Icon::new(IconName::ChevronRight).size(px(12.))))
            })
    }
}

#[cfg(test)]
mod tests {
    use gpui_kit::white;
    use kuntur_config::{ThemeId, builtin};

    use super::{Row, RowState, row_look};
    use crate::theme_bridge::UiColors;

    #[test]
    fn la_fila_activa_va_en_el_acento_con_texto_blanco() {
        for id in [ThemeId::Grafito, ThemeId::Claro] {
            let c = UiColors::from_theme(&builtin(id));
            let look = row_look(&c, RowState::Active);
            assert_eq!(look.bg, Some(c.accent));
            assert_eq!(look.text, white());
            assert_eq!(look.icon, white(), "el ícono también se pone blanco");
        }
    }

    #[test]
    fn la_fila_elegida_se_resalta_salvo_si_no_aplica() {
        assert_eq!(Row::new("a", "A").state, RowState::Normal);
        assert_eq!(Row::new("a", "A").selected(true).state, RowState::Active);
        assert_eq!(Row::new("a", "A").selected(false).state, RowState::Normal);
        assert_eq!(
            Row::new("a", "A").selected(true).enabled(false).state,
            RowState::Disabled
        );
        assert_eq!(
            Row::new("a", "A").enabled(false).selected(true).state,
            RowState::Disabled
        );
    }

    #[test]
    fn la_fila_del_teclado_se_resalta_solo_si_esta_elegida() {
        let row = Row::new("a", "A").tracked(true);
        assert_eq!(row.state, RowState::Active);
        assert!(!row.css_hover, "el mouse la elige por on_hover, no por estilo");
        assert_eq!(Row::new("a", "A").tracked(false).state, RowState::Normal);
        assert!(Row::new("a", "A").css_hover);
    }

    #[test]
    fn la_fila_normal_no_tiene_fondo() {
        let c = UiColors::from_theme(&builtin(ThemeId::Grafito));
        let look = row_look(&c, RowState::Normal);
        assert_eq!(look.bg, None);
        assert_eq!(look.text, c.text);
        assert_eq!(look.hint, c.muted, "el atajo, en gris");
    }

    #[test]
    fn la_fila_que_no_aplica_queda_en_gris() {
        let c = UiColors::from_theme(&builtin(ThemeId::Grafito));
        let look = row_look(&c, RowState::Disabled);
        assert_eq!(look.bg, None);
        assert!(look.text.a < c.muted.a, "más tenue que el gris normal");
        assert_eq!(look.icon, look.text);
    }
}

//! Puente entre los temas de `kuntur-config` y los colores de GPUI / la paleta de la terminal.

use gpui_kit::component::{Theme as KitTheme, ThemeMode};
// Importes explícitos: el glob de gpui_kit trae su propia macro `test` y rompe `#[test]`.
use gpui_kit::{App, Background, Hsla, Rgba, linear_color_stop, linear_gradient, solid_background};
use kuntur_config::{Rgba8, SyntaxPalette, Theme, WindowEffect};
use kuntur_preview::TokenKind;
use kuntur_term::{Palette, Rgb8};

/// Color del tema → color de GPUI, respetando el alfa.
pub fn to_hsla(c: Rgba8) -> Hsla {
    Rgba {
        r: f32::from(c.r) / 255.0,
        g: f32::from(c.g) / 255.0,
        b: f32::from(c.b) / 255.0,
        a: f32::from(c.a) / 255.0,
    }
    .into()
}

fn opaque(c: Rgba8) -> Rgb8 {
    Rgb8 { r: c.r, g: c.g, b: c.b }
}

/// Mezcla `top` (con su alfa) sobre un fondo opaco.
fn over(top: Rgba8, bottom: Rgb8) -> Rgb8 {
    let a = u32::from(top.a);
    let mix = |t: u8, b: u8| {
        u8::try_from((u32::from(t) * a + u32::from(b) * (255 - a) + 127) / 255)
            .expect("el promedio de dos bytes es un byte")
    };
    Rgb8 {
        r: mix(top.r, bottom.r),
        g: mix(top.g, bottom.g),
        b: mix(top.b, bottom.b),
    }
}

/// Opacidad de la barra de título y los paneles opacos con Mica: dejan ver el fondo como en
/// Windows Terminal (la terminal y los menús no cambian).
const CHROME_ALPHA: f32 = 0.35;

/// Capa de la ventana (barra de título, panel) con Mica detrás (`backdrop`): si era opaca se vuelve
/// translúcida; si ya tenía alfa queda igual.
fn chrome_layer(c: Rgba8, backdrop: bool) -> Rgba8 {
    if backdrop && c.a == u8::MAX {
        with_alpha(c, CHROME_ALPHA)
    } else {
        c
    }
}

fn with_alpha(c: Rgba8, a: f32) -> Rgba8 {
    Rgba8 {
        a: crate::num::round_u8(a.clamp(0.0, 1.0) * 255.0),
        ..c
    }
}

/// Paleta de la terminal: 16 ANSI del tema, texto = `ui.text`, fondo = `ui.terminal_bg` ya mezclado
/// sobre el primer color del degradado, cursor = acento y selección = acento al 30 % sobre el fondo.
pub fn palette_from(t: &Theme) -> Palette {
    let base =
        t.ui.window_gradient
            .first()
            .map_or_else(|| opaque(t.ui.surface), |&c| opaque(c));
    let bg = over(t.ui.terminal_bg, base);
    let ansi = t.ansi.colors.map(opaque);
    let selection = over(with_alpha(t.ui.accent, 0.30), bg);
    Palette::new(ansi, opaque(t.ui.text), bg, opaque(t.ui.accent), selection)
}

/// Colores de sintaxis del tema ya convertidos (código en la vista previa y el vistazo rápido).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SyntaxColors {
    pub keyword: Hsla,
    pub function: Hsla,
    pub string: Hsla,
    pub comment: Hsla,
    pub number: Hsla,
    pub type_: Hsla,
    pub variable: Hsla,
    pub operator: Hsla,
}

impl SyntaxColors {
    pub fn from_palette(p: &SyntaxPalette) -> Self {
        Self {
            keyword: to_hsla(p.keyword),
            function: to_hsla(p.function),
            string: to_hsla(p.string),
            comment: to_hsla(p.comment),
            number: to_hsla(p.number),
            type_: to_hsla(p.type_),
            variable: to_hsla(p.variable),
            operator: to_hsla(p.operator),
        }
    }

    pub fn color(&self, kind: TokenKind) -> Hsla {
        match kind {
            TokenKind::Keyword => self.keyword,
            TokenKind::Function => self.function,
            TokenKind::String => self.string,
            TokenKind::Comment => self.comment,
            TokenKind::Number => self.number,
            TokenKind::Type => self.type_,
            TokenKind::Variable => self.variable,
            TokenKind::Operator => self.operator,
        }
    }
}

/// Colores de la interfaz ya convertidos (se recalculan al cambiar de tema).
#[derive(Clone)]
pub struct UiColors {
    pub window: Background,
    pub titlebar: Hsla,
    pub surface: Hsla,
    pub surface_2: Hsla,
    pub border: Hsla,
    pub popover: Hsla,
    pub text: Hsla,
    pub muted: Hsla,
    pub accent: Hsla,
    /// Estados: listo / esperando / error (también: sube / baja en las tarjetas de uso).
    pub ok: Hsla,
    pub warn: Hsla,
    pub error: Hsla,
    /// Fondo al pasar el mouse (texto al 7 %): funciona igual en temas claros y oscuros.
    pub hover: Hsla,
    /// Fondo del área de terminal (con alfa: deja ver el degradado de la ventana).
    pub terminal: Hsla,
    /// Colores del código (sección `[syntax]` del tema).
    pub syntax: SyntaxColors,
    /// Tema claro (sombras más suaves; ver `motion::popover_shadow`).
    pub light: bool,
}

impl UiColors {
    pub fn from_theme(t: &Theme) -> Self {
        Self::from_theme_with(t, 1.0)
    }

    /// Con el degradado de la ventana a `alpha` (Mica detrás; ver `window_effect`).
    pub fn from_theme_with(t: &Theme, alpha: f32) -> Self {
        let ui = &t.ui;
        let backdrop = alpha < 1.0;
        let stop = |c: Rgba8| to_hsla(with_alpha(c, alpha));
        let window = match ui.window_gradient.as_slice() {
            [first, .., last] => linear_gradient(
                140.0,
                linear_color_stop(stop(*first), 0.0),
                linear_color_stop(stop(*last), 1.0),
            ),
            [only] => solid_background(stop(*only)),
            [] => solid_background(stop(ui.surface)),
        };
        Self {
            window,
            titlebar: to_hsla(chrome_layer(ui.titlebar, backdrop)),
            surface: to_hsla(chrome_layer(ui.surface, backdrop)),
            surface_2: to_hsla(ui.surface_2),
            border: to_hsla(ui.border),
            popover: to_hsla(ui.popover),
            text: to_hsla(ui.text),
            muted: to_hsla(ui.muted),
            accent: to_hsla(ui.accent),
            ok: to_hsla(ui.ok),
            warn: to_hsla(ui.warn),
            error: to_hsla(ui.error),
            hover: to_hsla(with_alpha(ui.text, 0.07)),
            terminal: to_hsla(ui.terminal_bg),
            syntax: SyntaxColors::from_palette(&t.syntax_palette()),
            light: t.is_light(),
        }
    }
}

/// Ajusta el tema de gpui-kit (modo claro/oscuro y colores base) para que sus componentes
/// —botones de ventana, tarjetas flotantes— combinen con el tema de Kuntur.
pub fn apply_to_kit(t: &Theme, cx: &mut App) {
    let mode = if t.is_light() {
        ThemeMode::Light
    } else {
        ThemeMode::Dark
    };
    KitTheme::change(mode, None, cx);
    let c = UiColors::from_theme(t);
    let ui = &t.ui;
    KitTheme::update(cx, |k| {
        // Botones de ventana: grises en reposo; toman el color del texto al pasar el mouse.
        k.foreground = c.muted;
        k.muted_foreground = c.muted;
        k.secondary_foreground = c.text;
        k.secondary_hover = to_hsla(with_alpha(ui.text, 0.10));
        k.secondary_active = to_hsla(with_alpha(ui.text, 0.16));
        k.title_bar = c.titlebar;
        k.title_bar_border = c.border;
        k.border = c.border;
        k.popover = c.popover;
        k.popover_foreground = c.text;
        k.accent = c.hover;
        k.accent_foreground = c.text;
    });
}

/// Mínimo WCAG 2 AA para texto grande y componentes de la interfaz (texto tenue, estados, acento).
pub const MIN_CONTRAST_UI: f32 = 3.0;

/// Lo que Mica deja ver detrás del degradado (`0xRRGGBB`): se tiñe con el modo del marco, de gris
/// muy oscuro a gris medio según el escritorio, o de blanco a gris claro. Son los extremos de cada
/// rango (las pruebas de contraste y el ajuste del acento de Windows los usan).
pub fn mica_backdrops(light: bool) -> [u32; 3] {
    if light {
        [0xff_ff_ff, 0xf3_f3_f3, 0xc8_c8_c8]
    } else {
        [0x10_10_10, 0x20_20_20, 0x4a_4a_4a]
    }
}

/// Fondos sobre los que se dibuja texto: el degradado y cada capa de la interfaz mezclada sobre
/// cada color del degradado (`surface_2` también sobre `surface`). Con `detras` (Mica o
/// acrílico), el degradado es translúcido sobre ese color.
pub fn text_backgrounds(t: &Theme, detras: Option<(Rgb8, f32)>) -> Vec<(String, Rgb8)> {
    let ui = &t.ui;
    let mut out = Vec::new();
    for (i, &stop) in ui.window_gradient.iter().enumerate() {
        let base = match detras {
            Some((color, alfa)) => over(with_alpha(stop, alfa), color),
            None => opaque(stop),
        };
        out.push((format!("degradado[{i}]"), base));
        let mica = detras.is_some();
        let capas: [(&str, Rgba8); 5] = [
            ("titlebar", chrome_layer(ui.titlebar, mica)),
            ("surface", chrome_layer(ui.surface, mica)),
            ("surface_2", ui.surface_2),
            ("popover", ui.popover),
            ("terminal_bg", ui.terminal_bg),
        ];
        for (nombre, capa) in capas {
            out.push((format!("{nombre} sobre degradado[{i}]"), over(capa, base)));
        }
        out.push((
            format!("surface_2 sobre surface sobre degradado[{i}]"),
            over(ui.surface_2, over(chrome_layer(ui.surface, mica), base)),
        ));
    }
    out
}

/// Todos los fondos del tema, sin efecto y con Mica sobre cada extremo de [`mica_backdrops`].
fn all_backgrounds(t: &Theme) -> Vec<Rgb8> {
    let alpha = crate::window_effect::window_alpha(WindowEffect::Mica);
    let mut out: Vec<Rgb8> = text_backgrounds(t, None).into_iter().map(|(_, c)| c).collect();
    for color in mica_backdrops(t.is_light()) {
        out.extend(
            text_backgrounds(t, Some((Rgb8::hex(color), alpha)))
                .into_iter()
                .map(|(_, c)| c),
        );
    }
    out
}

/// Acerca `accent` a blanco (tema oscuro) o a negro (tema claro) lo justo para que tenga contraste
/// `min` con todos los `backgrounds`. `None` si ni el extremo llega (no pasa con los temas de
/// Kuntur).
pub fn fit_accent(accent: Rgb8, backgrounds: &[Rgb8], light: bool, min: f32) -> Option<Rgb8> {
    const STEPS: u16 = 40;
    let target: u8 = if light { 0 } else { u8::MAX };
    let mix = |c: u8, step: u16| {
        let (c, t) = (u16::from(c), u16::from(target));
        // Promedio ponderado de dos bytes con pesos que suman `STEPS`: siempre es un byte.
        u8::try_from((c * (STEPS - step) + t * step + STEPS / 2) / STEPS).unwrap_or(target)
    };
    (0..=STEPS)
        .map(|step| Rgb8 {
            r: mix(accent.r, step),
            g: mix(accent.g, step),
            b: mix(accent.b, step),
        })
        .find(|c| backgrounds.iter().all(|&bg| c.contrast(bg) >= min))
}

/// El tema con el color de acento de Windows (ajustado al contraste de sus fondos, con y sin Mica).
/// Si no se puede ajustar, queda el acento del tema.
pub fn with_accent(t: &Theme, accent: Rgb8) -> Theme {
    let mut out = t.clone();
    if let Some(c) = fit_accent(accent, &all_backgrounds(t), t.is_light(), MIN_CONTRAST_UI) {
        out.ui.accent = Rgba8 {
            r: c.r,
            g: c.g,
            b: c.b,
            a: u8::MAX,
        };
    }
    out
}

/// Contraste WCAG de los temas (F11, accesibilidad): cada color de texto contra cada fondo real
/// de la interfaz (las capas con alfa se mezclan sobre cada color del degradado de la ventana).
#[cfg(test)]
mod contraste {
    use super::{MIN_CONTRAST_UI as TENUE, mica_backdrops, opaque, text_backgrounds as fondos, with_accent};
    use kuntur_config::{Rgba8, Theme, ThemeId, WindowEffect, builtin};
    use kuntur_term::Rgb8;

    /// Mínimo WCAG 2 AA para texto normal.
    const TEXTO: f32 = 4.5;

    /// Pares (color, fondo) por debajo del mínimo, con su contraste.
    fn fallas(id: ThemeId, detras: Option<(Rgb8, f32)>) -> Vec<String> {
        fallas_de(&builtin(id), id.key(), detras)
    }

    fn fallas_de(t: &Theme, key: &str, detras: Option<(Rgb8, f32)>) -> Vec<String> {
        let ui = &t.ui;
        let colores: [(&str, Rgba8, f32); 6] = [
            ("text", ui.text, TEXTO),
            ("muted", ui.muted, TENUE),
            ("accent", ui.accent, TENUE),
            ("ok", ui.ok, TENUE),
            ("warn", ui.warn, TENUE),
            ("error", ui.error, TENUE),
        ];
        let mut out = Vec::new();
        for (fondo, bg) in fondos(t, detras) {
            for (nombre, color, min) in colores {
                let ratio = opaque(color).contrast(bg);
                if ratio < min {
                    out.push(format!("{key}: {nombre} sobre {fondo} = {ratio:.2} (< {min})"));
                }
            }
        }
        out
    }

    #[test]
    fn los_tres_temas_cumplen_el_contraste_wcag() {
        let todas: Vec<String> = ThemeId::ALL.into_iter().flat_map(|id| fallas(id, None)).collect();
        assert!(todas.is_empty(), "contraste insuficiente:\n{}", todas.join("\n"));
    }

    /// Con Mica el degradado deja ver lo que hay detrás. Mica (y Mica Alt) se tiñe con el modo del
    /// marco (oscuro en Blue/Dark, claro en White): de gris muy oscuro a gris medio según el
    /// escritorio, o de blanco a gris claro. Se prueban los extremos de cada rango.
    #[test]
    fn los_tres_temas_cumplen_el_contraste_con_mica() {
        let mut todas = Vec::new();
        for id in ThemeId::ALL {
            let detras = mica_backdrops(builtin(id).is_light());
            for effect in [WindowEffect::Mica, WindowEffect::MicaAlt] {
                let alfa = crate::window_effect::window_alpha(effect);
                for color in detras {
                    let fallas = fallas(id, Some((Rgb8::hex(color), alfa)));
                    todas.extend(
                        fallas
                            .into_iter()
                            .map(|f| format!("{effect:?} sobre #{color:06x}: {f}")),
                    );
                }
            }
        }
        assert!(todas.is_empty(), "contraste insuficiente:\n{}", todas.join("\n"));
    }

    /// Acentos de Windows sintéticos: el azul por defecto, uno muy oscuro, uno muy claro, el
    /// amarillo (el peor en temas claros), grises y los extremos.
    const ACENTOS: [u32; 9] = [
        0x00_78_d4, 0x00_33_66, 0xff_b9_00, 0xff_ff_ff, 0x00_00_00, 0x8e_8e_93, 0x10_7c_10, 0xe8_11_23, 0xc3_00_9a,
    ];

    /// Con el acento de Windows (ajustado), todos los temas siguen cumpliendo el contraste, con y
    /// sin Mica.
    #[test]
    fn el_acento_de_windows_ajustado_cumple_el_contraste() {
        let mut todas = Vec::new();
        for id in ThemeId::ALL {
            for acento in ACENTOS {
                let t = with_accent(&builtin(id), Rgb8::hex(acento));
                let key = format!("{} con acento #{acento:06x}", id.key());
                todas.extend(fallas_de(&t, &key, None));
                for effect in [WindowEffect::Mica, WindowEffect::MicaAlt] {
                    let alfa = crate::window_effect::window_alpha(effect);
                    for color in mica_backdrops(t.is_light()) {
                        todas.extend(fallas_de(&t, &key, Some((Rgb8::hex(color), alfa))));
                    }
                }
            }
        }
        assert!(
            todas.is_empty(),
            "contraste insuficiente:
{}",
            todas.join(
                "
"
            )
        );
    }

    /// Un acento que ya se lee no se toca; uno que no, se aclara (tema oscuro) o se oscurece (claro)
    /// sin cambiar de tono más de lo necesario.
    #[test]
    fn el_acento_solo_se_ajusta_si_hace_falta() {
        let opaco = |t: &Theme| opaque(t.ui.accent);
        // Azul de Windows en Grafito (oscuro): muy oscuro, se aclara.
        let azul = Rgb8::hex(0x00_78_d4);
        let grafito = with_accent(&builtin(ThemeId::Grafito), azul);
        let a = opaco(&grafito);
        assert!(a.r >= azul.r && a.g > azul.g && a.b > azul.b, "{a:?}");
        assert!(a.b > a.r, "sigue siendo azul: {a:?}");
        // Un celeste claro ya se lee en Grafito: queda igual.
        let celeste = Rgb8::hex(0x60_cd_ff);
        assert_eq!(opaco(&with_accent(&builtin(ThemeId::Grafito), celeste)), celeste);
        // Amarillo en Claro: se oscurece.
        let amarillo = Rgb8::hex(0xff_b9_00);
        let a = opaco(&with_accent(&builtin(ThemeId::Claro), amarillo));
        assert!(a.r < amarillo.r && a.g < amarillo.g, "{a:?}");
        assert!(a.r > a.b, "sigue siendo amarillo: {a:?}");
        // Solo cambia el acento.
        let base = builtin(ThemeId::Grafito);
        assert_eq!(grafito.ui.text, base.ui.text);
        assert_eq!(grafito.ui.terminal_bg, base.ui.terminal_bg);
        assert_eq!(grafito.ansi.colors, base.ansi.colors);
    }

    #[test]
    fn la_prueba_detecta_un_tema_sin_contraste() {
        // Gris claro sobre blanco: 1,5:1.
        let gris = Rgb8::hex(0x00cc_cccc);
        assert!(gris.contrast(Rgb8::hex(0x00ff_ffff)) < TENUE);
    }
}

#[cfg(test)]
#[expect(clippy::unreadable_literal, reason = "colores 0xRRGGBB")]
mod tests {
    use super::*;
    use kuntur_config::{ThemeId, builtin};

    #[test]
    fn to_hsla_conserva_el_alfa() {
        let c = to_hsla(Rgba8::parse("#ffffff80").unwrap());
        assert!((c.a - 0.5).abs() < 0.01, "alfa = {}", c.a);
        assert!((c.l - 1.0).abs() < 0.01);
    }

    #[test]
    fn colores_de_sintaxis_del_tema() {
        let c = UiColors::from_theme(&builtin(ThemeId::Grafito));
        assert_eq!(
            c.syntax.color(TokenKind::Keyword),
            to_hsla(Rgba8::parse("#ff7ab2").unwrap())
        );
        assert_eq!(
            c.syntax.color(TokenKind::Comment),
            to_hsla(Rgba8::parse("#7f8c98").unwrap())
        );
        assert_ne!(c.syntax.color(TokenKind::String), c.syntax.color(TokenKind::Number));
    }

    #[test]
    fn paleta_del_tema_dark() {
        let p = palette_from(&builtin(ThemeId::Dark));
        assert_eq!(p.fg, Rgb8::hex(0xd5dcea));
        // terminal_bg es opaco en Dark: no se mezcla.
        assert_eq!(p.bg, Rgb8::hex(0x0b1019));
        assert_eq!(p.cursor, Rgb8::hex(0x7aa2f7));
    }

    #[test]
    fn el_fondo_con_alfa_se_mezcla_sobre_el_degradado() {
        let p = palette_from(&builtin(ThemeId::Blue));
        // #040b2c al 80 % sobre #1a379a (la tarjeta de la terminal, más oscura que el marco)
        assert_eq!(
            p.bg,
            Rgb8 {
                r: 0x08,
                g: 0x14,
                b: 0x42
            }
        );
        // La selección queda entre el fondo y el acento.
        assert!(p.selection_bg.g > p.bg.g && p.selection_bg.g < 0xd3);
    }
}

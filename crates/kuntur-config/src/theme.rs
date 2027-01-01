use serde::Deserialize;

/// Color con alfa. Acepta "#rrggbb" o "#rrggbbaa".
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(try_from = "String")]
pub struct Rgba8 {
    pub r: u8,
    pub g: u8,
    pub b: u8,
    pub a: u8,
}

impl Rgba8 {
    pub fn parse(s: &str) -> Result<Self, String> {
        let hex = s.strip_prefix('#').ok_or_else(|| format!("color sin '#': {s}"))?;
        // Solo ASCII: así el corte por bytes de abajo nunca cae dentro de un carácter multibyte.
        if !hex.is_ascii() {
            return Err(format!("color inválido: {s}"));
        }
        let byte = |i: usize| u8::from_str_radix(&hex[i..i + 2], 16).map_err(|_| format!("color inválido: {s}"));
        match hex.len() {
            6 => Ok(Self {
                r: byte(0)?,
                g: byte(2)?,
                b: byte(4)?,
                a: 0xff,
            }),
            8 => Ok(Self {
                r: byte(0)?,
                g: byte(2)?,
                b: byte(4)?,
                a: byte(6)?,
            }),
            _ => Err(format!("color inválido: {s}")),
        }
    }
}

impl TryFrom<String> for Rgba8 {
    type Error = String;
    fn try_from(s: String) -> Result<Self, String> {
        Self::parse(&s)
    }
}

#[derive(Clone, Debug, Deserialize)]
pub struct Fonts {
    pub ui: String,
    pub mono: String,
    pub size: f32,
}

#[derive(Clone, Debug, Deserialize)]
pub struct Ui {
    pub window_gradient: Vec<Rgba8>,
    /// Resplandor que nace en la esquina inferior izquierda de la ventana (opcional).
    #[serde(default)]
    pub glow: Option<Rgba8>,
    pub titlebar: Rgba8,
    pub surface: Rgba8,
    pub surface_2: Rgba8,
    pub border: Rgba8,
    pub popover: Rgba8,
    pub text: Rgba8,
    pub muted: Rgba8,
    pub accent: Rgba8,
    pub accent_2: Rgba8,
    pub ok: Rgba8,
    pub warn: Rgba8,
    pub error: Rgba8,
    pub terminal_bg: Rgba8,
}

#[derive(Clone, Debug, Deserialize)]
pub struct Ansi {
    pub colors: [Rgba8; 16],
}

/// Sección `[syntax]` del tema: colores del código en la vista previa y el vistazo rápido. Es
/// opcional (y cada color también): lo que falte sale de los colores ANSI y de la interfaz
/// (`Theme::syntax_palette`).
#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct Syntax {
    pub keyword: Option<Rgba8>,
    pub function: Option<Rgba8>,
    pub string: Option<Rgba8>,
    pub comment: Option<Rgba8>,
    pub number: Option<Rgba8>,
    #[serde(rename = "type")]
    pub type_: Option<Rgba8>,
    pub variable: Option<Rgba8>,
    pub operator: Option<Rgba8>,
}

/// Los colores de sintaxis ya resueltos (con los valores por defecto donde el tema no dice nada).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SyntaxPalette {
    pub keyword: Rgba8,
    pub function: Rgba8,
    pub string: Rgba8,
    pub comment: Rgba8,
    pub number: Rgba8,
    pub type_: Rgba8,
    pub variable: Rgba8,
    pub operator: Rgba8,
}

/// Un tema completo (UI + 16 colores ANSI + fuentes + colores de sintaxis).
#[derive(Clone, Debug, Deserialize)]
pub struct Theme {
    pub name: String,
    pub fonts: Fonts,
    pub ui: Ui,
    pub ansi: Ansi,
    #[serde(default)]
    pub syntax: Syntax,
}

impl Theme {
    pub fn from_toml(text: &str) -> Result<Self, String> {
        toml::from_str(text).map_err(|e| e.to_string())
    }

    /// Colores de sintaxis: los de `[syntax]` y, si faltan, los ANSI del tema (magenta para las
    /// palabras clave, azul para las funciones, verde para las cadenas, amarillo para los números,
    /// cian para los tipos) y los de la interfaz (texto tenue para comentarios y operadores).
    pub fn syntax_palette(&self) -> SyntaxPalette {
        let s = &self.syntax;
        let ansi = &self.ansi.colors;
        SyntaxPalette {
            keyword: s.keyword.unwrap_or(ansi[5]),
            function: s.function.unwrap_or(ansi[4]),
            string: s.string.unwrap_or(ansi[2]),
            comment: s.comment.unwrap_or(self.ui.muted),
            number: s.number.unwrap_or(ansi[3]),
            type_: s.type_.unwrap_or(ansi[6]),
            variable: s.variable.unwrap_or(self.ui.text),
            operator: s.operator.unwrap_or(self.ui.muted),
        }
    }

    /// ¿Es un tema claro? (para elegir el modo claro/oscuro de los componentes de gpui-kit)
    pub fn is_light(&self) -> bool {
        let c = self.ui.text;
        (u32::from(c.r) + u32::from(c.g) + u32::from(c.b)) < 3 * 128
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ThemeId {
    Blue,
    Dark,
    White,
    /// Gris neutro, como macOS.
    Grafito,
    Nordico,
    Calido,
    /// Claro con la tarjeta blanca sobre gris (Aluminio).
    Claro,
    /// Degradados con resplandor: violeta, atardecer, verde y cielo claro.
    Aurora,
    Duna,
    Bosque,
    Bruma,
}

impl ThemeId {
    pub const ALL: [ThemeId; 11] = [
        ThemeId::Grafito,
        ThemeId::Nordico,
        ThemeId::Calido,
        ThemeId::Claro,
        ThemeId::Aurora,
        ThemeId::Duna,
        ThemeId::Bosque,
        ThemeId::Bruma,
        ThemeId::Blue,
        ThemeId::Dark,
        ThemeId::White,
    ];

    pub fn key(self) -> &'static str {
        match self {
            ThemeId::Blue => "blue",
            ThemeId::Dark => "dark",
            ThemeId::White => "white",
            ThemeId::Grafito => "grafito",
            ThemeId::Nordico => "nordico",
            ThemeId::Calido => "calido",
            ThemeId::Claro => "claro",
            ThemeId::Aurora => "aurora",
            ThemeId::Duna => "duna",
            ThemeId::Bosque => "bosque",
            ThemeId::Bruma => "bruma",
        }
    }

    pub fn from_key(key: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|id| id.key() == key)
    }
}

/// Temas incorporados en el binario (no dependen de archivos externos).
pub fn builtin(id: ThemeId) -> Theme {
    let text = match id {
        ThemeId::Blue => include_str!("../../../themes/blue.toml"),
        ThemeId::Dark => include_str!("../../../themes/dark.toml"),
        ThemeId::White => include_str!("../../../themes/white.toml"),
        ThemeId::Grafito => include_str!("../../../themes/grafito.toml"),
        ThemeId::Nordico => include_str!("../../../themes/nordico.toml"),
        ThemeId::Calido => include_str!("../../../themes/calido.toml"),
        ThemeId::Claro => include_str!("../../../themes/claro.toml"),
        ThemeId::Aurora => include_str!("../../../themes/aurora.toml"),
        ThemeId::Duna => include_str!("../../../themes/duna.toml"),
        ThemeId::Bosque => include_str!("../../../themes/bosque.toml"),
        ThemeId::Bruma => include_str!("../../../themes/bruma.toml"),
    };
    Theme::from_toml(text).expect("tema incorporado inválido")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parsea_hex_con_y_sin_alfa() {
        assert_eq!(
            Rgba8::parse("#0b1019").unwrap(),
            Rgba8 {
                r: 0x0b,
                g: 0x10,
                b: 0x19,
                a: 0xff
            }
        );
        assert_eq!(
            Rgba8::parse("#09144299").unwrap(),
            Rgba8 {
                r: 0x09,
                g: 0x14,
                b: 0x42,
                a: 0x99
            }
        );
        assert!(Rgba8::parse("0b1019").is_err());
        assert!(Rgba8::parse("#xyz").is_err());
    }

    #[test]
    fn los_tres_temas_incorporados_cargan() {
        for id in ThemeId::ALL {
            let t = builtin(id);
            assert!(!t.name.is_empty());
            assert!(t.fonts.size > 8.0);
            assert_eq!(t.ansi.colors.len(), 16);
        }
        assert_eq!(builtin(ThemeId::Blue).ui.window_gradient.len(), 3);
        assert_eq!(builtin(ThemeId::Dark).ui.text, Rgba8::parse("#d5dcea").unwrap());
    }

    /// Los cuatro temas del rediseño (estilo macOS): marco más claro que la tarjeta de la terminal
    /// en los oscuros; tarjeta blanca sobre gris en el claro.
    #[test]
    fn temas_del_rediseno() {
        assert_eq!(ThemeId::ALL.len(), 11);
        for (key, light) in [
            ("grafito", false),
            ("nordico", false),
            ("calido", false),
            ("claro", true),
        ] {
            let id = ThemeId::from_key(key).expect(key);
            let t = builtin(id);
            assert_eq!(t.is_light(), light, "{key}");
            let lum = |c: Rgba8| u32::from(c.r) + u32::from(c.g) + u32::from(c.b);
            if light {
                assert!(
                    lum(t.ui.surface) < lum(t.ui.terminal_bg),
                    "{key}: la tarjeta se distingue del marco"
                );
            } else {
                assert!(
                    lum(t.ui.surface) > lum(t.ui.terminal_bg),
                    "{key}: la tarjeta se distingue del marco"
                );
            }
        }
    }

    #[test]
    fn todos_los_temas_traen_su_seccion_de_sintaxis() {
        for id in ThemeId::ALL {
            let s = builtin(id).syntax;
            let all = [
                s.keyword, s.function, s.string, s.comment, s.number, s.type_, s.variable, s.operator,
            ];
            assert!(
                all.iter().all(Option::is_some),
                "{}: falta un color en [syntax]",
                id.key()
            );
        }
        let p = builtin(ThemeId::Grafito).syntax_palette();
        assert_eq!(p.keyword, Rgba8::parse("#ff7ab2").unwrap());
        assert_eq!(p.type_, Rgba8::parse("#5dd8ff").unwrap());
    }

    /// Un tema sin `[syntax]` (o con la sección a medias) usa los colores ANSI y los de la interfaz.
    #[test]
    fn sintaxis_por_defecto_sin_seccion() {
        let text = include_str!("../../../themes/dark.toml");
        let sin = text.split("[syntax]").next().unwrap();
        let t = Theme::from_toml(sin).unwrap();
        let p = t.syntax_palette();
        assert_eq!(p.keyword, t.ansi.colors[5]);
        assert_eq!(p.string, t.ansi.colors[2]);
        assert_eq!(p.comment, t.ui.muted);
        assert_eq!(p.variable, t.ui.text);

        let parcial = format!("{sin}\n[syntax]\nstring = \"#123456\"\n");
        let p = Theme::from_toml(&parcial).unwrap().syntax_palette();
        assert_eq!(p.string, Rgba8::parse("#123456").unwrap());
        assert_eq!(p.number, t.ansi.colors[3]);
    }

    #[test]
    fn id_de_tema_ida_y_vuelta() {
        for id in ThemeId::ALL {
            assert_eq!(ThemeId::from_key(id.key()), Some(id));
        }
        assert_eq!(ThemeId::from_key("rosa"), None);
    }
}

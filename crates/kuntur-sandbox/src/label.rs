//! Etiquetas de integridad en SDDL (lógica pura).
//!
//! - `S:(ML;OICI;NW;;;LW)`: integridad baja, heredable a archivos y subcarpetas (carpetas).
//! - `S:(ML;;NW;;;LW)`: integridad baja, sin herencia (archivos sueltos).
//! - `S:`: sin etiqueta propia (vuelve a la de siempre, media implícita).

/// Etiqueta baja heredable para una carpeta.
pub const SDDL_LOW_DIR: &str = "S:(ML;OICI;NW;;;LW)";
/// Etiqueta baja para un archivo.
pub const SDDL_LOW_FILE: &str = "S:(ML;;NW;;;LW)";
/// SACL vacía: quita la etiqueta propia.
pub const SDDL_NONE: &str = "S:";
/// SID de la integridad baja.
pub const LOW_INTEGRITY_SID: &str = "S-1-16-4096";

/// Etiqueta de integridad propia (no heredada) según la SDDL de la SACL de un objeto.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Label {
    /// Sin etiqueta propia (o heredada de la carpeta de arriba).
    None,
    /// Integridad baja propia; `inherits` = se hereda a lo de adentro (OI y CI).
    Low { inherits: bool },
    /// Otra etiqueta propia (media, alta…).
    Other,
}

/// Lee la etiqueta propia de una SDDL (`S:(ML;OICI;NW;;;LW)`…). Las heredadas (`ID`) no cuentan.
pub fn parse_label(sddl: &str) -> Label {
    let Some(sacl) = sddl.find("S:").map(|i| &sddl[i + 2..]) else {
        return Label::None;
    };
    for ace in sacl.split('(').skip(1).filter_map(|a| a.split(')').next()) {
        let fields: Vec<&str> = ace.split(';').collect();
        if fields.len() < 6 || fields[0] != "ML" {
            continue;
        }
        let flags = fields[1];
        if flags.contains("ID") {
            continue;
        }
        if fields[5] != "LW" {
            return Label::Other;
        }
        return Label::Low {
            inherits: flags.contains("OI") && flags.contains("CI"),
        };
    }
    Label::None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lee_etiquetas() {
        assert_eq!(parse_label(SDDL_LOW_DIR), Label::Low { inherits: true });
        assert_eq!(parse_label(SDDL_LOW_FILE), Label::Low { inherits: false });
        assert_eq!(parse_label("S:"), Label::None);
        assert_eq!(parse_label(""), Label::None);
        assert_eq!(parse_label("S:(ML;OICIID;NW;;;LW)"), Label::None);
        assert_eq!(parse_label("S:(ML;;NW;;;ME)"), Label::Other);
        assert_eq!(parse_label("S:AI(ML;CIOI;NW;;;LW)"), Label::Low { inherits: true });
    }
}

//! Paneles en ventanas bajas (Fase 3): cuánto alto le toca a la lista de un panel flotante (paleta,
//! bandeja de atención, diálogos) y qué muestra la bienvenida, según el alto de la ventana. Con
//! poco alto, primero se achica el aire de arriba y después la lista, que se desplaza por dentro;
//! nada se corta. Lógica pura: las vistas reciben las medidas.

/// Alto de la barra de título (el panel flota debajo).
pub const TITLE_BAR: f32 = 44.0;
/// Margen que queda libre abajo del panel.
pub const BOTTOM_MARGIN: f32 = 12.0;
/// Aire mínimo entre la barra de título y el panel.
pub const MIN_TOP: f32 = 8.0;
/// Lista mínima (si ni eso entra, el panel igual no pasa del borde: se desplaza).
pub const MIN_LIST: f32 = 64.0;

/// Medidas de un panel flotante.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Fit {
    /// Aire entre la barra de título y el panel.
    pub top: f32,
    /// Alto máximo de la lista (después se desplaza).
    pub list_max: f32,
}

/// Medidas de un panel con `chrome` px fijos (campo, encabezado, pie) y una lista que querría
/// `list_pref` px, `top_pref` px debajo de la barra de título, en una ventana de `viewport_h` px.
pub fn fit(viewport_h: f32, top_pref: f32, chrome: f32, list_pref: f32) -> Fit {
    let avail = (viewport_h - TITLE_BAR - BOTTOM_MARGIN).max(0.);
    if top_pref + chrome + list_pref <= avail {
        return Fit {
            top: top_pref,
            list_max: list_pref,
        };
    }
    let top = (avail - chrome - list_pref).clamp(MIN_TOP, top_pref.max(MIN_TOP));
    let list_max = (avail - top - chrome).clamp(MIN_LIST.min(list_pref), list_pref);
    Fit { top, list_max }
}

/// Alto máximo de un diálogo entero (sin lista aparte) `top` px debajo de la barra de título.
pub fn dialog_max(viewport_h: f32, top: f32) -> f32 {
    (viewport_h - TITLE_BAR - top - BOTTOM_MARGIN).max(MIN_LIST)
}

/// Aire de arriba de un diálogo: el de siempre o, en una ventana de menos de 640 px, el mínimo.
pub fn dialog_top(viewport_h: f32, top_pref: f32) -> f32 {
    if viewport_h < 640. {
        top_pref.min(MIN_TOP + 4.)
    } else {
        top_pref
    }
}

/// Qué entra en la bienvenida.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct WelcomeFit {
    /// Carpetas recientes que se muestran como mucho.
    pub max_folders: usize,
    /// Se ve la columna "Atajos útiles".
    pub shortcuts: bool,
}

/// La bienvenida en una terminal de `terminal_h` px de alto: con todo desde 640 px; menos, 5
/// carpetas; menos de 420 px, 3 carpetas y sin "Atajos útiles". (Si aun así no entra, se desplaza.)
pub fn welcome_fit(terminal_h: f32, max_folders: usize) -> WelcomeFit {
    if terminal_h >= 640. {
        WelcomeFit {
            max_folders,
            shortcuts: true,
        }
    } else if terminal_h >= 420. {
        WelcomeFit {
            max_folders: max_folders.min(5),
            shortcuts: true,
        }
    } else {
        WelcomeFit {
            max_folders: max_folders.min(3),
            shortcuts: false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{BOTTOM_MARGIN, Fit, MIN_TOP, TITLE_BAR, dialog_max, dialog_top, fit, welcome_fit};

    #[test]
    fn con_espacio_queda_como_siempre() {
        assert_eq!(
            fit(1000., 48., 92., 420.),
            Fit {
                top: 48.,
                list_max: 420.
            }
        );
    }

    #[test]
    fn en_una_ventana_de_500_px_entra_entera() {
        let f = fit(500., 48., 92., 420.);
        assert!(
            (f.top - MIN_TOP).abs() < f32::EPSILON,
            "primero se va el aire de arriba"
        );
        let total = TITLE_BAR + f.top + 92. + f.list_max + BOTTOM_MARGIN;
        assert!(total <= 500. + 0.01, "el panel no pasa del borde: {total}");
        assert!(f.list_max > 300., "la lista usa lo que queda: {}", f.list_max);
    }

    #[test]
    fn primero_se_achica_el_aire_y_despues_la_lista() {
        // 44 + 48 + 92 + 420 + 12 = 616: con 590 el aire baja a 22 y la lista queda entera.
        let f = fit(590., 48., 92., 420.);
        assert!((f.list_max - 420.).abs() < f32::EPSILON);
        assert!((f.top - 22.).abs() < f32::EPSILON, "{f:?}");
    }

    #[test]
    fn la_lista_nunca_es_negativa() {
        let f = fit(200., 48., 92., 420.);
        assert!(f.list_max >= 64.);
        assert!(dialog_max(100., 8.) >= 64.);
        assert!((dialog_max(500., 8.) - (500. - 44. - 8. - 12.)).abs() < f32::EPSILON);
    }

    #[test]
    fn los_dialogos_suben_en_ventanas_bajas() {
        assert!((dialog_top(1000., 60.) - 60.).abs() < f32::EPSILON);
        assert!((dialog_top(500., 60.) - 12.).abs() < f32::EPSILON);
        assert!((dialog_top(500., 6.) - 6.).abs() < f32::EPSILON, "nunca baja más");
    }

    #[test]
    fn la_bienvenida_se_compacta() {
        assert_eq!(welcome_fit(800., 10).max_folders, 10);
        let baja = welcome_fit(430., 10);
        assert_eq!((baja.max_folders, baja.shortcuts), (5, true));
        let muy_baja = welcome_fit(300., 10);
        assert_eq!((muy_baja.max_folders, muy_baja.shortcuts), (3, false));
        assert_eq!(welcome_fit(500., 2).max_folders, 2, "no inventa carpetas");
    }
}

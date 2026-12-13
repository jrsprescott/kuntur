//! Densidad de la interfaz (Fase 3, pulido): "cómoda" (la de siempre) o "compacta" (filas de 22 px
//! y márgenes menores en la barra lateral y los menús). Como el idioma, es global: la fija
//! `Workspace` al arrancar y al cambiarla en Configuración, así el dibujo solo pregunta la medida.

use std::sync::atomic::{AtomicBool, Ordering};

use kuntur_config::Density;

static COMPACT: AtomicBool = AtomicBool::new(false);

/// Fija la densidad en uso.
pub fn set(density: Density) {
    COMPACT.store(density == Density::Compact, Ordering::Relaxed);
}

fn compact() -> bool {
    COMPACT.load(Ordering::Relaxed)
}

/// Medidas de una densidad.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Metrics {
    /// Fila de la barra lateral (sesiones, carpetas, conexiones).
    pub side_row: f32,
    /// Fila de un menú flotante.
    pub menu_row: f32,
    /// Margen interior de un menú.
    pub menu_pad: f32,
    /// Título de una sección de la barra lateral.
    pub side_head: f32,
}

/// Las medidas de cada densidad.
pub fn metrics_for(density: Density) -> Metrics {
    match density {
        Density::Comfortable => Metrics {
            side_row: 28.,
            menu_row: 30.,
            menu_pad: 5.,
            side_head: 24.,
        },
        Density::Compact => Metrics {
            side_row: 22.,
            menu_row: 22.,
            menu_pad: 3.,
            side_head: 20.,
        },
    }
}

/// Las medidas en uso.
pub fn metrics() -> Metrics {
    metrics_for(if compact() {
        Density::Compact
    } else {
        Density::Comfortable
    })
}

#[cfg(test)]
mod tests {
    use super::metrics_for;
    use kuntur_config::Density;

    #[test]
    fn la_compacta_baja_las_filas_a_22_px() {
        let comoda = metrics_for(Density::Comfortable);
        let compacta = metrics_for(Density::Compact);
        assert!((comoda.side_row - 28.).abs() < f32::EPSILON);
        assert!((compacta.side_row - 22.).abs() < f32::EPSILON);
        assert!((compacta.menu_row - 22.).abs() < f32::EPSILON);
        assert!(compacta.menu_pad < comoda.menu_pad && compacta.side_head < comoda.side_head);
    }
}

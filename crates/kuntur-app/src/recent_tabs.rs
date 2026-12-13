//! Ctrl+Tab por uso reciente (Fase 1, interfaz idea 6 / terminales idea 6): el orden de las
//! sesiones según su última activación y la ventanita que se recorre con Tab mientras se mantiene
//! Ctrl. Lógica pura, sin GPUI: el dibujo y el teclado están en `workspace/ctrl_tab_view.rs`.

/// Sesiones que se recuerdan como mucho (la lista no crece sin límite).
pub const MAX_RECENT: usize = 32;

/// Ids de las sesiones, la usada más recientemente primero.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RecentOrder {
    ids: Vec<u64>,
}

impl RecentOrder {
    /// La sesión `id` pasa a ser la más reciente.
    pub fn touch(&mut self, id: u64) {
        if self.ids.first() == Some(&id) {
            return;
        }
        self.ids.retain(|&x| x != id);
        self.ids.insert(0, id);
        self.ids.truncate(MAX_RECENT);
    }

    /// Olvida una sesión cerrada.
    pub fn remove(&mut self, id: u64) {
        self.ids.retain(|&x| x != id);
    }

    /// Las sesiones abiertas (`open`, en el orden de las pestañas) por uso reciente; las que nunca
    /// se activaron van al final, en el orden de las pestañas.
    pub fn order(&self, open: &[u64]) -> Vec<u64> {
        let mut out: Vec<u64> = self.ids.iter().copied().filter(|id| open.contains(id)).collect();
        for &id in open {
            if !out.contains(&id) {
                out.push(id);
            }
        }
        out
    }

    /// La sesión usada antes de `current` entre las abiertas: a la que se vuelve con un Ctrl+Tab
    /// rápido o al cerrar la pestaña activa.
    pub fn previous(&self, open: &[u64], current: Option<u64>) -> Option<u64> {
        self.order(open).into_iter().find(|&id| Some(id) != current)
    }
}

/// La ventanita de Ctrl+Tab abierta: las sesiones por uso reciente y la elegida.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Switcher {
    /// Ids por uso reciente (la activa primero).
    pub order: Vec<u64>,
    pub selected: usize,
    /// Se dibuja solo si Ctrl se mantiene un momento: un Ctrl+Tab rápido no la hace parpadear.
    pub visible: bool,
}

impl Switcher {
    /// Ventanita recién abierta con Ctrl+Tab (la anterior usada) o Ctrl+Shift+Tab (la más vieja).
    /// `None` si hay menos de dos sesiones: no hay a dónde ir.
    pub fn open(order: Vec<u64>, backwards: bool) -> Option<Self> {
        if order.len() < 2 {
            return None;
        }
        let selected = if backwards { order.len() - 1 } else { 1 };
        Some(Self {
            order,
            selected,
            visible: false,
        })
    }

    /// Mueve la selección `delta` filas, dando la vuelta por los dos extremos.
    pub fn step(&mut self, delta: isize) {
        let len = self.order.len();
        if len == 0 {
            return;
        }
        let n = isize::try_from(len).unwrap_or(isize::MAX);
        let from = isize::try_from(self.selected.min(len - 1)).unwrap_or(0);
        self.selected = usize::try_from(from.saturating_add(delta).rem_euclid(n)).unwrap_or(0);
    }

    /// La sesión elegida.
    pub fn chosen(&self) -> Option<u64> {
        self.order.get(self.selected).copied()
    }

    /// Quita una sesión que se cerró con la ventanita abierta (la selección se acomoda).
    pub fn forget(&mut self, id: u64) {
        if let Some(i) = self.order.iter().position(|&x| x == id) {
            self.order.remove(i);
            if i < self.selected {
                self.selected -= 1;
            }
            self.selected = self.selected.min(self.order.len().saturating_sub(1));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{MAX_RECENT, RecentOrder, Switcher};

    #[test]
    fn la_ultima_activada_va_primero() {
        let mut r = RecentOrder::default();
        for id in [1, 2, 3, 2] {
            r.touch(id);
        }
        assert_eq!(r.order(&[1, 2, 3]), [2, 3, 1]);
    }

    #[test]
    fn las_nunca_usadas_van_al_final_en_orden_de_pestanas() {
        let mut r = RecentOrder::default();
        r.touch(3);
        assert_eq!(r.order(&[1, 2, 3, 4]), [3, 1, 2, 4]);
        assert_eq!(RecentOrder::default().order(&[5, 6]), [5, 6]);
    }

    #[test]
    fn las_cerradas_no_aparecen() {
        let mut r = RecentOrder::default();
        for id in [1, 2, 3] {
            r.touch(id);
        }
        r.remove(2);
        assert_eq!(r.order(&[1, 3]), [3, 1]);
        // Aunque no se haya quitado, una sesión que ya no está abierta no sale.
        assert_eq!(r.order(&[1]), [1]);
    }

    #[test]
    fn la_lista_esta_acotada() {
        let mut r = RecentOrder::default();
        for id in 0..100 {
            r.touch(id);
        }
        let open: Vec<u64> = (0..100).collect();
        let order = r.order(&open);
        assert_eq!(order.len(), 100, "las abiertas salen todas");
        assert_eq!(order[0], 99);
        assert_eq!(order[MAX_RECENT - 1], 100 - MAX_RECENT as u64);
        // Las que se olvidaron vuelven en el orden de las pestañas.
        assert_eq!(order[MAX_RECENT], 0);
    }

    #[test]
    fn al_cerrar_se_vuelve_a_la_usada_antes() {
        let mut r = RecentOrder::default();
        for id in [1, 4, 2, 3] {
            r.touch(id);
        }
        // Se cierra la 3 (activa): se va a la 2, no a la vecina.
        assert_eq!(r.previous(&[1, 2, 4], Some(3)), Some(2));
        assert_eq!(r.previous(&[1, 2, 3, 4], Some(3)), Some(2));
        assert_eq!(r.previous(&[3], Some(3)), None);
    }

    #[test]
    fn ctrl_tab_rapido_elige_la_anterior() {
        let s = Switcher::open(vec![7, 3, 9], false);
        assert_eq!(s.as_ref().and_then(Switcher::chosen), Some(3));
        let s = Switcher::open(vec![7, 3, 9], true);
        assert_eq!(s.as_ref().and_then(Switcher::chosen), Some(9));
        assert!(
            Switcher::open(vec![7], false).is_none(),
            "con una sola sesión no se abre"
        );
        assert!(!Switcher::open(vec![1, 2], false).is_some_and(|s| s.visible));
    }

    #[test]
    fn tab_y_shift_tab_dan_la_vuelta() {
        let Some(mut s) = Switcher::open(vec![1, 2, 3], false) else {
            panic!("debía abrirse");
        };
        s.step(1);
        assert_eq!(s.chosen(), Some(3));
        s.step(1);
        assert_eq!(s.chosen(), Some(1));
        s.step(-1);
        assert_eq!(s.chosen(), Some(3));
    }

    #[test]
    fn cerrar_una_sesion_con_la_ventanita_abierta() {
        let Some(mut s) = Switcher::open(vec![1, 2, 3, 4], false) else {
            panic!("debía abrirse");
        };
        s.step(2); // elegida: 4
        s.forget(2);
        assert_eq!(s.chosen(), Some(4));
        s.forget(4);
        assert_eq!(s.chosen(), Some(3));
        s.forget(9);
        assert_eq!(s.order, [1, 3]);
    }
}

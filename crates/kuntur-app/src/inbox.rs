//! Bandeja de atención (Fase 2, mejora 14): en qué sección va cada sesión —Te necesita, Trabajando,
//! En revisión, Hecho— según lo que ya se sabe de sus agentes (estado exacto o por actividad,
//! insignias) y lo que el usuario marcó a mano (En revisión, Hecho, No leído, Atendido, Posponer).
//!
//! Regla de VS Code: lo que sigue corriendo sin leer NO cuenta como "te necesita" (va en
//! Trabajando con su punto de no leído). Sin GPUI: el `Workspace` guarda una [`Entry`] por sesión,
//! la refresca en cada lectura del monitor que ya existe (nada de sondeos nuevos) y la dibuja en
//! `workspace/inbox_view.rs`.

/// Estado puesto a mano.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mark {
    Review,
    Done,
}

impl Mark {
    /// Clave en `config.toml` (`bandeja = "revision"`).
    pub fn key(self) -> &'static str {
        match self {
            Mark::Review => "revision",
            Mark::Done => "hecho",
        }
    }

    pub fn from_key(key: &str) -> Option<Mark> {
        match key.trim() {
            "revision" => Some(Mark::Review),
            "hecho" => Some(Mark::Done),
            _ => None,
        }
    }
}

/// Lo que se sabe de la sesión por el monitor (sus agentes) y sus insignias.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Activity {
    /// Un agente pide permiso o espera respuesta (estado exacto, o sin salida reciente).
    pub needs_user: bool,
    /// Un agente está trabajando.
    pub working: bool,
    /// Alertas sin ver (insignia de la pestaña).
    pub badge: u32,
}

/// Secciones de la bandeja, en el orden en que se muestran.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Bucket {
    NeedsYou,
    Working,
    Review,
    Done,
}

impl Bucket {
    pub const ALL: [Bucket; 4] = [Bucket::NeedsYou, Bucket::Working, Bucket::Review, Bucket::Done];
}

/// Lo que el usuario marcó en una sesión.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Entry {
    pub mark: Option<Mark>,
    /// "Marcar como no leído": se limpia al volver a la sesión.
    pub unread: bool,
    /// "Atendido": no cuenta como "te necesita" mientras su actividad siga igual.
    attended: Option<Activity>,
    /// "Posponer": fuera de la bandeja hasta que haya actividad nueva.
    snoozed: Option<Activity>,
}

impl Entry {
    pub fn with_mark(mark: Option<Mark>) -> Self {
        Self {
            mark,
            ..Self::default()
        }
    }

    /// ¿Hay algo que guardar o recordar? (si no, la entrada se puede soltar).
    pub fn is_empty(&self) -> bool {
        *self == Self::default()
    }

    /// ¿Está pospuesta? (la bandeja cuenta cuántas hay).
    pub fn is_snoozed(&self) -> bool {
        self.snoozed.is_some()
    }

    /// Sección de la sesión, o `None` si no va en la bandeja (sin nada que ver, o pospuesta).
    pub fn bucket(&self, now: Activity) -> Option<Bucket> {
        if self.snoozed == Some(now) {
            return None;
        }
        let pending = now.needs_user || ((self.unread || now.badge > 0) && !now.working);
        if pending && self.attended != Some(now) {
            return Some(Bucket::NeedsYou);
        }
        if now.working {
            return Some(Bucket::Working);
        }
        self.mark.map(|m| match m {
            Mark::Review => Bucket::Review,
            Mark::Done => Bucket::Done,
        })
    }

    /// En cada lectura: si la actividad cambió, "Atendido" y "Posponer" dejan de valer.
    pub fn refresh(&mut self, now: Activity) {
        if self.attended.is_some_and(|a| a != now) {
            self.attended = None;
        }
        if self.snoozed.is_some_and(|a| a != now) {
            self.snoozed = None;
        }
    }

    /// "Atendido": ya no está sin leer y deja "Te necesita" hasta que algo cambie. `now` es la
    /// actividad con la insignia ya limpia.
    pub fn attend(&mut self, now: Activity) {
        self.unread = false;
        self.attended = Some(now);
    }

    /// "Posponer (hasta nueva actividad)".
    pub fn snooze(&mut self, now: Activity) {
        self.snoozed = Some(now);
    }

    /// "Marcar como no leído": vuelve a la bandeja aunque se haya atendido o pospuesto.
    pub fn mark_unread(&mut self) {
        self.unread = true;
        self.attended = None;
        self.snoozed = None;
    }

    /// En revisión / Hecho (o quitar la marca); la misma marca otra vez la quita.
    pub fn toggle_mark(&mut self, mark: Mark) {
        self.mark = if self.mark == Some(mark) { None } else { Some(mark) };
        self.snoozed = None;
    }

    /// El usuario volvió a la sesión.
    pub fn seen(&mut self) {
        self.unread = false;
    }
}

/// Agrupa `(sesión, sección)` por sección, en el orden de [`Bucket::ALL`] y, dentro de cada una, en
/// el orden de las pestañas. Las secciones vacías no aparecen.
pub fn group<T: Copy>(items: &[(T, Bucket)]) -> Vec<(Bucket, Vec<T>)> {
    Bucket::ALL
        .into_iter()
        .filter_map(|b| {
            let ids: Vec<T> = items.iter().filter(|(_, x)| *x == b).map(|(id, _)| *id).collect();
            (!ids.is_empty()).then_some((b, ids))
        })
        .collect()
}

/// Lo que hace una tecla con la bandeja abierta.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InboxKey {
    Up,
    Down,
    Go,
    Close,
    Attend,
    Snooze,
    Unread,
    Review,
    Done,
}

/// Teclas de la bandeja (sin modificadores, salvo Shift+Tab): ↑↓, Enter, Esc y una letra por acción.
pub fn key(name: &str, shift: bool) -> Option<InboxKey> {
    Some(match name {
        "up" => InboxKey::Up,
        "tab" if shift => InboxKey::Up,
        "down" | "tab" => InboxKey::Down,
        "enter" => InboxKey::Go,
        "escape" => InboxKey::Close,
        "a" => InboxKey::Attend,
        "p" => InboxKey::Snooze,
        "u" => InboxKey::Unread,
        "r" => InboxKey::Review,
        "h" => InboxKey::Done,
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const WORKING: Activity = Activity {
        needs_user: false,
        working: true,
        badge: 0,
    };
    const WAITING: Activity = Activity {
        needs_user: true,
        working: false,
        badge: 0,
    };
    const IDLE: Activity = Activity {
        needs_user: false,
        working: false,
        badge: 0,
    };

    #[test]
    fn la_que_espera_te_necesita_y_la_que_trabaja_no() {
        let e = Entry::default();
        assert_eq!(e.bucket(WAITING), Some(Bucket::NeedsYou));
        assert_eq!(e.bucket(WORKING), Some(Bucket::Working));
        assert_eq!(e.bucket(IDLE), None);
    }

    #[test]
    fn sin_leer_y_corriendo_no_cuenta_como_te_necesita() {
        let mut e = Entry::default();
        e.mark_unread();
        assert_eq!(e.bucket(WORKING), Some(Bucket::Working));
        assert_eq!(e.bucket(IDLE), Some(Bucket::NeedsYou));
        let con_insignia = Activity { badge: 2, ..WORKING };
        assert_eq!(Entry::default().bucket(con_insignia), Some(Bucket::Working));
        let termino = Activity { badge: 1, ..IDLE };
        assert_eq!(Entry::default().bucket(termino), Some(Bucket::NeedsYou));
    }

    #[test]
    fn marcas_a_mano_cuando_no_hay_nada_mas() {
        let mut e = Entry::with_mark(Some(Mark::Review));
        assert_eq!(e.bucket(IDLE), Some(Bucket::Review));
        // Lo que pide atención gana sobre la marca.
        assert_eq!(e.bucket(WAITING), Some(Bucket::NeedsYou));
        e.toggle_mark(Mark::Done);
        assert_eq!(e.bucket(IDLE), Some(Bucket::Done));
        e.toggle_mark(Mark::Done);
        assert_eq!(e.mark, None);
        assert!(e.is_empty());
    }

    #[test]
    fn atendido_hasta_que_cambia_la_actividad() {
        let mut e = Entry::with_mark(Some(Mark::Review));
        e.attend(WAITING);
        assert_eq!(e.bucket(WAITING), Some(Bucket::Review));
        e.refresh(WAITING);
        assert_eq!(e.bucket(WAITING), Some(Bucket::Review));
        // Trabaja otra vez y vuelve a esperar: te necesita de nuevo.
        e.refresh(WORKING);
        assert_eq!(e.bucket(WORKING), Some(Bucket::Working));
        e.refresh(WAITING);
        assert_eq!(e.bucket(WAITING), Some(Bucket::NeedsYou));
    }

    #[test]
    fn posponer_saca_de_la_bandeja_hasta_nueva_actividad() {
        let mut e = Entry::with_mark(Some(Mark::Done));
        e.snooze(WORKING);
        assert_eq!(e.bucket(WORKING), None);
        e.refresh(WORKING);
        assert_eq!(e.bucket(WORKING), None);
        e.refresh(WAITING);
        assert_eq!(e.bucket(WAITING), Some(Bucket::NeedsYou));
    }

    #[test]
    fn no_leido_deshace_atendido_y_posponer_y_se_limpia_al_verla() {
        let mut e = Entry::default();
        e.snooze(IDLE);
        e.mark_unread();
        assert_eq!(e.bucket(IDLE), Some(Bucket::NeedsYou));
        e.seen();
        assert_eq!(e.bucket(IDLE), None);
    }

    #[test]
    fn claves_de_la_marca_ida_y_vuelta() {
        for m in [Mark::Review, Mark::Done] {
            assert_eq!(Mark::from_key(m.key()), Some(m));
        }
        assert_eq!(Mark::from_key("otra"), None);
    }

    #[test]
    fn agrupa_en_orden_sin_secciones_vacias() {
        let items = [
            (1, Bucket::Done),
            (2, Bucket::NeedsYou),
            (3, Bucket::Done),
            (4, Bucket::Working),
        ];
        assert_eq!(
            group(&items),
            vec![
                (Bucket::NeedsYou, vec![2]),
                (Bucket::Working, vec![4]),
                (Bucket::Done, vec![1, 3]),
            ]
        );
        assert!(group::<u64>(&[]).is_empty());
    }

    #[test]
    fn teclas_de_la_bandeja() {
        assert_eq!(key("enter", false), Some(InboxKey::Go));
        assert_eq!(key("tab", true), Some(InboxKey::Up));
        assert_eq!(key("tab", false), Some(InboxKey::Down));
        assert_eq!(key("a", false), Some(InboxKey::Attend));
        assert_eq!(key("h", false), Some(InboxKey::Done));
        assert_eq!(key("x", false), None);
    }
}

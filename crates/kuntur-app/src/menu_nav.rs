//! Menús con el teclado, como en macOS: lógica pura, con pruebas. Vale para todos los menús de
//! `crate::menu` (comando, shells, pestaña, archivos, enlaces).
//!
//! - ↑/↓ eligen la fila de arriba o de abajo, saltando separadores y opciones en gris, con vuelta.
//! - → abre el submenú de la fila elegida (y elige su primera opción); ← lo cierra.
//! - Enter hace lo de la fila elegida (o abre su submenú).
//! - Esc cierra el submenú y, si no hay, el menú.
//! - Escribir salta a la primera opción que empieza así ("cop" → "Copiar"); la búsqueda se
//!   reinicia tras una pausa. Repetir la misma letra pasa a la siguiente que empieza con ella.
//!
//! El mouse y el teclado comparten la fila elegida: pasar el mouse por una fila la elige.

use std::time::{Duration, Instant};

use gpui_kit::Modifiers;

/// Pausa tras la cual lo escrito empieza una búsqueda nueva.
const TYPE_RESET: Duration = Duration::from_millis(900);

/// Lo que la navegación necesita saber de una fila. Un separador es una fila en gris sin texto.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NavItem {
    pub label: String,
    pub enabled: bool,
    /// Abre un submenú (▸).
    pub submenu: bool,
}

impl NavItem {
    pub fn new(label: impl Into<String>, enabled: bool) -> Self {
        Self {
            label: label.into(),
            enabled,
            submenu: false,
        }
    }

    pub fn separator() -> Self {
        Self::new("", false)
    }

    pub fn with_submenu(mut self, submenu: bool) -> Self {
        self.submenu = submenu;
        self
    }
}

/// Tecla que entiende un menú.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum NavKey {
    Up,
    Down,
    Left,
    Right,
    Enter,
    Escape,
    /// Texto escrito (una letra, sin Ctrl).
    Char(String),
}

impl NavKey {
    /// La tecla de GPUI (`key`, el texto que escribe y si lleva Ctrl/Alt/Win) como tecla de menú;
    /// `None` si el menú no la usa. `AltGr` llega como Ctrl+Alt y escribe: cuenta como texto.
    pub fn from_key(key: &str, key_char: Option<&str>, mods: Modifiers) -> Option<Self> {
        let (ctrl, alt, platform) = (mods.control, mods.alt, mods.platform);
        let plain = !ctrl && !alt && !platform;
        match key {
            "up" if plain => Some(Self::Up),
            "down" if plain => Some(Self::Down),
            "left" if plain => Some(Self::Left),
            "right" if plain => Some(Self::Right),
            "enter" if plain => Some(Self::Enter),
            "escape" if plain => Some(Self::Escape),
            _ if platform || (ctrl && !alt) => None,
            _ => key_char
                .filter(|s| s.chars().next().is_some_and(|c| !c.is_control()))
                .map(|s| Self::Char(s.to_string())),
        }
    }
}

/// Qué tiene que hacer el menú tras una tecla.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NavOutcome {
    /// Cambió la fila elegida o se abrió/cerró el submenú: volver a dibujar.
    Changed,
    /// Hacer lo de la fila `n` del menú.
    Activate(usize),
    /// Hacer lo de la fila `n` del submenú.
    ActivateSub(usize),
    /// Cerrar el menú.
    Close,
}

/// Lo escrito para saltar a una opción, y cuándo se escribió lo último.
#[derive(Clone, Debug, Default)]
struct Typed {
    text: String,
    at: Option<Instant>,
}

/// Estado del teclado de un menú abierto: la fila elegida y el submenú.
#[derive(Clone, Debug, Default)]
pub struct MenuNav {
    selected: Option<usize>,
    /// Submenú de la fila elegida abierto.
    sub_open: bool,
    /// Fila elegida del submenú abierto.
    sub_selected: Option<usize>,
    typed: Typed,
}

impl MenuNav {
    /// Fila elegida del menú (con el teclado o el mouse).
    pub fn selected(&self) -> Option<usize> {
        self.selected
    }

    pub fn is_selected(&self, n: usize) -> bool {
        self.selected == Some(n)
    }

    pub fn sub_open(&self) -> bool {
        self.sub_open
    }

    pub fn is_sub_selected(&self, n: usize) -> bool {
        self.sub_open && self.sub_selected == Some(n)
    }

    fn state(&self) -> (Option<usize>, bool, Option<usize>) {
        (self.selected, self.sub_open, self.sub_selected)
    }

    /// Abre el submenú de la fila elegida, con `selected` elegida en él.
    fn open_sub_at(&mut self, selected: Option<usize>) {
        self.sub_open = true;
        self.sub_selected = selected;
    }

    fn close_sub(&mut self) {
        self.sub_open = false;
        self.sub_selected = None;
    }

    /// El mouse entra en la fila `n` del menú (que abre un submenú si `submenu`): la elige y abre
    /// o cierra el submenú, como en macOS. `true` si cambió algo.
    pub fn enter(&mut self, n: usize, submenu: bool) -> bool {
        let before = self.state();
        self.selected = Some(n);
        if !submenu {
            self.close_sub();
        } else if !self.sub_open {
            self.open_sub_at(None);
        }
        before != self.state()
    }

    /// El mouse sale de la fila `n` del menú: si era la elegida queda sin elegir, salvo si su
    /// submenú está abierto (el mouse va hacia él).
    pub fn leave(&mut self, n: usize) -> bool {
        if self.selected == Some(n) && !self.sub_open {
            self.selected = None;
            return true;
        }
        false
    }

    /// El mouse entra (`inside`) o sale de la fila `n` del submenú.
    pub fn hover_sub(&mut self, n: usize, inside: bool) -> bool {
        if !self.sub_open {
            return false;
        }
        let before = self.sub_selected;
        if inside {
            self.sub_selected = Some(n);
        } else if self.sub_selected == Some(n) {
            self.sub_selected = None;
        }
        before != self.sub_selected
    }

    /// Clic en la fila `n`, que abre un submenú: lo abre (sin elegir nada en él).
    pub fn open_sub(&mut self, n: usize) {
        self.selected = Some(n);
        if !self.sub_open {
            self.open_sub_at(None);
        }
    }

    /// Aplica una tecla. `main` son las filas del menú; `sub`, las del submenú de la fila elegida
    /// (vacío si no tiene).
    pub fn key(&mut self, main: &[NavItem], sub: &[NavItem], key: &NavKey, now: Instant) -> NavOutcome {
        if !matches!(key, NavKey::Char(_)) {
            self.typed = Typed::default();
        }
        if self.sub_open {
            let sel = self.sub_selected;
            return match key {
                NavKey::Up | NavKey::Down => {
                    self.sub_selected = step(sub, sel, *key == NavKey::Down).or(sel);
                    NavOutcome::Changed
                }
                NavKey::Left | NavKey::Escape => {
                    self.close_sub();
                    NavOutcome::Changed
                }
                NavKey::Right => NavOutcome::Changed,
                NavKey::Enter => match sel {
                    Some(n) if sub.get(n).is_some_and(|i| i.enabled) => NavOutcome::ActivateSub(n),
                    _ => NavOutcome::Changed,
                },
                NavKey::Char(c) => {
                    if let Some(n) = self.typed.find(sub, sel, c, now) {
                        self.sub_selected = Some(n);
                    }
                    NavOutcome::Changed
                }
            };
        }
        let current = self.selected.filter(|&n| main.get(n).is_some_and(|i| i.enabled));
        match key {
            NavKey::Up | NavKey::Down => {
                self.selected = step(main, current, *key == NavKey::Down).or(current);
                NavOutcome::Changed
            }
            NavKey::Left => NavOutcome::Changed,
            NavKey::Right => {
                if current.is_some_and(|n| main[n].submenu) {
                    self.open_sub_at(step(sub, None, true));
                }
                NavOutcome::Changed
            }
            NavKey::Enter => match current {
                Some(n) if main[n].submenu => {
                    self.open_sub_at(step(sub, None, true));
                    NavOutcome::Changed
                }
                Some(n) => NavOutcome::Activate(n),
                None => NavOutcome::Changed,
            },
            NavKey::Escape => NavOutcome::Close,
            NavKey::Char(c) => {
                if let Some(n) = self.typed.find(main, current, c, now) {
                    self.selected = Some(n);
                }
                NavOutcome::Changed
            }
        }
    }
}

impl Typed {
    /// Suma `c` a lo escrito (o empieza de nuevo tras una pausa) y busca la opción.
    fn find(&mut self, items: &[NavItem], current: Option<usize>, c: &str, now: Instant) -> Option<usize> {
        let fresh = self.at.is_none_or(|at| now.saturating_duration_since(at) >= TYPE_RESET);
        if fresh {
            self.text.clear();
        }
        self.at = Some(now);
        self.text.push_str(&fold(c));
        type_ahead(items, &self.text, current)
    }
}

/// Fila habilitada siguiente (`down`) o anterior a `from`, con vuelta; sin `from`, la primera (o
/// la última). `None` si no hay ninguna habilitada.
pub fn step(items: &[NavItem], from: Option<usize>, down: bool) -> Option<usize> {
    let n = items.len();
    if n == 0 {
        return None;
    }
    let start = match from {
        Some(i) if i < n => i,
        _ if down => n - 1,
        _ => 0,
    };
    (1..=n)
        .map(|k| if down { (start + k) % n } else { (start + n - k) % n })
        .find(|&i| items[i].enabled)
}

/// Opción a la que salta lo escrito: la primera habilitada que empieza así (sin mayúsculas ni
/// tildes). Si se repite una sola letra ("cc") y nada empieza así, la siguiente a `current` que
/// empieza con esa letra.
pub fn type_ahead(items: &[NavItem], typed: &str, current: Option<usize>) -> Option<usize> {
    if typed.is_empty() {
        return None;
    }
    let starts = |i: usize, prefix: &str| items[i].enabled && fold(&items[i].label).starts_with(prefix);
    if let Some(i) = (0..items.len()).find(|&i| starts(i, typed)) {
        return Some(i);
    }
    let mut chars = typed.chars();
    let first = chars.next()?;
    if !chars.all(|c| c == first) {
        return None;
    }
    let letter = first.to_string();
    let n = items.len();
    let from = current.unwrap_or(n - 1);
    (1..=n).map(|k| (from + k) % n).find(|&i| starts(i, &letter))
}

/// En minúsculas y sin tildes, para comparar lo escrito con las opciones.
fn fold(s: &str) -> String {
    s.chars()
        .flat_map(char::to_lowercase)
        .map(|c| match c {
            'á' | 'à' | 'ä' | 'â' => 'a',
            'é' | 'è' | 'ë' | 'ê' => 'e',
            'í' | 'ì' | 'ï' | 'î' => 'i',
            'ó' | 'ò' | 'ö' | 'ô' => 'o',
            'ú' | 'ù' | 'ü' | 'û' => 'u',
            other => other,
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use std::time::{Duration, Instant};

    use gpui_kit::Modifiers;

    use super::{MenuNav, NavItem, NavKey, NavOutcome, step, type_ahead};

    /// El menú de archivos, abreviado: separadores, una en gris y "Compartir ▸".
    fn menu() -> Vec<NavItem> {
        vec![
            NavItem::new("Nuevo archivo…", true),               // 0
            NavItem::new("Nueva carpeta…", true),               // 1
            NavItem::separator(),                               // 2
            NavItem::new("Cortar", true),                       // 3
            NavItem::new("Copiar", true),                       // 4
            NavItem::new("Pegar", false),                       // 5
            NavItem::new("Copiar ruta", true),                  // 6
            NavItem::separator(),                               // 7
            NavItem::new("Compartir", true).with_submenu(true), // 8
            NavItem::new("Eliminar", true),                     // 9
        ]
    }

    fn share() -> Vec<NavItem> {
        vec![
            NavItem::new("Copiar enlace de GitHub", false),
            NavItem::new("Copiar dirección remota", true),
        ]
    }

    fn press(nav: &mut MenuNav, key: &NavKey) -> NavOutcome {
        let sub = if nav.selected() == Some(8) { share() } else { Vec::new() };
        nav.key(&menu(), &sub, key, Instant::now())
    }

    #[test]
    fn flechas_saltan_separadores_y_grises_con_vuelta() {
        let items = menu();
        assert_eq!(step(&items, None, true), Some(0), "sin elegir: ↓ va a la primera");
        assert_eq!(step(&items, None, false), Some(9), "sin elegir: ↑ va a la última");
        assert_eq!(step(&items, Some(1), true), Some(3), "salta el separador");
        assert_eq!(step(&items, Some(4), true), Some(6), "salta la que no aplica");
        assert_eq!(step(&items, Some(6), false), Some(4));
        assert_eq!(step(&items, Some(9), true), Some(0), "da la vuelta abajo");
        assert_eq!(step(&items, Some(0), false), Some(9), "y arriba");
        assert_eq!(step(&[NavItem::separator()], None, true), None);
        assert_eq!(step(&[], Some(3), true), None);
    }

    #[test]
    fn enter_hace_lo_de_la_fila_elegida() {
        let mut nav = MenuNav::default();
        assert_eq!(
            press(&mut nav, &NavKey::Enter),
            NavOutcome::Changed,
            "sin elegir no hace nada"
        );
        press(&mut nav, &NavKey::Down);
        press(&mut nav, &NavKey::Down);
        assert_eq!(nav.selected(), Some(1));
        assert_eq!(press(&mut nav, &NavKey::Enter), NavOutcome::Activate(1));
    }

    #[test]
    fn esc_cierra_el_submenu_y_despues_el_menu() {
        let mut nav = MenuNav::default();
        press(&mut nav, &NavKey::Up);
        press(&mut nav, &NavKey::Up);
        assert_eq!(nav.selected(), Some(8), "Compartir");
        assert_eq!(press(&mut nav, &NavKey::Right), NavOutcome::Changed);
        assert!(nav.sub_open());
        assert!(nav.is_sub_selected(1), "elige la primera que aplica del submenú");
        assert_eq!(press(&mut nav, &NavKey::Escape), NavOutcome::Changed);
        assert!(!nav.sub_open());
        assert_eq!(nav.selected(), Some(8), "vuelve a Compartir");
        assert_eq!(press(&mut nav, &NavKey::Escape), NavOutcome::Close);
    }

    #[test]
    fn el_submenu_se_maneja_con_flechas_y_enter() {
        let mut nav = MenuNav::default();
        press(&mut nav, &NavKey::Up);
        press(&mut nav, &NavKey::Up);
        press(&mut nav, &NavKey::Enter);
        assert!(nav.sub_open(), "Enter en Compartir abre el submenú");
        press(&mut nav, &NavKey::Down);
        assert!(nav.is_sub_selected(1), "la única que aplica: se queda");
        assert_eq!(press(&mut nav, &NavKey::Enter), NavOutcome::ActivateSub(1));
        assert_eq!(press(&mut nav, &NavKey::Left), NavOutcome::Changed);
        assert!(!nav.sub_open());
        assert_eq!(
            press(&mut nav, &NavKey::Left),
            NavOutcome::Changed,
            "← sin submenú: nada"
        );
    }

    #[test]
    fn derecha_sin_submenu_no_abre_nada() {
        let mut nav = MenuNav::default();
        press(&mut nav, &NavKey::Down);
        press(&mut nav, &NavKey::Right);
        assert!(!nav.sub_open());
    }

    #[test]
    fn escribir_salta_a_la_primera_que_empieza_asi() {
        let items = menu();
        assert_eq!(type_ahead(&items, "cop", None), Some(4));
        assert_eq!(type_ahead(&items, "copiar r", None), Some(6));
        assert_eq!(type_ahead(&items, "p", None), None, "Pegar no aplica");
        assert_eq!(type_ahead(&items, "x", None), None);
        assert_eq!(type_ahead(&items, "", None), None);
        // Sin tildes ni mayúsculas.
        let tildes = [NavItem::new("Úsalo", true)];
        assert_eq!(type_ahead(&tildes, "us", None), Some(0));
        // La misma letra repetida pasa a la siguiente que empieza con ella, con vuelta.
        assert_eq!(type_ahead(&items, "cc", Some(3)), Some(4));
        assert_eq!(type_ahead(&items, "cc", Some(8)), Some(3));
    }

    #[test]
    fn lo_escrito_se_junta_y_se_olvida_tras_una_pausa() {
        let mut nav = MenuNav::default();
        let t0 = Instant::now();
        let at = |ms| t0 + Duration::from_millis(ms);
        let ch = |s: &str| NavKey::Char(s.into());
        for (s, ms) in [("c", 0), ("o", 100), ("p", 200)] {
            nav.key(&menu(), &[], &ch(s), at(ms));
        }
        assert_eq!(nav.selected(), Some(4), "cop → Copiar");
        nav.key(&menu(), &[], &ch("e"), at(2_000));
        assert_eq!(nav.selected(), Some(9), "tras la pausa, «e» → Eliminar");
        // Una flecha también empieza otra búsqueda.
        nav.key(&menu(), &[], &ch("n"), at(2_100));
        nav.key(&menu(), &[], &NavKey::Down, at(2_200));
        nav.key(&menu(), &[], &ch("c"), at(2_300));
        assert_eq!(nav.selected(), Some(3), "«c» sola, no «nc»");
    }

    #[test]
    fn el_mouse_elige_y_abre_el_submenu() {
        let mut nav = MenuNav::default();
        assert!(nav.enter(3, false));
        assert_eq!(nav.selected(), Some(3));
        assert!(nav.enter(8, true));
        assert!(nav.sub_open(), "pasar por Compartir lo abre");
        assert!(!nav.leave(8), "salir hacia el submenú no lo cierra");
        assert!(nav.hover_sub(1, true));
        assert!(nav.is_sub_selected(1));
        assert!(!nav.enter(8, true), "volver a Compartir lo deja como está");
        assert!(nav.enter(9, false));
        assert!(!nav.sub_open(), "pasar por otra opción lo cierra");
        assert!(nav.leave(9));
        assert_eq!(nav.selected(), None, "salir de la fila la deja sin elegir");
        assert!(!nav.leave(4), "salir de otra no cambia nada");
        nav.open_sub(8);
        assert!(nav.sub_open() && nav.is_selected(8));
    }

    #[test]
    fn teclas_que_entiende_el_menu() {
        let k = |key, ch, control, alt| {
            NavKey::from_key(
                key,
                ch,
                Modifiers {
                    control,
                    alt,
                    ..Modifiers::default()
                },
            )
        };
        assert_eq!(k("down", None, false, false), Some(NavKey::Down));
        assert_eq!(k("escape", None, false, false), Some(NavKey::Escape));
        assert_eq!(k("down", None, true, false), None, "Ctrl+↓ no es del menú");
        assert_eq!(k("c", Some("c"), false, false), Some(NavKey::Char("c".into())));
        assert_eq!(k("c", Some("c"), true, false), None, "Ctrl+C no escribe");
        assert_eq!(
            k("q", Some("@"), true, true),
            Some(NavKey::Char("@".into())),
            "AltGr sí"
        );
        assert_eq!(k("f2", None, false, false), None);
        let win = Modifiers {
            platform: true,
            ..Modifiers::default()
        };
        assert_eq!(NavKey::from_key("c", Some("c"), win), None, "Win+C no");
    }
}

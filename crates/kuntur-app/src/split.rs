//! Sesiones divididas (0.9.0): hasta cuatro sesiones a la vista a la vez, lado a lado o una encima de
//! otra. Aquí vive solo el reparto (sin GPUI, con pruebas); el dibujo está en
//! `workspace/split_view.rs`.

/// Más de cuatro terminales a la vez ya no se leen.
pub const MAX_PANES: usize = 4;
/// Cuánto puede encogerse un lado al mover el separador.
const MIN_RATIO: f32 = 0.15;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Axis {
    /// Lado a lado.
    Row,
    /// Una encima de otra.
    Column,
}

/// Borde de una sesión donde se suelta otra.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Side {
    Left,
    Right,
    Top,
    Bottom,
}

/// Dónde se suelta una sesión que se arrastra sobre otra.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Spot {
    Edge(Side),
    /// Al centro de otra de la misma división: cambian de lugar.
    Center,
}

impl Spot {
    /// Según dónde está el mouse dentro de la sesión (0 a 1 en cada eje): el borde más cercano o, lejos
    /// de todos, el centro.
    pub fn at(x: f32, y: f32) -> Self {
        let edges = [
            (x, Side::Left),
            (1. - x, Side::Right),
            (y, Side::Top),
            (1. - y, Side::Bottom),
        ];
        let (distance, side) = edges
            .into_iter()
            .fold((f32::MAX, Side::Right), |best, e| if e.0 < best.0 { e } else { best });
        if distance > 0.33 {
            Self::Center
        } else {
            Self::Edge(side)
        }
    }
}

/// Una sesión, o dos partes con un separador.
#[derive(Clone, Debug, PartialEq)]
pub enum Node {
    Pane(u64),
    Split {
        axis: Axis,
        /// Parte del espacio que ocupa `first`.
        ratio: f32,
        first: Box<Self>,
        second: Box<Self>,
    },
}

impl Node {
    /// Sesiones, de izquierda a derecha y de arriba abajo.
    pub fn panes(&self) -> Vec<u64> {
        match self {
            Self::Pane(id) => vec![*id],
            Self::Split { first, second, .. } => {
                let mut all = first.panes();
                all.extend(second.panes());
                all
            }
        }
    }

    /// Pone `id` al lado de `target`.
    fn insert(&mut self, id: u64, target: u64, side: Side) {
        match self {
            Self::Pane(here) if *here == target => {
                let (axis, before) = match side {
                    Side::Left => (Axis::Row, true),
                    Side::Right => (Axis::Row, false),
                    Side::Top => (Axis::Column, true),
                    Side::Bottom => (Axis::Column, false),
                };
                let (a, b) = if before { (id, target) } else { (target, id) };
                *self = Self::Split {
                    axis,
                    ratio: 0.5,
                    first: Box::new(Self::Pane(a)),
                    second: Box::new(Self::Pane(b)),
                };
            }
            Self::Pane(_) => {}
            Self::Split { first, second, .. } => {
                first.insert(id, target, side);
                second.insert(id, target, side);
            }
        }
    }

    /// Sin `id`: su vecina ocupa el lugar. `None` si no queda nada.
    fn without(self, id: u64) -> Option<Self> {
        match self {
            Self::Pane(here) => (here != id).then_some(self),
            Self::Split {
                axis,
                ratio,
                first,
                second,
            } => match (first.without(id), second.without(id)) {
                (Some(first), Some(second)) => Some(Self::Split {
                    axis,
                    ratio,
                    first: Box::new(first),
                    second: Box::new(second),
                }),
                (one, other) => one.or(other),
            },
        }
    }

    /// Cambia el id de cada sesión. `None` si alguna no tiene equivalente.
    fn map(&self, f: &impl Fn(u64) -> Option<u64>) -> Option<Self> {
        Some(match self {
            Self::Pane(id) => Self::Pane(f(*id)?),
            Self::Split {
                axis,
                ratio,
                first,
                second,
            } => Self::Split {
                axis: *axis,
                ratio: *ratio,
                first: Box::new(first.map(f)?),
                second: Box::new(second.map(f)?),
            },
        })
    }

    /// Parte a la que lleva `path` (`false` = la primera, `true` = la segunda).
    fn at_mut(&mut self, path: &[bool]) -> Option<&mut Self> {
        let Some((&second_side, rest)) = path.split_first() else {
            return Some(self);
        };
        match self {
            Self::Pane(_) => None,
            Self::Split { first, second, .. } => if second_side { second } else { first }.at_mut(rest),
        }
    }

    /// Para `config.toml`: `0`, `h50(0,1)` (lado a lado) o `v40(0,h50(1,2))` (una encima de otra).
    fn to_text(&self) -> String {
        match self {
            Self::Pane(id) => id.to_string(),
            Self::Split {
                axis,
                ratio,
                first,
                second,
            } => {
                let axis = match axis {
                    Axis::Row => 'h',
                    Axis::Column => 'v',
                };
                let percent = crate::num::round_u64(f64::from(*ratio) * 100.);
                format!("{axis}{percent}({},{})", first.to_text(), second.to_text())
            }
        }
    }

    /// Lee un trozo de texto y devuelve lo que sobra. Cada paréntesis abre una división: más de
    /// `MAX_PANES` niveles no puede ser válido.
    fn parse(text: &str, depth: usize) -> Option<(Self, &str)> {
        let axis = match text.chars().next()? {
            'h' => Axis::Row,
            'v' => Axis::Column,
            _ => {
                let (id, rest) = number(text)?;
                return Some((Self::Pane(id), rest));
            }
        };
        if depth >= MAX_PANES {
            return None;
        }
        let (percent, rest) = number(&text[1..])?;
        let (first, rest) = Self::parse(rest.strip_prefix('(')?, depth + 1)?;
        let (second, rest) = Self::parse(rest.strip_prefix(',')?, depth + 1)?;
        let percent = u16::try_from(percent).ok()?;
        let node = Self::Split {
            axis,
            ratio: clamp_ratio(f32::from(percent) / 100.),
            first: Box::new(first),
            second: Box::new(second),
        };
        Some((node, rest.strip_prefix(')')?))
    }
}

fn clamp_ratio(ratio: f32) -> f32 {
    ratio.clamp(MIN_RATIO, 1. - MIN_RATIO)
}

/// Número al comienzo del texto y lo que sigue.
fn number(text: &str) -> Option<(u64, &str)> {
    let end = text.find(|c: char| !c.is_ascii_digit()).unwrap_or(text.len());
    Some((text[..end].parse().ok()?, &text[end..]))
}

/// Las divisiones abiertas. Una sesión está como mucho en una, y cada una tiene de dos a cuatro.
#[derive(Debug, Default)]
pub struct Splits {
    groups: Vec<Node>,
}

impl Splits {
    /// División donde está la sesión.
    pub fn of(&self, id: u64) -> Option<&Node> {
        self.groups.iter().find(|g| g.panes().contains(&id))
    }

    /// ¿Las dos están en la misma división?
    pub fn together(&self, a: u64, b: u64) -> bool {
        self.of(a).is_some_and(|g| g.panes().contains(&b))
    }

    /// ¿Se puede poner `id` junto a `target`?
    pub fn can_place(&self, id: u64, target: u64) -> bool {
        id != target && (self.together(id, target) || self.of(target).is_none_or(|g| g.panes().len() < MAX_PANES))
    }

    /// Pone `id` a un lado de `target` (si estaba en otra división, sale de ella).
    pub fn place(&mut self, id: u64, target: u64, side: Side) -> bool {
        if !self.can_place(id, target) {
            return false;
        }
        self.remove(id);
        if let Some(group) = self.groups.iter_mut().find(|g| g.panes().contains(&target)) {
            group.insert(id, target, side);
        } else {
            let mut group = Node::Pane(target);
            group.insert(id, target, side);
            self.groups.push(group);
        }
        true
    }

    /// Dos sesiones de la misma división cambian de lugar.
    pub fn swap(&mut self, a: u64, b: u64) -> bool {
        if a == b || !self.together(a, b) {
            return false;
        }
        for group in &mut self.groups {
            let swapped = group.map(&|id| {
                Some(if id == a {
                    b
                } else if id == b {
                    a
                } else {
                    id
                })
            });
            if let Some(swapped) = swapped {
                *group = swapped;
            }
        }
        true
    }

    /// Saca una sesión de su división. Una división con una sola sesión deja de serlo.
    pub fn remove(&mut self, id: u64) -> bool {
        let Some(index) = self.groups.iter().position(|g| g.panes().contains(&id)) else {
            return false;
        };
        let rest = self.groups.remove(index).without(id);
        if let Some(rest @ Node::Split { .. }) = rest {
            self.groups.insert(index, rest);
        }
        true
    }

    /// Mueve un separador de la división de `id`.
    pub fn set_ratio(&mut self, id: u64, path: &[bool], to: f32) {
        let group = self.groups.iter_mut().find(|g| g.panes().contains(&id));
        if let Some(Node::Split { ratio, .. }) = group.and_then(|g| g.at_mut(path)) {
            *ratio = clamp_ratio(to);
        }
    }

    /// Para guardar: `position` da el lugar de cada sesión en la lista guardada (`None` = no se
    /// guarda, y entonces esa sesión sale de la división).
    pub fn to_saved(&self, position: impl Fn(u64) -> Option<u64>) -> Vec<String> {
        self.groups
            .iter()
            .filter_map(|g| {
                let mut lost = g.panes().into_iter().filter(|&id| position(id).is_none());
                let kept = lost.try_fold(g.clone(), Node::without)?;
                matches!(kept, Node::Split { .. }).then_some(kept)
            })
            .filter_map(|g| Some(g.map(&position)?.to_text()))
            .collect()
    }

    /// Lo guardado, con los ids de ahora. Lo que no se entiende, repite sesiones o nombra alguna que
    /// no existe, se ignora.
    pub fn from_saved(saved: &[String], id_at: impl Fn(u64) -> Option<u64>) -> Self {
        let mut all = Self::default();
        let mut used: Vec<u64> = Vec::new();
        for text in saved {
            let Some((node, "")) = Node::parse(text, 0) else {
                continue;
            };
            let Some(node) = node.map(&id_at) else { continue };
            let panes = node.panes();
            let repeated = panes
                .iter()
                .enumerate()
                .any(|(i, id)| used.contains(id) || panes[..i].contains(id));
            if (2..=MAX_PANES).contains(&panes.len()) && !repeated {
                used.extend(panes);
                all.groups.push(node);
            }
        }
        all
    }
}

#[cfg(test)]
mod tests {
    use super::{Axis, Node, Side, Splits, Spot};

    fn panes(s: &Splits, id: u64) -> Vec<u64> {
        s.of(id).map_or_default(Node::panes)
    }

    #[test]
    fn el_lado_decide_el_orden_y_el_eje() {
        for (side, axis, order) in [
            (Side::Right, Axis::Row, [1, 2]),
            (Side::Left, Axis::Row, [2, 1]),
            (Side::Bottom, Axis::Column, [1, 2]),
            (Side::Top, Axis::Column, [2, 1]),
        ] {
            let mut s = Splits::default();
            assert!(s.place(2, 1, side));
            assert_eq!(panes(&s, 1), order, "{side:?}");
            assert!(
                matches!(s.of(1), Some(Node::Split { axis: a, .. }) if *a == axis),
                "{side:?}"
            );
        }
    }

    #[test]
    fn cuatro_como_maximo() {
        let mut s = Splits::default();
        assert!(s.place(2, 1, Side::Right));
        assert!(s.place(3, 2, Side::Bottom));
        assert!(s.place(4, 1, Side::Bottom));
        assert!(!s.place(5, 1, Side::Right), "la quinta no entra");
        assert_eq!(panes(&s, 1), [1, 4, 2, 3]);
        // Reacomodar una que ya está sí se puede.
        assert!(s.place(3, 1, Side::Left));
        assert_eq!(panes(&s, 1), [3, 1, 4, 2]);
        assert!(!s.place(1, 1, Side::Left));
    }

    #[test]
    fn al_quedar_una_sola_deja_de_estar_dividida() {
        let mut s = Splits::default();
        s.place(2, 1, Side::Right);
        s.place(3, 2, Side::Bottom);
        assert!(s.remove(2));
        assert_eq!(panes(&s, 1), [1, 3]);
        assert!(s.remove(3));
        assert!(s.of(1).is_none());
        assert!(!s.remove(1));
    }

    #[test]
    fn una_sesion_esta_en_una_sola_division() {
        let mut s = Splits::default();
        s.place(2, 1, Side::Right);
        s.place(4, 3, Side::Right);
        s.place(2, 3, Side::Left);
        assert!(s.of(1).is_none());
        assert_eq!(panes(&s, 2), [2, 3, 4]);
        assert!(s.swap(2, 4));
        assert_eq!(panes(&s, 2), [4, 3, 2]);
        assert!(!s.swap(1, 2));
    }

    #[test]
    fn se_guarda_y_se_recupera() {
        let mut s = Splits::default();
        s.place(20, 10, Side::Right);
        s.place(30, 20, Side::Bottom);
        s.set_ratio(10, &[], 0.6);
        s.set_ratio(10, &[true], 0.01);
        let saved = s.to_saved(|id| Some(id / 10 - 1));
        assert_eq!(saved, ["h60(0,v15(1,2))"]);
        let back = Splits::from_saved(&saved, |at| Some((at + 1) * 10));
        assert_eq!(back.of(10), s.of(10));
        // Una sesión que no se guarda sale de la división.
        assert_eq!(s.to_saved(|id| (id != 20).then_some(id)), ["h60(10,30)"]);
        assert!(s.to_saved(|id| (id == 20).then_some(id)).is_empty());
    }

    #[test]
    fn lo_guardado_que_no_sirve_se_ignora() {
        let read = |text: &str| Splits::from_saved(&[text.to_string()], |at| (at < 9).then_some(at));
        for bad in [
            "",
            "0",
            "h50(0,0)",
            "h50(0,9)",
            "h50(0,1",
            "h50(0,1))",
            "x50(0,1)",
            "h(0,1)",
            "hñ(0,1)",
            "h50(0,h50(1,h50(2,h50(3,4))))",
        ] {
            assert!(read(bad).groups.is_empty(), "{bad}");
        }
        let twice = ["h50(0,1)".to_string(), "h50(1,2)".to_string()];
        assert_eq!(Splits::from_saved(&twice, Some).groups.len(), 1);
    }

    #[test]
    fn el_borde_mas_cercano() {
        assert_eq!(Spot::at(0.1, 0.5), Spot::Edge(Side::Left));
        assert_eq!(Spot::at(0.9, 0.4), Spot::Edge(Side::Right));
        assert_eq!(Spot::at(0.5, 0.1), Spot::Edge(Side::Top));
        assert_eq!(Spot::at(0.5, 0.95), Spot::Edge(Side::Bottom));
        assert_eq!(Spot::at(0.5, 0.5), Spot::Center);
    }
}

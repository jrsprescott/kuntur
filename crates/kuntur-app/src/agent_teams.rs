//! *Agent teams* de Claude Code con la compatibilidad tmux (Fase 3): los paneles `%N` de las
//! terminales, quién es compañero de quién, a qué panel apunta un `-t` y el nombre del compañero.
//! Sin GPUI: se prueba aparte; la vista vive en `workspace/tmux_view.rs`.
//!
//! Cada terminal abierta con la compatibilidad encendida recibe un panel (`TMUX_PANE=%N`). Un
//! `split-window` desde el panel del líder abre un compañero: una pestaña nueva agrupada bajo la del
//! líder. No hay equipos anidados (Claude Code tampoco los permite): el compañero de un compañero
//! cuelga del mismo líder.

use std::collections::{BTreeMap, HashMap, HashSet};

use kuntur_tmux::Target;

/// Compañeros por líder como máximo (Claude Code recomienda 3 a 5).
pub const MAX_MATES: usize = 12;
/// Largo máximo del nombre de un compañero.
const MAX_NAME: usize = 40;

/// Registro de paneles.
#[derive(Debug, Default)]
pub struct TeamPanes {
    next: u32,
    /// Panel → terminal (`KUNTUR_SESSION`).
    panes: BTreeMap<u32, String>,
    /// Compañero → líder.
    leader_of: HashMap<u32, u32>,
    /// Título puesto con `select-pane -T` o tomado del comando.
    titles: HashMap<u32, String>,
}

impl TeamPanes {
    /// Panel nuevo para la terminal `token`.
    pub fn assign(&mut self, token: &str) -> u32 {
        self.next += 1;
        self.panes.insert(self.next, token.to_string());
        self.next
    }

    pub fn pane_of(&self, token: &str) -> Option<u32> {
        self.panes.iter().find(|(_, t)| *t == token).map(|(p, _)| *p)
    }

    pub fn token_of(&self, pane: u32) -> Option<&str> {
        self.panes.get(&pane).map(String::as_str)
    }

    /// Líder del panel (él mismo si no es compañero).
    pub fn leader(&self, pane: u32) -> u32 {
        self.leader_of.get(&pane).copied().unwrap_or(pane)
    }

    pub fn is_mate(&self, pane: u32) -> bool {
        self.leader_of.contains_key(&pane)
    }

    /// Anota `mate` como compañero del líder de `of`.
    pub fn add_mate(&mut self, mate: u32, of: u32) {
        let leader = self.leader(of);
        if mate != leader {
            self.leader_of.insert(mate, leader);
        }
    }

    /// Compañeros vivos de un líder.
    pub fn mates(&self, leader: u32) -> usize {
        self.leader_of.values().filter(|&&l| l == leader).count()
    }

    /// La "ventana" del panel: su líder primero y después los compañeros en el orden en que se
    /// abrieron.
    pub fn window(&self, pane: u32) -> Vec<u32> {
        let leader = self.leader(pane);
        let mut out = vec![leader];
        let mut mates: Vec<u32> = self
            .leader_of
            .iter()
            .filter(|&(_, &l)| l == leader)
            .map(|(&m, _)| m)
            .collect();
        mates.sort_unstable();
        out.extend(mates);
        out
    }

    pub fn set_title(&mut self, pane: u32, title: &str) {
        if let Some(name) = clean_name(title) {
            self.titles.insert(pane, name);
        }
    }

    pub fn title(&self, pane: u32) -> Option<&str> {
        self.titles.get(&pane).map(String::as_str)
    }

    /// Olvida los paneles de terminales que ya no existen (y a los compañeros de un líder cerrado
    /// los deja sueltos: pasan a ser pestañas comunes).
    pub fn retain(&mut self, live: impl Fn(&str) -> bool) {
        self.panes.retain(|_, t| live(t));
        let panes = &self.panes;
        self.leader_of
            .retain(|m, l| panes.contains_key(m) && panes.contains_key(l));
        self.titles.retain(|p, _| panes.contains_key(p));
    }

    /// Panel al que apunta `-t` desde `caller` (`TMUX_PANE`). `None` si no existe.
    pub fn resolve(&self, target: Target, caller: Option<u32>) -> Option<u32> {
        let pane = match target {
            Target::Current => caller?,
            Target::Pane(p) => p,
            Target::Index(i) => *self.window(caller?).get(i)?,
        };
        self.panes.contains_key(&pane).then_some(pane)
    }
}

/// Nombre de compañero aceptable: letras, números, `-`, `_`, `.` y espacios, recortado.
fn clean_name(raw: &str) -> Option<String> {
    let name: String = raw
        .trim()
        .trim_matches(['"', '\''])
        .chars()
        .filter(|c| c.is_alphanumeric() || matches!(c, '-' | '_' | '.' | ' '))
        .take(MAX_NAME)
        .collect();
    let name = name.trim().to_string();
    (!name.is_empty()).then_some(name)
}

/// Nombre del compañero en el comando con que Claude Code lo lanza (`--agent-name x`,
/// `--agent-name=x` o `CLAUDE_CODE_AGENT_NAME=x`).
pub fn teammate_name(command: &str) -> Option<String> {
    let words: Vec<&str> = command.split_whitespace().collect();
    for (i, w) in words.iter().enumerate() {
        let w = w.trim_matches(['"', '\'']);
        if let Some(v) = w.strip_prefix("--agent-name=") {
            return clean_name(v);
        }
        if w == "--agent-name" {
            return words.get(i + 1).and_then(|v| clean_name(v));
        }
        if let Some(v) = w.split_once("CLAUDE_CODE_AGENT_NAME=").map(|(_, v)| v) {
            return clean_name(v.trim_end_matches(';'));
        }
    }
    None
}

/// Posición donde va la pestaña de un compañero nuevo: después del líder y de sus compañeros que
/// ya estén pegados a él. `order` = sesiones en el orden de las pestañas.
pub fn insert_position(order: &[u64], leader: u64, mates: &HashSet<u64>) -> usize {
    let Some(start) = order.iter().position(|&s| s == leader) else {
        return order.len();
    };
    let mut pos = start + 1;
    while pos < order.len() && mates.contains(&order[pos]) {
        pos += 1;
    }
    pos
}

#[cfg(test)]
mod tests {
    use super::*;

    fn team() -> (TeamPanes, u32, u32, u32) {
        let mut t = TeamPanes::default();
        let lead = t.assign("k1");
        let a = t.assign("k2");
        let b = t.assign("k3");
        t.add_mate(a, lead);
        t.add_mate(b, lead);
        (t, lead, a, b)
    }

    #[test]
    fn paneles_numerados_desde_uno() {
        let mut t = TeamPanes::default();
        assert_eq!(t.assign("k1"), 1);
        assert_eq!(t.assign("k2"), 2);
        assert_eq!(t.pane_of("k2"), Some(2));
        assert_eq!(t.token_of(1), Some("k1"));
        assert_eq!(t.pane_of("k9"), None);
    }

    #[test]
    fn ventana_del_lider_con_sus_companeros() {
        let (t, lead, a, b) = team();
        assert_eq!(t.window(lead), vec![lead, a, b]);
        assert_eq!(t.window(b), vec![lead, a, b], "desde un compañero, la misma ventana");
        assert_eq!(t.mates(lead), 2);
        assert!(t.is_mate(a) && !t.is_mate(lead));
    }

    #[test]
    fn sin_equipos_anidados() {
        let (mut t, lead, a, _) = team();
        let c = t.assign("k4");
        t.add_mate(c, a);
        assert_eq!(t.leader(c), lead);
        t.add_mate(lead, lead);
        assert!(!t.is_mate(lead), "el líder no es compañero de sí mismo");
    }

    #[test]
    fn destinos_de_menos_t() {
        let (t, lead, a, b) = team();
        assert_eq!(t.resolve(Target::Current, Some(a)), Some(a));
        assert_eq!(t.resolve(Target::Current, None), None);
        assert_eq!(t.resolve(Target::Pane(b), None), Some(b));
        assert_eq!(t.resolve(Target::Pane(99), Some(lead)), None);
        assert_eq!(t.resolve(Target::Index(0), Some(b)), Some(lead));
        assert_eq!(t.resolve(Target::Index(2), Some(lead)), Some(b));
        assert_eq!(t.resolve(Target::Index(5), Some(lead)), None);
    }

    #[test]
    fn olvidar_terminales_cerradas() {
        let (mut t, lead, a, b) = team();
        t.set_title(a, "investigador");
        t.retain(|tok| tok != "k2");
        assert_eq!(t.window(lead), vec![lead, b]);
        assert_eq!(t.title(a), None);
        // Se cierra el líder: el compañero queda suelto.
        t.retain(|tok| tok != "k1");
        assert!(!t.is_mate(b));
        assert_eq!(t.window(b), vec![b]);
    }

    #[test]
    fn titulos_limpios() {
        let mut t = TeamPanes::default();
        let p = t.assign("k1");
        t.set_title(p, "  'revisor-1'\x1b[31m ");
        assert_eq!(t.title(p), Some("revisor-131m"), "sin comillas ni escapes");
        t.set_title(p, "\x07");
        assert_eq!(t.title(p), Some("revisor-131m"), "un título vacío no reemplaza");
    }

    #[test]
    fn nombre_del_companero_en_el_comando() {
        assert_eq!(
            teammate_name("cd 'C:\\repo' && claude --agent-id x@equipo --agent-name investigador --team-name equipo"),
            Some("investigador".into())
        );
        assert_eq!(teammate_name("claude --agent-name=\"revisor\""), Some("revisor".into()));
        assert_eq!(
            teammate_name("env CLAUDE_CODE_AGENT_NAME=tester CLAUDE_CODE_TEAM_NAME=e claude"),
            Some("tester".into())
        );
        assert_eq!(
            teammate_name("$env:CLAUDE_CODE_AGENT_NAME='ux'; claude"),
            Some("ux".into())
        );
        assert_eq!(teammate_name("claude --resume"), None);
        assert_eq!(teammate_name("claude --agent-name"), None);
        assert_eq!(
            teammate_name(&format!("claude --agent-name {}", "a".repeat(80))).map(|n| n.len()),
            Some(40)
        );
    }

    #[test]
    fn la_pestana_va_despues_del_lider_y_sus_companeros() {
        let mates: HashSet<u64> = [3, 4].into_iter().collect();
        assert_eq!(insert_position(&[1, 2, 5], 2, &mates), 2);
        assert_eq!(insert_position(&[1, 2, 3, 4, 5], 2, &mates), 4);
        assert_eq!(insert_position(&[1, 2, 3], 9, &mates), 3, "líder desconocido: al final");
        assert_eq!(insert_position(&[2, 3, 4], 2, &mates), 3);
    }
}

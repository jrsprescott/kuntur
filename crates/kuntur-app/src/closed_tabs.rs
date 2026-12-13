//! Reabrir la última pestaña cerrada (Fase 3, pulido; Ctrl+Shift+Z): una pila acotada con lo
//! necesario para volver a abrirla (carpeta, shell, nombre, agente, nota). Vive en memoria; lógica
//! pura, la vista está en `workspace/reopen_view.rs`.

use kuntur_config::SessionConfig;

/// Pestañas cerradas que se recuerdan.
pub const MAX_CLOSED: usize = 10;

/// Pila de pestañas cerradas: la última, arriba.
#[derive(Debug, Default)]
pub struct ClosedTabs {
    stack: Vec<SessionConfig>,
}

impl ClosedTabs {
    /// Anota una pestaña cerrada (la más vieja se olvida si ya hay [`MAX_CLOSED`]).
    pub fn push(&mut self, tab: SessionConfig) {
        if self.stack.len() == MAX_CLOSED {
            self.stack.remove(0);
        }
        self.stack.push(tab);
    }

    /// La última cerrada (y la quita de la pila).
    pub fn pop(&mut self) -> Option<SessionConfig> {
        self.stack.pop()
    }

    #[cfg(test)]
    pub fn len(&self) -> usize {
        self.stack.len()
    }

    #[cfg(test)]
    pub fn is_empty(&self) -> bool {
        self.stack.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use kuntur_config::SessionConfig;

    use super::{ClosedTabs, MAX_CLOSED};

    fn tab(name: &str) -> SessionConfig {
        SessionConfig {
            name: name.into(),
            ..SessionConfig::default()
        }
    }

    #[test]
    fn reabre_la_ultima_cerrada_primero() {
        let mut s = ClosedTabs::default();
        s.push(tab("a"));
        s.push(tab("b"));
        assert_eq!(s.pop().map(|t| t.name), Some("b".into()));
        assert_eq!(s.pop().map(|t| t.name), Some("a".into()));
        assert!(s.pop().is_none() && s.is_empty());
    }

    #[test]
    fn la_pila_no_pasa_de_diez() {
        let mut s = ClosedTabs::default();
        for i in 0..25 {
            s.push(tab(&format!("t{i}")));
        }
        assert_eq!(s.len(), MAX_CLOSED);
        assert_eq!(s.pop().map(|t| t.name), Some("t24".into()));
        let mut last = None;
        while let Some(t) = s.pop() {
            last = Some(t.name);
        }
        assert_eq!(last.as_deref(), Some("t15"), "las más viejas se olvidaron");
    }
}

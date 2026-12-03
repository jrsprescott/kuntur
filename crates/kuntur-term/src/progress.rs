//! Progreso que informa un programa con OSC 9;4 (`ConEmu`, Windows Terminal; lo usan winget,
//! `PowerShell` 7.4+ en `Write-Progress`, `cargo` con `term.progress`, Claude Code…):
//! `ESC ] 9 ; 4 ; estado ; porcentaje ST`.
//!
//! - `0`: sin progreso (se quita).
//! - `1;n`: normal, `n` %.
//! - `2;n`: error (rojo), `n` % (sin `n`, el último).
//! - `3`: indeterminado.
//! - `4;n`: en pausa / advertencia (amarillo), `n` % (sin `n`, el último).

/// Estado del progreso de una terminal.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Progress {
    Normal(u8),
    Error(u8),
    Indeterminate,
    Paused(u8),
}

impl Progress {
    /// El que más importa de dos (las dos terminales de una sesión): error, pausa, normal (el más
    /// atrasado) e indeterminado, en ese orden.
    pub fn most_relevant(a: Option<Progress>, b: Option<Progress>) -> Option<Progress> {
        // Mayor = más importante; entre dos normales, el de menor porcentaje.
        let rank = |p: &Progress| match *p {
            Progress::Indeterminate => (0, 0),
            Progress::Normal(n) => (1, 100 - u16::from(n)),
            Progress::Paused(_) => (2, 0),
            Progress::Error(_) => (3, 0),
        };
        match (a, b) {
            (Some(x), Some(y)) => Some(if rank(&y) > rank(&x) { y } else { x }),
            (x, y) => x.or(y),
        }
    }
}

/// Lo que pidió un OSC 9;4: un progreso nuevo o quitarlo (`None` dentro de `Some`).
pub type ProgressUpdate = Option<Progress>;

/// Un OSC 9;4 tal como llegó: el estado y el porcentaje, si vino.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ProgressRequest {
    state: u8,
    value: Option<u8>,
}

impl ProgressRequest {
    /// Contenido de un OSC (sin `ESC ]` ni terminador) → pedido; `None` si no es un 9;4 válido.
    pub fn parse(payload: &[u8]) -> Option<Self> {
        let rest = payload.strip_prefix(b"9;4;")?;
        let text = std::str::from_utf8(rest).ok()?;
        let mut parts = text.split(';');
        let state = parts.next()?.trim().parse::<u8>().ok().filter(|s| *s <= 4)?;
        let value = parts
            .next()
            .and_then(|v| v.trim().parse::<u32>().ok())
            .map(|v| u8::try_from(v.min(100)).unwrap_or(100));
        Some(Self { state, value })
    }

    /// El progreso que queda; `last` es el anterior, para los estados sin porcentaje.
    pub fn apply(self, last: Option<Progress>) -> ProgressUpdate {
        let previous = match last {
            Some(Progress::Normal(n) | Progress::Error(n) | Progress::Paused(n)) => n,
            Some(Progress::Indeterminate) | None => 0,
        };
        let pct = self.value.unwrap_or(previous);
        match self.state {
            1 => Some(Progress::Normal(self.value.unwrap_or(0))),
            2 => Some(Progress::Error(pct)),
            3 => Some(Progress::Indeterminate),
            4 => Some(Progress::Paused(pct)),
            _ => None,
        }
    }
}

/// Contenido de un OSC → pedido de progreso ya resuelto; `None` si no es 9;4.
pub fn parse_progress(payload: &[u8], last: Option<Progress>) -> Option<ProgressUpdate> {
    ProgressRequest::parse(payload).map(|r| r.apply(last))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn estados_de_windows_terminal() {
        assert_eq!(parse_progress(b"9;4;1;50", None), Some(Some(Progress::Normal(50))));
        assert_eq!(parse_progress(b"9;4;0", None), Some(None));
        assert_eq!(parse_progress(b"9;4;0;0", None), Some(None));
        assert_eq!(parse_progress(b"9;4;3", None), Some(Some(Progress::Indeterminate)));
        assert_eq!(parse_progress(b"9;4;2;80", None), Some(Some(Progress::Error(80))));
        assert_eq!(parse_progress(b"9;4;4;10", None), Some(Some(Progress::Paused(10))));
    }

    #[test]
    fn porcentaje_faltante_o_fuera_de_rango() {
        let last = Some(Progress::Normal(42));
        assert_eq!(parse_progress(b"9;4;2", last), Some(Some(Progress::Error(42))));
        assert_eq!(parse_progress(b"9;4;4", last), Some(Some(Progress::Paused(42))));
        assert_eq!(parse_progress(b"9;4;1", None), Some(Some(Progress::Normal(0))));
        assert_eq!(parse_progress(b"9;4;1;250", None), Some(Some(Progress::Normal(100))));
    }

    #[test]
    fn el_mas_relevante_de_dos_terminales() {
        use Progress::*;
        let pick = Progress::most_relevant;
        assert_eq!(pick(None, None), None);
        assert_eq!(pick(None, Some(Normal(5))), Some(Normal(5)));
        assert_eq!(pick(Some(Normal(5)), Some(Error(90))), Some(Error(90)));
        assert_eq!(pick(Some(Paused(1)), Some(Normal(90))), Some(Paused(1)));
        assert_eq!(pick(Some(Indeterminate), Some(Normal(30))), Some(Normal(30)));
        assert_eq!(
            pick(Some(Normal(70)), Some(Normal(30))),
            Some(Normal(30)),
            "el más atrasado"
        );
    }

    #[test]
    fn otros_osc_no_son_progreso() {
        assert_eq!(parse_progress(b"9;9;C:\\x", None), None);
        assert_eq!(parse_progress(b"9;4;7;5", None), None, "estado desconocido");
        assert_eq!(parse_progress(b"0;titulo", None), None);
    }
}

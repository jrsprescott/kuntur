//! Lo que la paleta y la vista general leen de una terminal: los comandos recientes (con su
//! resultado y duración), en qué está el shell y las últimas líneas de la pantalla.

use kuntur_term::ShellPhase;

use super::TerminalView;
use crate::command_palette::RecentCommand;

/// Líneas que se leen arriba y abajo del cursor para la miniatura (alcanza para una pantalla
/// completa de un programa como `htop`).
const SNAPSHOT_SPAN: i64 = 120;

/// Las últimas `n` líneas no vacías de `text`, en orden, sin espacios al final.
fn tail_lines(text: &str, n: usize) -> Vec<String> {
    let lines: Vec<&str> = text
        .lines()
        .map(str::trim_end)
        .filter(|l| !l.trim().is_empty())
        .collect();
    let skip = lines.len().saturating_sub(n);
    lines[skip..].iter().map(|l| (*l).to_string()).collect()
}

impl TerminalView {
    /// Los últimos `n` comandos terminados, del más nuevo al más viejo (solo el comando: la salida
    /// no hace falta y puede ser larga).
    pub fn recent_commands(&self, n: usize) -> Vec<RecentCommand> {
        let blocks = self.pane.shell_state().blocks;
        self.pane.with_emulator(|e| {
            blocks
                .iter()
                .rev()
                .take(n)
                .map(|b| {
                    let command = b.command.clone().unwrap_or_else(|| match b.input {
                        Some(from) => e.text_from(from, b.output - 1),
                        None => e.text_of_lines(b.start, b.output - 1),
                    });
                    RecentCommand {
                        command,
                        exit: b.exit,
                        duration: b.duration,
                    }
                })
                .collect()
        })
    }

    /// En qué está el shell y el código del último comando terminado (`None` si todavía no terminó
    /// ninguno o no informó su código).
    pub fn shell_summary(&self) -> (ShellPhase, Option<i32>) {
        let state = self.pane.shell_state();
        (state.phase, state.blocks.last().and_then(|b| b.exit))
    }

    /// Las últimas `n` líneas con texto alrededor del cursor (miniatura de la vista general).
    pub fn last_lines(&self, n: usize) -> Vec<String> {
        let text = self.pane.with_emulator(|e| {
            let line = e.cursor_abs().line;
            e.text_of_lines(line - SNAPSHOT_SPAN, line + SNAPSHOT_SPAN)
        });
        tail_lines(&text, n)
    }
}

#[cfg(test)]
mod tests {
    use super::tail_lines;

    #[test]
    fn ultimas_lineas_con_texto() {
        let text = "uno\n\n  \ndos   \ntres\n\n";
        assert_eq!(tail_lines(text, 2), ["dos", "tres"]);
        assert_eq!(tail_lines(text, 10), ["uno", "dos", "tres"]);
        assert!(tail_lines("", 3).is_empty());
        assert!(tail_lines(text, 0).is_empty());
    }
}

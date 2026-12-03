//! Integración de shell (OSC 133, "FinalTerm"): el shell marca dónde empieza el prompt (`A`), dónde
//! empieza lo que escribe el usuario (`B`), cuándo empieza un comando (`C`) y cuándo termina con su
//! código de salida (`D;n`). Con eso Kuntur sabe si está en el prompt y qué lleva escrito.
//!
//! PowerShell no tiene un gancho "antes de ejecutar" que no toque `PSReadLine`, así que `C` lo pone
//! Kuntur al enviar Enter estando en el prompt ([`ShellState::command_started`]).

use std::time::{Duration, Instant};

/// Una marca OSC 133.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ShellMark {
    /// `A`: empieza el prompt.
    PromptStart,
    /// `B`: termina el prompt; desde aquí escribe el usuario.
    InputStart,
    /// `C`: empieza la salida del comando.
    CommandStart,
    /// `D[;código]`: terminó el comando.
    CommandEnd(Option<i32>),
}

impl ShellMark {
    /// Contenido después de `133;` (`A`, `B`, `C`, `D;0`, `A;cl=m`…).
    pub fn parse(payload: &str) -> Option<ShellMark> {
        let mut parts = payload.split(';');
        let mark = match parts.next()? {
            "A" => ShellMark::PromptStart,
            "B" => ShellMark::InputStart,
            "C" => ShellMark::CommandStart,
            "D" => ShellMark::CommandEnd(parts.next().and_then(|c| c.trim().parse().ok())),
            _ => return None,
        };
        Some(mark)
    }
}

/// En qué está el shell.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ShellPhase {
    /// El shell no informa marcas (cmd, bash sin integración…): no hay autocompletado.
    #[default]
    Unknown,
    /// Dibujando el prompt.
    Prompt,
    /// En el prompt, esperando lo que escribe el usuario.
    Input,
    /// Corriendo un comando (o un programa como `claude`/`vim`).
    Running,
}

/// Punto de la cuadrícula en coordenadas absolutas: la línea cuenta desde el inicio del historial,
/// así no cambia cuando la pantalla se desplaza.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct AbsPoint {
    pub line: i64,
    pub col: usize,
}

/// Un comando terminado: desde la línea de su prompt hasta la última de su salida.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Block {
    pub start: i64,
    /// Primera línea de la salida (`end + 1` si no tuvo salida).
    pub output: i64,
    pub end: i64,
    pub exit: Option<i32>,
    /// Lo que se escribió en el prompt, si Kuntur lo vio (Enter desde Kuntur).
    pub command: Option<String>,
    /// Dónde empezaba lo escrito (marca `B`): sin `command`, se lee de la pantalla desde ahí.
    pub input: Option<AbsPoint>,
    /// Cuánto tardó (de Enter o la marca `C` a la marca `D`).
    pub duration: Option<Duration>,
    /// Salida oculta: solo se ve el encabezado (ver [`crate::fold`]).
    pub folded: bool,
}

/// Bloques recordados como máximo (los más viejos se olvidan).
pub const MAX_BLOCKS: usize = 500;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ShellState {
    pub phase: ShellPhase,
    /// Dónde empieza la entrada (marca `B`) mientras se está en el prompt.
    pub input_start: Option<AbsPoint>,
    /// Dónde empezó la salida del último comando (marca `C`, o Enter en el prompt).
    pub output_start: Option<AbsPoint>,
    /// Código de salida del último comando (marca `D`).
    pub last_exit: Option<i32>,
    /// Comandos terminados (cambia con cada `D`).
    pub finished: u64,
    /// Bloques (comando + salida + código), del más viejo al más nuevo.
    pub blocks: Vec<Block>,
    /// Línea del último prompt (marca `A`).
    prompt_line: Option<i64>,
    /// Línea del prompt del comando que está corriendo.
    running_from: Option<i64>,
    /// Primera línea de su salida y lo que se escribió.
    running_output: Option<i64>,
    running_command: Option<String>,
    /// Marca `B` del comando que corre.
    running_input: Option<AbsPoint>,
    /// Cuándo empezó el comando que corre.
    running_since: Option<Instant>,
}

impl ShellState {
    /// Aplica una marca; `at` es la posición del cursor justo después de ella.
    pub fn apply(&mut self, mark: ShellMark, at: AbsPoint) {
        self.apply_at(mark, at, Instant::now());
    }

    /// Como [`Self::apply`], llegada en el instante `now` (para medir la duración).
    pub fn apply_at(&mut self, mark: ShellMark, at: AbsPoint, now: Instant) {
        match mark {
            ShellMark::PromptStart => {
                // Un prompt más arriba que el anterior: se limpió la pantalla (`cls`) y las
                // líneas guardadas ya no apuntan a nada.
                if self.prompt_line.is_some_and(|l| at.line < l) {
                    self.blocks.clear();
                    self.running_from = None;
                }
                self.phase = ShellPhase::Prompt;
                self.input_start = None;
                self.prompt_line = Some(at.line);
            }
            ShellMark::InputStart => {
                self.phase = ShellPhase::Input;
                self.input_start = Some(at);
            }
            ShellMark::CommandStart => self.command_sent_at(at, None, now),
            ShellMark::CommandEnd(code) => {
                self.last_exit = code;
                self.finished += 1;
                self.phase = ShellPhase::Prompt;
                self.input_start = None;
                let duration = self.running_since.take().map(|t| now.saturating_duration_since(t));
                if let Some(start) = self.running_from.take() {
                    // `D` llega al empezar el prompt siguiente: el bloque termina en la línea anterior.
                    let end = if at.col == 0 { at.line - 1 } else { at.line };
                    if end >= start {
                        let output = self.running_output.take().unwrap_or(start + 1).min(end + 1);
                        self.blocks.push(Block {
                            start,
                            output,
                            end,
                            exit: code,
                            command: self.running_command.take(),
                            input: self.running_input.take(),
                            duration,
                            folded: false,
                        });
                        if self.blocks.len() > MAX_BLOCKS {
                            self.blocks.remove(0);
                        }
                    }
                }
            }
        }
    }

    /// El usuario envió la línea (Enter en el prompt) o el shell marcó `C`.
    pub fn command_started(&mut self, at: AbsPoint) {
        self.command_sent(at, None);
    }

    /// Como [`Self::command_started`], con lo que se escribió en el prompt. `at` es el cursor al
    /// apretar Enter (al final de lo escrito): la salida empieza en la línea siguiente.
    pub fn command_sent(&mut self, at: AbsPoint, command: Option<String>) {
        self.command_sent_at(at, command, Instant::now());
    }

    /// Como [`Self::command_sent`], en el instante `now`.
    pub fn command_sent_at(&mut self, at: AbsPoint, command: Option<String>, now: Instant) {
        if self.phase == ShellPhase::Unknown {
            return;
        }
        if self.phase == ShellPhase::Input {
            self.running_from = self.prompt_line;
            self.running_output = Some(at.line + 1);
            self.running_command = command.filter(|c| !c.trim().is_empty());
            self.running_input = self.input_start;
            self.running_since = Some(now);
        }
        self.phase = ShellPhase::Running;
        self.input_start = None;
        self.output_start = Some(at);
    }

    /// ¿Está en el prompt esperando lo que escribe el usuario?
    /// Pliega o despliega el bloque que empieza en `start`. `None` si no hay tal bloque o no tuvo
    /// salida; si no, si quedó plegado.
    pub fn toggle_fold(&mut self, start: i64) -> Option<bool> {
        let block = self.blocks.iter_mut().find(|b| b.start == start && b.output <= b.end)?;
        block.folded = !block.folded;
        Some(block.folded)
    }

    /// Pliega o despliega todos los bloques.
    pub fn set_all_folded(&mut self, folded: bool) {
        for b in &mut self.blocks {
            b.folded = folded && b.output <= b.end;
        }
    }

    /// Líneas ocultas por los bloques plegados: `(primera, última)` de cada salida, en orden.
    pub fn hidden(&self) -> Vec<(i64, i64)> {
        self.blocks
            .iter()
            .filter(|b| b.folded && b.output <= b.end)
            .map(|b| (b.output, b.end))
            .collect()
    }

    /// El comando que corre ahora (enviado desde el prompt): su primera línea y cuánto lleva.
    pub fn running(&self, now: Instant) -> Option<(i64, Duration)> {
        if self.phase != ShellPhase::Running {
            return None;
        }
        Some((self.running_from?, now.saturating_duration_since(self.running_since?)))
    }

    pub fn at_input(&self) -> Option<AbsPoint> {
        (self.phase == ShellPhase::Input).then_some(self.input_start).flatten()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn p(line: i64, col: usize) -> AbsPoint {
        AbsPoint { line, col }
    }

    #[test]
    fn lee_las_marcas() {
        assert_eq!(ShellMark::parse("A"), Some(ShellMark::PromptStart));
        assert_eq!(ShellMark::parse("A;cl=m;aid=1"), Some(ShellMark::PromptStart));
        assert_eq!(ShellMark::parse("B"), Some(ShellMark::InputStart));
        assert_eq!(ShellMark::parse("C"), Some(ShellMark::CommandStart));
        assert_eq!(ShellMark::parse("D"), Some(ShellMark::CommandEnd(None)));
        assert_eq!(ShellMark::parse("D;0"), Some(ShellMark::CommandEnd(Some(0))));
        assert_eq!(ShellMark::parse("D;-1"), Some(ShellMark::CommandEnd(Some(-1))));
        assert_eq!(ShellMark::parse("Z"), None);
    }

    #[test]
    fn ciclo_de_un_comando() {
        let mut s = ShellState::default();
        assert_eq!(s.at_input(), None);
        // Sin marcas, Enter no inventa fases (cmd.exe, bash sin integración).
        s.command_started(p(0, 0));
        assert_eq!(s.phase, ShellPhase::Unknown);

        s.apply(ShellMark::PromptStart, p(0, 0));
        assert_eq!(s.phase, ShellPhase::Prompt);
        s.apply(ShellMark::InputStart, p(0, 7));
        assert_eq!(s.at_input(), Some(p(0, 7)));
        s.command_started(p(1, 0));
        assert_eq!(s.phase, ShellPhase::Running);
        assert_eq!(s.at_input(), None);
        assert_eq!(s.output_start, Some(p(1, 0)));
        s.apply(ShellMark::CommandEnd(Some(3)), p(5, 0));
        assert_eq!((s.last_exit, s.finished), (Some(3), 1));
        s.apply(ShellMark::PromptStart, p(5, 0));
        s.apply(ShellMark::InputStart, p(5, 7));
        assert_eq!(s.at_input(), Some(p(5, 7)));
        // Bloque: del prompt (línea 0) a la última línea de salida (4).
        assert_eq!(
            s.blocks,
            vec![Block {
                start: 0,
                output: 2,
                end: 4,
                exit: Some(3),
                command: None,
                input: Some(p(0, 7)),
                duration: s.blocks[0].duration,
                folded: false,
            }]
        );
        // Enter en una línea vacía (sin `D` del shell) no deja bloque; `cls` los borra.
        s.apply(ShellMark::PromptStart, p(0, 0));
        assert!(s.blocks.is_empty());
    }

    /// Cada bloque sabe cuánto tardó: de Enter (o la marca `C`) a la marca `D`.
    #[test]
    fn duracion_de_cada_comando() {
        let t0 = Instant::now();
        let mut s = ShellState::default();
        s.apply_at(ShellMark::PromptStart, p(0, 0), t0);
        s.apply_at(ShellMark::InputStart, p(0, 7), t0);
        s.command_sent_at(p(0, 12), Some("cargo build".into()), t0 + Duration::from_secs(1));
        s.apply_at(
            ShellMark::CommandEnd(Some(0)),
            p(3, 0),
            t0 + Duration::from_millis(3_500),
        );
        assert_eq!(s.blocks[0].duration, Some(Duration::from_millis(2_500)));
        // Un `D` sin comando que corra (Enter en una línea vacía) no deja una duración vieja.
        s.apply_at(ShellMark::PromptStart, p(3, 0), t0);
        s.apply_at(ShellMark::InputStart, p(3, 7), t0);
        s.command_sent_at(p(3, 7), None, t0 + Duration::from_secs(10));
        s.apply_at(ShellMark::CommandEnd(Some(1)), p(5, 0), t0 + Duration::from_secs(12));
        assert_eq!(s.blocks[1].duration, Some(Duration::from_secs(2)));
    }

    /// Plegar un comando oculta su salida (no su encabezado); uno sin salida no se pliega.
    #[test]
    fn plegar_y_desplegar_un_comando() {
        let mut s = ShellState::default();
        let t0 = Instant::now();
        // Comando 1: prompt en 0, salida 1..=4. Comando 2: prompt en 5, sin salida.
        s.apply_at(ShellMark::PromptStart, p(0, 0), t0);
        s.apply_at(ShellMark::InputStart, p(0, 7), t0);
        s.command_sent_at(p(0, 9), None, t0);
        s.apply_at(ShellMark::CommandEnd(Some(0)), p(5, 0), t0);
        s.apply_at(ShellMark::PromptStart, p(5, 0), t0);
        s.apply_at(ShellMark::InputStart, p(5, 7), t0);
        s.command_sent_at(p(5, 9), None, t0);
        s.apply_at(ShellMark::CommandEnd(Some(0)), p(6, 0), t0);
        assert!(s.hidden().is_empty());

        assert_eq!(s.toggle_fold(0), Some(true));
        assert_eq!(s.hidden(), vec![(1, 4)]);
        assert_eq!(s.toggle_fold(5), None, "sin salida no hay nada que plegar");
        assert_eq!(s.toggle_fold(3), None, "no es el comienzo de un bloque");
        assert_eq!(s.toggle_fold(0), Some(false));
        assert!(s.hidden().is_empty());

        s.set_all_folded(true);
        assert_eq!(s.hidden(), vec![(1, 4)]);
        s.set_all_folded(false);
        assert!(s.hidden().is_empty());
    }

    /// El comando que está corriendo: su primera línea y cuánto lleva.
    #[test]
    fn comando_en_curso() {
        let mut s = ShellState::default();
        let t0 = Instant::now();
        assert_eq!(s.running(t0), None);
        s.apply_at(ShellMark::PromptStart, p(2, 0), t0);
        s.apply_at(ShellMark::InputStart, p(2, 7), t0);
        s.command_sent_at(p(2, 9), None, t0);
        assert_eq!(
            s.running(t0 + Duration::from_secs(7)),
            Some((2, Duration::from_secs(7)))
        );
        s.apply_at(ShellMark::CommandEnd(Some(0)), p(4, 0), t0);
        assert_eq!(s.running(t0), None);
    }
}

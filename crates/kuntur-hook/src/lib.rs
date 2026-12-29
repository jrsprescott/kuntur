//! Puente entre los agentes y Kuntur: el evento compacto que mandan los hooks y la línea de estado
//! de Claude Code, el named pipe por el que viaja, el instalador de los ganchos y el guardarraíl de
//! comandos peligrosos (análisis puro en `guard`, ida y vuelta en `ask`). El binario
//! `kuntur-hook.exe` (en `main.rs`) es lo que invoca Claude Code; con un subcomando (`cli`, `ctl`) es
//! además la CLI para controlar Kuntur desde scripts y agentes (Fase 3).

pub mod ask;
pub mod cli;
pub mod ctl;
pub mod event;
pub mod guard;
pub mod install;
pub mod pipe;
pub mod source;

pub use event::{EventKind, GuardAsk, GuardReply, HookEvent, PromptCache, StatusLimits, decode};
#[cfg(windows)]
pub use pipe::PipeServer;
pub use pipe::{instances, pipe_name, send};

/// Variable con el nombre del pipe de la instancia de Kuntur que abrió la terminal.
pub const ENV_PIPE: &str = "KUNTUR_PIPE";
/// Variable con el identificador de la terminal (principal o acoplada) dentro de Kuntur.
pub const ENV_SESSION: &str = "KUNTUR_SESSION";
/// Variable con la ruta de `kuntur-hook.exe` en las terminales de Kuntur (para scripts:
/// `& $env:KUNTUR_CLI badge --text listo`).
pub const ENV_CLI: &str = "KUNTUR_CLI";

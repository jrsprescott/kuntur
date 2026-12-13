//! `tmux` mínimo para los *agent teams* de Claude Code en Windows (Fase 3).
//!
//! Claude Code, con `teammateMode` en `auto` o `tmux` y la variable `TMUX` presente, abre a cada
//! compañero en un panel nuevo de tmux: `split-window -P -F '#{pane_id}'`, luego `send-keys -t %N
//! '<comando>' Enter`, y para ordenar o cerrar `list-panes`, `select-pane`, `kill-pane`,
//! `display-message -p`… (ver `docs/agent-teams.md`). En Windows nativo no hay tmux
//! (anthropics/claude-code#24384): `kuntur-tmux.exe`, puesto primero en el PATH de las terminales de
//! Kuntur con el nombre `tmux.exe`, traduce esos subcomandos a pedidos a Kuntur por un named pipe, y
//! Kuntur abre cada panel como una pestaña agrupada bajo la del líder.
//!
//! Todo lo de aquí es lógica pura (sin E/S): el parseo de la línea de comando ([`command`]), los
//! formatos `#{…}` ([`format`]), los nombres de teclas de `send-keys` ([`keys`]), el protocolo con
//! Kuntur ([`protocol`]) y qué hacer con cada subcomando ([`plan`]).

pub mod command;
pub mod format;
pub mod keys;
pub mod plan;
pub mod protocol;

pub use command::{Command, Invocation, ParseError, Split, Target, parse};
pub use protocol::{Op, PaneInfo, Request, Response};

/// Versión que se informa con `tmux -V`. Claude Code exige una versión moderna (≥ 2.0; psmux falló
/// por informar "0.4"): se dice la de un tmux actual.
pub const VERSION: &str = "tmux 3.4";

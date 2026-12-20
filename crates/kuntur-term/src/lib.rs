//! Núcleo de terminal de Kuntur: PTY (`ConPTY` vía portable-pty) + emulador VT (`alacritty_terminal`).
//! No depende de la UI: la app dibuja a partir de [`Screen`].

pub mod agent_signal;
pub mod cwd;
pub mod emulator;
pub mod fold;
pub mod keys;
pub mod links;
pub mod mouse;
pub mod osc;
pub mod palette;
pub mod pane;
pub mod paste;
pub mod progress;
pub mod prompt_marks;
pub mod restore;
pub mod screen;
pub mod shell;
pub mod shells;
pub mod size;
pub mod transport;

pub use agent_signal::{AgentSignal, SignalState, parse_7501};
pub use cwd::{CwdScanner, OscEvent};
pub use emulator::{
    Emulator, EventSink, Highlight, InputLine, MODES_RESET, MOUSE_OFF, ScrollMap, SearchStatus, SelectionKind,
};
pub use keys::{InputSide, Key, KeyTarget, Mods, encode_key, encode_key_for, win32_input_mode_change};
pub use links::{Link, LinkKind, LinkSpan, link_at, links_in_row};
pub use mouse::{MouseAction, MouseButtonKind, MouseMode, MouseReport, MouseReporting, encode_mouse};
pub use osc::OscScanner;
pub use palette::{Palette, Rgb8};
pub use pane::{BlockText, Pane, PaneOptions};
pub use paste::paste_bytes;
pub use prompt_marks::{PromptMark, PromptMarks};
pub use screen::{CellView, CursorKind, Screen};
pub use shell::{AbsPoint, Block, ShellMark, ShellPhase, ShellState};
pub use size::GridSize;
pub use transport::{LocalPty, Transport};

// Tipos de alacritty que la UI necesita, sin depender de ese crate directamente.
pub use alacritty_terminal::index::Side;
pub use alacritty_terminal::term::TermMode;

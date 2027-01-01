//! Configuración de Kuntur: temas (`themes/*.toml`) y ajustes persistentes.

pub mod connections;
pub mod databases;
pub mod dirs;
pub mod mcp;
pub mod settings;

pub use connections::{ConnectionConfig, ConnectionError, parse_destination, parse_port};
pub use databases::{DatabaseConfig, DatabaseSource, ServerConfig};
pub mod theme;

pub use mcp::{CommandTarget, McpProfileConfig, McpServerConfig, McpTransport, PermissionMode, ShortcutCommand};

pub use settings::{
    AgentConfig, AgentResumeConfig, AutoSave, CloseAction, Density, EditorSettings, GlobalHotkey, GuardMode, Language,
    NotificationSettings, ProjectButton, SandboxSettings, SessionConfig, SessionTemplate, Settings, SidebarMode,
    TabStyle, UsagePlace, WindowEffect,
};
pub use theme::{Rgba8, SyntaxPalette, Theme, ThemeId, builtin};

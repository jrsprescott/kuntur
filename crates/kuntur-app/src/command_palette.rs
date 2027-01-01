//! Paleta de comandos (Ctrl+Shift+P), al estilo de Spotlight: "Comandos recientes" de la sesión
//! activa y "Acciones", con un solo filtro para los dos grupos. Sin GPUI: se prueba aparte; el
//! `Workspace` la dibuja (`workspace/palette_view.rs`) y ejecuta lo elegido.

use std::borrow::Cow;
use std::time::Duration;

use kuntur_config::ThemeId;

use crate::palette_actions::{Context as ActionContext, ItemKind};

/// Largo máximo del nombre de una sesión.
pub const MAX_NAME: usize = 40;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PaletteAction {
    NewSession,
    RenameSession,
    CloseSession,
    NextSession,
    PrevSession,
    ToggleDock,
    Theme(ThemeId),
    RailFull,
    RailIcons,
    PanelFiles,
    FontBigger,
    FontSmaller,
    FontReset,
    Usage,
    Working,
    /// 0.10.0: buscar en los chats de los agentes.
    SearchChats,
    CompareAgents,
    ExportUsage,
    EditPrices,
    /// Vuelve a leer los agentes extra de `config.toml` y busca los instalados.
    RefreshAgents,
    Audit,
    Database,
    ExportAudit,
    /// Abre el agente n de `PaletteState::agents` en la sesión activa.
    LaunchAgent(usize),
    /// Sesión nueva con el shell n de `PaletteState::shells`.
    NewSessionWith(usize),
    /// Abre el agente n en un `git worktree` nuevo, en una sesión nueva (F5b).
    LaunchInWorktree(usize),
    /// Pega la selección de la terminal principal en la acoplada, sin Enter (F5b).
    SendSelectionToDock,
    /// Pega el último comando que sugirió el agente de la sesión en la acoplada, sin Enter (F5b).
    SendSuggestion,
    /// Abre "Buscar en la salida" en la terminal con el teclado (Ctrl+Shift+F).
    FindInOutput,
    /// Copia la salida del último comando de la terminal con el teclado.
    CopyLastOutput,
    /// Pliega (`true`) o despliega la salida de todos los comandos de la terminal con el teclado.
    FoldAll(bool),
    /// Pega la salida del último comando en el agente de la sesión, sin Enter.
    SendLastOutputToAgent,
    /// Muestra qué se agregará a `~/.claude/settings.json` y lo instala si el usuario confirma (F5b).
    InstallClaudeHooks,
    Connections,
    NewConnection,
    Reconnect,
    /// Gestor de MCP de la sesión (F10).
    Mcp,
    /// Panel "Configuración" (ajustes v0.2).
    Settings,
    /// Vuelve a leer la IA local (ajustes v0.2.1).
    LocalAiRefresh,
    /// Vista general de las sesiones, como Mission Control (Ctrl+Shift+Espacio).
    Overview,
    /// Sirve la carpeta de la sesión en `http://127.0.0.1:<puerto>/` con recarga automática.
    ServeFolder,
    /// Detiene los servidores web que abrió Kuntur.
    StopWebServers,
    /// Bandeja de atención (Fase 2, Ctrl+Shift+I).
    Inbox,
    /// Guarda la sesión activa como plantilla (Fase 2).
    SaveTemplate,
    /// Configuración → Plantillas.
    EditTemplates,
    /// Abre una sesión con la plantilla n de `config.toml` (Fase 2).
    OpenTemplate(usize),
    /// Abre el agente n de `PaletteState::agents` en una sesión nueva en modo aislado (Fase 3).
    LaunchIsolated(usize),
    /// Quita las marcas del modo aislado de las carpetas que ya no se usan (Fase 3).
    UnmarkIsolated,
}

#[derive(Clone, Debug)]
pub struct PaletteItem {
    pub action: PaletteAction,
    pub label: Cow<'static, str>,
    pub shortcut: Option<&'static str>,
}

const fn item(action: PaletteAction, label: &'static str, shortcut: Option<&'static str>) -> PaletteItem {
    PaletteItem {
        action,
        label: Cow::Borrowed(label),
        shortcut,
    }
}

/// Las acciones fijas, en el orden en que se muestran (después van las de abrir cada agente instalado).
pub static ITEMS: [PaletteItem; 53] = [
    item(PaletteAction::NewSession, "Nueva sesión", Some("Ctrl+Shift+T")),
    item(
        PaletteAction::Overview,
        "Vista general de sesiones",
        Some("Ctrl+Shift+Espacio"),
    ),
    item(PaletteAction::Settings, "Configuración", Some("Ctrl+,")),
    item(PaletteAction::RenameSession, "Renombrar sesión", None),
    item(PaletteAction::CloseSession, "Cerrar sesión", Some("Ctrl+Shift+W")),
    item(PaletteAction::NextSession, "Siguiente sesión", Some("Ctrl+Tab")),
    item(PaletteAction::PrevSession, "Sesión anterior", Some("Ctrl+Shift+Tab")),
    item(
        PaletteAction::ToggleDock,
        "Terminal acoplada: mostrar/ocultar",
        Some("Ctrl+`"),
    ),
    item(PaletteAction::Theme(ThemeId::Grafito), "Tema: Grafito", None),
    item(PaletteAction::Theme(ThemeId::Nordico), "Tema: Nórdico", None),
    item(PaletteAction::Theme(ThemeId::Calido), "Tema: Cálido", None),
    item(PaletteAction::Theme(ThemeId::Claro), "Tema: Claro", None),
    item(PaletteAction::Theme(ThemeId::Aurora), "Tema: Aurora", None),
    item(PaletteAction::Theme(ThemeId::Duna), "Tema: Duna", None),
    item(PaletteAction::Theme(ThemeId::Bosque), "Tema: Bosque", None),
    item(PaletteAction::Theme(ThemeId::Bruma), "Tema: Bruma", None),
    item(PaletteAction::Theme(ThemeId::Blue), "Tema: Blue", None),
    item(PaletteAction::Theme(ThemeId::Dark), "Tema: Dark", None),
    item(PaletteAction::Theme(ThemeId::White), "Tema: White", None),
    item(PaletteAction::PanelFiles, "Panel: archivos", Some("Ctrl+Shift+E")),
    item(PaletteAction::RailFull, "Panel: completo", Some("Ctrl+Shift+B")),
    item(PaletteAction::RailIcons, "Panel: compacto", Some("Ctrl+Shift+B")),
    item(PaletteAction::FontBigger, "Fuente: más grande", Some("Ctrl+=")),
    item(PaletteAction::FontSmaller, "Fuente: más chica", Some("Ctrl+-")),
    item(PaletteAction::FontReset, "Fuente: restablecer", Some("Ctrl+0")),
    item(PaletteAction::Usage, "Uso de agentes", Some("Ctrl+Shift+U")),
    item(PaletteAction::Working, "Agentes trabajando", None),
    item(PaletteAction::SearchChats, "Buscar en mis chats", Some("Ctrl+Shift+S")),
    item(PaletteAction::CompareAgents, "Comparar agentes…", None),
    item(PaletteAction::ExportUsage, "Uso de agentes: exportar CSV", None),
    item(PaletteAction::EditPrices, "Uso de agentes: editar precios", None),
    item(PaletteAction::Audit, "Auditoría de comandos", Some("Ctrl+Shift+A")),
    item(PaletteAction::Database, "Bases de datos", Some("Ctrl+Shift+D")),
    item(PaletteAction::ExportAudit, "Auditoría: exportar CSV", None),
    item(PaletteAction::RefreshAgents, "Agentes: actualizar instalados", None),
    item(
        PaletteAction::LocalAiRefresh,
        "IA local: actualizar (LM Studio, Ollama…)",
        None,
    ),
    item(
        PaletteAction::SendSelectionToDock,
        "Terminal: enviar selección a la acoplada",
        None,
    ),
    item(
        PaletteAction::FindInOutput,
        "Terminal: buscar en la salida",
        Some("Ctrl+Shift+F"),
    ),
    item(
        PaletteAction::CopyLastOutput,
        "Terminal: copiar la salida del último comando",
        None,
    ),
    item(
        PaletteAction::FoldAll(true),
        "Terminal: plegar todos los comandos",
        None,
    ),
    item(
        PaletteAction::FoldAll(false),
        "Terminal: desplegar todos los comandos",
        None,
    ),
    item(
        PaletteAction::SendLastOutputToAgent,
        "Terminal: enviar la salida del último comando al agente",
        None,
    ),
    item(
        PaletteAction::SendSuggestion,
        "Terminal: enviar el comando sugerido a la acoplada",
        None,
    ),
    item(
        PaletteAction::InstallClaudeHooks,
        "Claude Code: instalar ganchos de Kuntur",
        None,
    ),
    item(PaletteAction::Connections, "Conexiones SSH", Some("Ctrl+Shift+O")),
    item(PaletteAction::NewConnection, "Conexiones SSH: nueva", None),
    item(
        PaletteAction::Reconnect,
        "Sesión remota: reconectar",
        Some("Ctrl+Shift+R"),
    ),
    item(
        PaletteAction::Mcp,
        "MCP: servidores, perfiles y comandos de la sesión",
        Some("Ctrl+Shift+M"),
    ),
    item(
        PaletteAction::ServeFolder,
        "Servidor web: servir la carpeta de la sesión (recarga automática)",
        None,
    ),
    item(PaletteAction::StopWebServers, "Servidor web: detener", None),
    item(PaletteAction::Inbox, "Bandeja de atención", Some("Ctrl+Shift+I")),
    item(
        PaletteAction::SaveTemplate,
        "Plantillas: guardar la sesión como plantilla",
        None,
    ),
    item(PaletteAction::EditTemplates, "Plantillas: editar", None),
];

/// Minúsculas y sin tildes; la puntuación cuenta como espacio.
fn normalize(s: &str) -> String {
    s.chars()
        .flat_map(char::to_lowercase)
        .map(|c| match c {
            'á' | 'à' | 'ä' | 'â' => 'a',
            'é' | 'è' | 'ë' | 'ê' => 'e',
            'í' | 'ì' | 'ï' | 'î' => 'i',
            'ó' | 'ò' | 'ö' | 'ô' => 'o',
            'ú' | 'ù' | 'ü' | 'û' => 'u',
            'ñ' => 'n',
            c if c.is_alphanumeric() || c == '+' || c == '-' || c == '=' => c,
            _ => ' ',
        })
        .collect()
}

/// ¿`label` coincide con lo escrito? Sin distinguir mayúsculas ni tildes; cada palabra de la
/// consulta debe aparecer en la etiqueta ("tema blu" → "Tema: Blue").
pub fn matches(query: &str, label: &str) -> bool {
    let label = normalize(label);
    normalize(query).split_whitespace().all(|w| label.contains(w))
}

/// Un comando terminado de la sesión activa ("Comandos recientes").
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RecentCommand {
    pub command: String,
    /// Código de salida (`None` si el shell no lo informó).
    pub exit: Option<i32>,
    /// Cuánto tardó.
    pub duration: Option<Duration>,
}

/// Comandos recientes que se muestran como máximo (el filtro busca en todos).
pub const MAX_RECENT: usize = 6;

/// Una sesión abierta (Fase 2: se busca desde la paleta).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PaletteSession {
    pub id: u64,
    /// Lo que muestra su pestaña.
    pub label: String,
    /// Carpeta local actual, si se conoce.
    pub dir: Option<String>,
}

/// Una carpeta favorita o reciente (Fase 2: se busca desde la paleta).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PaletteFolder {
    pub path: String,
    pub favorite: bool,
}

/// Un archivo de la carpeta de la sesión activa (0.6.0: abrir rápido desde la paleta).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PaletteFile {
    /// Ruta relativa a la carpeta, con `/`.
    pub rel: String,
    /// Ruta completa.
    pub path: String,
}

/// Sesiones y carpetas que se muestran como máximo (solo al buscar).
pub const MAX_FOUND: usize = 6;
/// Archivos que se muestran como máximo (solo al buscar).
pub const MAX_FILES_FOUND: usize = 8;

/// Grupos de la lista, en el orden en que se muestran.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PaletteGroup {
    Recent,
    Sessions,
    Files,
    Folders,
    Actions,
}

/// Una fila de la lista.
#[derive(Clone, Copy, Debug)]
pub enum PaletteEntry<'a> {
    Recent(&'a RecentCommand),
    Session(&'a PaletteSession),
    Folder(&'a PaletteFolder),
    File(&'a PaletteFile),
    Action(&'a PaletteItem),
}

impl PaletteEntry<'_> {
    /// Tipo del elemento (para su pie y sus acciones, ver `palette_actions`).
    pub fn kind(&self) -> ItemKind {
        match self {
            PaletteEntry::Recent(_) => ItemKind::Recent,
            PaletteEntry::Session(_) => ItemKind::Session,
            PaletteEntry::Folder(_) => ItemKind::Folder,
            PaletteEntry::File(_) => ItemKind::File,
            PaletteEntry::Action(i) if matches!(i.action, PaletteAction::OpenTemplate(_)) => ItemKind::Template,
            PaletteEntry::Action(_) => ItemKind::Action,
        }
    }

    /// Lo que hace falta saber del elemento para armar sus acciones.
    pub fn context(&self) -> ActionContext {
        match self {
            PaletteEntry::Session(s) => ActionContext {
                has_dir: s.dir.is_some(),
                ..ActionContext::default()
            },
            PaletteEntry::Folder(f) => ActionContext {
                has_dir: true,
                favorite: f.favorite,
            },
            _ => ActionContext::default(),
        }
    }
}

/// Lo elegido: volver a correr (o pegar) un comando, ejecutar una acción, ir a una sesión o abrir
/// una carpeta.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PaletteChoice {
    Command(String),
    Action(PaletteAction),
    Session(u64),
    Folder(String),
    File(String),
}

/// Detalle a la derecha de un comando reciente: "0,1 s" si salió bien; "código 1 · 0,1 s" si falló.
/// `duration` ya viene formateada.
pub fn recent_meta(exit: Option<i32>, duration: Option<&str>) -> String {
    let code = exit.filter(|&c| c != 0).map(|c| format!("código {c}"));
    [code.as_deref(), duration]
        .into_iter()
        .flatten()
        .collect::<Vec<_>>()
        .join(" · ")
}

/// Qué hace el campo de texto: filtrar acciones o escribir el nombre nuevo de una sesión.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PaletteMode {
    Search,
    Rename { id: u64, current: String },
}

/// Estado de la paleta abierta.
#[derive(Clone, Debug)]
pub struct PaletteState {
    pub mode: PaletteMode,
    pub query: String,
    pub selected: usize,
    /// El texto es el nombre actual "seleccionado": lo primero que se escribe lo reemplaza.
    pub replace_on_type: bool,
    /// Ids de los agentes instalados cuando se abrió la paleta ("Agentes: abrir …").
    pub agents: Vec<String>,
    /// Líneas de comando de los shells instalados ("Nueva sesión: …").
    pub shells: Vec<String>,
    /// Acciones de abrir cada agente y cada shell.
    extra: Vec<PaletteItem>,
    /// Comandos terminados de la sesión activa, del más nuevo al más viejo, sin repetidos.
    recent: Vec<RecentCommand>,
    /// Sesiones abiertas y carpetas (favoritas primero): se muestran al buscar (Fase 2).
    sessions: Vec<PaletteSession>,
    folders: Vec<PaletteFolder>,
    /// Archivos de la carpeta de la sesión activa (llegan en segundo plano).
    pub files: Vec<PaletteFile>,
    /// Panel de acciones (Ctrl+K) abierto sobre el elemento elegido, con su fila elegida.
    pub actions: Option<usize>,
}

impl Default for PaletteState {
    fn default() -> Self {
        Self::new()
    }
}

impl PaletteState {
    pub fn new() -> Self {
        Self {
            mode: PaletteMode::Search,
            query: String::new(),
            selected: 0,
            replace_on_type: false,
            agents: Vec::new(),
            shells: Vec::new(),
            extra: Vec::new(),
            recent: Vec::new(),
            sessions: Vec::new(),
            files: Vec::new(),
            folders: Vec::new(),
            actions: None,
        }
    }

    /// Agrega las sesiones abiertas (se buscan por lo que muestra su pestaña y su carpeta).
    #[must_use]
    pub fn with_sessions(mut self, sessions: Vec<PaletteSession>) -> Self {
        self.sessions = sessions;
        self
    }

    /// Agrega las carpetas favoritas y recientes, sin repetidas.
    #[must_use]
    pub fn with_folders(mut self, folders: Vec<PaletteFolder>) -> Self {
        let mut seen = std::collections::HashSet::new();
        self.folders = folders
            .into_iter()
            .filter(|f| seen.insert(f.path.trim_end_matches(['\\', '/']).to_lowercase()))
            .collect();
        self
    }

    /// Agrega "Plantilla: <nombre>" por cada plantilla (en el orden de `config.toml`).
    #[must_use]
    pub fn with_templates(mut self, names: &[String], prefix: &str) -> Self {
        self.extra.extend(names.iter().enumerate().map(|(i, name)| PaletteItem {
            action: PaletteAction::OpenTemplate(i),
            label: Cow::Owned(format!("{prefix}: {name}")),
            shortcut: None,
        }));
        self
    }

    /// Sesiones que coinciden con lo escrito (solo buscando; como mucho [`MAX_FOUND`]).
    pub fn filtered_sessions(&self) -> Vec<&PaletteSession> {
        if self.mode != PaletteMode::Search || self.query.trim().is_empty() {
            return Vec::new();
        }
        self.sessions
            .iter()
            .filter(|s| {
                matches(
                    &self.query,
                    &format!("{} {}", s.label, s.dir.as_deref().unwrap_or_default()),
                )
            })
            .take(MAX_FOUND)
            .collect()
    }

    /// Carpetas que coinciden con lo escrito (solo buscando; como mucho [`MAX_FOUND`]).
    /// Archivos que coinciden con lo escrito: primero los que tienen todo en el nombre, después los
    /// que lo tienen en la ruta; los de ruta más corta antes.
    pub fn filtered_files(&self) -> Vec<&PaletteFile> {
        if self.mode != PaletteMode::Search || self.query.trim().len() < 2 {
            return Vec::new();
        }
        let mut found: Vec<(bool, usize, &PaletteFile)> = self
            .files
            .iter()
            .filter(|f| matches(&self.query, &f.rel))
            .map(|f| {
                let name = f.rel.rsplit('/').next().unwrap_or(&f.rel);
                (!matches(&self.query, name), f.rel.len(), f)
            })
            .collect();
        found.sort_by_key(|&(in_path, len, _)| (in_path, len));
        found.into_iter().take(MAX_FILES_FOUND).map(|(_, _, f)| f).collect()
    }

    pub fn filtered_folders(&self) -> Vec<&PaletteFolder> {
        if self.mode != PaletteMode::Search || self.query.trim().is_empty() {
            return Vec::new();
        }
        self.folders
            .iter()
            .filter(|f| matches(&self.query, &f.path))
            .take(MAX_FOUND)
            .collect()
    }

    /// La fila elegida.
    pub fn selected_entry(&self) -> Option<PaletteEntry<'_>> {
        self.entries().get(self.selected).copied()
    }

    /// Abre o cierra el panel de acciones (Ctrl+K) del elemento elegido.
    pub fn toggle_actions(&mut self) {
        self.actions = match self.actions {
            Some(_) => None,
            None => self.selected_entry().map(|_| 0),
        };
    }

    /// Mueve la fila elegida del panel de acciones (que tiene `n` filas), dando la vuelta.
    pub fn step_actions(&mut self, n: usize, forward: bool) {
        if let Some(i) = self.actions.as_mut()
            && n > 0
        {
            *i = if forward { (*i + 1) % n } else { (*i + n - 1) % n };
        }
    }

    /// Agrega los comandos recientes (del más nuevo al más viejo): sin vacíos y, si uno se repite,
    /// solo su vez más nueva.
    #[must_use]
    pub fn with_recent(mut self, recent: Vec<RecentCommand>) -> Self {
        let mut seen = std::collections::HashSet::new();
        self.recent = recent
            .into_iter()
            .filter_map(|mut r| {
                r.command = r.command.trim().to_string();
                (!r.command.is_empty() && seen.insert(r.command.clone())).then_some(r)
            })
            .collect();
        self
    }

    /// Agrega "Nueva sesión: <shell>" por cada shell instalado (`(nombre, línea de comando)`).
    #[must_use]
    pub fn with_shells(mut self, shells: Vec<(String, String)>) -> Self {
        self.extra
            .extend(shells.iter().enumerate().map(|(i, (label, _))| PaletteItem {
                action: PaletteAction::NewSessionWith(i),
                label: Cow::Owned(format!("Nueva sesión: {label}")),
                shortcut: None,
            }));
        self.shells = shells.into_iter().map(|(_, command)| command).collect();
        self
    }

    /// Paleta con "Agentes: abrir <nombre>" (y "… en un worktree nuevo") para cada agente instalado
    /// (`(id, nombre)`).
    pub fn with_agents(agents: Vec<(String, String)>) -> Self {
        let mut p = Self::new();
        let launch = agents.iter().enumerate().map(|(i, (_, name))| PaletteItem {
            action: PaletteAction::LaunchAgent(i),
            label: Cow::Owned(format!("Agentes: abrir {name}")),
            shortcut: None,
        });
        let worktree = agents.iter().enumerate().map(|(i, (_, name))| PaletteItem {
            action: PaletteAction::LaunchInWorktree(i),
            label: Cow::Owned(format!("Agentes: abrir {name} en un worktree nuevo")),
            shortcut: None,
        });
        p.extra = launch.chain(worktree).collect();
        p.agents = agents.into_iter().map(|(id, _)| id).collect();
        p
    }

    /// Modo aislado (Fase 3; `None` = apagado, no agrega nada): "Agentes: abrir <nombre> aislado"
    /// para cada agente de [`Self::with_agents`] (`names`, en el mismo orden) y "quitar las marcas".
    #[must_use]
    pub fn with_isolated(mut self, names: Option<&[String]>) -> Self {
        let Some(names) = names else {
            return self;
        };
        self.extra.extend(names.iter().enumerate().map(|(i, name)| PaletteItem {
            action: PaletteAction::LaunchIsolated(i),
            label: Cow::Owned(format!("Agentes: abrir {name} aislado (experimental)")),
            shortcut: None,
        }));
        self.extra.push(PaletteItem {
            action: PaletteAction::UnmarkIsolated,
            label: Cow::Borrowed("Aislamiento: quitar las marcas de las carpetas"),
            shortcut: None,
        });
        self
    }

    /// Acciones que coinciden con lo escrito (vacío en modo renombrar).
    pub fn filtered(&self) -> Vec<&PaletteItem> {
        match self.mode {
            PaletteMode::Search => ITEMS
                .iter()
                .chain(&self.extra)
                .filter(|i| matches(&self.query, &i.label))
                .collect(),
            PaletteMode::Rename { .. } => Vec::new(),
        }
    }

    /// Comandos recientes que coinciden con lo escrito (como mucho [`MAX_RECENT`]; vacío en modo
    /// renombrar).
    pub fn filtered_recent(&self) -> Vec<&RecentCommand> {
        match self.mode {
            PaletteMode::Search => self
                .recent
                .iter()
                .filter(|r| matches(&self.query, &r.command))
                .take(MAX_RECENT)
                .collect(),
            PaletteMode::Rename { .. } => Vec::new(),
        }
    }

    /// Todas las filas, en orden: comandos recientes, sesiones, carpetas y acciones.
    pub fn entries(&self) -> Vec<PaletteEntry<'_>> {
        self.filtered_recent()
            .into_iter()
            .map(PaletteEntry::Recent)
            .chain(self.filtered_sessions().into_iter().map(PaletteEntry::Session))
            .chain(self.filtered_files().into_iter().map(PaletteEntry::File))
            .chain(self.filtered_folders().into_iter().map(PaletteEntry::Folder))
            .chain(self.filtered().into_iter().map(PaletteEntry::Action))
            .collect()
    }

    /// Grupos con filas y cuántas tiene cada uno (los vacíos no se muestran).
    pub fn sections(&self) -> Vec<(PaletteGroup, usize)> {
        [
            (PaletteGroup::Recent, self.filtered_recent().len()),
            (PaletteGroup::Sessions, self.filtered_sessions().len()),
            (PaletteGroup::Files, self.filtered_files().len()),
            (PaletteGroup::Folders, self.filtered_folders().len()),
            (PaletteGroup::Actions, self.filtered().len()),
        ]
        .into_iter()
        .filter(|&(_, n)| n > 0)
        .collect()
    }

    /// Lugar de la fila `entry` entre los hijos de la lista, contando los títulos de grupo que van
    /// antes (para llevarla a la vista al moverse con el teclado).
    pub fn row_position(&self, entry: usize) -> usize {
        let mut first = 0;
        let mut headers = 0;
        for (_, n) in self.sections() {
            headers += 1;
            if entry < first + n {
                break;
            }
            first += n;
        }
        entry + headers
    }

    pub fn selected_choice(&self) -> Option<PaletteChoice> {
        self.entries().get(self.selected).map(|e| match e {
            PaletteEntry::Recent(r) => PaletteChoice::Command(r.command.clone()),
            PaletteEntry::Session(s) => PaletteChoice::Session(s.id),
            PaletteEntry::Folder(f) => PaletteChoice::Folder(f.path.clone()),
            PaletteEntry::File(f) => PaletteChoice::File(f.path.clone()),
            PaletteEntry::Action(i) => PaletteChoice::Action(i.action),
        })
    }

    /// La acción elegida (`None` si lo elegido es un comando reciente). La app usa
    /// [`Self::selected_choice`]; esta es la forma corta de las pruebas.
    #[cfg(test)]
    pub fn selected_action(&self) -> Option<PaletteAction> {
        match self.selected_choice()? {
            PaletteChoice::Action(a) => Some(a),
            _ => None,
        }
    }

    /// Agrega texto escrito o pegado (solo la primera línea, sin caracteres de control).
    pub fn insert(&mut self, text: &str) {
        if std::mem::take(&mut self.replace_on_type) {
            self.query.clear();
        }
        let line = text.lines().next().unwrap_or("");
        for c in line.chars().filter(|c| !c.is_control()) {
            if matches!(self.mode, PaletteMode::Rename { .. }) && self.query.chars().count() >= MAX_NAME {
                break;
            }
            self.query.push(c);
        }
        self.selected = 0;
        self.actions = None;
    }

    pub fn backspace(&mut self) {
        if std::mem::take(&mut self.replace_on_type) {
            self.query.clear();
        } else {
            self.query.pop();
        }
        self.selected = 0;
        self.actions = None;
    }

    pub fn clear(&mut self) {
        self.query.clear();
        self.replace_on_type = false;
        self.selected = 0;
        self.actions = None;
    }

    pub fn select_next(&mut self) {
        self.actions = None;
        let n = self.entries().len();
        if n > 0 {
            self.selected = (self.selected + 1) % n;
        }
    }

    pub fn select_prev(&mut self) {
        self.actions = None;
        let n = self.entries().len();
        if n > 0 {
            self.selected = (self.selected + n - 1) % n;
        }
    }

    /// Pasa al modo renombrar: el campo arranca con el nombre actual, listo para reemplazarlo.
    pub fn start_rename(&mut self, id: u64, current: &str) {
        self.mode = PaletteMode::Rename {
            id,
            current: current.to_string(),
        };
        self.query = current.to_string();
        self.replace_on_type = true;
        self.selected = 0;
        self.actions = None;
    }

    /// Nombre listo para guardar: sin espacios sobrantes; `None` si quedó vacío.
    pub fn rename_value(&self) -> Option<String> {
        let name = self.query.trim();
        (!name.is_empty()).then(|| name.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn consulta_vacia_coincide_con_todo() {
        assert!(matches("", "Nueva sesión"));
        assert!(matches("   ", "Tema: Blue"));
    }

    #[test]
    fn sin_mayusculas_ni_tildes() {
        assert!(matches("fuente", "Fuente: más grande"));
        assert!(matches("MAS GRANDE", "Fuente: más grande"));
        assert!(matches("sesion", "Nueva sesión"));
        assert!(matches("íconos", "Riel: solo íconos"));
        assert!(matches("iconos", "Riel: solo íconos"));
    }

    #[test]
    fn cada_palabra_debe_aparecer() {
        assert!(matches("tema blu", "Tema: Blue"));
        assert!(matches("blu tema", "Tema: Blue"));
        assert!(!matches("tema white", "Tema: Blue"));
        assert!(!matches("zzz", "Nueva sesión"));
    }

    #[test]
    fn filtra_y_navega_dando_la_vuelta() {
        let mut p = PaletteState::new();
        assert_eq!(p.filtered().len(), ITEMS.len());
        p.insert("tema");
        assert_eq!(p.filtered().len(), ThemeId::ALL.len());
        assert_eq!(p.selected_action(), Some(PaletteAction::Theme(ThemeId::Grafito)));
        p.select_prev();
        assert_eq!(p.selected_action(), Some(PaletteAction::Theme(ThemeId::White)));
        p.select_next();
        assert_eq!(p.selected_action(), Some(PaletteAction::Theme(ThemeId::Grafito)));
        p.insert(" whi");
        assert_eq!(p.selected_action(), Some(PaletteAction::Theme(ThemeId::White)));
        p.insert("zzz");
        assert_eq!(p.selected_action(), None);
        p.select_next();
        assert_eq!(p.selected, 0);
        p.clear();
        assert_eq!(p.filtered().len(), ITEMS.len());
    }

    #[test]
    fn la_terminal_acoplada_se_encuentra() {
        let mut p = PaletteState::new();
        p.insert("acoplada");
        assert_eq!(p.selected_action(), Some(PaletteAction::ToggleDock));
        p.clear();
        p.insert("terminal ocultar");
        assert_eq!(p.selected_action(), Some(PaletteAction::ToggleDock));
    }

    #[test]
    fn nueva_sesion_con_cada_shell() {
        let mut p = PaletteState::new().with_shells(vec![
            ("PowerShell 7".into(), "pwsh.exe".into()),
            ("WSL: Debian".into(), "wsl.exe -d Debian".into()),
        ]);
        assert_eq!(p.filtered().len(), ITEMS.len() + 2);
        p.insert("nueva sesion debian");
        assert_eq!(p.selected_action(), Some(PaletteAction::NewSessionWith(1)));
        assert_eq!(p.shells[1], "wsl.exe -d Debian");
    }

    #[test]
    fn abrir_agentes_instalados() {
        let mut p = PaletteState::with_agents(vec![
            ("claude".into(), "Claude Code".into()),
            ("extra:aider".into(), "Aider".into()),
        ]);
        assert_eq!(p.filtered().len(), ITEMS.len() + 4);
        p.insert("abrir aider");
        assert_eq!(p.selected_action(), Some(PaletteAction::LaunchAgent(1)));
        p.clear();
        p.insert("worktree claude");
        assert_eq!(p.selected_action(), Some(PaletteAction::LaunchInWorktree(0)));
        p.clear();
        p.insert("ganchos");
        assert_eq!(p.selected_action(), Some(PaletteAction::InstallClaudeHooks));
        p.clear();
        p.insert("enviar seleccion");
        assert_eq!(p.selected_action(), Some(PaletteAction::SendSelectionToDock));
        assert_eq!(p.agents[1], "extra:aider");
        p.clear();
        p.insert("agentes actualizar");
        assert_eq!(p.selected_action(), Some(PaletteAction::RefreshAgents));
        p.clear();
        p.insert("auditoria");
        assert_eq!(p.selected_action(), Some(PaletteAction::Audit));
    }

    #[test]
    fn conexiones_y_reconectar_se_encuentran() {
        let mut p = PaletteState::new();
        p.insert("ssh");
        assert_eq!(p.selected_action(), Some(PaletteAction::Connections));
        p.clear();
        p.insert("nueva conexion");
        assert_eq!(p.selected_action(), Some(PaletteAction::NewConnection));
        p.clear();
        p.insert("reconectar");
        assert_eq!(p.selected_action(), Some(PaletteAction::Reconnect));
    }

    #[test]
    fn renombrar_en_el_mismo_campo() {
        let mut p = PaletteState::new();
        p.insert("renom");
        assert_eq!(p.selected_action(), Some(PaletteAction::RenameSession));
        p.start_rename(7, "PowerShell");
        assert_eq!(p.query, "PowerShell");
        assert_eq!(p.rename_value().as_deref(), Some("PowerShell"));
        assert!(p.filtered().is_empty());
        // Lo primero que se escribe reemplaza el nombre actual.
        p.insert("  web\nsegunda línea");
        assert_eq!(p.rename_value().as_deref(), Some("web"));
        p.insert("-api");
        assert_eq!(p.rename_value().as_deref(), Some("web-api"));
        p.insert(&"x".repeat(100));
        assert_eq!(p.query.chars().count(), MAX_NAME);
    }

    fn rc(command: &str, exit: Option<i32>) -> RecentCommand {
        RecentCommand {
            command: command.into(),
            exit,
            duration: None,
        }
    }

    #[test]
    fn recientes_primero_y_despues_las_acciones() {
        let p = PaletteState::new().with_recent(vec![rc("git status", Some(0)), rc("cargo test", Some(101))]);
        assert_eq!(p.entries().len(), 2 + ITEMS.len());
        assert_eq!(
            p.sections(),
            vec![(PaletteGroup::Recent, 2), (PaletteGroup::Actions, ITEMS.len())]
        );
        assert_eq!(p.selected_choice(), Some(PaletteChoice::Command("git status".into())));
        assert_eq!(p.selected_action(), None, "lo elegido es un comando, no una acción");
    }

    #[test]
    fn recientes_sin_repetidos_ni_vacios() {
        let p = PaletteState::new().with_recent(vec![
            rc("git status", Some(0)),
            rc("   ", None),
            rc("ls", Some(0)),
            rc(" git status ", Some(1)),
        ]);
        let cmds: Vec<&str> = p.filtered_recent().iter().map(|r| r.command.as_str()).collect();
        assert_eq!(cmds, ["git status", "ls"]);
        // Queda la vez más nueva (la primera de la lista).
        assert_eq!(p.filtered_recent()[0].exit, Some(0));
    }

    #[test]
    fn como_mucho_max_recent_comandos() {
        let many = (0..20).map(|i| rc(&format!("echo {i}"), Some(0))).collect();
        let mut p = PaletteState::new().with_recent(many);
        assert_eq!(p.filtered_recent().len(), MAX_RECENT);
        assert_eq!(p.filtered_recent()[0].command, "echo 0");
        // Filtrando se buscan en todos, no solo en los que se ven sin filtro.
        p.insert("echo 17");
        assert_eq!(p.selected_choice(), Some(PaletteChoice::Command("echo 17".into())));
    }

    #[test]
    fn el_filtro_vale_para_los_dos_grupos() {
        let mut p = PaletteState::new().with_recent(vec![rc("git status", Some(0)), rc("cargo build", Some(0))]);
        p.insert("sesion");
        assert!(p.filtered_recent().is_empty());
        assert_eq!(p.sections().first().map(|s| s.0), Some(PaletteGroup::Actions));
        assert_eq!(p.selected_action(), Some(PaletteAction::NewSession));
        p.clear();
        p.insert("CARGO");
        assert_eq!(p.sections(), vec![(PaletteGroup::Recent, 1)]);
        assert_eq!(p.selected_choice(), Some(PaletteChoice::Command("cargo build".into())));
    }

    #[test]
    fn navegar_cruza_los_grupos_dando_la_vuelta() {
        let mut p = PaletteState::new().with_recent(vec![rc("git status", Some(0)), rc("ls", Some(0))]);
        p.select_prev();
        assert_eq!(p.selected, ITEMS.len() + 1, "de la primera fila a la última acción");
        p.select_next();
        assert_eq!(p.selected_choice(), Some(PaletteChoice::Command("git status".into())));
        p.select_next();
        p.select_next();
        assert_eq!(p.selected_action(), Some(PaletteAction::NewSession));
    }

    #[test]
    fn posicion_en_la_lista_cuenta_los_titulos() {
        let p = PaletteState::new().with_recent(vec![rc("git status", Some(0)), rc("ls", Some(0))]);
        // 0: "Comandos recientes", 1-2: comandos, 3: "Acciones", 4…: acciones.
        assert_eq!(p.row_position(0), 1);
        assert_eq!(p.row_position(1), 2);
        assert_eq!(p.row_position(2), 4);
        assert_eq!(PaletteState::new().row_position(0), 1);
    }

    #[test]
    fn detalle_de_un_comando_reciente() {
        assert_eq!(recent_meta(Some(0), Some("0,1 s")), "0,1 s");
        assert_eq!(recent_meta(Some(1), Some("2,5 s")), "código 1 · 2,5 s");
        assert_eq!(recent_meta(Some(2), None), "código 2");
        assert_eq!(recent_meta(None, None), "");
    }

    #[test]
    fn renombrar_no_muestra_recientes() {
        let mut p = PaletteState::new().with_recent(vec![rc("git status", Some(0))]);
        p.start_rename(1, "web");
        assert!(p.entries().is_empty());
        assert!(p.sections().is_empty());
        assert_eq!(p.selected_choice(), None);
    }

    #[test]
    fn la_vista_general_se_encuentra() {
        let mut p = PaletteState::new();
        p.insert("vista general");
        assert_eq!(p.selected_action(), Some(PaletteAction::Overview));
    }

    #[test]
    fn plegar_y_desplegar_todos_los_comandos() {
        let mut p = PaletteState::new();
        p.insert("plegar todos");
        assert_eq!(p.selected_action(), Some(PaletteAction::FoldAll(true)));
        let mut p = PaletteState::new();
        p.insert("desplegar todos");
        assert_eq!(p.selected_action(), Some(PaletteAction::FoldAll(false)));
    }

    #[test]
    fn borrar_el_nombre_propuesto_lo_vacia_de_una_vez() {
        let mut p = PaletteState::new();
        p.start_rename(1, "PowerShell 2");
        p.backspace();
        assert_eq!(p.rename_value(), None);
        p.insert("web");
        p.backspace();
        assert_eq!(p.query, "we");
    }

    fn sesiones_y_carpetas() -> PaletteState {
        PaletteState::new()
            .with_recent(vec![rc("cargo test", Some(0))])
            .with_sessions(vec![
                PaletteSession {
                    id: 7,
                    label: "api".into(),
                    dir: Some(r"C:\proy\api".into()),
                },
                PaletteSession {
                    id: 8,
                    label: "web".into(),
                    dir: None,
                },
            ])
            .with_folders(vec![
                PaletteFolder {
                    path: r"C:\proy\api".into(),
                    favorite: true,
                },
                PaletteFolder {
                    path: r"C:\proy\api\".into(),
                    favorite: false,
                },
                PaletteFolder {
                    path: r"C:\proy\blog".into(),
                    favorite: false,
                },
            ])
    }

    #[test]
    fn sesiones_y_carpetas_solo_al_buscar() {
        let mut p = sesiones_y_carpetas();
        assert!(p.filtered_sessions().is_empty());
        assert!(p.filtered_folders().is_empty());
        assert_eq!(p.sections()[0], (PaletteGroup::Recent, 1));
        p.insert("api");
        let groups: Vec<PaletteGroup> = p.sections().into_iter().map(|(g, _)| g).collect();
        assert_eq!(groups[..2], [PaletteGroup::Sessions, PaletteGroup::Folders]);
        // La carpeta repetida (con barra final) aparece una sola vez.
        assert_eq!(p.filtered_folders().len(), 1);
        assert_eq!(p.selected_choice(), Some(PaletteChoice::Session(7)));
        p.select_next();
        assert_eq!(p.selected_choice(), Some(PaletteChoice::Folder(r"C:\proy\api".into())));
        assert_eq!(p.selected_entry().map(|e| e.kind()), Some(ItemKind::Folder));
        assert!(p.selected_entry().is_some_and(|e| e.context().favorite));
    }

    #[test]
    fn modo_aislado_en_la_paleta() {
        let agents = vec![("claude".to_string(), "Claude Code".to_string())];
        let names = vec!["Claude Code".to_string()];
        // Apagado: nada nuevo.
        let off = PaletteState::with_agents(agents.clone()).with_isolated(None);
        assert!(!off.filtered().iter().any(|i| i.label.contains("aislad")));
        let mut p = PaletteState::with_agents(agents).with_isolated(Some(&names));
        p.insert("claude aislado");
        assert_eq!(p.selected_action(), Some(PaletteAction::LaunchIsolated(0)));
        p.query.clear();
        p.insert("quitar las marcas");
        assert_eq!(p.selected_action(), Some(PaletteAction::UnmarkIsolated));
    }

    #[test]
    fn plantillas_en_la_paleta() {
        let mut p = PaletteState::new().with_templates(&["API con Claude".into()], "Plantilla");
        p.insert("plantilla api");
        assert_eq!(p.selected_action(), Some(PaletteAction::OpenTemplate(0)));
        assert_eq!(p.selected_entry().map(|e| e.kind()), Some(ItemKind::Template));
    }

    #[test]
    fn panel_de_acciones_se_abre_y_se_cierra_al_moverse() {
        let mut p = sesiones_y_carpetas();
        assert_eq!(p.selected_entry().map(|e| e.kind()), Some(ItemKind::Recent));
        p.toggle_actions();
        assert_eq!(p.actions, Some(0));
        p.step_actions(4, false);
        assert_eq!(p.actions, Some(3));
        p.step_actions(4, true);
        assert_eq!(p.actions, Some(0));
        p.toggle_actions();
        assert_eq!(p.actions, None);
        p.toggle_actions();
        p.select_next();
        assert_eq!(p.actions, None, "moverse cierra el panel");
        p.toggle_actions();
        p.insert("x");
        assert_eq!(p.actions, None, "escribir cierra el panel");
    }

    #[test]
    fn la_bandeja_se_encuentra() {
        let mut p = PaletteState::new();
        p.insert("bandeja");
        assert_eq!(p.selected_action(), Some(PaletteAction::Inbox));
    }
}

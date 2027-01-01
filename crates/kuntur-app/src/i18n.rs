//! Textos de la interfaz en español e inglés (ajustes v0.2).
//!
//! Cada texto es una variante de [`T`] con su par (español, inglés): agregar uno obliga a escribir
//! las dos traducciones. El idioma en uso es global (lo fija `Workspace` al arrancar y al cambiarlo
//! en Configuración), así el dibujo solo llama `t(T::Algo)`.
//!
//! Por ahora se traducen Configuración, el árbol de archivos y su menú; el resto de la app se pasa
//! por partes.

use std::sync::atomic::{AtomicU8, Ordering};

use kuntur_config::Language;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Lang {
    Es,
    En,
}

static CURRENT: AtomicU8 = AtomicU8::new(0);

/// Fija el idioma de la interfaz.
pub fn set(lang: Lang) {
    CURRENT.store(lang as u8, Ordering::Relaxed);
}

pub fn current() -> Lang {
    if CURRENT.load(Ordering::Relaxed) == Lang::En as u8 {
        Lang::En
    } else {
        Lang::Es
    }
}

/// Idioma efectivo: el elegido o, en "automático", el del sistema (`system`, por ejemplo "es-PE",
/// "en_US.UTF-8"). Español si empieza con "es"; cualquier otro, inglés.
pub fn resolve(setting: Language, system: Option<&str>) -> Lang {
    match setting {
        Language::Es => Lang::Es,
        Language::En => Lang::En,
        Language::Auto => match system {
            Some(s) if s.trim().to_ascii_lowercase().starts_with("es") => Lang::Es,
            Some(_) => Lang::En,
            // Sin dato del sistema: el idioma original de Kuntur.
            None => Lang::Es,
        },
    }
}

/// Idioma del sistema (Windows, Linux y Mac).
pub fn system_locale() -> Option<String> {
    sys_locale::get_locale()
}

/// Texto en el idioma en uso.
pub fn t(key: T) -> &'static str {
    tr(current(), key)
}

/// Texto en un idioma dado.
pub fn tr(lang: Lang, key: T) -> &'static str {
    let (es, en) = key.pair();
    match lang {
        Lang::Es => es,
        Lang::En => en,
    }
}

macro_rules! texts {
    ($($name:ident => $es:literal, $en:literal;)*) => {
        /// Claves de los textos traducidos.
        #[derive(Clone, Copy, Debug, PartialEq, Eq)]
        pub enum T {
            $($name,)*
        }

        impl T {
            #[cfg(test)]
            pub const ALL: &'static [T] = &[$(T::$name,)*];

            fn pair(self) -> (&'static str, &'static str) {
                match self {
                    $(T::$name => ($es, $en),)*
                }
            }
        }
    };
}

texts! {
    // ── Configuración ──
    Settings => "Configuración", "Settings";
    SettingsTip => "Configuración (Ctrl+,)", "Settings (Ctrl+,)";
    Appearance => "Apariencia", "Appearance";
    Theme => "Tema", "Theme";
    FontSize => "Tamaño de letra", "Font size";
    FontSmaller => "Más chica", "Smaller";
    FontBigger => "Más grande", "Bigger";
    // Ajustes v0.2.5: fuentes incluidas.
    TerminalFont => "Fuente de la terminal", "Terminal font";
    UiFont => "Fuente de la interfaz", "Interface font";
    FontFromTheme => "Del tema", "From theme";
    FontsWindows => "Fuentes en Windows", "Fonts in Windows";
    FontsWindowsHint => "Kuntur ya trae sus fuentes; esto las instala para tu usuario y otros programas", "Kuntur already ships its fonts; this installs them for your user and other apps";
    FontsInstall => "Instalar", "Install";
    FontsInstalling => "Instalando…", "Installing…";
    FontsAlready => "Ya estaban instaladas", "Already installed";
    FontsInstalledN => "archivos instalados", "files installed";
    SidePanel => "Panel lateral", "Side panel";
    SidePanelFull => "Completo", "Full";
    SidePanelIcons => "Íconos", "Icons";
    Marquee => "Desplazar el título de la pestaña", "Scroll the tab title";
    WindowEffect => "Fondo de la ventana", "Window background";
    WindowEffectHint => "Mica deja ver el color del escritorio (Windows 11)", "Mica lets the desktop color show through (Windows 11)";
    WindowEffectUnsupported => "Requiere Windows 11 22H2 o posterior", "Requires Windows 11 22H2 or later";
    EffectMica => "Mica", "Mica";
    EffectMicaAlt => "Mica Alt", "Mica Alt";
    EffectNone => "Ninguno", "None";
    // ── Apariencia de la 0.9.0 ──
    EffectGlass => "Vidrio", "Glass";
    Glass => "Transparencia del vidrio", "Glass transparency";
    GlassHint => "Cuánto se ve detrás, con el fondo de la ventana en Vidrio", "How much shows through, with the window background set to Glass";
    TabStyleRow => "Pestañas", "Tabs";
    TabStyleHint => "Cómo se ve la pestaña activa", "How the active tab looks";
    TabHalo => "Con halo", "Glow";
    TabPill => "Cápsula", "Capsule";
    TabJoined => "Unida al panel", "Joined to the panel";
    TabAgentColor => "Color del agente", "Agent color";
    FontPair => "Letra", "Typeface";
    FontPairHint => "Interfaz y código, a la vez", "Interface and code, together";
    FontPairSample => "Agentes 123", "Agents 123";
    UsagePlaceRow => "Uso de los agentes", "Agent usage";
    UsagePlaceHint => "Dónde se ven los límites", "Where the limits are shown";
    UsageTop => "Arriba, en la barra", "Top, in the title bar";
    UsageBottom => "Abajo a la izquierda", "Bottom left";
    TabWaits => "espera", "waiting";
    // ── Agentes en palabras (0.9.0) ──
    DoingRead => "Leyendo", "Reading";
    DoingEdit => "Editando", "Editing";
    DoingWrite => "Escribiendo", "Writing";
    DoingRun => "Ejecutando un comando", "Running a command";
    DoingSearch => "Buscando", "Searching";
    DoingWeb => "Consultando la web", "Browsing the web";
    DoingDelegate => "Repartiendo el trabajo", "Delegating work";
    DoingUse => "Usando", "Using";
    DoingThink => "Pensando", "Thinking";
    OneSubagent => "1 subagente trabajando", "1 subagent working";
    ManySubagents => "subagentes trabajando", "subagents working";
    StepRead => "Lee", "Reads";
    StepReadDone => "Leyó", "Read";
    StepEdit => "Edita", "Edits";
    StepEditDone => "Editó", "Edited";
    StepWrite => "Escribe", "Writes";
    StepWriteDone => "Escribió", "Wrote";
    StepRun => "Ejecuta", "Runs";
    StepRunDone => "Ejecutó", "Ran";
    StepSearch => "Busca", "Searches";
    StepSearchDone => "Buscó", "Searched";
    StepDelegate => "Encarga", "Delegates";
    StepDelegateDone => "Encargó", "Delegated";
    StepUse => "Usa", "Uses";
    StepUseDone => "Usó", "Used";
    RowAsks => "Te pide permiso", "Asks for permission";
    RowReply => "Te espera", "Waiting for you";
    RowDone => "Terminó", "Finished";
    RowWaits => "En espera", "Idle";
    ContextFull => "Contexto casi lleno", "Context almost full";
    ContextWord => "Contexto", "Context";
    WorkingTitle => "Agentes trabajando", "Agents at work";
    WorkingTip => "Ver todos los agentes", "See all agents";
    WorkingIn => "en", "in";
    WorkingProject => "proyecto", "project";
    WorkingProjects => "proyectos", "projects";
    WorkingRunning => "en marcha", "running";
    WorkingNeedsOne => "te necesita", "needs you";
    WorkingNeedsMany => "te necesitan", "need you";
    WorkingDoneOne => "terminó", "finished";
    WorkingDoneMany => "terminaron", "finished";
    WorkingAll => "Todos", "All";
    WorkingFilterNeeds => "Te necesitan", "Need you";
    WorkingFilterOn => "En marcha", "Running";
    WorkingFilterDone => "Terminados", "Finished";
    WorkingNone => "No hay agentes aquí", "No agents here";
    WorkingNoneHint => "Abre uno en una sesión y lo verás en esta página.", "Start one in a session and it will show up here.";
    WorkingWants => "Quiere ejecutar", "Wants to run";
    WorkingAllow => "Permitir", "Allow";
    WorkingDeny => "Rechazar", "Deny";
    WorkingSee => "Ver sesión", "Go to session";
    WorkingReview => "Revisar cambios", "Review changes";
    WorkingReplyTo => "Responder", "Reply";
    WorkingSummary => "Resumen", "Summary";
    WorkingSubagents => "Subagentes de", "Subagents of";
    WorkingOf => "de", "of";
    WorkingWorking => "trabajando", "working";
    WorkingIdle => "en espera", "idle";
    // ── Tema automático y acento de Windows (Ronda 2) ──
    ThemeMode => "Modo del tema", "Theme mode";
    ThemeModeHint => "Automático: claro u oscuro, igual que las apps de Windows", "Automatic: light or dark, following Windows apps";
    ThemeModeFixed => "Fijo", "Fixed";
    ThemeModeAuto => "Automático", "Automatic";
    LightTheme => "Tema claro", "Light theme";
    LightThemeHint => "Con Windows en modo claro", "When Windows is in light mode";
    DarkTheme => "Tema oscuro", "Dark theme";
    DarkThemeHint => "Con Windows en modo oscuro", "When Windows is in dark mode";
    WindowsAccent => "Color de acento de Windows", "Windows accent color";
    WindowsAccentHint => "El de Personalización → Colores, ajustado para que se lea", "The one in Personalization → Colors, adjusted to stay legible";
    WindowsOnly => "Solo en Windows", "Windows only";
    // ── Uso de agentes (ajustes v0.2.1) ──
    UsageNotInstalled => "no instalado", "not installed";
    UsageLocal => "local", "local";
    // ── Barra de título ──
    BrandTip => "Kuntur Terminal IA Agente · ver el proyecto en GitHub", "Kuntur Terminal IA Agente · view the project on GitHub";
    TipPanelFull =>"Panel completo (Ctrl+Shift+B)", "Full panel (Ctrl+Shift+B)";
    TipPanelCompact => "Panel compacto (Ctrl+Shift+B)", "Compact panel (Ctrl+Shift+B)";
    TipNewSession => "Nueva sesión (Ctrl+Shift+T)", "New session (Ctrl+Shift+T)";
    TipCloseSession => "Cerrar sesión (Ctrl+Shift+W)", "Close session (Ctrl+Shift+W)";
    TipDock => "Terminal acoplada (Ctrl+`)", "Docked terminal (Ctrl+`)";
    TipUsage => "Uso de agentes (Ctrl+Shift+U)", "Agent usage (Ctrl+Shift+U)";
    TipAudit => "Auditoría de comandos (Ctrl+Shift+A)", "Command audit (Ctrl+Shift+A)";
    TipDatabase => "Bases de datos (Ctrl+Shift+D)", "Databases (Ctrl+Shift+D)";
    DbNew => "Nueva conexión", "New connection";
    DbEdit => "Editar conexión", "Edit connection";
    DbDelete => "Borrar conexión", "Delete connection";
    DbDeleteConfirm => "Clic otra vez para borrar", "Click again to delete";
    DbName => "Nombre", "Name";
    DbNameHint => "Ventas", "Sales";
    DbFile => "Archivo de la base", "Database file";
    DbBrowse => "Examinar…", "Browse…";
    DbServer => "Servidor", "Server";
    DbDatabase => "Base de datos", "Database";
    DbDatabaseHint => "Vacío: la predeterminada", "Empty: the default one";
    DbUser => "Usuario", "User";
    DbPassword => "Contraseña", "Password";
    DbWindowsLogin => "Usuario de Windows", "Windows user";
    DbPasswordLogin => "Usuario y contraseña", "User and password";
    DbRemember => "Recordar la contraseña", "Remember the password";
    DbRememberHint => "En el Administrador de credenciales de Windows, nunca en config.toml", "In the Windows Credential Manager, never in config.toml";
    DbTrust => "Confiar en el certificado del servidor", "Trust the server certificate";
    DbTrustHint => "Necesario si el servidor usa su certificado de fábrica. Úsalo solo en una red de confianza", "Needed when the server uses its built-in certificate. Only on a network you trust";
    DbSave => "Guardar y conectar", "Save and connect";
    DbCancel => "Cancelar", "Cancel";
    DbConnect => "Conectar", "Connect";
    DbConnecting => "Conectando…", "Connecting…";
    DbRetry => "Reintentar", "Retry";
    DbRun => "Ejecutar", "Run";
    DbRunning => "Ejecutando…", "Running…";
    DbReadOnly => "Solo lectura", "Read-only";
    DbReadOnlyHint => "Solo consultas. Lo más seguro es además un usuario del servidor sin permiso de escritura", "Queries only. A server user without write permission is the safest option";
    DbReadWrite => "Lectura y escritura", "Read and write";
    DbReadWriteHint => "Puede crear tablas y cambiar datos. Cada ejecución usa su propia conexión", "Can create tables and change data. Each run uses its own connection";
    DbServerHint => "servidor, servidor:puerto o servidor\\instancia", "server, server:port or server\\instance";
    DbNoInstances => "Las instancias con nombre son de SQL Server: usa servidor:puerto", "Named instances are for SQL Server: use server:port";
    DbPlaintext => "Permitir conexión sin cifrar", "Allow an unencrypted connection";
    DbPlaintextHint => "Solo si el servidor no ofrece cifrado, y en una red de confianza", "Only if the server has no encryption, and on a network you trust";
    DbBusy => "Hay una escritura en curso: espera o cancélala", "A write is running: wait or cancel it";
    DbWriteDone => "Base de datos: la consulta terminó", "Database: the query finished";
    DbWriteFailed => "Base de datos: la consulta falló", "Database: the query failed";
    DbDone => "Listo", "Done";
    DbOneAffected => "1 fila afectada", "1 row affected";
    DbAffected => "filas afectadas", "rows affected";
    DbConfirmDrops => "Esta consulta borra tablas, columnas o datos completos. No se puede deshacer.", "This query drops tables, columns or whole data sets. It cannot be undone.";
    DbConfirmWhole => "Esta consulta cambia o borra todas las filas: no tiene WHERE. No se puede deshacer.", "This query changes or deletes every row: it has no WHERE. It cannot be undone.";
    DbRunAnyway => "Ejecutar igual", "Run anyway";
    DbFilter => "Buscar tabla", "Find table";
    DbNoTables => "Sin tablas visibles", "No visible tables";
    DbNoMatch => "Ninguna tabla coincide", "No table matches";
    DbEditorHint => "Escribe una consulta SQL", "Write a SQL query";
    DbNoQuery => "Elige una tabla o escribe una consulta", "Pick a table or write a query";
    DbNoQueryHint => "Ctrl+Enter ejecuta", "Ctrl+Enter runs it";
    DbEmpty => "Elige o agrega una conexión", "Pick or add a connection";
    DbEmptyHint => "SQL Server, PostgreSQL, MySQL / MariaDB y SQLite", "SQL Server, PostgreSQL, MySQL / MariaDB and SQLite";
    DbOneRow => "1 fila", "1 row";
    DbRows => "filas", "rows";
    DbTruncated => "hay más, no se muestran", "there are more, not shown";
    DbCopyValue => "Copiar el valor", "Copy the value";
    DbValueCopied => "Valor copiado", "Value copied";
    DbRowCopied => "Fila copiada", "Row copied";
    DbPasswordNotSaved => "No se pudo guardar la contraseña en Windows", "Could not save the password in Windows";
    DbNeedName => "Falta el nombre", "The name is missing";
    DbNameTooLong => "El nombre es demasiado largo", "The name is too long";
    DbNameTaken => "Ya hay una conexión con ese nombre", "There is already a connection with that name";
    DbNeedFile => "Falta el archivo de la base", "The database file is missing";
    DbNeedUser => "Falta el usuario", "The user is missing";
    TipConnections => "Conexiones SSH (Ctrl+Shift+O)", "SSH connections (Ctrl+Shift+O)";
    TipMcp => "MCP de la sesión (Ctrl+Shift+M)", "Session MCP (Ctrl+Shift+M)";
    TipActions => "Acciones (Ctrl+Shift+P)", "Actions (Ctrl+Shift+P)";
    TipOneAlert => "1 alerta sin ver", "1 unseen alert";
    TipAlerts => "alertas sin ver", "unseen alerts";
    MarqueeHint => "En la pestaña activa, si no entra; se detiene con el mouse", "On the active tab, when it doesn't fit; hovering stops it";
    Language => "Idioma", "Language";
    LanguageAuto => "Automático", "Automatic";
    Notifications => "Notificaciones", "Notifications";
    NotifyEnabled => "Mostrar notificaciones", "Show notifications";
    NotifyEnabledHint => "La insignia de la pestaña se muestra siempre", "The tab badge is always shown";
    NotifyWaiting => "Cuando espera tu respuesta", "When it waits for your reply";
    NotifyPermission => "Cuando pide permiso", "When it asks for permission";
    NotifyFinished => "Cuando termina", "When it finishes";
    NotifyLimits => "Cuando se acerca al límite de uso", "When usage nears the limit";
    NotifyLimitsHint => "Al llegar al 80 % y al 95 % (Claude Code y Codex)", "At 80% and 95% (Claude Code and Codex)";
    LimitWeekly => "límite semanal", "weekly limit";
    LimitHours => "límite de", "limit of";
    LimitAny => "límite de uso", "usage limit";
    LimitResets => "Se reinicia:", "Resets:";
    NotifyInterval => "Tiempo mínimo entre avisos", "Minimum time between alerts";
    NotifyIntervalHint => "Por sesión; lo demás solo suma a la insignia", "Per session; the rest only adds to the badge";
    IntervalAlways => "Sin límite", "No limit";
    AlertReply => "Responder desde el aviso", "Reply from the notification";
    AlertReplyHint => "Permitir o rechazar sin abrir Kuntur, si el comando se lee entero", "Allow or deny without opening Kuntur, when the whole command fits";
    AlertQuiet => "Horas de silencio", "Quiet hours";
    AlertQuietHint => "Sin avisos ni sonidos; los pendientes se siguen contando", "No alerts or sounds; pending items still count";
    AlertQuietHours => "Horario", "Schedule";
    AlertSpend => "Aviso de gasto", "Spending alert";
    AlertSpendHint => "Te avisa al 80 % y al llegar; no detiene a ningún agente", "Alerts at 80% and when reached; it never stops an agent";
    AlertSpendLimit => "Gasto estimado al mes", "Estimated monthly spend";
    KeepAwake => "No suspender la PC", "Keep the PC awake";
    KeepAwakeHint => "Mientras un agente esté trabajando. La pantalla sí se apaga.", "While an agent is working. The screen still turns off.";
    SpendNear => "Ya vas por el 80 % de tu gasto del mes", "You have reached 80% of your monthly spend";
    SpendReached => "Llegaste a tu gasto del mes", "You have reached your monthly spend";
    ToastAllowOnce => "Permitir una vez", "Allow once";
    ToastStale => "Ese permiso ya no está pendiente", "That permission is no longer pending";
    NotifyBackground => "Solo si Kuntur no está al frente", "Only when Kuntur is in the background";
    SettingsKeys => "Escribe para buscar · ↑↓ elegir · ←→ cambiar · Enter alternar · Esc cerrar", "Type to search · ↑↓ select · ←→ change · Enter toggle · Esc close";
    // Configuración como los Ajustes de macOS (barra lateral con buscador y secciones).
    SectionTerminal => "Terminal", "Terminal";
    SettingsSearch => "Buscar", "Search";
    SettingsResults => "Resultados", "Results";
    SettingsNoResults => "Ninguna opción coincide con", "No setting matches";
    // ── Menú del árbol de archivos (como el Explorer de VS Code) ──
    MenuOpen => "Abrir", "Open";
    MenuOpenPreview => "Abrir vista previa", "Open Preview";
    MenuNewFile => "Nuevo archivo…", "New File...";
    MenuNewFolder => "Nueva carpeta…", "New Folder...";
    MenuRevealWindows => "Mostrar en el Explorador de archivos", "Reveal in File Explorer";
    MenuRevealMac => "Mostrar en Finder", "Reveal in Finder";
    MenuRevealLinux => "Abrir la carpeta contenedora", "Open Containing Folder";
    MenuImagesPreview => "Abrir en vista previa de imágenes", "Open in Images Preview";
    MenuOpenInTerminal => "Abrir en la terminal integrada", "Open in Integrated Terminal";
    MenuShare => "Compartir", "Share";
    MenuCopyGithubLink => "Copiar enlace de GitHub", "Copy GitHub Link";
    MenuCopyRemoteAddress => "Copiar usuario@host:ruta", "Copy user@host:path";
    MenuFindInFolder => "Buscar en la carpeta…", "Find in Folder...";
    MenuOpenTimeline => "Abrir línea de tiempo", "Open Timeline";
    MenuAddFolderToChat => "Agregar carpeta al chat", "Add Folder to Chat";
    MenuAddFileToChat => "Agregar archivo al chat", "Add File to Chat";
    MenuClaudeAddToChat => "Claude Code: Agregar al chat", "Claude Code: Add to Chat";
    MenuCut => "Cortar", "Cut";
    MenuCopy => "Copiar", "Copy";
    MenuPaste => "Pegar", "Paste";
    MenuCopyPath => "Copiar ruta", "Copy Path";
    MenuCopyRelativePath => "Copiar ruta relativa", "Copy Relative Path";
    MenuRename => "Cambiar nombre…", "Rename...";
    TabRename => "Renombrar…", "Rename…";
    SplitBeside => "Ver al lado", "Open to the side";
    SplitRemove => "Quitar de la vista dividida", "Remove from split view";
    SplitZoom => "Agrandar", "Maximize";
    SplitRestore => "Volver a la vista dividida", "Back to split view";
    TabClose => "Cerrar pestaña", "Close tab";
    TabMoveLeft => "Mover a la izquierda", "Move left";
    TabMoveRight => "Mover a la derecha", "Move right";
    TabMoveLeftKey => "Ctrl+Shift+RePág", "Ctrl+Shift+PgUp";
    TabMoveRightKey => "Ctrl+Shift+AvPág", "Ctrl+Shift+PgDn";
    MenuDelete => "Eliminar", "Delete";
    MenuDownloadThis => "Descargar esto", "Download This";
    MenuUploadThis => "Subir esto", "Upload This";
    MenuWarningDelete => "ADVERTENCIA: Eliminar esto", "WARNING: Delete This";
    MenuAddPythonProject => "Agregar como proyecto Python", "Add as Python Project";
    Soon => "(próximamente)", "(coming soon)";
    KeyReveal => "Shift+Alt+R", "Shift+Alt+R";
    KeyFind => "Shift+Alt+F", "Shift+Alt+F";
    KeyCut => "Ctrl+X", "Ctrl+X";
    KeyCopy => "Ctrl+C", "Ctrl+C";
    KeyPaste => "Ctrl+V", "Ctrl+V";
    KeyCopyPath => "Shift+Alt+C", "Shift+Alt+C";
    KeyCopyRelative => "Ctrl+K Ctrl+Shift+C", "Ctrl+K Ctrl+Shift+C";
    KeyRename => "F2", "F2";
    KeyDelete => "Supr", "Del";
    // ── Árbol de archivos ──
    FilesTitle => "Archivos", "Files";
    FilesUp => "Subir la raíz a la carpeta superior", "Move the root up one folder";
    FilesBackToSession => "Volver a la carpeta de la sesión", "Back to the session folder";
    FilesCollapseAll => "Plegar todo", "Collapse all";
    FilesLoading => "Cargando…", "Loading…";
    FilesEmpty => "Carpeta vacía", "Empty folder";
    FilesDropUpload => "Suelta archivos aquí para subirlos", "Drop files here to upload them";
    FilesDropCopy => "Suelta archivos aquí para copiarlos", "Drop files here to copy them";
    FilesReadError => "No se pudo leer la carpeta", "Could not read the folder";
    FilesReadErrorHint => "Puede faltar permiso o ya no existir", "Permission may be missing or it no longer exists";
    FilesNewFileHint => "Enter crea · Esc cancela", "Enter creates · Esc cancels";
    FilesRenameHint => "Enter cambia el nombre · Esc cancela", "Enter renames · Esc cancels";
    NameEmpty => "Escribe un nombre", "Type a name";
    NameInvalid => "Nombre no válido", "Invalid name";
    NameExists => "Ya existe un elemento con ese nombre", "An item with that name already exists";
    NoticePathCopied => "Ruta copiada", "Path copied";
    NoticeLinkCopied => "Enlace copiado", "Link copied";
    NoticeNotGithub => "No está en un repositorio de GitHub (o sin rama)", "Not in a GitHub repository (or no branch)";
    NoticeNoAgent => "No hay un agente corriendo en esta sesión", "No agent is running in this session";
    NoticeSentToAgent => "Ruta escrita en el agente (sin Enter)", "Path typed into the agent (no Enter)";
    NoticeCopied => "Copiado: Ctrl+V sobre una carpeta para pegar", "Copied: Ctrl+V on a folder to paste";
    NoticeCut => "Cortado: Ctrl+V sobre una carpeta para mover", "Cut: Ctrl+V on a folder to move";
    NoticeMoveInside => "No se puede mover una carpeta dentro de sí misma", "A folder cannot be moved into itself";
    NoticeNoImages => "No hay imágenes en esta carpeta", "There are no images in this folder";
    NoticeFailed => "No se pudo", "Could not";
    ConfirmTrash => "¿Mover a la Papelera?", "Move to the Recycle Bin?";
    ConfirmTrashHint => "Se puede recuperar desde la Papelera.", "You can restore it from the Recycle Bin.";
    ConfirmRemoteDelete => "¿Eliminar del servidor?", "Delete from the server?";
    ConfirmRemoteDeleteHint => "Se borra en el servidor, sin papelera. No se puede deshacer.", "It is deleted on the server, with no trash. This cannot be undone.";
    ButtonCancel => "Cancelar", "Cancel";
    ButtonDelete => "Eliminar", "Delete";
    NoticeDeleted => "Se eliminó", "Deleted";
    PickDownloadHere => "Descargar aquí", "Download here";
    PickUploadHere => "Subir aquí", "Upload here";
    // ── Vistazo rápido (Espacio en el árbol de archivos, como Quick Look) ──
    QuickLookOpenEditor => "Abrir en el editor", "Open in editor";
    QuickLookOpenEditorTip => "Abrir con su programa (Enter)", "Open with its app (Enter)";
    QuickLookPastePath => "Pegar ruta", "Paste path";
    QuickLookPastePathTip => "Pegar la ruta, entre comillas, en la terminal", "Paste the quoted path into the terminal";
    QuickLookClose => "Cerrar (Espacio o Esc)", "Close (Space or Esc)";
    QuickLookModified => "modificado", "modified";
    QuickLookFolder => "Carpeta: ↑↓ para elegir un archivo", "Folder: ↑↓ to pick a file";
    QuickLookNoPreview => "Sin vista rápida para este tipo de archivo", "No quick look for this kind of file";
    QuickLookReadError => "No se pudo leer el archivo", "Could not read the file";
    QuickLookPasted => "Ruta pegada en la terminal", "Path pasted into the terminal";
    // ── IA local (ajustes v0.2.1) ──
    LocalAi => "IA local", "Local AI";
    LocalServerOn => "servidor encendido", "server on";
    LocalServerOff => "servidor apagado (clic para iniciarlo)", "server off (click to start it)";
    LocalOpenCode => "OpenCode con este modelo", "OpenCode with this model";
    LocalOpenCodeMissing => "Instala OpenCode para usar el modelo como agente", "Install OpenCode to use the model as an agent";
    LocalChat => "Chat rápido", "Quick chat";
    LocalStartServer => "Iniciar servidor", "Start server";
    LocalStarting => "Iniciando el servidor local…", "Starting the local server…";
    LocalStartFailed => "No se pudo iniciar el servidor local", "Could not start the local server";
    LocalNoModels => "Sin modelos descargados", "No models downloaded";
    LocalMore => "más", "more";
    LocalLoaded => "cargado en memoria", "loaded in memory";
    LocalRemoteTab => "La IA local corre en esta PC: usa una pestaña local", "Local AI runs on this PC: use a local tab";
    // ── Notificaciones ──
    ToastWaiting => "espera tu respuesta", "is waiting for your reply";
    ToastPermission => "pide permiso", "asks for permission";
    ToastFinished => "terminó", "finished";
    ToastSession => "Sesión", "Session";
    // ── Avisos flotantes dentro de Kuntur ──
    ToastTab => "Pestaña", "Tab";
    ToastGoToTab => "Ir a la pestaña", "Go to tab";
    ToastDismiss => "Descartar", "Dismiss";
    ToastLongDone => "Terminó un comando largo", "A long command finished";
    ToastLongFailed => "Falló un comando largo", "A long command failed";
    ToastSeeOutput => "Ver salida", "See output";
    ToastAskAgent => "Pedir ayuda al agente", "Ask the agent for help";
    ToastOutputCopied => "Salida copiada", "Output copied";
    ToastCommandCopied => "Comando copiado", "Command copied";
    // ── Servidor web de prueba ──
    WebServerOn => "Servidor web en marcha", "Web server running";
    WebServerNoFolder => "La sesión no tiene una carpeta local para servir",
        "This session has no local folder to serve";
    WebServerFailed => "No se pudo iniciar el servidor web", "Could not start the web server";
    WebServerStopped => "Servidores web detenidos", "Web servers stopped";
    WebServerNone => "No hay servidores web en marcha", "No web servers running";
    // ── Imágenes como Warp (barra del agente) ──
    ImagePick => "Imagen…", "Image…";
    ImagePickTip => "Elegir una imagen para el agente", "Choose an image for the agent";
    ImagePickPrompt => "Imagen para el agente", "Image for the agent";
    ImageClearTip => "Quitar las miniaturas de la barra", "Remove the thumbnails from the bar";
    ImageOpenPreview => "Abrir en la vista previa", "Open in the preview";
    ImageSentTo => "Imagen enviada a", "Image sent to";
    ImagePathPasted => "Imagen guardada; se pegó su ruta", "Image saved; its path was pasted";
    ImageUploading => "Subiendo la imagen al servidor…", "Uploading the image to the server…";
    ImageUploaded => "Imagen subida al servidor; se pegó su ruta", "Image uploaded to the server; its path was pasted";
    ImageFailed => "No se pudo usar la imagen", "Could not use the image";
    FilesPathsPasted => "Se pegaron las rutas", "The paths were pasted";
    // ── Buscar en la salida (Ctrl+Shift+F) ──
    SearchPlaceholder => "Buscar en la salida", "Find in output";
    SearchNoResults => "Sin resultados", "No results";
    SearchOlder => "Anterior, más arriba (Enter)", "Previous, further up (Enter)";
    SearchNewer => "Siguiente, más abajo (Shift+Enter)", "Next, further down (Shift+Enter)";
    SearchClose => "Cerrar (Esc)", "Close (Esc)";
    TipProgress => "Progreso", "Progress";
    TipNewSessionShell => "Nueva sesión con otro shell…", "New session with another shell…";
    ShellMenuTitle => "Nueva sesión con", "New session with";
    ShellMenuSearching => "Buscando shells…", "Looking for shells…";
    // ── Bloques (comandos terminados) ──
    BlockCopyCommand => "Copiar comando", "Copy command";
    BlockCopyOutput => "Copiar salida", "Copy output";
    BlockSendToAgent => "Enviar la salida a", "Send the output to";
    BlockFold => "Plegar salida", "Fold output";
    BlockUnfold => "Desplegar salida", "Unfold output";
    BlockOutputOf => "Salida de", "Output of";
    BlockExitCode => "código", "exit code";
    BlockLinesOmitted => "líneas anteriores omitidas", "earlier lines omitted";
    BlockNoAgent => "No hay un agente en la otra terminal de esta sesión", "No agent is running in the other terminal of this session";
    BlockNone => "Todavía no terminó ningún comando en esta terminal", "No command has finished in this terminal yet";
    // ── Barra lateral tipo Finder (ronda 2) ──
    SideSessions => "Sesiones", "Sessions";
    SideAgents => "Agentes", "Agents";
    SideFolders => "Carpetas", "Folders";
    SideConnections => "Conexiones", "Connections";
    SideSearch => "Buscar", "Search";
    SideCollapse => "Ocultar", "Hide";
    SideExpand => "Mostrar", "Show";
    SideNoAgents => "Ningún agente corriendo", "No agents running";
    BgTitle => "En segundo plano", "In the background";
    BgTip => "Clic: abrirlo en una pestaña nueva", "Click: open it in a new tab";
    BgWorking => "trabajando", "working";
    BgPermission => "pide permiso", "asks permission";
    BgReply => "te espera", "waiting for you";
    BgDone => "terminó", "done";
    BgFailed => "falló", "failed";
    BgStopped => "detenido", "stopped";
    Cache => "caché", "cache";
    CacheExpired => "caché vencida", "cache expired";
    CacheRecache => "Con la caché vencida, el próximo mensaje vuelve a procesar", "With the cache expired, the next message reprocesses";
    SideNoMatch => "Nada coincide", "Nothing matches";
    SideNoFolders => "Las carpetas donde trabajes aparecerán aquí", "Folders you work in will show up here";
    SideNoConnections => "Agregar una conexión SSH…", "Add an SSH connection…";
    SideOnlyWaiting => "esperando", "waiting";
    SideFavorites => "Favoritas", "Favorites";
    SideRecent => "Recientes", "Recent";
    SideFavorite => "Agregar a favoritas", "Add to favorites";
    SideUnfavorite => "Quitar de favoritas", "Remove from favorites";
    SideFolderTip => "Clic: ir a la sesión en esta carpeta o abrir una nueva", "Click: go to the session in this folder or open a new one";
    SideConnectionTip => "Clic: ir a su pestaña o conectar", "Click: go to its tab or connect";
    SideManageConnections => "Gestionar conexiones (Ctrl+Shift+O)", "Manage connections (Ctrl+Shift+O)";
    FilesChanges => "Cambios", "Changes";
    FilesChangesTip => "Solo los archivos cambiados (git)", "Only changed files (git)";
    FilesNoChanges => "Sin cambios", "No changes";
    FilesNoChangesHint => "Todo está confirmado en git", "Everything is committed to git";
    MarkModified => "Modificado", "Modified";
    MarkAdded => "Agregado", "Added";
    MarkUntracked => "Nuevo, sin seguimiento", "Untracked";
    MarkDeleted => "Eliminado", "Deleted";
    MarkRenamed => "Con otro nombre", "Renamed";
    MarkConflict => "En conflicto", "Conflicted";
    MarkInside => "Tiene cambios dentro", "Contains changes";
    SideFilesTip => "Archivos de la carpeta de la sesión (Ctrl+Shift+E)", "Files of the session folder (Ctrl+Shift+E)";
    SideInstalled => "Agentes · uso", "Agents · usage";
    SideUsageTip => "Ver el uso de agentes", "See agent usage";
    UsageLimits => "Límites", "Limits";
    UsageNoLimits => "Claude Code y Codex muestran aquí sus límites cuando están instalados.", "Claude Code and Codex show their limits here when installed.";
    UsageNeedsYou => "Te necesitan", "Needs you";
    UsageNobodyWaits => "Ningún agente te espera", "No agent is waiting for you";
    UsageSeeAll => "Ver todos en la bandeja", "See all in the inbox";
    UsageAlmostOut => "Casi agotado", "Almost out";
    UsageNearLimit => "Cerca del límite", "Near the limit";
    UsageFiveHours => "Sesión de 5 h", "5 h session";
    UsageWeek => "Semana", "Week";
    UsageResets => "se reinicia", "resets";
    SideOnServer => "Agentes en el servidor", "Agents on the server";
    StatusWorking => "trabajando", "working";
    StatusPermission => "pide permiso", "asks permission";
    StatusReply => "te espera", "waiting for you";
    StatusWaiting => "esperando", "waiting";
    StatusDone => "terminó", "done";
    BlockRerun => "Volver a ejecutar", "Run again";
    BlockRerunBusy => "Para volver a ejecutarlo, el prompt tiene que estar libre", "To run it again, the prompt must be free";
    BlockAskHelp => "Pedir ayuda a {agent}", "Ask {agent} for help";
    BlockAskHelpNoAgent => "Pedir ayuda", "Ask for help";
    BlockAskHelpTip => "Le manda a {agent} el comando, el código y la salida, y le pregunta qué pasó", "Sends {agent} the command, exit code and output, and asks what went wrong";
    BlockHelpRequest => "Este comando falló. ¿Qué pasó y cómo lo arreglo?", "This command failed. What went wrong and how do I fix it?";
    // ── Actualizaciones ──
    Updates => "Actualizaciones", "Updates";
    UpdatesAuto => "Buscar actualizaciones automáticamente", "Check for updates automatically";
    UpdatesAutoHint => "Al abrir Kuntur y cada 6 h, en GitHub", "When Kuntur opens and every 6 h, on GitHub";
    UpdatesCheckNow => "Buscar ahora", "Check now";
    UpdatesVersion => "Versión instalada", "Installed version";
    UpdatesChecking => "Buscando…", "Checking…";
    UpdatesUpToDate => "Kuntur está al día", "Kuntur is up to date";
    UpdatesAvailable => "disponible", "available";
    UpdatesInstall => "Actualizar", "Update";
    UpdatesInstallTo => "Actualizar a", "Update to";
    UpdatesDownloading => "Descargando", "Downloading";
    UpdatesInstalling => "Abriendo el instalador…", "Starting the installer…";
    UpdatesFailed => "No se pudo actualizar", "Could not update";
    UpdatesOddPath => "La ruta del instalador o de Kuntur tiene \" o %: descárgalo desde la página de la versión", "The installer or Kuntur path contains \" or %: download it from the release page";
    UpdatesOpenPage => "Ver la versión", "View release";
    UpdatesTip => "Descarga el instalador, verifica su SHA-256 y su firma, y lo ejecuta", "Downloads the installer, checks its SHA-256 and signature, and runs it";
    // ── Bienvenida en una sesión nueva (Ronda 2) ──
    Welcome => "Bienvenida al abrir Kuntur y en sesiones nuevas", "Welcome card at startup and in new sessions";
    WelcomeHint => "Carpetas favoritas y recientes, agentes y atajos al abrir Kuntur o una pestaña", "Favorite and recent folders, agents and shortcuts when Kuntur or a tab opens";
    WelcomeTitle => "¿En qué trabajamos hoy?", "What are we working on today?";
    WelcomeGoes => "Empieza a escribir o pulsa Esc y esto se va", "Start typing or press Esc and this goes away";
    WelcomeAsk => "Escribe un encargo para el agente…", "Write a task for the agent…";
    WelcomeSend => "Abrir el agente con este encargo (Enter)", "Open the agent with this task (Enter)";
    WelcomeContinue => "Seguir donde quedaste", "Pick up where you left off";
    WelcomePickFolder => "Carpeta del encargo", "Folder for the task";
    WelcomePickAgent => "Agente del encargo", "Agent for the task";
    WelcomeAllKeys => "Ver todos los atajos", "See all shortcuts";
    WelcomeTileTerminal => "Nueva terminal", "New terminal";
    WelcomeTileTerminalHint => "En una de tus carpetas", "In one of your folders";
    WelcomeTileAgent => "Abrir un agente", "Open an agent";
    WelcomeTileAgentHint => "Claude Code, Codex…", "Claude Code, Codex…";
    WelcomeTileSsh => "Conectar por SSH", "Connect over SSH";
    WelcomeTileSshHint => "Servidores guardados", "Saved servers";
    WelcomeTileDb => "Base de datos", "Database";
    WelcomeTileDbHint => "Consultar y editar", "Query and edit";
    WelcomeFavorites => "Carpetas favoritas", "Favorite folders";
    WelcomeRecent => "Carpetas recientes", "Recent folders";
    WelcomeNoRecent => "Todavía no hay carpetas recientes", "No recent folders yet";
    WelcomeAgents => "Abrir un agente aquí", "Open an agent here";
    WelcomeNoAgents => "No se encontró ningún agente instalado", "No installed agent was found";
    WelcomeInstalled => "Instalado", "Installed";
    WelcomePalette => "Paleta de comandos", "Command palette";
    WelcomeOverview => "Vista general", "Overview";
    WelcomeDock => "Terminal acoplada", "Docked terminal";
    WelcomeFiles => "Archivos", "Files";
    WelcomeSearch => "Buscar en la salida", "Find in output";
    WelcomeCdTip => "Clic: ir a esta carpeta en esta sesión · Ctrl+clic: abrirla en una pestaña nueva", "Click: go to this folder in this session · Ctrl+click: open it in a new tab";
    // ── Reanudar los agentes al reabrir (mejora 7, 2026-12) ──
    ResumeAgents => "Ofrecer reanudar los agentes al abrir Kuntur", "Offer to resume agents when Kuntur opens";
    ResumeAgentsHint => "En la bienvenida de cada sesión, el agente que tenía abierto al cerrar (nunca se relanza solo)", "In each session's welcome card, the agent it had open when Kuntur closed (never relaunched on its own)";
    ResumeAction => "Reanudar", "Resume";
    ResumeChatFrom => "chat de", "chat from";
    ResumeLastChat => "último chat de la carpeta", "last chat in the folder";
    ResumeWereOpen => "agentes estaban abiertos al cerrar Kuntur", "agents were open when Kuntur closed";
    ResumeInOthers => "en otras pestañas", "in other tabs";
    ResumeAllPrefix => "Reanudar", "Resume";
    ResumeAllAgents => "agentes", "agents";
    ResumeTip => "Clic: relanzar el agente con ese chat en su carpeta", "Click: relaunch the agent with that chat in its folder";
    ResumeDiscard => "No reanudar", "Don't resume";
    ResumeNotInstalled => "no está instalado: no se puede reanudar", "is not installed: it can't be resumed";
    // ── Marcas de prompts en la barra de desplazamiento (mejora 6, 2026-12) ──
    PromptMarkTitle => "Prompt al agente · clic: ir ahí", "Prompt to the agent · click: go there";
    PromptMarkNoText => "(sin texto)", "(no text)";
    // ── Preparación del worktree (mejora 5, 2026-12) ──
    WtBranch => "Worktree en la rama", "Worktree on branch";
    WtCopied => "archivos copiados de .worktreeinclude", "files copied from .worktreeinclude";
    WtExisting => "ya existían", "already existed";
    WtSkipped => "omitidos (enlaces o rutas fuera del repositorio)", "skipped (links or paths outside the repository)";
    WtTruncated => "se llegó al tope de archivos", "file limit reached";
    WtErrors => "errores al copiar", "copy errors";
    WtScript => "preparando con", "setting up with";
    // ── Ctrl+Tab por uso reciente y avisar antes de cerrar (Fase 1) ──
    CtrlTabRecent => "Ctrl+Tab por uso reciente", "Ctrl+Tab by recent use";
    CtrlTabRecentHint => "Apagado: Ctrl+Tab sigue el orden de las pestañas", "Off: Ctrl+Tab follows the tab order";
    ConfirmClose => "Avisar antes de cerrar", "Ask before closing";
    RestoreScreen => "Restaurar lo que se veía", "Restore what was on screen";
    RestoreScreenHint => "Al cerrar Kuntur guarda el texto de cada terminal (en tu carpeta de Kuntur) y lo muestra atenuado al reabrir la sesión", "When Kuntur closes it saves each terminal's text (in your Kuntur folder) and shows it dimmed when the session reopens";
    RestoredScreen => "sesión anterior", "previous session";
    ConfirmCloseHint => "Si un agente o un programa sigue en marcha en la pestaña o la ventana", "When an agent or a program is still running in the tab or window";
    SwitcherTitle => "Sesiones recientes", "Recent sessions";
    SwitcherHint => "Tab · Shift+Tab · suelta Ctrl para ir · Esc", "Tab · Shift+Tab · release Ctrl to go · Esc";
    SwitcherCurrent => "actual", "current";
    SwitcherWaiting => "te espera", "waiting for you";
    SwitcherWorking => "trabajando", "working";
    CloseTabTitle => "¿Cerrar", "Close";
    CloseTabBody => "Tiene algo en marcha: al cerrar la pestaña se detiene.", "Something is still running: closing the tab stops it.";
    CloseWindowTitle => "¿Cerrar Kuntur?", "Close Kuntur?";
    CloseWindowBody => "Estas sesiones tienen algo en marcha: al cerrar la ventana se detienen.", "These sessions have something running: closing the window stops them.";
    CloseAnyway => "Cerrar igual", "Close anyway";
    CloseGoTo => "Ir", "Go";
    CloseAgent => "Agente", "Agent";
    CloseProcess => "programa en marcha", "program running";
    CloseHint => "Enter · Esc", "Enter · Esc";
    // ── Estado de git (Fase 1, mejora 1) ──
    GitBranch => "Rama", "Branch";
    GitDetached => "HEAD desacoplado", "Detached HEAD";
    GitChangedFiles => "archivos con cambios sin confirmar", "files with uncommitted changes";
    GitClean => "Sin cambios sin confirmar", "No uncommitted changes";
    GitToPush => "por subir", "to push";
    GitToPull => "por bajar", "to pull";
    GitUpToDate => "Al día con", "Up to date with";
    GitNoUpstream => "Sin rama remota", "No upstream branch";
    GitLines => "líneas cambiadas", "lines changed";
    // ── Guardarraíl de comandos peligrosos y secretos (Fase 2) ──
    Guard => "Guardarraíl de comandos peligrosos", "Dangerous command guardrail";
    GuardHint => "Claude Code con los ganchos de Kuntur: rm -rf fuera de la carpeta, git push --force, junctions…", "Claude Code with Kuntur's hooks: rm -rf outside the folder, git push --force, junctions…";
    GuardModeAsk => "Preguntar", "Ask";
    GuardModeBlock => "Bloquear", "Block";
    GuardModeOff => "Desactivado", "Off";
    GuardTitle => "Comando peligroso", "Dangerous command";
    GuardAllowOnce => "Permitir una vez", "Allow once";
    GuardDeny => "Denegar", "Deny";
    GuardWaitNote => "Si no respondes en {s} s, decide el agente (con sus permisos de siempre).", "If you don't answer within {s} s, the agent decides (with its usual permissions).";
    GuardMore => "pedidos más", "more requests";
    GuardBlockedNotice => "Guardarraíl: comando bloqueado", "Guardrail: command blocked";
    GuardDeniedNotice => "Comando denegado: el agente recibe el motivo", "Command denied: the agent gets the reason";
    GuardAllowedNotice => "Permitido una vez", "Allowed once";
    GuardHooksUpdate => "Se alarga a {s} s la espera del gancho PreToolUse para que el guardarraíl pueda preguntarte.", "The PreToolUse hook timeout is raised to {s} s so the guardrail can ask you.";
    SecretsHidden => "secretos ocultos", "secrets hidden";
    UpdatesStore => "Versión de la Microsoft Store: la Store la mantiene al día", "Microsoft Store version: the Store keeps it up to date";
    // ── Modo aislado para agentes (Fase 3, experimental) ──
    Sandbox => "Modo aislado para agentes (experimental)", "Isolated mode for agents (experimental)";
    SandboxHint => "Paleta → «abrir … aislado»: el agente solo escribe en la carpeta del proyecto y en su configuración (integridad baja de Windows)", "Palette → «open … isolated»: the agent only writes to the project folder and its own settings (Windows low integrity)";
    SandboxMemory => "Memoria máxima del agente aislado", "Isolated agent memory limit";
    SandboxMemoryHint => "Para todo el árbol de procesos del agente (útil en PCs de 4 GB)", "For the agent's whole process tree (handy on 4 GB PCs)";
    SandboxCpu => "CPU máxima del agente aislado", "Isolated agent CPU limit";
    SandboxNoLimit => "Sin límite", "No limit";
    SandboxNoHook => "No se encontró kuntur-hook.exe junto a kuntur.exe: la sesión se abre sin aislar", "kuntur-hook.exe was not found next to kuntur.exe: the session opens without isolation";
    SandboxSkipped => "Modo aislado: no se marcan", "Isolated mode: not marked";
    SandboxClosedTitle => "Sesión aislada cerrada", "Isolated session closed";
    SandboxClosedBody => "Sigue marcada para el modo aislado:", "Still marked for isolated mode:";
    SandboxMarksLeft => "Las carpetas del modo aislado siguen marcadas", "The isolated-mode folders are still marked";
    SandboxUnmark => "Quitar marcas", "Remove marks";
    SandboxKeep => "Dejarlas", "Keep them";
    SandboxOff => "El modo aislado está apagado (Configuración → Terminal)", "Isolated mode is off (Settings → Terminal)";
    SandboxNoFolder => "Todavía no se conoce la carpeta de la sesión: entra a la carpeta del proyecto y vuelve a intentar", "The session's folder is not known yet: cd into the project folder and try again";
    SandboxBadFolder => "Esa carpeta no se puede aislar", "That folder can't be isolated";
    SandboxUnmarked => "Marcas del modo aislado quitadas", "Isolated-mode marks removed";
    SandboxUnmarkFailed => "No se pudieron quitar algunas marcas", "Some marks could not be removed";
    SandboxTabTip => "Aislado: solo escribe en", "Isolated: only writes to";
    // ── Editor de prompt y cola (Fase 2, mejoras 12 y 18) ──
    PromptCtrlEnter => "Ctrl+Enter envía en el editor de prompt", "Ctrl+Enter sends in the prompt editor";
    PromptCtrlEnterHint => "Editor de prompt (Ctrl+Shift+G). Apagado: Enter envía y Shift+Enter es línea nueva", "Prompt editor (Ctrl+Shift+G). Off: Enter sends and Shift+Enter adds a line";
    PromptPlaceholder => "Escribe el prompt… @ para mencionar un archivo · ↑ historial", "Type your prompt… @ to mention a file · ↑ history";
    PromptTitle => "Prompt para", "Prompt for";
    PromptSend => "Enviar", "Send";
    PromptQueueAction => "Encolar", "Queue";
    PromptHintCtrlEnter => "Ctrl+Enter enviar · Enter línea nueva · Alt+Enter encolar · Esc cerrar", "Ctrl+Enter send · Enter new line · Alt+Enter queue · Esc close";
    PromptHintEnter => "Enter enviar · Shift+Enter línea nueva · Alt+Enter encolar · Esc cerrar", "Enter send · Shift+Enter new line · Alt+Enter queue · Esc close";
    PromptNoFiles => "Ningún archivo coincide", "No matching files";
    PromptQueued => "en cola", "queued";
    PromptSendNow => "Enviar ahora", "Send now";
    PromptRemove => "Quitar", "Remove";
    PromptQueueFull => "La cola de esta sesión está llena", "This session's queue is full";
    PromptQueueWaits => "Se envía cuando el agente espere tu respuesta o termine", "Sent when the agent waits for you or finishes";
    PromptImageSaved => "Imagen guardada: se agregó su ruta al prompt", "Image saved: its path was added to the prompt";
    // ── Plantillas de sesión (Fase 2, mejora 13) ──
    Templates => "Plantillas", "Templates";
    TemplatesHint => "Carpeta, shell, agente y comandos para abrir una sesión ya preparada desde «+», la paleta o la bienvenida", "Folder, shell, agent and commands to open a ready-made session from «+», the palette or the welcome card";
    TemplatesNone => "Todavía no hay plantillas: clic derecho en una pestaña → «Guardar como plantilla»", "No templates yet: right-click a tab → «Save as template»";
    TemplateSave => "Guardar como plantilla", "Save as template";
    TemplateSaved => "Plantilla guardada; edítala en Configuración → Plantillas", "Template saved; edit it in Settings → Templates";
    TemplateEdit => "Editar en Configuración", "Edit in Settings";
    TemplateDelete => "Eliminar plantilla", "Delete template";
    TemplateDeleted => "Plantilla eliminada", "Template deleted";
    TemplateFolder => "Carpeta", "Folder";
    TemplateHome => "Carpeta personal", "Home folder";
    TemplateShell => "Shell", "Shell";
    TemplateShellDefault => "Predeterminado", "Default";
    TemplateAgent => "Agente", "Agent";
    TemplateNoAgent => "Ninguno", "None";
    TemplateArgs => "Argumentos del agente", "Agent arguments";
    TemplateCommands => "Comandos de arranque", "Startup commands";
    TemplateAddCommand => "Agregar comando", "Add command";
    TemplateWorktree => "En un worktree nuevo", "In a new worktree";
    TemplateProfile => "Perfil MCP", "MCP profile";
    TemplateProfileDefault => "El inicial", "The initial one";
    TemplateEditHint => "Enter guarda · Esc cancela", "Enter saves · Esc cancels";
    TemplateEmpty => "(vacío)", "(empty)";
    TemplateNoFolder => "La carpeta de la plantilla ya no existe", "The template's folder no longer exists";
    TemplateMax => "Se llegó al máximo de plantillas", "Template limit reached";
    TemplatePalette => "Plantilla", "Template";
    TemplateCommandsN => "comandos", "commands";
    TemplateAgentMissing => "El agente de la plantilla no se encontró", "The template's agent was not found";
    TemplateOpenTip => "Clic: abrir una sesión con esta plantilla", "Click: open a session with this template";
    // ── Bandeja de atención (Fase 2, mejora 14) ──
    Inbox => "Bandeja", "Inbox";
    InboxTip => "Bandeja de atención (Ctrl+Shift+I)", "Attention inbox (Ctrl+Shift+I)";
    InboxNeedsYou => "Te necesita", "Needs you";
    InboxWorking => "Trabajando", "Working";
    InboxReview => "En revisión", "In review";
    InboxDone => "Hecho", "Done";
    InboxEmpty => "Nada pendiente: ningún agente te necesita", "Nothing pending: no agent needs you";
    InboxAttend => "Atendido", "Handled";
    InboxSnooze => "Posponer", "Snooze";
    InboxSnoozeTip => "Fuera de la bandeja hasta que haya actividad nueva", "Out of the inbox until there is new activity";
    InboxMarkUnread => "Marcar como no leído", "Mark as unread";
    InboxUnread => "No leído", "Unread";
    InboxMarkReview => "Marcar «En revisión»", "Mark «In review»";
    InboxMarkDone => "Marcar «Hecho»", "Mark «Done»";
    InboxKeys => "↑↓ elegir · ↵ ir · A atendido · P posponer · U no leído · R revisión · H hecho", "↑↓ select · ↵ go · A handled · P snooze · U unread · R review · H done";
    InboxNoAgent => "sin agente", "no agent";
    InboxSnoozedN => "pospuestas", "snoozed";
    // ── Pie de la paleta y acciones (Fase 2, mejora 17) ──
    PaletteRun => "Ejecutar", "Run";
    PalettePaste => "Pegar sin ejecutar", "Paste without running";
    PaletteRunInNewTab => "Ejecutar en una pestaña nueva", "Run in a new tab";
    PaletteCopyName => "Copiar nombre", "Copy name";
    PaletteGoTo => "Ir a la sesión", "Go to session";
    PaletteOpenInNewTab => "Abrir en una pestaña nueva", "Open in a new tab";
    PaletteCdHere => "Ir aquí en esta sesión (cd)", "Go here in this session (cd)";
    PaletteActions => "Acciones", "Actions";
    PaletteSessions => "SESIONES", "SESSIONS";
    PaletteFolders => "CARPETAS", "FOLDERS";
    PaletteCopied => "Copiado", "Copied";
    // ── Comentarios en el diff (Fase 2, mejora 9) ──
    NotesIntro => "Comentarios de revisión sobre los cambios:", "Review comments on the changes:";
    NotesRemovedLine => "línea quitada", "removed line";
    NotesHint => "Clic en una línea para comentarla", "Click a line to comment on it";
    NotesOn => "Comentario en", "Comment on";
    NotesPlaceholder => "Escribe el comentario · Enter guarda · Shift+Enter: otra línea · Esc cancela", "Type the comment · Enter saves · Shift+Enter: new line · Esc cancels";
    NotesSave => "Guardar", "Save";
    NotesCancel => "Cancelar", "Cancel";
    NotesEdit => "Editar", "Edit";
    NotesDelete => "Borrar", "Delete";
    NotesCount => "comentarios", "comments";
    NotesCountOne => "comentario", "comment";
    NotesSendA => "Enviar", "Send";
    NotesSendB => "al agente", "to the agent";
    NotesSendTip => "Los pega en el agente de esa carpeta, sin Enter", "Pastes them into that folder's agent, without Enter";
    NotesFull => "Llegaste al máximo de comentarios: envía o borra alguno", "Comment limit reached: send or delete some";
    NotesSent => "Comentarios escritos en el agente (sin Enter)", "Comments typed into the agent (no Enter)";
    NotesNoAgent => "No hay un agente abierto en esa carpeta", "No agent is open in that folder";
    // ── Ciclo del worktree (Fase 2, mejora 10) ──
    WtViewChanges => "Ver cambios contra", "View changes against";
    WtMergeInto => "Fusionar en", "Merge into";
    WtCreatePr => "Crear PR", "Create PR";
    WtNeedsGh => "requiere gh", "needs gh";
    WtArchive => "Archivar worktree…", "Archive worktree…";
    WtSquashMessage => "Squash de", "Squash of";
    WtWarnDirtyLost => "archivos con cambios sin commit: se pierden", "files with uncommitted changes: they will be lost";
    WtWarnUnmergedA => "commits que no están en", "commits not in";
    WtWarnUnmergedLost => ": se pierden", ": they will be lost";
    WtWarnDirtyOut => "archivos con cambios sin commit: no entran en la fusión", "files with uncommitted changes: not part of the merge";
    WtWarnNothing => "No hay commits nuevos para fusionar en", "No new commits to merge into";
    WtMergeTitle => "¿Fusionar la rama", "Merge branch";
    WtArchiveTitle => "¿Archivar el worktree", "Archive worktree";
    WtRunsInDock => "Se ejecuta en la terminal acoplada, a la vista:", "Runs in the docked terminal, in plain sight:";
    WtArchiveRuns => "Se cierra la pestaña y se ejecuta:", "The tab is closed and this runs:";
    WtChecking => "Comprobando cambios…", "Checking for changes…";
    WtCheckFailed => "No se pudo comprobar el worktree", "Couldn't check the worktree";
    WtExtraConfirm => "Entiendo que se pierde lo de arriba", "I understand the above will be lost";
    WtDoMerge => "Fusionar", "Merge";
    WtDoArchive => "Archivar", "Archive";
    WtNoBase => "La carpeta principal no está en una rama: no se puede fusionar", "The main folder isn't on a branch: can't merge";
    WtArchived => "Worktree archivado", "Worktree archived";
    WtArchiveFailed => "No se pudo archivar el worktree", "Couldn't archive the worktree";
    WtDiffFailed => "No se pudo calcular el diff", "Couldn't compute the diff";
    WtChangesTab => "Cambios vs", "Changes vs";
    // ── PR y CI (Fase 2, mejora 11) ──
    PrOpen => "Abrir el PR", "Open the PR";
    PrOpenTip => "Clic: abrir el PR en el navegador", "Click: open the PR in the browser";
    PrFixCi => "Pedir al agente que arregle el CI", "Ask the agent to fix the CI";
    PrMerged => "fusionado", "merged";
    PrClosed => "cerrado sin fusionar", "closed without merging";
    PrCiPending => "CI en curso", "CI running";
    PrCiOk => "CI en verde", "CI passing";
    PrNoChecks => "abierto, sin checks", "open, no checks";
    PrCiFailing => "CI con fallas", "CI failing";
    PrFixA => "El check", "The check";
    PrFixB => "falla en el PR", "is failing on PR";
    PrFixC => "Revisa su log (por ejemplo con `gh run view --log-failed`) y arréglalo.", "Read its log (for example with `gh run view --log-failed`) and fix it.";
    // ── Atajo global y CLI (Fase 3) ──
    GlobalHotkey => "Atajo global", "Global hotkey";
    GlobalHotkeyHint => "Muestra u oculta Kuntur desde cualquier app, aunque esté minimizado (` es la tecla bajo Esc)", "Shows or hides Kuntur from any app, even when minimized (` is the key below Esc)";
    HotkeyOff => "Desactivado", "Off";
    HotkeyDropdown => "Desplegable desde arriba", "Drop down from the top";
    HotkeyDropdownHint => "Con el atajo, aparece arriba de la pantalla del mouse, a lo ancho y con el 45 % del alto", "With the hotkey, it appears at the top of the mouse's screen, full width and 45 % tall";
    HotkeyTaken => "Otra app ya usa ese atajo: elige otro", "Another app already uses that hotkey: pick another";
    HotkeyFallback => "Win+` está ocupado: se usa Ctrl+Alt+`", "Win+` is taken: using Ctrl+Alt+`";
    CliNotice => "Aviso de un script", "Script notice";
    // ── Agent teams con tmux y control desde el celular (Fase 3) ──
    SectionAgents => "Agentes", "Agents";
    TmuxCompat => "Compatibilidad tmux para agent teams", "tmux compatibility for agent teams";
    TmuxCompatHint => "Las terminales nuevas reciben TMUX y un tmux propio: cada compañero de Claude Code se abre como pestaña bajo su líder", "New terminals get TMUX and a built-in tmux: each Claude Code teammate opens as a tab under its lead";
    TmuxTeammate => "compañero", "teammate";
    TmuxTeammateTip => "Compañero de equipo de", "Teammate of";
    Mobile => "Control desde el celular", "Phone control";
    MobileHint => "Solo en la red local: estado de los agentes, Permitir / Denegar y respuestas cortas desde el navegador del celular", "Local network only: agent status, Allow / Deny and short replies from your phone's browser";
    MobileScan => "Escanea el código con la cámara del celular (misma red Wi-Fi). Sirve una sola vez.", "Scan the code with your phone's camera (same Wi-Fi network). It works only once.";
    MobilePaired => "Celular emparejado. Para agregar otro, genera un código nuevo.", "Phone paired. To add another one, create a new code.";
    MobileNewCode => "Código nuevo", "New code";
    MobileRevoke => "Desconectar celulares", "Disconnect phones";
    MobileDevices => "celulares conectados", "phones connected";
    MobileIdle => "Se apaga solo tras horas sin uso:", "Turns itself off after idle hours:";
    MobileOff => "Apagado. Nadie puede conectarse.", "Off. Nobody can connect.";
    MobileNoLan => "No se encontró una IP de la red local (Wi-Fi o cable)", "No local network IP found (Wi-Fi or cable)";
    MobileStopped => "Control desde el celular apagado por falta de uso", "Phone control turned off after being idle";
    MobileRisk => "Cualquiera con el código y en tu red puede responder por ti. Lee docs/control-movil.md.", "Anyone with the code on your network can answer for you. See docs/control-movil.md.";
    // ── Fase 3: bandeja del sistema, densidad, colores, atajos, reabrir y notas ──
    CloseAction => "Al cerrar la ventana", "When closing the window";
    CloseActionHint => "En la bandeja, las sesiones y los agentes siguen corriendo; el ícono de la bandeja vuelve a mostrar Kuntur", "In the tray, sessions and agents keep running; the tray icon shows Kuntur again";
    CloseActionQuit => "Salir", "Quit";
    CloseActionTray => "Seguir en la bandeja", "Keep in tray";
    TrayTooltip => "Kuntur: las sesiones siguen corriendo", "Kuntur: sessions are still running";
    TrayShow => "Mostrar Kuntur", "Show Kuntur";
    TrayQuit => "Salir", "Quit";
    TrayHiddenTitle => "Kuntur sigue en la bandeja", "Kuntur is still in the tray";
    TrayHiddenBody => "Las sesiones y los agentes siguen corriendo. Doble clic en el ícono para volver.", "Sessions and agents keep running. Double-click the icon to come back.";
    Density => "Densidad", "Density";
    DensityHint => "Compacta: filas más bajas en la barra lateral y los menús", "Compact: shorter rows in the sidebar and menus";
    DensityComfortable => "Cómoda", "Comfortable";
    DensityCompact => "Compacta", "Compact";
    TabColor => "Color de la carpeta…", "Folder color…";
    ColorAuto => "Automático (según el nombre)", "Automatic (from the name)";
    ColorTitle => "Color de", "Color of";
    ColorHint => "←/→ elegir · Enter aplicar · Esc cancelar", "←/→ choose · Enter apply · Esc cancel";
    ReopenNone => "No hay pestañas cerradas para reabrir", "No closed tabs to reopen";
    TabNoteAdd => "Agregar una nota…", "Add a note…";
    TabNoteEdit => "Editar la nota…", "Edit the note…";
    NoteTitle => "Nota", "Note";
    NoteHint => "Enter guarda · Shift+Enter línea nueva · Esc cancela · vacía, se borra", "Enter saves · Shift+Enter new line · Esc cancels · empty deletes it";
    NotePlaceholder => "Qué falta, qué probar, a quién avisar…", "What's left, what to test, who to tell…";
    NoteFold => "Plegar la nota", "Fold the note";
    NoteUnfold => "Ver la nota completa", "Show the whole note";
    KeysGroupSessions => "Sesiones", "Sessions";
    KeysGroupPanels => "Paneles y vistas", "Panels and views";
    KeysGroupTerminal => "Terminal", "Terminal";
    KeysGroupPrompt => "Editor de prompt", "Prompt editor";
    KeyNewSession => "Sesión nueva", "New session";
    KeyCloseSession => "Cerrar la pestaña", "Close the tab";
    KeyReopenTab => "Reabrir la última pestaña cerrada", "Reopen the last closed tab";
    KeyRecentTab => "Pestaña usada antes", "Previously used tab";
    KeyRecentTabBack => "Pestañas recientes, hacia atrás", "Recent tabs, backwards";
    KeyTabN => "Ir a la pestaña 1…9", "Go to tab 1…9";
    KeyOverviewKeys => "Ctrl+Shift+Espacio", "Ctrl+Shift+Space";
    KeyWelcomeFolder => "Bienvenida: ir a la carpeta 1…9", "Welcome: go to folder 1…9";
    KeyPaletteActions => "Acciones del elemento de la paleta", "Actions for the palette item";
    KeyShortcuts => "Atajos de teclado", "Keyboard shortcuts";
    KeySidebar => "Panel lateral completo o compacto", "Full or compact side panel";
    KeyUsage => "Uso de agentes", "Agent usage";
    KeyAudit => "Auditoría de comandos", "Command audit";
    TaskRun => "Ejecutar", "Run";
    TaskBuild => "Compilar", "Build";
    TaskTest => "Probar", "Test";
    TaskCheck => "Revisar formato", "Check style";
    TaskFrom => "de", "from";
    TaskAdd => "Agregar un botón con tu comando", "Add a button with your own command";
    TaskRemove => "Quitar este botón", "Remove this button";
    TaskNew => "Comando:", "Command:";
    TaskNewKeys => "Enter agrega el botón · Esc cancela", "Enter adds the button · Esc cancels";
    TaskBusy => "La terminal acoplada está ocupada: espera a que termine o usa otra pestaña", "The docked terminal is busy: wait for it to finish or use another tab";
    TaskRunning => "en marcha…", "running…";
    TaskPassed => "bien", "passed";
    TaskFailedN => "fallan", "failed";
    TaskOk => "bien", "ok";
    TaskFailed => "falló", "failed";
    TaskSetting => "Botones del proyecto", "Project buttons";
    TaskSettingHint => "Ejecutar, compilar y probar sobre la terminal; corren en la acoplada", "Run, build and test above the terminal; they run in the docked one";
    MemoryTitle => "Memoria en uso", "Memory in use";
    MemoryShort => "Memoria", "Memory";
    MemoryTip => "Ver cuánta memoria usa cada sesión", "See how much memory each session uses";
    MemoryMeasuring => "Midiendo…", "Measuring…";
    MemoryWorking => "trabajando", "working";
    MemoryNeeds => "te espera", "waiting for you";
    MemoryProgram => "programa en marcha", "program running";
    MemoryInUse => "en uso", "in use";
    MemoryUnused => "sin uso hace", "unused for";
    MemoryClose => "Cerrar", "Close";
    MemoryCloseThe => "Cerrar las", "Close the";
    MemoryUnusedOnes => "sin uso", "unused";
    MemoryConfirm => "Sí, cerrar", "Yes, close";
    MemoryConfirmHint => "Los chats quedan guardados: puedes retomarlos cuando quieras", "Chats stay saved: you can resume them any time";
    StepsTitle => "Pasos", "Steps";
    StepsEmpty => "Todavía no hay pasos", "No steps yet";
    StepsEmptyHint => "Cada pedido a un agente que cambie archivos aparece aquí y se puede deshacer", "Each request to an agent that changes files appears here and can be undone";
    StepWorking => "El agente está trabajando", "The agent is working";
    StepWorkingHint => "El paso aparece al terminar", "The step appears when it finishes";
    StepNoTitle => "Sin título", "Untitled";
    StepMoreFiles => "archivos más", "more files";
    StepShared => "Otro agente trabajó en esta carpeta al mismo tiempo: sus cambios también están en este paso", "Another agent worked in this folder at the same time: its changes are in this step too";
    StepUndo => "Deshacer este paso", "Undo this step";
    StepUndoYes => "Sí, deshacer", "Yes, undo";
    StepUndoHint => "Los archivos vuelven a como estaban antes de este pedido. Lo que cambiaste después se conserva; los archivos que git ignora no entran", "Files go back to how they were before this request. What you changed afterwards is kept; files ignored by git are not included";
    StepRedo => "Rehacer", "Redo";
    StepCancel => "Cancelar", "Cancel";
    StepDiff => "Ver cambios", "View changes";
    StepOnly => "solo este paso", "this step only";
    StepUndone => "Paso deshecho", "Step undone";
    StepRedone => "Paso rehecho", "Step redone";
    StepBusy => "Espera a que el agente termine para deshacer", "Wait for the agent to finish before undoing";
    StepConflict => "No se tocó nada: choca con cambios posteriores en", "Nothing was touched: it conflicts with later changes in";
    StepFailed => "No se pudo", "It could not be done";
    StepSetting => "Deshacer pasos", "Undo steps";
    StepSettingHint => "Guarda cómo estaba el repositorio antes de cada pedido, fuera de él, durante 7 días", "Keeps how the repository was before each request, outside of it, for 7 days";
    CompareMenu => "Comparar agentes…", "Compare agents…";
    CompareTitle => "Comparar agentes", "Compare agents";
    CompareLead => "La misma tarea, hecha por varios agentes a la vez. Eliges uno y se descartan los otros.", "The same task, done by several agents at once. You pick one and the others are discarded.";
    CompareTab => "Comparar", "Compare";
    CompareAgents => "agentes", "agents";
    CompareTask => "Tarea", "Task";
    CompareTaskHint => "Qué quieres que haga cada uno", "What each of them should do";
    CompareProject => "Proyecto", "Project";
    CompareCopyHint => "Cada agente trabaja en una copia aparte, a partir del último commit: tu carpeta no se toca y lo que no confirmaste no entra", "Each agent works in its own copy, from the last commit: your folder is not touched and uncommitted changes are not included";
    CompareAgentsLabel => "Agentes (2 o 3)", "Agents (2 or 3)";
    CompareStart => "Empezar", "Start";
    CompareCreating => "Creando las copias…", "Creating the copies…";
    CompareUses => "usa", "uses";
    CompareLimits => "límites", "limits";
    CompareNoFolder => "Todavía no se conoce la carpeta de la sesión", "The session folder is not known yet";
    CompareNoRepo => "Para comparar, la carpeta de la sesión tiene que estar en un repositorio git", "To compare, the session folder must be in a git repository";
    CompareFewAgents => "Hacen falta al menos dos agentes instalados para comparar", "At least two installed agents are needed to compare";
    CompareTerminals => "Ver terminales", "View terminals";
    CompareEnd => "Terminar la comparación (las sesiones quedan abiertas)", "End the comparison (sessions stay open)";
    CompareEnded => "Comparación terminada: las sesiones quedan abiertas", "Comparison ended: the sessions stay open";
    CompareStarting => "empezando", "starting";
    CompareDone => "terminó", "finished";
    CompareCopy => "copia aparte del proyecto", "separate copy of the project";
    CompareTests => "Pruebas", "Tests";
    CompareFiles => "Archivos", "Files";
    CompareLines => "Líneas", "Lines";
    CompareTime => "Tiempo", "Time";
    CompareCost => "Costo estimado", "Estimated cost";
    CompareOf => "de", "of";
    CompareKeep => "Quedarme con este", "Keep this one";
    CompareKeepYes => "Sí, quedarme con este", "Yes, keep this one";
    CompareKeepHint => "Se cierran los otros agentes y se borran sus copias con todo lo que hicieron. Esta sigue abierta en su rama", "The other agents are closed and their copies deleted with everything they did. This one stays open in its branch";
    CompareKept => "Seguimos en la rama", "Continuing in branch";
    ChatsTitle => "Buscar en mis chats", "Search my chats";
    ChatsPlaceholder => "Buscar en mis chats", "Search my chats";
    ChatsHint => "Escribe algo que recuerdes de un chat: se busca en lo que pediste y en lo que te respondieron", "Type something you remember from a chat: it looks at what you asked and what you were answered";
    ChatsSearching => "Buscando…", "Searching…";
    ChatsNone => "Ningún chat habla de eso", "No chat mentions that";
    ChatsEnter => "Enter: abrir y seguir ese chat", "Enter: open and continue that chat";
    ChatsTab => "Tab: cambiar de agente", "Tab: switch agent";
    ChatsUntitled => "Chat sin título", "Untitled chat";
    ChatsCannotResume => "Ese chat no se puede retomar", "That chat can't be resumed";
    ChatsAll => "Buscar en todos…", "Search all…";
    KeyDatabase => "Bases de datos", "Databases";
    KeyConnections => "Conexiones SSH", "SSH connections";
    KeyMcp => "MCP de la sesión", "Session MCP";
    KeyTermCopy => "Copiar la selección", "Copy the selection";
    KeyTermPaste => "Pegar", "Paste";
    KeyPasteImage => "Pegar una imagen al agente", "Paste an image to the agent";
    KeyFontBigger => "Letra más grande", "Bigger font";
    KeyFontSmaller => "Letra más chica", "Smaller font";
    KeyFontReset => "Tamaño de letra normal", "Reset the font size";
    KeyReconnect => "Reconectar la sesión remota", "Reconnect the remote session";
    KeyPromptEditor => "Abrir el editor de prompt", "Open the prompt editor";
    KeyPromptSend => "Enviar el prompt", "Send the prompt";
    KeyPromptQueue => "Encolar el prompt", "Queue the prompt";
    KeysSearch => "Buscar un atajo", "Search shortcuts";
    KeysNone => "Ningún atajo coincide", "No shortcut matches";
    // ── Editor de archivos en la vista previa ──
    EditStart => "Editar el archivo", "Edit the file";
    EditSave => "Guardar (Ctrl+S)", "Save (Ctrl+S)";
    EditUndo => "Deshacer (Ctrl+Z)", "Undo (Ctrl+Z)";
    EditRedo => "Rehacer (Ctrl+Y)", "Redo (Ctrl+Y)";
    EditDone => "Terminar de editar (volver a la vista previa)", "Stop editing (back to the preview)";
    EditSaved => "Archivo guardado", "File saved";
    TableShow => "Ver como tabla", "Show as table";
    TableShowText => "Ver como texto", "Show as text";
    RemoteOpenFailed => "No se pudo abrir el archivo remoto", "Could not open the remote file";
    RemoteUploaded => "Subido a", "Uploaded to";
    RemoteUploadFailed => "No se subió al servidor", "Not uploaded to the server";
    EditSaveFailed => "No se pudo guardar", "Could not save";
    EditOpenFailed => "No se puede editar este archivo", "This file cannot be edited";
    EditUnsaved => "Sin guardar", "Unsaved";
    EditUnsavedAsk => "tiene cambios sin guardar.", "has unsaved changes.";
    EditDiscard => "Descartar", "Discard";
    EditCancel => "Cancelar", "Cancel";
    EditSaveButton => "Guardar", "Save";
    EditConflict => "El archivo cambió en el disco (¿un agente?) y aquí hay cambios sin guardar.",
        "The file changed on disk (an agent?) and there are unsaved changes here.";
    EditReloadDisk => "Usar la del disco", "Use the disk version";
    EditKeepMine => "Mantener la mía", "Keep mine";
    EditRestored => "Se recuperaron archivos sin guardar", "Unsaved files were recovered";
    SectionEditor => "Editor", "Editor";
    PaletteFiles => "Archivos", "Files";
    EditProblemLine => "Error en la línea", "Error on line";
    EditAskAgent => "Preguntar al agente sobre estas líneas (Ctrl+Shift+G)", "Ask the agent about these lines (Ctrl+Shift+G)";
    MdShowSource => "Ver el código (Ctrl+Shift+K)", "Show source (Ctrl+Shift+K)";
    MdShowFormatted => "Ver con formato (Ctrl+Shift+K)", "Show formatted (Ctrl+Shift+K)";
    HistoryOpen => "Historial de versiones", "Version history";
    HistoryEmpty => "Todavía no hay versiones guardadas de este archivo. Kuntur guarda una cada vez que cambia: al editarlo, al guardarlo o cuando un agente lo modifica.", "No saved versions of this file yet. Kuntur saves one every time it changes: when you edit it, save it or an agent modifies it.";
    HistoryClose => "Cerrar", "Close";
    HistoryRestore => "Restaurar", "Restore";
    HistoryRestored => "Versión restaurada en el editor (sin guardar; Ctrl+Z la deshace)", "Version restored in the editor (unsaved; Ctrl+Z undoes it)";
    HistoryReading => "Leyendo…", "Reading…";
    HistorySame => "Igual a lo que se ve ahora", "Same as what is shown now";
    HistoryChanges => "Cambios al restaurar", "Changes on restore";
    HistoryOriginal => "Original", "Original";
    HistoryMine => "Guardada por ti", "Saved by you";
    HistoryAgent => "Agente", "Agent";
    HistoryExternal => "Otro programa", "Another program";
    MergeCompare => "Comparar", "Compare";
    MergeTitle => "Bloques distintos", "Different blocks";
    MergeMine => "Lo mío", "Mine";
    MergeDisk => "En el disco", "On disk";
    MergeTakeMine => "Lo mío", "Mine";
    MergeTakeDisk => "Disco", "Disk";
    MergeTakeBoth => "Ambos", "Both";
    MergeApply => "Aplicar", "Apply";
    MergeNothing => "(nada)", "(nothing)";
    MergeSameLines => "líneas iguales", "identical lines";
    SecretShow => "Mostrar valores", "Show values";
    SecretHide => "Ocultar valores", "Hide values";
    SecretCopyBlocked => "La selección tiene un valor oculto: usa «Mostrar valores» para copiarlo", "The selection has a hidden value: use “Show values” to copy it";
    SecretNotIgnored => "Este archivo tiene secretos y git no lo ignora: podría subirse al repositorio.", "This file has secrets and git does not ignore it: it could be pushed to the repository.";
    SecretTracked => "Este archivo de secretos ya está en el repositorio de git: cambia las claves y quítalo con git rm --cached.", "This secrets file is already in the git repository: rotate the keys and remove it with git rm --cached.";
    SecretAddGitignore => "Agregar a .gitignore", "Add to .gitignore";
    SecretGitignoreAdded => "Se agregó a .gitignore", "Added to .gitignore";
    SecretGitignoreFailed => "No se pudo escribir .gitignore", "Could not write .gitignore";
    EdAutosave => "Autoguardado", "Auto save";
    EdAutosaveHint => "Nunca guarda si el archivo cambió en el disco (un agente lo editó)", "Never saves if the file changed on disk (an agent edited it)";
    EdAutosaveOff => "Desactivado", "Off";
    EdAutosaveBlur => "Al salir", "On leave";
    EdAutosaveDelayOpt => "Tras una pausa", "After a pause";
    EdAutosaveDelay => "Pausa antes de guardar", "Pause before saving";
    EdSecrets => "Ocultar secretos", "Hide secrets";
    EdSecretsHint => "Tapa los valores de .env, claves y tokens; se ven en la línea del cursor", "Masks .env values, keys and tokens; visible on the cursor line";
    EditSavedNotFormatted => "Guardado sin formatear", "Saved without formatting";
    EdFormat => "Formatear al guardar", "Format on save";
    EdFormatHint => "Con el formateador del lenguaje si está instalado: rustfmt, prettier, ruff o black, gofmt, taplo, clang-format. Usa el prettier del proyecto (node_modules) si lo trae: actívalo solo en repositorios de confianza", "With the language's formatter if installed: rustfmt, prettier, ruff or black, gofmt, taplo, clang-format. Uses the project's prettier (node_modules) if present: turn it on only for repositories you trust";
    EdPosition => "Recordar la posición", "Remember position";
    EdPositionHint => "Cada archivo se abre en la línea donde lo dejaste", "Each file opens at the line where you left it";
}

#[cfg(test)]
mod tests {
    use super::{Lang, T, resolve, tr};
    use kuntur_config::Language;

    #[test]
    fn todos_los_textos_tienen_las_dos_traducciones() {
        for &key in T::ALL {
            assert!(!tr(Lang::Es, key).trim().is_empty(), "{key:?} sin español");
            assert!(!tr(Lang::En, key).trim().is_empty(), "{key:?} sin inglés");
        }
    }

    #[test]
    fn idioma_elegido_o_del_sistema() {
        assert_eq!(resolve(Language::Es, Some("en-US")), Lang::Es);
        assert_eq!(resolve(Language::En, Some("es-PE")), Lang::En);
        assert_eq!(resolve(Language::Auto, Some("es-PE")), Lang::Es);
        assert_eq!(resolve(Language::Auto, Some("ES_es.UTF-8")), Lang::Es);
        assert_eq!(resolve(Language::Auto, Some("en-GB")), Lang::En);
        assert_eq!(resolve(Language::Auto, Some("pt-BR")), Lang::En);
        assert_eq!(resolve(Language::Auto, None), Lang::Es);
    }

    #[test]
    fn el_menu_se_traduce() {
        assert_eq!(tr(Lang::Es, T::Settings), "Configuración");
        assert_eq!(tr(Lang::En, T::Settings), "Settings");
    }
}

//! Vista raíz de Kuntur (diseño v5): barra de título de 34 px con las sesiones como pestañas,
//! panel izquierdo de agentes (completo ↔ compacto, nunca oculto), la terminal activa, el panel de
//! archivos a la derecha (plegable, propio de cada pestaña) y una línea inferior de 22 px con la carpeta actual y la RAM. Del v4 se mantiene: una sola barra
//! arriba, jerarquía por peso y color de texto, íconos de un solo color, color solo para estado y lo
//! secundario al pasar el mouse.

mod agent_resume_view;
mod agents_exact;
mod alerts_view;
mod audit_view;
mod background_view;
mod block_menu_view;
mod chat_search_view;
mod close_confirm_view;
mod compare_view;
mod connections_view;
mod control_view;
mod ctrl_tab_view;
mod database_view;
mod diff_notes_view;
mod dock_view;
mod files_panel;
mod folder_color_view;
mod git_view;
mod guard_view;
mod hotkey_view;
mod image_paste_view;
mod inbox_view;
mod limits_view;
mod local_ai_view;
mod look_settings;
mod mcp_view;
mod memory_view;
mod menu_keys;
mod mobile_view;
mod names_view;
mod overview_view;
mod palette_actions_view;
mod palette_view;
mod preview_view;
mod project_view;
mod prompt_editor_view;
mod prompt_marks_view;
mod quicklook_view;
mod rail_view;
mod reopen_view;
mod sandbox_view;
mod sash;
mod session_note_view;
mod settings_view;
mod shell_menu_view;
mod shortcuts_view;
mod side_panel;
mod split_view;
mod steps_view;
mod templates_view;
mod title_bar;
mod tmux_view;
mod toast_view;
mod transfers_view;
mod tray_view;
mod update_view;
mod usage_card;
mod usage_now;
mod usage_today;
mod usage_view;
mod welcome_view;
mod working_view;
mod worktree_setup;
mod worktree_view;

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use gpui_kit::assets::IconName;
use gpui_kit::component::{Icon, h_flex, tooltip::Tooltip, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use kuntur_agents::{
    AgentKey, AgentKind, AlertKind, AlertTracker, Catalog, ExtraAgent, Observation, RunningAgent, ShellFlavor,
    launch_line, state_for,
};
use kuntur_config::{
    SessionConfig, Settings, SidebarMode, TabStyle, Theme, ThemeId, UsagePlace, WindowEffect, builtin,
};
use kuntur_term::{GridSize, PaneOptions};
use kuntur_usage::codex::Limits;

use crate::agents_panel::AgentRow;
use crate::command_palette::{PaletteAction, PaletteMode, PaletteState};
use crate::dock::{DockState, is_toggle_key};
use crate::monitor::{Measure, Sample, Sampler, ShellRef, SlowSample, home_dir, slow_sample};
use crate::sessions::{SessionList, next_default_name, short_title};
use crate::terminal_view::{TerminalEvent, TerminalView};
use crate::theme_bridge::{UiColors, apply_to_kit, palette_from};
use agents_exact::ExactAgents;
use audit_view::AuditState;
use connections_view::{ConnectionsState, RemoteTab};
use database_view::DatabaseState;
use dock_view::DockDrag;
use files_panel::FilesState;
use local_ai_view::LocalAiState;
use mcp_view::McpState;
use preview_view::PreviewState;
use settings_view::SettingsPanel;
use title_bar::{TITLE_BAR_HEIGHT, TabMarquee};
use update_view::UpdateState;
use usage_view::UsageState;

/// Riel izquierdo de íconos (todo el panel, en modo compacto) y ancho del panel completo a su lado.
const PANEL_COMPACT: f32 = 48.0;
const PANEL_FULL: f32 = 240.0;
const ICON_BUTTON: f32 = 28.0;
/// Margen izquierdo de la barra: centra el botón del panel sobre la columna compacta.
const TITLE_PAD_LEFT: f32 = (PANEL_COMPACT - ICON_BUTTON) / 2.0;
const STATUS_LINE: f32 = 22.0;
const UI_TEXT: f32 = 12.5;

/// Paso de Ctrl+= / Ctrl+- (puntos).
const FONT_STEP: f32 = 1.0;

struct Session {
    view: Entity<TerminalView>,
    /// Programa del shell (`None` = el predeterminado); se guarda con la sesión.
    shell: Option<String>,
    /// Terminal acoplada (F4): existe desde que se abre por primera vez hasta que su shell termina;
    /// ocultarla no la destruye.
    dock: Option<Entity<TerminalView>>,
    dock_state: DockState,
    /// Sesión remota (F6): conexión y terminal principal; `None` = local.
    remote: Option<RemoteTab>,
    /// El usuario la renombró: su nombre gana sobre el título del agente (ajustes v0.2).
    manual_name: bool,
    _events: Subscription,
    _dock_events: Option<Subscription>,
}

pub struct Workspace {
    sessions: SessionList<Session>,
    settings: Settings,
    /// Dónde guardar la configuración (`None` = no guardar, por ejemplo en pruebas de humo).
    config_path: Option<PathBuf>,
    /// Idea 20: lo que mostrará la próxima sesión antes de su shell (la pantalla guardada).
    next_preamble: Option<Vec<u8>>,
    theme_id: ThemeId,
    theme: Theme,
    colors: UiColors,
    mono_font: SharedString,
    ui_font: SharedString,
    /// Paleta de comandos abierta (Ctrl+Shift+P).
    palette: Option<PaletteState>,
    /// Desplazamiento de la lista de la paleta (lleva a la vista la fila elegida con el teclado).
    palette_scroll: ScrollHandle,
    /// Archivos de la carpeta de la sesión activa para la paleta (0.6.0): carpeta, cuándo se
    /// leyeron y las rutas relativas.
    palette_files: Option<(PathBuf, std::time::Instant, std::rc::Rc<[String]>)>,
    /// Vista general de las sesiones abierta (Ctrl+Shift+Espacio).
    overview: Option<overview_view::OverviewState>,
    /// Menú de un bloque (comando terminado) de una terminal, ver `block_menu_view.rs`.
    block_menu: Option<block_menu_view::BlockMenu>,
    /// Progreso (OSC 9;4) en el botón de la barra de tareas; se crea en el primer dibujo.
    taskbar: Option<crate::taskbar::Taskbar>,
    /// Foco del panel de la paleta: mientras está abierta, el teclado no llega a la terminal.
    focus: FocusHandle,
    /// Qué muestra el panel izquierdo.
    agent_query: String,
    /// Foco del buscador de agentes.
    search_focus: FocusHandle,
    /// Agentes conocidos: los del catálogo y los de `config.toml`.
    catalog: Arc<Catalog>,
    /// Última lectura: (sesión, ¿acoplada?, agente) en el orden de las sesiones.
    running: Vec<(u64, bool, RunningAgent)>,
    /// Terminales (sesión, ¿acoplada?) con otro programa corriendo: no se les escribe un comando.
    busy: HashSet<(u64, bool)>,
    /// Ids de los agentes instalados.
    installed: Vec<String>,
    /// Alertas (§12): transiciones de los agentes y el contador de la insignia de cada pestaña.
    alerts: AlertTracker,
    badges: HashMap<u64, u32>,
    /// Qué alertas además muestran un aviso (flotante o de Windows) (ajustes v0.2).
    toasts: crate::notify::ToastGate,
    /// Avisos flotantes de la ventana y comandos largos ya vistos (ver `toast_view.rs`).
    toast: toast_view::ToastState,
    /// Modo aislado para agentes (Fase 3, ver `sandbox_view.rs`).
    sandbox: sandbox_view::SandboxState,
    /// Panel "Configuración" (ajustes v0.2).
    settings_panel: SettingsPanel,
    /// Marquesina del título de la pestaña activa (ajustes v0.2).
    tab_marquee: TabMarquee,
    /// Menú del clic derecho en una pestaña (Renombrar, Cerrar).
    tab_menu: Option<title_bar::TabMenu>,
    /// Shells instalados (se detectan en segundo plano al abrir) y menú abierto de "+".
    shells: Vec<kuntur_term::shells::ShellChoice>,
    shell_menu: Option<Point<Pixels>>,
    /// Fila elegida (teclado o mouse) del menú abierto: comando, shells, pestaña, archivos o
    /// enlaces (ver `menu_keys.rs`).
    menu_nav: crate::menu_nav::MenuNav,
    /// Aviso de actualización (ajustes v0.2, §7).
    update: UpdateState,
    /// La ventana tiene el foco (si no, ninguna pestaña se está viendo).
    window_active: bool,
    codex_limits: Option<Limits>,
    /// Historial de los límites (Claude Code y Codex): anillo desde el arranque y gráfico semanal.
    limits_log: kuntur_usage::LimitsLog,
    /// Avisos de límite de uso ya mostrados (80 % y 95 %).
    limit_alerts: crate::limit_alerts::LimitAlerts,
    /// Respuestas desde los avisos, gasto del mes y no suspender (ver `alerts_view.rs`).
    alerting: alerts_view::AlertingState,
    /// Sesiones divididas (ver `split_view.rs`).
    split: split_view::SplitState,
    /// Títulos de los chats, para nombrar las pestañas (ver `names_view.rs`).
    names: names_view::NamesState,
    /// Página "Agentes trabajando" (ver `working_view.rs`).
    working: working_view::WorkingState,
    /// 0.10.0: buscar en los chats.
    chat_search: chat_search_view::ChatSearch,
    /// 0.10.0: botones del proyecto y memoria por sesión.
    project: project_view::ProjectState,
    memory: memory_view::MemoryState,
    /// 0.10.0: pasos de los agentes, para deshacerlos.
    steps: steps_view::StepsState,
    /// 0.10.0: la misma tarea hecha por varios agentes.
    compare: compare_view::CompareState,
    /// Agentes de Claude Code en segundo plano (sin terminal).
    background: background_view::BackgroundAgents,
    /// Uso de hoy por agente, para la tarjeta del agente instalado (0.6.0).
    today_usage: Entity<usage_today::TodayUsage>,
    /// Memoria de trabajo de Kuntur (bytes).
    ram: Option<u64>,
    /// Lo último que el monitor dibujó: si una lectura no cambia nada visible, no se redibuja.
    visible: crate::idle::VisibleTracker,
    files: FilesState,
    /// Vista "Uso de agentes" (ocupa el área central mientras está abierta).
    usage: UsageState,
    /// Vista "Auditoría" (también ocupa el área central).
    audit: AuditState,
    database: DatabaseState,
    /// Gestor de conexiones SSH (panel flotante, F6).
    connections: ConnectionsState,
    /// Vista previa de archivos (F8): divide la zona central cuando tiene pestañas.
    preview: PreviewState,
    /// Servidores web de prueba (paleta: "Servidor web"), uno por carpeta; se detienen al soltarlos.
    web_servers: Vec<kuntur_serve::WebServer>,
    /// Gestor de MCP por sesión y comandos con atajo (F10).
    mcp: McpState,
    /// IA local (ajustes v0.2.1): LM Studio, Ollama… y sus modelos.
    local_ai: LocalAiState,
    home: Option<PathBuf>,
    /// Anotar la carpeta de la sesión activa entre las recientes (no en las pruebas de humo).
    record_folders: bool,
    /// F5b: estado exacto por hooks / OSC 7501, worktrees, instalador de ganchos.
    exact: ExactAgents,
    /// Bienvenida de las sesiones nuevas (Ronda 2, ver `welcome_view.rs`).
    welcome: welcome_view::WelcomeState,
    /// Mejora 7 (2026-12): agentes para reanudar al volver a abrir (ver `agent_resume_view.rs`).
    resume: agent_resume_view::ResumeState,
    /// Ctrl+Tab por uso reciente (Fase 1, ver `ctrl_tab_view.rs`).
    ctrl_tab: ctrl_tab_view::CtrlTabState,
    /// Avisar antes de cerrar (Fase 1, ver `close_confirm_view.rs`).
    close_confirm: close_confirm_view::CloseConfirmState,
    /// Fase 1, mejora 1: estado de git por carpeta y por sesión (caché; ver `git_view.rs`).
    git: git_view::GitState,
    /// Guardarraíl de comandos peligrosos (Fase 2): pedidos pendientes y registro.
    guard: guard_view::GuardState,
    /// Fase 2: editor de prompt (Ctrl+Shift+G), su historial y la cola de prompts de cada sesión.
    prompt: prompt_editor_view::PromptState,
    /// Fase 2: plantillas de sesión (campo en edición; ver `templates_view.rs`).
    templates: templates_view::TemplatesState,
    /// Fase 2: bandeja de atención (ver `inbox_view.rs`).
    inbox: inbox_view::InboxState,
    /// Fase 2, mejora 9: comentarios en el diff (ver `diff_notes_view.rs`).
    notes: diff_notes_view::NotesState,
    /// Fase 2, mejoras 10 y 11: ciclo del worktree y estado del PR (ver `worktree_view.rs`).
    wt: worktree_view::WtState,
    /// Fase 3: insignias que ponen los scripts (`kuntur badge`).
    cli: control_view::CliState,
    /// Fase 3: atajo global del sistema (terminal desplegable).
    hotkey: hotkey_view::HotkeyState,
    /// Fase 3: compatibilidad tmux para los agent teams de Claude Code (ver `tmux_view.rs`).
    tmux: tmux_view::TmuxState,
    /// Fase 3: control desde el celular (ver `mobile_view.rs`).
    mobile: mobile_view::MobileState,
    /// Fase 3: ícono en la bandeja del sistema y ventana oculta (ver `tray_view.rs`).
    tray: tray_view::TrayState,
    /// Fase 3: hoja de atajos (Ctrl+Shift+H, ver `shortcuts_view.rs`).
    shortcuts: shortcuts_view::ShortcutsState,
    /// Fase 3: pestañas cerradas para reabrir (Ctrl+Shift+Z, ver `reopen_view.rs`).
    closed: crate::closed_tabs::ClosedTabs,
    /// Fase 3: notas por sesión (ver `session_note_view.rs`).
    session_notes: session_note_view::NoteState,
    /// Fase 3: selector del color de la carpeta (ver `folder_color_view.rs`).
    color_pick: folder_color_view::ColorPickState,
    /// Alto de la ventana en el último dibujo: los paneles flotantes se achican con él (Fase 3).
    viewport_h: f32,
    _monitor: Task<()>,
    _activation: Subscription,
    /// Modo claro/oscuro y acento de Windows leídos por última vez (tema automático, acento).
    system_look: crate::system_theme::SystemLook,
    /// Aviso de GPUI cuando Windows cambia de modo claro/oscuro.
    _appearance: Subscription,
    /// Relectura periódica del acento de Windows (ver `system_theme`).
    _system_poll: Task<()>,
}

/// Segundos Unix de ahora.
fn now_secs() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

/// Catálogo con los agentes extra de la configuración.
fn catalog_from(settings: &Settings) -> Catalog {
    let extra: Vec<ExtraAgent> = settings
        .agents
        .iter()
        .map(|a| ExtraAgent {
            name: a.name.clone(),
            command: a.command.clone(),
            args: a.args.clone(),
            letter: a.letter,
            color: a.color.clone(),
            image_paste: a.image_paste.clone(),
        })
        .collect();
    Catalog::with_extra(&extra)
}

impl Workspace {
    #[expect(
        clippy::too_many_lines,
        reason = "arma el estado inicial de toda la ventana; pendiente de dividir"
    )]
    pub fn new(window: &mut Window, cx: &mut Context<Self>, settings: Settings, config_path: Option<PathBuf>) -> Self {
        crate::i18n::set(crate::i18n::resolve(
            settings.language,
            crate::i18n::system_locale().as_deref(),
        ));
        crate::density::set(settings.density);
        let system_look = crate::system_theme::read();
        let theme_id = settings.theme_for(system_look.light);
        let theme = Self::themed(theme_id, &settings, system_look);
        let mono_font = crate::fonts::resolve_mono(settings.terminal_font.as_deref(), &theme.fonts.mono, cx);
        let ui_font = crate::fonts::resolve_ui(settings.ui_font.as_deref(), &theme.fonts.ui, cx);
        let catalog = Arc::new(catalog_from(&settings));
        let mut this = Self {
            sessions: SessionList::new(),
            config_path,
            next_preamble: None,
            theme_id,
            colors: UiColors::from_theme_with(&theme, Self::backdrop_for(&settings)),
            mono_font,
            ui_font,
            theme,
            settings,
            palette: None,
            palette_scroll: ScrollHandle::new(),
            palette_files: None,
            overview: None,
            block_menu: None,
            taskbar: None,
            focus: cx.focus_handle(),
            agent_query: String::new(),
            search_focus: cx.focus_handle(),
            catalog,
            running: Vec::new(),
            busy: HashSet::new(),
            installed: Vec::new(),
            alerts: AlertTracker::default(),
            badges: HashMap::new(),
            toasts: crate::notify::ToastGate::default(),
            toast: toast_view::ToastState::default(),
            sandbox: sandbox_view::SandboxState::default(),
            settings_panel: SettingsPanel::default(),
            tab_marquee: TabMarquee::default(),
            tab_menu: None,
            shells: Vec::new(),
            shell_menu: None,
            menu_nav: crate::menu_nav::MenuNav::default(),
            update: UpdateState::default(),
            window_active: window.is_window_active(),
            codex_limits: None,
            limits_log: open_limits_log(),
            today_usage: cx.new(|_| usage_today::TodayUsage::default()),
            ram: None,
            visible: crate::idle::VisibleTracker::default(),
            files: FilesState::new(cx),
            usage: UsageState::default(),
            audit: AuditState::new(cx),
            database: DatabaseState::new(cx),
            connections: ConnectionsState::default(),
            preview: PreviewState::default(),
            web_servers: Vec::new(),
            mcp: McpState::default(),
            local_ai: LocalAiState::default(),
            home: home_dir(),
            record_folders: true,
            exact: ExactAgents::default(),
            limit_alerts: crate::limit_alerts::LimitAlerts::default(),
            alerting: alerts_view::AlertingState::default(),
            split: split_view::SplitState::default(),
            names: names_view::NamesState::default(),
            working: working_view::WorkingState::default(),
            chat_search: chat_search_view::ChatSearch::default(),
            project: project_view::ProjectState::default(),
            memory: memory_view::MemoryState::default(),
            steps: steps_view::StepsState::default(),
            compare: compare_view::CompareState::default(),
            background: background_view::BackgroundAgents::default(),
            welcome: welcome_view::WelcomeState::default(),
            resume: agent_resume_view::ResumeState::default(),
            ctrl_tab: ctrl_tab_view::CtrlTabState::default(),
            close_confirm: close_confirm_view::CloseConfirmState::default(),
            git: git_view::GitState::default(),
            guard: guard_view::GuardState::default(),
            prompt: prompt_editor_view::PromptState::default(),
            templates: templates_view::TemplatesState::default(),
            inbox: inbox_view::InboxState::default(),
            notes: diff_notes_view::NotesState::new(cx),
            wt: worktree_view::WtState::default(),
            cli: control_view::CliState::default(),
            hotkey: hotkey_view::HotkeyState::default(),
            tmux: tmux_view::TmuxState::default(),
            mobile: mobile_view::MobileState::default(),
            tray: tray_view::TrayState::default(),
            shortcuts: shortcuts_view::ShortcutsState::default(),
            closed: crate::closed_tabs::ClosedTabs::default(),
            session_notes: session_note_view::NoteState::new(cx),
            color_pick: folder_color_view::ColorPickState::default(),
            viewport_h: f32::from(window.viewport_size().height),
            _monitor: Self::spawn_monitor(cx),
            _activation: cx.observe_window_activation(window, |this, window, cx| {
                this.window_active = window.is_window_active();
                if !this.window_active {
                    this.ctrl_tab_blur(cx);
                }
                this.clear_visible_badge();
                cx.notify();
            }),
            system_look,
            _appearance: cx.observe_window_appearance(window, |this, window, cx| {
                this.sync_system_look(window, cx);
                // Después de avisar, GPUI pone el modo del marco del sistema: un momento después se
                // vuelve a poner el del tema.
                cx.spawn_in(window, async move |this, cx| {
                    cx.background_executor().timer(Duration::from_millis(100)).await;
                    let _ = this.update_in(cx, |w, window, _| w.apply_window_frame(window));
                })
                .detach();
            }),
            _system_poll: Self::spawn_system_poll(window, cx),
        };
        apply_to_kit(&this.theme, cx);
        this.preview.restore_ratio(this.settings.preview_ratio);
        // Windows 11: Mica detrás del degradado, marco oscuro o claro y borde de acento.
        this.apply_window_frame(window);
        // El último dato guardado: el anillo se ve desde el arranque, antes de la primera lectura.
        this.codex_limits = this.limits_log.latest(AgentKind::Codex).cloned();
        this.exact.claude_limits = this.limits_log.latest(AgentKind::ClaudeCode).cloned();
        this.seed_limit_alerts();
        this.start_exact(window, cx);
        // Fase 3: `TMUX` y `tmux` en el PATH de las terminales (antes de abrirlas).
        this.start_tmux(window, cx);
        // Fase 1: el × de la ventana y Alt+F4 preguntan antes si hay algo en marcha.
        Self::watch_window_close(window, cx);

        // Prueba de humo: n sesiones sin tocar la configuración guardada.
        let smoke_sessions = std::env::var("KUNTUR_SMOKE_SESSIONS")
            .ok()
            .and_then(|v| v.parse::<usize>().ok())
            .map(|n| n.clamp(1, 9));
        if let Some(n) = smoke_sessions {
            this.config_path = None;
            for _ in 0..n {
                this.add_session(None, None, None, window, cx);
            }
        } else {
            let saved = this.settings.sessions.clone();
            let screens = this.restore_screens_dir();
            for (index, s) in saved.into_iter().enumerate() {
                // Remotas: se reconectan solas; si su conexión ya no existe, se abren locales.
                if let Some(conn) = &s.connection
                    && this.open_remote(conn, s.cwd.clone(), Some(s.name.clone()), s.dock_ratio, window, cx)
                {
                    if let Some(id) = this.sessions.active_id()
                        && let Some(e) = this.sessions.get_mut(id)
                    {
                        e.value.manual_name = s.manual_name;
                    }
                    this.mcp_restore_last(&s);
                    this.inbox_restore(&s);
                    if let Some(id) = this.sessions.active_id() {
                        this.restore_note(id, &s);
                    }
                    continue;
                }
                this.sandbox_restore(&s);
                this.next_preamble = screens.as_deref().and_then(|d| Self::saved_screen(d, index, &s.name));
                this.add_session(Some(s.name.clone()), s.shell.clone(), s.dock_ratio, window, cx);
                // Ajustes v0.2: los config.toml anteriores no guardaban si el nombre se puso a mano.
                let manual = s.manual_name || !crate::sessions::is_default_name(&s.name);
                if let Some(id) = this.sessions.active_id()
                    && let Some(e) = this.sessions.get_mut(id)
                {
                    e.value.manual_name = manual;
                }
                if let Some(id) = this.sessions.active_id() {
                    this.restore_resume(id, &s);
                    this.restore_note(id, &s);
                }
                this.mcp_restore_last(&s);
                this.inbox_restore(&s);
            }
            this.restore_splits();
            // Ya se mostraron: no quedan en disco (pueden tener datos sensibles).
            if let Some(dir) = &screens {
                crate::screen_restore::clear(dir);
            }
            // La 0.7.2 las guardaba junto a `config.toml` (carpeta Roaming): no deben quedar ahí.
            if let Some(old) = this.config_path.as_deref().and_then(Path::parent) {
                crate::screen_restore::clear(&old.join("pantallas"));
            }
            if this.sessions.is_empty() {
                this.add_session(None, None, None, window, cx);
            }
            // Al arrancar, la bienvenida se ve en las sesiones locales (nuevas o restauradas: todas
            // empiezan con un shell limpio); `open_welcome` deja fuera las remotas.
            let ids: Vec<u64> = this.sessions.iter().map(|e| e.id).collect();
            for id in ids {
                this.open_welcome(id, window, cx);
            }
        }
        // Prueba de humo: bienvenida en la primera sesión (con carpetas recientes SINTÉTICAS, ver
        // `KUNTUR_SMOKE_RECENT` en `ghost.rs`); sin comandos, que la cerrarían.
        let smoke_welcome = std::env::var_os("KUNTUR_SMOKE_WELCOME").is_some();
        let first_id = this.sessions.iter().next().map(|e| e.id);
        if smoke_welcome && let Some(id) = first_id {
            // Favoritas SINTÉTICAS (`KUNTUR_SMOKE_FAVORITES`) y sin las recientes guardadas: la
            // captura nunca muestra las carpetas del usuario, y nada se guarda.
            this.config_path = None;
            this.record_folders = false;
            this.settings.recent_folders.clear();
            this.settings.favorite_folders = std::env::var("KUNTUR_SMOKE_FAVORITES").map_or_default(|v| {
                v.split(';')
                    .filter(|p| !p.trim().is_empty())
                    .map(str::to_string)
                    .collect()
            });
            this.open_welcome(id, window, cx);
        }

        // KUNTUR_SMOKE_INPUT escribe comandos solo en la primera sesión.
        let smoke_input = std::env::var("KUNTUR_SMOKE_INPUT").ok();
        let smoke_commands = smoke_input.as_ref().map_or(0, |i| i.split("\\n").count()) as u64;
        if let (Some(input), Some(first), false) = (smoke_input, this.sessions.iter().next(), smoke_welcome) {
            first.value.view.read(cx).send_smoke_input(input);
        }

        this.sessions.activate_index(0);
        this.focus_active(window, cx);

        // El tema de la prueba se aplica en vivo, sobre las sesiones ya abiertas (mismo camino que
        // un cambio de tema desde la interfaz).
        if let Some(id) = std::env::var("KUNTUR_SMOKE_THEME")
            .ok()
            .and_then(|k| ThemeId::from_key(&k))
        {
            this.config_path = None;
            this.set_theme(id, window, cx);
        }
        // Tema automático y acento de Windows de la prueba (con `KUNTUR_SMOKE_SYSTEM_MODE` y
        // `KUNTUR_SMOKE_ACCENT` se fingen el modo y el acento; ver `system_theme`). No se guarda.
        if std::env::var_os("KUNTUR_SMOKE_AUTO_THEME").is_some() {
            this.config_path = None;
            this.set_auto_theme(true, window, cx);
        }
        if std::env::var_os("KUNTUR_SMOKE_WINDOWS_ACCENT").is_some() {
            this.config_path = None;
            this.set_windows_accent(true, window, cx);
        }
        // Fondo de la ventana de la prueba (no se guarda).
        if let Ok(key) = std::env::var("KUNTUR_SMOKE_EFFECT") {
            let effect = match key.as_str() {
                "mica_alt" => WindowEffect::MicaAlt,
                "ninguno" => WindowEffect::None,
                "vidrio" => WindowEffect::Acrylic,
                _ => WindowEffect::Mica,
            };
            this.config_path = None;
            this.set_window_effect(effect, window, cx);
        }
        this.smoke_look(cx);
        Self::smoke_drag(window, cx);

        // Prueba de humo: paleta (con texto, o ya en "renombrar") o vista general abiertas, después de
        // los comandos (así se ven los recientes y las miniaturas).
        let after_commands = Duration::from_millis(2_500 + 600 * smoke_commands + 1_500);
        Self::smoke_palette(after_commands, window, cx);
        // Fase 2: paleta con su panel de acciones (Ctrl+K), plantillas y bandeja (datos sintéticos).
        this.smoke_palette_actions(after_commands, window, cx);
        this.smoke_templates(window, cx);
        this.smoke_inbox(window, cx);
        this.smoke_chat_search(window, cx);
        this.memory.open = std::env::var_os("KUNTUR_SMOKE_MEMORY").is_some();
        Self::smoke_overview(after_commands, window, cx);

        // Prueba de humo: menú del clic derecho de la pestaña activa.
        if std::env::var_os("KUNTUR_SMOKE_TAB_MENU").is_some() {
            this.smoke_tab_menu();
        }
        // Prueba de humo: menú de shells de "+" (se llena cuando termina la detección).
        if std::env::var_os("KUNTUR_SMOKE_SHELL_MENU").is_some() {
            this.shell_menu = Some(point(px(this.panel_width() + 160.), px(36.)));
        }
        // Prueba de humo: teclas para el menú que esté abierto.
        Self::smoke_menu_keys(window, cx);

        // Prueba de humo: panel completo, compacto o en "Archivos" (sin guardar).
        if let Ok(panel) = std::env::var("KUNTUR_SMOKE_PANEL") {
            this.config_path = None;
            match panel.as_str() {
                "compact" => this.settings.sidebar = SidebarMode::Icons,
                "files" => {
                    this.settings.sidebar = SidebarMode::Full;
                    this.smoke_open_files();
                }
                _ => this.settings.sidebar = SidebarMode::Full,
            }
            // Barra lateral (ronda 2): carpetas SINTÉTICAS, nunca las del usuario ni las de las
            // sesiones de la prueba.
            this.record_folders = false;
            this.settings.collapsed_sections.clear();
            this.settings.favorite_folders = vec![r"C:\demo\nodoterm".into()];
            this.settings.recent_folders = vec![
                r"C:\demo\api".into(),
                r"C:\demo\Descargas".into(),
                r"C:\demo\nodoterm".into(),
            ];
            if let Ok(keys) = std::env::var("KUNTUR_SMOKE_COLLAPSED") {
                this.settings.collapsed_sections = keys.split(',').map(str::to_string).collect();
            }
        }
        // Prueba de humo: estado de git con repositorios SINTÉTICOS (`KUNTUR_SMOKE_GIT`).
        this.smoke_git(cx);
        Self::smoke_steps(window, cx);
        Self::smoke_compare(window, cx);
        // Fase 2: PR inventados y acciones del worktree para las capturas.
        this.smoke_worktree();
        Self::smoke_wt_actions(window, cx);

        // Prueba de humo: vista de uso abierta con datos SINTÉTICOS (nunca el historial real) y el
        // período pedido ("hoy", "7", "30", "ano", "todo").
        if let Ok(period) = std::env::var("KUNTUR_SMOKE_USAGE") {
            this.config_path = None;
            this.usage.set_initial_period(&period);
            this.open_usage(window, cx);
        }

        // Prueba de humo: vista de auditoría con datos SINTÉTICOS (nunca el historial real); el valor
        // es el texto de búsqueda inicial (vacío = sin búsqueda).
        if let Ok(query) = std::env::var("KUNTUR_SMOKE_AUDIT") {
            this.config_path = None;
            this.audit.set_initial_query(&query);
            this.open_audit(window, cx);
        }

        // Prueba de humo: bases de datos INVENTADAS.
        this.smoke_database(window, cx);

        // Prueba de humo: "clic" en el agente instalado con ese id (como el usuario), a los 4 s.
        if let Ok(id) = std::env::var("KUNTUR_SMOKE_LAUNCH") {
            this.config_path = None;
            cx.spawn_in(window, async move |this, cx| {
                cx.background_executor().timer(Duration::from_secs(4)).await;
                let _ = this.update_in(cx, |w, window, cx| w.launch_agent(&id, window, cx));
            })
            .detach();
        }

        // Prueba de humo: insignias de alerta en las pestañas no activas (sin notificación).
        if std::env::var_os("KUNTUR_SMOKE_BADGES").is_some() {
            let ids: Vec<u64> = this.sessions.iter().skip(1).map(|e| e.id).collect();
            for (i, id) in ids.into_iter().enumerate() {
                this.badges.insert(id, u32::try_from(i + 1).unwrap_or(u32::MAX));
            }
        }

        // Prueba de humo: terminal acoplada ("open") de la primera sesión, abierta después de los
        // comandos de la principal; "reopen" además la oculta y la vuelve a mostrar.
        if let Ok(mode) = std::env::var("KUNTUR_SMOKE_DOCK") {
            this.config_path = None;
            let delay = Duration::from_millis(2_500 + 600 * smoke_commands + 1_500);
            let input = std::env::var("KUNTUR_SMOKE_DOCK_INPUT").ok();
            Self::smoke_dock(delay, input, mode == "reopen", window, cx);
        }
        // Prueba de humo del gestor de conexiones (conexiones sintéticas).
        this.smoke_connections(window, cx);

        // Prueba de humo de la vista previa (F8): archivos abiertos y enlaces subrayados.
        this.smoke_preview(Duration::from_millis(2_500 + 600 * smoke_commands + 1_500), window, cx);
        // Archivos editados que quedaron sin guardar (Kuntur se cerró de golpe). En las pruebas de
        // humo solo con `KUNTUR_SMOKE_RESTORE`.
        let smoke = std::env::vars_os().any(|(k, _)| k.to_string_lossy().starts_with("KUNTUR_SMOKE"));
        if !smoke || std::env::var_os("KUNTUR_SMOKE_RESTORE").is_some() {
            Self::restore_editor_backups(window, cx);
        }
        // 0.6.0: versiones viejas del historial del editor (en segundo plano).
        preview_view::prune_history(cx);

        // Prueba de humo del árbol remoto y la cola de transferencias (datos sintéticos, F7).
        this.smoke_files(window, cx);

        // F10: MCP por sesión (limpieza de temporales, capturas → vista previa, prueba de humo).
        this.start_mcp(window, cx);
        // Ajustes v0.2: panel de Configuración abierto para las capturas.
        this.smoke_settings(window, cx);
        // Ajustes v0.2.1: IA local con datos sintéticos.
        this.smoke_local_ai(cx);
        // Avisos flotantes de ejemplo para las capturas.
        this.smoke_toasts(cx);
        // Mejoras 6 y 7 (2026-12): ofertas de reanudar y vista previa de un prompt (sintéticas).
        this.smoke_resume(window, cx);
        Self::smoke_prompt_hover(window, cx);
        this.smoke_usage_card(cx);
        // Fase 1: ventanita de Ctrl+Tab y diálogo de cierre para las capturas.
        this.smoke_ctrl_tab(window, cx);
        this.smoke_close_confirm(window, cx);
        // Fase 2: editor de prompt y cola de prompts (texto y estado SINTÉTICOS).
        this.smoke_prompt_editor(window, cx);
        // Fase 3: control desde el celular en 127.0.0.1 para las capturas.
        this.smoke_mobile(cx);
        // Fase 3: sesión aislada (carpeta SINTÉTICA) para la captura del candado.
        this.smoke_sandbox(window, cx);
        // Fase 3: bandeja del sistema, notas, colores y hoja de atajos (datos SINTÉTICOS).
        this.smoke_tray(window, cx);
        this.sync_tray(window, cx);
        this.smoke_session_notes(window, cx);
        this.smoke_colors(cx);
        this.smoke_shortcuts(window, cx);
        // Ajustes v0.2: buscar versiones nuevas (10 s después de abrir y cada 24 h).
        this.start_updates(cx);
        // Fase 3: atajo global del sistema (apagado por defecto).
        this.apply_global_hotkey(window, cx);
        this.listen_toast_replies(window, cx);
        // Punto 5: los shells instalados, para "+" y la paleta.
        Self::detect_shells(cx);
        this
    }

    // ── Lecturas en segundo plano ───────────────────────────────────────────

    /// Cada 2 s (5 s con la ventana sin foco), fuera del hilo de la UI: agentes de cada sesión y
    /// RAM; cada 30 s, agentes instalados y límites de Codex. La UI solo recibe el resultado y
    /// solo se redibuja si cambió algo visible (ver `idle.rs`).
    fn spawn_monitor(cx: &mut Context<Self>) -> Task<()> {
        cx.spawn(async move |this, cx| {
            let mut sampler = Sampler::new();
            let mut last_slow: Option<std::time::Instant> = None;
            loop {
                let Ok((shells, catalog, measure)) = this.update(cx, |w, cx| {
                    let measure = if w.memory.open { Measure::Sessions } else { Measure::Own };
                    (w.shell_pids(cx), Arc::clone(&w.catalog), measure)
                }) else {
                    break;
                };
                let slow = crate::idle::slow_due(last_slow.map(|t| t.elapsed()));
                if slow {
                    last_slow = Some(std::time::Instant::now());
                }
                let (back, sample, slow) = cx
                    .background_executor()
                    .spawn(async move {
                        let sample = sampler.sample(&shells, &catalog, measure);
                        (sampler, sample, slow.then(|| slow_sample(&catalog)))
                    })
                    .await;
                sampler = back;
                let Ok(active) = this.update(cx, |w, cx| {
                    w.apply_sample(sample, slow, cx);
                    w.window_active
                }) else {
                    break;
                };
                cx.background_executor()
                    .timer(crate::idle::monitor_interval(active))
                    .await;
            }
        })
    }

    /// Shells de las terminales abiertas: la principal de cada sesión y su acoplada (aunque esté
    /// oculta: sus agentes siguen corriendo).
    fn shell_pids(&self, cx: &App) -> Vec<ShellRef> {
        let mut out = Vec::new();
        for e in self.sessions.iter() {
            if let Some(pid) = e.value.view.read(cx).pid() {
                out.push(ShellRef {
                    session: e.id,
                    docked: false,
                    pid,
                });
            }
            if let Some(pid) = e.value.dock.as_ref().and_then(|d| d.read(cx).pid()) {
                out.push(ShellRef {
                    session: e.id,
                    docked: true,
                    pid,
                });
            }
        }
        out
    }

    fn apply_sample(&mut self, sample: Sample, slow: Option<SlowSample>, cx: &mut Context<Self>) {
        self.running = sample.agents;
        self.busy = sample.busy;
        self.ram = sample.ram;
        self.memory_on_sample(sample.session_ram, cx);
        self.poll_exact(cx);
        self.sync_resume(cx);
        // Fase 2: la cola de prompts mira el estado exacto (OSC 7501) de esta lectura.
        self.flush_prompt_queues(cx);
        if let Some(slow) = slow {
            self.installed = slow.installed;
            self.apply_local_ai(slow.local);
            if let Some(l) = &slow.codex_limits {
                self.check_limits(AgentKind::Codex, l, cx);
            }
            self.set_codex_limits(slow.codex_limits);
        }
        self.poll_background(cx);
        self.check_alerts(cx);
        self.check_long_commands(cx);
        self.sync_keep_awake(cx);
        self.check_spend(cx);
        self.note_recent_folder(cx);
        self.prune_welcome(cx);
        self.prune_names();
        self.projects_on_sample(cx);
        self.steps_on_sample(cx);
        self.compare_on_sample(cx);
        self.git_on_sample(cx);
        self.inbox_on_sample(cx);
        self.wt_on_sample(cx);
        self.wt_check_gh(cx);
        // Fase 3: insignias de la CLI de pestañas cerradas o de procesos que terminaron.
        self.prune_cli_badges(cx);
        // Fase 3: el celular ve el estado nuevo (solo si cambió algo).
        self.mobile_publish(cx);
        self.sync_files(false, cx);
        // Ajustes v0.2: barra del agente (imágenes) de cada terminal.
        self.sync_image_bars(cx);
        self.sync_block_agents(cx);
        let now = self.visible_snapshot(cx);
        if self.visible.changed(now) {
            cx.notify();
        }
    }

    /// Lo que se ve de las lecturas del monitor (y lo que cambia sin avisar: carpeta de la
    /// terminal con el foco, estado de las pestañas remotas).
    fn visible_snapshot(&self, cx: &App) -> crate::idle::Visible {
        let now = now_secs();
        let rows = self
            .agent_rows(cx)
            .into_iter()
            .map(|r| {
                let since = r.exact.as_ref().map_or(r.started_at, |e| e.since);
                let mut shown = crate::agents_panel::format_elapsed(now.saturating_sub(since));
                // La caché del prompt baja sola con el tiempo.
                if let Some(cache) = r.cache(now) {
                    shown.push_str(&cache.label());
                }
                (r, shown)
            })
            .collect();
        let mut status = vec![self.focused_cwd(cx).map_or_default(|p| p.display().to_string())];
        for e in self.sessions.iter() {
            // El nombre sigue a la carpeta y al chat.
            status.push(self.tab_label(e.id, cx));
            if let Some(r) = &e.value.remote {
                status.push(format!("{}:{:?}:{:?}", e.id, r.main.state(), r.session.agents()));
            }
        }
        crate::idle::Visible {
            rows,
            ram_mb: crate::idle::ram_mb(self.ram),
            installed: self.installed.clone(),
            codex_limits: self.codex_limits.clone(),
            local: self.local_ai.providers.clone(),
            status,
            ..Default::default()
        }
        .with_badges(self.badges.iter().map(|(&k, &v)| (k, v)))
    }

    /// La terminal (principal o acoplada) de una sesión.
    fn terminal(&self, session: u64, docked: bool) -> Option<&Entity<TerminalView>> {
        let e = self.sessions.get(session)?;
        if docked {
            e.value.dock.as_ref()
        } else {
            Some(&e.value.view)
        }
    }

    /// Agentes corriendo, con el nombre de su sesión y el estado por actividad de su terminal.
    fn agent_rows(&self, cx: &App) -> Vec<AgentRow> {
        let rows = self
            .running
            .iter()
            .filter_map(|(sid, docked, agent)| {
                let entry = self.sessions.get(*sid)?;
                let view = self.terminal(*sid, *docked)?;
                Some(AgentRow {
                    session_id: *sid,
                    session_name: self.tab_label(entry.id, cx),
                    task: self.row_task(*sid, *docked, cx),
                    folder: self.folder_of(*sid, *docked, cx),
                    docked: *docked,
                    agent: agent.agent.clone(),
                    name: self.agent_name(&agent.agent),
                    pid: agent.pid,
                    state: state_for(view.read(cx).last_output_age()),
                    started_at: agent.started_at,
                    exact: None,
                })
            })
            .collect();
        self.with_exact(rows, cx)
    }

    fn agent_name(&self, id: &str) -> String {
        self.catalog
            .get(id)
            .map_or_else(|| "Agente".to_string(), |a| a.name.clone())
    }

    // ── Alertas (§12) ───────────────────────────────────────────────────────

    /// ¿Se está viendo la pestaña? Activa, sin otra vista encima y con la ventana enfocada.
    fn session_visible(&self, id: u64) -> bool {
        self.window_active && !self.view_open() && self.shown_sessions().contains(&id)
    }

    /// Compara la lectura nueva con la anterior: insignia en la pestaña y aviso para cada agente que
    /// quedó esperando o terminó en una pestaña que no se ve (flotante con Kuntur al frente, de
    /// Windows en segundo plano).
    fn check_alerts(&mut self, cx: &mut Context<Self>) {
        let seen: Vec<Observation> = self
            .agent_rows(cx)
            .into_iter()
            .map(|r| Observation {
                key: AgentKey {
                    session: r.session_id,
                    docked: r.docked,
                    pid: r.pid,
                },
                exact: r.exact_state(),
                agent: r.agent,
                state: r.state,
            })
            .collect();
        let open: HashSet<u64> = self.sessions.iter().map(|e| e.id).collect();
        let visible: Vec<u64> = open.iter().copied().filter(|&id| self.session_visible(id)).collect();
        let alerts = self
            .alerts
            .update(&seen, |id| visible.contains(&id), |id| open.contains(&id));
        if alerts.is_empty() {
            return;
        }
        let toasts = crate::notify::toasts_allowed_now(self.settings.alerts);
        self.toasts.retain(|id| open.contains(&id));
        let now = std::time::Instant::now();
        for alert in alerts {
            *self.badges.entry(alert.key.session).or_default() += 1;
            // Ajustes v0.2: por tipo y como mucho un aviso por sesión cada N min.
            let delivery = if self.settings.alerts && !self.is_quiet() {
                self.toasts.decide(
                    alert.key.session,
                    alert.kind,
                    self.window_active,
                    &self.settings.notifications,
                    now,
                )
            } else {
                crate::notify::Delivery::None
            };
            if delivery.in_app() {
                let toast = self.agent_toast(&alert, cx);
                self.show_toast(toast, cx);
            }
            if toasts && delivery.system() {
                self.system_toast(&alert, cx);
            }
        }
    }

    /// Al ver una pestaña, su insignia se limpia.
    fn clear_visible_badge(&mut self) {
        for id in self.shown_sessions() {
            if self.session_visible(id) {
                self.badges.remove(&id);
            }
        }
    }

    // ── Abrir agentes (§3) ──────────────────────────────────────────────────

    /// Clic en un agente instalado (o "Agentes: abrir …" en la paleta): escribe su comando y Enter en
    /// la terminal con foco de la sesión activa. Si esa terminal tiene otro programa corriendo (por
    /// ejemplo, otro agente), se abre una sesión nueva: nunca se le manda texto a algo que no es el
    /// shell.
    fn launch_agent(&mut self, id: &str, window: &mut Window, cx: &mut Context<Self>) {
        let Some(agent) = self.catalog.get(id).cloned() else {
            return;
        };
        let target = self.sessions.active_id().map(|sid| (sid, self.dock_has_focus(sid)));
        let free = target.filter(|t| !self.busy.contains(t));
        let (session, docked, delay) = if let Some((sid, docked)) = free {
            (sid, docked, Duration::ZERO)
        } else {
            self.new_session(window, cx);
            let Some(sid) = self.sessions.active_id() else { return };
            (sid, false, Duration::from_millis(1_500))
        };
        let shell = self.sessions.get(session).and_then(|e| e.value.shell.clone());
        // F10: con la configuración MCP y las opciones del perfil de la sesión.
        let line = self.agent_launch_line(session, &agent, ShellFlavor::from_program(shell.as_deref()), cx);
        if let Some(view) = self.terminal(session, docked) {
            view.read(cx).send_line(line, delay);
        }
        // Hasta la próxima lectura, la terminal cuenta como ocupada (un segundo clic no escribe encima).
        self.busy.insert((session, docked));
        self.hide_views();
        self.sessions.activate(session);
        self.focus_active(window, cx);
        cx.notify();
    }

    /// Vuelve a leer los agentes extra de `config.toml` y busca los instalados (en segundo plano).
    fn refresh_agents(&mut self, cx: &mut Context<Self>) {
        if let Some(path) = &self.config_path {
            let saved = Settings::load(path);
            self.settings.agents = saved.agents;
            self.settings.alerts = saved.alerts;
        }
        self.catalog = Arc::new(catalog_from(&self.settings));
        let catalog = Arc::clone(&self.catalog);
        cx.spawn(async move |this, cx| {
            let slow = cx
                .background_executor()
                .spawn(async move { slow_sample(&catalog) })
                .await;
            let _ = this.update(cx, |w, cx| {
                w.installed = slow.installed;
                w.set_codex_limits(slow.codex_limits);
                cx.notify();
            });
        })
        .detach();
    }

    /// Carpeta actual de la sesión activa (OSC 7 / OSC 9;9). Las remotas no: el panel "Archivos" lee
    /// el disco local y nunca debe mezclar local con remoto (el árbol remoto llega en F7).
    fn active_cwd(&self, cx: &App) -> Option<PathBuf> {
        self.sessions
            .active()
            .filter(|e| e.value.remote.is_none())
            .and_then(|e| e.value.view.read(cx).cwd())
    }

    // ── Sesiones ────────────────────────────────────────────────────────────

    fn add_session(
        &mut self,
        name: Option<String>,
        shell: Option<String>,
        dock_ratio: Option<f32>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let mut opts = Self::pane_options(shell.as_deref(), self.exact.next_session_dir.clone());
        opts.preamble = self.next_preamble.take().unwrap_or_default();
        // Fase 3: la sesión aislada envuelve su shell con `kuntur-hook.exe aislar`.
        let (opts, isolated) = self.sandbox_prepare(opts, cx);
        let name = name.unwrap_or_else(|| {
            let existing: Vec<&str> = self.sessions.iter().map(|e| e.name.as_str()).collect();
            next_default_name(&crate::sessions::shell_label(shell.as_deref()), &existing)
        });
        let view = self.new_terminal(opts, window, cx);
        let events = cx.subscribe_in(&view, window, |this, view, ev: &TerminalEvent, window, cx| match ev {
            TerminalEvent::TitleChanged | TerminalEvent::ProgressChanged => cx.notify(),
            TerminalEvent::Exited => {
                let id = this.sessions.iter().find(|e| &e.value.view == view).map(|e| e.id);
                if let Some(id) = id {
                    this.close_session(id, window, cx);
                }
            }
        });
        let id = self.sessions.push(
            name,
            Session {
                view,
                shell,
                dock: None,
                dock_state: DockState::with_ratio(dock_ratio),
                remote: None,
                manual_name: false,
                _events: events,
                _dock_events: None,
            },
        );
        self.mcp_new_session(id);
        self.sandbox_register(id, isolated);
        cx.notify();
    }

    fn new_session(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.new_session_with(None, window, cx);
    }

    /// Sesión nueva con un shell (línea de comando, ver `kuntur_term::shells`; `None` = el
    /// predeterminado).
    fn new_session_with(&mut self, shell: Option<String>, window: &mut Window, cx: &mut Context<Self>) {
        self.add_session(None, shell, None, window, cx);
        self.persist();
        self.hide_views();
        self.focus_active(window, cx);
    }

    fn rename_session(&mut self, id: u64, name: String, cx: &mut Context<Self>) {
        self.sessions.rename(id, name);
        if let Some(e) = self.sessions.get_mut(id) {
            e.value.manual_name = true;
        }
        self.persist();
        cx.notify();
    }

    /// Cierra la sesión (su PTY y el de su acoplada terminan al soltar las vistas). Cerrar la última cierra la ventana.
    fn close_session(&mut self, id: u64, window: &mut Window, cx: &mut Context<Self>) {
        let next = self.successor_after_close(id);
        // Fase 3: para reabrirla con Ctrl+Shift+Z.
        self.remember_closed(id, cx);
        if self.sessions.close(id).is_none() {
            return;
        }
        self.forget_note(id);
        self.forget_split(id);
        self.forget_closed_tab(id, next);
        self.badges.remove(&id);
        self.files_forget(id);
        self.inbox_forget(id);
        self.mcp_close_session(id);
        self.sandbox_closed(id, cx);
        self.persist();
        if self.sessions.is_empty() {
            window.remove_window();
            return;
        }
        self.focus_active(window, cx);
        cx.notify();
    }

    /// ¿Hay una vista (uso, auditoría o bases de datos) en lugar de la terminal?
    fn view_open(&self) -> bool {
        self.usage.open || self.audit.open || self.database.open || self.working.open
    }

    /// Vuelve a la terminal: oculta la vista abierta y suelta lo que tenía en memoria.
    fn hide_views(&mut self) {
        self.hide_usage();
        self.hide_audit();
        self.hide_database();
        self.working.open = false;
    }

    /// Activa una sesión y la muestra: si había una vista (uso, auditoría…) abierta, vuelve a la
    /// terminal (también al hacer clic en la pestaña que ya estaba activa).
    fn activate(&mut self, id: u64, window: &mut Window, cx: &mut Context<Self>) {
        let was_open = self.view_open();
        self.hide_views();
        if self.sessions.activate(id) || was_open {
            self.focus_active(window, cx);
            cx.notify();
        }
    }

    /// Lleva el teclado a la terminal activa —la principal o la acoplada, la que lo tuvo por última
    /// vez— (y el panel Archivos a su carpeta). Con la vista de uso o de auditoría abierta, el teclado
    /// queda en la ventana (Esc la cierra) y no en la terminal oculta. Ver la pestaña limpia su
    /// insignia.
    fn focus_active(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.clear_visible_badge();
        if self.usage.open || self.working.open || self.compare_cards_shown() {
            window.focus(&self.focus, cx);
            return;
        }
        if self.audit.open {
            window.focus(&self.audit.search_focus, cx);
            return;
        }
        if self.database.open {
            self.focus_database(window, cx);
            return;
        }
        if let Some(view) = self.sessions.active_id().and_then(|id| self.focus_target(id)) {
            view.update(cx, |v, cx| v.focus(window, cx));
        }
        self.sync_files(false, cx);
    }

    /// Doble clic en una pestaña (o "Renombrar…" en su menú): el campo de la paleta pasa a pedir el
    /// nombre nuevo, empezando por el que se ve en la pestaña (el título del chat, si hay un agente).
    fn start_rename(&mut self, id: u64, window: &mut Window, cx: &mut Context<Self>) {
        if self.sessions.get(id).is_none() {
            return;
        }
        let name = self.tab_label(id, cx);
        self.open_palette(window, cx);
        if let Some(p) = self.palette.as_mut() {
            p.start_rename(id, &name);
        }
        cx.notify();
    }

    // ── Panel izquierdo ─────────────────────────────────────────────────────

    /// Lleva el teclado al buscador de agentes (abre el panel completo si hace falta).
    fn focus_search(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.settings.sidebar == SidebarMode::Icons {
            self.set_sidebar(SidebarMode::Full, cx);
        }
        window.focus(&self.search_focus, cx);
        cx.notify();
    }

    /// Teclado con el buscador enfocado. Devuelve `false` para lo que no le toca (atajos Ctrl+Shift).
    fn on_search_key(&mut self, ev: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let ks = &ev.keystroke;
        let m = ks.modifiers;
        match ks.key.to_ascii_lowercase().as_str() {
            "escape" => {
                if self.agent_query.is_empty() {
                    self.focus_active(window, cx);
                } else {
                    self.agent_query.clear();
                }
            }
            "enter" => {
                let rows = self.agent_rows(cx);
                // Barra lateral (ronda 2): el primer agente que coincide; si no hay, la primera sesión.
                let first = crate::agents_panel::filter_rows(&rows, &self.agent_query)
                    .first()
                    .map(|r| r.session_id)
                    .or_else(|| {
                        self.sessions.iter().map(|e| e.id).find(|&id| {
                            let label = self.tab_label(id, cx);
                            crate::command_palette::matches(&self.agent_query, &label)
                        })
                    });
                if let Some(id) = first {
                    self.activate(id, window, cx);
                }
            }
            "backspace" if m.control => self.agent_query.clear(),
            "backspace" => {
                self.agent_query.pop();
            }
            "v" if m.control && !m.alt && !m.shift => {
                if let Some(text) = cx.read_from_clipboard().and_then(|i| i.text()) {
                    let line = text.lines().next().unwrap_or("");
                    self.agent_query.extend(line.chars().filter(|c| !c.is_control()));
                }
            }
            _ if m.control && !m.alt => return false,
            _ => {
                if let Some(text) = ks.key_char.as_deref() {
                    if self.agent_query.chars().count() < 60 {
                        self.agent_query.extend(text.chars().filter(|c| !c.is_control()));
                    }
                } else {
                    return false;
                }
            }
        }
        cx.notify();
        true
    }

    fn toggle_sidebar(&mut self, cx: &mut Context<Self>) {
        let mode = match self.settings.sidebar {
            SidebarMode::Icons => SidebarMode::Full,
            SidebarMode::Full => SidebarMode::Icons,
        };
        self.set_sidebar(mode, cx);
    }

    fn set_sidebar(&mut self, mode: SidebarMode, cx: &mut Context<Self>) {
        self.settings.sidebar = mode;
        self.persist();
        cx.notify();
    }

    // ── Fondo de la ventana (Mica) ──────────────────────────────────────────

    /// Lo que hay detrás de la ventana según el efecto elegido (nada si este Windows no lo tiene).
    fn backdrop_for(settings: &Settings) -> crate::theme_bridge::Backdrop {
        let effect = crate::window_effect::supported(settings.window_effect);
        crate::theme_bridge::Backdrop::of(effect, settings.glass)
    }

    /// Efecto, modo claro/oscuro del marco y borde de acento, según la configuración y el tema.
    fn apply_window_frame(&self, window: &Window) {
        let a = self.theme.ui.accent;
        let accent = (u32::from(a.r) << 16) | (u32::from(a.g) << 8) | u32::from(a.b);
        crate::window_effect::apply(window, self.settings.window_effect, accent, self.theme.is_light());
    }

    /// Configuración: Mica, Mica Alt, vidrio o ninguno.
    fn set_window_effect(&mut self, effect: WindowEffect, window: &mut Window, cx: &mut Context<Self>) {
        self.settings.window_effect = effect;
        self.refresh_backdrop(cx);
        self.apply_window_frame(window);
    }

    /// Configuración: transparencia del vidrio (0–100).
    fn set_glass(&mut self, glass: u8, cx: &mut Context<Self>) {
        let glass = glass.min(100);
        if glass != self.settings.glass {
            self.settings.glass = glass;
            self.refresh_backdrop(cx);
        }
    }

    /// Recalcula los colores con el fondo de ventana elegido (también el de las terminales) y guarda.
    fn refresh_backdrop(&mut self, cx: &mut Context<Self>) {
        self.colors = UiColors::from_theme_with(&self.theme, Self::backdrop_for(&self.settings));
        let (palette, background) = (palette_from(&self.theme), self.colors.terminal);
        for view in self.all_terminals() {
            view.update(cx, |v, cx| v.set_palette(palette.clone(), background, cx));
        }
        self.persist();
        cx.notify();
    }

    // ── Fuente ──────────────────────────────────────────────────────────────

    /// Cambia el tamaño de letra de todas las terminales (9–28 pt) y lo guarda.
    fn set_font_size(&mut self, size: f32, cx: &mut Context<Self>) {
        let size = Settings::clamp_font(size);
        if (size - self.settings.font_size).abs() < f32::EPSILON {
            return;
        }
        self.settings.font_size = size;
        for view in self.all_terminals() {
            view.update(cx, |v, cx| v.set_font(self.mono_font.clone(), size, cx));
        }
        self.persist();
        cx.notify();
    }

    /// Vuelve a elegir las fuentes (la del usuario, la del tema o la de respaldo; carga la
    /// incluida si hace falta) y las aplica a todas las terminales.
    fn apply_fonts(&mut self, cx: &mut Context<Self>) {
        self.mono_font = crate::fonts::resolve_mono(self.settings.terminal_font.as_deref(), &self.theme.fonts.mono, cx);
        self.ui_font = crate::fonts::resolve_ui(self.settings.ui_font.as_deref(), &self.theme.fonts.ui, cx);
        for view in self.all_terminals() {
            view.update(cx, |v, cx| {
                v.set_font(self.mono_font.clone(), self.settings.font_size, cx);
            });
        }
        cx.notify();
    }

    /// Fuente de la terminal (`None` = la del tema); se guarda.
    pub(super) fn set_terminal_font(&mut self, name: Option<SharedString>, cx: &mut Context<Self>) {
        self.settings.terminal_font = name.map(|n| n.to_string());
        self.apply_fonts(cx);
        self.persist();
    }

    /// Fuente de la interfaz (`None` = la del tema); se guarda.
    pub(super) fn set_ui_font(&mut self, name: Option<SharedString>, cx: &mut Context<Self>) {
        self.settings.ui_font = name.map(|n| n.to_string());
        self.apply_fonts(cx);
        self.persist();
    }

    /// Pareja de fuentes: interfaz y terminal a la vez; se guardan.
    fn set_font_pair(&mut self, ui: &str, mono: &str, cx: &mut Context<Self>) {
        self.settings.ui_font = Some(ui.to_string());
        self.settings.terminal_font = Some(mono.to_string());
        self.apply_fonts(cx);
        self.persist();
    }

    /// Prueba de humo: estilo de pestaña, sitio del uso, transparencia y pareja de fuentes.
    fn smoke_look(&mut self, cx: &mut Context<Self>) {
        let var = |name: &str| std::env::var(name).ok();
        if let Some(style) = var("KUNTUR_SMOKE_TABS") {
            self.config_path = None;
            self.settings.tab_style = match style.as_str() {
                "capsula" => TabStyle::Pill,
                "unida" => TabStyle::Joined,
                "color_agente" => TabStyle::AgentColor,
                _ => TabStyle::Halo,
            };
        }
        self.working.open = var("KUNTUR_SMOKE_WORKING").is_some();
        if let Some(saved) = var("KUNTUR_SMOKE_SPLIT") {
            self.config_path = None;
            self.settings.splits = vec![saved];
            self.restore_splits();
        }
        if var("KUNTUR_SMOKE_USAGE_TOP").is_some() {
            self.config_path = None;
            self.settings.usage_place = UsagePlace::Top;
        }
        if let Some(glass) = var("KUNTUR_SMOKE_GLASS").and_then(|v| v.parse().ok()) {
            self.config_path = None;
            self.set_glass(glass, cx);
        }
        if let Some(pair) = var("KUNTUR_SMOKE_FONTS").and_then(|v| v.parse::<usize>().ok())
            && let Some(&(ui, mono)) = crate::fonts::PAIRS.get(pair)
        {
            self.config_path = None;
            self.set_font_pair(ui, mono, cx);
        }
    }

    // ── Tema ────────────────────────────────────────────────────────────────

    /// El tema `id`, con el acento de Windows si está elegido y se pudo leer.
    fn themed(id: ThemeId, settings: &Settings, look: crate::system_theme::SystemLook) -> Theme {
        let theme = builtin(id);
        match (settings.windows_accent, look.accent) {
            (true, Some(accent)) => crate::theme_bridge::with_accent(&theme, accent),
            _ => theme,
        }
    }

    /// Elige un tema (miniaturas, paleta, ←/→). Con el tema automático, pasa a ser el tema claro o
    /// el oscuro según sea el tema; si no, el tema fijo.
    fn set_theme(&mut self, id: ThemeId, window: &mut Window, cx: &mut Context<Self>) {
        if self.settings.auto_theme {
            if builtin(id).is_light() {
                self.settings.light_theme = id.key().into();
            } else {
                self.settings.dark_theme = id.key().into();
            }
        } else {
            self.settings.theme = id.key().into();
        }
        self.apply_theme(window, cx);
        self.persist();
    }

    /// Tema automático encendido o apagado. Al encenderlo, el tema actual queda como el claro o el
    /// oscuro (según sea); al apagarlo, el que se ve queda como tema fijo: nada salta.
    pub(super) fn set_auto_theme(&mut self, on: bool, window: &mut Window, cx: &mut Context<Self>) {
        if on == self.settings.auto_theme {
            return;
        }
        let key = self.theme_id.key().to_string();
        if on {
            if self.theme.is_light() {
                self.settings.light_theme = key;
            } else {
                self.settings.dark_theme = key;
            }
        } else {
            self.settings.theme = key;
        }
        self.settings.auto_theme = on;
        self.apply_theme(window, cx);
        self.persist();
    }

    /// Tema del modo claro (`light`) u oscuro de Windows para el tema automático.
    pub(super) fn set_mode_theme(&mut self, light: bool, id: ThemeId, window: &mut Window, cx: &mut Context<Self>) {
        if light {
            self.settings.light_theme = id.key().into();
        } else {
            self.settings.dark_theme = id.key().into();
        }
        self.apply_theme(window, cx);
        self.persist();
    }

    /// Usar (o no) el color de acento de Windows.
    pub(super) fn set_windows_accent(&mut self, on: bool, window: &mut Window, cx: &mut Context<Self>) {
        self.settings.windows_accent = on;
        if on {
            self.system_look = crate::system_theme::read();
        }
        self.apply_theme(window, cx);
        self.persist();
    }

    /// Vuelve a leer el modo y el acento de Windows; si cambió algo que se usa, cambia el tema.
    fn sync_system_look(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.settings.auto_theme && !self.settings.windows_accent {
            return;
        }
        let look = crate::system_theme::read();
        if look == self.system_look {
            return;
        }
        self.system_look = look;
        self.apply_theme(window, cx);
    }

    /// Cada `POLL_EVERY`: el acento de Windows no tiene aviso en GPUI (el modo sí, pero leerlo de
    /// nuevo también cubre un aviso perdido). Con las dos opciones apagadas no lee nada.
    fn spawn_system_poll(window: &Window, cx: &mut Context<Self>) -> Task<()> {
        cx.spawn_in(window, async move |this, cx| {
            loop {
                cx.background_executor().timer(crate::system_theme::POLL_EVERY).await;
                if this.update_in(cx, Workspace::sync_system_look).is_err() {
                    break;
                }
            }
        })
    }

    /// Aplica en vivo el tema que corresponde (el fijo o el del modo de Windows, con el acento de
    /// Windows si está elegido): ventana, barra, riel y todas las terminales. No guarda nada.
    fn apply_theme(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let id = self.settings.theme_for(self.system_look.light);
        let theme = Self::themed(id, &self.settings, self.system_look);
        self.colors = UiColors::from_theme_with(&theme, Self::backdrop_for(&self.settings));
        let palette = palette_from(&theme);
        for view in self.all_terminals() {
            view.update(cx, |v, cx| v.set_palette(palette.clone(), self.colors.terminal, cx));
        }
        apply_to_kit(&theme, cx);
        self.theme = theme;
        self.apply_window_frame(window);
        self.apply_fonts(cx);
        self.theme_id = id;
        cx.notify();
    }

    /// Todas las terminales: la principal y la acoplada (aunque esté oculta) de cada sesión.
    fn all_terminals(&self) -> Vec<Entity<TerminalView>> {
        self.sessions
            .iter()
            .flat_map(|e| std::iter::once(e.value.view.clone()).chain(e.value.dock.clone()))
            .collect()
    }

    /// Guarda la configuración (tema, riel, fuente y sesiones con nombre, shell y alto acoplado). En las pruebas
    /// de humo `config_path` es `None` y no se toca nada.
    /// Límites de Codex leídos de sus registros; sin dato nuevo queda el anterior (o el guardado).
    fn set_codex_limits(&mut self, limits: Option<Limits>) {
        let Some(limits) = limits else {
            return;
        };
        let _ = self.limits_log.record(AgentKind::Codex, &limits);
        self.codex_limits = Some(limits);
    }

    /// Guarda la lectura de límites de Claude Code (línea de estado) en el historial.
    pub(super) fn record_claude_limits(&mut self, limits: &Limits) {
        let _ = self.limits_log.record(AgentKind::ClaudeCode, limits);
    }

    /// Carpeta de las pantallas guardadas (idea 20). `None` sin configuración guardable (pruebas
    /// de humo: nunca leen ni escriben la pantalla del usuario) o con el ajuste apagado.
    fn restore_screens_dir(&self) -> Option<PathBuf> {
        if !self.settings.restaurar_pantalla {
            return None;
        }
        self.screens_dir()
    }

    /// Carpeta de las pantallas: la local (`%LOCALAPPDATA%`, no la Roaming de `config.toml`, que
    /// puede viajar al servidor con los perfiles móviles). `None` sin configuración guardable.
    fn screens_dir(&self) -> Option<PathBuf> {
        self.config_path
            .as_ref()
            .map(|_| crate::screen_restore::dir_in(&kuntur_config::dirs::local_dir()))
    }

    /// Lo que mostrará antes de su shell la sesión `index` de `config.toml`, si el archivo es de
    /// esa misma sesión (`name`).
    fn saved_screen(dir: &Path, index: usize, name: &str) -> Option<Vec<u8>> {
        let (text, saved) = crate::screen_restore::load(dir, index, name)?;
        let text = kuntur_term::restore::trim_saved(&text)?;
        let when = saved.and_then(|s| jiff::Timestamp::from_second(s).ok()).map(|t| {
            t.to_zoned_datetime(jiff::tz::TimeZone::system())
                .strftime("%d-%m-%Y %H:%M")
                .to_string()
        });
        let label = match when {
            Some(w) => format!("{} · {w}", crate::i18n::t(crate::i18n::T::RestoredScreen)),
            None => crate::i18n::t(crate::i18n::T::RestoredScreen).to_string(),
        };
        Some(kuntur_term::restore::preamble(&text, &label))
    }

    /// Al cerrar la ventana: guarda lo que se ve en cada sesión local, en el orden de
    /// `config.toml` (el mismo filtro que [`Self::persist`]). Las remotas no: se reconectan.
    pub(super) fn save_screens(&self, cx: &App) {
        let Some(dir) = self.screens_dir() else {
            return;
        };
        if !self.settings.restaurar_pantalla {
            crate::screen_restore::clear(&dir);
            return;
        }
        let items: Vec<crate::screen_restore::Saved> = self
            .sessions
            .iter()
            .filter(|e| self.teammate_leader(e.id).is_none())
            .enumerate()
            .filter(|(_, e)| e.value.remote.is_none())
            .filter_map(|(index, e)| {
                e.value
                    .view
                    .read(cx)
                    .saved_text()
                    .map(|text| crate::screen_restore::Saved {
                        index,
                        name: e.name.clone(),
                        text,
                    })
            })
            .collect();
        let _ = crate::screen_restore::save_all(&dir, &items);
    }

    fn persist(&mut self) {
        self.settings.sessions = self
            .sessions
            .iter()
            // Fase 3: las pestañas de los compañeros de un equipo no se restauran.
            .filter(|e| self.teammate_leader(e.id).is_none())
            .map(|e| {
                let (mcp, profile) = self.mcp_saved(e.id);
                SessionConfig {
                    name: e.name.clone(),
                    shell: e.value.shell.clone(),
                    dock_ratio: e.value.dock_state.saved_ratio(),
                    connection: e.value.remote.as_ref().map(|r| r.connection.clone()),
                    cwd: e.value.remote.as_ref().and_then(|r| r.main.cwd()),
                    mcp,
                    profile,
                    manual_name: e.value.manual_name,
                    note: self.note_saved(e.id),
                    inbox: self.inbox_saved(e.id),
                    sandbox: self.sandbox_saved(e.id),
                    agent: self.resume_saved(e.id),
                }
            })
            .collect();
        let saved: Vec<u64> = self
            .open_session_ids()
            .into_iter()
            .filter(|&id| self.teammate_leader(id).is_none())
            .collect();
        self.settings.splits = self.splits_to_save(&saved);
        if let Some(path) = &self.config_path {
            let _ = self.settings.save(path);
        }
    }

    // ── Paleta de comandos ──────────────────────────────────────────────────

    fn open_palette(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let agents = self
            .installed
            .iter()
            .filter_map(|id| self.catalog.get(id).map(|a| (a.id.clone(), a.name.clone())))
            .collect();
        self.connections.open = false;
        self.mcp.open = false;
        self.settings_panel.open = false;
        self.overview = None;
        self.inbox.open = false;
        let recent = self.palette_recent(cx);
        let state = PaletteState::with_agents(agents)
            .with_shells(self.shell_items())
            .with_recent(recent);
        self.palette = Some(self.with_palette_extras(state, cx));
        self.refresh_palette_files(cx);
        window.focus(&self.focus, cx);
        cx.notify();
    }

    fn close_palette(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.palette = None;
        self.focus_active(window, cx);
        cx.notify();
    }

    fn toggle_palette(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.palette.is_some() {
            self.close_palette(window, cx);
        } else {
            self.open_palette(window, cx);
        }
    }

    /// Ejecuta la acción elegida. "Renombrar" no cierra: el mismo campo pasa a pedir el nombre.
    fn run_action(&mut self, action: PaletteAction, window: &mut Window, cx: &mut Context<Self>) {
        if action == PaletteAction::RenameSession {
            if let (Some(e), Some(p)) = (self.sessions.active(), self.palette.as_mut()) {
                p.start_rename(e.id, &e.name);
            }
            cx.notify();
            return;
        }
        let launch = match action {
            PaletteAction::LaunchAgent(i) => self.palette.as_ref().and_then(|p| p.agents.get(i).cloned()),
            _ => None,
        };
        let worktree_agent = match action {
            PaletteAction::LaunchInWorktree(i) => self.palette.as_ref().and_then(|p| p.agents.get(i).cloned()),
            _ => None,
        };
        let isolated_agent = match action {
            PaletteAction::LaunchIsolated(i) => self.palette.as_ref().and_then(|p| p.agents.get(i).cloned()),
            _ => None,
        };
        let shell = match action {
            PaletteAction::NewSessionWith(i) => self.palette.as_ref().and_then(|p| p.shells.get(i).cloned()),
            _ => None,
        };
        self.close_palette(window, cx);
        match action {
            PaletteAction::NewSession => self.new_session_welcome(None, window, cx),
            PaletteAction::NewSessionWith(_) => {
                if shell.is_some() {
                    self.new_session_welcome(shell, window, cx);
                }
            }
            PaletteAction::CloseSession => {
                if let Some(id) = self.sessions.active_id() {
                    self.request_close_session(id, window, cx);
                }
            }
            PaletteAction::NextSession => self.cycle(true, window, cx),
            PaletteAction::PrevSession => self.cycle(false, window, cx),
            PaletteAction::ToggleDock => self.toggle_dock(window, cx),
            PaletteAction::Theme(id) => self.set_theme(id, window, cx),
            PaletteAction::RailFull => self.set_sidebar(SidebarMode::Full, cx),
            PaletteAction::RailIcons => self.set_sidebar(SidebarMode::Icons, cx),
            PaletteAction::PanelFiles => self.toggle_files(window, cx),
            PaletteAction::FontBigger => self.set_font_size(self.settings.font_size + FONT_STEP, cx),
            PaletteAction::FontSmaller => self.set_font_size(self.settings.font_size - FONT_STEP, cx),
            PaletteAction::FontReset => self.set_font_size(Settings::default().font_size, cx),
            PaletteAction::Usage => self.toggle_usage(window, cx),
            PaletteAction::Working => self.toggle_working(window, cx),
            PaletteAction::SearchChats => self.open_chat_search(window, cx),
            PaletteAction::CompareAgents => self.open_compare(window, cx),
            PaletteAction::ExportUsage => {
                self.open_usage(window, cx);
                self.export_usage(cx);
            }
            PaletteAction::EditPrices => {
                self.open_usage(window, cx);
                self.edit_prices(cx);
            }
            PaletteAction::Audit => self.toggle_audit(window, cx),
            PaletteAction::Database => self.toggle_database(window, cx),
            PaletteAction::ExportAudit => {
                self.open_audit(window, cx);
                self.export_audit(cx);
            }
            PaletteAction::RefreshAgents => self.refresh_agents(cx),
            PaletteAction::LaunchAgent(_) => {
                if let Some(id) = launch {
                    self.launch_agent(&id, window, cx);
                }
            }
            PaletteAction::LaunchInWorktree(_) => {
                if let Some(id) = worktree_agent {
                    self.launch_in_worktree(&id, window, cx);
                }
            }
            PaletteAction::LaunchIsolated(_) => {
                if let Some(id) = isolated_agent {
                    self.launch_isolated(&id, window, cx);
                }
            }
            PaletteAction::UnmarkIsolated => self.unmark_isolated(cx),
            PaletteAction::SendSelectionToDock => self.send_selection_to_dock(window, cx),
            PaletteAction::FindInOutput => {
                if let Some(view) = self.sessions.active_id().and_then(|id| self.focus_target(id)) {
                    view.update(cx, TerminalView::toggle_search);
                }
            }
            PaletteAction::CopyLastOutput => self.copy_last_output(cx),
            PaletteAction::FoldAll(folded) => {
                if let Some(view) = self.sessions.active_id().and_then(|id| self.focus_target(id)) {
                    view.update(cx, |v, cx| v.set_all_folded(folded, cx));
                }
            }
            PaletteAction::SendLastOutputToAgent => self.send_last_output_to_agent(window, cx),
            PaletteAction::SendSuggestion => self.send_suggestion(window, cx),
            PaletteAction::InstallClaudeHooks => self.open_installer(cx),
            PaletteAction::Connections => self.open_connections(window, cx),
            PaletteAction::Mcp => self.open_mcp(window, cx),
            PaletteAction::Settings => self.open_settings(None, window, cx),
            PaletteAction::LocalAiRefresh => self.refresh_local_ai(cx),
            PaletteAction::NewConnection => self.new_connection_form(window, cx),
            PaletteAction::Reconnect => self.reconnect_active(cx),
            PaletteAction::Overview => self.open_overview(window, cx),
            PaletteAction::ServeFolder => self.serve_folder(window, cx),
            PaletteAction::StopWebServers => self.stop_web_servers(cx),
            PaletteAction::Inbox => self.open_inbox(window, cx),
            PaletteAction::SaveTemplate => self.save_active_as_template(cx),
            PaletteAction::EditTemplates => {
                self.open_settings(Some(settings_view::Row::Templates), window, cx);
            }
            PaletteAction::OpenTemplate(i) => self.open_template(i, window, cx),
            PaletteAction::RenameSession => {}
        }
    }

    /// ¿La acción describe el estado actual? (tema y panel en uso: se marcan con ✓).
    fn is_current(&self, action: PaletteAction) -> bool {
        match action {
            PaletteAction::Theme(id) => id == self.theme_id,
            PaletteAction::RailFull => self.settings.sidebar == SidebarMode::Full,
            PaletteAction::RailIcons => self.settings.sidebar == SidebarMode::Icons,
            PaletteAction::PanelFiles => self.files_open(),
            PaletteAction::Usage => self.usage.open,
            PaletteAction::Working => self.working.open,
            PaletteAction::Audit => self.audit.open,
            PaletteAction::Database => self.database.open,
            PaletteAction::ToggleDock => self.dock_open(),
            _ => false,
        }
    }

    /// Teclado con la paleta abierta: todo se queda en el campo (nada llega a la terminal).
    fn on_palette_key(&mut self, ev: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        // Fase 2: Ctrl+K, el panel de acciones y los atajos del elemento elegido.
        if self.palette_item_key(ev, window, cx) {
            self.scroll_palette_to_selection();
            cx.notify();
            return;
        }
        let Some(p) = self.palette.as_mut() else {
            return;
        };
        let ks = &ev.keystroke;
        let m = ks.modifiers;
        match ks.key.to_ascii_lowercase().as_str() {
            "escape" => self.close_palette(window, cx),
            "enter" => match p.mode.clone() {
                // Ctrl+Enter en un comando reciente: se pega sin ejecutarlo.
                PaletteMode::Search => self.run_palette_choice(m.control, window, cx),
                PaletteMode::Rename { id, .. } => {
                    if let Some(name) = p.rename_value() {
                        self.close_palette(window, cx);
                        self.rename_session(id, name, cx);
                    }
                }
            },
            "up" => p.select_prev(),
            "tab" if m.shift => p.select_prev(),
            "down" | "tab" => p.select_next(),
            "backspace" if m.control => p.clear(),
            "backspace" => p.backspace(),
            "p" if m.control && m.shift => self.close_palette(window, cx),
            "v" if m.control && !m.alt => {
                if let Some(text) = cx.read_from_clipboard().and_then(|i| i.text()) {
                    p.insert(&text);
                }
            }
            // AltGr llega como Ctrl+Alt: también escribe (por ejemplo "@").
            _ if !m.control || m.alt => {
                if let Some(text) = ks.key_char.as_deref() {
                    p.insert(text);
                }
            }
            _ => {}
        }
        self.scroll_palette_to_selection();
        cx.notify();
    }

    fn cycle(&mut self, forward: bool, window: &mut Window, cx: &mut Context<Self>) {
        self.hide_views();
        if forward {
            self.sessions.next();
        } else {
            self.sessions.prev();
        }
        self.focus_active(window, cx);
        cx.notify();
    }

    // ── Teclado ─────────────────────────────────────────────────────────────

    /// Diálogos y campos que se quedan con el teclado. `true` si la tecla era para uno.
    fn dialog_key(&mut self, ev: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) -> bool {
        self.close_confirm_key(ev, window, cx)
            || self.ctrl_tab_key(ev, window, cx)
            || self.wt_confirm_key(ev, window, cx)
            || self.notes_key(ev, window, cx)
            || self.color_pick_key(ev, cx)
            || self.session_note_key(ev, window, cx)
            || self.project_key(ev, window, cx)
            || self.compare_key(ev, window, cx)
            || self.shortcuts_key(ev, window, cx)
    }

    /// Atajos de Kuntur. Se capturan antes que la terminal: con Ctrl+Shift no chocan con el shell.
    fn on_key(&mut self, ev: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        // Fase 1: diálogo de cierre y ventanita de Ctrl+Tab (y los números de las pestañas).
        if self.dialog_key(ev, window, cx) {
            cx.stop_propagation();
            return;
        }
        if self.palette.is_some() {
            self.on_palette_key(ev, window, cx);
            cx.stop_propagation();
            return;
        }
        if self.overview.is_some() {
            self.on_overview_key(ev, window, cx);
            cx.stop_propagation();
            return;
        }
        if self.chat_search_key(ev, window, cx) || self.inbox_key(ev, window, cx) {
            cx.stop_propagation();
            return;
        }
        if self.connections.open {
            self.on_connections_key(ev, window, cx);
            cx.stop_propagation();
            return;
        }
        if self.mcp.open {
            self.on_mcp_key(ev, window, cx);
            cx.stop_propagation();
            return;
        }
        if self.settings_panel.open {
            self.on_settings_key(ev, window, cx);
            cx.stop_propagation();
            return;
        }
        // Ajustes v0.2.1: Esc cierra el menú de un modelo local.
        let esc = ev.keystroke.key == "escape";
        if self.menu_key(ev, window, cx) || (esc && self.close_shell_menu(cx)) || self.local_menu_key(ev, cx) {
            cx.stop_propagation();
            return;
        }
        // Ajustes v0.2: árbol de archivos enfocado (flechas, F2, Supr, Ctrl+C/X/V…).
        // El vistazo rápido abierto se queda con el teclado aunque el árbol haya perdido el foco.
        if (self.files.focus.is_focused(window) || self.files.quicklook.is_open()) && self.on_files_key(ev, window, cx)
        {
            cx.stop_propagation();
            return;
        }
        if self.search_focus.is_focused(window) && self.on_search_key(ev, window, cx) {
            cx.stop_propagation();
            return;
        }
        if (self.database.open && self.on_database_key(ev, window, cx))
            || (self.audit.open && self.on_audit_key(ev, window, cx))
        {
            cx.stop_propagation();
            return;
        }
        // Fase 2: editor de prompt con el foco (Alt+Enter encola, Ctrl+Shift+G lo cierra).
        if self.prompt_editor_key(ev, window, cx) {
            cx.stop_propagation();
            return;
        }
        // Editor de archivos en la vista previa (Ctrl+S guarda; Esc cierra la pregunta) y Ctrl+Shift+K,
        // Markdown con formato o su código.
        if self.file_editor_key(ev, window, cx) || self.markdown_key(ev, cx) {
            cx.stop_propagation();
            return;
        }
        let m = ev.keystroke.modifiers;
        // F8: Esc cierra el menú de enlaces; sin menú sigue a la terminal (y al autocompletado, F9).
        if ev.keystroke.key == "escape" && !m.modified() && (self.close_link_menu(cx) || self.close_block_menu(cx)) {
            cx.stop_propagation();
            return;
        }
        if self.usage.open && self.on_usage_key(ev, window, cx)
            || self.working.open && self.on_working_key(ev, window, cx)
        {
            cx.stop_propagation();
            return;
        }
        // Bienvenida de una sesión nueva: Esc la cierra; escribir la cierra y la tecla sigue.
        if self.welcome_key(ev, window, cx) {
            cx.stop_propagation();
            return;
        }
        if is_toggle_key(
            &ev.keystroke.key,
            kuntur_term::Mods {
                ctrl: m.control,
                alt: m.alt,
                shift: m.shift,
            },
        ) && !m.platform
        {
            self.toggle_dock(window, cx);
            cx.stop_propagation();
            return;
        }
        // F10: comandos con atajo (de la sesión o globales).
        if !m.platform && self.run_shortcut_command(ev, window, cx) {
            cx.stop_propagation();
            return;
        }
        // Fase 3: hoja de atajos (Ctrl+Shift+H).
        if shortcuts_view::is_sheet_key(ev) {
            self.toggle_shortcuts(window, cx);
            cx.stop_propagation();
            return;
        }
        if !m.control || m.alt || m.platform {
            return;
        }
        let key = ev.keystroke.key.to_ascii_lowercase();
        match (m.shift, key.as_str()) {
            (true, "t") => self.new_session_welcome(None, window, cx),
            (true, "z") => self.reopen_closed(window, cx),
            (true, "w") => {
                if let Some(id) = self.sessions.active_id() {
                    self.request_close_session(id, window, cx);
                }
            }
            // Cambiar de lugar la pestaña activa (como en el navegador o VS Code).
            (true, "pageup") => self.shift_active_session(-1, cx),
            (true, "pagedown") => self.shift_active_session(1, cx),
            (false, "tab") => self.ctrl_tab(false, window, cx),
            (true, "tab") => self.ctrl_tab(true, window, cx),
            (true, "b") => self.toggle_sidebar(cx),
            (true, "e") => self.toggle_files(window, cx),
            (true, "p") => self.toggle_palette(window, cx),
            (true, "space") => self.toggle_overview(window, cx),
            (true, "i") => self.toggle_inbox(window, cx),
            (true, "u") => self.toggle_usage(window, cx),
            (true, "a") => self.toggle_audit(window, cx),
            (true, "d") => self.toggle_database(window, cx),
            (true, "s") => self.toggle_chat_search(window, cx),
            (true, "o") => self.toggle_connections(window, cx),
            (true, "m") => self.toggle_mcp(window, cx),
            (true, "r") => self.reconnect_active(cx),
            (true, "g") => self.toggle_prompt_editor(window, cx),
            (false, ",") => self.toggle_settings(None, window, cx),
            (_, "=" | "+") => self.set_font_size(self.settings.font_size + FONT_STEP, cx),
            (false, "-") => self.set_font_size(self.settings.font_size - FONT_STEP, cx),
            (false, "0") => self.set_font_size(Settings::default().font_size, cx),
            (false, d) if d.len() == 1 && ('1'..='9').contains(&d.chars().next().unwrap_or('0')) => {
                let n = d.parse::<usize>().unwrap_or(1);
                if self.sessions.activate_index(n - 1) {
                    self.hide_views();
                    self.focus_active(window, cx);
                    cx.notify();
                }
            }
            _ => return,
        }
        cx.stop_propagation();
    }

    // ── Dibujo ──────────────────────────────────────────────────────────────

    fn session_title(view: &Entity<TerminalView>, cx: &App) -> Option<String> {
        view.read(cx).title().map(short_title).filter(|t| !t.is_empty())
    }
}

/// Botón de un solo ícono: gris en reposo, color de texto y fondo sutil al pasar el mouse.
fn icon_button(id: impl Into<ElementId>, icon: IconName, c: &UiColors, tip: &'static str) -> Stateful<Div> {
    let (hover, text) = (c.hover, c.text);
    div()
        .id(id)
        .size(px(ICON_BUTTON))
        .flex_shrink_0()
        .rounded(px(7.))
        .flex()
        .items_center()
        .justify_center()
        .text_color(c.muted)
        .cursor_pointer()
        // Sin esto, la barra de título trataría el clic como arrastre de la ventana.
        .occlude()
        .hover(move |s| s.bg(hover).text_color(text))
        .tooltip(move |window, cx| Tooltip::new(tip).build(window, cx))
        .child(Icon::new(icon).size(px(16.)))
}

/// Barra de acento de 3 px pegada al borde izquierdo (elemento activo).
fn accent_bar(color: Hsla, height: f32) -> Div {
    div()
        .absolute()
        .left_0()
        .top(relative(0.5))
        .mt(px(-height / 2.))
        .w(px(3.))
        .h(px(height))
        .rounded_r(px(3.))
        .bg(color)
}

impl Workspace {
    /// Línea inferior de 22 px: carpeta actual a la izquierda y la RAM de Kuntur a la derecha.
    fn render_status_line(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let c = &self.colors;
        let remote = self.sessions.active_id().and_then(|id| self.remote_label(id));
        let cwd = self.focused_cwd(cx).map(|p| match &remote {
            Some(r) => format!("{r}:{}", p.display()),
            None => kuntur_files::display_path(&p, self.home.as_deref()),
        });
        let ram = match self.memory_total() {
            Some(total) => Some(format!("{} {total}", crate::i18n::t(crate::i18n::T::MemoryShort))),
            None => crate::idle::ram_mb(self.ram).map(|mb| format!("Kuntur · {mb} MB")),
        };
        let text = c.text;
        let update = self.render_update_status(cx);
        h_flex()
            .h(px(STATUS_LINE))
            .flex_shrink_0()
            .px(px(12.))
            .gap(px(12.))
            .items_center()
            // El marco de la ventana (como el panel lateral): la terminal es la tarjeta de encima.
            .bg(c.surface)
            .text_size(px(11.))
            .text_color(c.muted)
            .child(
                h_flex()
                    .flex_1()
                    .min_w_0()
                    .gap(px(6.))
                    .items_center()
                    .when_some(cwd, |this, cwd| {
                        this.child(Icon::new(IconName::Folder).size(px(12.)).flex_shrink_0())
                            .child(
                                div()
                                    .min_w_0()
                                    .whitespace_nowrap()
                                    .overflow_hidden()
                                    .text_ellipsis()
                                    .child(cwd),
                            )
                    }),
            )
            .children(update)
            .when_some(ram, |this, ram| {
                this.child(
                    div()
                        .id("ram")
                        .flex_shrink_0()
                        .whitespace_nowrap()
                        .cursor_pointer()
                        .hover(move |s| s.text_color(text))
                        .tooltip(|window, cx| Tooltip::new(crate::i18n::t(crate::i18n::T::MemoryTip)).build(window, cx))
                        .on_click(cx.listener(|this, _, _, cx| this.toggle_memory(cx)))
                        .child(ram),
                )
            })
    }

    /// Con un panel que se queda con el teclado, el texto por carácter no va a la terminal de atrás.
    fn sync_terminal_keyboard(&self, cx: &mut Context<Self>) {
        let keyboard_taken = self.palette.is_some()
            || self.overview.is_some()
            || self.connections.open
            || self.mcp.open
            || self.settings_panel.open
            || self.inbox.open
            || self.chat_search.open
            || self.project.editing()
            || self.compare_form_open()
            || self.compare_cards_shown()
            || self.close_confirm.is_open()
            || self.wt.confirm_open()
            || self.notes.editing()
            || self.shortcuts.open
            || self.session_notes.editing()
            || self.color_pick.is_open();
        if let Some(kb) = cx.try_global::<crate::terminal_view::TerminalKeyboard>()
            && kb.blocked != keyboard_taken
        {
            cx.global_mut::<crate::terminal_view::TerminalKeyboard>().blocked = keyboard_taken;
        }
    }
}

impl Render for Workspace {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.viewport_h = f32::from(window.viewport_size().height);
        self.note_recent_tab();
        self.inbox_note_active();
        self.sync_taskbar(window, cx);
        let c = self.colors.clone();
        self.update_marquee(window, cx);
        let palette = self.palette.as_ref().map(|p| self.render_palette(p, cx));
        let overview = self.render_overview(cx);
        let connections = self.connections.open.then(|| self.render_connections(cx));
        let mcp = self.mcp.open.then(|| self.render_mcp(cx));
        let settings = self.settings_panel.open.then(|| self.render_settings(cx));
        let file_menu = self.render_file_menu(cx);
        let quicklook = self.render_quicklook(cx);
        let link_menu = self.render_link_menu(cx);
        let block_menu = self.render_block_menu(cx);
        let local_menu = self.render_local_menu(cx);
        let tab_menu = self.render_tab_menu(cx);
        let shell_menu = self.render_shell_menu(cx);
        let toasts = self.render_toasts(cx);
        let ctrl_tab = self.render_ctrl_tab(cx);
        let close_confirm = self.render_close_confirm(cx);
        let inbox = self.render_inbox(cx);
        let chat_search = self.render_chat_search(cx);
        let memory = self.render_memory(cx);
        let compare = self.render_compare_form(cx);
        let wt_confirm = self.render_wt_confirm(cx);
        let shortcuts = self.render_shortcuts(cx);
        let color_pick = self.render_color_pick(cx);
        self.sync_web_visibility(cx);
        self.sync_terminal_keyboard(cx);
        v_flex()
            .relative()
            .size_full()
            .bg(c.window)
            .text_color(c.text)
            .font_family(self.ui_font.clone())
            .text_size(px(UI_TEXT))
            .capture_key_down(cx.listener(Self::on_key))
            .on_modifiers_changed(cx.listener(Self::on_ctrl_modifiers))
            // Soltar el separador de la acoplada: se guarda su alto.
            .on_drop(cx.listener(|this, _: &DockDrag, _, cx| {
                this.persist();
                cx.notify();
            }))
            .on_drop(cx.listener(|this, _: &split_view::SplitDrag, _, cx| {
                this.persist();
                cx.notify();
            }))
            // Soltar el borde del panel izquierdo o de la vista previa: se guarda su ancho.
            .on_drop(cx.listener(|this, _: &side_panel::PanelDrag, _, cx| {
                this.persist();
                cx.notify();
            }))
            .on_drop(cx.listener(|this, _: &files_panel::side::FilesDrag, _, cx| {
                this.persist();
                cx.notify();
            }))
            .on_drop(cx.listener(|this, _: &preview_view::PreviewDrag, _, cx| {
                this.settings.preview_ratio = this.preview.ratio_to_save();
                this.persist();
                cx.notify();
            }))
            // Resplandor del tema, entre el degradado y los paneles.
            .children(c.glow.map(|glow| div().absolute().inset_0().bg(glow)))
            .child(self.render_title_bar(cx))
            .child(
                h_flex()
                    .id("main-row")
                    .w_full()
                    .flex_1()
                    .min_h_0()
                    .on_drag_move(cx.listener(|this, ev: &DragMoveEvent<side_panel::PanelDrag>, _, cx| {
                        this.settings.panel_width = Some(side_panel::panel_width_for_pointer(
                            f32::from(ev.bounds.origin.x),
                            f32::from(ev.event.position.x),
                        ));
                        cx.notify();
                    }))
                    .on_drag_move(
                        cx.listener(|this, ev: &DragMoveEvent<files_panel::side::FilesDrag>, _, cx| {
                            this.settings.files_width = Some(files_panel::side::files_width_for_pointer(
                                f32::from(ev.bounds.right()),
                                f32::from(ev.event.position.x),
                            ));
                            cx.notify();
                        }),
                    )
                    .child(self.render_side_panel(window, cx))
                    .child(
                        v_flex()
                            .flex_1()
                            .min_w_0()
                            .h_full()
                            .child(div().flex_1().min_h_0().map(|this| {
                                if self.usage.open {
                                    this.child(self.render_usage(cx))
                                } else if self.audit.open {
                                    this.child(self.render_audit(window, cx))
                                } else if self.database.open {
                                    this.child(self.render_database(cx))
                                } else if self.working.open {
                                    this.child(self.render_working(cx))
                                } else {
                                    let terminals = self.render_sessions(cx);
                                    this.child(self.render_with_preview(terminals, cx))
                                }
                            }))
                            .child(self.render_status_line(cx)),
                    )
                    .children(self.render_files_side(window, cx)),
            )
            .children(palette)
            .children(inbox)
            .children(chat_search)
            .children(memory)
            .children(compare)
            .children(overview)
            .children(self.render_exact_overlay(cx))
            .children(connections)
            .children(mcp)
            .children(settings)
            .children(file_menu)
            .children(quicklook)
            .children(link_menu)
            .children(block_menu)
            .children(local_menu)
            .children(tab_menu)
            .children(shell_menu)
            .children(toasts)
            .children(ctrl_tab)
            .children(close_confirm)
            .children(wt_confirm)
            .children(shortcuts)
            .children(color_pick)
    }
}

/// Historial de límites en la carpeta de datos local; en las pruebas de humo, uno aparte para no
/// mezclar sus datos con los reales.
fn open_limits_log() -> kuntur_usage::LimitsLog {
    let dir = if crate::monitor::in_smoke_test() {
        std::env::temp_dir().join("kuntur-smoke")
    } else {
        kuntur_config::dirs::local_dir()
    };
    kuntur_usage::LimitsLog::open(dir.join("limites.jsonl"), now_secs_i64())
}

/// Ahora en segundos Unix (como los de los límites).
pub(super) fn now_secs_i64() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| i64::try_from(d.as_secs()).unwrap_or(i64::MAX))
}

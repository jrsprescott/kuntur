//! "Configuración" como los Ajustes del Sistema de macOS (botón ⚙, Ctrl+, o la paleta): una ventana
//! centrada con la **barra lateral** (buscador y secciones con su ícono de color) y, a la derecha, el
//! título de la sección y sus grupos "inset" (filas redondeadas separadas por una línea), con
//! interruptores, controles segmentados y los temas como miniaturas. Cada cambio se guarda al instante.
//!
//! Secciones: Apariencia (tema, tema automático con su tema claro y oscuro, color de acento de
//! Windows, fondo de la ventana, fuente de la interfaz, panel lateral, título que se desplaza), Terminal (fuente, tamaño, fuentes en Windows), Notificaciones, Idioma y
//! Actualizaciones.
//!
//! Teclado: escribir filtra las filas por su título o su explicación; ↑/↓ (o Tab) eligen la fila (y
//! la sección la sigue), ←/→ cambian el valor, Enter (o Espacio sin búsqueda) alterna, Esc borra la
//! búsqueda o cierra.

use kuntur_config::{CloseAction, Density, GlobalHotkey, GuardMode, Language, NotificationSettings, WindowEffect};

use super::*;
use crate::i18n::{self, Lang, T, t, tr};

/// Tamaño de la ventana de Configuración (se achica con la ventana de Kuntur).
const MODAL_W: f32 = 880.0;
const MODAL_H: f32 = 600.0;
const SIDEBAR_W: f32 = 220.0;
/// Columnas de la cuadrícula de temas.
const THEME_COLS: usize = 4;
/// Opciones del tiempo mínimo entre avisos (minutos; 0 = sin límite).
const INTERVALS: [u32; 5] = [0, 1, 5, 15, 30];
const LANGUAGES: [Language; 3] = [Language::Auto, Language::Es, Language::En];

/// Filas del panel, en el orden en que se ven (sección por sección): ↑/↓ las recorren así.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Row {
    Theme,
    ThemeMode,
    LightTheme,
    DarkTheme,
    WindowsAccent,
    TerminalFont,
    FontSize,
    UiFont,
    InstallFonts,
    Welcome,
    ResumeAgents,
    Sidebar,
    /// Fase 3: densidad cómoda o compacta.
    Density,
    WindowEffect,
    /// Apariencia de la 0.9.0 (`look_settings.rs`).
    Glass,
    TabStyle,
    FontPair,
    UsagePlace,
    Marquee,
    CtrlTabRecent,
    ConfirmClose,
    /// Botones del proyecto (0.10.0).
    ProjectButtons,
    /// Pasos de los agentes (0.10.0).
    AgentSteps,
    RestoreScreen,
    /// Fase 3: al cerrar la ventana, salir o seguir en la bandeja.
    CloseAction,
    Guard,
    /// Modo aislado para agentes (Fase 3): interruptor y límites del Job Object.
    Sandbox,
    SandboxMemory,
    SandboxCpu,
    PromptCtrlEnter,
    /// Fase 3: atajo global del sistema y su modo desplegable.
    GlobalHotkey,
    HotkeyDropdown,
    Language,
    Notify,
    Waiting,
    Permission,
    Finished,
    Limits,
    Interval,
    Background,
    /// Avisos de la 0.9.0 (`alerts_view.rs`).
    Reply,
    Quiet,
    QuietHours,
    Spend,
    SpendLimit,
    KeepAwake,
    UpdatesAuto,
    UpdatesNow,
    /// Plantillas de sesión (Fase 2): la lista se dibuja en `templates_view.rs`.
    Templates,
    /// Fase 3: compatibilidad tmux para los agent teams (`tmux_view.rs`).
    TmuxCompat,
    /// Fase 3: control desde el celular: interruptor, horas sin uso y la tarjeta del QR
    /// (`mobile_view.rs`).
    Mobile,
    MobileIdle,
    MobilePair,
    /// Editor de archivos (0.6.0): autoguardado, su pausa, formatear, ocultar secretos y posición.
    EditorAutosave,
    EditorAutosaveDelay,
    EditorSecrets,
    EditorFormat,
    EditorPosition,
}

impl Row {
    const ALL: [Row; 58] = [
        // Apariencia
        Row::Theme,
        Row::ThemeMode,
        Row::LightTheme,
        Row::DarkTheme,
        Row::WindowsAccent,
        Row::TabStyle,
        Row::FontPair,
        Row::UiFont,
        Row::UsagePlace,
        Row::WindowEffect,
        Row::Glass,
        Row::Sidebar,
        Row::Density,
        Row::Marquee,
        // Terminal
        Row::TerminalFont,
        Row::FontSize,
        Row::InstallFonts,
        Row::Welcome,
        Row::ResumeAgents,
        Row::CtrlTabRecent,
        Row::ConfirmClose,
        Row::CloseAction,
        Row::ProjectButtons,
        Row::RestoreScreen,
        Row::Guard,
        Row::Sandbox,
        Row::SandboxMemory,
        Row::SandboxCpu,
        Row::PromptCtrlEnter,
        Row::GlobalHotkey,
        Row::HotkeyDropdown,
        // Notificaciones
        Row::Notify,
        Row::Waiting,
        Row::Permission,
        Row::Finished,
        Row::Limits,
        Row::Interval,
        Row::Background,
        Row::Reply,
        Row::Quiet,
        Row::QuietHours,
        Row::Spend,
        Row::SpendLimit,
        Row::KeepAwake,
        // Idioma
        Row::Language,
        // Plantillas
        Row::Templates,
        // Agentes (Fase 3)
        Row::AgentSteps,
        Row::TmuxCompat,
        Row::Mobile,
        Row::MobileIdle,
        Row::MobilePair,
        // Editor (0.6.0)
        Row::EditorAutosave,
        Row::EditorAutosaveDelay,
        Row::EditorFormat,
        Row::EditorSecrets,
        Row::EditorPosition,
        // Actualizaciones
        Row::UpdatesAuto,
        Row::UpdatesNow,
    ];

    pub(super) fn index(self) -> usize {
        Row::ALL.iter().position(|&r| r == self).unwrap_or(0)
    }

    /// Depende del interruptor general de notificaciones.
    fn needs_notify(self) -> bool {
        matches!(
            self,
            Row::Waiting | Row::Permission | Row::Finished | Row::Limits | Row::Interval | Row::Background
        )
    }

    /// Depende del tema automático (tema claro y tema oscuro).
    fn needs_auto(self) -> bool {
        matches!(self, Row::LightTheme | Row::DarkTheme)
    }

    /// Solo tiene efecto en Windows (lee su modo o su acento).
    fn windows_only(self) -> bool {
        matches!(
            self,
            Row::ThemeMode | Row::LightTheme | Row::DarkTheme | Row::WindowsAccent | Row::Sandbox
        )
    }

    /// Título y explicación de la fila (lo que mira el buscador).
    pub(super) fn texts(self) -> (T, Option<T>) {
        match self {
            Row::Theme => (T::Theme, None),
            Row::ThemeMode => (T::ThemeMode, Some(T::ThemeModeHint)),
            Row::LightTheme => (T::LightTheme, Some(T::LightThemeHint)),
            Row::DarkTheme => (T::DarkTheme, Some(T::DarkThemeHint)),
            Row::WindowsAccent => (T::WindowsAccent, Some(T::WindowsAccentHint)),
            Row::WindowEffect => (T::WindowEffect, Some(T::WindowEffectHint)),
            Row::Glass => (T::Glass, Some(T::GlassHint)),
            Row::TabStyle => (T::TabStyleRow, Some(T::TabStyleHint)),
            Row::FontPair => (T::FontPair, Some(T::FontPairHint)),
            Row::UsagePlace => (T::UsagePlaceRow, Some(T::UsagePlaceHint)),
            Row::UiFont => (T::UiFont, None),
            Row::Sidebar => (T::SidePanel, None),
            Row::Density => (T::Density, Some(T::DensityHint)),
            Row::CloseAction => (T::CloseAction, Some(T::CloseActionHint)),
            Row::Marquee => (T::Marquee, Some(T::MarqueeHint)),
            Row::TerminalFont => (T::TerminalFont, None),
            Row::FontSize => (T::FontSize, None),
            Row::InstallFonts => (T::FontsWindows, Some(T::FontsWindowsHint)),
            Row::Welcome => (T::Welcome, Some(T::WelcomeHint)),
            Row::ResumeAgents => (T::ResumeAgents, Some(T::ResumeAgentsHint)),
            Row::CtrlTabRecent => (T::CtrlTabRecent, Some(T::CtrlTabRecentHint)),
            Row::AgentSteps => (T::StepSetting, Some(T::StepSettingHint)),
            Row::ProjectButtons => (T::TaskSetting, Some(T::TaskSettingHint)),
            Row::ConfirmClose => (T::ConfirmClose, Some(T::ConfirmCloseHint)),
            Row::RestoreScreen => (T::RestoreScreen, Some(T::RestoreScreenHint)),
            Row::Guard => (T::Guard, Some(T::GuardHint)),
            Row::Sandbox => (T::Sandbox, Some(T::SandboxHint)),
            Row::SandboxMemory => (T::SandboxMemory, Some(T::SandboxMemoryHint)),
            Row::SandboxCpu => (T::SandboxCpu, None),
            Row::PromptCtrlEnter => (T::PromptCtrlEnter, Some(T::PromptCtrlEnterHint)),
            Row::GlobalHotkey => (T::GlobalHotkey, Some(T::GlobalHotkeyHint)),
            Row::HotkeyDropdown => (T::HotkeyDropdown, Some(T::HotkeyDropdownHint)),
            Row::Notify => (T::NotifyEnabled, Some(T::NotifyEnabledHint)),
            Row::Waiting => (T::NotifyWaiting, None),
            Row::Permission => (T::NotifyPermission, None),
            Row::Finished => (T::NotifyFinished, None),
            Row::Limits => (T::NotifyLimits, Some(T::NotifyLimitsHint)),
            Row::Interval => (T::NotifyInterval, Some(T::NotifyIntervalHint)),
            Row::Background => (T::NotifyBackground, None),
            Row::Reply => (T::AlertReply, Some(T::AlertReplyHint)),
            Row::Quiet => (T::AlertQuiet, Some(T::AlertQuietHint)),
            Row::QuietHours => (T::AlertQuietHours, None),
            Row::Spend => (T::AlertSpend, Some(T::AlertSpendHint)),
            Row::SpendLimit => (T::AlertSpendLimit, None),
            Row::KeepAwake => (T::KeepAwake, Some(T::KeepAwakeHint)),
            Row::Language => (T::Language, None),
            // Variante de la Microsoft Store: actualiza la Store (`--features store`).
            Row::UpdatesAuto if super::update_view::STORE_BUILD => (T::UpdatesAuto, Some(T::UpdatesStore)),
            Row::UpdatesAuto => (T::UpdatesAuto, Some(T::UpdatesAutoHint)),
            Row::UpdatesNow => (T::UpdatesVersion, None),
            Row::Templates => (T::Templates, Some(T::TemplatesHint)),
            Row::TmuxCompat => (T::TmuxCompat, Some(T::TmuxCompatHint)),
            Row::Mobile => (T::Mobile, Some(T::MobileHint)),
            Row::MobileIdle => (T::MobileIdle, None),
            Row::MobilePair => (T::Mobile, Some(T::MobileScan)),
            Row::EditorAutosave => (T::EdAutosave, Some(T::EdAutosaveHint)),
            Row::EditorAutosaveDelay => (T::EdAutosaveDelay, None),
            Row::EditorSecrets => (T::EdSecrets, Some(T::EdSecretsHint)),
            Row::EditorFormat => (T::EdFormat, Some(T::EdFormatHint)),
            Row::EditorPosition => (T::EdPosition, Some(T::EdPositionHint)),
        }
    }
}

/// Secciones de la barra lateral, en orden.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Section {
    Appearance,
    Terminal,
    Notifications,
    Language,
    Templates,
    /// Fase 3: agent teams (tmux) y control desde el celular.
    Agents,
    /// 0.6.0: editor de archivos de la vista previa.
    Editor,
    Updates,
}

impl Section {
    const ALL: [Section; 8] = [
        Section::Appearance,
        Section::Terminal,
        Section::Notifications,
        Section::Language,
        Section::Templates,
        Section::Agents,
        Section::Editor,
        Section::Updates,
    ];

    /// Grupos "inset" de la sección (cada uno, una tarjeta redondeada con sus filas).
    fn groups(self) -> &'static [&'static [Row]] {
        match self {
            Section::Appearance => &[
                &[
                    Row::Theme,
                    Row::ThemeMode,
                    Row::LightTheme,
                    Row::DarkTheme,
                    Row::WindowsAccent,
                ],
                &[Row::TabStyle],
                &[Row::FontPair, Row::UiFont],
                &[Row::UsagePlace],
                &[Row::WindowEffect, Row::Glass],
                &[Row::Sidebar, Row::Density, Row::Marquee],
            ],
            Section::Terminal => &[
                &[Row::TerminalFont, Row::FontSize],
                &[Row::InstallFonts],
                &[Row::Welcome, Row::ResumeAgents],
                &[Row::CtrlTabRecent, Row::ConfirmClose, Row::CloseAction],
                &[Row::ProjectButtons],
                &[Row::RestoreScreen],
                &[Row::Guard],
                &[Row::Sandbox, Row::SandboxMemory, Row::SandboxCpu],
                &[Row::PromptCtrlEnter],
                &[Row::GlobalHotkey, Row::HotkeyDropdown],
            ],
            Section::Notifications => &[
                &[Row::Notify],
                &[Row::Waiting, Row::Permission, Row::Finished, Row::Limits],
                &[Row::Interval, Row::Background, Row::Reply],
                &[Row::Quiet, Row::QuietHours],
                &[Row::Spend, Row::SpendLimit],
                &[Row::KeepAwake],
            ],
            Section::Language => &[&[Row::Language]],
            Section::Templates => &[&[Row::Templates]],
            Section::Agents => &[
                &[Row::AgentSteps],
                &[Row::TmuxCompat],
                &[Row::Mobile, Row::MobileIdle, Row::MobilePair],
            ],
            Section::Editor => &[
                &[Row::EditorAutosave, Row::EditorAutosaveDelay],
                &[Row::EditorFormat, Row::EditorSecrets, Row::EditorPosition],
            ],
            Section::Updates => &[&[Row::UpdatesAuto, Row::UpdatesNow]],
        }
    }

    fn rows(self) -> Vec<Row> {
        self.groups().iter().flat_map(|g| g.iter().copied()).collect()
    }

    /// Sección donde está la fila.
    fn of(row: Row) -> Section {
        Section::ALL
            .into_iter()
            .find(|s| s.groups().iter().any(|g| g.contains(&row)))
            .unwrap_or(Section::Appearance)
    }

    /// Fila que se elige al pulsar la sección en la barra lateral.
    fn first_row(self) -> Row {
        self.groups()
            .first()
            .and_then(|g| g.first())
            .copied()
            .unwrap_or(Row::Theme)
    }

    fn title(self) -> T {
        match self {
            Section::Appearance => T::Appearance,
            Section::Terminal => T::SectionTerminal,
            Section::Notifications => T::Notifications,
            Section::Language => T::Language,
            Section::Templates => T::Templates,
            Section::Agents => T::SectionAgents,
            Section::Editor => T::SectionEditor,
            Section::Updates => T::Updates,
        }
    }

    fn icon(self) -> IconName {
        match self {
            Section::Appearance => IconName::Palette,
            Section::Terminal => IconName::SquareTerminal,
            Section::Notifications => IconName::Bell,
            Section::Language => IconName::Globe,
            Section::Templates => IconName::LayoutTemplate,
            Section::Agents => IconName::Bot,
            Section::Editor => IconName::FileCode,
            Section::Updates => IconName::RefreshCw,
        }
    }

    /// Color del cuadradito del ícono (con el glifo en blanco). Apariencia toma el acento del tema;
    /// las demás, colores fijos de la paleta de íconos, oscurecidos para que el blanco se lea.
    fn tint(self, c: &UiColors) -> Hsla {
        use crate::file_icons::{EXCEL, GREY, PURPLE, RED, for_theme};
        // Azul pizarra de las plantillas.
        const TEMPLATES_TINT: u32 = 0x005B_7BD5;
        // Verde azulado de los agentes (Fase 3).
        const AGENTS_TINT: u32 = 0x0021_9E8C;
        // Ámbar del editor (0.6.0).
        const EDITOR_TINT: u32 = 0x00C2_7C0E;
        let fixed = |hex: u32| -> Hsla { rgb(for_theme(hex, true)).into() };
        match self {
            Section::Appearance => c.accent,
            Section::Terminal => fixed(GREY),
            Section::Notifications => fixed(RED),
            Section::Language => fixed(PURPLE),
            Section::Templates => fixed(TEMPLATES_TINT),
            Section::Agents => fixed(AGENTS_TINT),
            Section::Editor => fixed(EDITOR_TINT),
            Section::Updates => fixed(EXCEL),
        }
    }
}

/// Texto para comparar en el buscador: minúsculas, sin tildes ni espacios en los extremos.
fn fold(text: &str) -> String {
    text.trim()
        .to_lowercase()
        .chars()
        .map(|ch| match ch {
            'á' | 'à' | 'ä' | 'â' => 'a',
            'é' | 'è' | 'ë' | 'ê' => 'e',
            'í' | 'ì' | 'ï' | 'î' => 'i',
            'ó' | 'ò' | 'ö' | 'ô' => 'o',
            'ú' | 'ù' | 'ü' | 'û' => 'u',
            'ñ' => 'n',
            other => other,
        })
        .collect()
}

/// Filas cuyo título o explicación (en `lang`) contiene la búsqueda; sin búsqueda, todas.
fn filter_rows(query: &str, lang: Lang) -> Vec<Row> {
    let q = fold(query);
    if q.is_empty() {
        return Row::ALL.to_vec();
    }
    Row::ALL
        .into_iter()
        .filter(|row| {
            let (label, hint) = row.texts();
            let mut text = fold(tr(lang, label));
            if let Some(h) = hint {
                text.push(' ');
                text.push_str(&fold(tr(lang, h)));
            }
            text.contains(&q)
        })
        .collect()
}

/// Fila siguiente (`forward`) o anterior entre las visibles, sin dar la vuelta. Si la actual quedó
/// oculta por la búsqueda, la primera visible.
fn step_visible(visible: &[Row], current: Row, forward: bool) -> Option<Row> {
    match visible.iter().position(|&r| r == current) {
        Some(i) => visible.get(crate::keynav::step(i, visible.len(), forward)).copied(),
        None => visible.first().copied(),
    }
}

/// Miniatura de un tema: fondo de su terminal, una barra con su acento y dos líneas de texto.
#[derive(Clone)]
struct Swatch {
    id: ThemeId,
    name: SharedString,
    bg: Hsla,
    window: Background,
    glow: Option<Background>,
    accent: Hsla,
    text: Hsla,
}

/// "Instalar en Windows" (fuentes incluidas, solo para el usuario actual).
#[derive(Clone, Debug, Default)]
pub(super) enum FontInstall {
    #[default]
    Idle,
    Running,
    Done(crate::fonts::InstallReport),
    Failed(String),
}

#[derive(Default)]
pub(super) struct SettingsPanel {
    pub(super) open: bool,
    /// Fila elegida (índice en `Row::ALL`); la sección de la derecha es la suya.
    selected: usize,
    /// Se usó el teclado: la fila elegida se marca.
    keyboard: bool,
    /// Texto del buscador de la barra lateral.
    query: String,
    swatches: Vec<Swatch>,
    /// Fuentes que se pueden elegir (incluidas + las del sistema), al abrir el panel.
    mono_options: Vec<SharedString>,
    ui_options: Vec<SharedString>,
    font_install: FontInstall,
    _font_install_task: Option<Task<()>>,
}

impl SettingsPanel {
    /// Elige la fila (clic en uno de sus controles).
    pub(super) fn select(&mut self, row: Row) {
        self.selected = row.index();
    }

    /// ¿La fila está elegida con el teclado? (se marca).
    pub(super) fn keyboard_on(&self, row: Row) -> bool {
        self.keyboard && self.selected == row.index()
    }

    fn row(&self) -> Row {
        Row::ALL[self.selected.min(Row::ALL.len() - 1)]
    }

    /// Filas que se ven con la búsqueda actual.
    fn visible_rows(&self) -> Vec<Row> {
        filter_rows(&self.query, i18n::current())
    }

    fn searching(&self) -> bool {
        !self.query.trim().is_empty()
    }

    /// Cambia la búsqueda; si la fila elegida quedó oculta, pasa a la primera que se ve.
    fn set_query(&mut self, query: String) {
        self.query = query;
        let visible = self.visible_rows();
        if !visible.contains(&self.row())
            && let Some(&first) = visible.first()
        {
            self.selected = first.index();
        }
    }
}

/// Siguiente / anterior opción de fuente: `None` (la del tema) y después la lista.
fn cycle_font(options: &[SharedString], current: Option<&str>, forward: bool) -> Option<SharedString> {
    let all: Vec<Option<&SharedString>> = std::iter::once(None).chain(options.iter().map(Some)).collect();
    let pos = all
        .iter()
        .position(|o| match (o, current) {
            (None, None) => true,
            (Some(a), Some(b)) => a.eq_ignore_ascii_case(b),
            _ => false,
        })
        .unwrap_or(0);
    let next = if forward {
        (pos + 1) % all.len()
    } else {
        (pos + all.len() - 1) % all.len()
    };
    all[next].cloned()
}

/// Opciones de "Fondo de la ventana", en orden.
const EFFECTS: [WindowEffect; 4] = [
    WindowEffect::Mica,
    WindowEffect::MicaAlt,
    WindowEffect::Acrylic,
    WindowEffect::None,
];
/// Modos del guardarraíl de comandos peligrosos (Fase 2), en el orden del control.
const GUARD_MODES: [GuardMode; 3] = [GuardMode::Ask, GuardMode::Block, GuardMode::Off];
/// Autoguardado del editor (0.6.0), en el orden del control segmentado.
const AUTOSAVES: [kuntur_config::AutoSave; 3] = [
    kuntur_config::AutoSave::Off,
    kuntur_config::AutoSave::OnBlur,
    kuntur_config::AutoSave::AfterDelay,
];
const AUTOSAVE_SECS: [u32; 4] = [1, 2, 5, 10];
/// Opciones del atajo global (Fase 3), en el orden del control segmentado.
const HOTKEYS: [GlobalHotkey; 3] = [
    GlobalHotkey::Off,
    GlobalHotkey::WinBacktick,
    GlobalHotkey::CtrlAltBacktick,
];

fn hotkey_label(h: GlobalHotkey) -> &'static str {
    match h {
        GlobalHotkey::Off => t(T::HotkeyOff),
        GlobalHotkey::WinBacktick => "Win+`",
        GlobalHotkey::CtrlAltBacktick => "Ctrl+Alt+`",
    }
}
/// Modo aislado: memoria máxima (MB) y CPU máxima (%) del agente; 0 = sin límite.
const SANDBOX_MEMORY: [u32; 4] = [0, 1024, 2048, 4096];
const SANDBOX_CPU: [u32; 4] = [0, 25, 50, 75];
/// Fase 3: densidad y "Al cerrar la ventana", en el orden de sus botones.
const DENSITIES: [Density; 2] = [Density::Comfortable, Density::Compact];
const CLOSE_ACTIONS: [CloseAction; 2] = [CloseAction::Quit, CloseAction::Tray];

/// Temas claros (`light`) u oscuros, para el tema automático.
fn mode_themes(light: bool) -> Vec<ThemeId> {
    ThemeId::ALL
        .into_iter()
        .filter(|&id| builtin(id).is_light() == light)
        .collect()
}

/// Opciones de "Modo del tema": fijo y automático.
const THEME_MODES: [bool; 2] = [false, true];

/// ¿Este Windows tiene Mica?
fn window_effect_available() -> bool {
    crate::window_effect::supported(WindowEffect::Mica) != WindowEffect::None
}

/// Siguiente / anterior intervalo de la lista (un valor escrito a mano salta al vecino de la lista).
fn step_interval(current: u32, forward: bool) -> u32 {
    if forward {
        INTERVALS
            .iter()
            .copied()
            .find(|&v| v > current)
            .unwrap_or(INTERVALS[INTERVALS.len() - 1])
    } else {
        INTERVALS
            .iter()
            .rev()
            .copied()
            .find(|&v| v < current)
            .unwrap_or(INTERVALS[0])
    }
}

fn interval_label(min: u32) -> SharedString {
    if min == 0 {
        t(T::IntervalAlways).into()
    } else {
        format!("{min} min").into()
    }
}

fn language_label(lang: Language) -> &'static str {
    match lang {
        Language::Auto => t(T::LanguageAuto),
        Language::Es => "Español",
        Language::En => "English",
    }
}

/// Colores del control segmentado: (pista, opción elegida). En los temas claros la elegida es
/// blanca sobre gris, como en macOS; en los oscuros, más clara que la pista.
pub(super) fn segmented_colors(c: &UiColors) -> (Hsla, Hsla) {
    if c.light {
        (c.surface, c.popover)
    } else {
        (c.popover, c.border)
    }
}

impl Workspace {
    // ── Estado ──────────────────────────────────────────────────────────────

    pub(super) fn toggle_settings(&mut self, row: Option<Row>, window: &mut Window, cx: &mut Context<Self>) {
        if self.settings_panel.open {
            self.close_settings(window, cx);
        } else {
            self.open_settings(row, window, cx);
        }
    }

    pub(super) fn open_settings(&mut self, row: Option<Row>, window: &mut Window, cx: &mut Context<Self>) {
        self.palette = None;
        self.connections.open = false;
        self.mcp.open = false;
        let p = &mut self.settings_panel;
        p.open = true;
        p.keyboard = false;
        p.query.clear();
        p.selected = row.unwrap_or(Row::Theme).index();
        p.mono_options = crate::fonts::options(crate::fonts::Kind::Mono, cx);
        p.ui_options = crate::fonts::options(crate::fonts::Kind::Ui, cx);
        if p.swatches.is_empty() {
            p.swatches = ThemeId::ALL
                .iter()
                .map(|&id| {
                    let theme = builtin(id);
                    let colors = UiColors::from_theme(&theme);
                    let name = theme.name.split('·').next().unwrap_or(&theme.name).trim().to_string();
                    Swatch {
                        id,
                        name: name.into(),
                        // Opaco: la miniatura no deja ver lo de atrás.
                        bg: Hsla {
                            a: 1.0,
                            ..colors.terminal
                        },
                        window: colors.window,
                        glow: colors.glow,
                        accent: colors.accent,
                        text: colors.text,
                    }
                })
                .collect();
        }
        // Las muestras de las parejas de letra necesitan sus fuentes cargadas.
        for (ui, mono) in crate::fonts::PAIRS {
            crate::fonts::resolve_ui(Some(ui), ui, cx);
            crate::fonts::resolve_mono(Some(mono), mono, cx);
        }
        window.focus(&self.focus, cx);
        cx.notify();
    }

    pub(super) fn close_settings(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.settings_panel.open = false;
        self.templates.edit = None;
        self.focus_active(window, cx);
        cx.notify();
    }

    /// La fila está apagada: depende de un interruptor apagado o de Windows.
    pub(super) fn row_disabled(&self, row: Row) -> bool {
        (row.needs_notify() && !self.settings.alerts)
            || (row.needs_auto() && !self.settings.auto_theme)
            || (row.windows_only() && !cfg!(windows))
            || (row == Row::Glass
                && (self.settings.window_effect != WindowEffect::Acrylic || !window_effect_available()))
            || (row == Row::ResumeAgents && !self.settings.bienvenida)
            || (matches!(row, Row::GlobalHotkey | Row::HotkeyDropdown) && !cfg!(windows))
            || (row == Row::HotkeyDropdown && self.settings.global_hotkey == GlobalHotkey::Off)
            || (matches!(row, Row::SandboxMemory | Row::SandboxCpu) && !self.sandbox_enabled())
            || (super::update_view::STORE_BUILD && matches!(row, Row::UpdatesAuto | Row::UpdatesNow))
            || (row == Row::EditorAutosaveDelay && self.settings.editor.autosave != kuntur_config::AutoSave::AfterDelay)
    }

    /// Tema elegido para el modo claro (`light`) u oscuro de Windows.
    fn mode_theme(&self, light: bool) -> ThemeId {
        if light {
            ThemeId::from_key(&self.settings.light_theme).unwrap_or(ThemeId::Claro)
        } else {
            ThemeId::from_key(&self.settings.dark_theme).unwrap_or(ThemeId::Grafito)
        }
    }

    /// Los interruptores de Terminal que solo se guardan.
    fn flip_terminal_switch(&mut self, row: Row) {
        let s = &mut self.settings;
        let value = match row {
            Row::Welcome => &mut s.bienvenida,
            Row::ResumeAgents => &mut s.resume_agents,
            Row::CtrlTabRecent => &mut s.ctrl_tab_reciente,
            Row::ProjectButtons => &mut s.botones_proyecto,
            Row::AgentSteps => &mut s.deshacer_pasos,
            Row::ConfirmClose => &mut s.confirmar_cierre,
            Row::RestoreScreen => &mut s.restaurar_pantalla,
            _ => return,
        };
        *value = !*value;
        self.persist();
    }

    /// Cambia el valor de una fila: `forward` = → (o Enter), si no ←.
    fn change_setting(&mut self, row: Row, forward: bool, window: &mut Window, cx: &mut Context<Self>) {
        if self.row_disabled(row) {
            return;
        }
        match row {
            Row::Theme => {
                let id = crate::keynav::cycle(&ThemeId::ALL, self.theme_id, forward);
                self.set_theme(id, window, cx);
            }
            Row::ThemeMode => self.set_auto_theme(!self.settings.auto_theme, window, cx),
            Row::LightTheme | Row::DarkTheme => {
                let light = row == Row::LightTheme;
                let next = crate::keynav::cycle(&mode_themes(light), self.mode_theme(light), forward);
                self.set_mode_theme(light, next, window, cx);
            }
            Row::WindowsAccent => self.set_windows_accent(!self.settings.windows_accent, window, cx),
            Row::TerminalFont => {
                let next = cycle_font(
                    &self.settings_panel.mono_options,
                    self.settings.terminal_font.as_deref(),
                    forward,
                );
                self.set_terminal_font(next, cx);
            }
            Row::FontSize => {
                let step = if forward { FONT_STEP } else { -FONT_STEP };
                self.set_font_size(self.settings.font_size + step, cx);
            }
            Row::UiFont => {
                let next = cycle_font(
                    &self.settings_panel.ui_options,
                    self.settings.ui_font.as_deref(),
                    forward,
                );
                self.set_ui_font(next, cx);
            }
            Row::InstallFonts => self.install_fonts(cx),
            Row::Sidebar => self.toggle_sidebar(cx),
            Row::Density => {
                let next = crate::keynav::cycle(&DENSITIES, self.settings.density, forward);
                self.set_density(next, cx);
            }
            Row::CloseAction => {
                let next = crate::keynav::cycle(&CLOSE_ACTIONS, self.settings.close_action, forward);
                self.set_close_action(next, window, cx);
            }
            Row::WindowEffect => {
                if window_effect_available() {
                    let next = crate::keynav::cycle(&EFFECTS, self.settings.window_effect, forward);
                    self.set_window_effect(next, window, cx);
                }
            }
            Row::Glass | Row::TabStyle | Row::FontPair | Row::UsagePlace | Row::Marquee => {
                self.change_look(row, forward, cx);
            }
            Row::Welcome
            | Row::ResumeAgents
            | Row::CtrlTabRecent
            | Row::ProjectButtons
            | Row::AgentSteps
            | Row::ConfirmClose
            | Row::RestoreScreen => self.flip_terminal_switch(row),
            Row::Guard => {
                self.settings.guard = crate::keynav::cycle(&GUARD_MODES, self.settings.guard, forward);
                self.persist();
            }
            Row::Sandbox => self.toggle_sandbox(cx),
            Row::SandboxMemory => {
                let s = &mut self.settings.sandbox;
                s.memory_mb = crate::keynav::cycle(&SANDBOX_MEMORY, s.memory_mb, forward);
                self.persist();
            }
            Row::SandboxCpu => {
                let s = &mut self.settings.sandbox;
                s.cpu_percent = crate::keynav::cycle(&SANDBOX_CPU, s.cpu_percent, forward);
                self.persist();
            }
            Row::PromptCtrlEnter => {
                self.settings.prompt_ctrl_enter = !self.settings.prompt_ctrl_enter;
                self.persist();
            }
            Row::GlobalHotkey => {
                let next = crate::keynav::cycle(&HOTKEYS, self.settings.global_hotkey, forward);
                self.set_global_hotkey(next, window, cx);
            }
            Row::HotkeyDropdown => self.set_global_hotkey_dropdown(!self.settings.global_hotkey_dropdown, window, cx),
            Row::Language => {
                let lang = crate::keynav::cycle(&LANGUAGES, self.settings.language, forward);
                self.set_language(lang, cx);
            }
            Row::Notify => {
                self.settings.alerts = !self.settings.alerts;
                self.persist();
            }
            Row::Reply | Row::Quiet | Row::QuietHours | Row::Spend | Row::SpendLimit | Row::KeepAwake => {
                self.change_alerting(row, forward, cx);
            }
            Row::Waiting | Row::Permission | Row::Finished | Row::Limits | Row::Interval | Row::Background => {
                self.change_notify(row, forward);
            }
            Row::UpdatesAuto => {
                self.settings.check_updates = !self.settings.check_updates;
                self.persist();
                if self.settings.check_updates {
                    self.check_updates(false, cx);
                }
            }
            // Cada plantilla tiene sus propios controles (clic); la fila no tiene un valor.
            Row::Templates | Row::MobilePair => {}
            Row::TmuxCompat => {
                let on = !self.settings.tmux_compat;
                self.set_tmux_compat(on, window, cx);
            }
            Row::Mobile => {
                let on = !self.mobile.is_on();
                self.set_mobile(on, cx);
            }
            Row::MobileIdle => {
                self.settings.mobile_idle_hours =
                    crate::keynav::cycle(&crate::mobile::IDLE_HOURS, self.settings.mobile_idle_hours, forward);
                self.persist();
            }
            Row::EditorAutosave
            | Row::EditorAutosaveDelay
            | Row::EditorFormat
            | Row::EditorSecrets
            | Row::EditorPosition => {
                self.activate_editor_row(row, forward, cx);
            }
            Row::UpdatesNow => {
                if self.update_available() {
                    self.start_update(cx);
                } else {
                    self.check_updates(true, cx);
                }
            }
        }
        cx.notify();
    }

    pub(super) fn set_language(&mut self, lang: Language, cx: &mut Context<Self>) {
        self.settings.language = lang;
        i18n::set(i18n::resolve(lang, i18n::system_locale().as_deref()));
        self.refresh_tray_texts();
        self.persist();
        cx.notify();
    }

    /// Fase 3: densidad cómoda o compacta (barra lateral y menús), en vivo.
    pub(super) fn set_density(&mut self, density: Density, cx: &mut Context<Self>) {
        self.settings.density = density;
        crate::density::set(density);
        self.persist();
        cx.notify();
    }

    /// Cambia una fila de qué avisa y cada cuánto.
    fn change_notify(&mut self, row: Row, forward: bool) {
        self.set_notifications(|n| match row {
            Row::Waiting => n.waiting = !n.waiting,
            Row::Permission => n.permission = !n.permission,
            Row::Finished => n.finished = !n.finished,
            Row::Limits => n.limits = !n.limits,
            Row::Interval => n.interval_min = step_interval(n.interval_min, forward),
            _ => n.only_background = !n.only_background,
        });
    }

    fn set_notifications(&mut self, f: impl FnOnce(&mut NotificationSettings)) {
        f(&mut self.settings.notifications);
        self.persist();
    }

    /// Elige una sección desde la barra lateral: borra la búsqueda y va a su primera fila.
    fn pick_section(&mut self, section: Section, cx: &mut Context<Self>) {
        let p = &mut self.settings_panel;
        p.query.clear();
        p.selected = section.first_row().index();
        cx.notify();
    }

    pub(super) fn on_settings_key(&mut self, ev: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        // Fase 2: un campo de una plantilla se queda con el teclado mientras se escribe.
        if self.template_edit_key(ev, cx) {
            return;
        }
        let ks = &ev.keystroke;
        let m = ks.modifiers;
        let key = ks.key.to_ascii_lowercase();
        if m.control && !m.shift && !m.alt && key == "," {
            self.close_settings(window, cx);
            return;
        }
        let p = &self.settings_panel;
        let row = p.row();
        let visible = p.visible_rows();
        let shown = visible.contains(&row);
        let typing = p.searching();
        let step = |forward: bool| step_visible(&visible, row, forward).map(Row::index);
        match key.as_str() {
            "escape" if !self.settings_panel.query.is_empty() => self.settings_panel.set_query(String::new()),
            "escape" => {
                self.close_settings(window, cx);
                return;
            }
            "tab" => {
                if let Some(i) = step(!m.shift) {
                    self.settings_panel.selected = i;
                }
            }
            "backspace" => {
                let mut q = std::mem::take(&mut self.settings_panel.query);
                if m.control {
                    q.clear();
                } else {
                    q.pop();
                }
                self.settings_panel.set_query(q);
            }
            "v" if m.control && !m.alt => {
                if let Some(text) = cx.read_from_clipboard().and_then(|i| i.text()) {
                    let line = text.lines().next().unwrap_or_default().to_string();
                    let q = format!("{}{line}", self.settings_panel.query);
                    self.settings_panel.set_query(q);
                }
            }
            // Ctrl+algo (sin AltGr) no escribe: es un atajo.
            _ if (m.control && !m.alt) || m.platform => return,
            "up" | "down" => {
                if let Some(i) = step(key == "down") {
                    self.settings_panel.selected = i;
                }
            }
            "left" | "right" if shown => self.change_setting(row, key == "right", window, cx),
            "enter" if shown => self.change_setting(row, true, window, cx),
            // Espacio alterna; con una búsqueda escrita, es parte del texto.
            "space" if shown && !typing => self.change_setting(row, true, window, cx),
            _ => match ks.key_char.as_deref() {
                Some(text) if !text.is_empty() && !text.chars().any(char::is_control) => {
                    let q = format!("{}{text}", self.settings_panel.query);
                    self.settings_panel.set_query(q);
                }
                _ => return,
            },
        }
        self.settings_panel.keyboard = true;
        cx.notify();
    }

    /// Prueba de humo: `KUNTUR_SMOKE_SETTINGS=1` abre el panel (sin guardar nada).
    /// `KUNTUR_SMOKE_SETTINGS_QUERY` escribe en el buscador.
    pub(super) fn smoke_settings(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Ok(v) = std::env::var("KUNTUR_SMOKE_SETTINGS") {
            self.config_path = None;
            match v.as_str() {
                "en" => self.set_language(Language::En, cx),
                "es" => self.set_language(Language::Es, cx),
                _ => {}
            }
            self.open_settings(None, window, cx);
            if let Ok(section) = std::env::var("KUNTUR_SMOKE_SETTINGS_SECTION") {
                let pick = Section::ALL
                    .into_iter()
                    .find(|s| fold(tr(Lang::Es, s.title())).starts_with(&fold(&section)));
                if let Some(s) = pick {
                    self.pick_section(s, cx);
                }
            }
            if let Ok(q) = std::env::var("KUNTUR_SMOKE_SETTINGS_QUERY") {
                self.settings_panel.set_query(q);
                self.settings_panel.keyboard = true;
            }
        }
    }

    // ── Dibujo ──────────────────────────────────────────────────────────────

    pub(super) fn render_settings(&self, cx: &mut Context<Self>) -> AnyElement {
        let c = self.colors.clone();
        let window_card = h_flex()
            .id("settings")
            .track_focus(&self.focus)
            .w(px(MODAL_W))
            .h(px(MODAL_H))
            .max_w(relative(0.94))
            .max_h(relative(0.9))
            .bg(c.popover)
            .border_1()
            .border_color(c.border)
            .rounded(px(12.))
            .shadow(crate::motion::popover_shadow(c.light))
            .overflow_hidden()
            .occlude()
            .font_family(self.ui_font.clone())
            .text_size(px(13.))
            .text_color(c.text)
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .child(self.render_settings_sidebar(cx))
            .child(self.render_settings_main(cx));

        deferred(
            div()
                .id("settings-backdrop")
                .absolute()
                .top_0()
                .left_0()
                .right_0()
                .bottom_0()
                .flex()
                .items_center()
                .justify_center()
                .bg(gpui_kit::black().opacity(if c.light { 0.12 } else { 0.28 }))
                .occlude()
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|this, _, window, cx| this.close_settings(window, cx)),
                )
                .child(crate::motion::appear(window_card, "settings-appear")),
        )
        .with_priority(1)
        .into_any_element()
    }

    /// Barra lateral: buscador y secciones con su ícono de color.
    fn render_settings_sidebar(&self, cx: &mut Context<Self>) -> AnyElement {
        let c = &self.colors;
        let hover = c.hover;
        let p = &self.settings_panel;
        let current = Section::of(p.row());
        let searching = p.searching();
        let search = h_flex()
            .h(px(30.))
            .px(px(10.))
            .mb(px(10.))
            .gap(px(8.))
            .items_center()
            .rounded(px(8.))
            .bg(c.surface_2)
            .border_1()
            .border_color(if searching { c.accent.opacity(0.6) } else { c.border })
            .text_color(c.muted)
            .child(Icon::new(IconName::Search).size(px(14.)).flex_shrink_0())
            .child(
                h_flex()
                    .flex_1()
                    .min_w_0()
                    .items_center()
                    .overflow_hidden()
                    .whitespace_nowrap()
                    .map(|d| {
                        if p.query.is_empty() {
                            d.child(div().w(px(1.)).h(px(14.)).bg(c.accent))
                                .child(div().pl(px(2.)).child(t(T::SettingsSearch)))
                        } else {
                            d.child(div().text_color(c.text).child(p.query.clone()))
                                .child(div().w(px(1.)).h(px(14.)).bg(c.accent))
                        }
                    }),
            );
        let items = Section::ALL.into_iter().map(|s| {
            let active = s == current && !searching;
            div()
                .id(SharedString::from(format!("settings-section-{s:?}")))
                .h(px(34.))
                .px(px(8.))
                .flex()
                .items_center()
                .gap(px(10.))
                .rounded(px(8.))
                .cursor_pointer()
                .map(|d| {
                    if active {
                        d.bg(c.surface_2).font_weight(FontWeight::MEDIUM)
                    } else {
                        d.hover(move |st| st.bg(hover))
                    }
                })
                .on_click(cx.listener(move |this, _, _, cx| this.pick_section(s, cx)))
                .child(
                    div()
                        .size(px(22.))
                        .flex_shrink_0()
                        .rounded(px(6.))
                        .bg(s.tint(c))
                        .flex()
                        .items_center()
                        .justify_center()
                        .child(Icon::new(s.icon()).size(px(13.)).text_color(gpui_kit::white())),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .whitespace_nowrap()
                        .overflow_hidden()
                        .text_ellipsis()
                        .child(t(s.title())),
                )
        });
        v_flex()
            .w(px(SIDEBAR_W))
            .flex_shrink_0()
            .h_full()
            .px(px(10.))
            .py(px(16.))
            .gap(px(2.))
            .bg(c.surface)
            .border_r_1()
            .border_color(c.border)
            .child(
                div()
                    .px(px(4.))
                    .pb(px(10.))
                    .text_size(px(12.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(c.muted)
                    .child(t(T::Settings)),
            )
            .child(search)
            .children(items)
            .child(div().flex_1())
            .child(
                div()
                    .px(px(8.))
                    .text_size(px(11.))
                    .line_height(px(16.))
                    .text_color(c.muted)
                    .child(t(T::SettingsKeys)),
            )
            .into_any_element()
    }

    /// Lado derecho: título de la sección y sus grupos; con búsqueda, los resultados por sección.
    fn render_settings_main(&self, cx: &mut Context<Self>) -> AnyElement {
        let c = &self.colors;
        let hover = c.hover;
        let p = &self.settings_panel;
        let searching = p.searching();
        let title: &'static str = if searching {
            t(T::SettingsResults)
        } else {
            t(Section::of(p.row()).title())
        };
        let header = h_flex()
            .flex_shrink_0()
            .px(px(28.))
            .pt(px(20.))
            .pb(px(14.))
            .items_center()
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .text_size(px(20.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(title),
            )
            .child(
                div()
                    .id("settings-close")
                    .size(px(26.))
                    .rounded(px(7.))
                    .flex()
                    .items_center()
                    .justify_center()
                    .cursor_pointer()
                    .text_color(c.muted)
                    .hover(move |s| s.bg(hover))
                    .tooltip(|window, cx| Tooltip::new(t(T::SearchClose)).build(window, cx))
                    .on_click(cx.listener(|this, _, window, cx| this.close_settings(window, cx)))
                    .child(Icon::new(IconName::Close).size(px(14.))),
            );

        let mut body = v_flex()
            .id("settings-body")
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .px(px(28.))
            .pb(px(22.))
            .gap(px(18.));
        if searching {
            let visible = p.visible_rows();
            if visible.is_empty() {
                body = body.child(div().pt(px(40.)).text_center().text_color(c.muted).child(format!(
                    "{} «{}»",
                    t(T::SettingsNoResults),
                    p.query.trim()
                )));
            }
            for s in Section::ALL {
                let rows: Vec<Row> = s.rows().into_iter().filter(|r| visible.contains(r)).collect();
                if rows.is_empty() {
                    continue;
                }
                body = body.child(
                    v_flex()
                        .gap(px(8.))
                        .child(
                            div()
                                .px(px(4.))
                                .text_size(px(12.))
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(c.muted)
                                .child(t(s.title())),
                        )
                        .child(self.render_group(&rows, cx)),
                );
            }
        } else {
            for group in Section::of(p.row()).groups() {
                body = body.child(self.render_group(group, cx));
            }
        }
        v_flex()
            .flex_1()
            .min_w_0()
            .h_full()
            .child(header)
            .child(body)
            .into_any_element()
    }

    /// Grupo "inset": tarjeta redondeada con sus filas separadas por una línea.
    fn render_group(&self, rows: &[Row], cx: &mut Context<Self>) -> AnyElement {
        let c = &self.colors;
        v_flex()
            .flex_shrink_0()
            .bg(c.surface_2)
            .border_1()
            .border_color(c.border)
            .rounded(px(10.))
            .overflow_hidden()
            .children(rows.iter().enumerate().map(|(i, &row)| {
                div()
                    .when(i > 0, |d| d.border_t_1().border_color(c.border))
                    .child(self.row_element(row, cx))
            }))
            .into_any_element()
    }

    /// La fila con su control.
    /// Fila del guardarraíl: preguntar / bloquear / desactivado.
    fn guard_row(&self, row: Row, cx: &mut Context<Self>) -> AnyElement {
        let options = GUARD_MODES
            .iter()
            .zip([T::GuardModeAsk, T::GuardModeBlock, T::GuardModeOff])
            .map(|(&m, label)| (t(label).into(), self.settings.guard == m))
            .collect();
        let control = self.segmented(
            row,
            options,
            |this, i, _window, _cx| {
                if let Some(&m) = GUARD_MODES.get(i) {
                    this.settings.guard = m;
                    this.persist();
                }
            },
            true,
            cx,
        );
        self.setting_row(row, None, control, cx)
    }

    /// Filas del modo aislado: el interruptor y sus límites de memoria y CPU.
    fn sandbox_row(&self, row: Row, cx: &mut Context<Self>) -> AnyElement {
        match row {
            Row::SandboxMemory => {
                let current = self.settings.sandbox.memory_mb;
                let labels = SANDBOX_MEMORY.iter().map(|&mb| match mb {
                    0 => t(T::SandboxNoLimit).to_string(),
                    mb => format!("{} GB", mb / 1024),
                });
                self.sandbox_segmented(row, &SANDBOX_MEMORY, current, labels.collect(), cx)
            }
            Row::SandboxCpu => {
                let current = self.settings.sandbox.cpu_percent;
                let labels = SANDBOX_CPU.iter().map(|&pct| match pct {
                    0 => t(T::SandboxNoLimit).to_string(),
                    pct => format!("{pct} %"),
                });
                self.sandbox_segmented(row, &SANDBOX_CPU, current, labels.collect(), cx)
            }
            _ => self.switch_row(row, self.settings.sandbox.enabled, cfg!(windows), cx),
        }
    }

    /// Filas de la ventana: densidad, "Al cerrar la ventana" y el atajo global (Fase 3).
    fn window_row(&self, row: Row, cx: &mut Context<Self>) -> AnyElement {
        match row {
            Row::Density => {
                let options = DENSITIES
                    .iter()
                    .zip([T::DensityComfortable, T::DensityCompact])
                    .map(|(&d, label)| (t(label).into(), self.settings.density == d))
                    .collect();
                let control = self.segmented(
                    row,
                    options,
                    |this, i, _window, cx| {
                        if let Some(&d) = DENSITIES.get(i) {
                            this.set_density(d, cx);
                        }
                    },
                    true,
                    cx,
                );
                self.setting_row(row, None, control, cx)
            }
            Row::CloseAction => {
                let options = CLOSE_ACTIONS
                    .iter()
                    .zip([T::CloseActionQuit, T::CloseActionTray])
                    .map(|(&a, label)| (t(label).into(), self.settings.close_action == a))
                    .collect();
                let control = self.segmented(
                    row,
                    options,
                    |this, i, window, cx| {
                        if let Some(&a) = CLOSE_ACTIONS.get(i) {
                            this.set_close_action(a, window, cx);
                        }
                    },
                    cfg!(windows),
                    cx,
                );
                let hint = (!cfg!(windows)).then(|| t(T::WindowsOnly));
                self.setting_row(row, hint, control, cx)
            }
            Row::GlobalHotkey => {
                let enabled = !self.row_disabled(row);
                let options = HOTKEYS
                    .iter()
                    .map(|&h| (hotkey_label(h).into(), enabled && self.settings.global_hotkey == h))
                    .collect();
                let control = self.segmented(
                    row,
                    options,
                    |this, i, window, cx| {
                        if let Some(&h) = HOTKEYS.get(i) {
                            this.set_global_hotkey(h, window, cx);
                        }
                    },
                    enabled,
                    cx,
                );
                let hint = if enabled {
                    self.global_hotkey_status()
                } else {
                    Some(t(T::WindowsOnly))
                };
                self.setting_row(row, hint, control, cx)
            }
            _ => self.switch_row(row, self.settings.global_hotkey_dropdown, !self.row_disabled(row), cx),
        }
    }

    fn row_element(&self, row: Row, cx: &mut Context<Self>) -> AnyElement {
        let notify_on = self.settings.alerts;
        let n = &self.settings.notifications;
        match row {
            Row::Theme => self.render_themes(cx),
            Row::ThemeMode => {
                let enabled = !self.row_disabled(row);
                let options = THEME_MODES
                    .iter()
                    .zip([T::ThemeModeFixed, T::ThemeModeAuto])
                    .map(|(&auto, label)| (t(label).into(), enabled && self.settings.auto_theme == auto))
                    .collect();
                let control = self.segmented(
                    row,
                    options,
                    |this, i, window, cx| {
                        if let Some(&auto) = THEME_MODES.get(i) {
                            this.set_auto_theme(auto, window, cx);
                        }
                    },
                    enabled,
                    cx,
                );
                let hint = (!enabled).then(|| t(T::WindowsOnly));
                self.setting_row(row, hint, control, cx)
            }
            Row::LightTheme | Row::DarkTheme => self.setting_row(row, None, self.mode_theme_picker(row, cx), cx),
            Row::WindowsAccent => self.switch_row(row, self.settings.windows_accent, cfg!(windows), cx),
            Row::WindowEffect => self.window_effect_row(cx),
            Row::Glass => self.glass_row(cx),
            Row::TabStyle => self.tab_style_row(cx),
            Row::FontPair => self.font_pair_row(cx),
            Row::UsagePlace => self.usage_place_row(cx),
            Row::UiFont | Row::TerminalFont => self.setting_row(row, None, self.font_picker(row, cx), cx),
            Row::FontSize => self.setting_row(row, None, self.font_control(cx), cx),
            Row::InstallFonts => self.install_fonts_row(cx),
            Row::Sidebar => {
                let control = self.segmented(
                    row,
                    vec![
                        (t(T::SidePanelFull).into(), self.settings.sidebar == SidebarMode::Full),
                        (t(T::SidePanelIcons).into(), self.settings.sidebar == SidebarMode::Icons),
                    ],
                    |this, i, _window, cx| {
                        this.set_sidebar(if i == 0 { SidebarMode::Full } else { SidebarMode::Icons }, cx);
                    },
                    true,
                    cx,
                );
                self.setting_row(row, None, control, cx)
            }
            Row::Density | Row::CloseAction | Row::GlobalHotkey | Row::HotkeyDropdown => self.window_row(row, cx),
            Row::Marquee => self.switch_row(row, self.settings.marquesina, true, cx),
            Row::Welcome => self.switch_row(row, self.settings.bienvenida, true, cx),
            // Las ofertas se ven en la bienvenida: sin ella, apagado.
            Row::ResumeAgents => self.switch_row(row, self.settings.resume_agents, self.settings.bienvenida, cx),
            Row::CtrlTabRecent => self.switch_row(row, self.settings.ctrl_tab_reciente, true, cx),
            Row::AgentSteps => self.switch_row(row, self.settings.deshacer_pasos, true, cx),
            Row::ProjectButtons => self.switch_row(row, self.settings.botones_proyecto, true, cx),
            Row::ConfirmClose => self.switch_row(row, self.settings.confirmar_cierre, true, cx),
            Row::RestoreScreen => self.switch_row(row, self.settings.restaurar_pantalla, true, cx),
            Row::Guard => self.guard_row(row, cx),
            Row::PromptCtrlEnter => self.switch_row(row, self.settings.prompt_ctrl_enter, true, cx),
            Row::Sandbox | Row::SandboxMemory | Row::SandboxCpu => self.sandbox_row(row, cx),
            Row::Language => {
                let options = LANGUAGES
                    .iter()
                    .map(|&l| (language_label(l).into(), self.settings.language == l))
                    .collect();
                let control = self.segmented(
                    row,
                    options,
                    |this, i, _window, cx| this.set_language(LANGUAGES[i], cx),
                    true,
                    cx,
                );
                self.setting_row(row, None, control, cx)
            }
            Row::Notify => self.switch_row(row, notify_on, true, cx),
            Row::Reply | Row::Quiet | Row::QuietHours | Row::Spend | Row::SpendLimit | Row::KeepAwake => {
                self.alerting_row(row, cx)
            }
            Row::Waiting => self.switch_row(row, n.waiting, notify_on, cx),
            Row::Permission => self.switch_row(row, n.permission, notify_on, cx),
            Row::Finished => self.switch_row(row, n.finished, notify_on, cx),
            Row::Limits => self.switch_row(row, n.limits, notify_on, cx),
            Row::Interval => {
                let options = INTERVALS
                    .iter()
                    .map(|&v| (interval_label(v), n.interval_min == v))
                    .collect();
                let control = self.segmented(
                    row,
                    options,
                    |this, i, _window, _cx| this.set_notifications(|n| n.interval_min = INTERVALS[i]),
                    notify_on,
                    cx,
                );
                self.setting_row(row, None, control, cx)
            }
            Row::Background => self.switch_row(row, n.only_background, notify_on, cx),
            Row::UpdatesAuto => self.switch_row(row, self.settings.check_updates, true, cx),
            Row::UpdatesNow => self.updates_now_row(cx),
            Row::Templates => self.templates_settings(cx),
            Row::TmuxCompat => self.switch_row(row, self.settings.tmux_compat, true, cx),
            Row::Mobile => self.switch_row(row, self.mobile.is_on(), true, cx),
            Row::MobileIdle => {
                let options = crate::mobile::IDLE_HOURS
                    .iter()
                    .map(|&h| {
                        let label: SharedString = if h == 0 { "∞".into() } else { format!("{h} h").into() };
                        (label, self.settings.mobile_idle_hours == h)
                    })
                    .collect();
                let control = self.segmented(
                    row,
                    options,
                    |this, i, _window, _cx| {
                        if let Some(&h) = crate::mobile::IDLE_HOURS.get(i) {
                            this.settings.mobile_idle_hours = h;
                            this.persist();
                        }
                    },
                    true,
                    cx,
                );
                self.setting_row(row, None, control, cx)
            }
            Row::MobilePair => self.mobile_pair_card(cx),
            Row::EditorAutosave
            | Row::EditorAutosaveDelay
            | Row::EditorFormat
            | Row::EditorSecrets
            | Row::EditorPosition => self.editor_row(row, cx),
        }
    }

    /// Filas de la sección Editor (0.6.0).
    fn editor_row(&self, row: Row, cx: &mut Context<Self>) -> AnyElement {
        match row {
            Row::EditorAutosave => {
                let options = AUTOSAVES
                    .iter()
                    .zip([T::EdAutosaveOff, T::EdAutosaveBlur, T::EdAutosaveDelayOpt])
                    .map(|(&a, label)| (t(label).into(), self.settings.editor.autosave == a))
                    .collect();
                let control = self.segmented(
                    row,
                    options,
                    |this, i, _window, _cx| {
                        if let Some(&a) = AUTOSAVES.get(i) {
                            this.settings.editor.autosave = a;
                            this.persist();
                        }
                    },
                    true,
                    cx,
                );
                self.setting_row(row, None, control, cx)
            }
            Row::EditorAutosaveDelay => {
                let on = self.settings.editor.autosave == kuntur_config::AutoSave::AfterDelay;
                let options = AUTOSAVE_SECS
                    .iter()
                    .map(|&s| {
                        (
                            SharedString::from(format!("{s} s")),
                            self.settings.editor.autosave_secs == s,
                        )
                    })
                    .collect();
                let control = self.segmented(
                    row,
                    options,
                    |this, i, _window, _cx| {
                        if let Some(&s) = AUTOSAVE_SECS.get(i) {
                            this.settings.editor.autosave_secs = s;
                            this.persist();
                        }
                    },
                    on,
                    cx,
                );
                self.setting_row(row, None, control, cx)
            }
            Row::EditorSecrets => self.switch_row(row, self.settings.editor.hide_secrets, true, cx),
            Row::EditorFormat => self.switch_row(row, self.settings.editor.format_on_save, true, cx),
            Row::EditorPosition => self.switch_row(row, self.settings.editor.remember_position, true, cx),
            _ => div().into_any_element(),
        }
    }

    /// Enter / ←→ en una fila de la sección Editor.
    fn activate_editor_row(&mut self, row: Row, forward: bool, cx: &mut Context<Self>) {
        let e = &mut self.settings.editor;
        match row {
            Row::EditorAutosave => e.autosave = crate::keynav::cycle(&AUTOSAVES, e.autosave, forward),
            Row::EditorAutosaveDelay => {
                e.autosave_secs = crate::keynav::cycle(&AUTOSAVE_SECS, e.autosave_secs, forward);
            }
            Row::EditorSecrets => e.hide_secrets = !e.hide_secrets,
            Row::EditorFormat => e.format_on_save = !e.format_on_save,
            Row::EditorPosition => e.remember_position = !e.remember_position,
            _ => return,
        }
        self.persist();
        if row == Row::EditorSecrets {
            self.refresh_secret_masks(cx);
        }
    }

    /// Fila con el título (y su explicación) a la izquierda y el control a la derecha; la elegida
    /// con el teclado se marca. Un clic en la fila la elige. `hint` reemplaza la explicación fija.
    pub(super) fn setting_row(
        &self,
        row: Row,
        hint: Option<&'static str>,
        control: AnyElement,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let c = &self.colors;
        let marked = self.settings_panel.keyboard && self.settings_panel.selected == row.index();
        let dim = self.row_disabled(row);
        let (label, fixed_hint) = row.texts();
        let hint = hint.or(fixed_hint.map(t));
        h_flex()
            .id(("setting-row", row.index()))
            .min_h(px(48.))
            .px(px(16.))
            .py(px(8.))
            .gap(px(16.))
            .items_center()
            .when(marked, |d| d.bg(c.hover))
            .when(dim, |d| d.opacity(0.45))
            .on_click(cx.listener(move |this, _, _, cx| {
                this.settings_panel.selected = row.index();
                cx.notify();
            }))
            .child(
                v_flex()
                    .flex_1()
                    .min_w_0()
                    .gap(px(2.))
                    .child(div().child(t(label)))
                    .when_some(hint, |d, h| {
                        d.child(div().text_size(px(12.)).text_color(c.muted).child(h))
                    }),
            )
            .child(control)
            .into_any_element()
    }

    /// Interruptor como el de macOS (38×22, perilla blanca).
    #[expect(
        clippy::fn_params_excessive_bools,
        reason = "helper privado de dibujo: sus usos están en este archivo"
    )]
    pub(super) fn switch_row(&self, row: Row, on: bool, enabled: bool, cx: &mut Context<Self>) -> AnyElement {
        let c = &self.colors;
        let track = if on { c.accent } else { c.text.opacity(0.2) };
        let control = div()
            .id(("setting-switch", row.index()))
            .w(px(38.))
            .h(px(22.))
            .flex_shrink_0()
            .rounded_full()
            .bg(track)
            .p(px(2.))
            .flex()
            .items_center()
            .when(on, gpui_kit::Styled::justify_end)
            .when(enabled, gpui_kit::Styled::cursor_pointer)
            .on_click(cx.listener(move |this, _, window, cx| {
                this.settings_panel.selected = row.index();
                this.change_setting(row, true, window, cx);
            }))
            .child(
                div()
                    .size(px(18.))
                    .rounded_full()
                    .bg(gpui_kit::white())
                    .border_1()
                    .border_color(gpui_kit::black().opacity(0.08)),
            )
            .into_any_element();
        self.setting_row(row, None, control, cx)
    }

    /// Botones de opción unidos ("segmentado"); `pick(i)` aplica la opción i.
    pub(super) fn segmented(
        &self,
        row: Row,
        options: Vec<(SharedString, bool)>,
        pick: fn(&mut Workspace, usize, &mut Window, &mut Context<Workspace>),
        enabled: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let c = &self.colors;
        let hover = c.hover;
        let (track, picked) = segmented_colors(c);
        h_flex()
            .flex_shrink_0()
            .p(px(2.))
            .gap(px(2.))
            .rounded(px(8.))
            .bg(track)
            .border_1()
            .border_color(c.border)
            .children(options.into_iter().enumerate().map(|(i, (label, active))| {
                div()
                    .id(SharedString::from(format!("seg-{}-{i}", row.index())))
                    .px(px(10.))
                    .h(px(24.))
                    .flex()
                    .items_center()
                    .rounded(px(6.))
                    .text_size(px(12.))
                    .map(|d| {
                        if active {
                            d.bg(picked).text_color(c.text).font_weight(FontWeight::MEDIUM)
                        } else {
                            d.text_color(c.muted)
                        }
                    })
                    .when(enabled && !active, |d| d.cursor_pointer().hover(move |s| s.bg(hover)))
                    .on_click(cx.listener(move |this, _, window, cx| {
                        if !enabled {
                            return;
                        }
                        this.settings_panel.selected = row.index();
                        pick(this, i, window, cx);
                        cx.notify();
                    }))
                    .child(label)
            }))
            .into_any_element()
    }

    fn font_control(&self, cx: &mut Context<Self>) -> AnyElement {
        let c = &self.colors;
        let hover = c.hover;
        let button = |id: &'static str, icon: IconName, tip: &'static str, step: f32, cx: &mut Context<Self>| {
            div()
                .id(id)
                .size(px(24.))
                .rounded(px(6.))
                .flex()
                .items_center()
                .justify_center()
                .cursor_pointer()
                .text_color(c.muted)
                .hover(move |s| s.bg(hover))
                .tooltip(move |window, cx| Tooltip::new(tip).build(window, cx))
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.settings_panel.selected = Row::FontSize.index();
                    this.set_font_size(this.settings.font_size + step, cx);
                }))
                .child(Icon::new(icon).size(px(13.)))
        };
        h_flex()
            .flex_shrink_0()
            .gap(px(4.))
            .items_center()
            .child(button(
                "font-smaller",
                IconName::Minus,
                t(T::FontSmaller),
                -FONT_STEP,
                cx,
            ))
            .child(
                div()
                    .w(px(30.))
                    .text_center()
                    .child(format!("{}", crate::num::round_i32(self.settings.font_size))),
            )
            .child(button("font-bigger", IconName::Plus, t(T::FontBigger), FONT_STEP, cx))
            .into_any_element()
    }

    /// `‹ nombre ›`: las flechas (o ←/→) pasan a la fuente anterior / siguiente. "Del tema (X)"
    /// vuelve a la que trae el tema.
    fn font_picker(&self, row: Row, cx: &mut Context<Self>) -> AnyElement {
        let c = &self.colors;
        let hover = c.hover;
        let (user, theme) = if row == Row::TerminalFont {
            (self.settings.terminal_font.as_deref(), self.theme.fonts.mono.as_str())
        } else {
            (self.settings.ui_font.as_deref(), self.theme.fonts.ui.as_str())
        };
        let label: SharedString = match user {
            Some(name) => name.to_string().into(),
            None => format!("{} ({theme})", t(T::FontFromTheme)).into(),
        };
        let arrow = |id: &'static str, icon: IconName, forward: bool, cx: &mut Context<Self>| {
            div()
                .id(SharedString::from(format!("{id}-{}", row.index())))
                .size(px(24.))
                .flex_shrink_0()
                .rounded(px(6.))
                .flex()
                .items_center()
                .justify_center()
                .cursor_pointer()
                .text_color(c.muted)
                .hover(move |s| s.bg(hover))
                .on_click(cx.listener(move |this, _, window, cx| {
                    this.settings_panel.selected = row.index();
                    this.change_setting(row, forward, window, cx);
                }))
                .child(Icon::new(icon).size(px(13.)))
        };
        h_flex()
            .flex_shrink_0()
            .gap(px(2.))
            .items_center()
            .child(arrow("font-prev", IconName::ChevronLeft, false, cx))
            .child(
                div()
                    .w(px(170.))
                    .text_center()
                    .whitespace_nowrap()
                    .overflow_hidden()
                    .text_ellipsis()
                    .text_color(c.muted)
                    .child(label),
            )
            .child(arrow("font-next", IconName::ChevronRight, true, cx))
            .into_any_element()
    }

    /// `‹ nombre ›` del tema claro u oscuro del tema automático: las flechas (o ←/→) pasan por los
    /// temas claros u oscuros.
    fn mode_theme_picker(&self, row: Row, cx: &mut Context<Self>) -> AnyElement {
        let c = &self.colors;
        let hover = c.hover;
        let enabled = !self.row_disabled(row);
        let id = self.mode_theme(row == Row::LightTheme);
        let label: SharedString = self
            .settings_panel
            .swatches
            .iter()
            .find(|sw| sw.id == id)
            .map_or_else(|| id.key().to_string().into(), |sw| sw.name.clone());
        let arrow = |name: &'static str, icon: IconName, forward: bool, cx: &mut Context<Self>| {
            div()
                .id(SharedString::from(format!("{name}-{}", row.index())))
                .size(px(24.))
                .flex_shrink_0()
                .rounded(px(6.))
                .flex()
                .items_center()
                .justify_center()
                .text_color(c.muted)
                .when(enabled, |d| d.cursor_pointer().hover(move |s| s.bg(hover)))
                .on_click(cx.listener(move |this, _, window, cx| {
                    this.settings_panel.selected = row.index();
                    this.change_setting(row, forward, window, cx);
                }))
                .child(Icon::new(icon).size(px(13.)))
        };
        h_flex()
            .flex_shrink_0()
            .gap(px(2.))
            .items_center()
            .child(arrow("mode-theme-prev", IconName::ChevronLeft, false, cx))
            .child(
                div()
                    .w(px(120.))
                    .text_center()
                    .whitespace_nowrap()
                    .overflow_hidden()
                    .text_ellipsis()
                    .text_color(c.muted)
                    .child(label),
            )
            .child(arrow("mode-theme-next", IconName::ChevronRight, true, cx))
            .into_any_element()
    }

    /// Fondo de la ventana: Mica, Mica Alt, vidrio o ninguno (apagado donde Windows no tiene Mica).
    fn window_effect_row(&self, cx: &mut Context<Self>) -> AnyElement {
        let available = window_effect_available();
        let current = self.settings.window_effect;
        let options = EFFECTS
            .iter()
            .zip([T::EffectMica, T::EffectMicaAlt, T::EffectGlass, T::EffectNone])
            .map(|(&e, label)| (t(label).into(), available && e == current))
            .collect();
        let hint = (!available).then(|| t(T::WindowEffectUnsupported));
        let control = self.segmented(
            Row::WindowEffect,
            options,
            |this, i, window, cx| {
                if let Some(&effect) = EFFECTS.get(i) {
                    this.set_window_effect(effect, window, cx);
                }
            },
            available,
            cx,
        );
        self.setting_row(Row::WindowEffect, hint, control, cx)
    }

    /// Fila "Fuentes en Windows": copia las incluidas que falten a las fuentes del usuario actual
    /// (para usarlas en otros programas). Kuntur no lo necesita: ya las carga solo.
    fn install_fonts_row(&self, cx: &mut Context<Self>) -> AnyElement {
        let c = &self.colors;
        let status: SharedString = match &self.settings_panel.font_install {
            FontInstall::Idle => SharedString::default(),
            FontInstall::Running => t(T::FontsInstalling).into(),
            FontInstall::Done(r) if r.installed == 0 => t(T::FontsAlready).into(),
            FontInstall::Done(r) => format!("{} {}", r.installed, t(T::FontsInstalledN)).into(),
            FontInstall::Failed(e) => e.clone().into(),
        };
        let failed = matches!(self.settings_panel.font_install, FontInstall::Failed(_));
        let control = h_flex()
            .flex_shrink_0()
            .gap(px(8.))
            .items_center()
            .child(
                div()
                    .max_w(px(150.))
                    .whitespace_nowrap()
                    .overflow_hidden()
                    .text_ellipsis()
                    .text_size(px(12.))
                    .text_color(if failed { c.error } else { c.muted })
                    .child(status),
            )
            .child(self.row_button("install-fonts", Row::InstallFonts, t(T::FontsInstall), cx))
            .into_any_element();
        self.setting_row(Row::InstallFonts, None, control, cx)
    }

    /// Botón con texto de una fila (aplica la fila, como Enter).
    fn row_button(
        &self,
        id: &'static str,
        row: Row,
        label: impl Into<SharedString>,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let c = &self.colors;
        let hover = c.hover;
        let (_, picked) = segmented_colors(c);
        div()
            .id(id)
            .flex_shrink_0()
            .px(px(12.))
            .h(px(26.))
            .flex()
            .items_center()
            .rounded(px(7.))
            .bg(picked)
            .border_1()
            .border_color(c.border)
            .text_size(px(12.))
            .cursor_pointer()
            .hover(move |s| s.bg(hover))
            .on_click(cx.listener(move |this, _, window, cx| {
                this.settings_panel.selected = row.index();
                this.change_setting(row, true, window, cx);
            }))
            .child(label.into())
            .into_any_element()
    }

    /// Copia y registra las fuentes en segundo plano (archivos y registro de Windows).
    fn install_fonts(&mut self, cx: &mut Context<Self>) {
        if matches!(self.settings_panel.font_install, FontInstall::Running) {
            return;
        }
        self.settings_panel.font_install = FontInstall::Running;
        self.settings_panel._font_install_task = Some(cx.spawn(async move |this, cx| {
            let result = cx
                .background_executor()
                .spawn(async { crate::fonts::install_for_user() })
                .await;
            let _ = this.update(cx, |w, cx| {
                w.settings_panel.font_install = match result {
                    Ok(report) => FontInstall::Done(report),
                    Err(e) => FontInstall::Failed(e),
                };
                w.settings_panel._font_install_task = None;
                cx.notify();
            });
        }));
        cx.notify();
    }

    /// Temas como ventanas en miniatura (su degradado, el panel y la tarjeta de la terminal) en una
    /// cuadrícula de 4 columnas que se achica con la ventana. El actual, con anillo.
    fn render_themes(&self, cx: &mut Context<Self>) -> AnyElement {
        let c = &self.colors;
        let marked = self.settings_panel.keyboard && self.settings_panel.selected == Row::Theme.index();
        let swatches = &self.settings_panel.swatches;
        let rows = swatches.chunks(THEME_COLS).map(|chunk| {
            let filler = THEME_COLS - chunk.len();
            h_flex()
                .w_full()
                .gap(px(12.))
                .children(chunk.iter().map(|sw| self.theme_thumb(sw, cx)))
                .children((0..filler).map(|_| div().flex_1().min_w_0()))
        });
        v_flex()
            .px(px(16.))
            .py(px(14.))
            .gap(px(10.))
            .when(marked, |d| d.bg(c.hover))
            .child(div().child(t(T::Theme)))
            .child(v_flex().gap(px(12.)).children(rows))
            .into_any_element()
    }

    fn theme_thumb(&self, sw: &Swatch, cx: &mut Context<Self>) -> AnyElement {
        let c = &self.colors;
        let current = sw.id == self.theme_id;
        let id = sw.id;
        let line = |w: f32, h: f32, color: Hsla| div().w(relative(w)).h(px(h)).rounded(px(3.)).bg(color);
        v_flex()
            .id(SharedString::from(format!("theme-{}", sw.id.key())))
            .flex_1()
            .min_w_0()
            .items_center()
            .gap(px(6.))
            .cursor_pointer()
            .on_click(cx.listener(move |this, _, window, cx| {
                this.settings_panel.selected = Row::Theme.index();
                this.set_theme(id, window, cx);
            }))
            .child(
                h_flex()
                    .relative()
                    .overflow_hidden()
                    .w_full()
                    .h(px(64.))
                    .p(px(5.))
                    .gap(px(5.))
                    .rounded(px(9.))
                    .bg(sw.window)
                    .map(|d| {
                        if current {
                            d.border_2().border_color(c.accent)
                        } else {
                            d.border_1().border_color(c.border)
                        }
                    })
                    .children(sw.glow.map(|glow| div().absolute().inset_0().bg(glow)))
                    .child(
                        v_flex()
                            .w(relative(0.26))
                            .h_full()
                            .pt(px(4.))
                            .gap(px(4.))
                            .child(line(1., 5., sw.accent))
                            .child(line(0.8, 4., sw.text.opacity(0.35)))
                            .child(line(0.6, 4., sw.text.opacity(0.35))),
                    )
                    .child(
                        v_flex()
                            .flex_1()
                            .h_full()
                            .p(px(6.))
                            .gap(px(4.))
                            .rounded(px(5.))
                            .bg(sw.bg)
                            .child(line(0.5, 4., sw.accent))
                            .child(line(0.85, 4., sw.text.opacity(0.55)))
                            .child(line(0.45, 4., sw.text.opacity(0.55))),
                    ),
            )
            .child(
                div()
                    .max_w_full()
                    .whitespace_nowrap()
                    .overflow_hidden()
                    .text_ellipsis()
                    .text_size(px(12.))
                    .when(current, |d| d.font_weight(FontWeight::MEDIUM))
                    .text_color(if current { c.text } else { c.muted })
                    .child(sw.name.clone()),
            )
            .into_any_element()
    }

    /// Fila "Versión instalada": estado (al día, disponible, descargando…) y el botón "Buscar
    /// ahora" o "Actualizar".
    fn updates_now_row(&self, cx: &mut Context<Self>) -> AnyElement {
        let c = &self.colors;
        let available = self.update_available();
        let label = self.update_action_label();
        let control = h_flex()
            .flex_shrink_0()
            .gap(px(8.))
            .items_center()
            .child(
                div()
                    .max_w(px(200.))
                    .whitespace_nowrap()
                    .overflow_hidden()
                    .text_ellipsis()
                    .text_size(px(12.))
                    .text_color(if available { c.accent } else { c.muted })
                    .child(self.update_status_text()),
            )
            .child(self.row_button("updates-now", Row::UpdatesNow, label, cx))
            .into_any_element();
        self.setting_row(Row::UpdatesNow, None, control, cx)
    }
}

// ── Modo aislado (Fase 3) ───────────────────────────────────────────────────

impl Workspace {
    /// Límites del agente aislado (memoria o CPU) como botones de opción.
    fn sandbox_segmented(
        &self,
        row: Row,
        values: &[u32],
        current: u32,
        labels: Vec<String>,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let options = labels
            .into_iter()
            .zip(values)
            .map(|(label, &v)| (label.into(), v == current))
            .collect();
        let pick: fn(&mut Workspace, usize, &mut Window, &mut Context<Workspace>) = if row == Row::SandboxMemory {
            |this, i, _window, _cx| {
                if let Some(&mb) = SANDBOX_MEMORY.get(i) {
                    this.settings.sandbox.memory_mb = mb;
                    this.persist();
                }
            }
        } else {
            |this, i, _window, _cx| {
                if let Some(&pct) = SANDBOX_CPU.get(i) {
                    this.settings.sandbox.cpu_percent = pct;
                    this.persist();
                }
            }
        };
        let control = self.segmented(row, options, pick, !self.row_disabled(row), cx);
        self.setting_row(row, None, control, cx)
    }

    /// Enciende o apaga el modo aislado. Al apagarlo, si quedaron carpetas marcadas, ofrece quitar
    /// las marcas.
    fn toggle_sandbox(&mut self, cx: &mut Context<Self>) {
        self.settings.sandbox.enabled = !self.settings.sandbox.enabled;
        self.persist();
        let marked =
            kuntur_sandbox::record::record_path().is_some_and(|p| !kuntur_sandbox::record::load(&p).is_empty());
        if !self.settings.sandbox.enabled && marked {
            self.sandbox_offer_unmark(None, cx);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{Row, Section, SharedString, cycle_font, filter_rows, fold, mode_themes, step_interval, step_visible};
    use crate::i18n::Lang;
    use kuntur_config::ThemeId;

    #[test]
    fn las_secciones_cubren_todas_las_filas_en_orden() {
        // ↑/↓ recorren las filas en el orden en que se ven, sección por sección.
        let flat: Vec<Row> = Section::ALL.iter().flat_map(|s| s.rows()).collect();
        assert_eq!(flat, Row::ALL.to_vec());
        for s in Section::ALL {
            assert!(s.groups().iter().all(|g| !g.is_empty()), "{s:?} con un grupo vacío");
        }
    }

    #[test]
    fn seccion_de_cada_fila() {
        assert_eq!(Section::of(Row::Theme), Section::Appearance);
        assert_eq!(Section::of(Row::WindowEffect), Section::Appearance);
        assert_eq!(Section::of(Row::FontSize), Section::Terminal);
        assert_eq!(Section::of(Row::TerminalFont), Section::Terminal);
        assert_eq!(Section::of(Row::Interval), Section::Notifications);
        assert_eq!(Section::of(Row::Language), Section::Language);
        assert_eq!(Section::of(Row::UpdatesNow), Section::Updates);
        for row in Row::ALL {
            assert!(Section::of(row).rows().contains(&row));
        }
    }

    #[test]
    fn la_barra_lateral_elige_la_primera_fila_de_la_seccion() {
        assert_eq!(Section::Appearance.first_row(), Row::Theme);
        assert_eq!(Section::Terminal.first_row(), Row::TerminalFont);
        assert_eq!(Section::Notifications.first_row(), Row::Notify);
        assert_eq!(Section::Language.first_row(), Row::Language);
        assert_eq!(Section::Updates.first_row(), Row::UpdatesAuto);
    }

    #[test]
    fn buscar_ignora_mayusculas_y_tildes() {
        assert_eq!(fold("Tamaño de Letra"), "tamano de letra");
        assert_eq!(fold("  Íconos ÚNICOS  "), "iconos unicos");
        assert_eq!(fold("Automático"), "automatico");
    }

    #[test]
    fn el_buscador_filtra_por_titulo_y_explicacion() {
        // Sin texto: todas.
        assert_eq!(filter_rows("", Lang::Es), Row::ALL.to_vec());
        assert_eq!(filter_rows("   ", Lang::Es), Row::ALL.to_vec());
        // Por el título, sin tildes ni mayúsculas.
        assert_eq!(filter_rows("TAMANO", Lang::Es), vec![Row::FontSize]);
        assert_eq!(
            filter_rows("fuente", Lang::Es),
            vec![Row::UiFont, Row::TerminalFont, Row::InstallFonts]
        );
        // Por la explicación de la fila ("Mica deja ver el color del escritorio").
        assert_eq!(filter_rows("escritorio", Lang::Es), vec![Row::WindowEffect]);
        // En el idioma de la interfaz.
        assert_eq!(filter_rows("font size", Lang::En), vec![Row::FontSize]);
        assert!(filter_rows("zzz", Lang::Es).is_empty());
    }

    #[test]
    fn flechas_entre_las_filas_visibles() {
        let visible = [Row::UiFont, Row::TerminalFont, Row::InstallFonts];
        assert_eq!(step_visible(&visible, Row::UiFont, true), Some(Row::TerminalFont));
        assert_eq!(step_visible(&visible, Row::TerminalFont, false), Some(Row::UiFont));
        // Sin dar la vuelta.
        assert_eq!(step_visible(&visible, Row::InstallFonts, true), Some(Row::InstallFonts));
        assert_eq!(step_visible(&visible, Row::UiFont, false), Some(Row::UiFont));
        // Una fila que el buscador ocultó: la primera visible.
        assert_eq!(step_visible(&visible, Row::Theme, true), Some(Row::UiFont));
        assert_eq!(step_visible(&[], Row::Theme, true), None);
    }

    #[test]
    fn la_fuente_pasa_por_la_del_tema_y_la_lista() {
        let opts: Vec<SharedString> = vec!["JetBrains Mono".into(), "Hack".into()];
        assert_eq!(cycle_font(&opts, None, true).as_deref(), Some("JetBrains Mono"));
        assert_eq!(cycle_font(&opts, Some("hack"), true), None);
        assert_eq!(cycle_font(&opts, None, false).as_deref(), Some("Hack"));
        // Una fuente escrita a mano que no está en la lista vuelve a empezar.
        assert_eq!(cycle_font(&opts, Some("Otra"), true).as_deref(), Some("JetBrains Mono"));
    }

    /// El tema automático elige su tema claro entre los claros y el oscuro entre los oscuros.
    #[test]
    fn temas_del_modo_claro_y_oscuro() {
        assert_eq!(mode_themes(true), vec![ThemeId::Claro, ThemeId::Bruma, ThemeId::White]);
        let dark = mode_themes(false);
        assert_eq!(dark.len(), ThemeId::ALL.len() - 3);
        assert_eq!(dark.first(), Some(&ThemeId::Grafito));
        assert!(!dark.contains(&ThemeId::Claro));
        assert_eq!(Section::of(Row::ThemeMode), Section::Appearance);
        assert_eq!(Section::of(Row::WindowsAccent), Section::Appearance);
        assert!(Row::LightTheme.needs_auto() && Row::DarkTheme.needs_auto());
        assert!(!Row::ThemeMode.needs_auto());
    }

    #[test]
    fn intervalo_avanza_y_retrocede_por_la_lista() {
        assert_eq!(step_interval(5, true), 15);
        assert_eq!(step_interval(5, false), 1);
        assert_eq!(step_interval(0, false), 0);
        assert_eq!(step_interval(30, true), 30);
        // Un valor escrito a mano en config.toml salta al más cercano de la lista.
        assert_eq!(step_interval(7, true), 15);
        assert_eq!(step_interval(7, false), 5);
        assert_eq!(step_interval(500, false), 30);
    }
}

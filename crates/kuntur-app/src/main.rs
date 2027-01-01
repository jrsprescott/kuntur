//! Kuntur: terminal para Windows pensada para agentes de IA.
// En release no abre una consola negra extra.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod agent_icons;
mod agent_resume;
mod agent_steps;
mod agent_teams;
mod agent_words;
mod agents_panel;
mod clipboard_image;
mod close_guard;
mod closed_tabs;
mod command_palette;
mod connections;
mod control;
mod databases;
mod density;
mod diff_comments;
mod dock;
mod file_icons;
mod file_menu;
mod fit;
mod folder_color;
mod fonts;
mod git_marks;
mod git_status;
mod global_hotkey;
mod i18n;
mod idle;
mod image_paste;
mod inbox;
mod keep_awake;
mod keynav;
mod limit_alerts;
mod marquee;
mod menu;
mod menu_nav;
mod mobile;
mod monitor;
mod motion;
mod notify;
mod num;
mod palette_actions;
mod project_tasks;
mod prompt_editor;
mod recent_tabs;
mod sandbox;
mod screen_restore;
mod session_note;
mod sessions;
mod shortcut_sheet;
mod sidebar;
mod split;
mod system_theme;
mod taskbar;
mod templates;
mod terminal_view;
mod theme_bridge;
mod tray;
mod usage_format;
mod welcome;
mod window_effect;
mod workspace;
mod worktree_flow;

use std::borrow::Cow;
use std::path::PathBuf;

use gpui_kit::component::TitleBar;
use gpui_kit::*;
use kuntur_config::Settings;
use workspace::Workspace;

// Íconos que no vienen en el paquete por defecto de gpui-kit.
gpui_kit::assets::icon_assets!(
    ExtraIcons,
    [
        Command,
        ChartColumn,
        ScrollText,
        Play,
        Hammer,
        FlaskConical,
        WandSparkles,
        Undo2,
        Redo2,
        Columns3,
        Server,
        Pencil,
        Trash,
        Download,
        Plug,
        FileCode,
        FileImage,
        FileArchive,
        // Panel de Archivos: ícono por tipo, como VS Code (ver `file_icons.rs`).
        FileText,
        FileBraces,
        FileCog,
        FileKey,
        FileLock,
        FileTerminal,
        FileSpreadsheet,
        FileMusic,
        FileVideoCamera,
        FileType,
        FileClock,
        Presentation,
        Database,
        Package,
        GitBranch,
        Container,
        Scale,
        BookOpen,
        FolderGit,
        FolderGit2,
        FolderCode,
        FolderCog,
        FolderCheck,
        FolderBookmark,
        FolderOutput,
        FolderHeart,
        // Pestañas: ícono de shell y de conexión remota (ver `workspace/title_bar.rs`).
        Terminal,
        Monitor,
        // Fase 2: comentarios en el diff, ciclo del worktree y PR (ver `workspace/worktree_view.rs`).
        GitCompare,
        GitMerge,
        GitPullRequest,
        GitPullRequestCreate,
        Archive,
        Wrench,
        MessageSquare,
        MessageSquarePlus,
        TriangleAlert,
        // Fase 3: compañero de un equipo de agentes bajo su líder (barra lateral).
        CornerDownRight,
        // Modo aislado (Fase 3): candado de la pestaña y "quitar las marcas" en la paleta.
        Lock,
        LockOpen,
        // Fase 3: color de la carpeta, hoja de atajos, notas y reabrir la pestaña cerrada.
        Palette,
        Keyboard,
        StickyNote,
        RotateCcw,
        // Editor de archivos en la vista previa: guardar, deshacer, rehacer y volver a la vista.
        Save,
        Undo2,
        Redo2,
        Eye,
        EyeOff,
        // 0.7.0: vista de tabla (CSV / .env).
        Sheet,
        // 0.9.0
        ArrowUpRight,
        CheckCheck,
        ClipboardPaste,
        Clock,
        Columns2,
        LayoutTemplate,
        Mail,
        Maximize2,
        Minimize2
    ]
);

/// Íconos por defecto de gpui-kit + los que agrega Kuntur.
struct KunturAssets;

impl AssetSource for KunturAssets {
    fn load(&self, path: &str) -> Result<Option<Cow<'static, [u8]>>> {
        // Ajustes v0.2.1: íconos de marca de los agentes (`agents/…`).
        if let Some(bytes) = agent_icons::asset(path) {
            return Ok(Some(Cow::Borrowed(bytes)));
        }
        match gpui_kit::assets::Assets.load(path) {
            Ok(Some(bytes)) => Ok(Some(bytes)),
            _ => ExtraIcons.load(path),
        }
    }

    fn list(&self, path: &str) -> Result<Vec<SharedString>> {
        let mut all = gpui_kit::assets::Assets.list(path)?;
        all.extend(ExtraIcons.list(path)?);
        if agent_icons::PREFIX.starts_with(path) {
            all.extend(agent_icons::paths().map(SharedString::from));
        }
        Ok(all)
    }
}

/// `KUNTUR_CONFIG` (pruebas) o `%APPDATA%\Kuntur\config.toml`.
fn config_path() -> Option<PathBuf> {
    std::env::var_os("KUNTUR_CONFIG")
        .map(PathBuf::from)
        .or_else(Settings::default_path)
}

/// Pruebas de humo: `KUNTUR_SMOKE_DISPLAY=n` abre la ventana en la pantalla n (contando de
/// izquierda a derecha desde 0) y **sin tomar el foco**, para no interrumpir lo que el usuario hace
/// en la pantalla principal (por ejemplo, un juego a pantalla completa).
fn smoke_window(options: &mut WindowOptions, cx: &App) {
    let Some(index) = std::env::var("KUNTUR_SMOKE_DISPLAY")
        .ok()
        .and_then(|v| v.trim().parse::<usize>().ok())
    else {
        return;
    };
    options.focus = false;
    let mut displays = cx.displays();
    displays.sort_by(|a, b| {
        a.bounds()
            .origin
            .x
            .partial_cmp(&b.bounds().origin.x)
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    // Fase 3: `KUNTUR_SMOKE_HEIGHT` (px) prueba ventanas bajas (paneles que se desplazan por dentro).
    let height = std::env::var("KUNTUR_SMOKE_HEIGHT")
        .ok()
        .and_then(|v| v.trim().parse::<f32>().ok())
        .map_or(1000., |h| h.clamp(320., 1400.));
    if let Some(display) = displays.get(index) {
        let id = display.id();
        options.display_id = Some(id);
        options.window_bounds = Some(WindowBounds::Windowed(Bounds::centered(
            Some(id),
            size(px(1536.), px(height)),
            cx,
        )));
    }
}

fn main() {
    let config = config_path();
    let settings = config.as_deref().map_or_default(Settings::load);
    terminal_view::ghost::init(settings.autocompletado);

    gpui_kit::application().with_assets(KunturAssets).run(move |cx| {
        gpui_kit::init(cx);
        // Sin animaciones si Windows las tiene apagadas (Accesibilidad → Efectos de animación).
        motion::install(cx);
        // Texto por carácter en la terminal (ñ por atajos, teclas muertas, AltGr, IME).
        terminal_view::install_keyboard_tracking(cx);
        // Tab y Shift+Tab van al shell, no al cambio de foco de gpui-kit.
        terminal_view::install_key_bindings(cx);
        // Instalado con el MSI (F11): la ventana usa el AUMID del acceso del menú Inicio (se agrupa
        // con él en la barra de tareas). Sin instalar no se toca nada.
        if notify::app_id_registered() {
            cx.set_app_identity(notify::APP_ID, notify::APP_NAME);
        }
        // Al cerrar la ventana termina la app (y con ella los shells).
        cx.on_window_closed(|cx, _| {
            if cx.windows().is_empty() {
                cx.quit();
            }
        })
        .detach();

        let mut options = WindowOptions {
            titlebar: Some(TitlebarOptions {
                title: Some("Kuntur".into()),
                ..TitleBar::title_bar_options()
            }),
            window_min_size: Some(size(px(480.), px(320.))),
            ..TitleBar::window_options()
        };
        smoke_window(&mut options, cx);
        // Abrir la ventana es asíncrono desde gpui-kit 0.13; sin ventana no hay nada que hacer.
        let opening = gpui_kit::open_window(options, cx, |window, cx| {
            cx.new(|cx| Workspace::new(window, cx, settings, config))
        });
        cx.spawn(async move |cx| {
            let (window, _) = opening.await.expect("no se pudo abrir la ventana");
            // El kit pinta su propio fondo opaco detrás de todo: taparía Mica y el vidrio. El fondo lo
            // pone Kuntur (`UiColors::window`).
            let _ = window.update(cx, |root, _, cx| {
                if let Ok(root) = root.downcast::<gpui_kit::base::Root>() {
                    root.update(cx, |root, cx| {
                        root.style().background = Some(transparent_black().into());
                        cx.notify();
                    });
                }
            });
        })
        .detach();
    });
}

#[cfg(test)]
mod icon_tests {
    use gpui_kit::AssetSource as _;

    /// `LayoutTemplate` → `layout-template`, `ALargeSmall` → `a-large-small`, `Columns2` → `columns-2`.
    fn kebab(name: &str) -> String {
        let mut out = String::new();
        for c in name.chars() {
            if !out.is_empty() && (c.is_ascii_uppercase() || c.is_ascii_digit()) {
                out.push('-');
            }
            out.push(c.to_ascii_lowercase());
        }
        out
    }

    fn sources(dir: &std::path::Path, out: &mut String) {
        for entry in std::fs::read_dir(dir).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                sources(&path, out);
            } else if path.extension().is_some_and(|e| e == "rs") {
                out.push_str(&std::fs::read_to_string(path).unwrap());
            }
        }
    }

    /// Un ícono que no viene en los recursos se ve en blanco, sin ningún error: aquí se busca cada
    /// `IconName::…` escrito en la aplicación.
    #[test]
    fn todos_los_iconos_usados_vienen_en_la_app() {
        let mut code = String::new();
        sources(&std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src"), &mut code);
        let names: std::collections::BTreeSet<&str> = code
            .split("IconName::")
            .skip(1)
            .filter_map(|rest| rest.split(|c: char| !c.is_ascii_alphanumeric()).next())
            .filter(|n| n.starts_with(|c: char| c.is_ascii_uppercase()))
            .collect();
        assert!(names.len() > 30, "se encontraron {}", names.len());
        let missing: Vec<&str> = names
            .into_iter()
            .filter(|n| {
                let path = format!("icons/{}.svg", kebab(n));
                !matches!(super::KunturAssets.load(&path), Ok(Some(_)))
            })
            .collect();
        assert!(missing.is_empty(), "faltan en `ExtraIcons`: {missing:?}");
    }
}

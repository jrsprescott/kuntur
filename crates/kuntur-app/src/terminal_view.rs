mod attention;
mod block_actions;
mod blocks;
mod cursor;
mod fold_anim;
pub use block_actions::{BlockAction, BlockActionEvent};
pub use blocks::{BlockEvent, BlockFold};
pub(crate) mod ghost;
mod image_bar;
mod recent;
mod scrollbar;
mod search_bar;
mod sticky_shadow;

use std::cell::Cell;
use std::rc::Rc;
use std::sync::Arc;

use gpui_kit::*;
use kuntur_term::{
    CursorKind, Emulator, GridSize, InputSide, Key, KeyTarget, Mods, MouseAction, MouseButtonKind, MouseMode,
    MouseReport, MouseReporting, Palette, Pane, PaneOptions, Rgb8, Screen, SelectionKind, Side, TermMode,
    encode_key_for, encode_mouse,
};

mod links;
pub use image_bar::PasteEvent;
pub use links::LinkEvent;

const LINE_HEIGHT_FACTOR: f32 = 1.3;
/// Tamaño hasta el primer dibujo (después se ajusta al área real).
pub const INITIAL_SIZE: GridSize = GridSize { cols: 100, rows: 30 };

/// `on_change` de un panel: avisa a la vista (desde el hilo lector) que hay salida nueva.
pub fn notifier(tx: smol::channel::Sender<()>) -> impl Fn() + Send + 'static {
    move || {
        let _ = tx.try_send(());
    }
}
/// Número de una tecla de función por su nombre en GPUI ("f1" → 1, "f12" → 12).
fn function_key(name: &str) -> Option<u8> {
    name.strip_prefix('f').filter(|n| !n.is_empty())?.parse().ok()
}

/// Fuente de respaldo para los símbolos que ninguna fuente monoespaciada trae (`⏺ ✻ ⎿ ✔`, los que
/// usa Claude Code). Sin ella, Windows los toma de Segoe UI Emoji y salen como emojis a color; Segoe
/// UI Symbol los dibuja monocromos, del color del texto. Después siguen los respaldos del sistema.
const SYMBOL_FALLBACK: &str = "Segoe UI Symbol";

/// Fuente de la terminal con [`SYMBOL_FALLBACK`] como respaldo.
pub(crate) fn terminal_font(family: SharedString) -> Font {
    Font {
        fallbacks: Some(FontFallbacks::from_fonts(vec![SYMBOL_FALLBACK.to_string()])),
        ..font(family)
    }
}

/// Contraste mínimo del texto contra su fondo (WCAG 3:1): ningún color de programa queda invisible.
const MIN_CONTRAST: f32 = 3.0;
/// Opacidad del texto fantasma del autocompletado (sobre el color del texto).
const GHOST_OPACITY: f32 = 0.42;

/// Texto que llega "por carácter" (`WM_CHAR` en Windows, IME en todos): así entran la ñ de un atajo
/// de `AutoHotkey` o `PowerToys`, las teclas muertas (`~` + `n` → `ñ` en US-Internacional), `AltGr`, el
/// Alt+código numérico y los métodos de entrada (chino, japonés…), sin importar el idioma de Windows.
///
/// Cada tecla física manda dos cosas: la pulsación (`KeyDownEvent`) y, si escribe algo, su carácter.
/// Para no escribir dos veces, la pulsación anota aquí el carácter que vendrá (`swallow`); si la
/// terminal la deja pasar como texto, la borra; si alguien la usó (un atajo, la paleta, Ctrl+Espacio),
/// el carácter que llega igual se descarta. Lo que llega sin pulsación (inyectado por un programa)
/// siempre se escribe.
#[derive(Default)]
pub struct TerminalKeyboard {
    swallow: Option<String>,
    /// Hay un panel encima que se queda con el teclado (paleta, conexiones, MCP, ajustes).
    pub blocked: bool,
}

impl Global for TerminalKeyboard {}

/// Instala el seguimiento de pulsaciones (una vez, al arrancar la app).
pub fn install_keyboard_tracking(cx: &mut App) {
    cx.set_global(TerminalKeyboard::default());
    cx.intercept_keystrokes(|ev, _, cx| {
        cx.global_mut::<TerminalKeyboard>()
            .swallow
            .clone_from(&ev.keystroke.key_char);
    })
    .detach();
}

/// Contexto de teclado de la terminal (ver [`key_bindings`]).
const KEY_CONTEXT: &str = "Terminal";

/// Atajos que se apagan dentro de la terminal: el `Root` de gpui-kit usa Tab y Shift+Tab para pasar
/// el foco al control siguiente, y GPUI despacha los atajos antes que `on_key_down`. Sin esto, Tab
/// nunca llega al shell (ni al autocompletado de Kuntur ni al de `PSReadLine`) y la terminal pierde
/// el foco. `NoAction` en un contexto más profundo anula el atajo de `Root` solo aquí.
fn key_bindings() -> [KeyBinding; 2] {
    [
        KeyBinding::new("tab", NoAction, Some(KEY_CONTEXT)),
        KeyBinding::new("shift-tab", NoAction, Some(KEY_CONTEXT)),
    ]
}

/// Registra [`key_bindings`] (una vez, al arrancar, después de `gpui_kit::init`).
pub fn install_key_bindings(cx: &mut App) {
    cx.bind_keys(key_bindings());
}

/// ¿Se escribe este texto que llegó por carácter? (ver [`TerminalKeyboard`])
fn take_char_input(text: &str, cx: &mut App) -> bool {
    let Some(kb) = cx.try_global::<TerminalKeyboard>() else {
        return true;
    };
    if kb.blocked {
        return false;
    }
    let kb = cx.global_mut::<TerminalKeyboard>();
    kb.swallow.take().as_deref() != Some(text)
}

/// La terminal no usó la pulsación: su carácter (si lo hay) se escribe cuando llegue.
fn delegate_char_input(cx: &mut App) {
    if let Some(kb) = cx.try_global::<TerminalKeyboard>()
        && kb.swallow.is_some()
    {
        cx.global_mut::<TerminalKeyboard>().swallow = None;
    }
}

#[derive(Clone, Copy)]
struct Metrics {
    cell_w: Pixels,
    line_h: Pixels,
}

/// Avisos de la terminal a quien la contiene (el `Workspace`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TerminalEvent {
    /// El programa cambió el título (OSC 0/2).
    TitleChanged,
    /// El programa terminó (por ejemplo, `exit`).
    Exited,
    /// Cambió el progreso que informa el programa (OSC 9;4).
    ProgressChanged,
}

pub struct TerminalView {
    pane: Arc<Pane>,
    palette: Palette,
    /// Fondo del área (puede tener alfa para dejar ver el degradado de la ventana).
    background: Hsla,
    font_family: SharedString,
    font_size: f32,
    focus: FocusHandle,
    bounds: Rc<Cell<Bounds<Pixels>>>,
    last_size: Rc<Cell<GridSize>>,
    selecting: bool,
    /// Botón apretado cuyo clic se envió al programa (modo mouse de nvim, htop, opencode…).
    mouse_button: Option<MouseButtonKind>,
    /// Última celda informada al programa: el movimiento solo se envía al cambiar de celda.
    mouse_cell: Option<(usize, usize)>,
    title: Option<String>,
    /// Último progreso visto (OSC 9;4).
    progress: Option<kuntur_term::progress::Progress>,
    exited: bool,
    /// F8: enlace subrayado con Ctrl, última posición del mouse y modo de humo "todos".
    hover_link: Option<links::HoverLink>,
    /// Celda (y si había Ctrl y Shift) del último cálculo de `hover_link`: no se recalcula en la misma.
    hover_cell: Option<(usize, usize, bool, bool)>,
    /// Clic normal sobre una URL: se abre al soltar si no hubo arrastre (selección).
    pending_link: Option<(Point<Pixels>, kuntur_term::Link)>,
    last_mouse: Option<Point<Pixels>>,
    show_all_links: bool,
    /// Bloque (su primera línea absoluta) con el mouse sobre su raya del margen izquierdo.
    hover_block: Option<i64>,
    /// Barra de acciones del bloque bajo el mouse (ver `block_actions.rs`).
    block_hover: block_actions::BlockHover,
    /// Autocompletado en gris (ver `ghost.rs`).
    ghost: ghost::Ghost,
    /// Barra del agente con las imágenes pegadas (ajustes v0.2, ver `image_bar.rs`).
    image_bar: image_bar::ImageBar,
    /// Texto en composición de un método de entrada (IME); se escribe recién al confirmarlo.
    marked: Option<String>,
    /// Celda del cursor y medidas del último dibujo: ahí se abre la ventana del IME.
    ime_cursor: Option<(usize, usize)>,
    /// Deslizamiento del cursor entre celdas (ver `cursor.rs`).
    cursor_slide: cursor::CursorSlide,
    /// Línea absoluta de cada fila en el último cuadro (con comandos plegados no son seguidas).
    view_lines: Vec<Option<i64>>,
    /// Comando que se está plegando o desplegando (ver `fold_anim.rs`).
    fold_anim: Option<fold_anim::FoldAnim>,
    /// Etiquetas de plegado del último cuadro y próximo redibujo de un comando en curso.
    fold_hits: blocks::FoldHits,
    block_tick: Option<std::time::Instant>,
    /// Campana visual y atenuado sin foco (ver `attention.rs`).
    attention: attention::Attention,
    ime_metrics: Option<Metrics>,
    /// Buscar en la salida (Ctrl+Shift+F), ver `search_bar.rs`.
    search: Option<search_bar::SearchBar>,
    /// Área de la barra de desplazamiento en el último cuadro, y la marca de prompt bajo el mouse
    /// (su línea), ver `scrollbar.rs`.
    scroll_track: Rc<Cell<Bounds<Pixels>>>,
    prompt_hover: Option<usize>,
    _pump: Task<()>,
}

fn to_color(c: Rgb8) -> Hsla {
    rgb((u32::from(c.r) << 16) | (u32::from(c.g) << 8) | u32::from(c.b)).into()
}

impl EventEmitter<TerminalEvent> for TerminalView {}
impl EventEmitter<PasteEvent> for TerminalView {}

impl TerminalView {
    pub fn new(
        window: &mut Window,
        cx: &mut Context<Self>,
        mut opts: PaneOptions,
        palette: Palette,
        font_family: SharedString,
        font_size: f32,
    ) -> Self {
        let size = INITIAL_SIZE;
        opts.size = size;
        let make = move |tx: smol::channel::Sender<()>| {
            // Si el shell guardado ya no existe, se abre el predeterminado en vez de fallar.
            Pane::spawn(&opts, notifier(tx.clone()))
                .or_else(|_| Pane::spawn(&PaneOptions::default_shell(size), notifier(tx)))
                .expect("no se pudo abrir el shell")
        };
        Self::with_pane(window, cx, make, palette, font_family, font_size)
    }

    /// Vista sobre un panel ya armado (por ejemplo, una terminal remota por SSH). `make` recibe el
    /// canal de aviso: [`notifier`] lo convierte en el `on_change` del panel.
    pub fn with_pane(
        window: &mut Window,
        cx: &mut Context<Self>,
        make: impl FnOnce(smol::channel::Sender<()>) -> Pane,
        palette: Palette,
        font_family: SharedString,
        font_size: f32,
    ) -> Self {
        let (tx, rx) = smol::channel::bounded::<()>(1);
        let size = INITIAL_SIZE;
        let pane = make(tx);

        // El hilo del PTY avisa por el canal; aquí se redibuja en el hilo de la UI.
        let pump = cx.spawn(async move |this, cx| {
            while rx.recv().await.is_ok() {
                if this.update(cx, TerminalView::on_output).is_err() {
                    break;
                }
            }
        });

        let focus = cx.focus_handle();
        window.focus(&focus, cx);

        Self {
            pane: Arc::new(pane),
            background: to_color(palette.bg),
            palette,
            font_family,
            font_size,
            focus,
            bounds: Rc::new(Cell::new(Bounds::default())),
            last_size: Rc::new(Cell::new(size)),
            selecting: false,
            mouse_button: None,
            mouse_cell: None,
            title: None,
            progress: None,
            exited: false,
            hover_link: None,
            hover_cell: None,
            pending_link: None,
            last_mouse: None,
            show_all_links: false,
            hover_block: None,
            block_hover: block_actions::BlockHover::default(),
            ghost: ghost::Ghost::default(),
            image_bar: image_bar::ImageBar::default(),
            marked: None,
            ime_cursor: None,
            cursor_slide: cursor::CursorSlide::default(),
            view_lines: Vec::new(),
            fold_anim: None,
            fold_hits: blocks::FoldHits::default(),
            block_tick: None,
            attention: attention::Attention::default(),
            ime_metrics: None,
            search: None,
            scroll_track: Rc::new(Cell::new(Bounds::default())),
            prompt_hover: None,
            _pump: pump,
        }
    }

    /// Terminal remota (F6): sin autocompletado local (ver `ghost.rs`).
    pub fn set_remote(&mut self) {
        self.ghost.set_remote();
    }

    /// Hubo salida nueva del programa: redibujar y avisar si cambió el título o terminó.
    fn on_output(&mut self, cx: &mut Context<Self>) {
        cx.notify();
        self.ghost.refresh(&self.pane);
        let title = self.pane.title();
        if title != self.title {
            self.title = title;
            cx.emit(TerminalEvent::TitleChanged);
        }
        let progress = self.pane.progress();
        if progress != self.progress {
            self.progress = progress;
            cx.emit(TerminalEvent::ProgressChanged);
        }
        if !self.exited && self.pane.has_exited() {
            self.exited = true;
            cx.emit(TerminalEvent::Exited);
        }
    }

    /// Progreso que informa el programa (OSC 9;4), si hay.
    pub fn progress(&self) -> Option<kuntur_term::progress::Progress> {
        self.progress
    }

    /// Prueba de humo: escribe comandos en el shell desde dentro de la app (sin simular teclado
    /// del sistema). "\n" (literal) separa comandos.
    pub fn send_smoke_input(&self, input: String) {
        let pane = Arc::clone(&self.pane);
        std::thread::spawn(move || {
            std::thread::sleep(std::time::Duration::from_millis(2500));
            for cmd in input.split("\\n") {
                // Como un Enter desde el teclado: el comando queda como bloque (OSC 133).
                pane.mark_command_start();
                let _ = pane.write(format!("{cmd}\r").as_bytes());
                std::thread::sleep(std::time::Duration::from_millis(600));
            }
            ghost::smoke_type(&pane);
        });
    }

    /// Escribe una línea en el shell y Enter, como si se tecleara (abrir un agente por pedido del
    /// usuario). `delay` deja arrancar al shell de una terminal recién abierta.
    pub fn send_line(&self, line: String, delay: std::time::Duration) {
        let pane = Arc::clone(&self.pane);
        std::thread::spawn(move || {
            if !delay.is_zero() {
                std::thread::sleep(delay);
            }
            let _ = pane.write(format!("{line}\r").as_bytes());
        });
    }

    /// Corre `line` en el prompt como si el usuario la hubiera escrito: queda como un bloque, con su
    /// código de salida. En una terminal recién abierta espera a que el shell muestre su prompt.
    pub fn run_line(&self, line: String) {
        const PROMPT_WAIT: std::time::Duration = std::time::Duration::from_secs(10);
        const STEP: std::time::Duration = std::time::Duration::from_millis(100);
        let pane = Arc::clone(&self.pane);
        std::thread::spawn(move || {
            let start = std::time::Instant::now();
            // Un shell sin marcas (cmd, bash) nunca avisa: se le escribe igual al vencer la espera.
            while pane.shell_state().phase != kuntur_term::ShellPhase::Input && start.elapsed() < PROMPT_WAIT {
                std::thread::sleep(STEP);
            }
            if pane.write(line.as_bytes()).is_err() {
                return;
            }
            // Que el shell alcance a dibujar lo escrito: de ahí se lee el comando del bloque.
            std::thread::sleep(STEP * 2);
            pane.mark_command_start();
            // Si falla, el programa se cerró y no hay a quién avisar.
            let _ = pane.write(b"\r");
        });
    }

    /// Pega texto sin Enter (respeta bracketed paste), tras `delay` si la terminal recién se abre.
    /// "Enviar a terminal" (F5b): el comando queda escrito para revisarlo; nunca se ejecuta solo.
    pub fn paste_text(&self, text: String, delay: std::time::Duration) {
        let pane = Arc::clone(&self.pane);
        std::thread::spawn(move || {
            if !delay.is_zero() {
                std::thread::sleep(delay);
            }
            let _ = pane.paste(&text);
        });
    }

    /// Fase 3 (`kuntur send`): pega `text` (ya sin caracteres de control) y solo con `enter` pulsa
    /// Enter. Sin pegado entre corchetes, los saltos de línea se vuelven espacios: nunca ejecutan nada.
    pub fn send_cli_text(&self, text: &str, enter: bool) {
        let bracketed = self
            .pane
            .with_emulator(|e| e.mode().contains(TermMode::BRACKETED_PASTE));
        let text = crate::control::flatten_lines(text, bracketed);
        let _ = self.pane.paste(&text);
        if enter {
            let _ = self.pane.write(b"\r");
        }
    }

    /// Escribe bytes tal cual (respuesta a un pedido de permiso, por clic del usuario).
    pub fn write_bytes(&self, bytes: &[u8]) {
        let _ = self.pane.write(bytes);
    }

    /// Texto seleccionado con el mouse, si hay.
    pub fn selection_text(&self) -> Option<String> {
        self.pane.with_emulator(|e| e.selection_text())
    }

    /// Último estado de agente informado por OSC 7501 (se entrega una vez).
    pub fn take_agent_signal(&self) -> Option<kuntur_term::AgentSignal> {
        self.pane.take_agent_signal()
    }

    pub fn set_palette(&mut self, palette: Palette, background: Hsla, cx: &mut Context<Self>) {
        self.palette = palette;
        self.background = background;
        cx.notify();
    }

    pub fn set_font(&mut self, family: SharedString, size: f32, cx: &mut Context<Self>) {
        self.font_family = family;
        self.font_size = size;
        cx.notify();
    }

    /// Título que puso el programa (OSC 0/2), si puso alguno.
    pub fn title(&self) -> Option<&str> {
        self.title.as_deref()
    }

    /// PID del shell de la sesión.
    pub fn pid(&self) -> Option<u32> {
        self.pane.pid()
    }

    /// Carpeta actual informada por el shell (OSC 7 / OSC 9;9).
    pub fn cwd(&self) -> Option<std::path::PathBuf> {
        self.pane.cwd()
    }

    /// Lo que se ve y el historial reciente, para mostrarlo al reabrir (idea 20).
    pub fn saved_text(&self) -> Option<String> {
        self.pane.saved_text()
    }

    /// Tiempo desde la última salida del programa.
    pub fn last_output_age(&self) -> std::time::Duration {
        self.pane.last_output_age()
    }

    pub fn focus(&self, window: &mut Window, cx: &mut App) {
        window.focus(&self.focus, cx);
    }

    /// ¿Tiene el teclado?
    pub fn is_focused(&self, window: &Window) -> bool {
        self.focus.is_focused(window)
    }

    fn metrics(&self, window: &mut Window) -> Metrics {
        let font_size = px(self.font_size);
        let text = window.text_system();
        let font_id = text.resolve_font(&font(self.font_family.clone()));
        let cell_w = text.advance(font_id, font_size, 'm').map_or(px(8.0), |s| s.width);
        Metrics {
            cell_w,
            line_h: (font_size * LINE_HEIGHT_FACTOR).round(),
        }
    }
    fn cell_at(&self, pos: Point<Pixels>, m: Metrics) -> (usize, usize, Side) {
        let b = self.bounds.get();
        let x = f32::from(pos.x - b.origin.x).max(0.0);
        let y = f32::from(pos.y - b.origin.y).max(0.0);
        let cw = f32::from(m.cell_w);
        let col = crate::num::floor_usize(x / cw);
        let row = crate::num::floor_usize(y / f32::from(m.line_h));
        let side = if x - col as f32 * cw < cw / 2.0 {
            Side::Left
        } else {
            Side::Right
        };
        let grid = self.last_size.get();
        (col.min(grid.cols as usize - 1), row.min(grid.rows as usize - 1), side)
    }

    fn copy_selection(&self, cx: &mut Context<Self>) -> bool {
        match self.pane.with_emulator(|e| e.selection_text()) {
            Some(text) => {
                cx.write_to_clipboard(ClipboardItem::new_string(text));
                self.pane.with_emulator(kuntur_term::Emulator::clear_selection);
                cx.notify();
                true
            }
            None => false,
        }
    }

    /// Ctrl+V: texto como siempre; una imagen o archivos copiados van al `Workspace` (ajustes v0.2).
    fn paste_clipboard(&self, cx: &mut Context<Self>) {
        self.paste_or_request(cx);
    }

    fn on_key(&mut self, ev: &KeyDownEvent, _window: &mut Window, cx: &mut Context<Self>) {
        let ks = &ev.keystroke;
        let m = ks.modifiers;
        let key = ks.key.as_str();

        // Buscar en la salida: Ctrl+Shift+F abre o cierra; abierta, las teclas son de la búsqueda.
        if m.control && m.shift && !m.alt && key == "f" {
            self.toggle_search(cx);
            cx.stop_propagation();
            return;
        }
        if self.search_open() && self.search_key(ev, cx) {
            cx.stop_propagation();
            return;
        }

        // Atajos de copiar/pegar (como Windows Terminal).
        match (m.control, m.shift, key) {
            (true, true, "c") => {
                self.copy_selection(cx);
                return;
            }
            // Saltar entre comandos (bloques OSC 133).
            (true, true, "up" | "down") if !m.alt && self.jump_block(key == "up", cx) => {
                cx.stop_propagation();
                return;
            }
            (true, true | false, "v") | (false, true, "insert") => {
                self.paste_clipboard(cx);
                return;
            }
            // Mac: Cmd+V también pega (ajustes v0.2).
            (false, _, "v") if cfg!(target_os = "macos") && m.platform => {
                self.paste_clipboard(cx);
                return;
            }
            (true, false, "c") if self.copy_selection(cx) => return,
            (false, true, "pageup") => {
                self.pane.with_emulator(|e| e.scroll(10));
                cx.notify();
                return;
            }
            (false, true, "pagedown") => {
                self.pane.with_emulator(|e| e.scroll(-10));
                cx.notify();
                return;
            }
            _ => {}
        }

        // Autocompletado: Tab acepta la sugerencia en gris, Esc la oculta, Enter la registra.
        if !m.control && !m.alt && !m.shift && self.ghost.on_key(key, &self.pane) == ghost::KeyOutcome::Handled {
            cx.notify();
            cx.stop_propagation();
            return;
        }

        let mods = Mods {
            ctrl: m.control,
            alt: m.alt,
            shift: m.shift,
        };
        // Texto: lo escribe el carácter que manda el sistema (ver `TerminalKeyboard`), que ya viene
        // con la distribución del teclado, las teclas muertas, AltGr y los atajos de cada usuario.
        // Con Ctrl o Alt (sin AltGr) sigue siendo un atajo para el programa (Ctrl+C, Alt+B…).
        let named = matches!(
            key,
            "enter"
                | "backspace"
                | "tab"
                | "escape"
                | "up"
                | "down"
                | "left"
                | "right"
                | "home"
                | "end"
                | "pageup"
                | "pagedown"
                | "delete"
                | "insert"
        ) || (key.len() >= 2 && key.starts_with('f') && key[1..].parse::<u8>().is_ok());
        let altgr_text = m.control && m.alt && ks.key_char.is_some();
        if !named && ((!m.control && !m.alt) || altgr_text) {
            delegate_char_input(cx);
            return;
        }

        let k = match key {
            "enter" => Key::Enter,
            "backspace" => Key::Backspace,
            "tab" => Key::Tab,
            "escape" => Key::Escape,
            "up" => Key::Up,
            "down" => Key::Down,
            "left" => Key::Left,
            "right" => Key::Right,
            "home" => Key::Home,
            "end" => Key::End,
            "pageup" => Key::PageUp,
            "pagedown" => Key::PageDown,
            "delete" => Key::Delete,
            "insert" => Key::Insert,
            "space" => Key::Char(' '),
            f if function_key(f).is_some() => {
                Key::F(function_key(f).expect("la guarda comprobó que es una tecla de función"))
            }
            // Ctrl/Alt + tecla: la letra de la tecla (Ctrl+C → 0x03, Alt+B → ESC b).
            _ => {
                let mut chars = key.chars();
                if let (Some(c), None) = (chars.next(), chars.next()) {
                    Key::Char(c)
                } else {
                    delegate_char_input(cx);
                    return;
                }
            }
        };
        let term_mode = self.pane.with_emulator(|e| e.mode());
        // Shift+Enter y compañía: según quién lee la línea (ver `encode_key_for`).
        let input = match (self.pane.prompt_input().is_some(), self.pane.win32_input()) {
            (true, true) => InputSide::ShellWin32,
            (true, false) => InputSide::Shell,
            (false, _) => InputSide::Program,
        };
        let target = KeyTarget {
            app_cursor: term_mode.contains(TermMode::APP_CURSOR),
            kitty: term_mode.intersects(TermMode::KITTY_KEYBOARD_PROTOCOL),
            input,
        };
        if let Some(bytes) = encode_key_for(&k, mods, target) {
            self.pane.with_emulator(|e: &mut Emulator| {
                e.clear_selection();
                if e.display_offset() > 0 {
                    e.scroll(-i32::try_from(e.display_offset()).unwrap_or(i32::MAX));
                }
            });
            let _ = self.pane.write(&bytes);
        }
        cx.stop_propagation();
    }

    /// Texto que llegó por carácter o confirmó un IME: se escribe tal cual (UTF-8).
    fn type_text(&mut self, text: &str, cx: &mut Context<Self>) {
        let text: String = text.chars().filter(|c| !c.is_control()).collect();
        if text.is_empty() || !take_char_input(&text, cx) {
            return;
        }
        if self.search_open() {
            self.search_type(&text, cx);
            return;
        }
        self.pane.with_emulator(|e: &mut Emulator| {
            e.clear_selection();
            if e.display_offset() > 0 {
                e.scroll(-i32::try_from(e.display_offset()).unwrap_or(i32::MAX));
            }
        });
        let _ = self.pane.write(text.as_bytes());
        cx.notify();
    }

    /// Modo de mouse del programa, si los eventos deben ir a él. Shift fuerza el comportamiento de
    /// Kuntur (seleccionar, copiar/pegar, desplazar el historial).
    fn mouse_reporting(&self, shift: bool) -> Option<MouseMode> {
        let mode = self.pane.with_emulator(|e| e.mouse_mode());
        (mode.report != MouseReporting::Off && !shift).then_some(mode)
    }

    fn send_mouse(&self, button: MouseButtonKind, action: MouseAction, cell: (usize, usize), m: Modifiers, sgr: bool) {
        let report = MouseReport {
            button,
            action,
            col: cell.0,
            row: cell.1,
            // Shift no se informa: en Kuntur significa "seleccionar en vez de enviar".
            mods: Mods {
                ctrl: m.control,
                alt: m.alt,
                shift: false,
            },
        };
        if let Some(bytes) = encode_mouse(&report, sgr) {
            let _ = self.pane.write(&bytes);
        }
    }

    fn on_mouse_down(&mut self, ev: &MouseDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        window.focus(&self.focus, cx);
        if self.link_click(ev, window, cx) || self.block_click(ev, window, cx) {
            return;
        }
        let m = self.metrics(window);
        let (col, row, side) = self.cell_at(ev.position, m);

        if let Some(mode) = self.mouse_reporting(ev.modifiers.shift) {
            let button = match ev.button {
                MouseButton::Left => MouseButtonKind::Left,
                MouseButton::Middle => MouseButtonKind::Middle,
                MouseButton::Right => MouseButtonKind::Right,
                MouseButton::Navigate(_) => return,
            };
            self.pane.with_emulator(kuntur_term::Emulator::clear_selection);
            self.mouse_button = Some(button);
            self.mouse_cell = Some((col, row));
            self.send_mouse(button, MouseAction::Press, (col, row), ev.modifiers, mode.sgr);
            cx.notify();
            return;
        }

        match ev.button {
            MouseButton::Left => {
                self.arm_link_click(ev, window);
                let kind = match (ev.click_count, ev.modifiers.alt) {
                    (_, true) => SelectionKind::Block,
                    (2, _) => SelectionKind::Word,
                    (n, _) if n >= 3 => SelectionKind::Line,
                    _ => SelectionKind::Simple,
                };
                let line = self.line_of_row(row);
                self.pane.with_emulator(|e| e.start_selection_at(kind, col, line, side));
                self.selecting = true;
                cx.notify();
            }
            // Clic derecho: copia si hay selección; si no, pega (igual que Windows Terminal).
            MouseButton::Right if !self.copy_selection(cx) => self.paste_clipboard(cx),
            _ => {}
        }
    }

    fn on_mouse_move(&mut self, ev: &MouseMoveEvent, window: &mut Window, cx: &mut Context<Self>) {
        self.update_hover(ev.position, ev.modifiers, window, cx);
        self.update_block_hover(ev.position, window, cx);
        self.track_block_mouse(ev.position, window, cx);
        let m = self.metrics(window);
        let (col, row, side) = self.cell_at(ev.position, m);

        if self.selecting {
            if ev.pressed_button == Some(MouseButton::Left) {
                let line = self.line_of_row(row);
                self.pane.with_emulator(|e| e.update_selection_at(col, line, side));
                cx.notify();
            }
            return;
        }

        // Arrastre (1002) o cualquier movimiento (1003): solo al cambiar de celda.
        let mode = self.pane.with_emulator(|e| e.mouse_mode());
        let send = match mode.report {
            MouseReporting::Motion => true,
            MouseReporting::Drag => self.mouse_button.is_some(),
            MouseReporting::Click | MouseReporting::Off => false,
        };
        if send && self.mouse_cell != Some((col, row)) {
            self.mouse_cell = Some((col, row));
            let button = self.mouse_button.unwrap_or(MouseButtonKind::None);
            self.send_mouse(button, MouseAction::Move, (col, row), ev.modifiers, mode.sgr);
        }
    }

    fn on_mouse_up(&mut self, ev: &MouseUpEvent, window: &mut Window, cx: &mut Context<Self>) {
        // El programa recibió el clic: recibe también el soltar (aunque sea fuera del área).
        if let Some(button) = self.mouse_button.take() {
            let mode = self.pane.with_emulator(|e| e.mouse_mode());
            if mode.report != MouseReporting::Off {
                let m = self.metrics(window);
                let (col, row, _) = self.cell_at(ev.position, m);
                self.send_mouse(button, MouseAction::Release, (col, row), ev.modifiers, mode.sgr);
            }
            self.mouse_cell = None;
            return;
        }
        if ev.button == MouseButton::Left && self.selecting {
            self.selecting = false;
            // Un clic sin arrastre no deja selección vacía.
            if self.pane.with_emulator(|e| e.selection_text().is_none()) {
                self.pane.with_emulator(kuntur_term::Emulator::clear_selection);
            }
            self.fire_link_click(ev.position, cx);
        }
    }

    fn on_wheel(&mut self, ev: &ScrollEvent, window: &mut Window, cx: &mut Context<Self>) {
        let m = self.metrics(window);
        let dy = f32::from(ev.delta.pixel_delta(m.line_h).y);
        let lines = crate::num::round_i32(dy / f32::from(m.line_h));
        if lines == 0 {
            return;
        }
        if let Some(mode) = self.mouse_reporting(ev.modifiers.shift) {
            let (col, row, _) = self.cell_at(ev.position, m);
            let button = if lines > 0 {
                MouseButtonKind::WheelUp
            } else {
                MouseButtonKind::WheelDown
            };
            for _ in 0..lines.unsigned_abs().min(10) {
                self.send_mouse(button, MouseAction::Press, (col, row), ev.modifiers, mode.sgr);
            }
            return;
        }
        self.pane.scroll_lines(lines);
        cx.notify();
    }
}
impl Focusable for TerminalView {
    fn focus_handle(&self, _cx: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl Render for TerminalView {
    /// Se dibuja desde caché (`dock_view::cached_terminal`): todo cambio que afecte lo que se ve
    /// debe llamar a `cx.notify()` en esta vista; si no, la pantalla queda congelada hasta la
    /// próxima salida del programa.
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        // OSC 52: un programa (por ejemplo Claude Code por SSH) pidió copiar texto.
        if let Some(text) = self.pane.take_clipboard_request() {
            cx.write_to_clipboard(ClipboardItem::new_string(text));
        }
        let metrics = self.metrics(window);
        let folding = self.fold_frame(window);
        let screen = self.pane.capture_folding(&self.palette, folding);
        self.view_lines.clone_from(&screen.lines);
        let bg = self.background;
        let cursor_color = to_color(self.palette.cursor);
        // Con dos paneles (principal y acoplada) el cursor dice cuál tiene el teclado.
        let focused = self.focus.is_focused(window);
        let links = self.underlined_links(&screen);
        let (family, font_size) = (self.font_family.clone(), px(self.font_size));
        let (pane, bounds_cell, size_cell) = (
            Arc::clone(&self.pane),
            Rc::clone(&self.bounds),
            Rc::clone(&self.last_size),
        );
        // La sugerencia sabe la fila del emulador; con comandos plegados va en otra de la pantalla.
        let ghost = self.ghost.shown().cloned().and_then(|mut g| {
            g.row = screen.row_of_line(screen.top + i64::try_from(g.row).ok()?)?;
            (focused && screen.cursor == Some((g.col, g.row))).then_some(g)
        });
        let ghost_color = to_color(self.palette.fg).opacity(GHOST_OPACITY);
        let segs = self.block_segments(&screen, cx);
        let block_colors = self.block_colors();
        let fold_hits = Rc::clone(&self.fold_hits);
        let pinned = self.pinned_header(&segs);
        let block_actions = self.render_block_actions(&segs, pinned.as_ref().map(|p| p.seg.start), metrics, window, cx);
        let image_bar = self.render_image_bar(cx);
        let search_bar = self.render_search_bar(cx);
        let link_status = self.render_link_status();
        let scrollbar = self.render_scrollbar(cx);
        self.check_bell(cx);
        let attention = self.render_attention(focused, cx);
        self.ime_cursor = screen.cursor;
        self.ime_metrics = Some(metrics);
        // El cursor viaja a su celda nueva; mientras viaja se pide otro cuadro.
        let cursor_at = if let Some(cell) = screen.cursor {
            let animate = focused && !cx.reduce_motion();
            let (at, moving) = self.cursor_slide.update(cell, std::time::Instant::now(), animate);
            if moving {
                window.request_animation_frame();
            }
            Some(at)
        } else {
            self.cursor_slide.reset();
            None
        };
        let (input_view, input_focus) = (cx.entity(), self.focus.clone());

        div()
            .id("terminal-view")
            .relative()
            .size_full()
            .flex()
            .flex_col()
            .bg(bg)
            // Dentro de la tarjeta redondeada del área central (ver `dock_view`).
            .rounded(px(crate::motion::CARD_RADIUS))
            // Aire alrededor del texto; la grilla se calcula con el tamaño real del lienzo.
            .pl(px(blocks::GUTTER))
            // A la derecha, lugar para la barra de desplazamiento.
            .pr(px(4. + scrollbar::WIDTH))
            .pt(px(8.))
            .pb(px(4.))
            .key_context(KEY_CONTEXT)
            .track_focus(&self.focus)
            .on_key_down(cx.listener(Self::on_key))
            .on_any_mouse_down(cx.listener(Self::on_mouse_down))
            .on_mouse_move(cx.listener(Self::on_mouse_move))
            .on_mouse_up(MouseButton::Left, cx.listener(Self::on_mouse_up))
            .on_mouse_up(MouseButton::Middle, cx.listener(Self::on_mouse_up))
            .on_mouse_up(MouseButton::Right, cx.listener(Self::on_mouse_up))
            // Soltar fuera del área también termina la selección o el arrastre del programa.
            .on_mouse_up_out(MouseButton::Left, cx.listener(Self::on_mouse_up))
            .on_scroll(cx.listener(Self::on_wheel))
            .on_modifiers_changed(cx.listener(Self::on_modifiers))
            // Salir del área (o que la tape un menú) quita la barra de acciones del bloque.
            .on_hover(cx.listener(|this, hovered: &bool, _, cx| {
                if !*hovered {
                    this.leave_block_mouse(cx);
                }
            }))
            // Ajustes v0.2: archivos soltados (una imagen con un agente abierto se le entrega como
            // imagen, no como texto; ver `image_bar.rs`).
            .on_drop(cx.listener(|_, paths: &ExternalPaths, _, cx| {
                cx.emit(PasteEvent::Dropped(paths.paths().to_vec()));
            }))
            .cursor(if self.hover_link.is_some() || self.hover_block.is_some() {
                CursorStyle::PointingHand
            } else {
                CursorStyle::Arrow
            })
            .children(image_bar)
            .child(
                canvas(
                    move |bounds, _window, _cx| {
                        bounds_cell.set(bounds);
                        let size = GridSize::from_pixels(
                            f32::from(bounds.size.width),
                            f32::from(bounds.size.height),
                            f32::from(metrics.cell_w),
                            f32::from(metrics.line_h),
                        );
                        if size != size_cell.get() {
                            size_cell.set(size);
                            let _ = pane.resize(size);
                        }
                    },
                    move |bounds, (), window, cx| {
                        // Texto por carácter / IME: solo la terminal que tiene el teclado lo recibe.
                        window.handle_input(&input_focus, ElementInputHandler::new(bounds, input_view), cx);
                        let style = TextStyleCfg {
                            family: family.clone(),
                            size: font_size,
                            cursor: cursor_color,
                            cursor_at,
                            cursor_shape: screen.cursor_shape,
                            focused,
                            links,
                        };
                        blocks::paint_back(&segs, bounds, metrics, &block_colors, window);
                        paint_screen(&screen, bounds, metrics, &style, window, cx);
                        let label = blocks::LabelStyle {
                            family: family.clone(),
                            size: font_size,
                        };
                        *fold_hits.borrow_mut() = blocks::paint_front(
                            &segs,
                            pinned.as_ref(),
                            bounds,
                            metrics,
                            &block_colors,
                            &label,
                            window,
                            cx,
                        );
                        if let Some(g) = &ghost {
                            let style = ghost::GhostStyle {
                                family,
                                size: font_size,
                                color: ghost_color,
                            };
                            ghost::paint(g, screen.cols, bounds, metrics, &style, window, cx);
                        }
                    },
                )
                .w_full()
                .flex_1()
                .min_h_0(),
            )
            .children(attention)
            .children(scrollbar)
            .children(search_bar)
            .children(link_status)
            .children(block_actions)
    }
}

/// Entrada de texto del sistema (ver [`TerminalKeyboard`]). La terminal no tiene un documento que
/// editar: solo se escribe lo confirmado y se informa dónde está el cursor para la ventana del IME.
impl EntityInputHandler for TerminalView {
    fn text_for_range(
        &mut self,
        _range: std::ops::Range<usize>,
        _adjusted: &mut Option<std::ops::Range<usize>>,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<String> {
        None
    }

    fn selected_text_range(
        &mut self,
        _ignore_disabled_input: bool,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<UTF16Selection> {
        let end = self.marked.as_deref().map_or(0, |m| m.encode_utf16().count());
        Some(UTF16Selection {
            range: end..end,
            reversed: false,
        })
    }

    fn marked_text_range(&self, _window: &mut Window, _cx: &mut Context<Self>) -> Option<std::ops::Range<usize>> {
        self.marked.as_deref().map(|m| 0..m.encode_utf16().count())
    }

    fn unmark_text(&mut self, _window: &mut Window, _cx: &mut Context<Self>) {
        self.marked = None;
    }

    fn replace_text_in_range(
        &mut self,
        _range: Option<std::ops::Range<usize>>,
        text: &str,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.marked = None;
        self.type_text(text, cx);
    }

    fn replace_and_mark_text_in_range(
        &mut self,
        _range: Option<std::ops::Range<usize>>,
        new_text: &str,
        _new_selected_range: Option<std::ops::Range<usize>>,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) {
        self.marked = (!new_text.is_empty()).then(|| new_text.to_string());
    }

    fn bounds_for_range(
        &mut self,
        _range_utf16: std::ops::Range<usize>,
        element_bounds: Bounds<Pixels>,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<Bounds<Pixels>> {
        let (col, row) = self.ime_cursor?;
        let m = self.ime_metrics?;
        let origin = point(
            element_bounds.origin.x + m.cell_w * col as f32,
            element_bounds.origin.y + m.line_h * row as f32,
        );
        Some(Bounds::new(origin, size(m.cell_w, m.line_h)))
    }

    fn character_index_for_point(
        &mut self,
        _point: Point<Pixels>,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<usize> {
        None
    }
}

struct TextStyleCfg {
    family: SharedString,
    size: Pixels,
    cursor: Hsla,
    /// Dónde dibujar el cursor (en celdas; fraccionario mientras se desliza).
    cursor_at: Option<(f32, f32)>,
    cursor_shape: CursorKind,
    /// Sin el teclado, el cursor se dibuja hueco.
    focused: bool,
    /// Enlaces subrayados (fila, columna inicial, columna final exclusiva).
    links: Vec<(usize, usize, usize)>,
}

fn paint_screen(
    screen: &Screen,
    bounds: Bounds<Pixels>,
    m: Metrics,
    style: &TextStyleCfg,
    window: &mut Window,
    cx: &mut App,
) {
    let font_size = style.size;
    let cursor = style.cursor;
    // Las cuatro variantes de la fuente, una vez por cuadro (no una por celda).
    let fonts = {
        let base = terminal_font(style.family.clone());
        let mut bold = base.clone();
        bold.weight = FontWeight::BOLD;
        let mut italic = base.clone();
        italic.style = FontStyle::Italic;
        let mut bold_italic = bold.clone();
        bold_italic.style = FontStyle::Italic;
        [base, bold, italic, bold_italic]
    };
    // Contraste mínimo: casi todas las celdas repiten el mismo par (texto, fondo), así que se
    // recuerda el último resultado en vez de recalcular la luminancia (6 `powf`) en cada celda.
    let mut last_contrast: Option<((Rgb8, Rgb8), Hsla)> = None;
    let mut text_color = |fg: Rgb8, bg: Rgb8| match last_contrast {
        Some((pair, color)) if pair == (fg, bg) => color,
        _ => {
            let color = to_color(fg.with_min_contrast(bg, MIN_CONTRAST));
            last_contrast = Some(((fg, bg), color));
            color
        }
    };
    for row in 0..screen.rows {
        let y = bounds.origin.y + m.line_h * row as f32;
        // 1) Fondos: un rectángulo por cada tramo del mismo color.
        let mut col = 0;
        while col < screen.cols {
            let bg = screen.cell(col, row).bg;
            let start = col;
            while col < screen.cols && screen.cell(col, row).bg == bg {
                col += 1;
            }
            if bg != screen.default_bg {
                let origin = point(bounds.origin.x + m.cell_w * start as f32, y);
                window.paint_quad(fill(
                    Bounds::new(origin, size(m.cell_w * (col - start) as f32, m.line_h)),
                    to_color(bg),
                ));
            }
        }
        // 2) Texto: una línea por fila con un "run" por tramo de mismo estilo; ancho fijo por celda.
        let mut text = String::with_capacity(screen.cols);
        let mut runs: Vec<TextRun> = Vec::new();
        // Variante de fuente del último tramo (índice en `fonts`).
        let mut run_font = 0;
        for c in 0..screen.cols {
            let cell = screen.cell(c, row);
            let ch = if cell.ch == '\0' { ' ' } else { cell.ch };
            let before = text.len();
            text.push(ch);
            let len = text.len() - before;
            let fi = usize::from(cell.bold) | (usize::from(cell.italic) << 1);
            let color = text_color(cell.fg, cell.bg);
            let underline = cell.underline.then(|| UnderlineStyle {
                thickness: px(1.0),
                color: Some(color),
                wavy: false,
            });
            match runs.last_mut() {
                Some(r) if run_font == fi && r.color == color && r.underline == underline => r.len += len,
                _ => {
                    run_font = fi;
                    runs.push(TextRun {
                        len,
                        font: fonts[fi].clone(),
                        color,
                        background_color: None,
                        underline,
                        strikethrough: None,
                    });
                }
            }
        }
        if text.trim_end().is_empty() {
            continue;
        }
        let line = window
            .text_system()
            .shape_line(text.into(), font_size, &runs, Some(m.cell_w));
        let _ = line.paint(point(bounds.origin.x, y), m.line_h, TextAlign::Left, None, window, cx);
    }
    // Enlaces (F8): subrayado del color del cursor.
    for &(row, start, end) in &style.links {
        let origin = point(
            bounds.origin.x + m.cell_w * start as f32,
            bounds.origin.y + m.line_h * (row + 1) as f32 - px(2.),
        );
        window.paint_quad(fill(
            Bounds::new(origin, size(m.cell_w * (end - start) as f32, px(1.))),
            cursor,
        ));
    }
    // 3) Cursor con la forma que pidió el programa; hueco si el panel no tiene el teclado.
    if let Some((c, r)) = style.cursor_at {
        let origin = point(bounds.origin.x + m.cell_w * c, bounds.origin.y + m.line_h * r);
        let cell = Bounds::new(origin, size(m.cell_w, m.line_h));
        let quad = match (style.focused, style.cursor_shape) {
            (false, _) => outline(cell, cursor.opacity(0.7), BorderStyle::default()),
            (true, CursorKind::Block) => fill(cell, cursor.opacity(0.55)),
            (true, CursorKind::Beam) => fill(Bounds::new(origin, size(px(2.), m.line_h)), cursor),
            (true, CursorKind::Underline) => fill(
                Bounds::new(point(origin.x, origin.y + m.line_h - px(2.)), size(m.cell_w, px(2.))),
                cursor,
            ),
        };
        window.paint_quad(quad);
    }
}

#[cfg(test)]
mod tests {
    // Sin `use super::*`: gpui-kit exporta su propio `test`.
    use super::{KEY_CONTEXT, key_bindings};
    use gpui_kit::{KeyBinding, KeyContext, Keymap, Keystroke, actions};

    actions!(prueba, [PasarFoco]);

    /// Regresión: el `Root` de gpui-kit liga Tab/Shift+Tab a pasar el foco (contexto "Root"). Dentro
    /// de la terminal no debe ganar ningún atajo, así la tecla llega a `on_key_down` y al shell;
    /// fuera de ella (paneles, formularios) el de `Root` sigue igual.
    #[test]
    fn tab_llega_a_la_terminal_y_no_al_cambio_de_foco() {
        let mut keymap = Keymap::default();
        keymap.add_bindings([
            KeyBinding::new("tab", PasarFoco, Some("Root")),
            KeyBinding::new("shift-tab", PasarFoco, Some("Root")),
        ]);
        keymap.add_bindings(key_bindings());
        let root = KeyContext::parse("Root").unwrap();
        let terminal = KeyContext::parse(KEY_CONTEXT).unwrap();
        for key in ["tab", "shift-tab"] {
            let input = [Keystroke::parse(key).unwrap()];
            let (en_terminal, _) = keymap.bindings_for_input(&input, &[root.clone(), terminal.clone()]);
            assert!(en_terminal.is_empty(), "{key} no debe tener atajo en la terminal");
            let (fuera, _) = keymap.bindings_for_input(&input, std::slice::from_ref(&root));
            assert_eq!(fuera.len(), 1, "{key} sigue pasando el foco fuera de la terminal");
        }
    }
}

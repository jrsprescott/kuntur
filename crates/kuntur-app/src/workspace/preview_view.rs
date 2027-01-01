//! Vista previa (F8, especificación §9 y §14): divide la zona central —terminal a la izquierda,
//! vista previa a la derecha— con pestañas para varios archivos. Formatos: Markdown, imágenes,
//! texto/código con números de línea, diff a colores, y PDF/HTML (y Office convertido a PDF con
//! `LibreOffice`) en un `WebView2` (`wry`) que se crea al abrir una pestaña web y se destruye al cerrar
//! la última. Los archivos abiertos se recargan solos (`notify`). Con Ctrl+clic, las páginas de esta
//! PC (`localhost:3000`…) también se abren aquí, con atrás, adelante, recargar y su dirección.
//!
//! La lógica (tipo de archivo, lectura, diff, vigilancia) vive en `kuntur-preview`, con pruebas.
#![expect(clippy::unreadable_literal, reason = "colores 0xRRGGBB")]

use std::cell::RefCell;
use std::path::Path;
use std::rc::Rc;
use std::sync::Arc;

use gpui_kit::component::text::TextView;
use kuntur_preview::{
    Content, DiffLine, DiffLineKind, DiffStats, FileKind, FileWatcher, Span, TokenKind, diff_texts, git_diff,
    parse_unified, same_file,
};
use kuntur_term::Link;

use super::*;
use crate::terminal_view::LinkEvent;

mod checks;
mod editor;
mod md_image;
mod reading;
mod remote;
mod secret_mask;
mod table_view;
mod versions;
pub(super) use editor::sql_highlighter;
pub(super) use table_view::one_line;
pub(super) use versions::prune_history;

const TAB_BAR: f32 = 32.0;
const TOOLBAR: f32 = 30.0;
/// Ancho de la vista previa como fracción del área central.
const DEFAULT_RATIO: f32 = 0.45;
const MIN_RATIO: f32 = 0.2;
const MAX_RATIO: f32 = 0.8;
/// Espera para juntar la ráfaga de avisos de un guardado (temporal + renombrar).
const RELOAD_DELAY: Duration = Duration::from_millis(150);
/// Imágenes más grandes no se cargan en memoria (se ofrece abrirlas con su programa).
const MAX_IMAGE_BYTES: u64 = 40 * 1024 * 1024;
const MENU_WIDTH: f32 = 230.0;

/// Proporción del ancho de la vista previa según la posición del mouse al arrastrar el separador
/// (la vista previa está a la derecha). Valores rotos → la de siempre.
pub(super) fn ratio_for_pointer(origin_x: f32, width: f32, pointer_x: f32) -> f32 {
    if !(width.is_finite() && width > 1.0 && pointer_x.is_finite()) {
        return DEFAULT_RATIO;
    }
    ((origin_x + width - pointer_x) / width).clamp(MIN_RATIO, MAX_RATIO)
}

/// Valor que viaja mientras se arrastra el separador de la vista previa.
#[derive(Clone, Copy, Debug)]
pub(super) struct PreviewDrag;

impl Render for PreviewDrag {
    fn render(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        Empty
    }
}

/// Menú contextual de un enlace (clic derecho en la terminal).
pub(super) struct LinkMenu {
    link: Link,
    /// Posición del clic en la ventana.
    pos: Point<Pixels>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum MenuAction {
    Preview,
    OpenWithSystem,
    Reveal,
    Copy,
    OpenUrl,
}

/// Botones de navegación de una página web.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum PageStep {
    Back,
    Forward,
    Reload,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum DiffSource {
    /// `git diff` del archivo contra HEAD.
    Git,
    /// Contra la versión que se vio antes de la última recarga.
    Previous,
    /// Todo el worktree contra su rama base (Fase 2, mejora 10).
    Branch,
}

struct DiffView {
    source: Option<DiffSource>,
    lines: Rc<[DiffLine]>,
    stats: DiffStats,
}

/// Líneas de un texto listas para la lista virtual (tabuladores como 4 espacios), con sus colores
/// de sintaxis por línea (vacíos si el lenguaje no se reconoce).
#[derive(Clone)]
pub(super) struct TextLines {
    lines: Rc<[SharedString]>,
    spans: Rc<[Vec<Span>]>,
    /// Las mismas líneas con los secretos tapados (`None`: no hay secretos). Ver `secret_mask.rs`.
    masked: Option<Rc<[SharedString]>>,
}

impl TextLines {
    fn empty() -> Self {
        Self {
            lines: Rc::from([]),
            spans: Rc::from([]),
            masked: None,
        }
    }

    pub(super) fn new(lines: Vec<String>, spans: Vec<Vec<Span>>, masked: Option<Vec<String>>) -> Self {
        Self {
            lines: lines.into_iter().map(SharedString::from).collect(),
            spans: Rc::from(spans),
            masked: masked.map(|m| m.into_iter().map(SharedString::from).collect()),
        }
    }

    /// Las líneas a dibujar: con los secretos tapados salvo que `reveal`.
    pub(super) fn visible(&self, reveal: bool) -> Self {
        let mut out = self.clone();
        if let Some(m) = out.masked.take().filter(|_| !reveal) {
            out.lines = m;
        }
        out
    }
}

/// Lo que se leyó en segundo plano (también lo usa el vistazo rápido, `quicklook_view.rs`).
pub(super) struct LoadResult {
    pub(super) kind: FileKind,
    pub(super) content: Content,
    /// Líneas del texto (si es textual) y sus colores de sintaxis según la extensión.
    pub(super) lines: Vec<String>,
    pub(super) spans: Vec<Vec<Span>>,
    /// `lines` con los secretos tapados (`None` si no hay).
    pub(super) masked: Option<Vec<String>>,
    pub(super) image: Option<(ImageFormat, Vec<u8>)>,
    /// Archivo a mostrar en el visor web (el mismo PDF/HTML o el PDF convertido desde Office).
    pub(super) web_file: Option<PathBuf>,
}

enum TabState {
    Loading,
    Error(String),
    Ready {
        content: Content,
        /// Líneas del texto, listas para la lista virtual.
        lines: TextLines,
        image: Option<Arc<Image>>,
    },
}

/// Qué muestra una pestaña.
enum TabSource {
    File(PathBuf),
    /// Página web de esta PC (`localhost:3000`…); `url` sigue la navegación dentro de la página.
    Page {
        url: String,
        title: Option<String>,
    },
    /// Cambios de un worktree contra su rama base (Fase 2, mejora 10).
    Changes(crate::worktree_flow::WtInfo),
    /// Lo que cambió un paso de un agente (0.10.0).
    Step(Arc<crate::agent_steps::Step>),
}

struct PreviewTab {
    source: TabSource,
    kind: FileKind,
    state: TabState,
    /// Identificador único (ids de elementos y descartar cargas viejas).
    id: u64,
    /// Cuántas veces se recargó (el Markdown se vuelve a parsear con un id nuevo).
    version: u64,
    /// Línea pedida por el enlace (`archivo:12`).
    line: Option<u32>,
    diff_mode: bool,
    diff: Option<DiffView>,
    /// Texto que se vio antes de la última recarga (diff "contra la versión anterior").
    previous: Option<String>,
    web_file: Option<PathBuf>,
    /// PDF temporal convertido con `LibreOffice` (se borra al cerrar la pestaña).
    temp_pdf: Option<PathBuf>,
    /// Abierta con un clic en el panel de Archivos: el siguiente clic la reemplaza (como la
    /// pestaña de vista previa de VS Code). Editar, ver cambios o un doble clic la fijan.
    transient: bool,
    /// Editor abierto (ver `editor.rs`).
    editor: Option<editor::TabEditor>,
    /// «Mostrar valores»: los secretos se ven sin tapar (`secret_mask.rs`).
    reveal_secrets: bool,
    /// Archivo de secretos que git no ignora (o ya subido): la franja de aviso.
    hygiene: Option<crate::git_status::SecretHygiene>,
    /// «Historial…» abierto (`versions.rs`).
    history: Option<versions::HistoryView>,
    /// «Comparar» abierto en un conflicto (`versions.rs`).
    merge: Option<versions::MergeView>,
    /// Cuándo avisó el gancho que un agente escribió el archivo.
    agent_at: Option<std::time::Instant>,
    /// Líneas que acaban de cambiar en el disco, resaltadas unos segundos.
    flash: Option<versions::Flash>,
    /// Markdown con formato (`reading.rs`).
    md: Option<reading::MdView>,
    /// Desplazamiento de la lista de líneas (posición recordada, formato ↔ código).
    src_scroll: UniformListScrollHandle,
    /// Línea recordada (desde 0) a la que ir cuando termine de leerse.
    scroll_to: Option<u32>,
    /// Vista de tabla (CSV / `.env`, `table_view.rs`).
    table: Option<table_view::TableView>,
}

impl PreviewTab {
    /// Archivo de la pestaña (`None` en una página web).
    fn file(&self) -> Option<&Path> {
        match &self.source {
            TabSource::File(path) => Some(path),
            TabSource::Page { .. } | TabSource::Changes(_) | TabSource::Step(_) => None,
        }
    }

    /// Carpeta o archivo al que pertenece el diff (para mandar sus comentarios al agente de ahí).
    fn diff_place(&self) -> Option<PathBuf> {
        match &self.source {
            TabSource::File(path) => Some(path.clone()),
            TabSource::Changes(wt) => Some(wt.path.clone()),
            TabSource::Step(step) => Some(step.root.clone()),
            TabSource::Page { .. } => None,
        }
    }

    /// Dirección que muestra el visor web: la página, o el PDF/HTML del archivo.
    fn web_url(&self) -> Option<String> {
        match &self.source {
            TabSource::Page { url, .. } => Some(url.clone()),
            TabSource::File(_) => self.web_file.as_deref().map(kuntur_preview::file_url),
            TabSource::Changes(_) | TabSource::Step(_) => None,
        }
    }

    fn uses_web(&self) -> bool {
        matches!(self.source, TabSource::Page { .. }) || self.web_file.is_some()
    }

    /// Nombre corto de la pestaña.
    fn label(&self) -> String {
        match &self.source {
            TabSource::File(path) => path.file_name().map_or_default(|n| n.to_string_lossy().into_owned()),
            TabSource::Page { url, title } => title
                .clone()
                .filter(|t| !t.trim().is_empty())
                .unwrap_or_else(|| kuntur_preview::page_label(url)),
            TabSource::Step(step) => step.title.clone(),
            TabSource::Changes(wt) => format!(
                "{} {}",
                crate::i18n::t(crate::i18n::T::WtChangesTab),
                wt.base.as_deref().unwrap_or("?")
            ),
        }
    }

    /// Texto completo del tooltip de la pestaña.
    fn full_label(&self) -> String {
        match &self.source {
            TabSource::File(path) => path.display().to_string(),
            TabSource::Page { url, .. } => url.clone(),
            TabSource::Changes(wt) => format!("{} · {}", wt.path.display(), wt.branch),
            TabSource::Step(step) => format!("{} · {}", step.root.display(), step.title),
        }
    }
}

/// Lo que avisa el `WebView2` (desde sus propios callbacks) a la vista.
enum WebEvent {
    /// Terminó de cargar una dirección (también al navegar dentro de la página).
    Loaded(String),
    Title(String),
}

/// El `WebView2` de la ventana (uno solo, compartido por las pestañas web).
struct WebHost {
    view: wry::WebView,
    _context: wry::WebContext,
    url: String,
    visible: bool,
    bounds: Bounds<Pixels>,
    /// Pasa los [`WebEvent`] a la vista mientras viva el visor.
    _events: Task<()>,
}

#[derive(Default)]
pub(super) struct PreviewState {
    tabs: Vec<PreviewTab>,
    active: usize,
    ratio: Option<f32>,
    link_menu: Option<LinkMenu>,
    watcher: Option<FileWatcher>,
    _watch_task: Option<Task<()>>,
    web: Rc<RefCell<Option<WebHost>>>,
    /// El `WebView2` se está creando (ver [`Workspace::create_web`]): no pedir otro.
    web_creating: bool,
    next_id: u64,
    /// `LibreOffice`: `None` = aún no se buscó.
    libreoffice: std::cell::OnceCell<Option<PathBuf>>,
    /// Prueba de humo: las pestañas nuevas abren en modo diff.
    smoke_diff: bool,
    /// Pregunta abierta por cambios sin guardar (ver `editor.rs`).
    pending: Option<editor::Pending>,
    /// Respaldos a recuperar, por id de pestaña, hasta que se abra su editor.
    restore: HashMap<u64, kuntur_preview::backup::Backup>,
    /// Línea donde se dejó cada archivo (`reading.rs`; se lee la primera vez que hace falta).
    positions: Option<kuntur_preview::positions::Positions>,
    /// Copias locales de archivos remotos (SFTP, `remote.rs`): copia → archivo del servidor.
    remote: HashMap<PathBuf, remote::RemoteFile>,
}

impl PreviewState {
    fn active_tab(&self) -> Option<&PreviewTab> {
        self.tabs.get(self.active)
    }

    fn ratio(&self) -> f32 {
        self.ratio.unwrap_or(DEFAULT_RATIO)
    }

    /// Ancho guardado en la configuración (fuera de los límites o roto → el de siempre).
    pub(super) fn restore_ratio(&mut self, saved: Option<f32>) {
        self.ratio = saved.filter(|r| r.is_finite()).map(|r| r.clamp(MIN_RATIO, MAX_RATIO));
    }

    /// Ancho para guardar en la configuración (`None` si nunca se movió el separador).
    pub(super) fn ratio_to_save(&self) -> Option<f32> {
        self.ratio
    }

    /// Devuelve el teclado a la ventana GPUI si lo tenía el `WebView2`.
    fn focus_parent(&self) {
        if let Some(h) = self.web.borrow().as_ref() {
            let _ = h.view.focus_parent();
        }
    }
}

fn image_format(path: &Path) -> Option<ImageFormat> {
    let ext = path.extension()?.to_string_lossy().to_lowercase();
    Some(match ext.as_str() {
        "png" => ImageFormat::Png,
        "jpg" | "jpeg" => ImageFormat::Jpeg,
        "gif" => ImageFormat::Gif,
        "webp" => ImageFormat::Webp,
        "bmp" => ImageFormat::Bmp,
        "ico" => ImageFormat::Ico,
        "svg" => ImageFormat::Svg,
        _ => return None,
    })
}

/// Lee el archivo (en segundo plano). Office → PDF solo si `LibreOffice` está instalado.
pub(super) fn load_file(path: &Path, libreoffice: Option<&Path>, temp_dir: &Path) -> Result<LoadResult, String> {
    let (kind, content) = kuntur_preview::load(path).map_err(|e| e.to_string())?;
    let mut image = None;
    let mut web_file = None;
    match kind {
        FileKind::Image | FileKind::Svg => {
            let size = std::fs::metadata(path).map_err(|e| e.to_string())?.len();
            if size > MAX_IMAGE_BYTES {
                return Err(format!("Imagen demasiado grande ({} MB)", size / (1024 * 1024)));
            }
            let format = image_format(path).ok_or("Formato de imagen no reconocido")?;
            image = Some((format, std::fs::read(path).map_err(|e| e.to_string())?));
        }
        FileKind::Pdf | FileKind::Html => web_file = Some(path.to_path_buf()),
        FileKind::Office => {
            if let Some(soffice) = libreoffice {
                web_file = kuntur_preview::convert_to_pdf(soffice, path, temp_dir).ok();
            }
        }
        _ => {}
    }
    let lines: Vec<String> = content
        .text()
        .map_or_default(|t| t.lines().map(|l| l.replace('\t', "    ")).collect());
    let first_line = lines.first().map_or("", String::as_str);
    let spans = match kuntur_preview::Lang::for_path(path, first_line) {
        Some(lang) if !lines.is_empty() => lang.highlight_lines(&lines),
        _ => Vec::new(),
    };
    let masked = secret_mask::masked_lines(path, &lines);
    Ok(LoadResult {
        kind,
        content,
        lines,
        spans,
        masked,
        image,
        web_file,
    })
}

/// Carpeta de datos del `WebView2` (si no, crea `kuntur.exe.WebView2` junto al ejecutable).
fn webview_data_dir() -> PathBuf {
    kuntur_config::dirs::local_dir().join("WebView2")
}

/// La ventana de Kuntur como padre del `WebView2`, guardada como identificador crudo para crear el
/// visor fuera de una actualización de GPUI (ver [`Workspace::create_web`]).
struct ParentWindow(wry::raw_window_handle::RawWindowHandle);

impl wry::raw_window_handle::HasWindowHandle for ParentWindow {
    fn window_handle(&self) -> Result<wry::raw_window_handle::WindowHandle<'_>, wry::raw_window_handle::HandleError> {
        // SAFETY: el identificador se leyó de la ventana de GPUI en la misma pasada del hilo
        // principal en que se usa (sin `await` de por medio), así que la ventana sigue abierta.
        Ok(unsafe { wry::raw_window_handle::WindowHandle::borrow_raw(self.0) })
    }
}

/// Crea el `WebView2` (oculto) como hija de `parent`. Bloquea y bombea los mensajes de Windows
/// mientras `WebView2` arranca: **nunca** llamarla dentro de una actualización de GPUI.
fn build_web_view(
    parent: &ParentWindow,
    url: &str,
    events: &smol::channel::Sender<WebEvent>,
) -> (wry::Result<wry::WebView>, wry::WebContext) {
    let tx = events.clone();
    let title_tx = events.clone();
    let mut context = wry::WebContext::new(Some(webview_data_dir()));
    let built = wry::WebViewBuilder::new_with_web_context(&mut context)
        .with_url(url)
        .with_visible(false)
        .with_focused(false)
        .with_on_page_load_handler(move |event, url| {
            if matches!(event, wry::PageLoadEvent::Finished) {
                let _ = tx.try_send(WebEvent::Loaded(url));
            }
        })
        .with_document_title_changed_handler(move |title| {
            let _ = title_tx.try_send(WebEvent::Title(title));
        })
        .build_as_child(parent);
    (built, context)
}

fn web_rect(b: Bounds<Pixels>) -> wry::Rect {
    use wry::dpi::{LogicalPosition, LogicalSize};
    wry::Rect {
        position: LogicalPosition::new(f64::from(f32::from(b.origin.x)), f64::from(f32::from(b.origin.y))).into(),
        size: LogicalSize::new(
            f64::from(f32::from(b.size.width).max(1.0)),
            f64::from(f32::from(b.size.height).max(1.0)),
        )
        .into(),
    }
}

impl Workspace {
    // ── Enlaces de la terminal ──────────────────────────────────────────────

    /// Escucha los enlaces de una terminal (principal o acoplada). La suscripción vive lo que la
    /// terminal.
    pub(super) fn watch_links(view: &Entity<TerminalView>, window: &mut Window, cx: &mut Context<Self>) {
        cx.subscribe_in(view, window, |this, _, ev: &LinkEvent, window, cx| {
            this.on_link(ev.clone(), window, cx);
        })
        .detach();
    }

    fn on_link(&mut self, ev: LinkEvent, window: &mut Window, cx: &mut Context<Self>) {
        match ev {
            LinkEvent::Open(link) => self.open_link(link, window, cx),
            // El archivo solo se muestra elegido en su carpeta: abrirlo podría ejecutarlo (`.exe`, `.bat`).
            LinkEvent::OpenOutside(link) => match link {
                Link::File { path, .. } if !path.is_dir() => cx.reveal_path(&path),
                other => self.open_link(other, window, cx),
            },
            LinkEvent::Preview(link) => match link {
                Link::Url(url) => self.open_page(url, window, cx),
                file @ Link::File { .. } => self.open_link(file, window, cx),
            },
            LinkEvent::Menu(link, pos) => {
                self.preview.link_menu = Some(LinkMenu { link, pos });
                self.menu_nav = crate::menu_nav::MenuNav::default();
                cx.notify();
            }
        }
    }

    /// Ctrl+clic: URL → navegador (también `localhost`; el clic normal la abre en la vista previa);
    /// carpeta → Explorador; archivo → vista previa.
    fn open_link(&mut self, link: Link, window: &mut Window, cx: &mut Context<Self>) {
        match link {
            Link::Url(url) => cx.open_url(&url),
            Link::File { path, .. } if path.is_dir() => cx.open_with_system(&path),
            Link::File { path, line, .. } => self.open_preview(path, line, window, cx),
        }
    }

    fn run_menu_action(&mut self, action: MenuAction, window: &mut Window, cx: &mut Context<Self>) {
        let Some(menu) = self.preview.link_menu.take() else {
            return;
        };
        match (action, menu.link) {
            (MenuAction::Copy, link) => cx.write_to_clipboard(ClipboardItem::new_string(link.display())),
            (MenuAction::OpenUrl, Link::Url(url)) => cx.open_url(&url),
            (MenuAction::Preview, Link::Url(url)) => self.open_page(url, window, cx),
            (MenuAction::Preview, Link::File { path, line, .. }) => self.open_preview(path, line, window, cx),
            (MenuAction::OpenWithSystem, Link::File { path, .. }) => cx.open_with_system(&path),
            (MenuAction::Reveal, Link::File { path, .. }) => cx.reveal_path(&path),
            _ => {}
        }
        self.focus_active(window, cx);
        cx.notify();
    }

    // ── Pestañas ────────────────────────────────────────────────────────────

    /// Abre el archivo en la vista previa (o activa su pestaña si ya estaba abierta).
    pub(super) fn open_preview(
        &mut self,
        path: PathBuf,
        line: Option<u32>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(i) = self
            .preview
            .tabs
            .iter()
            .position(|t| t.file().is_some_and(|p| same_file(p, &path)))
        {
            self.preview.active = i;
            self.preview.tabs[i].line = line.or(self.preview.tabs[i].line);
            if line.is_some() {
                self.scroll_to_start(i, cx);
            }
            self.sync_web(window, cx);
            cx.notify();
            return;
        }
        self.preview.next_id += 1;
        let id = self.preview.next_id;
        let remembered = if line.is_none() {
            self.remembered_line(&path)
        } else {
            None
        };
        self.ensure_watcher(window, cx);
        if let Some(w) = self.preview.watcher.as_mut() {
            let _ = w.watch(&path);
        }
        self.preview.tabs.push(PreviewTab {
            kind: kuntur_preview::kind_for(&path, b""),
            source: TabSource::File(path),
            state: TabState::Loading,
            id,
            version: 0,
            line,
            diff_mode: self.preview.smoke_diff,
            diff: None,
            previous: None,
            web_file: None,
            temp_pdf: None,
            transient: false,
            editor: None,
            reveal_secrets: false,
            hygiene: None,
            history: None,
            merge: None,
            agent_at: None,
            flash: None,
            md: None,
            src_scroll: UniformListScrollHandle::new(),
            scroll_to: remembered,
            table: None,
        });
        self.preview.active = self.preview.tabs.len() - 1;
        self.start_load(id, window, cx);
        cx.notify();
    }

    /// Clic en un archivo del panel de Archivos: lo muestra en la vista previa, nunca con otro
    /// programa. El clic simple reusa la pestaña provisional (sin fijar y sin editor); el doble
    /// clic la fija.
    pub(super) fn open_from_files(&mut self, path: PathBuf, pin: bool, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(i) = self
            .preview
            .tabs
            .iter()
            .position(|t| t.file().is_some_and(|p| same_file(p, &path)))
        {
            if pin {
                self.preview.tabs[i].transient = false;
            }
            self.activate_tab(i, window, cx);
            return;
        }
        let reuse = self
            .preview
            .tabs
            .iter()
            .position(|t| t.transient && t.editor.is_none() && t.file().is_some());
        if let Some(i) = reuse {
            let old = self.preview.tabs.remove(i);
            self.forget_notes(old.id);
            if let (Some(w), Some(p)) = (self.preview.watcher.as_mut(), old.file()) {
                w.unwatch(p);
            }
            if let Some(p) = old.file() {
                self.forget_remote(p);
            }
            if let Some(pdf) = &old.temp_pdf {
                let _ = std::fs::remove_file(pdf);
            }
        }
        self.open_preview(path, None, window, cx);
        if let Some(mut tab) = self.preview.tabs.pop() {
            tab.transient = !pin;
            let at = reuse.unwrap_or(self.preview.tabs.len()).min(self.preview.tabs.len());
            self.preview.tabs.insert(at, tab);
            self.preview.active = at;
        }
        self.sync_web(window, cx);
        cx.notify();
    }

    // ── Servidor web de prueba ──────────────────────────────────────────────

    /// Sirve la carpeta de la sesión activa (como Live Server) y la abre en la vista previa. Si ya
    /// se servía, reusa ese servidor.
    pub(super) fn serve_folder(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        use super::toast_view::Toast;
        use crate::i18n::{T, t};

        let Some(dir) = self.active_cwd(cx) else {
            self.show_toast(Toast::confirm(t(T::WebServerNoFolder)), cx);
            return;
        };
        let existing = self.web_servers.iter().position(|s| s.serves(&dir));
        let url = match existing {
            Some(i) => self.web_servers[i].url(),
            None => match kuntur_serve::WebServer::start(&dir) {
                Ok(server) => {
                    let url = server.url();
                    self.web_servers.push(server);
                    url
                }
                Err(e) => {
                    let mut toast = Toast::confirm(t(T::WebServerFailed));
                    toast.body = Some(e.to_string());
                    self.show_toast(toast, cx);
                    return;
                }
            },
        };
        let mut toast = Toast::confirm(t(T::WebServerOn));
        toast.body = Some(format!("{url}\n{}", dir.display()));
        toast.mono = true;
        self.show_toast(toast, cx);
        self.open_page(url, window, cx);
    }

    /// Detiene todos los servidores web de prueba (sus pestañas quedan con el error del visor).
    pub(super) fn stop_web_servers(&mut self, cx: &mut Context<Self>) {
        use super::toast_view::Toast;
        use crate::i18n::{T, t};

        let text = if self.web_servers.is_empty() {
            T::WebServerNone
        } else {
            T::WebServerStopped
        };
        self.web_servers.clear();
        self.show_toast(Toast::confirm(t(text)), cx);
    }

    /// Abre una página web (de esta PC) en una pestaña, o activa la que ya la muestra.
    pub(super) fn open_page(&mut self, url: String, window: &mut Window, cx: &mut Context<Self>) {
        let existing = self
            .preview
            .tabs
            .iter()
            .position(|t| matches!(&t.source, TabSource::Page { url: u, .. } if *u == url));
        if let Some(i) = existing {
            self.activate_tab(i, window, cx);
            return;
        }
        self.preview.next_id += 1;
        let id = self.preview.next_id;
        self.preview.tabs.push(PreviewTab {
            source: TabSource::Page { url, title: None },
            kind: FileKind::Html,
            state: TabState::Ready {
                content: Content::Web,
                lines: TextLines::empty(),
                image: None,
            },
            id,
            version: 0,
            line: None,
            diff_mode: false,
            diff: None,
            previous: None,
            web_file: None,
            temp_pdf: None,
            transient: false,
            editor: None,
            reveal_secrets: false,
            hygiene: None,
            history: None,
            merge: None,
            agent_at: None,
            flash: None,
            md: None,
            src_scroll: UniformListScrollHandle::new(),
            scroll_to: None,
            table: None,
        });
        self.preview.active = self.preview.tabs.len() - 1;
        self.sync_web(window, cx);
        cx.notify();
    }

    fn tab_index(&self, id: u64) -> Option<usize> {
        self.preview.tabs.iter().position(|t| t.id == id)
    }

    /// Lee (o vuelve a leer) el archivo de la pestaña en segundo plano.
    fn start_load(&mut self, id: u64, window: &mut Window, cx: &mut Context<Self>) {
        let Some(i) = self.tab_index(id) else {
            return;
        };
        let Some(path) = self.preview.tabs[i].file().map(Path::to_path_buf) else {
            return;
        };
        let libreoffice = match kuntur_preview::kind_for(&path, b"") {
            FileKind::Office => self
                .preview
                .libreoffice
                .get_or_init(kuntur_preview::find_libreoffice)
                .clone(),
            _ => None,
        };
        let temp_dir = std::env::temp_dir().join("kuntur-preview").join(id.to_string());
        cx.spawn_in(window, async move |this, cx| {
            let result = cx
                .background_executor()
                .spawn(async move { load_file(&path, libreoffice.as_deref(), &temp_dir) })
                .await;
            let _ = this.update_in(cx, |w, window, cx| w.apply_load(id, result, window, cx));
        })
        .detach();
    }

    fn apply_load(&mut self, id: u64, result: Result<LoadResult, String>, window: &mut Window, cx: &mut Context<Self>) {
        let Some(i) = self.tab_index(id) else {
            return;
        };
        let tab = &mut self.preview.tabs[i];
        // El texto que se veía pasa a ser "la versión anterior" si cambió.
        let old_text = match &tab.state {
            TabState::Ready { content, .. } => content.text().map(str::to_owned),
            _ => None,
        };
        tab.version += 1;
        let mut first_load = false;
        let mut changed_now = false;
        match result {
            Ok(r) => {
                if let (Some(old), Some(new)) = (old_text, r.content.text())
                    && old != new
                {
                    tab.previous = Some(old);
                    changed_now = true;
                }
                let lines = TextLines::new(r.lines, r.spans, r.masked);
                let image = r
                    .image
                    .map(|(format, bytes)| Arc::new(Image::from_bytes(format, bytes)));
                if r.web_file.is_some() && r.web_file.as_deref() != tab.file() {
                    tab.temp_pdf.clone_from(&r.web_file);
                }
                tab.kind = r.kind;
                tab.web_file = r.web_file;
                first_load = tab.version == 1;
                tab.state = TabState::Ready {
                    content: r.content,
                    lines,
                    image,
                };
            }
            Err(e) => tab.state = TabState::Error(e),
        }
        self.sync_markdown(i, cx);
        self.sync_table(i, first_load);
        if first_load {
            self.check_hygiene(id, cx);
            self.scroll_to_start(i, cx);
        }
        let tab = &mut self.preview.tabs[i];
        if tab.editor.is_some() {
            let disk = match &tab.state {
                TabState::Ready { content, .. } => content.text().map(str::to_owned),
                _ => None,
            };
            self.editor_disk_changed(id, disk.as_deref(), window, cx);
            cx.notify();
            return;
        }
        let tab = &mut self.preview.tabs[i];
        if let (Some(old), TabState::Ready { content, .. }) = (tab.previous.clone(), &tab.state)
            && let Some(new) = content.text().filter(|n| *n != old && changed_now)
        {
            let new = new.to_owned();
            self.note_disk_change(id, old, new, cx);
        }
        let tab = &mut self.preview.tabs[i];
        if tab.diff_mode {
            self.compute_diff(id, window, cx);
        }
        self.sync_web(window, cx);
        cx.notify();
    }

    fn activate_tab(&mut self, i: usize, window: &mut Window, cx: &mut Context<Self>) {
        if i < self.preview.tabs.len() {
            self.preview.active = i;
            self.sync_web(window, cx);
            cx.notify();
        }
    }

    fn close_tab(&mut self, i: usize, window: &mut Window, cx: &mut Context<Self>) {
        if i >= self.preview.tabs.len() {
            return;
        }
        self.remember_position(i, cx);
        let tab = self.preview.tabs.remove(i);
        self.forget_notes(tab.id);
        if let (Some(w), Some(path)) = (self.preview.watcher.as_mut(), tab.file()) {
            w.unwatch(path);
        }
        if let Some(path) = tab.file() {
            self.forget_remote(path);
        }
        if let Some(pdf) = &tab.temp_pdf {
            let _ = std::fs::remove_file(pdf);
        }
        if self.preview.active >= i && self.preview.active > 0 {
            self.preview.active -= 1;
        }
        if self.preview.tabs.is_empty() {
            self.preview.watcher = None;
            self.preview._watch_task = None;
            self.focus_active(window, cx);
        }
        self.sync_web(window, cx);
        cx.notify();
    }

    fn close_all_tabs(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        while !self.preview.tabs.is_empty() {
            self.close_tab(self.preview.tabs.len() - 1, window, cx);
        }
    }

    // ── Diff ────────────────────────────────────────────────────────────────

    fn toggle_diff(&mut self, i: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(tab) = self.preview.tabs.get_mut(i) else {
            return;
        };
        tab.diff_mode = !tab.diff_mode;
        tab.transient = false;
        let id = tab.id;
        if tab.diff_mode {
            self.compute_diff(id, window, cx);
        }
        cx.notify();
    }

    /// Abre (o recalcula) la pestaña con los cambios del worktree contra su rama base.
    pub(super) fn open_changes(
        &mut self,
        wt: crate::worktree_flow::WtInfo,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let same = |t: &PreviewTab| matches!(&t.source, TabSource::Changes(w) if w.path == wt.path);
        let existing = self.preview.tabs.iter().position(same);
        self.open_diff_tab(existing, TabSource::Changes(wt), window, cx);
    }

    /// Abre la pestaña con lo que cambió un paso de un agente.
    pub(super) fn open_step_diff(
        &mut self,
        step: Arc<crate::agent_steps::Step>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let same = |t: &PreviewTab| matches!(&t.source, TabSource::Step(s) if s.id == step.id);
        let existing = self.preview.tabs.iter().position(same);
        self.open_diff_tab(existing, TabSource::Step(step), window, cx);
    }

    /// Muestra un diff de varios archivos en la pestaña `existing` o en una nueva.
    fn open_diff_tab(
        &mut self,
        existing: Option<usize>,
        source: TabSource,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let id = if let Some(i) = existing {
            self.preview.active = i;
            self.preview.tabs[i].source = source;
            self.preview.tabs[i].id
        } else {
            self.preview.next_id += 1;
            let id = self.preview.next_id;
            self.preview.tabs.push(PreviewTab {
                source,
                kind: FileKind::Text,
                state: TabState::Loading,
                id,
                version: 0,
                line: None,
                diff_mode: true,
                diff: None,
                previous: None,
                web_file: None,
                temp_pdf: None,
                transient: false,
                editor: None,
                reveal_secrets: false,
                hygiene: None,
                history: None,
                merge: None,
                agent_at: None,
                flash: None,
                md: None,
                src_scroll: UniformListScrollHandle::new(),
                scroll_to: None,
                table: None,
            });
            self.preview.active = self.preview.tabs.len() - 1;
            id
        };
        self.compute_diff(id, window, cx);
        self.sync_web(window, cx);
        cx.notify();
    }

    /// Calcula un diff de varios archivos en segundo plano.
    fn compute_changes(
        id: u64,
        read: impl FnOnce() -> Result<String, String> + Send + 'static,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        cx.spawn_in(window, async move |this, cx| {
            let result = cx
                .background_executor()
                .spawn(async move { read().map(|out| parse_unified(&out)) })
                .await;
            let _ = this.update_in(cx, |w, window, cx| {
                let Some(i) = w.tab_index(id) else {
                    return;
                };
                match result {
                    Ok(lines) => {
                        w.preview.tabs[i].state = TabState::Loading;
                        w.set_diff(i, Some(DiffSource::Branch), lines, window, cx);
                    }
                    Err(e) => {
                        w.preview.tabs[i].state =
                            TabState::Error(format!("{}: {e}", crate::i18n::t(crate::i18n::T::WtDiffFailed)));
                        w.preview.tabs[i].diff = None;
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// Guarda el diff calculado de la pestaña `i`; los comentarios buscan su línea en él.
    fn set_diff(
        &mut self,
        i: usize,
        source: Option<DiffSource>,
        lines: Vec<DiffLine>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let tab = &mut self.preview.tabs[i];
        let (id, fallback) = (tab.id, tab.label());
        tab.diff = Some(DiffView {
            source: source.filter(|_| !lines.is_empty()),
            stats: DiffStats::of(&lines),
            lines: Rc::from(lines),
        });
        let lines = tab.diff.as_ref().map_or_else(|| Rc::from([]), |d| Rc::clone(&d.lines));
        self.relocate_notes(id, &lines, &fallback);
        self.smoke_notes(id, &lines, &fallback, window, cx);
    }

    /// Clic en la fila `row` del diff de la pestaña `id`: caja de comentario (si la fila es una
    /// línea de código).
    fn note_click(&mut self, id: u64, row: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(tab) = self.tab_index(id).map(|i| &self.preview.tabs[i]) else {
            return;
        };
        let Some(d) = &tab.diff else {
            return;
        };
        if let Some(anchor) = crate::diff_comments::anchor_at(&d.lines, row, &tab.label()) {
            self.open_note(id, row, anchor, window, cx);
        }
    }

    /// `git diff` del archivo; si no hay cambios en git, contra la versión que se vio antes.
    fn compute_diff(&mut self, id: u64, window: &mut Window, cx: &mut Context<Self>) {
        let Some(i) = self.tab_index(id) else {
            return;
        };
        let tab = &self.preview.tabs[i];
        if let TabSource::Changes(wt) = &tab.source {
            let wt = wt.clone();
            Self::compute_changes(id, move || crate::worktree_flow::branch_diff(&wt), window, cx);
            return;
        }
        if let TabSource::Step(step) = &tab.source {
            let step = Arc::clone(step);
            Self::compute_changes(id, move || Self::step_diff(&step), window, cx);
            return;
        }
        let Some(path) = tab.file().map(Path::to_path_buf) else {
            return;
        };
        let current = match &tab.state {
            TabState::Ready { content, .. } => content.text().map(str::to_owned),
            _ => None,
        };
        let previous = tab.previous.clone();
        cx.spawn_in(window, async move |this, cx| {
            let view = cx
                .background_executor()
                .spawn(async move {
                    match git_diff(&path) {
                        Some(out) => (Some(DiffSource::Git), parse_unified(&out)),
                        None => match (previous, current) {
                            (Some(old), Some(new)) => (Some(DiffSource::Previous), diff_texts(&old, &new, 3)),
                            _ => (None, Vec::new()),
                        },
                    }
                })
                .await;
            let _ = this.update_in(cx, |w, window, cx| {
                if let Some(i) = w.tab_index(id) {
                    let (source, lines) = view;
                    w.set_diff(i, source, lines, window, cx);
                    cx.notify();
                }
            });
        })
        .detach();
    }

    // ── Recarga automática ──────────────────────────────────────────────────

    /// Crea el vigilante la primera vez: los avisos llegan por un canal y se juntan durante
    /// `RELOAD_DELAY` antes de recargar.
    fn ensure_watcher(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.preview.watcher.is_some() {
            return;
        }
        let (tx, rx) = smol::channel::unbounded::<PathBuf>();
        let Ok(watcher) = FileWatcher::new(move |p| {
            let _ = tx.try_send(p);
        }) else {
            return;
        };
        self.preview.watcher = Some(watcher);
        self.preview._watch_task = Some(cx.spawn_in(window, async move |this, cx| {
            while let Ok(first) = rx.recv().await {
                cx.background_executor().timer(RELOAD_DELAY).await;
                let mut changed = vec![first];
                while let Ok(p) = rx.try_recv() {
                    changed.push(p);
                }
                if this
                    .update_in(cx, |w, window, cx| w.files_changed(&changed, window, cx))
                    .is_err()
                {
                    break;
                }
            }
        }));
    }

    /// Algún archivo de una carpeta vigilada cambió: recargar las pestañas afectadas.
    fn files_changed(&mut self, changed: &[PathBuf], window: &mut Window, cx: &mut Context<Self>) {
        let ids: Vec<u64> = self
            .preview
            .tabs
            .iter()
            .filter(|t| t.file().is_some_and(|f| changed.iter().any(|p| same_file(p, f))))
            .map(|t| t.id)
            .collect();
        for id in ids {
            self.start_load(id, window, cx);
        }
    }

    // ── Visor web (WebView2) ────────────────────────────────────────────────

    /// Crea, navega o destruye el `WebView2` según las pestañas: existe solo mientras haya alguna
    /// pestaña web (PDF/HTML o página); muestra la activa si es web.
    fn sync_web(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let any_web = self.preview.tabs.iter().any(PreviewTab::uses_web);
        if !any_web {
            // Soltarlo destruye la ventana hija y sus procesos. Primero se suelta el `RefCell`:
            // destruir la ventana hija envía mensajes y el pintado vuelve a pedirlo.
            let old = self.preview.web.borrow_mut().take();
            drop(old);
            return;
        }
        let Some(url) = self.preview.active_tab().and_then(PreviewTab::web_url) else {
            return;
        };
        let mut web = self.preview.web.borrow_mut();
        match web.as_mut() {
            Some(h) if h.url == url => {}
            Some(h) => {
                // `Navigate` es asíncrono: no bombea mensajes.
                let _ = h.view.load_url(&url);
                h.url = url;
            }
            None if self.preview.web_creating => {}
            None => {
                drop(web);
                self.create_web(url, window, cx);
            }
        }
    }

    /// Crea el `WebView2` en una tarea aparte, **fuera** de la actualización de GPUI en curso.
    ///
    /// `wry` espera a que arranque `WebView2` bombeando los mensajes de Windows (más tiempo si la
    /// página no responde). Si en ese rato llega un mensaje de mouse o teclado, GPUI lo atiende y
    /// pide la `App`; dentro de una actualización ya está prestada y el `panic` cruza el
    /// procedimiento de ventana: Kuntur se cerraba de golpe (v0.3.1, Ctrl+clic en `localhost`).
    fn create_web(&mut self, url: String, window: &mut Window, cx: &mut Context<Self>) {
        self.preview.web_creating = true;
        cx.spawn_in(window, async move |this, cx| {
            // Leer el identificador es lo único que se hace con la `App` prestada.
            let parent = cx.update(|window, _| {
                use wry::raw_window_handle::HasWindowHandle as _;
                window.window_handle().map(|h| ParentWindow(h.as_raw())).ok()
            });
            let Ok(Some(parent)) = parent else {
                return;
            };
            let (tx, rx) = smol::channel::unbounded::<WebEvent>();
            let (built, context) = build_web_view(&parent, &url, &tx);
            drop(tx);
            let _ = this.update_in(cx, |w, window, cx| w.install_web(built, context, url, rx, window, cx));
        })
        .detach();
    }

    /// Guarda el `WebView2` recién creado y lo pone al día con las pestañas (pudieron cambiar
    /// mientras arrancaba).
    fn install_web(
        &mut self,
        built: wry::Result<wry::WebView>,
        context: wry::WebContext,
        url: String,
        rx: smol::channel::Receiver<WebEvent>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.preview.web_creating = false;
        let Ok(view) = built else {
            // Sin `WebView2` (no instalado o falló): las pestañas web quedan en blanco, como antes.
            return;
        };
        let events = cx.spawn(async move |this, cx| {
            while let Ok(event) = rx.recv().await {
                if this.update(cx, |w, cx| w.on_web_event(event, cx)).is_err() {
                    break;
                }
            }
        });
        *self.preview.web.borrow_mut() = Some(WebHost {
            view,
            _context: context,
            url,
            visible: false,
            bounds: Bounds::default(),
            _events: events,
        });
        self.sync_web(window, cx);
        cx.notify();
    }

    /// La página de la pestaña activa navegó o cambió de título: la pestaña y la barra lo siguen.
    /// (Un archivo PDF/HTML activo no cambia: su dirección es la del archivo.)
    fn on_web_event(&mut self, event: WebEvent, cx: &mut Context<Self>) {
        let active = self.preview.active;
        let Some(TabSource::Page { url, title }) = self.preview.tabs.get_mut(active).map(|t| &mut t.source) else {
            return;
        };
        match event {
            WebEvent::Loaded(loaded) => {
                if let Some(h) = self.preview.web.borrow_mut().as_mut() {
                    h.url.clone_from(&loaded);
                }
                *url = loaded;
            }
            WebEvent::Title(new_title) => *title = Some(new_title),
        }
        cx.notify();
    }

    /// Atrás, adelante o recargar en la página activa.
    fn navigate(&self, step: PageStep) {
        if let Some(h) = self.preview.web.borrow().as_ref() {
            let _ = match step {
                PageStep::Back => h.view.evaluate_script("history.back()"),
                PageStep::Forward => h.view.evaluate_script("history.forward()"),
                PageStep::Reload => h.view.reload(),
            };
        }
    }

    /// Cada cuadro: el `WebView2` se ve solo si la pestaña activa es web y nada de Kuntur tiene que
    /// dibujarse encima (paleta, menú de enlaces, vista de uso): una ventana hija siempre queda por
    /// encima de lo que dibuja GPUI.
    /// Esc con el menú de enlaces abierto lo cierra (antes de que la tecla llegue a la terminal y
    /// al autocompletado). `true` si había menú.
    pub(super) fn close_link_menu(&mut self, cx: &mut Context<Self>) -> bool {
        if self.preview.link_menu.take().is_none() {
            return false;
        }
        cx.notify();
        true
    }

    /// Mientras se arrastra un separador (u otra cosa), el visor web se oculta: si no, su ventana
    /// se queda con el mouse al pasar por encima y el arrastre se corta.
    pub(super) fn sync_web_visibility(&self, cx: &App) {
        let mut web = self.preview.web.borrow_mut();
        let Some(h) = web.as_mut() else {
            return;
        };
        // Nada de Kuntur que deba dibujarse encima del visor web: vistas centrales (uso, auditoría),
        // paleta, menú de enlaces, gestor de conexiones (F6) e instalador de ganchos (F5b).
        let want = !self.view_open()
            && !self.connections.open
            && !self.mcp.open
            && !self.exact.installer_open()
            && !self.wt.confirm_open()
            && self.palette.is_none()
            && !self.inbox.open
            && self.preview.link_menu.is_none()
            && self.block_menu.is_none()
            && !cx.has_active_drag()
            && self.preview.pending.is_none()
            && self
                .preview
                .active_tab()
                .is_some_and(|t| t.uses_web() && t.editor.is_none())
            && h.bounds.size.width > px(1.)
            && h.bounds.size.height > px(1.);
        if want != h.visible {
            h.visible = want;
            let _ = h.view.set_visible(want);
        }
    }

    // ── Dibujo ──────────────────────────────────────────────────────────────

    /// Zona central: las terminales solas o, con pestañas abiertas, terminales | separador |
    /// vista previa.
    pub(super) fn render_with_preview(&self, terminals: AnyElement, cx: &mut Context<Self>) -> AnyElement {
        if self.preview.tabs.is_empty() {
            return terminals;
        }
        let c = &self.colors;
        let ratio = self.preview.ratio();
        let sash = super::sash::vertical_sash(
            "preview-sash",
            PreviewDrag,
            super::sash::SashColors {
                background: c.terminal,
                line: c.border,
                accent: c.accent,
            },
        );

        h_flex()
            .id("preview-split")
            .size_full()
            .on_drag_move(cx.listener(|this, ev: &DragMoveEvent<PreviewDrag>, _, cx| {
                let b = ev.bounds;
                this.preview.ratio = Some(ratio_for_pointer(
                    f32::from(b.origin.x),
                    f32::from(b.size.width),
                    f32::from(ev.event.position.x),
                ));
                cx.notify();
            }))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .h_full()
                    // Un clic en la terminal le devuelve el teclado a la ventana si lo tenía el visor web.
                    .on_any_mouse_down(cx.listener(|this, _, _, _| this.preview.focus_parent()))
                    .child(terminals),
            )
            .child(sash)
            .child(
                v_flex()
                    .flex_shrink_0()
                    .w(relative(ratio))
                    .h_full()
                    .min_w_0()
                    .bg(c.terminal)
                    .child(self.render_preview_tabs(cx))
                    .child(self.render_preview_toolbar(cx))
                    .children(self.render_edit_banner(cx))
                    .children(
                        self.preview
                            .active_tab()
                            .and_then(|tab| self.render_hygiene_banner(tab, cx)),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_h_0()
                            .w_full()
                            .overflow_hidden()
                            .child(self.render_preview_body(cx)),
                    ),
            )
            .into_any_element()
    }

    /// Ícono y color de una pestaña de la vista previa: los del archivo en el árbol.
    fn preview_tab_icon(&self, tab: &PreviewTab) -> (IconName, Hsla) {
        match &tab.source {
            TabSource::File(path) => {
                let name = path.file_name().map_or_default(|n| n.to_string_lossy().into_owned());
                let style = crate::file_icons::file_style(&name, crate::file_icons::Entry::File);
                let color = style.color.map_or(self.colors.accent, |hex| {
                    rgb(crate::file_icons::for_theme(hex, self.theme.is_light())).into()
                });
                (style.icon, color)
            }
            TabSource::Page { .. } => (IconName::Globe, self.colors.accent),
            TabSource::Changes(_) | TabSource::Step(_) => (IconName::GitCompare, self.colors.accent),
        }
    }

    fn render_preview_tabs(&self, cx: &mut Context<Self>) -> AnyElement {
        let c = &self.colors;
        let hover = c.hover;
        let tabs: Vec<AnyElement> = self
            .preview
            .tabs
            .iter()
            .enumerate()
            .map(|(i, t)| {
                let active = i == self.preview.active;
                let name = if t.dirty() {
                    format!("● {}", t.label())
                } else {
                    t.label()
                };
                let transient = t.transient;
                let by_agent = t.agent_at.is_some_and(|at| at.elapsed() < Duration::from_secs(60));
                let full: SharedString = t.full_label().into();
                let group: SharedString = format!("preview-tab-{}", t.id).into();
                let (icon, lit) = self.preview_tab_icon(t);
                h_flex()
                    .id(("preview-tab", t.id))
                    .group(group.clone())
                    .relative()
                    .h(px(TAB_BAR - 6.))
                    .max_w(px(200.))
                    .pl(px(10.))
                    .pr(px(4.))
                    .gap(px(4.))
                    .items_center()
                    .flex_shrink_0()
                    .rounded(px(7.))
                    .border_1()
                    .border_color(transparent_black())
                    .cursor_pointer()
                    .text_color(if active { c.text } else { c.muted })
                    .when(active, |d| {
                        d.border_color(lit.opacity(0.45))
                            .child(super::title_bar::tab_veil(lit, 6.))
                    })
                    .when(!active, |d| d.hover(move |s| s.bg(hover)))
                    .tooltip(move |window, cx| Tooltip::new(full.clone()).build(window, cx))
                    .on_click(cx.listener(move |this, ev: &ClickEvent, window, cx| {
                        // Doble clic: fija la pestaña provisional.
                        if ev.click_count() >= 2
                            && let Some(tab) = this.preview.tabs.get_mut(i)
                        {
                            tab.transient = false;
                        }
                        this.activate_tab(i, window, cx);
                    }))
                    .child(
                        Icon::new(icon)
                            .size(px(13.))
                            .flex_shrink_0()
                            .text_color(lit)
                            .when(!active, |d| d.opacity(0.6)),
                    )
                    .when(by_agent, |d| {
                        d.child(
                            Icon::new(IconName::Bot)
                                .size(px(12.))
                                .text_color(c.accent)
                                .flex_shrink_0(),
                        )
                    })
                    .child(
                        div()
                            .min_w_0()
                            .when(transient, Styled::italic)
                            .whitespace_nowrap()
                            .overflow_hidden()
                            .text_ellipsis()
                            .child(name),
                    )
                    .child(
                        div()
                            .id(("preview-tab-close", t.id))
                            .size(px(18.))
                            .flex_shrink_0()
                            .rounded(px(4.))
                            .flex()
                            .items_center()
                            .justify_center()
                            .when(!active, |d| d.opacity(0.).group_hover(group, |s| s.opacity(1.)))
                            .hover(move |s| s.bg(hover))
                            .on_click(cx.listener(move |this, _, window, cx| {
                                cx.stop_propagation();
                                this.request_close_tab(i, window, cx);
                            }))
                            .child(Icon::new(IconName::Close).size(px(11.))),
                    )
                    .into_any_element()
            })
            .collect();
        h_flex()
            .id("preview-tabs")
            .h(px(TAB_BAR))
            .flex_shrink_0()
            .w_full()
            .px(px(4.))
            .gap(px(4.))
            .items_center()
            .overflow_x_scroll()
            .border_b_1()
            .border_color(c.border)
            .text_size(px(12.))
            .children(tabs)
            .into_any_element()
    }

    fn render_preview_toolbar(&self, cx: &mut Context<Self>) -> AnyElement {
        let c = self.colors.clone();
        let Some(tab) = self.preview.active_tab() else {
            return div().into_any_element();
        };
        let i = self.preview.active;
        let path = match &tab.source {
            TabSource::File(path) => path.clone(),
            TabSource::Page { url, .. } => return self.render_page_toolbar(url, cx),
            TabSource::Changes(wt) => {
                let base = wt.base.as_deref().unwrap_or("?");
                let place = kuntur_files::display_path(&wt.path, self.home.as_deref());
                let shown = format!("{} → {base}  ·  {place}", wt.branch);
                return self.render_changes_toolbar(shown, wt.path.clone(), tab.id, cx);
            }
            TabSource::Step(step) => {
                let shown = format!("{}  ·  {}", step.title, crate::i18n::t(crate::i18n::T::StepOnly));
                return self.render_changes_toolbar(shown, step.root.clone(), tab.id, cx);
            }
        };
        // 0.7.0: la copia de un archivo remoto se muestra con su ruta del servidor.
        let shown = self
            .remote_shown(&path)
            .unwrap_or_else(|| kuntur_files::display_path(&path, self.home.as_deref()));
        let textual = tab.kind.is_textual();
        let truncated = matches!(&tab.state, TabState::Ready { content: Content::Text(d) | Content::Markdown(d), .. } if d.truncated);
        let (accent, hover) = (c.accent, c.hover);

        let diff_label = match tab.diff.as_ref().filter(|_| tab.diff_mode) {
            Some(d) if d.source.is_some() => format!("Cambios +{} −{}", d.stats.added, d.stats.removed),
            _ => "Cambios".to_string(),
        };
        let diff_button = (textual && tab.editor.is_none()).then(|| {
            div()
                .id("preview-diff")
                .px(px(8.))
                .h(px(22.))
                .flex()
                .items_center()
                .rounded(px(5.))
                .cursor_pointer()
                .text_color(if tab.diff_mode { c.text } else { c.muted })
                .when(tab.diff_mode, |d| d.bg(accent.opacity(0.22)))
                .hover(move |s| s.bg(hover))
                .tooltip(|window, cx| Tooltip::new("Ver qué cambió (git diff o la versión anterior)").build(window, cx))
                .on_click(cx.listener(move |this, _, window, cx| this.toggle_diff(i, window, cx)))
                .child(diff_label)
        });

        let (p1, p2) = (path.clone(), path);
        h_flex()
            .h(px(TOOLBAR))
            .flex_shrink_0()
            .w_full()
            .pl(px(10.))
            .pr(px(4.))
            .gap(px(4.))
            .items_center()
            .border_b_1()
            .border_color(c.border)
            .text_size(px(11.5))
            .text_color(c.muted)
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .whitespace_nowrap()
                    .overflow_hidden()
                    .text_ellipsis()
                    .child(shown),
            )
            .when(truncated, |d| {
                d.child(div().flex_shrink_0().child("(solo el comienzo)"))
            })
            .children(diff_button)
            .children(self.render_md_toggle(tab, cx))
            .children(self.render_table_toggle(tab, cx))
            .children(self.render_reveal_button(tab, cx))
            .children(self.render_history_button(tab, cx))
            .children(self.render_edit_controls(tab, cx))
            .children(self.render_edit_button(i, cx))
            .child(
                icon_button("preview-open", IconName::ExternalLink, &c, "Abrir con su programa")
                    .on_click(cx.listener(move |_, _, _, cx| cx.open_with_system(&p1))),
            )
            .child(
                icon_button("preview-reveal", IconName::FolderOpen, &c, "Mostrar en carpeta")
                    .on_click(cx.listener(move |_, _, _, cx| cx.reveal_path(&p2))),
            )
            .child(
                icon_button("preview-close-all", IconName::Close, &c, "Cerrar la vista previa")
                    .on_click(cx.listener(|this, _, window, cx| this.request_close_all(window, cx))),
            )
            .into_any_element()
    }

    /// Barra de los cambios de un worktree: rama → base, recalcular, abrir la carpeta y cerrar.
    fn render_changes_toolbar(&self, shown: String, folder: PathBuf, id: u64, cx: &mut Context<Self>) -> AnyElement {
        let c = self.colors.clone();
        h_flex()
            .h(px(TOOLBAR))
            .flex_shrink_0()
            .w_full()
            .pl(px(10.))
            .pr(px(4.))
            .gap(px(4.))
            .items_center()
            .border_b_1()
            .border_color(c.border)
            .text_size(px(11.5))
            .text_color(c.muted)
            .child(Icon::new(IconName::GitCompare).size(px(13.)).flex_shrink_0())
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .whitespace_nowrap()
                    .overflow_hidden()
                    .text_ellipsis()
                    .child(shown),
            )
            .child(
                icon_button("changes-reload", IconName::RefreshCw, &c, "Recalcular")
                    .on_click(cx.listener(move |this, _, window, cx| this.compute_diff(id, window, cx))),
            )
            .child(
                icon_button("changes-reveal", IconName::FolderOpen, &c, "Mostrar en carpeta")
                    .on_click(cx.listener(move |_, _, _, cx| cx.open_with_system(&folder))),
            )
            .child(
                icon_button("preview-close-all", IconName::Close, &c, "Cerrar la vista previa")
                    .on_click(cx.listener(|this, _, window, cx| this.request_close_all(window, cx))),
            )
            .into_any_element()
    }

    /// Barra de una página web: atrás, adelante, recargar, la dirección (clic: copiarla), abrir en
    /// el navegador y cerrar.
    fn render_page_toolbar(&self, url: &str, cx: &mut Context<Self>) -> AnyElement {
        let c = self.colors.clone();
        let hover = c.hover;
        let (to_copy, to_open) = (url.to_string(), url.to_string());
        h_flex()
            .h(px(TOOLBAR))
            .flex_shrink_0()
            .w_full()
            .px(px(4.))
            .gap(px(2.))
            .items_center()
            .border_b_1()
            .border_color(c.border)
            .text_size(px(11.5))
            .text_color(c.muted)
            .child(
                icon_button("page-back", IconName::ChevronLeft, &c, "Atrás")
                    .on_click(cx.listener(|this, _, _, _| this.navigate(PageStep::Back))),
            )
            .child(
                icon_button("page-forward", IconName::ChevronRight, &c, "Adelante")
                    .on_click(cx.listener(|this, _, _, _| this.navigate(PageStep::Forward))),
            )
            .child(
                icon_button("page-reload", IconName::RefreshCw, &c, "Recargar")
                    .on_click(cx.listener(|this, _, _, _| this.navigate(PageStep::Reload))),
            )
            .child(
                div()
                    .id("page-address")
                    .flex_1()
                    .min_w_0()
                    .mx(px(4.))
                    .px(px(8.))
                    .h(px(22.))
                    .flex()
                    .items_center()
                    .rounded(px(5.))
                    .bg(c.surface)
                    .text_color(c.text)
                    .cursor_pointer()
                    .hover(move |s| s.bg(hover))
                    .tooltip(|window, cx| Tooltip::new("Copiar la dirección").build(window, cx))
                    .on_click(cx.listener(move |_, _, _, cx| {
                        cx.write_to_clipboard(ClipboardItem::new_string(to_copy.clone()));
                    }))
                    .child(
                        div()
                            .min_w_0()
                            .whitespace_nowrap()
                            .overflow_hidden()
                            .text_ellipsis()
                            .child(kuntur_preview::page_label(url)),
                    ),
            )
            .child(
                icon_button("page-open", IconName::ExternalLink, &c, "Abrir en el navegador")
                    .on_click(cx.listener(move |_, _, _, cx| cx.open_url(&to_open))),
            )
            .child(
                icon_button("preview-close-all", IconName::Close, &c, "Cerrar la vista previa")
                    .on_click(cx.listener(|this, _, window, cx| this.request_close_all(window, cx))),
            )
            .into_any_element()
    }

    fn render_preview_body(&self, cx: &mut Context<Self>) -> AnyElement {
        let c = self.colors.clone();
        let Some(tab) = self.preview.active_tab() else {
            return div().into_any_element();
        };
        let message = |text: String, c: &UiColors| {
            v_flex()
                .size_full()
                .items_center()
                .justify_center()
                .gap(px(8.))
                .p(px(20.))
                .text_color(c.muted)
                .text_center()
                .child(text)
                .into_any_element()
        };
        if let TabSource::Changes(_) | TabSource::Step(_) = &tab.source {
            let base = match &tab.source {
                TabSource::Changes(wt) => wt.base.as_deref().unwrap_or("la rama base"),
                _ => "la foto anterior",
            };
            return match (&tab.diff, &tab.state) {
                (None, TabState::Error(e)) => message(e.clone(), &c),
                (None, _) => message("Calculando cambios…".into(), &c),
                (Some(d), _) if d.source.is_none() => message(format!("Sin cambios contra {base}."), &c),
                (Some(d), _) => self.render_diff(tab, d, &c, cx),
            };
        }
        if let Some(h) = &tab.history {
            return self.render_history(tab, h, cx);
        }
        if let Some(m) = &tab.merge {
            return self.render_merge(tab, m, cx);
        }
        if let Some(ed) = &tab.editor {
            return self.render_editor_body(ed);
        }
        if tab.diff_mode && tab.kind.is_textual() {
            return match &tab.diff {
                None => message("Calculando cambios…".into(), &c),
                Some(d) if d.source.is_none() => message(
                    "Sin cambios: el archivo no tiene cambios en git y no cambió desde que se abrió.".into(),
                    &c,
                ),
                Some(d) => self.render_diff(tab, d, &c, cx),
            };
        }
        match &tab.state {
            TabState::Loading => message("Cargando…".into(), &c),
            TabState::Error(e) => message(format!("No se pudo leer el archivo: {e}"), &c),
            TabState::Ready { content, lines, image } => match content {
                Content::Markdown(_) if tab.md.as_ref().is_some_and(|m| !m.source) => {
                    let Some(md) = &tab.md else {
                        return message(String::new(), &c);
                    };
                    div()
                        .size_full()
                        .p(px(16.))
                        .text_size(px(13.5))
                        .child(TextView::new(&md.state).selectable(true).scrollable(true).size_full())
                        .into_any_element()
                }
                Content::Text(_) | Content::Markdown(_) if tab.table.is_some() && !tab.diff_mode => {
                    match &tab.table {
                        Some(view) => self.render_table(tab, view, &c),
                        None => message(String::new(), &c),
                    }
                }
                Content::Text(_) | Content::Markdown(_) => self.render_text_lines(
                    tab.id,
                    lines.visible(tab.reveal_secrets || !self.settings.editor.hide_secrets),
                    tab.line,
                    Self::flashed(tab),
                    &tab.src_scroll,
                    &c,
                ),
                Content::Image => match image {
                    Some(image) => div()
                        .size_full()
                        .p(px(12.))
                        .flex()
                        .items_center()
                        .justify_center()
                        .child(img(Arc::clone(image)).max_w_full().max_h_full().object_fit(ObjectFit::Contain))
                        .into_any_element(),
                    None => message("Imagen no disponible".into(), &c),
                },
                Content::Web | Content::Office if tab.uses_web() => {
                    // El WebView2 se coloca sobre este rectángulo (en píxeles lógicos de la ventana).
                    let web = Rc::clone(&self.preview.web);
                    div()
                        .size_full()
                        .child(
                            canvas(
                                move |bounds, _, _| {
                                    if let Some(h) = web.borrow_mut().as_mut()
                                        && h.bounds != bounds
                                    {
                                        h.bounds = bounds;
                                        let _ = h.view.set_bounds(web_rect(bounds));
                                    }
                                },
                                |_, (), _, _| {},
                            )
                            .size_full(),
                        )
                        .into_any_element()
                }
                Content::Office => message(
                    "Para ver documentos de Office aquí hace falta LibreOffice (no está instalado). Usa «Abrir con su programa» (arriba).".into(),
                    &c,
                ),
                Content::Web => message("No se pudo abrir el visor web. Usa «Abrir con su programa» (arriba).".into(), &c),
                Content::Binary { size } => message(
                    format!(
                        "Archivo binario ({}). Usa «Abrir con su programa» (arriba).",
                        human_size(*size)
                    ),
                    &c,
                ),
            },
        }
    }

    /// Texto con números de línea y colores de sintaxis (lista virtual: solo se dibujan las filas
    /// visibles).
    pub(super) fn render_text_lines(
        &self,
        id: u64,
        text_lines: TextLines,
        target: Option<u32>,
        flash: Option<Rc<[usize]>>,
        scroll: &UniformListScrollHandle,
        c: &UiColors,
    ) -> AnyElement {
        let TextLines { lines, spans, .. } = text_lines;
        let digits = lines.len().max(1).to_string().len();
        let (muted, text, accent, syntax) = (c.muted, c.text, c.accent, c.syntax);
        let style = move |kind: TokenKind| HighlightStyle {
            color: Some(syntax.color(kind)),
            font_style: (kind == TokenKind::Comment).then_some(FontStyle::Italic),
            ..HighlightStyle::default()
        };
        let mono = self.mono_font.clone();
        let size = px((self.settings.font_size - 1.0).max(9.0));
        let row_h = (size * 1.45).round();
        let count = lines.len();
        uniform_list(("preview-text", id), count, move |range, _, _| {
            range
                .map(|i| {
                    let marked = target == Some(u32::try_from(i + 1).unwrap_or(u32::MAX));
                    let flashed = flash.as_ref().is_some_and(|f| f.binary_search(&i).is_ok());
                    h_flex()
                        .h(row_h)
                        .w_full()
                        .overflow_hidden()
                        .px(px(8.))
                        .gap(px(12.))
                        .font_family(mono.clone())
                        .text_size(size)
                        .whitespace_nowrap()
                        .when(marked, |d| d.bg(accent.opacity(0.18)))
                        .when(flashed, |d| d.bg(accent.opacity(0.28)))
                        .child(
                            div()
                                .flex_shrink_0()
                                .w(size * (digits as f32 * 0.62 + 0.3))
                                .text_right()
                                .text_color(muted)
                                .child(format!("{}", i + 1)),
                        )
                        .child(
                            div().text_color(text).child(
                                StyledText::new(lines[i].clone()).with_highlights(
                                    spans
                                        .get(i)
                                        .into_iter()
                                        .flatten()
                                        .map(|s| (s.range.clone(), style(s.kind))),
                                ),
                            ),
                        )
                })
                .collect()
        })
        .track_scroll(scroll)
        .size_full()
        .into_any_element()
    }

    /// Diff a colores: verde las agregadas, rojo las quitadas, números de línea viejo | nuevo. Clic
    /// en una línea: comentarla (Fase 2, mejora 9); debajo, los comentarios y "Enviar al agente".
    fn render_diff(&self, tab: &PreviewTab, d: &DiffView, c: &UiColors, cx: &mut Context<Self>) -> AnyElement {
        let id = tab.id;
        let source = match d.source {
            Some(DiffSource::Git) => "git diff (contra HEAD)".to_string(),
            Some(DiffSource::Branch) => match &tab.source {
                TabSource::Changes(wt) => format!("git diff contra {}", wt.base.as_deref().unwrap_or("?")),
                TabSource::Step(_) => crate::i18n::t(crate::i18n::T::StepOnly).to_string(),
                _ => "git diff".to_string(),
            },
            _ => "contra la versión anterior que se vio".to_string(),
        };
        let list = uniform_list(
            ("preview-diff", id),
            d.lines.len(),
            cx.processor(move |this: &mut Self, range: std::ops::Range<usize>, _window, cx| {
                this.diff_rows(id, range, cx)
            }),
        )
        .flex_1()
        .min_h_0();
        v_flex()
            .size_full()
            .child(
                div()
                    .px(px(10.))
                    .py(px(4.))
                    .text_size(px(11.))
                    .text_color(c.muted)
                    .child(format!("{source} · +{} −{}", d.stats.added, d.stats.removed)),
            )
            .child(list)
            .child(self.render_notes_panel(id, tab.diff_place(), cx))
            .into_any_element()
    }

    /// Filas visibles del diff de la pestaña `id` (lista virtual).
    fn diff_rows(&self, id: u64, range: std::ops::Range<usize>, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let Some(lines) = self
            .tab_index(id)
            .and_then(|i| self.preview.tabs[i].diff.as_ref())
            .map(|d| Rc::clone(&d.lines))
        else {
            return Vec::new();
        };
        let c = &self.colors;
        let (muted, text, accent, hover) = (c.muted, c.text, c.accent, c.hover);
        let added: Hsla = rgb(0x3fb950).into();
        let removed: Hsla = rgb(0xf85149).into();
        let size = px((self.settings.font_size - 1.0).max(9.0));
        let row_h = (size * 1.45).round();
        let draft = self.note_draft_row(id);
        range
            .filter_map(|i| {
                let l = lines.get(i)?;
                let num = |n: Option<u32>| n.map_or_default(|n| n.to_string());
                let (bg, fg, sign) = match l.kind {
                    DiffLineKind::Added => (Some(added.opacity(0.16)), text, "+"),
                    DiffLineKind::Removed => (Some(removed.opacity(0.16)), text, "−"),
                    DiffLineKind::Hunk => (Some(accent.opacity(0.10)), accent, ""),
                    DiffLineKind::Meta | DiffLineKind::NoNewline => (None, muted, ""),
                    DiffLineKind::Context => (None, text, " "),
                };
                let sign_color = match l.kind {
                    DiffLineKind::Added => added,
                    DiffLineKind::Removed => removed,
                    _ => muted,
                };
                let code = matches!(
                    l.kind,
                    DiffLineKind::Added | DiffLineKind::Removed | DiffLineKind::Context
                );
                let noted = self.note_at(id, i);
                let editing = draft == Some(i);
                Some(
                    h_flex()
                        .id(("diff-row", i))
                        .relative()
                        .h(row_h)
                        .w_full()
                        .overflow_hidden()
                        .px(px(6.))
                        .gap(px(6.))
                        .font_family(self.mono_font.clone())
                        .text_size(size)
                        .whitespace_nowrap()
                        .when_some(bg, gpui_kit::Styled::bg)
                        .when(editing, |d| d.bg(accent.opacity(0.22)))
                        .when(code && !editing, |d| d.cursor_pointer().hover(move |s| s.bg(hover)))
                        .when(code, |d| {
                            d.on_click(cx.listener(move |this, _, window, cx| this.note_click(id, i, window, cx)))
                        })
                        // Línea comentada: raya de acento a la izquierda y el globo en el margen.
                        .when(noted || editing, |d| {
                            d.child(div().absolute().left_0().top_0().bottom_0().w(px(3.)).bg(accent))
                        })
                        .child(
                            div()
                                .w(size * 2.6)
                                .flex_shrink_0()
                                .text_right()
                                .text_color(muted)
                                .child(num(l.old_no)),
                        )
                        .child(
                            div()
                                .w(size * 2.6)
                                .flex_shrink_0()
                                .text_right()
                                .text_color(muted)
                                .child(num(l.new_no)),
                        )
                        .child(
                            div()
                                .w(size * 0.9)
                                .flex_shrink_0()
                                .flex()
                                .items_center()
                                .text_color(sign_color)
                                .map(|d| {
                                    if noted || editing {
                                        d.child(Icon::new(IconName::MessageSquare).size(size * 0.85).text_color(accent))
                                    } else {
                                        d.child(sign)
                                    }
                                }),
                        )
                        .child(div().text_color(fg).child(l.text.replace('\t', "    ")))
                        .into_any_element(),
                )
            })
            .collect()
    }

    pub(super) fn link_menu_open(&self) -> bool {
        self.preview.link_menu.is_some()
    }

    /// Opciones del menú de enlaces abierto (para el teclado).
    pub(super) fn link_menu_labels(&self) -> Vec<&'static str> {
        self.preview
            .link_menu
            .as_ref()
            .map_or_default(|m| link_menu_items(&m.link).into_iter().map(|(_, _, l)| l).collect())
    }

    /// Enter en la opción `n` del menú de enlaces.
    pub(super) fn activate_link_item(&mut self, n: usize, window: &mut Window, cx: &mut Context<Self>) {
        let action = self
            .preview
            .link_menu
            .as_ref()
            .and_then(|m| link_menu_items(&m.link).into_iter().nth(n))
            .map(|(a, _, _)| a);
        if let Some(action) = action {
            self.run_menu_action(action, window, cx);
        }
    }

    /// Menú contextual de un enlace, en la posición del clic. Un clic fuera lo cierra.
    pub(super) fn render_link_menu(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let menu = self.preview.link_menu.as_ref()?;
        let c = self.colors.clone();
        let items = link_menu_items(&menu.link);
        let rows: Vec<AnyElement> = items
            .into_iter()
            .enumerate()
            .map(|(n, (action, icon, label))| {
                crate::menu::Row::new(("link-menu-item", n), label.to_string())
                    .icon(icon)
                    .tracked(self.menu_nav.is_selected(n))
                    .render(&c)
                    .on_hover(cx.listener(move |this, inside: &bool, _, cx| this.hover_menu_row(n, *inside, cx)))
                    .on_click(cx.listener(move |this, _, window, cx| this.run_menu_action(action, window, cx)))
                    .into_any_element()
            })
            .collect();
        let title = menu.link.display();
        let panel = crate::menu::panel("link-menu", &c)
            .absolute()
            .left(menu.pos.x)
            .top(menu.pos.y)
            .w(px(MENU_WIDTH))
            .child(crate::menu::header(&c).child(title))
            .children(rows);
        Some(
            deferred(
                div()
                    .id("link-menu-backdrop")
                    .absolute()
                    .top_0()
                    .left_0()
                    .size_full()
                    .occlude()
                    .on_any_mouse_down(cx.listener(|this, _, _, cx| {
                        this.preview.link_menu = None;
                        cx.notify();
                    }))
                    .child(crate::motion::appear(panel, "link-menu-appear")),
            )
            .with_priority(2)
            .into_any_element(),
        )
    }

    // ── Prueba de humo ──────────────────────────────────────────────────────

    /// `KUNTUR_SMOKE_PREVIEW=ruta[;ruta…]` abre esos archivos en la vista previa al iniciar
    /// (`KUNTUR_SMOKE_PREVIEW_DIFF=1`: en modo diff). `KUNTUR_SMOKE_LINKS=1` subraya los enlaces
    /// de la primera sesión después de sus comandos y abre el menú del primero que sea una ruta.
    pub(super) fn smoke_preview(&mut self, delay: Duration, window: &mut Window, cx: &mut Context<Self>) {
        if let Ok(list) = std::env::var("KUNTUR_SMOKE_PREVIEW") {
            self.config_path = None;
            self.preview.smoke_diff = std::env::var("KUNTUR_SMOKE_PREVIEW_DIFF").is_ok();
            let base = std::env::current_dir().unwrap_or_default();
            for p in list.split(';').filter(|p| !p.trim().is_empty()) {
                self.open_preview(base.join(p.trim()), None, window, cx);
            }
            if std::env::var_os("KUNTUR_SMOKE_PREVIEW_EDITOR").is_some() {
                Self::smoke_editor(delay, window, cx);
            }
        }
        // `KUNTUR_SMOKE_SEARCH=texto`: abre "Buscar en la salida" en la primera sesión con ese texto.
        if let Ok(query) = std::env::var("KUNTUR_SMOKE_SEARCH") {
            cx.spawn_in(window, async move |this, cx| {
                cx.background_executor().timer(delay).await;
                let _ = this.update_in(cx, |w, _window, cx| {
                    if let Some(first) = w.sessions.iter().next().map(|e| e.value.view.clone()) {
                        first.update(cx, |v, cx| v.smoke_search(&query, cx));
                    }
                });
            })
            .detach();
        }
        // `KUNTUR_SMOKE_BLOCK_MENU=1`: menú del último comando de la primera sesión.
        if std::env::var("KUNTUR_SMOKE_BLOCK_MENU").is_ok() {
            cx.spawn_in(window, async move |this, cx| {
                cx.background_executor().timer(delay).await;
                let _ = this.update_in(cx, |w, window, cx| {
                    if let Some(first) = w.sessions.iter().next().map(|e| e.value.view.clone()) {
                        first.update(cx, |v, cx| v.smoke_block_menu(window, cx));
                    }
                });
            })
            .detach();
        }
        // `KUNTUR_SMOKE_BLOCK_HOVER=1`: el mouse "sobre" el último comando de la primera sesión
        // (barra de acciones del bloque).
        if std::env::var("KUNTUR_SMOKE_BLOCK_HOVER").is_ok() {
            cx.spawn_in(window, async move |this, cx| {
                cx.background_executor().timer(delay).await;
                let _ = this.update_in(cx, |w, window, cx| {
                    if let Some(first) = w.sessions.iter().next().map(|e| e.value.view.clone()) {
                        first.update(cx, |v, cx| v.smoke_block_hover(window, cx));
                    }
                });
            })
            .detach();
        }
        // `KUNTUR_SMOKE_FOLD=1`: pliega el primer comando con salida de la primera sesión.
        if std::env::var("KUNTUR_SMOKE_FOLD").is_ok() {
            cx.spawn_in(window, async move |this, cx| {
                cx.background_executor().timer(delay).await;
                let _ = this.update_in(cx, |w, _window, cx| {
                    if let Some(first) = w.sessions.iter().next().map(|e| e.value.view.clone()) {
                        first.update(cx, TerminalView::smoke_fold);
                    }
                });
            })
            .detach();
        }
        if std::env::var("KUNTUR_SMOKE_LINKS").is_ok() {
            cx.spawn_in(window, async move |this, cx| {
                cx.background_executor().timer(delay).await;
                let _ = this.update_in(cx, |w, window, cx| {
                    if let Some(first) = w.sessions.iter().next().map(|e| e.value.view.clone()) {
                        first.update(cx, |v, cx| v.smoke_links(window, cx));
                    }
                });
            })
            .detach();
        }
    }
}

fn human_size(bytes: u64) -> String {
    match bytes {
        b if b >= 1024 * 1024 => format!("{:.1} MB", b as f64 / (1024.0 * 1024.0)),
        b if b >= 1024 => format!("{:.1} KB", b as f64 / 1024.0),
        b => format!("{b} bytes"),
    }
}

/// Opciones del menú de un enlace, en orden (las mismas para el mouse y el teclado).
fn link_menu_items(link: &Link) -> Vec<(MenuAction, IconName, &'static str)> {
    match link {
        Link::Url(_) => vec![
            (MenuAction::Preview, IconName::Eye, "Ver en Kuntur"),
            (MenuAction::OpenUrl, IconName::Globe, "Abrir en el navegador"),
            (MenuAction::Copy, IconName::Copy, "Copiar URL"),
        ],
        Link::File { path, .. } if path.is_dir() => vec![
            (MenuAction::OpenWithSystem, IconName::FolderOpen, "Abrir carpeta"),
            (MenuAction::Copy, IconName::Copy, "Copiar ruta"),
        ],
        Link::File { .. } => vec![
            (MenuAction::Preview, IconName::Eye, "Vista previa"),
            (
                MenuAction::OpenWithSystem,
                IconName::ExternalLink,
                "Abrir con su programa",
            ),
            (MenuAction::Reveal, IconName::FolderOpen, "Mostrar en carpeta"),
            (MenuAction::Copy, IconName::Copy, "Copiar ruta"),
        ],
    }
}

#[cfg(test)]
mod tests {
    // Sin `super::*`: GPUI exporta su propio atributo `test`, que taparía el de Rust.
    use super::{DEFAULT_RATIO, MAX_RATIO, MIN_RATIO, Path, human_size, image_format, ratio_for_pointer};
    use gpui_kit::ImageFormat;

    #[test]
    fn proporcion_del_separador() {
        // Área de 1000 px desde x=100: el mouse en 600 deja la vista previa con la mitad.
        assert!((ratio_for_pointer(100.0, 1000.0, 600.0) - 0.5).abs() < 1e-6);
        // Límites.
        assert_eq!(ratio_for_pointer(0.0, 1000.0, 990.0), MIN_RATIO);
        assert_eq!(ratio_for_pointer(0.0, 1000.0, 10.0), MAX_RATIO);
        // Valores rotos.
        assert_eq!(ratio_for_pointer(0.0, 0.0, 10.0), DEFAULT_RATIO);
        assert_eq!(ratio_for_pointer(0.0, 1000.0, f32::NAN), DEFAULT_RATIO);
    }

    #[test]
    fn tamanos_legibles() {
        assert_eq!(human_size(512), "512 bytes");
        assert_eq!(human_size(2048), "2.0 KB");
        assert_eq!(human_size(3 * 1024 * 1024), "3.0 MB");
    }

    #[test]
    fn formato_de_imagen_por_extension() {
        assert_eq!(image_format(Path::new("a.PNG")), Some(ImageFormat::Png));
        assert_eq!(image_format(Path::new("a.svg")), Some(ImageFormat::Svg));
        assert_eq!(image_format(Path::new("a.txt")), None);
    }
}

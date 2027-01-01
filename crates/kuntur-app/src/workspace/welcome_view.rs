//! Inicio de una sesión nueva (Ronda 2, propuesta 10; rediseñado en la 0.9.0): sobre la terminal
//! principal de una pestaña recién abierta, un cuadro para escribirle un encargo a un agente en una
//! carpeta, cuatro accesos (terminal en una carpeta, abrir un agente, SSH y bases de datos) y los
//! últimos chats para seguir donde quedaron. "Nueva terminal" muestra las carpetas favoritas y las
//! recientes (clic = `cd` en esa sesión, Ctrl+clic = pestaña nueva en esa carpeta, Alt+1…9 = las
//! primeras nueve con el teclado; la estrella la marca o desmarca como favorita).
//!
//! No toma el teclado: la terminal lo sigue teniendo hasta que se hace clic en el cuadro. Se va en
//! cuanto el usuario escribe algo en la terminal (cualquier tecla que no sea un atajo de Kuntur), con
//! Esc, al correr un comando o un programa en la sesión, o al apagarla en Configuración (`bienvenida =
//! false`). Se muestra también al arrancar, en las sesiones locales restauradas; no en las remotas ni
//! en la acoplada. La lógica pura está en `crate::welcome`.

use std::path::Path;

use gpui_kit::component::input::{Enter, Escape, Textarea, TextareaState};
use kuntur_agents::{AgentDef, prompt_args};
use kuntur_usage::store::RecentChat;

use super::*;
use crate::i18n::{T, t};
use crate::welcome::{self, KeyEffect};

/// Carpeta reciente ya resuelta (nombre, rama de git) para dibujarla.
#[derive(Clone, Debug)]
struct RecentFolder {
    path: String,
    name: String,
    branch: Option<String>,
}

/// Bienvenida de una sesión. `folders` (las favoritas y las recientes que existen, ya ordenadas) es
/// `None` mientras se leen en segundo plano; cuáles son favoritas se decide al dibujar, con los
/// ajustes del momento (así la estrella se ve al instante).
struct Card {
    folders: Option<Vec<RecentFolder>>,
    /// El encargo que se escribe.
    input: Entity<TextareaState>,
    /// Agente y carpeta elegidos para el encargo (sin elegir: el primero instalado y la actual).
    agent: Option<String>,
    folder: Option<String>,
    section: Section,
}

/// Lo que se ve bajo los accesos.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Section {
    /// "Seguir donde quedaste".
    #[default]
    Chats,
    /// Carpetas para ir a una.
    Folders,
    /// Agentes y plantillas para abrir.
    Agents,
    /// Elegir la carpeta o el agente del encargo.
    PickFolder,
    PickAgent,
}

/// Sesiones con la bienvenida a la vista.
#[derive(Default)]
pub(super) struct WelcomeState {
    cards: HashMap<u64, Card>,
    /// Últimos chats; los mismos para todas las sesiones.
    chats: Vec<RecentChat>,
    chats_at: Option<Instant>,
}

const PANEL_WIDTH: f32 = 374.;
/// Ancho del cuadro y de lo que va debajo.
const WIDTH: f32 = 760.;
/// Chats que se ofrecen como mucho.
const MAX_CHATS: u32 = 4;
/// Los chats recientes se vuelven a leer pasado este tiempo.
const CHATS_REFRESH: Duration = Duration::from_secs(30);

/// Chats de muestra para las pruebas de humo: nunca se ve el historial real.
fn sample_chats(now: i64) -> Vec<RecentChat> {
    [
        (
            AgentKind::ClaudeCode,
            "Corregir el total con descuento",
            "C:/proyectos/api-pagos",
            240,
        ),
        (
            AgentKind::Codex,
            "Agregar el pago con tarjeta",
            "C:/proyectos/tienda-web",
            3_700,
        ),
        (
            AgentKind::OpenCode,
            "Reporte mensual en PDF",
            "C:/proyectos/informes",
            90_000,
        ),
    ]
    .map(|(agent, title, project, ago)| RecentChat {
        agent,
        session_id: "muestra".into(),
        title: title.into(),
        project: Some(project.into()),
        last_ts: now - ago,
    })
    .into()
}

impl Workspace {
    /// Sesión nueva pedida por el usuario ("+", Ctrl+Shift+T, la paleta, el menú de shells): con
    /// bienvenida. Las que abre Kuntur para otra cosa (lanzar un agente, abrir una carpeta) no la
    /// muestran.
    pub(super) fn new_session_welcome(&mut self, shell: Option<String>, window: &mut Window, cx: &mut Context<Self>) {
        self.new_session_with(shell, window, cx);
        if let Some(id) = self.sessions.active_id() {
            self.open_welcome(id, window, cx);
        }
    }

    /// Muestra la bienvenida en la sesión `id` (si está activada y la sesión es local) y lee las
    /// carpetas recientes fuera del hilo de la UI (comprobar que existen toca el disco).
    pub(super) fn open_welcome(&mut self, id: u64, window: &mut Window, cx: &mut Context<Self>) {
        if !self.settings.bienvenida || self.sessions.get(id).is_none_or(|e| e.value.remote.is_some()) {
            return;
        }
        let input = cx.new(|cx| {
            TextareaState::new(window, cx)
                .auto_grow(2, 6)
                .placeholder(t(T::WelcomeAsk))
        });
        self.welcome.cards.insert(
            id,
            Card {
                folders: None,
                input,
                agent: None,
                folder: None,
                section: Section::default(),
            },
        );
        self.load_recent_chats(cx);
        let home = self.home.clone();
        let favorites = self.settings.favorite_folders.clone();
        let recents = self.settings.recent_folders.clone();
        cx.spawn(async move |this, cx| {
            let folders = cx
                .background_executor()
                .spawn(async move { recent_folders(&favorites, &recents, home.as_deref()) })
                .await;
            let _ = this.update(cx, |w, cx| {
                if let Some(card) = w.welcome.cards.get_mut(&id) {
                    // Estado de git de cada carpeta (en segundo plano; se ve cuando llega).
                    let paths: Vec<String> = folders.iter().map(|f| f.path.clone()).collect();
                    card.folders = Some(folders);
                    w.git_request(paths, cx);
                    cx.notify();
                }
            });
        })
        .detach();
        cx.notify();
    }

    /// Lee los últimos chats de la base de uso (lo que ya se importó) fuera del hilo de la interfaz.
    fn load_recent_chats(&mut self, cx: &mut Context<Self>) {
        if self.welcome.chats_at.is_some_and(|at| at.elapsed() < CHATS_REFRESH) {
            return;
        }
        self.welcome.chats_at = Some(Instant::now());
        if crate::monitor::in_smoke_test() {
            self.welcome.chats = sample_chats(now_secs_i64());
            return;
        }
        cx.spawn(async move |this, cx| {
            let chats = cx
                .background_executor()
                .spawn(async { usage_view::recent_chats(MAX_CHATS) })
                .await;
            let _ = this.update(cx, |w, cx| {
                w.welcome.chats = chats;
                cx.notify();
            });
        })
        .detach();
    }

    /// ¿La sesión tiene la bienvenida a la vista?
    pub(super) fn welcome_visible(&self, id: u64) -> bool {
        self.settings.bienvenida && self.welcome.cards.contains_key(&id)
    }

    /// Cierra la bienvenida de la sesión. `true` si estaba a la vista.
    pub(super) fn dismiss_welcome(&mut self, id: u64, cx: &mut Context<Self>) -> bool {
        let had = self.welcome.cards.remove(&id).is_some();
        if had {
            cx.notify();
        }
        had
    }

    /// Tecla con la bienvenida de la sesión activa a la vista y su terminal (principal o acoplada)
    /// con el teclado: Esc la cierra (y no sigue al shell); escribir la cierra y la tecla sigue a la
    /// terminal; los atajos de Kuntur la dejan. `true` si la tecla ya se usó.
    pub(super) fn welcome_key(&mut self, ev: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let Some(id) = self
            .sessions
            .active_id()
            .filter(|id| self.welcome.cards.contains_key(id))
        else {
            return false;
        };
        let terminal_has_keyboard = self.focus_target(id).is_some_and(|v| v.read(cx).is_focused(window));
        if !terminal_has_keyboard {
            return false;
        }
        let m = ev.keystroke.modifiers;
        if m.platform {
            return false;
        }
        match welcome::key_effect(
            &ev.keystroke.key,
            kuntur_term::Mods {
                ctrl: m.control,
                alt: m.alt,
                shift: m.shift,
            },
        ) {
            KeyEffect::Close => self.dismiss_welcome(id, cx),
            KeyEffect::Dismiss => {
                self.dismiss_welcome(id, cx);
                false
            }
            KeyEffect::Keep => false,
            KeyEffect::Open(n) => {
                let path = self
                    .welcome
                    .cards
                    .get(&id)
                    .and_then(|card| self.welcome_folder_order(card).into_iter().nth(n))
                    .map(|f| f.path.clone());
                match path {
                    Some(path) => {
                        self.welcome_cd(id, &path, window, cx);
                        true
                    }
                    // Sin carpeta con ese número: la tecla sigue al shell y la bienvenida se queda.
                    None => false,
                }
            }
        }
    }

    /// En cada lectura del monitor: se va la bienvenida de las sesiones cerradas, de las que ya
    /// corrieron un comando (por ejemplo, uno pegado con el mouse o mandado desde la paleta) o tienen
    /// un programa corriendo, y de todas si se apagó en Configuración.
    pub(super) fn prune_welcome(&mut self, cx: &mut Context<Self>) {
        if self.welcome.cards.is_empty() {
            return;
        }
        let enabled = self.settings.bienvenida;
        let gone: Vec<u64> =
            self.welcome
                .cards
                .keys()
                .copied()
                .filter(|&id| {
                    !enabled
                        || self.busy.contains(&(id, false))
                        || self.sessions.get(id).is_none_or(|e| {
                            e.value.remote.is_some() || e.value.view.read(cx).last_block_text().is_some()
                        })
                })
                .collect();
        for id in gone {
            self.dismiss_welcome(id, cx);
        }
    }

    /// Clic en una carpeta reciente: `cd` en la terminal principal de la sesión (con Enter, como si
    /// se escribiera) y la terminal recupera el teclado.
    fn welcome_cd(&mut self, id: u64, path: &str, window: &mut Window, cx: &mut Context<Self>) {
        self.dismiss_welcome(id, cx);
        let Some(e) = self.sessions.get(id) else { return };
        let shell = kuntur_agents::ShellFlavor::from_program(e.value.shell.as_deref());
        e.value
            .view
            .read(cx)
            .send_line(welcome::cd_line(path, shell), Duration::ZERO);
        self.focus_active(window, cx);
    }

    /// Ctrl+clic en una carpeta: sesión nueva en ella (la de la bienvenida queda como estaba).
    fn welcome_open_new(&mut self, id: u64, path: &str, window: &mut Window, cx: &mut Context<Self>) {
        self.dismiss_welcome(id, cx);
        let previous = self.exact.next_session_dir.replace(std::path::PathBuf::from(path));
        self.new_session(window, cx);
        self.exact.next_session_dir = previous;
    }

    /// Favoritas (en el orden de los ajustes; una recién marcada va al final) y recientes que no lo
    /// son (como mucho [`welcome::MAX_FOLDERS`]).
    fn welcome_folder_lists<'a>(&self, card: &'a Card) -> (Vec<&'a RecentFolder>, Vec<&'a RecentFolder>) {
        let Some(folders) = &card.folders else {
            return (Vec::new(), Vec::new());
        };
        let favorites = &self.settings.favorite_folders;
        // Fase 3: en una ventana baja, menos carpetas (ver `crate::fit::welcome_fit`).
        let max = self.welcome_fit().max_folders;
        let favs = favorites
            .iter()
            .filter_map(|p| {
                folders
                    .iter()
                    .find(|f| welcome::is_favorite(std::slice::from_ref(p), &f.path))
            })
            .take(max)
            .collect();
        let recents = folders
            .iter()
            .filter(|f| !welcome::is_favorite(favorites, &f.path))
            .take(max)
            .collect();
        (favs, recents)
    }

    /// Carpetas en el orden en que se numeran (Alt+1…9): primero las favoritas.
    fn welcome_folder_order<'a>(&self, card: &'a Card) -> Vec<&'a RecentFolder> {
        let (mut favs, recents) = self.welcome_folder_lists(card);
        favs.extend(recents);
        favs
    }

    /// Clic en un agente: se abre como desde el panel de agentes (en la terminal con el teclado).
    fn welcome_launch(&mut self, id: u64, agent: &str, window: &mut Window, cx: &mut Context<Self>) {
        self.dismiss_welcome(id, cx);
        self.launch_agent(agent, window, cx);
    }

    /// Abre `agent` en la terminal de la sesión, antes yendo a `dir` si es otra carpeta que existe.
    fn welcome_run(
        &mut self,
        id: u64,
        dir: Option<&str>,
        agent: &AgentDef,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.dismiss_welcome(id, cx);
        let Some(e) = self.sessions.get(id) else { return };
        let (view, shell) = (
            e.value.view.clone(),
            ShellFlavor::from_program(e.value.shell.as_deref()),
        );
        let here = view.read(cx).cwd();
        if let Some(dir) = dir.filter(|d| here.as_deref() != Some(Path::new(d)) && Path::new(d).is_dir()) {
            view.read(cx).send_line(welcome::cd_line(dir, shell), Duration::ZERO);
        }
        let line = self.agent_launch_line(id, agent, shell, cx);
        view.read(cx).send_line(line, Duration::from_millis(150));
        // Hasta la próxima lectura, la terminal cuenta como ocupada (un segundo clic no escribe encima).
        self.busy.insert((id, false));
        self.focus_active(window, cx);
        cx.notify();
    }

    /// Agentes instalados que se pueden abrir con un encargo ya escrito.
    pub(super) fn prompt_agents(&self) -> impl Iterator<Item = &AgentDef> {
        self.installed
            .iter()
            .filter(|id| prompt_args(id, "x").is_some())
            .filter_map(|id| self.catalog.get(id))
    }

    /// El agente del encargo: el elegido o el primero instalado.
    fn composer_agent(&self, card: &Card) -> Option<&AgentDef> {
        let chosen = card.agent.as_deref();
        self.prompt_agents()
            .find(|a| Some(a.id.as_str()) == chosen)
            .or_else(|| self.prompt_agents().next())
    }

    /// Enter o la flecha: abre el agente con lo escrito (sin texto, solo lo abre).
    fn welcome_submit(&mut self, id: u64, window: &mut Window, cx: &mut Context<Self>) {
        let Some(card) = self.welcome.cards.get(&id) else {
            return;
        };
        let Some(mut agent) = self.composer_agent(card).cloned() else {
            return;
        };
        let text = card.input.read(cx).value().to_string();
        let folder = card.folder.clone();
        agent.args.extend(prompt_args(&agent.id, &text).unwrap_or_default());
        self.welcome_run(id, folder.as_deref(), &agent, window, cx);
    }

    /// Clic en un chat reciente: se reanuda en esta misma sesión, en su carpeta.
    fn welcome_resume(&mut self, id: u64, chat: &RecentChat, window: &mut Window, cx: &mut Context<Self>) {
        let Some((agent_id, args)) = usage_view::resume_args(chat.agent, &chat.session_id) else {
            return;
        };
        let installed = self.installed.iter().any(|a| a == agent_id);
        let Some(mut agent) = self.catalog.get(agent_id).cloned().filter(|_| installed) else {
            self.show_notice(format!("{}: {}", chat.agent.name(), t(T::UsageNotInstalled)), cx);
            return;
        };
        agent.args.extend(args);
        if agent_id == "claude" {
            self.note_resumed_chat(id, &chat.session_id, cx);
        }
        self.welcome_run(id, chat.project.as_deref(), &agent, window, cx);
    }

    /// Muestra `section` bajo los accesos (otra vez el mismo botón vuelve a los chats).
    fn welcome_show(&mut self, id: u64, section: Section, cx: &mut Context<Self>) {
        if let Some(card) = self.welcome.cards.get_mut(&id) {
            card.section = if card.section == section {
                Section::Chats
            } else {
                section
            };
            cx.notify();
        }
    }

    /// El inicio sobre la terminal principal de la sesión `id`, si se ve.
    pub(super) fn render_welcome(&self, id: u64, cx: &mut Context<Self>) -> Option<AnyElement> {
        if !self.settings.bienvenida {
            return None;
        }
        let card = self.welcome.cards.get(&id)?;
        let c = &self.colors;
        let roomy = self.welcome_fit().max_folders >= welcome::MAX_FOLDERS;
        let header = v_flex()
            .max_w_full()
            .items_center()
            .gap(px(10.))
            // Identidad, si hay alto de sobra.
            .when(roomy, |this| {
                this.child(
                    img(super::title_bar::LOGO.clone())
                        .size(px(50.))
                        .rounded(px(12.))
                        .shadow(crate::motion::popover_shadow(c.light)),
                )
            })
            .child(
                div()
                    .text_size(px(24.))
                    .font_weight(FontWeight::BOLD)
                    .child(t(T::WelcomeTitle)),
            );
        let below = match card.section {
            Section::Chats => self.welcome_chats(id, card, cx),
            Section::Folders => welcome_columns(self.welcome_folders(id, card, cx)),
            Section::Agents => welcome_columns(vec![
                self.welcome_agents(id, cx).children(self.welcome_templates(id, cx)),
            ]),
            Section::PickFolder => welcome_columns(vec![self.welcome_pick_folder(id, card, cx)]),
            Section::PickAgent => welcome_columns(vec![self.welcome_pick_agent(id, cx)]),
        };
        let content = v_flex()
            .id(("welcome", id))
            .w_full()
            // Fase 3: centrada si entra; si no, desde arriba y se desplaza (nada se corta).
            .my_auto()
            .flex_shrink_0()
            .max_w(px(WIDTH))
            .gap(px(if roomy { 18. } else { 12. }))
            // Los clics en la tarjeta no empiezan una selección en la terminal de abajo.
            .occlude()
            .child(header)
            // Mejora 7 (2026-12): "Reanudar Claude Code (chat de hace 2 h)".
            .children(
                self.render_resume_offers(id, cx)
                    .map(|o| h_flex().justify_center().child(o)),
            )
            .child(self.welcome_composer(id, card, cx))
            .child(self.welcome_tiles(id, card, cx))
            .child(below)
            .child(self.welcome_hint(cx));
        Some(
            div()
                .id(("welcome-scroll", id))
                .absolute()
                .inset_0()
                .flex()
                .flex_col()
                .items_center()
                // Arriba deja libre la línea del prompt.
                .pt(px(44.))
                .px(px(20.))
                .pb(px(16.))
                .overflow_y_scroll()
                .child(crate::motion::appear(content, ("welcome-in", id)))
                .into_any_element(),
        )
    }

    /// El cuadro del encargo: texto, agente, carpeta y enviar.
    fn welcome_composer(&self, id: u64, card: &Card, cx: &mut Context<Self>) -> AnyElement {
        let c = &self.colors;
        let Some(agent) = self.composer_agent(card) else {
            return div().into_any_element();
        };
        let folder = card.folder.as_deref().map_or_else(
            || self.folder_of(id, false, cx).unwrap_or_else(|| "~".into()),
            welcome::folder_name,
        );
        let chip = |name: &'static str, mark: AnyElement, label: String, section: Section, cx: &mut Context<Self>| {
            let hover = c.hover;
            h_flex()
                .id(name)
                .h(px(28.))
                .px(px(10.))
                .gap(px(7.))
                .items_center()
                .rounded(px(8.))
                .border_1()
                .border_color(if card.section == section { c.accent } else { c.border })
                .cursor_pointer()
                .hover(move |s| s.bg(hover))
                .on_click(cx.listener(move |this, _, _, cx| this.welcome_show(id, section, cx)))
                .child(mark)
                .child(ellipsis(label).max_w(px(200.)).font_weight(FontWeight::MEDIUM))
                .child(Icon::new(IconName::ChevronDown).size(px(12.)).text_color(c.muted))
        };
        let agent_chip = chip(
            "welcome-agent-chip",
            self.agent_mark(&agent.id, 14.),
            agent.name.clone(),
            Section::PickAgent,
            cx,
        );
        let folder_icon = Icon::new(IconName::Folder).size(px(14.)).text_color(c.muted);
        let folder_chip = chip(
            "welcome-folder-chip",
            folder_icon.into_any_element(),
            folder,
            Section::PickFolder,
            cx,
        );
        v_flex()
            .id("welcome-composer")
            .w_full()
            .p(px(14.))
            .gap(px(10.))
            .rounded(px(14.))
            .bg(c.card)
            .border_1()
            .border_color(c.border)
            .text_color(c.text)
            // Enter envía y Mayús+Enter baja de línea; Esc devuelve el teclado a la terminal.
            .capture_action(cx.listener(move |this, a: &Enter, window, cx| {
                if !a.shift {
                    cx.stop_propagation();
                    this.welcome_submit(id, window, cx);
                }
            }))
            .capture_action(cx.listener(move |this, _: &Escape, window, cx| {
                cx.stop_propagation();
                this.dismiss_welcome(id, cx);
                this.focus_active(window, cx);
            }))
            .child(
                div()
                    .text_size(px(13.5))
                    .child(Textarea::new(&card.input).appearance(false)),
            )
            .child(
                h_flex()
                    .gap(px(8.))
                    .items_center()
                    .text_size(px(12.5))
                    .child(agent_chip)
                    .child(folder_chip)
                    .child(div().flex_1())
                    .child(
                        div()
                            .id("welcome-send")
                            .size(px(32.))
                            .flex_shrink_0()
                            .flex()
                            .items_center()
                            .justify_center()
                            .rounded_full()
                            .bg(c.accent)
                            .cursor_pointer()
                            .hover(|s| s.opacity(0.88))
                            .tooltip(|window, cx| Tooltip::new(t(T::WelcomeSend)).build(window, cx))
                            .on_click(cx.listener(move |this, _, window, cx| this.welcome_submit(id, window, cx)))
                            .child(Icon::new(IconName::ArrowUp).size(px(16.)).text_color(c.on_accent)),
                    ),
            )
            .into_any_element()
    }

    /// Los cuatro accesos.
    fn welcome_tiles(&self, id: u64, card: &Card, cx: &mut Context<Self>) -> Div {
        let c = &self.colors;
        let (hover, accent, muted) = (c.hover, c.accent, c.muted);
        let tile = |name: &'static str, icon: IconName, color: Hsla, title: T, hint: T, on: bool| {
            v_flex()
                .id(name)
                .flex_1()
                .min_w_0()
                .p(px(14.))
                .gap(px(8.))
                .rounded(px(12.))
                .bg(c.card)
                .border_1()
                .border_color(if on { accent } else { c.border })
                .cursor_pointer()
                .hover(move |s| s.bg(hover))
                .child(
                    h_flex()
                        .justify_between()
                        .child(Icon::new(icon).size(px(17.)).text_color(color))
                        .child(Icon::new(IconName::ArrowUpRight).size(px(13.)).text_color(muted)),
                )
                .child(
                    v_flex()
                        .gap(px(2.))
                        .child(ellipsis(t(title)).font_weight(FontWeight::SEMIBOLD))
                        .child(ellipsis(t(hint)).text_size(px(12.)).text_color(muted)),
                )
        };
        h_flex()
            .w_full()
            .items_stretch()
            .gap(px(12.))
            .child(
                tile(
                    "welcome-terminal",
                    IconName::SquareTerminal,
                    c.accent,
                    T::WelcomeTileTerminal,
                    T::WelcomeTileTerminalHint,
                    card.section == Section::Folders,
                )
                .on_click(cx.listener(move |this, _, _, cx| this.welcome_show(id, Section::Folders, cx))),
            )
            .child(
                tile(
                    "welcome-open-agent",
                    IconName::Bot,
                    c.accent,
                    T::WelcomeTileAgent,
                    T::WelcomeTileAgentHint,
                    card.section == Section::Agents,
                )
                .on_click(cx.listener(move |this, _, _, cx| this.welcome_show(id, Section::Agents, cx))),
            )
            .child(
                tile(
                    "welcome-ssh",
                    IconName::Server,
                    c.ok,
                    T::WelcomeTileSsh,
                    T::WelcomeTileSshHint,
                    false,
                )
                .on_click(cx.listener(|this, _, window, cx| this.open_connections(window, cx))),
            )
            .child(
                tile(
                    "welcome-database",
                    IconName::Database,
                    c.warn,
                    T::WelcomeTileDb,
                    T::WelcomeTileDbHint,
                    false,
                )
                .on_click(cx.listener(|this, _, window, cx| this.toggle_database(window, cx))),
            )
    }

    /// "Seguir donde quedaste"; sin chats, las carpetas.
    fn welcome_chats(&self, id: u64, card: &Card, cx: &mut Context<Self>) -> Div {
        let c = &self.colors;
        let (hover, text) = (c.hover, c.text);
        let now = now_secs();
        let lang = crate::i18n::current();
        let chats: Vec<&RecentChat> = self
            .welcome
            .chats
            .iter()
            .filter(|chat| usage_view::resume_args(chat.agent, &chat.session_id).is_some())
            .collect();
        if chats.is_empty() {
            return welcome_columns(self.welcome_folders(id, card, cx));
        }
        let rows = chats.into_iter().enumerate().map(|(i, chat)| {
            let open = chat.clone();
            let mark = self.catalog.by_usage(chat.agent).map(|a| self.agent_mark(&a.id, 16.));
            let age = crate::agent_resume::age_label(now, u64::try_from(chat.last_ts).unwrap_or(0), lang);
            h_flex()
                .id(("welcome-chat", i))
                .h(px(36.))
                .px(px(10.))
                .gap(px(10.))
                .items_center()
                .rounded(px(8.))
                .cursor_pointer()
                .hover(move |s| s.bg(hover))
                .on_click(cx.listener(move |this, _, window, cx| this.welcome_resume(id, &open, window, cx)))
                .children(mark)
                .children(chat.project.as_deref().map(|p| {
                    ellipsis(welcome::folder_name(p))
                        .flex_shrink_0()
                        .max_w(px(200.))
                        .font_weight(FontWeight::SEMIBOLD)
                }))
                .child(ellipsis(chat.title.clone()).flex_1().text_color(c.muted))
                .child(div().flex_shrink_0().text_size(px(12.)).text_color(c.muted).child(age))
        });
        v_flex()
            .w_full()
            .gap(px(2.))
            .child(
                h_flex()
                    .px(px(10.))
                    .pb(px(4.))
                    .justify_between()
                    .text_size(px(12.))
                    .text_color(c.muted)
                    .child(t(T::WelcomeContinue))
                    .child(
                        div()
                            .id("welcome-search-chats")
                            .cursor_pointer()
                            .hover(move |s| s.text_color(text))
                            .on_click(cx.listener(|this, _, window, cx| this.open_chat_search(window, cx)))
                            .child(t(T::ChatsAll)),
                    ),
            )
            .children(rows)
    }

    /// Elegir la carpeta del encargo.
    fn welcome_pick_folder(&self, id: u64, card: &Card, cx: &mut Context<Self>) -> Div {
        let c = &self.colors;
        let hover = c.hover;
        let folders = self.welcome_folder_order(card);
        let empty = folders.is_empty();
        welcome_panel(c, t(T::WelcomePickFolder))
            .when(empty, |d| d.child(welcome_empty(c, t(T::WelcomeNoRecent))))
            .children(folders.into_iter().enumerate().map(|(i, f)| {
                let path = f.path.clone();
                let tip = SharedString::from(f.path.clone());
                h_flex()
                    .id(("welcome-pick-folder", i))
                    .h(px(32.))
                    .px(px(8.))
                    .gap(px(10.))
                    .items_center()
                    .rounded(px(7.))
                    .cursor_pointer()
                    .hover(move |s| s.bg(hover))
                    .tooltip(move |window, cx| Tooltip::new(tip.clone()).build(window, cx))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if let Some(card) = this.welcome.cards.get_mut(&id) {
                            card.folder = Some(path.clone());
                            card.section = Section::Chats;
                            cx.notify();
                        }
                    }))
                    .child(
                        Icon::new(IconName::Folder)
                            .size(px(15.))
                            .text_color(self.folder_color(&f.path)),
                    )
                    .child(ellipsis(f.name.clone()).flex_1())
            }))
    }

    /// Elegir el agente del encargo.
    fn welcome_pick_agent(&self, id: u64, cx: &mut Context<Self>) -> Div {
        let c = &self.colors;
        let hover = c.hover;
        welcome_panel(c, t(T::WelcomePickAgent)).children(self.prompt_agents().map(|agent| {
            let pick = agent.id.clone();
            h_flex()
                .id(SharedString::from(format!("welcome-pick-agent-{}", agent.id)))
                .h(px(32.))
                .px(px(8.))
                .gap(px(10.))
                .items_center()
                .rounded(px(7.))
                .cursor_pointer()
                .hover(move |s| s.bg(hover))
                .on_click(cx.listener(move |this, _, _, cx| {
                    if let Some(card) = this.welcome.cards.get_mut(&id) {
                        card.agent = Some(pick.clone());
                        card.section = Section::Chats;
                        cx.notify();
                    }
                }))
                .child(self.agent_mark(&agent.id, 16.))
                .child(ellipsis(agent.name.clone()).flex_1())
        }))
    }

    /// "Empieza a escribir o pulsa Esc y esto se va · Ver todos los atajos".
    fn welcome_hint(&self, cx: &mut Context<Self>) -> Div {
        let c = &self.colors;
        let text = c.text;
        h_flex()
            .w_full()
            .justify_center()
            .gap(px(6.))
            .text_size(px(11.5))
            .text_color(c.muted)
            .child(t(T::WelcomeGoes))
            .child("·")
            .child(
                div()
                    .id("welcome-all-shortcuts")
                    .cursor_pointer()
                    .hover(move |s| s.text_color(text))
                    .on_click(cx.listener(|this, _, window, cx| this.open_shortcuts(window, cx)))
                    .child(t(T::WelcomeAllKeys)),
            )
    }

    /// Columnas de carpetas: "Carpetas favoritas" (solo si hay) y "Carpetas recientes".
    fn welcome_folders(&self, id: u64, card: &Card, cx: &mut Context<Self>) -> Vec<Div> {
        let c = &self.colors;
        if card.folders.is_none() {
            return vec![welcome_panel(c, t(T::WelcomeRecent))];
        }
        let (favs, recents) = self.welcome_folder_lists(card);
        let mut out = Vec::new();
        if !favs.is_empty() {
            out.push(self.welcome_folder_panel(id, T::WelcomeFavorites, &favs, true, 0, cx));
        }
        let recent_panel = if recents.is_empty() {
            welcome_panel(c, t(T::WelcomeRecent)).child(welcome_empty(c, t(T::WelcomeNoRecent)))
        } else {
            self.welcome_folder_panel(id, T::WelcomeRecent, &recents, false, favs.len(), cx)
        };
        out.push(recent_panel);
        out
    }

    /// Una columna de carpetas. `first` numera las filas (ids únicos entre las dos columnas).
    fn welcome_folder_panel(
        &self,
        id: u64,
        title: T,
        folders: &[&RecentFolder],
        favorite: bool,
        first: usize,
        cx: &mut Context<Self>,
    ) -> Div {
        let c = &self.colors;
        let (hover, accent, muted) = (c.hover, c.accent, c.muted);
        let star_tip = if favorite {
            t(T::SideUnfavorite)
        } else {
            t(T::SideFavorite)
        };
        welcome_panel(c, t(title)).children(folders.iter().enumerate().map(|(i, f)| {
            let n = first + i;
            let (path, star_path) = (f.path.clone(), f.path.clone());
            let group: SharedString = format!("welcome-folder-{n}").into();
            // Rama, ● cambios sin confirmar, ↑↓ y +/− líneas (si ya se leyó; ver `git_view.rs`).
            let git = self.git_of(&f.path);
            let branch = git.map_or_else(|| f.branch.clone(), |s| s.branch.clone());
            let tip: SharedString = match self.git_tip(&f.path) {
                Some(summary) => format!("{}\n{summary}\n{}", f.path, t(T::WelcomeCdTip)),
                None => format!("{}\n{}", f.path, t(T::WelcomeCdTip)),
            }
            .into();
            let number = (n < 9).then(|| format!("Alt+{}", n + 1));
            // Debajo del nombre, en chico: la rama y las marcas de git (así el nombre no se corta).
            let marks = git.and_then(|s| self.git_marks(s, super::git_view::MarksPlace::Welcome));
            let subline = (branch.is_some() || marks.is_some()).then(|| {
                h_flex()
                    .min_w_0()
                    .gap(px(6.))
                    .items_center()
                    .children(branch.map(|b| ellipsis(b).text_size(px(11.)).text_color(muted)))
                    .children(marks)
            });
            let tall = subline.is_some();
            h_flex()
                .id(("welcome-folder", n))
                .group(group.clone())
                .h(px(if tall { 42. } else { 34. }))
                .gap(px(10.))
                .px(px(8.))
                .items_center()
                .rounded(px(7.))
                .cursor_pointer()
                .hover(move |s| s.bg(hover))
                .tooltip(move |window, cx| Tooltip::new(tip.clone()).build(window, cx))
                .on_click(cx.listener(move |this, ev: &ClickEvent, window, cx| {
                    if ev.modifiers().control {
                        this.welcome_open_new(id, &path, window, cx);
                    } else {
                        this.welcome_cd(id, &path, window, cx);
                    }
                }))
                .child(
                    Icon::new(IconName::Folder)
                        .size(px(16.))
                        .flex_shrink_0()
                        // Fase 3: el color propio de la carpeta.
                        .text_color(self.folder_color(&f.path)),
                )
                .child(
                    v_flex()
                        .flex_1()
                        .min_w(px(72.))
                        .child(ellipsis(f.name.clone()))
                        .children(subline),
                )
                // El atajo, tenue; se ve fuerte al pasar el mouse.
                .children(number.map(|keys| {
                    div()
                        .flex_shrink_0()
                        .text_size(px(10.5))
                        .text_color(muted)
                        .opacity(0.55)
                        .group_hover(group.clone(), |s| s.opacity(1.))
                        .child(keys)
                }))
                .child(
                    div()
                        .id(("welcome-folder-star", n))
                        .flex_shrink_0()
                        .text_color(if favorite { accent } else { muted })
                        .when(!favorite, |this| this.opacity(0.).group_hover(group, |s| s.opacity(1.)))
                        .hover(move |s| s.text_color(accent))
                        .tooltip(move |window, cx| Tooltip::new(star_tip).build(window, cx))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            cx.stop_propagation();
                            this.toggle_favorite_folder(&star_path, cx);
                        }))
                        .child(Icon::new(IconName::Star).size(px(12.))),
                )
        }))
    }

    fn welcome_agents(&self, id: u64, cx: &mut Context<Self>) -> Div {
        let c = &self.colors;
        let hover = c.hover;
        let panel = welcome_panel(c, t(T::WelcomeAgents));
        let agents: Vec<_> = self
            .installed
            .iter()
            .filter_map(|aid| self.catalog.get(aid))
            .take(welcome::MAX_AGENTS)
            .collect();
        if agents.is_empty() {
            return panel.child(welcome_empty(c, t(T::WelcomeNoAgents)));
        }
        panel.children(agents.into_iter().map(|agent| {
            let launch_id = agent.id.clone();
            h_flex()
                .id(SharedString::from(format!("welcome-agent-{}", agent.id)))
                .h(px(44.))
                .gap(px(10.))
                .px(px(8.))
                .items_center()
                .rounded(px(7.))
                .cursor_pointer()
                .hover(move |s| s.bg(hover))
                .on_click(cx.listener(move |this, _, window, cx| this.welcome_launch(id, &launch_id, window, cx)))
                .child(self.agent_badge(&agent.id, 26., 7.))
                .child(
                    v_flex()
                        .flex_1()
                        .min_w_0()
                        .child(ellipsis(agent.name.clone()).font_weight(FontWeight::MEDIUM))
                        .child(
                            div()
                                .text_size(px(12.))
                                .text_color(c.muted)
                                .child(t(T::WelcomeInstalled)),
                        ),
                )
        }))
    }

    /// Qué entra en la bienvenida con el alto actual (Fase 3): la terminal es la ventana menos la
    /// barra de título, la línea de estado y los márgenes.
    fn welcome_fit(&self) -> crate::fit::WelcomeFit {
        let terminal_h = self.viewport_h - crate::fit::TITLE_BAR - STATUS_LINE - 12.;
        crate::fit::welcome_fit(terminal_h, welcome::MAX_FOLDERS)
    }
}

/// Las favoritas y las recientes (las de la barra lateral y, si no alcanzan, las de la memoria de
/// `cd`), ya con nombre y rama (lee el disco).
fn recent_folders(favorites: &[String], recents: &[String], home: Option<&Path>) -> Vec<RecentFolder> {
    let remembered = crate::terminal_view::ghost::remembered_folders();
    // La sesión nueva arranca en la carpeta personal: no tiene sentido ofrecerla como reciente.
    let home = home.map(|h| h.to_string_lossy().into_owned());
    welcome::welcome_folders(
        favorites,
        recents,
        &remembered,
        home.as_deref(),
        welcome::MAX_FOLDERS,
        |p| Path::new(p).is_dir(),
    )
    .into_iter()
    .map(|path| RecentFolder {
        name: welcome::folder_name(&path),
        branch: welcome::git_branch(Path::new(&path)),
        path,
    })
    .collect()
}

fn welcome_columns(columns: Vec<Div>) -> Div {
    h_flex()
        .w_full()
        .justify_center()
        .items_start()
        .gap(px(12.))
        .children(columns)
}

/// Una columna: tarjeta redondeada con su título chico.
fn welcome_panel(c: &UiColors, title: &'static str) -> Div {
    v_flex()
        .flex_1()
        .min_w_0()
        .max_w(px(PANEL_WIDTH))
        .gap(px(4.))
        .p(px(14.))
        .rounded(px(14.))
        .bg(c.card)
        .border_1()
        .border_color(c.border)
        .child(
            div()
                .px(px(6.))
                .pb(px(6.))
                .text_size(px(11.))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(c.muted)
                .child(title),
        )
}

fn welcome_empty(c: &UiColors, text: &'static str) -> Div {
    div().px(px(6.)).py(px(4.)).text_color(c.muted).child(text)
}

/// Texto de una línea que se corta con "…" si no entra.
fn ellipsis(text: impl Into<SharedString>) -> Div {
    div()
        .min_w_0()
        .whitespace_nowrap()
        .overflow_hidden()
        .text_ellipsis()
        .child(text.into())
}

//! Bienvenida en una sesión nueva (Ronda 2, propuesta 10): una tarjeta discreta sobre la terminal
//! principal de una pestaña recién abierta con las carpetas favoritas y las recientes, cada grupo en
//! su columna (clic = `cd` en esa sesión, Ctrl+clic = pestaña nueva en esa carpeta, Alt+1…9 = las
//! primeras nueve con el teclado; la estrella la marca o desmarca como favorita), los agentes
//! instalados (clic = abrirlo, como desde el panel) y algunos atajos.
//!
//! No toma el teclado: la terminal lo sigue teniendo. Se va en cuanto el usuario escribe algo
//! (cualquier tecla que no sea un atajo de Kuntur), con Esc, al correr un comando o un programa en la
//! sesión, o al apagarla en Configuración (`bienvenida = false`). Se muestra también al arrancar, en
//! las sesiones locales restauradas; no en las remotas ni en la acoplada. La lógica pura está en `crate::welcome`.

use std::path::Path;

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
#[derive(Default)]
struct Card {
    folders: Option<Vec<RecentFolder>>,
}

/// Sesiones con la bienvenida a la vista.
#[derive(Default)]
pub(super) struct WelcomeState {
    cards: HashMap<u64, Card>,
}

const PANEL_WIDTH: f32 = 280.;

impl Workspace {
    /// Sesión nueva pedida por el usuario ("+", Ctrl+Shift+T, la paleta, el menú de shells): con
    /// bienvenida. Las que abre Kuntur para otra cosa (lanzar un agente, abrir una carpeta) no la
    /// muestran.
    pub(super) fn new_session_welcome(&mut self, shell: Option<String>, window: &mut Window, cx: &mut Context<Self>) {
        self.new_session_with(shell, window, cx);
        if let Some(id) = self.sessions.active_id() {
            self.open_welcome(id, cx);
        }
    }

    /// Muestra la bienvenida en la sesión `id` (si está activada y la sesión es local) y lee las
    /// carpetas recientes fuera del hilo de la UI (comprobar que existen toca el disco).
    pub(super) fn open_welcome(&mut self, id: u64, cx: &mut Context<Self>) {
        if !self.settings.bienvenida || self.sessions.get(id).is_none_or(|e| e.value.remote.is_some()) {
            return;
        }
        self.welcome.cards.insert(id, Card::default());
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

    /// La tarjeta sobre la terminal principal de la sesión `id`, si tiene bienvenida.
    pub(super) fn render_welcome(&self, id: u64, cx: &mut Context<Self>) -> Option<AnyElement> {
        if !self.settings.bienvenida {
            return None;
        }
        let card = self.welcome.cards.get(&id)?;
        let entry = self.sessions.get(id)?;
        let c = &self.colors;
        let shell = crate::sessions::shell_label(entry.value.shell.as_deref());
        let cwd = entry
            .value
            .view
            .read(cx)
            .cwd()
            .map(|p| kuntur_files::display_path(&p, self.home.as_deref()));
        let subtitle = match cwd {
            Some(cwd) => format!("{shell} · {} {cwd} · {}", t(T::WelcomeIn), t(T::WelcomeGoes)),
            None => format!("{shell} · {}", t(T::WelcomeGoes)),
        };
        let header = v_flex()
            .max_w_full()
            .items_center()
            .gap(px(6.))
            // Identidad, si hay alto de sobra.
            .when(self.welcome_fit().max_folders >= welcome::MAX_FOLDERS, |this| {
                this.child(
                    img(super::title_bar::LOGO.clone())
                        .size(px(44.))
                        .mb(px(6.))
                        .rounded(px(11.))
                        .shadow(crate::motion::popover_shadow(c.light)),
                )
            })
            .child(
                div()
                    .text_size(px(22.))
                    .font_weight(FontWeight::BOLD)
                    .child(t(T::WelcomeTitle)),
            )
            .child(
                div()
                    .max_w_full()
                    .text_color(c.muted)
                    .whitespace_nowrap()
                    .overflow_hidden()
                    .text_ellipsis()
                    .child(subtitle),
            );
        // Las tres columnas en una fila: en una ventana angosta se achican (el texto se corta con
        // "…") en vez de pasar a otra fila y salirse de la terminal.
        let panels = h_flex()
            .w_full()
            .justify_center()
            .items_start()
            .gap(px(16.))
            .children(self.welcome_folders(id, card, cx))
            .child(self.welcome_agents(id, cx).children(self.welcome_templates(id, cx)))
            .when(self.welcome_fit().shortcuts, |this| {
                this.child(self.welcome_shortcuts(cx))
            });
        let content = v_flex()
            .id(("welcome", id))
            .w_full()
            // Fase 3: centrada si entra; si no, desde arriba y se desplaza (nada se corta).
            .my_auto()
            .flex_shrink_0()
            .max_w(px(4. * PANEL_WIDTH + 3. * 16.))
            .items_center()
            .gap(px(22.))
            // Los clics en la tarjeta no empiezan una selección en la terminal de abajo.
            .occlude()
            .child(header)
            // Mejora 7 (2026-12): "Reanudar Claude Code (chat de hace 2 h)".
            .children(self.render_resume_offers(id, cx))
            .child(panels);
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

    fn welcome_shortcuts(&self, cx: &mut Context<Self>) -> Div {
        let c = &self.colors;
        let space = format!("Ctrl+Shift+{}", t(T::WelcomeSpace));
        let rows: [(&str, String); 6] = [
            (t(T::WelcomePalette), "Ctrl+Shift+P".into()),
            (t(T::WelcomeOverview), space),
            (t(T::WelcomeDock), "Ctrl+`".into()),
            (t(T::WelcomeFiles), "Ctrl+Shift+E".into()),
            (t(T::WelcomeSearch), "Ctrl+Shift+F".into()),
            (t(T::Settings), "Ctrl+,".into()),
        ];
        let accent = c.accent;
        let hover = c.hover;
        welcome_panel(c, t(T::WelcomeShortcuts))
            .gap(px(8.))
            .children(rows.into_iter().map(|(label, keys)| {
                h_flex()
                    .px(px(6.))
                    .gap(px(8.))
                    .items_center()
                    .child(ellipsis(label.to_string()).flex_1())
                    .child(
                        div()
                            .h(px(20.))
                            .px(px(6.))
                            .flex()
                            .flex_shrink_0()
                            .items_center()
                            .rounded(px(5.))
                            .border_1()
                            .border_color(c.border)
                            .text_size(px(11.))
                            .text_color(c.muted)
                            .child(keys),
                    )
            }))
            // Fase 3: la hoja con todos los atajos (Ctrl+Shift+H).
            .child(
                h_flex()
                    .id("welcome-all-shortcuts")
                    .px(px(6.))
                    .py(px(2.))
                    .gap(px(6.))
                    .items_center()
                    .rounded(px(5.))
                    .cursor_pointer()
                    .text_color(accent)
                    .hover(move |s| s.bg(hover))
                    .on_click(cx.listener(|this, _, window, cx| this.open_shortcuts(window, cx)))
                    .child(Icon::new(IconName::Keyboard).size(px(13.)))
                    .child(div().flex_1().child(t(T::WelcomeSeeAll)))
                    .child(div().text_size(px(11.)).text_color(c.muted).child("Ctrl+Shift+H")),
            )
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

/// Una de las tres columnas: tarjeta redondeada con su título chico.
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

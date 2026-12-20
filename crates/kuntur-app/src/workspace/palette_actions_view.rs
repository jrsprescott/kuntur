//! Pie de la paleta y panel de acciones (Fase 2, mejora 17): Ctrl+K sobre el elemento elegido
//! (comando reciente, sesión, carpeta, plantilla o acción) abre la lista de lo que se puede hacer con
//! él, cada cosa con su atajo; los atajos funcionan también sin abrir la lista. Al buscar, la paleta
//! muestra además las sesiones abiertas y las carpetas favoritas y recientes. La lógica pura está
//! en `crate::palette_actions`.

use super::*;
use crate::command_palette::{PaletteEntry, PaletteFile, PaletteFolder, PaletteSession};
use crate::i18n::{T, t};
use crate::palette_actions::{self, ItemAction, ItemKind, Keys};

/// Ancho del panel de acciones (abajo a la derecha de la paleta, como en Raycast).
const ACTIONS_WIDTH: f32 = 330.0;

/// Lo elegido en la paleta, copiado (la lista se suelta antes de actuar).
#[derive(Clone, Debug)]
enum Picked {
    Recent(String),
    Action(PaletteAction, String),
    Session(u64, Option<String>),
    Folder(String),
    File(String),
    Template(usize),
}

impl Picked {
    fn of(entry: &PaletteEntry<'_>) -> Self {
        match entry {
            PaletteEntry::Recent(r) => Picked::Recent(r.command.clone()),
            PaletteEntry::Session(s) => Picked::Session(s.id, s.dir.clone()),
            PaletteEntry::Folder(f) => Picked::Folder(f.path.clone()),
            PaletteEntry::File(f) => Picked::File(f.path.clone()),
            PaletteEntry::Action(i) => match i.action {
                PaletteAction::OpenTemplate(n) => Picked::Template(n),
                a => Picked::Action(a, i.label.to_string()),
            },
        }
    }
}

impl Workspace {
    /// Sesiones, carpetas y plantillas para la paleta que se abre (nada se lee del disco).
    pub(super) fn with_palette_extras(&self, p: PaletteState, cx: &App) -> PaletteState {
        let sessions = self
            .sessions
            .iter()
            .map(|e| PaletteSession {
                id: e.id,
                label: self.tab_label(e.id, cx),
                dir: e
                    .value
                    .remote
                    .is_none()
                    .then(|| e.value.view.read(cx).cwd())
                    .flatten()
                    .map(|p| p.to_string_lossy().into_owned()),
            })
            .collect();
        let favorites = &self.settings.favorite_folders;
        let folders = favorites
            .iter()
            .map(|path| PaletteFolder {
                path: path.clone(),
                favorite: true,
            })
            .chain(self.settings.recent_folders.iter().map(|path| PaletteFolder {
                path: path.clone(),
                favorite: favorites.iter().any(|f| crate::sidebar::same_folder(f, path)),
            }))
            .collect();
        let files = self
            .palette_files
            .as_ref()
            .filter(|(root, _, _)| self.active_cwd(cx).is_some_and(|c| c == *root))
            .map(|(root, _, list)| {
                list.iter()
                    .map(|rel| PaletteFile {
                        rel: rel.clone(),
                        path: root.join(rel).to_string_lossy().into_owned(),
                    })
                    .collect()
            })
            .unwrap_or_default();
        let mut p = p.with_sessions(sessions);
        p.files = files;
        p.with_folders(folders)
            .with_templates(&self.template_names(), t(T::TemplatePalette))
            .with_isolated(self.sandbox_palette_names().as_deref())
    }

    /// El elemento elegido, su tipo y su contexto.
    fn palette_pick(&self) -> Option<(Picked, ItemKind, palette_actions::Context)> {
        let p = self.palette.as_ref()?;
        if p.mode != PaletteMode::Search {
            return None;
        }
        let entry = p.selected_entry()?;
        Some((Picked::of(&entry), entry.kind(), entry.context()))
    }

    /// Ctrl+K, el panel de acciones abierto y los atajos de cada elemento. `true` si la tecla se usó.
    pub(super) fn palette_item_key(&mut self, ev: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let Some((picked, kind, ctx)) = self.palette_pick() else {
            return false;
        };
        let ks = &ev.keystroke;
        let m = ks.modifiers;
        let key = ks.key.to_ascii_lowercase();
        if m.alt || m.platform {
            return false;
        }
        if m.control && !m.shift && key == "k" {
            if let Some(p) = self.palette.as_mut() {
                p.toggle_actions();
            }
            return true;
        }
        let list = palette_actions::actions(kind, ctx);
        if let Some(selected) = self.palette.as_ref().and_then(|p| p.actions) {
            let plain = !m.control && !m.shift;
            match key.as_str() {
                "escape" => {
                    if let Some(p) = self.palette.as_mut() {
                        p.actions = None;
                    }
                    return true;
                }
                "up" | "down" | "tab" => {
                    let forward = key == "down" || (key == "tab" && !m.shift);
                    if let Some(p) = self.palette.as_mut() {
                        p.step_actions(list.len(), forward);
                    }
                    return true;
                }
                "enter" if plain => {
                    if let Some(&(action, _)) = list.get(selected) {
                        self.run_item_action(picked, kind, action, window, cx);
                    }
                    return true;
                }
                _ => {}
            }
        }
        // Atajos del elemento. Enter solo (sin la lista) sigue por el camino de siempre.
        if key == "enter" && !m.control && !m.shift {
            return false;
        }
        let mods = palette_actions::Mods {
            ctrl: m.control,
            shift: m.shift,
        };
        match palette_actions::by_keys(kind, ctx, &key, mods) {
            Some(action) => {
                self.run_item_action(picked, kind, action, window, cx);
                true
            }
            None => false,
        }
    }

    /// Hace la acción sobre el elemento. Todas cierran la paleta salvo "Renombrar" (que la usa).
    fn run_item_action(
        &mut self,
        picked: Picked,
        kind: ItemKind,
        action: ItemAction,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        use ItemAction as A;
        match (picked, action) {
            (Picked::Recent(command), A::Run) => self.run_recent(command, false, window, cx),
            (Picked::Recent(command), A::Paste) => self.run_recent(command, true, window, cx),
            (Picked::Recent(command), A::RunInNewTab) => {
                self.close_palette(window, cx);
                let dir = self.active_cwd(cx);
                let previous = std::mem::replace(&mut self.exact.next_session_dir, dir);
                self.new_session(window, cx);
                self.exact.next_session_dir = previous;
                if let Some(view) = self.sessions.active_id().and_then(|id| self.terminal(id, false)) {
                    view.read(cx).send_line(command, Duration::from_millis(1_500));
                }
            }
            (Picked::Recent(text) | Picked::Action(_, text) | Picked::Folder(text) | Picked::File(text), A::Copy) => {
                self.palette_copy(text, kind, window, cx);
            }
            (Picked::Session(_, Some(dir)), A::Copy) => self.palette_copy(dir, kind, window, cx),
            (Picked::Action(a, _), A::Run) => self.run_action(a, window, cx),
            (Picked::Session(id, _), A::GoTo) => {
                self.close_palette(window, cx);
                self.activate(id, window, cx);
            }
            (Picked::Session(id, _), A::Rename) => self.start_rename(id, window, cx),
            (Picked::Session(_, Some(dir)) | Picked::Folder(dir), A::Reveal) => {
                self.close_palette(window, cx);
                open_in_file_manager(&dir);
            }
            (Picked::Session(id, _), A::SaveTemplate) => {
                self.close_palette(window, cx);
                self.save_session_as_template(id, cx);
            }
            (Picked::Session(id, _), A::MarkUnread) => {
                self.close_palette(window, cx);
                self.inbox_mark_unread(id, cx);
            }
            (Picked::Session(id, _), A::Close) => {
                self.close_palette(window, cx);
                self.request_close_session(id, window, cx);
            }
            (Picked::Folder(path), A::Open) => {
                self.close_palette(window, cx);
                self.open_folder(&path, window, cx);
            }
            (Picked::File(path), A::Open) => {
                self.close_palette(window, cx);
                self.open_from_files(PathBuf::from(path), true, window, cx);
            }
            (Picked::File(path), A::Reveal) => {
                self.close_palette(window, cx);
                cx.reveal_path(Path::new(&path));
            }
            (Picked::Folder(path), A::OpenInNewTab) => {
                self.close_palette(window, cx);
                let previous = self.exact.next_session_dir.replace(PathBuf::from(path));
                self.new_session(window, cx);
                self.exact.next_session_dir = previous;
            }
            (Picked::Folder(path), A::CdHere) => {
                self.close_palette(window, cx);
                if let Some(id) = self.sessions.active_id() {
                    let shell = self.sessions.get(id).and_then(|e| e.value.shell.clone());
                    let line = crate::welcome::cd_line(&path, ShellFlavor::from_program(shell.as_deref()));
                    self.dismiss_welcome(id, cx);
                    if let Some(view) = self.focus_target(id) {
                        view.read(cx).send_line(line, Duration::ZERO);
                    }
                }
            }
            (Picked::Folder(path), A::ToggleFavorite) => {
                self.close_palette(window, cx);
                self.toggle_favorite_folder(&path, cx);
            }
            (Picked::Template(n), A::Open) => {
                self.close_palette(window, cx);
                self.open_template(n, window, cx);
            }
            (Picked::Template(_), A::EditTemplate) => {
                self.open_settings(Some(super::settings_view::Row::Templates), window, cx);
            }
            (Picked::Template(n), A::DeleteTemplate) => {
                self.close_palette(window, cx);
                self.delete_template(n, cx);
            }
            _ => {}
        }
        cx.notify();
    }

    fn palette_copy(&mut self, text: String, kind: ItemKind, window: &mut Window, cx: &mut Context<Self>) {
        self.close_palette(window, cx);
        cx.write_to_clipboard(ClipboardItem::new_string(text));
        let what = match kind {
            ItemKind::Recent => t(T::ToastCommandCopied),
            ItemKind::Session | ItemKind::Folder | ItemKind::File => t(T::NoticePathCopied),
            ItemKind::Action | ItemKind::Template => t(T::PaletteCopied),
        };
        self.show_notice(what, cx);
    }

    // ── Dibujo ──────────────────────────────────────────────────────────────

    /// Lo que dice el pie para el elemento elegido: "↵ Ejecutar", "Ctrl+↵ Pegar sin ejecutar"…
    pub(super) fn palette_footer_hints(&self) -> Vec<(String, &'static str)> {
        let Some((_, kind, ctx)) = self.palette_pick() else {
            return Vec::new();
        };
        palette_actions::footer(kind, ctx)
            .into_iter()
            .map(|(k, label)| (k.label(), t(label)))
            .collect()
    }

    /// El panel de acciones (Ctrl+K), abajo a la derecha de la paleta, encima de la lista.
    pub(super) fn render_palette_actions(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let selected = self.palette.as_ref()?.actions?;
        let (picked, kind, ctx) = self.palette_pick()?;
        let c = &self.colors;
        let hover = c.hover;
        let title = match &picked {
            Picked::Recent(command) => command.lines().next().unwrap_or_default().to_string(),
            Picked::Action(_, label) => label.clone(),
            Picked::Session(id, _) => self.tab_label(*id, cx),
            Picked::Folder(path) | Picked::File(path) => path.clone(),
            Picked::Template(n) => self
                .settings
                .plantillas
                .get(*n)
                .map(|t| t.name.clone())
                .unwrap_or_default(),
        };
        let rows = palette_actions::actions(kind, ctx)
            .into_iter()
            .enumerate()
            .map(|(i, (action, keys))| {
                let on = i == selected;
                let picked = picked.clone();
                let danger = action == ItemAction::DeleteTemplate;
                h_flex()
                    .id(("palette-action", i))
                    .h(px(30.))
                    .flex_shrink_0()
                    .px(px(9.))
                    .gap(px(10.))
                    .items_center()
                    .rounded(px(6.))
                    .cursor_pointer()
                    .text_size(px(12.5))
                    .map(|d| {
                        if on {
                            d.bg(c.accent).text_color(white())
                        } else {
                            d.text_color(if danger { c.error } else { c.text })
                                .hover(move |s| s.bg(hover))
                        }
                    })
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.run_item_action(picked.clone(), kind, action, window, cx);
                    }))
                    .child(
                        Icon::new(action_icon(action))
                            .size(px(14.))
                            .flex_shrink_0()
                            .text_color(if on { white() } else { c.muted }),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .whitespace_nowrap()
                            .overflow_hidden()
                            .text_ellipsis()
                            .child(t(palette_actions::label(action, kind, ctx))),
                    )
                    .children(keys.map(|k: Keys| {
                        super::palette_view::key_chip(
                            k.label(),
                            if on { white().opacity(0.5) } else { c.border },
                            if on { white() } else { c.muted },
                        )
                    }))
            });
        // Fase 3: nunca más alto que la paleta (en una ventana baja se desplaza por dentro).
        let max_h = self.palette_fit().list_max + 56. - 12.;
        let panel = v_flex()
            .id("palette-actions")
            .w(px(ACTIONS_WIDTH))
            .max_h(px(max_h))
            .overflow_y_scroll()
            .p(px(6.))
            .gap(px(1.))
            .bg(c.popover)
            .border_1()
            .border_color(c.border)
            .rounded(px(10.))
            .shadow(crate::motion::popover_shadow(c.light))
            .occlude()
            .child(
                div()
                    .px(px(9.))
                    .pt(px(3.))
                    .pb(px(5.))
                    .text_size(px(11.))
                    .text_color(c.muted)
                    .whitespace_nowrap()
                    .overflow_hidden()
                    .text_ellipsis()
                    .child(title),
            )
            .children(rows);
        Some(
            div()
                .absolute()
                .right(px(10.))
                .bottom(px(42.))
                .child(crate::motion::appear(panel, "palette-actions-appear"))
                .into_any_element(),
        )
    }

    /// Fila de una sesión abierta en la paleta: ícono, lo que muestra su pestaña y su carpeta.
    pub(super) fn palette_session_row(
        &self,
        index: usize,
        s: &PaletteSession,
        selected: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let id = s.id;
        let dir = s
            .dir
            .as_deref()
            .map(|d| kuntur_files::display_path(Path::new(d), self.home.as_deref()));
        self.palette_found_row(
            ("palette-session", index).into(),
            IconName::SquareTerminal,
            s.label.clone(),
            dir,
            selected,
        )
        .on_click(cx.listener(move |this, _, window, cx| {
            this.close_palette(window, cx);
            this.activate(id, window, cx);
        }))
        .into_any_element()
    }

    /// Fila de una carpeta en la paleta: ícono (estrella si es favorita), nombre y ruta.
    /// Lee (en segundo plano) los archivos de la carpeta de la sesión activa para la paleta; se
    /// reusan durante 30 s.
    pub(super) fn refresh_palette_files(&mut self, cx: &mut Context<Self>) {
        let Some(root) = self.active_cwd(cx) else {
            return;
        };
        let fresh = self
            .palette_files
            .as_ref()
            .is_some_and(|(r, at, _)| *r == root && at.elapsed() < std::time::Duration::from_secs(30));
        if fresh {
            return;
        }
        cx.spawn(async move |this, cx| {
            let dir = root.clone();
            let list = cx
                .background_executor()
                .spawn(async move { crate::git_status::project_files(&dir) })
                .await;
            let _ = this.update(cx, |w, cx| {
                w.palette_files = Some((root.clone(), std::time::Instant::now(), std::rc::Rc::from(list)));
                // La paleta abierta los recibe al llegar.
                let files: Vec<PaletteFile> = w
                    .palette_files
                    .as_ref()
                    .map(|(r, _, l)| {
                        l.iter()
                            .map(|rel| PaletteFile {
                                rel: rel.clone(),
                                path: r.join(rel).to_string_lossy().into_owned(),
                            })
                            .collect()
                    })
                    .unwrap_or_default();
                if let Some(p) = w.palette.as_mut() {
                    p.files = files;
                    cx.notify();
                }
            });
        })
        .detach();
    }

    pub(super) fn palette_file_row(
        &self,
        index: usize,
        f: &PaletteFile,
        selected: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let path = std::path::PathBuf::from(&f.path);
        let (name, dir) = match f.rel.rsplit_once('/') {
            Some((dir, name)) => (name.to_owned(), Some(dir.to_owned())),
            None => (f.rel.clone(), None),
        };
        self.palette_found_row(("palette-file", index).into(), IconName::FileText, name, dir, selected)
            .on_click(cx.listener(move |this, _, window, cx| {
                this.close_palette(window, cx);
                this.open_from_files(path.clone(), true, window, cx);
            }))
            .into_any_element()
    }

    pub(super) fn palette_folder_row(
        &self,
        index: usize,
        f: &PaletteFolder,
        selected: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let path = f.path.clone();
        let shown = kuntur_files::display_path(Path::new(&f.path), self.home.as_deref());
        self.palette_found_row(
            ("palette-folder", index).into(),
            if f.favorite { IconName::Star } else { IconName::Folder },
            crate::sidebar::folder_label(&f.path),
            Some(shown),
            selected,
        )
        .on_click(cx.listener(move |this, _, window, cx| {
            this.close_palette(window, cx);
            this.open_folder(&path, window, cx);
        }))
        .into_any_element()
    }

    fn palette_found_row(
        &self,
        id: ElementId,
        icon: IconName,
        label: String,
        detail: Option<String>,
        selected: bool,
    ) -> Stateful<Div> {
        let c = &self.colors;
        let fg = |base: Hsla, alpha: f32| if selected { white().opacity(alpha) } else { base };
        self.palette_row_base(id, selected)
            .child(Icon::new(icon).size(px(16.)).text_color(fg(c.accent, 1.0)))
            .child(
                div()
                    .flex_shrink_0()
                    .max_w(px(220.))
                    .whitespace_nowrap()
                    .overflow_hidden()
                    .text_ellipsis()
                    .when(selected, |d| d.font_weight(FontWeight::SEMIBOLD))
                    .child(label),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .whitespace_nowrap()
                    .overflow_hidden()
                    .text_ellipsis()
                    .text_size(px(12.))
                    .text_color(fg(c.muted, 0.85))
                    .children(detail),
            )
    }

    // ── Prueba de humo ──────────────────────────────────────────────────────

    /// `KUNTUR_SMOKE_PALETTE_ACTIONS`: paleta abierta después de `delay` (con
    /// `KUNTUR_SMOKE_PALETTE_QUERY` si hay), con carpetas SINTÉTICAS en memoria, y su panel Ctrl+K
    /// abierto sobre lo elegido. El valor es cuántas filas bajar antes (`0`, `1`…).
    pub(super) fn smoke_palette_actions(&mut self, delay: Duration, window: &mut Window, cx: &mut Context<Self>) {
        let Ok(steps) = std::env::var("KUNTUR_SMOKE_PALETTE_ACTIONS") else {
            return;
        };
        let steps = steps.trim().parse::<usize>().unwrap_or(0);
        self.config_path = None;
        self.record_folders = false;
        self.settings.favorite_folders = vec![r"C:\demo\tienda-web".into()];
        self.settings.recent_folders = vec![r"C:\demo\api-pagos".into(), r"C:\demo\blog".into()];
        let query = std::env::var("KUNTUR_SMOKE_PALETTE_QUERY").ok();
        cx.spawn_in(window, async move |this, cx| {
            cx.background_executor().timer(delay).await;
            let _ = this.update_in(cx, |w, window, cx| {
                w.open_palette(window, cx);
                if let Some(p) = w.palette.as_mut() {
                    if let Some(q) = query.as_deref() {
                        p.insert(q);
                    }
                    for _ in 0..steps {
                        p.select_next();
                    }
                    p.toggle_actions();
                }
                cx.notify();
            });
        })
        .detach();
    }
}

/// Ícono de cada acción del panel.
fn action_icon(action: ItemAction) -> IconName {
    use ItemAction as A;
    match action {
        A::Run => IconName::Play,
        A::Paste => IconName::ClipboardPaste,
        A::RunInNewTab | A::OpenInNewTab => IconName::Plus,
        A::Copy => IconName::Copy,
        A::GoTo => IconName::ArrowRight,
        A::Open => IconName::FolderOpen,
        A::CdHere => IconName::CornerDownRight,
        A::Reveal => IconName::ExternalLink,
        A::ToggleFavorite => IconName::Star,
        A::Rename => IconName::Pencil,
        A::SaveTemplate | A::EditTemplate => IconName::LayoutTemplate,
        A::MarkUnread => IconName::Mail,
        A::Close => IconName::Close,
        A::DeleteTemplate => IconName::Trash,
    }
}

/// Abre la carpeta en el Explorador (Finder, o el gestor de archivos en Linux).
fn open_in_file_manager(path: &str) {
    let program = if cfg!(windows) {
        "explorer.exe"
    } else if cfg!(target_os = "macos") {
        "open"
    } else {
        "xdg-open"
    };
    let _ = std::process::Command::new(program).arg(path).spawn();
}

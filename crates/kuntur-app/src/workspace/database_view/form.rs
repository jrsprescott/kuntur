//! Formulario de una conexión de base de datos (dentro de la vista, no en una ventana aparte).

use super::*;
use crate::databases::{Draft, Engine};
use gpui_kit::component::input::Input;

/// Ancho del formulario (px).
const WIDTH: f32 = 460.0;

/// Campos de texto del formulario abierto.
pub(super) struct DatabaseForm {
    /// Nombre de la conexión que se edita; `None` = nueva.
    editing: Option<String>,
    /// Motor y casillas (los textos están en los campos).
    draft: Draft,
    name: Entity<InputState>,
    path: Entity<InputState>,
    server: Entity<InputState>,
    database: Entity<InputState>,
    user: Entity<InputState>,
    error: Option<String>,
    _events: Vec<Subscription>,
}

impl DatabaseForm {
    /// Campos que se ven, en orden.
    fn inputs(&self) -> Vec<&Entity<InputState>> {
        match self.draft.engine {
            Engine::Sqlite => vec![&self.name, &self.path],
            _ if self.draft.uses_windows() => vec![&self.name, &self.server, &self.database],
            _ => vec![&self.name, &self.server, &self.database, &self.user],
        }
    }

    pub(super) fn focus_first(&self, window: &mut Window, cx: &mut App) {
        self.name.update(cx, |s, cx| s.focus(window, cx));
    }

    pub(super) fn focus_next(&self, back: bool, window: &mut Window, cx: &mut App) {
        let inputs = self.inputs();
        let n = inputs.len();
        let at = inputs
            .iter()
            .position(|i| i.read(cx).focus_handle(cx).is_focused(window));
        let next = match at {
            Some(at) if back => (at + n - 1) % n,
            Some(at) => (at + 1) % n,
            None => 0,
        };
        inputs[next].update(cx, |s, cx| s.focus(window, cx));
    }

    fn read(&self, cx: &App) -> Draft {
        let text = |input: &Entity<InputState>| input.read(cx).value().to_string();
        Draft {
            name: text(&self.name),
            path: text(&self.path),
            server: text(&self.server),
            database: text(&self.database),
            user: text(&self.user),
            ..self.draft.clone()
        }
    }
}

impl Workspace {
    pub(super) fn new_database(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.open_database_form(None, Draft::new(), window, cx);
    }

    pub(super) fn edit_database(&mut self, name: &str, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(config) = self.settings.databases.iter().find(|d| d.name == name) {
            let draft = Draft::from_config(config);
            self.open_database_form(Some(name.to_string()), draft, window, cx);
        }
    }

    fn open_database_form(
        &mut self,
        editing: Option<String>,
        draft: Draft,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let mut events = Vec::new();
        let mut input = |value: &str, hint: &'static str| {
            let state = cx.new(|cx| {
                InputState::new(window, cx)
                    .placeholder(hint)
                    .default_value(value.to_string())
            });
            events.push(cx.subscribe_in(&state, window, |this, _, ev: &InputEvent, window, cx| {
                if matches!(ev, InputEvent::PressEnter { .. }) {
                    this.save_database_form(window, cx);
                }
            }));
            state
        };
        let form = DatabaseForm {
            name: input(&draft.name, t(T::DbNameHint)),
            path: input(&draft.path, r"C:\datos\tienda.db"),
            server: input(&draft.server, t(T::DbServerHint)),
            database: input(&draft.database, t(T::DbDatabaseHint)),
            user: input(&draft.user, t(T::DbUser)),
            editing,
            draft,
            error: None,
            _events: events,
        };
        self.database.confirm_delete = None;
        self.database.form = Some(form);
        self.focus_database(window, cx);
        cx.notify();
    }

    fn save_database_form(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(form) = self.database.form.as_mut() else {
            return;
        };
        let editing = form.editing.clone();
        let others = self
            .settings
            .databases
            .iter()
            .map(|d| d.name.as_str())
            .filter(|name| Some(*name) != editing.as_deref());
        let config = match form.read(cx).to_config(others) {
            Ok(config) => config,
            Err(e) => {
                form.error = Some(e);
                cx.notify();
                return;
            }
        };
        let name = config.name.clone();
        let at = editing.and_then(|old| self.settings.databases.iter().position(|d| d.name == old));
        match at {
            Some(at) => {
                let old = std::mem::replace(&mut self.settings.databases[at], config);
                self.forget_unused_password(&old.source);
            }
            None => self.settings.databases.push(config),
        }
        self.persist();
        self.select_database(&name, window, cx);
        cx.notify();
    }

    /// «Examinar…»: elige el archivo de SQLite.
    fn pick_database_file(window: &Window, cx: &mut Context<Self>) {
        let picked = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some(t(T::DbFile).into()),
        });
        cx.spawn_in(window, async move |this, cx| {
            let Ok(Ok(Some(paths))) = picked.await else {
                return;
            };
            let Some(path) = paths.into_iter().next() else {
                return;
            };
            let _ = this.update_in(cx, |w, window, cx| {
                let Some(form) = &w.database.form else {
                    return;
                };
                let set = |input: &Entity<InputState>, text: String, window: &mut Window, cx: &mut Context<Self>| {
                    input.update(cx, |s, cx| s.set_value(SharedString::from(text), window, cx));
                };
                set(&form.path, path.to_string_lossy().into_owned(), window, cx);
                // Sin nombre todavía: el del archivo.
                if form.name.read(cx).value().trim().is_empty() {
                    let name = path.file_stem().map_or_default(|n| n.to_string_lossy().into_owned());
                    set(&form.name, name, window, cx);
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn change_database_draft(&mut self, change: impl FnOnce(&mut Draft), cx: &mut Context<Self>) {
        if let Some(form) = self.database.form.as_mut() {
            change(&mut form.draft);
            form.error = None;
            cx.notify();
        }
    }

    /// Servidor, base, credenciales y cifrado.
    fn render_server_fields(&self, form: &DatabaseForm, cx: &mut Context<Self>) -> Div {
        let c = &self.colors;
        let draft = &form.draft;
        let login = |id: &'static str, label: T, windows: bool, cx: &mut Context<Self>| {
            choice(c, id, t(label), draft.windows_login == windows).on_click(cx.listener(move |this, _, _, cx| {
                this.change_database_draft(|d| d.windows_login = windows, cx);
            }))
        };
        let sql_server = draft.engine == Engine::SqlServer;
        v_flex()
            .gap(px(14.))
            .child(field(c, t(T::DbServer), &form.server))
            .child(field(c, t(T::DbDatabase), &form.database))
            .when(sql_server, |this| {
                this.child(
                    h_flex()
                        .gap(px(6.))
                        .child(login("db-login-windows", T::DbWindowsLogin, true, cx))
                        .child(login("db-login-user", T::DbPasswordLogin, false, cx)),
                )
            })
            .when(!draft.uses_windows(), |this| {
                this.child(field(c, t(T::DbUser), &form.user)).child(
                    check(c, "db-remember", t(T::DbRemember), t(T::DbRememberHint), draft.remember).on_click(
                        cx.listener(|this, _, _, cx| {
                            this.change_database_draft(|d| d.remember = !d.remember, cx);
                        }),
                    ),
                )
            })
            .child(
                check(c, "db-trust", t(T::DbTrust), t(T::DbTrustHint), draft.trust_certificate).on_click(cx.listener(
                    |this, _, _, cx| {
                        this.change_database_draft(|d| d.trust_certificate = !d.trust_certificate, cx);
                    },
                )),
            )
            .when(!sql_server, |this| {
                this.child(
                    check(
                        c,
                        "db-plaintext",
                        t(T::DbPlaintext),
                        t(T::DbPlaintextHint),
                        draft.allow_plaintext,
                    )
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.change_database_draft(|d| d.allow_plaintext = !d.allow_plaintext, cx);
                    })),
                )
            })
    }

    // ── Dibujo ──────────────────────────────────────────────────────────────

    pub(super) fn render_database_form(&self, form: &DatabaseForm, cx: &mut Context<Self>) -> AnyElement {
        let c = &self.colors;
        let draft = &form.draft;
        let field = |label: &'static str, input: &Entity<InputState>| field(c, label, input);
        let engines = h_flex().flex_wrap().gap(px(6.)).children(Engine::ALL.map(|engine| {
            choice(c, engine.label(), engine.label(), draft.engine == engine)
                .on_click(cx.listener(move |this, _, _, cx| this.change_database_draft(|d| d.engine = engine, cx)))
        }));
        let access = |id: &'static str, label: T, read_only: bool, cx: &mut Context<Self>| {
            choice(c, id, t(label), draft.read_only == read_only).on_click(cx.listener(move |this, _, _, cx| {
                this.change_database_draft(|d| d.read_only = read_only, cx);
            }))
        };
        let access = h_flex()
            .gap(px(6.))
            .child(access("db-read-write", T::DbReadWrite, false, cx))
            .child(access("db-only-read", T::DbReadOnly, true, cx));
        let fields = if draft.engine == Engine::Sqlite {
            v_flex().gap(px(14.)).child(field(t(T::DbFile), &form.path)).child(
                h_flex().child(
                    action(c, "db-browse", t(T::DbBrowse), false)
                        .on_click(cx.listener(|_, _, window, cx| Self::pick_database_file(window, cx))),
                ),
            )
        } else {
            self.render_server_fields(form, cx)
        };
        let title = if form.editing.is_some() { T::DbEdit } else { T::DbNew };
        div()
            .id("db-form")
            .size_full()
            .overflow_y_scroll()
            .child(
                v_flex()
                    .w(px(WIDTH))
                    .max_w_full()
                    .p(px(28.))
                    .gap(px(14.))
                    .child(
                        div()
                            .text_size(px(16.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(t(title)),
                    )
                    .child(engines)
                    .child(field(t(T::DbName), &form.name))
                    .child(fields)
                    .child(access)
                    .children(
                        form.error
                            .clone()
                            .map(|e| div().text_size(px(12.)).text_color(c.error).child(e)),
                    )
                    .child(
                        h_flex()
                            .pt(px(4.))
                            .gap(px(8.))
                            .child(
                                action(c, "db-save", t(T::DbSave), true)
                                    .on_click(cx.listener(|this, _, window, cx| this.save_database_form(window, cx))),
                            )
                            .child(action(c, "db-cancel", t(T::DbCancel), false).on_click(cx.listener(
                                |this, _, window, cx| {
                                    this.database.form = None;
                                    this.focus_database(window, cx);
                                    cx.notify();
                                },
                            ))),
                    ),
            )
            .into_any_element()
    }
}

/// Campo de texto con su etiqueta arriba.
fn field(c: &UiColors, label: &'static str, input: &Entity<InputState>) -> Div {
    v_flex()
        .gap(px(5.))
        .child(div().text_size(px(11.5)).text_color(c.muted).child(label))
        .child(Input::new(input).text_color(c.text).aria_label(label))
}

/// Opción de un grupo (una encendida).
fn choice(c: &UiColors, id: &'static str, label: &'static str, on: bool) -> Stateful<Div> {
    let hover = c.hover;
    div()
        .id(id)
        .h(px(28.))
        .px(px(12.))
        .flex()
        .items_center()
        .rounded(px(7.))
        .border_1()
        .border_color(if on { c.accent.opacity(0.5) } else { c.border })
        .text_size(px(12.5))
        .cursor_pointer()
        .map(|this| {
            if on {
                this.bg(c.selected)
            } else {
                this.text_color(c.muted).hover(move |s| s.bg(hover))
            }
        })
        .child(label)
}

/// Casilla con su explicación.
fn check(c: &UiColors, id: &'static str, label: &'static str, hint: &'static str, on: bool) -> Stateful<Div> {
    h_flex()
        .id(id)
        .gap(px(9.))
        .items_start()
        .cursor_pointer()
        .child(
            div()
                .mt(px(1.))
                .size(px(15.))
                .flex_shrink_0()
                .flex()
                .items_center()
                .justify_center()
                .rounded(px(4.))
                .border_1()
                .border_color(if on { c.accent } else { c.border })
                .when(on, |this| {
                    this.bg(c.accent)
                        .child(Icon::new(IconName::Check).size(px(11.)).text_color(c.on_accent))
                }),
        )
        .child(
            v_flex()
                .min_w_0()
                .gap(px(1.))
                .child(div().text_size(px(12.5)).child(label))
                .child(div().text_size(px(11.)).text_color(c.muted).child(hint)),
        )
}

/// Botón de texto; el principal va relleno con el acento.
pub(super) fn action(c: &UiColors, id: &'static str, label: &'static str, primary: bool) -> Stateful<Div> {
    let hover = c.hover;
    div()
        .id(id)
        .h(px(28.))
        .px(px(12.))
        .flex()
        .items_center()
        .rounded(px(7.))
        .text_size(px(12.5))
        .cursor_pointer()
        .map(|this| {
            if primary {
                this.bg(c.accent).text_color(c.on_accent)
            } else {
                this.border_1()
                    .border_color(c.border)
                    .text_color(c.muted)
                    .hover(move |s| s.bg(hover))
            }
        })
        .child(label)
}

//! Apartado «Bases de datos» (Ctrl+Shift+D o el riel): conexiones y tablas a la izquierda, consulta
//! arriba, resultados y detalle de la fila. Cada conexión es de solo lectura o también de escritura; ver
//! `kuntur-db`.
//!
//! Las consultas corren fuera del hilo de la interfaz y se pueden cancelar. Al ocultar la vista se
//! suelta todo lo leído, salvo que haya una escritura en curso: esa sigue y avisa al terminar. Las contraseñas viven en memoria mientras Kuntur está abierto y, con
//! «Recordar», en el Administrador de credenciales de Windows.

mod form;
mod render;

use std::rc::Rc;

use gpui_kit::component::input::{EditorState, InputEvent, InputState, TabSize};
use kuntur_config::{DatabaseConfig, DatabaseSource};
use kuntur_db::guard::{self, Danger};
use kuntur_db::{Access, Cancel, Column, DbError, Grid, Object, Target};
use kuntur_ssh::secrets::{MemorySecrets, SecretStore, system_store_for};
use zeroize::Zeroizing;

use self::form::DatabaseForm;
use super::preview_view::sql_highlighter;
use super::*;
use crate::databases::{self as db, SECRETS_SERVICE};
use crate::i18n::{T, t};

/// Filas que trae un clic en una tabla.
const PREVIEW_ROWS: usize = 200;

/// Algo que se lee en segundo plano.
#[derive(Default)]
enum Load<V> {
    #[default]
    Idle,
    Loading,
    Ready(V),
    Failed(SharedString),
}

impl<V> Load<V> {
    fn ready(&self) -> Option<&V> {
        match self {
            Self::Ready(value) => Some(value),
            _ => None,
        }
    }
}

/// Resultado de una consulta, listo para dibujar.
struct ResultView {
    grid: Grid,
    /// Ancho de cada columna, en caracteres.
    widths: Vec<usize>,
}

/// Se pide la contraseña de una conexión.
struct PasswordPrompt {
    input: Entity<InputState>,
    /// Por qué se vuelve a pedir.
    error: Option<SharedString>,
    _events: Subscription,
}

pub(super) struct DatabaseState {
    pub(super) open: bool,
    /// Conexión elegida (por nombre).
    selected: Option<String>,
    form: Option<DatabaseForm>,
    confirm_delete: Option<String>,
    password: Option<PasswordPrompt>,
    /// Contraseñas escritas en esta ejecución, por cuenta.
    passwords: HashMap<String, Zeroizing<String>>,
    secrets: Option<Arc<dyn SecretStore>>,
    objects: Load<Vec<Object>>,
    /// Posiciones de `objects` que pasan el filtro.
    shown: Vec<usize>,
    filter: Option<(Entity<InputState>, Subscription)>,
    /// Tabla elegida (posición en `objects`) y sus columnas.
    table: Option<usize>,
    columns: Load<Vec<Column>>,
    editor: Option<(Entity<EditorState>, Subscription)>,
    /// Última consulta que puso Kuntur en el editor: si sigue igual, otra tabla puede reemplazarla.
    generated: String,
    result: Load<Rc<ResultView>>,
    row: Option<usize>,
    /// Consulta que espera confirmación, y por qué.
    pending: Option<(String, Danger)>,
    /// La consulta en curso puede escribir: no se corta al cambiar de vista.
    writing: bool,
    scroll: UniformListScrollHandle,
    /// Foco de la tabla de resultados (flechas y Ctrl+C).
    results_focus: FocusHandle,
    cancel: Cancel,
    objects_task: Option<Task<()>>,
    columns_task: Option<Task<()>>,
    query_task: Option<Task<()>>,
}

impl DatabaseState {
    pub(super) fn new(cx: &mut Context<Workspace>) -> Self {
        Self {
            open: false,
            selected: None,
            form: None,
            confirm_delete: None,
            password: None,
            passwords: HashMap::new(),
            secrets: None,
            objects: Load::Idle,
            shown: Vec::new(),
            filter: None,
            table: None,
            columns: Load::Idle,
            editor: None,
            generated: String::new(),
            result: Load::Idle,
            row: None,
            pending: None,
            writing: false,
            scroll: UniformListScrollHandle::new(),
            results_focus: cx.focus_handle(),
            cancel: Cancel::default(),
            objects_task: None,
            columns_task: None,
            query_task: None,
        }
    }

    /// Detiene la consulta en curso y suelta lo leído de la conexión.
    fn forget_data(&mut self) {
        self.stop_query();
        self.objects_task = None;
        self.columns_task = None;
        self.objects = Load::Idle;
        self.shown = Vec::new();
        self.table = None;
        self.columns = Load::Idle;
        self.password = None;
    }

    fn stop_query(&mut self) {
        self.cancel.cancel();
        self.query_task = None;
        self.writing = false;
        self.pending = None;
        self.result = Load::Idle;
        self.row = None;
    }

    fn refilter(&mut self, query: &str) {
        let query = query.trim().to_lowercase();
        self.shown = self.objects.ready().map_or_default(|objects| {
            (0..objects.len())
                .filter(|&i| query.is_empty() || objects[i].label().to_lowercase().contains(&query))
                .collect()
        });
    }
}

/// ¿Prueba de humo? Nada del usuario: conexiones inventadas y secretos en memoria.
fn smoke_mode() -> Option<String> {
    std::env::var("KUNTUR_SMOKE_DATABASE").ok()
}

impl Workspace {
    // ── Abrir y cerrar ──────────────────────────────────────────────────────

    pub(super) fn toggle_database(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.database.open {
            self.close_database(window, cx);
        } else {
            self.open_database(window, cx);
        }
    }

    pub(super) fn open_database(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.hide_views();
        self.database.open = true;
        if self.database.writing {
            self.focus_database(window, cx);
            cx.notify();
            return;
        }
        self.prepare_database_inputs(window, cx);
        let current = self.database.selected.take();
        let name = current
            .filter(|name| self.settings.databases.iter().any(|d| d.name == *name))
            .or_else(|| self.settings.databases.first().map(|d| d.name.clone()));
        match name {
            Some(name) => self.select_database(&name, window, cx),
            None => window.focus(&self.focus, cx),
        }
        cx.notify();
    }

    fn close_database(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.hide_database();
        self.focus_active(window, cx);
        cx.notify();
    }

    /// Oculta la vista y suelta lo leído; queda el texto de la consulta.
    pub(super) fn hide_database(&mut self) {
        if self.database.open {
            self.database.open = false;
            self.database.form = None;
            self.database.confirm_delete = None;
            if !self.database.writing {
                self.database.forget_data();
            }
        }
    }

    /// El editor (con los colores del tema actual y el texto que había) y el filtro de tablas.
    fn prepare_database_inputs(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let text = self.database_sql(cx);
        let colors = self.colors.syntax;
        let editor = cx.new(|cx| {
            let mut state = EditorState::new(window, cx)
                .tab_size(TabSize {
                    tab_size: 4,
                    hard_tabs: false,
                })
                .soft_wrap(true)
                .language("kuntur")
                .placeholder(t(T::DbEditorHint))
                .default_value(text);
            state.set_highlighter_factory(sql_highlighter(colors), cx);
            state
        });
        let events = cx.subscribe_in(&editor, window, |this, _, ev: &InputEvent, window, cx| {
            if matches!(ev, InputEvent::PressEnter { secondary: true, .. }) {
                this.run_database_sql(window, cx);
            }
        });
        self.database.editor = Some((editor, events));
        let filter = cx.new(|cx| InputState::new(window, cx).placeholder(t(T::DbFilter)));
        let events = cx.subscribe_in(&filter, window, |this, input, ev: &InputEvent, _, cx| {
            if matches!(ev, InputEvent::Change) {
                let query = input.read(cx).value();
                this.database.refilter(&query);
                cx.notify();
            }
        });
        self.database.filter = Some((filter, events));
    }

    fn database_sql(&self, cx: &App) -> String {
        self.database
            .editor
            .as_ref()
            .map_or_default(|(editor, _)| editor.read(cx).value().to_string())
    }

    /// Dónde va el teclado con la vista abierta.
    pub(super) fn focus_database(&self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(form) = &self.database.form {
            form.focus_first(window, cx);
        } else if let Some(prompt) = &self.database.password {
            prompt.input.update(cx, |s, cx| s.focus(window, cx));
        } else if let Some((editor, _)) = self
            .database
            .editor
            .as_ref()
            .filter(|_| self.database.selected.is_some())
        {
            editor.update(cx, |s, cx| s.focus(window, cx));
        } else {
            window.focus(&self.focus, cx);
        }
    }

    // ── Conexión ────────────────────────────────────────────────────────────

    fn selected_database(&self) -> Option<&DatabaseConfig> {
        let name = self.database.selected.as_deref()?;
        self.settings.databases.iter().find(|d| d.name == name)
    }

    fn database_secrets(&mut self) -> Arc<dyn SecretStore> {
        let store = self.database.secrets.get_or_insert_with(|| {
            if smoke_mode().is_some() {
                Arc::new(MemorySecrets::new())
            } else {
                system_store_for(SECRETS_SERVICE)
            }
        });
        Arc::clone(store)
    }

    /// Elige una conexión y lee sus tablas (pide la contraseña si hace falta).
    fn select_database(&mut self, name: &str, window: &mut Window, cx: &mut Context<Self>) {
        if self.database_busy(cx) {
            return;
        }
        self.database.forget_data();
        self.database.form = None;
        self.database.confirm_delete = None;
        self.database.selected = Some(name.to_string());
        let source = self.selected_database().map(|d| d.source.clone());
        if let Some(server) = source.as_ref().and_then(DatabaseSource::server)
            && let Some(account) = source.as_ref().and_then(db::password_account)
            && !self.database.passwords.contains_key(&account)
        {
            let saved = server.remember.then(|| self.database_secrets().get(&account)).flatten();
            let Some(password) = saved else {
                self.ask_database_password(None, window, cx);
                return;
            };
            self.database.passwords.insert(account, Zeroizing::new(password));
        }
        self.load_database_objects(window, cx);
        self.focus_database(window, cx);
    }

    fn ask_database_password(&mut self, error: Option<SharedString>, window: &mut Window, cx: &mut Context<Self>) {
        let input = cx.new(|cx| InputState::new(window, cx).masked(true).placeholder(t(T::DbPassword)));
        let events = cx.subscribe_in(&input, window, |this, _, ev: &InputEvent, window, cx| {
            if matches!(ev, InputEvent::PressEnter { .. }) {
                this.submit_database_password(window, cx);
            }
        });
        input.update(cx, |s, cx| s.focus(window, cx));
        self.database.password = Some(PasswordPrompt {
            input,
            error,
            _events: events,
        });
        cx.notify();
    }

    fn submit_database_password(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let account = self.selected_database().and_then(|d| db::password_account(&d.source));
        let (Some(prompt), Some(account)) = (self.database.password.take(), account) else {
            return;
        };
        let password = Zeroizing::new(prompt.input.read(cx).value().to_string());
        self.database.passwords.insert(account, password);
        self.load_database_objects(window, cx);
        self.focus_database(window, cx);
    }

    /// Destino de la conexión elegida, con su contraseña.
    fn database_target(&self) -> Option<Result<Target, SharedString>> {
        let source = &self.selected_database()?.source;
        let password = db::password_account(source).and_then(|a| self.database.passwords.get(&a));
        let password = password.map_or("", |p| p.as_str());
        Some(db::target(source, password).map_err(|e| e.to_string().into()))
    }

    fn load_database_objects(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let target = match self.database_target() {
            None => return,
            Some(Err(e)) => {
                self.database.objects = Load::Failed(e);
                cx.notify();
                return;
            }
            Some(Ok(target)) => target,
        };
        // Las posiciones cambian con la lista nueva.
        self.database.table = None;
        self.database.columns = Load::Idle;
        self.database.objects = Load::Loading;
        self.database.objects_task = Some(cx.spawn_in(window, async move |this, cx| {
            let found = cx
                .background_executor()
                .spawn(async move { kuntur_db::objects(&target) })
                .await;
            let _ = this.update_in(cx, |w, window, cx| w.database_objects_loaded(found, window, cx));
        }));
        cx.notify();
    }

    fn database_objects_loaded(
        &mut self,
        found: Result<Vec<Object>, DbError>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let source = self.selected_database().map(|d| d.source.clone());
        let account = source.as_ref().and_then(db::password_account);
        match found {
            Ok(objects) => {
                // Solo se recuerda una contraseña que funcionó.
                if let (Some(server), Some(account)) = (source.as_ref().and_then(DatabaseSource::server), &account)
                    && server.remember
                    && let Some(password) = self.database.passwords.get(account).cloned()
                {
                    let secrets = self.database_secrets();
                    if secrets.get(account).as_deref() != Some(password.as_str())
                        && secrets.set(account, &password).is_err()
                    {
                        self.show_notice(t(T::DbPasswordNotSaved), cx);
                    }
                }
                self.database.objects = Load::Ready(objects);
                let query = self.database.filter.as_ref().map(|(f, _)| f.read(cx).value());
                self.database.refilter(&query.unwrap_or_default());
            }
            Err(e) => {
                let message = SharedString::from(e.to_string());
                self.database.objects = Load::Failed(message.clone());
                if e.is_login_failed()
                    && let Some(account) = account
                {
                    self.database.passwords.remove(&account);
                    self.ask_database_password(Some(message), window, cx);
                }
            }
        }
        cx.notify();
    }

    /// Borra la conexión y su contraseña guardada, salvo que otra conexión use la misma.
    fn delete_database(&mut self, name: &str, cx: &mut Context<Self>) {
        let Some(at) = self.settings.databases.iter().position(|d| d.name == name) else {
            return;
        };
        let removed = self.settings.databases.remove(at);
        self.forget_unused_password(&removed.source);
        if self.database.selected.as_deref() == Some(name) {
            self.database.selected = None;
            self.database.forget_data();
        }
        self.database.confirm_delete = None;
        self.persist();
        cx.notify();
    }

    /// Olvida la contraseña de `source` si ya ninguna conexión la recuerda.
    fn forget_unused_password(&mut self, source: &DatabaseSource) {
        let Some(account) = db::password_account(source) else {
            return;
        };
        let used = self.settings.databases.iter().any(|d| {
            d.source.server().is_some_and(|s| s.remember) && db::password_account(&d.source).as_ref() == Some(&account)
        });
        if !used {
            self.database.passwords.remove(&account);
            self.database_secrets().delete(&account);
        }
    }

    // ── Tablas y consultas ──────────────────────────────────────────────────

    /// Clic en una tabla: sus columnas y sus primeras filas. Lo escrito a mano en el editor no se toca.
    fn open_database_table(&mut self, index: usize, window: &mut Window, cx: &mut Context<Self>) {
        if self.database.table == Some(index) {
            self.database.table = None;
            self.database.columns = Load::Idle;
            self.database.columns_task = None;
            cx.notify();
            return;
        }
        if self.database_busy(cx) {
            return;
        }
        let Some(object) = self.database.objects.ready().and_then(|o| o.get(index)).cloned() else {
            return;
        };
        let Some(Ok(target)) = self.database_target() else {
            return;
        };
        self.database.table = Some(index);
        self.database.columns = Load::Loading;
        let sql = kuntur_db::preview_sql(&target, &object, PREVIEW_ROWS);
        self.database.columns_task = Some(cx.spawn(async move |this, cx| {
            let found = cx
                .background_executor()
                .spawn(async move { kuntur_db::columns(&target, &object) })
                .await;
            let _ = this.update(cx, |w, cx| {
                w.database.columns = match found {
                    Ok(columns) => Load::Ready(columns),
                    Err(e) => Load::Failed(e.to_string().into()),
                };
                cx.notify();
            });
        }));
        let current = self.database_sql(cx);
        if let Some((editor, _)) = &self.database.editor
            && (current.trim().is_empty() || current == self.database.generated)
        {
            editor.update(cx, |s, cx| s.set_value(SharedString::from(sql.clone()), window, cx));
            self.database.generated.clone_from(&sql);
        }
        self.run_database_query(sql, window, cx);
    }

    /// ¿Hay una escritura en curso? Entonces avisa: hay que esperar o cancelarla.
    fn database_busy(&mut self, cx: &mut Context<Self>) -> bool {
        if self.database.writing {
            self.show_notice(t(T::DbBusy), cx);
        }
        self.database.writing
    }

    /// Ejecuta lo seleccionado en el editor o, sin selección, todo. Borrar tablas o cambiar una tabla
    /// entera pide confirmar antes.
    fn run_database_sql(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.database_busy(cx) {
            return;
        }
        let Some((editor, _)) = &self.database.editor else {
            return;
        };
        let state = editor.read(cx);
        let selected = state.selected_value();
        let sql = if selected.trim().is_empty() {
            state.value()
        } else {
            selected
        };
        let sql = sql.to_string();
        let read_only = self.selected_database().is_none_or(|d| d.read_only);
        match guard::danger(&sql).filter(|_| !read_only) {
            Some(danger) => {
                self.database.stop_query();
                self.database.pending = Some((sql, danger));
                window.focus(&self.focus, cx);
                cx.notify();
            }
            None => self.run_database_query(sql, window, cx),
        }
    }

    fn confirm_database_query(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some((sql, _)) = self.database.pending.take() {
            self.run_database_query(sql, window, cx);
            self.focus_database(window, cx);
        }
    }

    fn run_database_query(&mut self, sql: String, window: &mut Window, cx: &mut Context<Self>) {
        let Some(Ok(target)) = self.database_target() else {
            return;
        };
        let access = match self.selected_database() {
            Some(d) if !d.read_only => Access::ReadWrite,
            _ => Access::ReadOnly,
        };
        self.database.stop_query();
        let cancel = Cancel::default();
        self.database.cancel = cancel.clone();
        self.database.result = Load::Loading;
        self.database.scroll = UniformListScrollHandle::new();
        let new_schema = access == Access::ReadWrite && guard::changes_schema(&sql);
        self.database.writing = access == Access::ReadWrite && !guard::is_single_query(&sql);
        self.database.query_task = Some(cx.spawn_in(window, async move |this, cx| {
            let done = cx
                .background_executor()
                .spawn(async move {
                    let grid = kuntur_db::run(&target, &sql, access, &cancel)?;
                    let widths = db::column_widths(&grid);
                    Ok::<_, DbError>(ResultView { grid, widths })
                })
                .await;
            let _ = this.update_in(cx, |w, window, cx| {
                w.database.query_task = None;
                let hidden_write = std::mem::take(&mut w.database.writing) && !w.database.open;
                if hidden_write {
                    let text = match &done {
                        Ok(_) => t(T::DbWriteDone).to_string(),
                        Err(e) => format!("{}: {e}", t(T::DbWriteFailed)),
                    };
                    w.show_notice(text, cx);
                    w.database.forget_data();
                    return;
                }
                w.database.result = match done {
                    Ok(view) => Load::Ready(Rc::new(view)),
                    Err(e) => Load::Failed(e.to_string().into()),
                };
                // También si falló: las sentencias anteriores al error ya se aplicaron.
                if new_schema {
                    w.load_database_objects(window, cx);
                }
                cx.notify();
            });
        }));
        cx.notify();
    }

    fn cancel_database_query(&mut self, cx: &mut Context<Self>) {
        self.database.stop_query();
        self.database.result = Load::Failed(DbError::Cancelled.to_string().into());
        cx.notify();
    }

    fn select_database_row(&mut self, row: usize, window: &mut Window, cx: &mut Context<Self>) {
        self.database.row = Some(row);
        window.focus(&self.database.results_focus, cx);
        cx.notify();
    }

    // ── Teclado ─────────────────────────────────────────────────────────────

    /// F5 ejecuta; Esc cancela, cierra lo que esté abierto y al final la vista. En los resultados,
    /// ↑/↓ cambian de fila y Ctrl+C la copia.
    pub(super) fn on_database_key(&mut self, ev: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let m = ev.keystroke.modifiers;
        let key = ev.keystroke.key.as_str();
        match key {
            "escape" if !m.modified() => {
                if matches!(self.database.result, Load::Loading) {
                    self.cancel_database_query(cx);
                } else if self.database.pending.take().is_some() {
                    self.focus_database(window, cx);
                    cx.notify();
                } else if self.database.confirm_delete.take().is_some() {
                    cx.notify();
                } else if self.database.form.take().is_some()
                    || self.database.password.take().is_some()
                    || self.database.row.take().is_some()
                {
                    self.focus_database(window, cx);
                    cx.notify();
                } else {
                    self.close_database(window, cx);
                }
                return true;
            }
            "f5" if !m.modified() && self.database.form.is_none() => {
                self.run_database_sql(window, cx);
                return true;
            }
            "tab" if !m.control && !m.alt => {
                if let Some(form) = &self.database.form {
                    form.focus_next(m.shift, window, cx);
                    return true;
                }
            }
            _ => {}
        }
        if !self.database.results_focus.is_focused(window) {
            return false;
        }
        let Some(view) = self.database.result.ready().cloned() else {
            return false;
        };
        if let Some(down) = crate::keynav::vertical(key, m.modified()) {
            let last = view.grid.rows.len().saturating_sub(1);
            let row = match (self.database.row, down) {
                (None, _) => 0,
                (Some(row), true) => (row + 1).min(last),
                (Some(row), false) => row.saturating_sub(1),
            };
            if !view.grid.rows.is_empty() {
                self.database.row = Some(row);
                self.database.scroll.scroll_to_item(row, ScrollStrategy::Nearest);
                cx.notify();
            }
            return true;
        }
        if key == "c" && m.control && !m.shift && !m.alt {
            if let Some(row) = self.database.row.and_then(|r| view.grid.rows.get(r)) {
                cx.write_to_clipboard(ClipboardItem::new_string(db::row_as_tsv(row)));
                self.show_notice(t(T::DbRowCopied), cx);
            }
            return true;
        }
        false
    }

    // ── Prueba de humo ──────────────────────────────────────────────────────

    /// `KUNTUR_SMOKE_DATABASE`: ruta de una base SQLite inventada (abre su tabla «pedidos» y una
    /// fila), o "form" para el formulario. Nunca usa las conexiones del usuario.
    pub(super) fn smoke_database(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(mode) = smoke_mode() else {
            return;
        };
        self.config_path = None;
        let form = mode == "form";
        self.settings.databases = vec![
            DatabaseConfig {
                name: "Tienda de prueba".into(),
                read_only: false,
                source: DatabaseSource::Sqlite { path: mode },
            },
            DatabaseConfig {
                name: "Ventas (ejemplo)".into(),
                read_only: true,
                source: DatabaseSource::SqlServer(kuntur_config::ServerConfig {
                    server: r"servidor.ejemplo.test\SQLEXPRESS".into(),
                    database: "Ventas".into(),
                    user: Some("lector".into()),
                    trust_certificate: false,
                    allow_plaintext: false,
                    remember: false,
                }),
            },
        ];
        if form {
            self.settings.databases.remove(0);
        }
        self.open_database(window, cx);
        if form {
            self.edit_database("Ventas (ejemplo)", window, cx);
            return;
        }
        cx.spawn_in(window, async move |this, cx| {
            cx.background_executor().timer(Duration::from_secs(2)).await;
            let _ = this.update_in(cx, |w, window, cx| {
                let at = w
                    .database
                    .objects
                    .ready()
                    .and_then(|o| o.iter().position(|o| o.name == "pedidos"));
                if let Some(at) = at {
                    w.open_database_table(at, window, cx);
                }
            });
            cx.background_executor().timer(Duration::from_secs(1)).await;
            let _ = this.update_in(cx, |w, window, cx| w.select_database_row(2, window, cx));
        })
        .detach();
    }
}

//! Editor de prompt (Ctrl+Shift+G) y cola de prompts (Fase 2, mejoras 18 y 12) en el `Workspace`.
//!
//! - **Editor**: caja multilínea flotante sobre la parte baja de la terminal principal de la
//!   sesión activa (el `Textarea` de gpui-kit: mouse, selección, deshacer). Ctrl+Enter envía y
//!   Enter escribe una línea nueva (o al revés, con el ajuste `prompt_ctrl_enter_envia`); Alt+Enter
//!   encola; Esc cierra y guarda el borrador de la sesión. `@` abre los archivos de la carpeta de
//!   la sesión; ↑/↓ con la caja vacía recorren el historial de prompts de esa carpeta; pegar una
//!   imagen la guarda (PNG) y agrega su ruta al texto.
//! - **Enviar**: pegar con bracketed paste en la terminal y luego Enter (`paste_and_submit`, lo
//!   mismo que "Enviar al agente").
//! - **Cola**: los prompts encolados salen de a uno cuando el estado exacto del agente (ganchos /
//!   OSC 7501) pasa a "espera respuesta" o "terminó"; nunca mientras pide permiso. Sin timers
//!   propios: se mira en cada lote de eventos de los ganchos y en cada lectura del monitor.
//!
//! La lógica pura (teclas, `@`, historial, cola) está en `crate::prompt_editor`.

use std::path::PathBuf;
use std::sync::Arc;

use gpui_kit::component::input::{
    Enter, Escape, IndentInline, InputEvent, MoveDown, MoveUp, RopeExt as _, Textarea, TextareaState,
};
use kuntur_complete::history::dir_key;
use kuntur_complete::paths::{DirCache, Entry};
use kuntur_hook::{EventKind, HookEvent};

use super::*;
use crate::i18n::{T, t};
use crate::image_paste as ip;
use crate::prompt_editor::{self as pe, AtQuery, EnterAction, HistoryNav, Phase, PromptHistory, PromptQueue};

/// Ancho máximo del editor y del chip de la cola.
const EDITOR_MAX_WIDTH: f32 = 760.;
/// Caracteres del prompt que se ven en el chip de la cola.
const CHIP_PREVIEW: usize = 48;

/// Estado del editor, el historial y las colas.
#[derive(Default)]
pub(super) struct PromptState {
    editor: Option<OpenEditor>,
    /// Borradores de las sesiones (Esc cierra sin perder lo escrito).
    drafts: HashMap<u64, String>,
    queues: HashMap<u64, PromptQueue>,
    /// `None` hasta que se lee el archivo (una vez, en segundo plano).
    history: Option<PromptHistory>,
    loading: bool,
    nav: HistoryNav,
}

/// El editor abierto sobre una sesión.
struct OpenEditor {
    session: u64,
    input: Entity<TextareaState>,
    /// Carpeta de la sesión al abrir (para `@` y el historial).
    cwd: Option<PathBuf>,
    menu: Option<AtMenu>,
    /// Lo último que se leyó para el menú de `@` (carpeta y entradas).
    listing: Option<(PathBuf, Arc<[Entry]>)>,
    _changes: Subscription,
}

/// Menú de `@` abierto.
struct AtMenu {
    query: AtQuery,
    items: Vec<Entry>,
    selected: usize,
}

/// Archivo del historial: en la carpeta de datos de Kuntur (no en `config.toml`); en las pruebas de
/// humo, uno aparte en la carpeta temporal.
fn history_path() -> PathBuf {
    let dir = if crate::monitor::in_smoke_test() {
        std::env::temp_dir().join("kuntur-smoke")
    } else {
        kuntur_config::dirs::local_dir()
    };
    dir.join("prompts.json")
}

impl Workspace {
    // ── Abrir y cerrar ──────────────────────────────────────────────────────

    /// Ctrl+Shift+G: abre el editor sobre la sesión activa; si ya está abierto, le da el foco o (con el
    /// foco) lo cierra guardando el borrador.
    pub(super) fn toggle_prompt_editor(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(session) = self.sessions.active_id() else {
            return;
        };
        if let Some(ed) = self.prompt.editor.as_ref().filter(|e| e.session == session) {
            let input = ed.input.clone();
            if input.read(cx).focus_handle(cx).is_focused(window) {
                self.close_prompt_editor(true, window, cx);
            } else {
                input.update(cx, |s, cx| s.focus(window, cx));
            }
            return;
        }
        self.open_prompt_editor(session, window, cx);
    }

    fn open_prompt_editor(&mut self, session: u64, window: &mut Window, cx: &mut Context<Self>) {
        // Otro editor abierto (otra sesión): se guarda su borrador.
        if self.prompt.editor.is_some() {
            self.close_prompt_editor(false, window, cx);
        }
        let draft = self.prompt.drafts.remove(&session).unwrap_or_default();
        let input = cx.new(|cx| {
            TextareaState::new(window, cx)
                .auto_grow(3, 12)
                .placeholder(t(T::PromptPlaceholder))
        });
        input.update(cx, |s, cx| {
            if !draft.is_empty() {
                s.set_value(SharedString::from(draft.clone()), window, cx);
                let end = s.text().offset_to_position(draft.len());
                s.set_cursor_position(end, window, cx);
            }
            s.focus(window, cx);
        });
        let changes = cx.subscribe_in(&input, window, |this, _, ev: &InputEvent, _, cx| {
            if matches!(ev, InputEvent::Change) {
                this.prompt_changed(cx);
            }
        });
        let cwd = self
            .terminal(session, false)
            .and_then(|v| v.read(cx).cwd())
            .filter(|_| self.sessions.get(session).is_some_and(|e| e.value.remote.is_none()));
        self.prompt.nav.reset();
        self.prompt.editor = Some(OpenEditor {
            session,
            input,
            cwd,
            menu: None,
            listing: None,
            _changes: changes,
        });
        self.load_prompt_history(cx);
        cx.notify();
    }

    /// Agrega `text` al final del editor de prompt de la sesión activa (lo abre si hace falta) y le
    /// da el foco (0.6.0: «Preguntar al agente» desde el editor de archivos). `rel` recibe la
    /// carpeta de la sesión y arma el texto (rutas relativas a ella).
    pub(super) fn add_to_prompt(
        &mut self,
        rel: impl FnOnce(Option<&std::path::Path>) -> String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(session) = self.sessions.active_id() else {
            return;
        };
        if self.prompt.editor.as_ref().is_none_or(|e| e.session != session) {
            self.open_prompt_editor(session, window, cx);
        }
        let Some(ed) = &self.prompt.editor else {
            return;
        };
        let text = rel(ed.cwd.as_deref());
        ed.input.update(cx, |s, cx| {
            let current = s.value().to_string();
            let sep = if current.is_empty() || current.ends_with(char::is_whitespace) {
                ""
            } else {
                " "
            };
            let end = s.text().offset_to_position(current.len());
            s.set_cursor_position(end, window, cx);
            s.insert(format!("{sep}{text} "), window, cx);
            s.focus(window, cx);
        });
        cx.notify();
    }

    /// Cierra el editor; `keep` guarda lo escrito como borrador de la sesión. Con `refocus`, la
    /// terminal recupera el teclado.
    fn close_prompt_editor(&mut self, refocus: bool, window: &mut Window, cx: &mut Context<Self>) {
        self.close_prompt_editor_inner(true, cx);
        if refocus {
            self.focus_active(window, cx);
        }
        cx.notify();
    }

    fn close_prompt_editor_inner(&mut self, keep: bool, cx: &mut Context<Self>) {
        let Some(ed) = self.prompt.editor.take() else {
            return;
        };
        let text = ed.input.read(cx).value().to_string();
        if keep && !text.trim().is_empty() {
            self.prompt.drafts.insert(ed.session, text);
        } else {
            self.prompt.drafts.remove(&ed.session);
        }
    }

    // ── Teclado ─────────────────────────────────────────────────────────────

    /// Teclas que no son atajos de la caja: Alt+Enter (encolar) y Ctrl+Shift+G (cerrar). Solo con el
    /// foco en el editor.
    pub(super) fn prompt_editor_key(&mut self, ev: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let Some(ed) = &self.prompt.editor else {
            return false;
        };
        if !ed.input.read(cx).focus_handle(cx).is_focused(window) {
            return false;
        }
        let ks = &ev.keystroke;
        let m = ks.modifiers;
        match ks.key.as_str() {
            "enter" if m.alt && !m.control && !m.shift => {
                self.submit_prompt(true, window, cx);
                true
            }
            "g" if m.control && m.shift && !m.alt => {
                self.close_prompt_editor(true, window, cx);
                true
            }
            _ => false,
        }
    }

    fn on_prompt_enter(&mut self, action: &Enter, window: &mut Window, cx: &mut Context<Self>) {
        if !action.secondary && !action.shift && self.accept_prompt_menu(window, cx) {
            cx.stop_propagation();
            return;
        }
        let press = pe::EnterPress {
            ctrl: action.secondary,
            shift: action.shift,
        };
        match pe::enter_action(press, pe::SendKey::from_setting(self.settings.prompt_ctrl_enter)) {
            EnterAction::Send => {
                cx.stop_propagation();
                self.submit_prompt(false, window, cx);
            }
            // Ctrl+Enter como línea nueva (con el ajuste al revés): la caja no lo hace sola.
            EnterAction::NewLine if action.secondary => {
                cx.stop_propagation();
                if let Some(ed) = &self.prompt.editor {
                    ed.input.update(cx, |s, cx| s.insert("\n", window, cx));
                }
            }
            EnterAction::NewLine => {}
        }
    }

    fn on_prompt_escape(&mut self, _: &Escape, window: &mut Window, cx: &mut Context<Self>) {
        cx.stop_propagation();
        if let Some(ed) = self.prompt.editor.as_mut()
            && ed.menu.take().is_some()
        {
            cx.notify();
            return;
        }
        self.close_prompt_editor(true, window, cx);
    }

    fn on_prompt_tab(&mut self, _: &IndentInline, window: &mut Window, cx: &mut Context<Self>) {
        if self.accept_prompt_menu(window, cx) {
            cx.stop_propagation();
        }
    }

    /// ↑/↓: mueven el menú de `@`; con la caja vacía (o mostrando un prompt del historial),
    /// recorren el historial; si no, mueven el cursor como siempre.
    fn on_prompt_arrow(&mut self, up: bool, window: &mut Window, cx: &mut Context<Self>) {
        let Some(ed) = self.prompt.editor.as_mut() else {
            return;
        };
        if let Some(menu) = ed.menu.as_mut().filter(|m| !m.items.is_empty()) {
            let n = menu.items.len();
            menu.selected = if up {
                (menu.selected + n - 1) % n
            } else {
                (menu.selected + 1) % n
            };
            cx.stop_propagation();
            cx.notify();
            return;
        }
        let current = ed.input.read(cx).value().to_string();
        let key = ed
            .cwd
            .as_deref()
            .map(|p| dir_key(&p.to_string_lossy()))
            .unwrap_or_default();
        let entries = self.prompt.history.as_ref().map_or(&[][..], |h| h.entries(&key));
        let next = if up {
            self.prompt.nav.up(entries, &current)
        } else {
            self.prompt.nav.down(entries, &current)
        };
        let Some(text) = next else {
            return;
        };
        cx.stop_propagation();
        ed.input.update(cx, |s, cx| {
            s.set_value(SharedString::from(text.clone()), window, cx);
            let end = s.text().offset_to_position(text.len());
            s.set_cursor_position(end, window, cx);
        });
        cx.notify();
    }

    // ── @archivo ────────────────────────────────────────────────────────────

    /// El texto cambió: el menú de `@` sigue lo que se escribe (la carpeta se lee en segundo plano
    /// y solo si cambió).
    fn prompt_changed(&mut self, cx: &mut Context<Self>) {
        let Some(ed) = self.prompt.editor.as_mut() else {
            return;
        };
        let (text, cursor) = {
            let s = ed.input.read(cx);
            (s.value().to_string(), s.cursor())
        };
        let query = ed.cwd.as_ref().and_then(|_| pe::at_query(&text, cursor));
        let Some((query, cwd)) = query.zip(ed.cwd.clone()) else {
            if ed.menu.take().is_some() {
                cx.notify();
            }
            return;
        };
        let dir = cwd.join(&query.dir);
        match &ed.listing {
            Some((read, entries)) if *read == dir => {
                let items = pe::menu_entries(entries, &query.prefix);
                let selected = ed
                    .menu
                    .as_ref()
                    .map_or(0, |m| m.selected.min(items.len().saturating_sub(1)));
                ed.menu = Some(AtMenu { query, items, selected });
                cx.notify();
            }
            _ => {
                ed.menu = Some(AtMenu {
                    query,
                    items: Vec::new(),
                    selected: 0,
                });
                let session = ed.session;
                cx.spawn(async move |this, cx| {
                    let read = dir.clone();
                    let entries = cx
                        .background_executor()
                        .spawn(async move { DirCache::default().list(&read) })
                        .await;
                    let _ = this.update(cx, |w, cx| {
                        if let Some(ed) = w.prompt.editor.as_mut().filter(|e| e.session == session) {
                            ed.listing = Some((dir, entries));
                            w.prompt_changed(cx);
                        }
                    });
                })
                .detach();
                cx.notify();
            }
        }
    }

    /// Enter o Tab con el menú de `@` abierto: la elección reemplaza lo escrito.
    fn accept_prompt_menu(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let Some(ed) = self.prompt.editor.as_mut() else {
            return false;
        };
        let Some(menu) = ed.menu.take() else {
            return false;
        };
        let Some(entry) = menu.items.get(menu.selected).cloned() else {
            return false;
        };
        let input = ed.input.clone();
        input.update(cx, |s, cx| {
            let (text, cursor) = (s.value().to_string(), s.cursor());
            let (new_text, at) = pe::apply_choice(&text, cursor, &menu.query, &entry);
            s.set_value(SharedString::from(new_text), window, cx);
            let pos = s.text().offset_to_position(at);
            s.set_cursor_position(pos, window, cx);
        });
        // Una carpeta deja el menú abierto con su contenido.
        self.prompt_changed(cx);
        cx.notify();
        true
    }

    fn pick_prompt_menu(&mut self, index: usize, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(menu) = self.prompt.editor.as_mut().and_then(|e| e.menu.as_mut()) {
            menu.selected = index;
        }
        self.accept_prompt_menu(window, cx);
        if let Some(ed) = &self.prompt.editor {
            ed.input.update(cx, |s, cx| s.focus(window, cx));
        }
    }

    // ── Imágenes ────────────────────────────────────────────────────────────

    /// Ctrl+V con una imagen (sin texto): se guarda como PNG (≤ 2000 px, como al pegarla en la
    /// terminal) y su ruta se agrega al prompt. En una sesión remota no se ofrece.
    fn paste_prompt_image(&mut self, bytes: Vec<u8>, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let Some(ed) = &self.prompt.editor else {
            return false;
        };
        if ed.cwd.is_none() {
            return false;
        }
        cx.spawn_in(window, async move |this, cx| {
            let saved = cx
                .background_executor()
                .spawn(async move {
                    let prepared = ip::prepare_png(&bytes)?;
                    ip::save(&ip::captures_dir(), &prepared.png, &ip::capture_name_now()).map_err(|e| e.to_string())
                })
                .await;
            let _ = this.update_in(cx, |w, window, cx| match saved {
                Ok(path) => {
                    let text = ip::paths_text(&[path.to_string_lossy().into_owned()], ip::Target::Agent);
                    if let Some(ed) = &w.prompt.editor {
                        ed.input.update(cx, |s, cx| s.insert(text, window, cx));
                    }
                    w.show_notice(t(T::PromptImageSaved), cx);
                }
                Err(e) => w.show_notice(format!("{}: {e}", t(T::ImageFailed)), cx),
            });
        })
        .detach();
        true
    }

    // ── Enviar y encolar ────────────────────────────────────────────────────

    /// Ctrl+Enter (o Enter) envía; Alt+Enter (`queue`) encola. Lo enviado entra al historial de la
    /// carpeta de la sesión.
    fn submit_prompt(&mut self, queue: bool, window: &mut Window, cx: &mut Context<Self>) {
        let Some(ed) = &self.prompt.editor else {
            return;
        };
        let Some(prompt) = pe::clean_prompt(&ed.input.read(cx).value()) else {
            return;
        };
        let (session, cwd) = (ed.session, ed.cwd.clone());
        if queue {
            let q = self.prompt.queues.entry(session).or_default();
            if !q.push(prompt.clone()) {
                self.show_notice(t(T::PromptQueueFull), cx);
                return;
            }
        }
        self.close_prompt_editor_inner(false, cx);
        self.remember_prompt(cwd, &prompt);
        if queue {
            // Si el agente ya está esperando, sale enseguida.
            self.flush_prompt_queues(cx);
        } else {
            self.deliver_prompt(session, prompt, cx);
        }
        self.focus_active(window, cx);
        cx.notify();
    }

    /// Pega el prompt en la terminal principal de la sesión (bracketed paste) y luego Enter.
    fn deliver_prompt(&self, session: u64, prompt: String, cx: &App) {
        if let Some(view) = self.terminal(session, false) {
            view.read(cx).paste_and_submit(prompt);
        }
    }

    /// Agrega al historial de la carpeta y lo guarda en segundo plano.
    fn remember_prompt(&mut self, cwd: Option<PathBuf>, prompt: &str) {
        let Some(cwd) = cwd else {
            return;
        };
        let history = self.prompt.history.get_or_insert_with(PromptHistory::default);
        history.push(&dir_key(&cwd.to_string_lossy()), prompt);
        // Mientras se lee el archivo no se escribe (se perdería lo de antes); lo nuevo queda en
        // memoria y se guarda con el próximo envío.
        if self.prompt.loading {
            return;
        }
        let json = history.to_json();
        std::thread::spawn(move || {
            let path = history_path();
            if let Some(dir) = path.parent() {
                let _ = std::fs::create_dir_all(dir);
            }
            let _ = std::fs::write(path, json);
        });
    }

    /// Lee el historial una sola vez, en segundo plano.
    fn load_prompt_history(&mut self, cx: &mut Context<Self>) {
        if self.prompt.history.is_some() || self.prompt.loading {
            return;
        }
        self.prompt.loading = true;
        cx.spawn(async move |this, cx| {
            let loaded = cx
                .background_executor()
                .spawn(async move {
                    std::fs::read_to_string(history_path())
                        .map(|t| PromptHistory::from_json(&t))
                        .unwrap_or_default()
                })
                .await;
            let _ = this.update(cx, |w, _| {
                w.prompt.loading = false;
                // Lo enviado mientras se leía se agrega a lo leído.
                let mut history = loaded;
                if let Some(pending) = w.prompt.history.take() {
                    history.merge(&pending);
                }
                w.prompt.history = Some(history);
            });
        })
        .detach();
    }

    // ── Cola ────────────────────────────────────────────────────────────────

    /// Un evento de los ganchos: si es el prompt de una sesión con cola, el agente empezó el turno.
    pub(super) fn note_queue_event(&mut self, ev: &HookEvent) {
        if ev.kind != EventKind::Prompt || ev.agent_id.is_some() || self.prompt.queues.is_empty() {
            return;
        }
        let session = self
            .prompt
            .queues
            .keys()
            .copied()
            .find(|&id| self.token_of(id, false).is_some_and(|t| *t == ev.pane));
        if let Some(q) = session.and_then(|id| self.prompt.queues.get_mut(&id)) {
            q.turn_started();
        }
    }

    /// Con el estado exacto de cada agente: envía lo que corresponda de cada cola. Se llama al
    /// llegar eventos de los ganchos y en cada lectura del monitor (sin timers propios).
    pub(super) fn flush_prompt_queues(&mut self, cx: &mut Context<Self>) {
        if self.prompt.queues.is_empty() {
            return;
        }
        let sessions = &self.sessions;
        self.prompt
            .queues
            .retain(|id, q| !q.is_empty() && sessions.get(*id).is_some());
        let ids: Vec<u64> = self.prompt.queues.keys().copied().collect();
        let mut sent = false;
        for id in ids {
            let phase = Phase::from_exact(self.exact_state_of(id, false));
            let next = self.prompt.queues.get_mut(&id).and_then(|q| q.on_phase(phase));
            if let Some(prompt) = next {
                self.deliver_prompt(id, prompt, cx);
                sent = true;
            }
        }
        if sent {
            cx.notify();
        }
    }

    fn prompt_send_now(&mut self, session: u64, cx: &mut Context<Self>) {
        if let Some(prompt) = self.prompt.queues.get_mut(&session).and_then(PromptQueue::take_now) {
            self.deliver_prompt(session, prompt, cx);
        }
        cx.notify();
    }

    fn prompt_remove_queued(&mut self, session: u64, cx: &mut Context<Self>) {
        if let Some(q) = self.prompt.queues.get_mut(&session) {
            q.remove_front();
        }
        cx.notify();
    }

    // ── Dibujo ──────────────────────────────────────────────────────────────

    /// El chip de la cola y el editor, abajo y centrados sobre la terminal principal de la sesión.
    pub(super) fn render_prompt_overlay(&self, session: u64, cx: &mut Context<Self>) -> Option<AnyElement> {
        let editor = self.prompt.editor.as_ref().filter(|e| e.session == session);
        let queue = self.prompt.queues.get(&session).filter(|q| !q.is_empty());
        if editor.is_none() && queue.is_none() {
            return None;
        }
        let chip = queue.map(|q| self.render_queue_chip(session, q, cx));
        let card = editor.map(|ed| self.render_prompt_card(ed, cx));
        Some(
            v_flex()
                .absolute()
                .left_0()
                .right_0()
                .bottom(px(14.))
                .px(px(18.))
                .gap(px(8.))
                .items_center()
                .children(chip)
                .children(card)
                .into_any_element(),
        )
    }

    fn render_prompt_card(&self, ed: &OpenEditor, cx: &mut Context<Self>) -> AnyElement {
        let c = &self.colors;
        let title = format!("{} {}", t(T::PromptTitle), self.tab_label(ed.session, cx));
        let hint = if self.settings.prompt_ctrl_enter {
            t(T::PromptHintCtrlEnter)
        } else {
            t(T::PromptHintEnter)
        };
        let weak = cx.entity().downgrade();
        let textarea = Textarea::new(&ed.input)
            .appearance(false)
            .on_paste(move |item, window, cx| {
                let image = item.entries().iter().find_map(|e| match e {
                    ClipboardEntry::Image(img) => Some(img.bytes.clone()),
                    _ => None,
                });
                match image {
                    Some(bytes) if item.text().is_none() => weak
                        .update(cx, |w, cx| w.paste_prompt_image(bytes, window, cx))
                        .unwrap_or(false),
                    _ => false,
                }
            });
        let field = div()
            .id("prompt-field")
            .px(px(12.))
            .py(px(8.))
            .text_size(px(13.5))
            .text_color(c.text)
            .capture_action(cx.listener(Self::on_prompt_enter))
            .capture_action(cx.listener(Self::on_prompt_escape))
            .capture_action(cx.listener(Self::on_prompt_tab))
            .capture_action(cx.listener(|this, _: &MoveUp, window, cx| this.on_prompt_arrow(true, window, cx)))
            .capture_action(cx.listener(|this, _: &MoveDown, window, cx| this.on_prompt_arrow(false, window, cx)))
            .child(textarea);
        let header = h_flex()
            .px(px(12.))
            .pt(px(9.))
            .gap(px(8.))
            .items_center()
            .text_size(px(11.5))
            .child(Icon::new(IconName::Pencil).size(px(13.)).text_color(c.accent))
            .child(
                div()
                    .min_w_0()
                    .whitespace_nowrap()
                    .overflow_hidden()
                    .text_ellipsis()
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(c.text)
                    .child(title),
            )
            .child(div().flex_1())
            .child(
                div()
                    .flex_shrink_0()
                    .whitespace_nowrap()
                    .text_size(px(11.))
                    .text_color(c.muted)
                    .child(hint),
            );
        let footer = h_flex()
            .px(px(10.))
            .pb(px(8.))
            .gap(px(6.))
            .justify_end()
            .child(
                self.prompt_button("prompt-queue-btn", t(T::PromptQueueAction), false, cx)
                    .on_click(cx.listener(|this, _, window, cx| this.submit_prompt(true, window, cx))),
            )
            .child(
                self.prompt_button("prompt-send-btn", t(T::PromptSend), true, cx)
                    .on_click(cx.listener(|this, _, window, cx| this.submit_prompt(false, window, cx))),
            );
        v_flex()
            .id(("prompt-editor", ed.session))
            .w_full()
            .max_w(px(EDITOR_MAX_WIDTH))
            .bg(c.popover)
            .border_1()
            .border_color(c.accent.opacity(0.55))
            .rounded(px(10.))
            .shadow(crate::motion::popover_shadow(c.light))
            .overflow_hidden()
            .occlude()
            .font_family(self.ui_font.clone())
            .child(header)
            .children(ed.menu.as_ref().map(|m| self.render_at_menu(m, cx)))
            .child(field)
            .child(footer)
            .into_any_element()
    }

    /// Botón chico del editor y del chip; `primary` con el color de acento.
    fn prompt_button(&self, id: impl Into<ElementId>, label: &'static str, primary: bool, _: &App) -> Stateful<Div> {
        let c = &self.colors;
        let hover = c.hover;
        div()
            .id(id)
            .flex_shrink_0()
            .px(px(10.))
            .h(px(24.))
            .flex()
            .items_center()
            .rounded(px(6.))
            .text_size(px(12.))
            .cursor_pointer()
            .map(|this| {
                if primary {
                    this.bg(c.accent).text_color(white()).hover(|s| s.opacity(0.9))
                } else {
                    this.border_1()
                        .border_color(c.border)
                        .text_color(c.text)
                        .hover(move |s| s.bg(hover))
                }
            })
            .child(label)
    }

    fn render_at_menu(&self, menu: &AtMenu, cx: &mut Context<Self>) -> AnyElement {
        let c = &self.colors;
        if menu.items.is_empty() {
            return div()
                .px(px(14.))
                .pt(px(6.))
                .text_size(px(12.))
                .text_color(c.muted)
                .child(t(T::PromptNoFiles))
                .into_any_element();
        }
        let light = self.theme.is_light();
        let rows: Vec<AnyElement> = menu
            .items
            .iter()
            .enumerate()
            .map(|(i, e)| {
                let selected = i == menu.selected;
                let kind = if e.is_dir {
                    crate::file_icons::Entry::Dir
                } else {
                    crate::file_icons::Entry::File
                };
                let style = crate::file_icons::file_style(&e.name, kind);
                let color = match style.color {
                    Some(hex) => rgb(crate::file_icons::for_theme(hex, light)).into(),
                    None if e.is_dir => c.accent,
                    None => c.muted,
                };
                let label = format!(
                    "{}{}{}",
                    menu.query.dir.replace('\\', "/"),
                    e.name,
                    if e.is_dir { "/" } else { "" }
                );
                let hover = c.hover;
                h_flex()
                    .id(("prompt-at", i))
                    .h(px(24.))
                    .px(px(8.))
                    .gap(px(8.))
                    .items_center()
                    .rounded(px(6.))
                    .text_size(px(12.5))
                    .cursor_pointer()
                    .map(|this| {
                        if selected {
                            this.bg(c.accent.opacity(0.22)).text_color(c.text)
                        } else {
                            this.text_color(c.text).hover(move |s| s.bg(hover))
                        }
                    })
                    .child(Icon::new(style.icon).size(px(14.)).flex_shrink_0().text_color(color))
                    .child(
                        div()
                            .min_w_0()
                            .whitespace_nowrap()
                            .overflow_hidden()
                            .text_ellipsis()
                            .child(label),
                    )
                    .on_click(cx.listener(move |this, _, window, cx| this.pick_prompt_menu(i, window, cx)))
                    .into_any_element()
            })
            .collect();
        v_flex()
            .mx(px(8.))
            .mt(px(6.))
            .p(px(4.))
            .gap(px(1.))
            .rounded(px(8.))
            .bg(c.surface_2)
            .border_1()
            .border_color(c.border)
            .children(rows)
            .into_any_element()
    }

    fn render_queue_chip(&self, session: u64, q: &PromptQueue, cx: &mut Context<Self>) -> AnyElement {
        let c = &self.colors;
        let preview = q.front().map(|p| pe::preview(p, CHIP_PREVIEW)).unwrap_or_default();
        h_flex()
            .id(("prompt-queue", session))
            .max_w(px(EDITOR_MAX_WIDTH))
            .pl(px(12.))
            .pr(px(6.))
            .py(px(5.))
            .gap(px(8.))
            .items_center()
            .bg(c.popover)
            .border_1()
            .border_color(c.border)
            .rounded(px(18.))
            .shadow(crate::motion::popover_shadow(c.light))
            .occlude()
            .font_family(self.ui_font.clone())
            .text_size(px(12.))
            .tooltip(|window, cx| Tooltip::new(t(T::PromptQueueWaits)).build(window, cx))
            .child(
                Icon::new(IconName::Inbox)
                    .size(px(14.))
                    .flex_shrink_0()
                    .text_color(c.accent),
            )
            .child(
                div()
                    .flex_shrink_0()
                    .whitespace_nowrap()
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(c.text)
                    .child(format!("{} {}", q.len(), t(T::PromptQueued))),
            )
            .child(
                div()
                    .min_w_0()
                    .whitespace_nowrap()
                    .overflow_hidden()
                    .text_ellipsis()
                    .text_color(c.muted)
                    .child(format!("· {preview}")),
            )
            .child(
                self.prompt_button(("prompt-send-now", session), t(T::PromptSendNow), true, cx)
                    .on_click(cx.listener(move |this, _, _, cx| this.prompt_send_now(session, cx))),
            )
            .child(
                self.prompt_button(("prompt-remove", session), t(T::PromptRemove), false, cx)
                    .on_click(cx.listener(move |this, _, _, cx| this.prompt_remove_queued(session, cx))),
            )
            .into_any_element()
    }

    /// Marca de la fila de la sesión en la barra lateral: cuántos prompts tiene en cola.
    pub(super) fn prompt_queue_mark(&self, session: u64, selected: bool) -> Option<AnyElement> {
        let n = self.prompt.queues.get(&session).map_or(0, PromptQueue::len);
        if n == 0 {
            return None;
        }
        let c = &self.colors;
        let color = if selected { white() } else { c.accent };
        Some(
            h_flex()
                .flex_shrink_0()
                .gap(px(3.))
                .items_center()
                .text_size(px(10.5))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(color)
                .child(Icon::new(IconName::Inbox).size(px(11.)))
                .child(n.to_string())
                .into_any_element(),
        )
    }

    // ── Prueba de humo ──────────────────────────────────────────────────────

    /// `KUNTUR_SMOKE_PROMPT_EDITOR=<texto>` (`\n` literal = salto de línea): a los ~5 s abre el
    /// editor en la primera sesión con ese texto (si termina en `@algo`, con el menú de archivos).
    /// `KUNTUR_SMOKE_PROMPT_QUEUE=<texto>` (`|` separa prompts): a los ~5 s los encola en la primera
    /// sesión (con `-AgentEvents`, su agente sigue trabajando y la cola espera). Todo SINTÉTICO; no
    /// se guarda nada en la configuración real.
    pub(super) fn smoke_prompt_editor(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let editor = std::env::var("KUNTUR_SMOKE_PROMPT_EDITOR").ok();
        let queue = std::env::var("KUNTUR_SMOKE_PROMPT_QUEUE").ok();
        if editor.is_none() && queue.is_none() {
            return;
        }
        self.config_path = None;
        cx.spawn_in(window, async move |this, cx| {
            cx.background_executor().timer(Duration::from_millis(5_000)).await;
            let _ = this.update_in(cx, |w, window, cx| {
                let Some(first) = w.sessions.iter().next().map(|e| e.id) else {
                    return;
                };
                w.sessions.activate_index(0);
                if let Some(items) = &queue {
                    let q = w.prompt.queues.entry(first).or_default();
                    for p in items.split('|') {
                        q.push(p.replace("\\n", "\n"));
                    }
                    w.flush_prompt_queues(cx);
                }
                if let Some(text) = &editor {
                    w.open_prompt_editor(first, window, cx);
                    let text = text.replace("\\n", "\n");
                    if let Some(ed) = &w.prompt.editor {
                        ed.input.update(cx, |s, cx| {
                            s.set_value(SharedString::from(text.clone()), window, cx);
                            let end = s.text().offset_to_position(text.len());
                            s.set_cursor_position(end, window, cx);
                        });
                    }
                    w.prompt_changed(cx);
                }
                cx.notify();
            });
        })
        .detach();
    }
}

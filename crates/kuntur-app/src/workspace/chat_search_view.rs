//! "Buscar en mis chats" (0.10.0; Ctrl+Shift+S): lo que se habló con cualquier agente, y Enter para
//! seguir ese chat. La búsqueda está en `kuntur_usage::chats` y corre en segundo plano; cada letra
//! nueva cancela la anterior.

use std::ops::ControlFlow;
use std::sync::atomic::{AtomicBool, Ordering};

use kuntur_agents::ShellFlavor;
use kuntur_usage::AgentKind;
use kuntur_usage::chats::{ChatHit, ChatSources, Query, SEARCHABLE};

use super::*;
use crate::i18n::{T, t};

const WIDTH: f32 = 760.;
/// Separación entre la barra de título y la ventana.
const TOP: f32 = 48.;
const FIELD_HEIGHT: f32 = 56.;
const PILLS_HEIGHT: f32 = 40.;
const FOOTER_HEIGHT: f32 = 36.;
const LIST_MAX: f32 = 440.;
/// Chats que se muestran como mucho.
const MAX_HITS: usize = 60;
const MAX_QUERY: usize = 120;
/// Espera tras la última letra antes de leer el disco.
const DEBOUNCE: Duration = Duration::from_millis(220);

#[derive(Default)]
pub(super) struct ChatSearch {
    pub(super) open: bool,
    query: String,
    agent: Option<AgentKind>,
    hits: Vec<ChatHit>,
    selected: usize,
    /// Búsqueda en curso. Al soltarla se cancela.
    running: Option<Running>,
    scroll: ScrollHandle,
}

struct Running {
    cancel: Arc<AtomicBool>,
    _task: Task<()>,
}

impl Drop for Running {
    fn drop(&mut self) {
        self.cancel.store(true, Ordering::Relaxed);
    }
}

/// Dónde se busca. Las pruebas de humo nunca miran el historial real: solo el inventado.
fn chat_sources(home: Option<&Path>) -> Option<ChatSources> {
    if crate::monitor::in_smoke_test() {
        let home = std::env::var_os("KUNTUR_SMOKE_CHATS_HOME")?;
        return Some(ChatSources::under_home(Path::new(&home)));
    }
    home.map(ChatSources::under_home)
}

impl Workspace {
    // ── Abrir, buscar y cerrar ──────────────────────────────────────────────

    pub(super) fn open_chat_search(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.palette = None;
        self.overview = None;
        self.connections.open = false;
        self.mcp.open = false;
        self.settings_panel.open = false;
        self.inbox.open = false;
        self.chat_search = ChatSearch {
            open: true,
            ..ChatSearch::default()
        };
        window.focus(&self.focus, cx);
        cx.notify();
    }

    fn close_chat_search(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        // Suelta también los resultados y la lectura en curso.
        self.chat_search = ChatSearch::default();
        self.focus_active(window, cx);
        cx.notify();
    }

    pub(super) fn toggle_chat_search(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.chat_search.open {
            self.close_chat_search(window, cx);
        } else {
            self.open_chat_search(window, cx);
        }
    }

    /// Busca lo que hay en el campo, desde cero.
    fn run_chat_search(&mut self, cx: &mut Context<Self>) {
        let s = &mut self.chat_search;
        s.running = None;
        s.selected = 0;
        s.scroll.scroll_to_item(0);
        let (Some(query), Some(sources)) = (Query::parse(&s.query), chat_sources(self.home.as_deref())) else {
            s.hits.clear();
            cx.notify();
            return;
        };
        let agent = s.agent;
        let cancel = Arc::new(AtomicBool::new(false));
        let stop = Arc::clone(&cancel);
        let (tx, rx) = smol::channel::bounded::<ChatHit>(MAX_HITS);
        let task = cx.spawn(async move |this, cx| {
            cx.background_executor().timer(DEBOUNCE).await;
            let reading = cx.background_executor().spawn(async move {
                let mut left = MAX_HITS;
                kuntur_usage::chats::search(&sources, &query, agent, &stop, |mut hit| {
                    // Un token pegado en un chat no tiene por qué verse aquí.
                    hit.snippet = kuntur_audit::redact::redact_text(&hit.snippet).into_owned();
                    hit.title = kuntur_audit::redact::redact_text(&hit.title).into_owned();
                    left = left.saturating_sub(1);
                    if tx.try_send(hit).is_err() || left == 0 {
                        ControlFlow::Break(())
                    } else {
                        ControlFlow::Continue(())
                    }
                });
            });
            // Los resultados viejos se quedan a la vista hasta que llega el primero nuevo.
            let mut fresh = Vec::new();
            while let Ok(hit) = rx.recv().await {
                fresh.push(hit);
                fresh.extend(std::iter::from_fn(|| rx.try_recv().ok()));
                fresh.sort_by_key(|h| std::cmp::Reverse(h.ts));
                let shown = fresh.clone();
                if this.update(cx, |w, cx| w.show_chat_hits(shown, cx)).is_err() {
                    return;
                }
            }
            reading.await;
            let _ = this.update(cx, |w, cx| {
                w.chat_search.running = None;
                w.show_chat_hits(fresh, cx);
            });
        });
        s.running = Some(Running { cancel, _task: task });
        cx.notify();
    }

    fn show_chat_hits(&mut self, hits: Vec<ChatHit>, cx: &mut Context<Self>) {
        let s = &mut self.chat_search;
        // Un resultado más nuevo no le cambia la fila elegida a quien ya bajó a otra.
        let chosen = s
            .hits
            .get(s.selected)
            .filter(|_| s.selected > 0)
            .map(|h| h.chat.clone());
        s.selected = chosen
            .and_then(|chat| hits.iter().position(|h| h.chat == chat))
            .unwrap_or(0);
        s.hits = hits;
        cx.notify();
    }

    fn set_chat_agent(&mut self, agent: Option<AgentKind>, cx: &mut Context<Self>) {
        if self.chat_search.agent != agent {
            self.chat_search.agent = agent;
            self.chat_search.hits.clear();
            self.run_chat_search(cx);
        }
    }

    /// Teclado con la búsqueda abierta: todo se queda en ella. `true` si estaba abierta.
    pub(super) fn chat_search_key(&mut self, ev: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) -> bool {
        if !self.chat_search.open {
            return false;
        }
        let ks = &ev.keystroke;
        let m = ks.modifiers;
        let s = &mut self.chat_search;
        let last = s.hits.len().saturating_sub(1);
        let before = s.query.clone();
        match ks.key.to_ascii_lowercase().as_str() {
            "escape" => {
                self.close_chat_search(window, cx);
                return true;
            }
            "s" if m.control && m.shift => {
                self.close_chat_search(window, cx);
                return true;
            }
            "enter" => {
                let index = s.selected;
                self.open_chat_hit(index, window, cx);
                return true;
            }
            "tab" => {
                let all: Vec<Option<AgentKind>> = std::iter::once(None).chain(SEARCHABLE.map(Some)).collect();
                let next = crate::keynav::cycle(&all, s.agent, !m.shift);
                self.set_chat_agent(next, cx);
                return true;
            }
            "up" => s.selected = s.selected.checked_sub(1).unwrap_or(last),
            "down" => s.selected = if s.selected >= last { 0 } else { s.selected + 1 },
            "backspace" if m.control => s.query.clear(),
            "backspace" => {
                s.query.pop();
            }
            "v" if m.control && !m.alt => {
                if let Some(text) = cx.read_from_clipboard().and_then(|i| i.text()) {
                    push_query(&mut s.query, &text);
                }
            }
            // AltGr llega como Ctrl+Alt: también escribe.
            _ if !m.control || m.alt => {
                if let Some(text) = ks.key_char.as_deref() {
                    push_query(&mut s.query, text);
                }
            }
            _ => {}
        }
        if s.query == before {
            s.scroll.scroll_to_item(s.selected);
            cx.notify();
        } else {
            self.run_chat_search(cx);
        }
        true
    }

    // ── Seguir un chat ──────────────────────────────────────────────────────

    fn open_chat_hit(&mut self, index: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(hit) = self.chat_search.hits.get(index).cloned() else {
            return;
        };
        self.close_chat_search(window, cx);
        // Ya está abierto: se va a él. Dos agentes en el mismo chat se pisan.
        if let Some(id) = self.session_of_chat(&hit.chat) {
            self.activate(id, window, cx);
            return;
        }
        let resumed = self.resume_chat(hit.agent, &hit.chat, &hit.title, hit.project.as_deref(), window, cx);
        if let Err(why) = resumed {
            self.show_notice(why, cx);
        }
    }

    /// Pestaña nueva en la carpeta del proyecto (si existe) que retoma ese chat con su agente
    /// (`claude --resume`, `codex resume`, `opencode --session`) y se llama como el chat.
    pub(super) fn resume_chat(
        &mut self,
        kind: AgentKind,
        chat: &str,
        title: &str,
        project: Option<&str>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<(), String> {
        let (agent_id, args) =
            usage_view::resume_args(kind, chat).ok_or_else(|| t(T::ChatsCannotResume).to_string())?;
        let installed = self.installed.iter().any(|id| id == agent_id);
        let mut def = self
            .catalog
            .get(agent_id)
            .cloned()
            .filter(|_| installed)
            .ok_or_else(|| format!("{}: {}", kind.name(), t(T::UsageNotInstalled)))?;
        def.args.extend(args);
        let dir = project.map(PathBuf::from).filter(|p| p.is_dir());
        let previous_dir = std::mem::replace(&mut self.exact.next_session_dir, dir);
        let name = (!title.is_empty()).then(|| title.to_string());
        self.add_session(name, None, None, window, cx);
        self.exact.next_session_dir = previous_dir;
        let Some(sid) = self.sessions.active_id() else {
            return Ok(());
        };
        if agent_id == "claude" {
            self.note_resumed_chat(sid, chat, cx);
        }
        let shell = self.sessions.get(sid).and_then(|e| e.value.shell.clone());
        let line = self.agent_launch_line(sid, &def, ShellFlavor::from_program(shell.as_deref()), cx);
        if let Some(view) = self.terminal(sid, false) {
            // El shell recién abierto necesita un momento antes de recibir la línea.
            view.read(cx).send_line(line, Duration::from_millis(1_500));
        }
        self.busy.insert((sid, false));
        self.persist();
        Ok(())
    }

    // ── Dibujo ──────────────────────────────────────────────────────────────

    pub(super) fn render_chat_search(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        if !self.chat_search.open {
            return None;
        }
        let c = &self.colors;
        let fit = crate::fit::fit(
            self.viewport_h,
            TOP,
            FIELD_HEIGHT + PILLS_HEIGHT + FOOTER_HEIGHT + 16.,
            LIST_MAX,
        );
        let footer = h_flex()
            .h(px(FOOTER_HEIGHT))
            .flex_shrink_0()
            .px(px(18.))
            .gap(px(18.))
            .items_center()
            .border_t_1()
            .border_color(c.border)
            .text_size(px(12.))
            .text_color(c.muted)
            .whitespace_nowrap()
            .child(t(T::ChatsEnter))
            .child(t(T::ChatsTab))
            .child(div().flex_1())
            .child("Ctrl+Shift+S");
        let panel = v_flex()
            .id("chat-search")
            .track_focus(&self.focus)
            .w(px(WIDTH))
            .max_w(relative(0.92))
            .bg(c.popover)
            .border_1()
            .border_color(c.border)
            .rounded(px(14.))
            .shadow(crate::motion::popover_shadow(c.light))
            .overflow_hidden()
            .occlude()
            .font_family(self.ui_font.clone())
            .child(self.chat_search_field())
            .child(self.chat_search_pills(cx))
            .child(self.chat_search_list(fit.list_max, cx))
            .child(footer);
        let backdrop = div()
            .id("chat-search-backdrop")
            .absolute()
            .top(TITLE_BAR_HEIGHT)
            .left_0()
            .right_0()
            .bottom_0()
            .flex()
            .items_start()
            .justify_center()
            .pt(px(fit.top))
            .bg(gpui_kit::black().opacity(if c.light { 0.08 } else { 0.25 }))
            .occlude()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, window, cx| this.close_chat_search(window, cx)),
            )
            .child(crate::motion::appear(panel, "chat-search-appear"));
        Some(deferred(backdrop).with_priority(1).into_any_element())
    }

    fn chat_search_field(&self) -> Div {
        let c = &self.colors;
        let query = &self.chat_search.query;
        let caret = div().w(px(2.)).h(px(24.)).flex_shrink_0().rounded(px(1.)).bg(c.accent);
        let text = h_flex()
            .flex_1()
            .min_w_0()
            .items_center()
            .text_size(px(20.))
            .whitespace_nowrap()
            .overflow_hidden()
            .map(|d| {
                if query.is_empty() {
                    d.child(caret)
                        .child(div().ml(px(1.)).text_color(c.muted).child(t(T::ChatsPlaceholder)))
                } else {
                    d.child(div().text_color(c.text).child(query.clone())).child(caret)
                }
            });
        h_flex()
            .h(px(FIELD_HEIGHT))
            .flex_shrink_0()
            .px(px(18.))
            .gap(px(12.))
            .items_center()
            .child(Icon::new(IconName::Search).size(px(20.)).text_color(c.muted))
            .child(text)
            .when(self.chat_search.running.is_some(), |d| {
                d.child(div().text_size(px(12.)).text_color(c.muted).child(t(T::ChatsSearching)))
            })
            .child(palette_view::key_chip("Esc", c.border, c.muted))
    }

    /// "Todos" y cada agente.
    fn chat_search_pills(&self, cx: &mut Context<Self>) -> Div {
        let c = &self.colors;
        let hover = c.hover;
        let all = std::iter::once(None).chain(SEARCHABLE.map(Some));
        h_flex()
            .h(px(PILLS_HEIGHT))
            .flex_shrink_0()
            .px(px(16.))
            .pb(px(8.))
            .gap(px(6.))
            .items_center()
            .children(all.enumerate().map(|(i, agent)| {
                let on = self.chat_search.agent == agent;
                div()
                    .id(("chat-agent", i))
                    .px(px(10.))
                    .py(px(4.))
                    .rounded(px(12.))
                    .border_1()
                    .border_color(c.border)
                    .cursor_pointer()
                    .text_size(px(12.))
                    .map(|d| {
                        if on {
                            d.bg(c.selected).text_color(c.text).font_weight(FontWeight::SEMIBOLD)
                        } else {
                            d.text_color(c.muted).hover(move |s| s.bg(hover))
                        }
                    })
                    .on_click(cx.listener(move |this, _, _, cx| this.set_chat_agent(agent, cx)))
                    .child(agent.map_or_else(|| t(T::WorkingAll), AgentKind::name))
            }))
    }

    fn chat_search_list(&self, max: f32, cx: &mut Context<Self>) -> AnyElement {
        let c = &self.colors;
        let s = &self.chat_search;
        let query = Query::parse(&s.query);
        let Some(query) = query.filter(|_| !s.hits.is_empty()) else {
            let note = match (s.running.is_some(), Query::parse(&s.query).is_some()) {
                (true, _) => T::ChatsSearching,
                (false, true) => T::ChatsNone,
                (false, false) => T::ChatsHint,
            };
            return div()
                .px(px(18.))
                .py(px(24.))
                .border_t_1()
                .border_color(c.border)
                .text_center()
                .text_size(px(13.))
                .text_color(c.muted)
                .child(t(note))
                .into_any_element();
        };
        let rows = s
            .hits
            .iter()
            .enumerate()
            .map(|(i, hit)| self.chat_hit_row(i, hit, &query, cx));
        v_flex()
            .id("chat-search-list")
            .track_scroll(&s.scroll)
            .max_h(px(max))
            .overflow_y_scroll()
            .p(px(8.))
            .gap(px(2.))
            .children(rows)
            .into_any_element()
    }

    /// Un chat: de qué trata, cuándo y dónde, y el mensaje con lo buscado resaltado.
    fn chat_hit_row(&self, index: usize, hit: &ChatHit, query: &Query, cx: &mut Context<Self>) -> AnyElement {
        let c = &self.colors;
        let hover = c.hover;
        let age =
            crate::agent_resume::age_label(now_secs(), u64::try_from(hit.ts).unwrap_or(0), crate::i18n::current());
        let meta = match hit.project.as_deref().map(crate::welcome::folder_name) {
            Some(folder) => format!("{age} · {folder}"),
            None => age,
        };
        let marked = |text: &str| {
            let style = HighlightStyle {
                background_color: Some(c.warn.opacity(0.28)),
                color: Some(c.text),
                ..HighlightStyle::default()
            };
            let found = query.highlights(text).into_iter().map(move |r| (r, style));
            StyledText::new(text.to_string()).with_highlights(found.collect::<Vec<_>>())
        };
        let title = if hit.title.is_empty() {
            StyledText::new(t(T::ChatsUntitled))
        } else {
            marked(&hit.title)
        };
        let line = || div().min_w_0().whitespace_nowrap().overflow_hidden().text_ellipsis();
        h_flex()
            .id(("chat-hit", index))
            .flex_shrink_0()
            .px(px(12.))
            .py(px(9.))
            .gap(px(12.))
            .items_start()
            .rounded(px(8.))
            .cursor_pointer()
            .map(|d| {
                if index == self.chat_search.selected {
                    d.bg(c.selected)
                } else {
                    d.hover(move |s| s.bg(hover))
                }
            })
            .on_click(cx.listener(move |this, _, window, cx| this.open_chat_hit(index, window, cx)))
            .children(self.catalog.by_usage(hit.agent).map(|a| self.agent_mark(&a.id, 18.)))
            .child(
                v_flex()
                    .flex_1()
                    .min_w_0()
                    .gap(px(3.))
                    .child(
                        h_flex()
                            .gap(px(12.))
                            .child(
                                line()
                                    .flex_1()
                                    .text_size(px(13.5))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .child(title),
                            )
                            .child(div().flex_shrink_0().text_size(px(12.)).text_color(c.muted).child(meta)),
                    )
                    .when(!hit.snippet.is_empty(), |d| {
                        d.child(
                            line()
                                .text_size(px(12.5))
                                .text_color(c.muted)
                                .child(marked(&hit.snippet)),
                        )
                    }),
            )
            .into_any_element()
    }

    /// Prueba de humo (`KUNTUR_SMOKE_CHATS`): la búsqueda abierta con ese texto sobre chats
    /// INVENTADOS (`KUNTUR_SMOKE_CHATS_HOME`).
    pub(super) fn smoke_chat_search(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Ok(query) = std::env::var("KUNTUR_SMOKE_CHATS") {
            self.config_path = None;
            self.open_chat_search(window, cx);
            push_query(&mut self.chat_search.query, &query);
            self.run_chat_search(cx);
        }
    }
}

/// Agrega lo escrito o pegado, en una sola línea y con un largo máximo.
fn push_query(query: &mut String, text: &str) {
    let room = MAX_QUERY.saturating_sub(query.chars().count());
    let clean = text.chars().map(|c| if c.is_whitespace() { ' ' } else { c });
    query.extend(clean.filter(|c| !c.is_control()).take(room));
}

#[cfg(test)]
mod tests {
    use super::{MAX_QUERY, push_query};

    #[test]
    fn lo_pegado_queda_en_una_linea_y_con_limite() {
        let mut q = String::from("a");
        push_query(&mut q, "b\nc\u{7}d");
        assert_eq!(q, "ab cd");
        push_query(&mut q, &"ñ".repeat(500));
        assert_eq!(q.chars().count(), MAX_QUERY);
    }
}

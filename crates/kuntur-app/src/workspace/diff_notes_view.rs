//! Fase 2, mejora 9 · Comentarios en línea en el diff de la vista previa: clic en una línea abre
//! una caja para escribir (Enter guarda, Shift+Enter otra línea, Esc cancela); las líneas
//! comentadas quedan marcadas y los comentarios, listados debajo (editar, borrar); "Enviar N
//! comentarios al agente" pega en el agente de esa carpeta un bloque Markdown
//! (`archivo:línea — comentario` y la línea citada), sin Enter.
//!
//! Los comentarios viven en memoria (como mucho 50). La lógica pura está en
//! `crate::diff_comments`; las filas del diff se dibujan en `preview_view.rs`.

use kuntur_preview::DiffLine;

use super::*;
use crate::diff_comments::{self as notes, Anchor, Comments};
use crate::i18n::{T, current, t};

/// Caja de comentario abierta.
struct Draft {
    tab: u64,
    row: usize,
    anchor: Anchor,
    text: String,
}

pub(super) struct NotesState {
    list: Comments,
    draft: Option<Draft>,
    focus: FocusHandle,
}

impl NotesState {
    pub(super) fn new(cx: &mut App) -> Self {
        Self {
            list: Comments::default(),
            draft: None,
            focus: cx.focus_handle(),
        }
    }

    /// Se está escribiendo un comentario (el texto no va a la terminal).
    pub(super) fn editing(&self) -> bool {
        self.draft.is_some()
    }
}

impl Workspace {
    /// Clic en una fila del diff: abre la caja con el comentario que ya tenía (si tenía).
    pub(super) fn open_note(
        &mut self,
        tab: u64,
        row: usize,
        anchor: Anchor,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let text = self.notes.list.at(tab, row).map(|c| c.text.clone()).unwrap_or_default();
        self.notes.draft = Some(Draft { tab, row, anchor, text });
        window.focus(&self.notes.focus, cx);
        cx.notify();
    }

    /// ¿La fila tiene comentario?
    pub(super) fn note_at(&self, tab: u64, row: usize) -> bool {
        self.notes.list.at(tab, row).is_some()
    }

    /// Fila con la caja abierta.
    pub(super) fn note_draft_row(&self, tab: u64) -> Option<usize> {
        self.notes.draft.as_ref().filter(|d| d.tab == tab).map(|d| d.row)
    }

    fn save_note(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(d) = self.notes.draft.take() else {
            return;
        };
        if self.notes.list.put(d.tab, d.row, d.anchor, &d.text).is_err() {
            self.show_notice(t(T::NotesFull), cx);
        }
        self.focus_active(window, cx);
        cx.notify();
    }

    fn cancel_note(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.notes.draft = None;
        self.focus_active(window, cx);
        cx.notify();
    }

    fn edit_note(&mut self, id: u64, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(c) = self.notes.list.get(id).cloned() {
            self.open_note(c.tab, c.row, c.anchor, window, cx);
        }
    }

    fn delete_note(&mut self, id: u64, cx: &mut Context<Self>) {
        if self.notes.list.remove(id) {
            cx.notify();
        }
    }

    /// Se cerró la pestaña: sus comentarios se van.
    pub(super) fn forget_notes(&mut self, tab: u64) {
        self.notes.list.forget_tab(tab);
        if self.notes.draft.as_ref().is_some_and(|d| d.tab == tab) {
            self.notes.draft = None;
        }
    }

    /// El diff de la pestaña se volvió a calcular: cada comentario busca su línea.
    pub(super) fn relocate_notes(&mut self, tab: u64, lines: &[DiffLine], fallback: &str) {
        self.notes.list.relocate(tab, |a| notes::find_row(lines, a, fallback));
        if let Some(d) = self.notes.draft.as_mut().filter(|d| d.tab == tab) {
            match notes::find_row(lines, &d.anchor, fallback) {
                Some(row) => d.row = row,
                None => self.notes.draft = None,
            }
        }
    }

    /// Teclado con la caja enfocada. `true` si la tecla era para ella.
    pub(super) fn notes_key(&mut self, ev: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) -> bool {
        if self.notes.draft.is_none() || !self.notes.focus.is_focused(window) {
            return false;
        }
        let ks = &ev.keystroke;
        let m = ks.modifiers;
        let Some(d) = self.notes.draft.as_mut() else {
            return false;
        };
        let room = notes::MAX_TEXT.saturating_sub(d.text.chars().count());
        match ks.key.as_str() {
            "escape" => {
                self.cancel_note(window, cx);
                return true;
            }
            "enter" if m.shift => {
                if room > 0 {
                    d.text.push('\n');
                }
            }
            "enter" => {
                self.save_note(window, cx);
                return true;
            }
            "backspace" if m.control => d.text.clear(),
            "backspace" => {
                d.text.pop();
            }
            "v" if m.control && !m.alt => {
                if let Some(text) = cx.read_from_clipboard().and_then(|i| i.text()) {
                    d.text
                        .extend(text.chars().filter(|c| *c == '\n' || !c.is_control()).take(room));
                }
            }
            // AltGr llega como Ctrl+Alt: también escribe (por ejemplo "@").
            _ if m.control && !m.alt => return false,
            _ => match ks.key_char.as_deref() {
                Some(text) => d.text.extend(text.chars().filter(|c| !c.is_control()).take(room)),
                None => return false,
            },
        }
        cx.notify();
        true
    }

    /// Pega los comentarios de la pestaña en el agente de la carpeta `path` (o de la sesión
    /// activa) y los quita de la lista.
    fn send_notes(&mut self, tab: u64, path: Option<PathBuf>, window: &mut Window, cx: &mut Context<Self>) {
        let comments = self.notes.list.of_tab(tab);
        if comments.is_empty() {
            return;
        }
        let text = notes::to_markdown(&comments, current());
        // Sesiones con un agente corriendo (la activa primero) y su carpeta.
        let active = self.sessions.active_id();
        let mut with_agent: Vec<(u64, String)> = self
            .sessions
            .iter()
            .filter(|e| self.running.iter().any(|(s, _, _)| *s == e.id))
            .filter_map(|e| {
                let cwd = e.value.view.read(cx).cwd()?;
                Some((e.id, cwd.to_string_lossy().into_owned()))
            })
            .collect();
        with_agent.sort_by_key(|(id, _)| Some(*id) != active);
        let target = path
            .and_then(|p| notes::best_session(&p.to_string_lossy(), &with_agent))
            .or_else(|| active.filter(|a| with_agent.iter().any(|(id, _)| id == a)));
        let sent = target.is_some_and(|s| self.paste_to_agent(s, text, window, cx));
        if sent {
            self.notes.list.forget_tab(tab);
            self.show_notice(t(T::NotesSent), cx);
        } else {
            self.show_notice(t(T::NotesNoAgent), cx);
        }
    }

    /// Debajo del diff: la caja abierta, la lista de comentarios y "Enviar N comentarios al
    /// agente"; sin nada, una pista.
    #[expect(clippy::too_many_lines, reason = "vista de GPUI: caja, lista y botón")]
    pub(super) fn render_notes_panel(&self, tab: u64, path: Option<PathBuf>, cx: &mut Context<Self>) -> AnyElement {
        let c = self.colors.clone();
        let comments = self.notes.list.of_tab(tab);
        let draft = self.notes.draft.as_ref().filter(|d| d.tab == tab);
        let mono = self.mono_font.clone();
        if comments.is_empty() && draft.is_none() {
            return div()
                .flex_shrink_0()
                .px(px(10.))
                .py(px(5.))
                .border_t_1()
                .border_color(c.border)
                .text_size(px(11.))
                .text_color(c.muted)
                .child(t(T::NotesHint))
                .into_any_element();
        }
        let hover = c.hover;
        let small = |id: SharedString, icon: IconName, tip: &'static str| {
            div()
                .id(id)
                .size(px(20.))
                .flex_shrink_0()
                .rounded(px(4.))
                .flex()
                .items_center()
                .justify_center()
                .cursor_pointer()
                .text_color(c.muted)
                .hover(move |s| s.bg(hover))
                .tooltip(move |window, cx| Tooltip::new(tip).build(window, cx))
                .child(Icon::new(icon).size(px(12.)))
        };
        let button = |id: &'static str, label: String, primary: bool| {
            let accent = c.accent;
            div()
                .id(id)
                .flex_shrink_0()
                .h(px(24.))
                .px(px(10.))
                .rounded(px(5.))
                .flex()
                .items_center()
                .gap(px(6.))
                .text_size(px(11.5))
                .cursor_pointer()
                .map(|this| {
                    if primary {
                        this.bg(accent.opacity(0.9))
                            .text_color(white())
                            .font_weight(FontWeight::MEDIUM)
                            .hover(move |s| s.bg(accent))
                    } else {
                        this.bg(c.hover.opacity(0.6))
                            .text_color(c.text)
                            .hover(move |s| s.bg(hover))
                    }
                })
                .child(label)
        };

        let editor = draft.map(|d| {
            // La caja toma el teclado al abrirse y lo devuelve al cerrarse.
            let focused = true;
            let accent = c.accent;
            let caret = move || div().w(px(1.5)).h(px(14.)).flex_shrink_0().bg(accent);
            let lines: Vec<String> = if d.text.is_empty() {
                Vec::new()
            } else {
                d.text.split('\n').map(str::to_string).collect()
            };
            let last = lines.len().saturating_sub(1);
            let text_box = v_flex()
                .id("note-box")
                .track_focus(&self.notes.focus)
                .min_h(px(30.))
                .max_h(px(96.))
                .overflow_y_scroll()
                .px(px(8.))
                .py(px(6.))
                .rounded(px(6.))
                .bg(c.surface)
                .border_1()
                .border_color(if focused { c.accent.opacity(0.7) } else { c.border })
                .cursor_text()
                .text_size(px(12.))
                .on_click(cx.listener(|this, _, window, cx| {
                    window.focus(&this.notes.focus, cx);
                    cx.notify();
                }))
                .map(|this| {
                    if lines.is_empty() {
                        this.child(
                            h_flex()
                                .items_center()
                                .when(focused, |r| r.child(caret()))
                                .child(div().ml(px(1.)).text_color(c.muted).child(t(T::NotesPlaceholder))),
                        )
                    } else {
                        this.children(lines.into_iter().enumerate().map(|(i, l)| {
                            h_flex()
                                .items_center()
                                .min_h(px(16.))
                                .child(div().text_color(c.text).child(l))
                                .when(focused && i == last, |r| r.child(caret()))
                        }))
                    }
                });
            v_flex()
                .gap(px(6.))
                .px(px(10.))
                .py(px(8.))
                .border_t_1()
                .border_color(c.border)
                .bg(c.accent.opacity(0.06))
                .child(
                    h_flex()
                        .gap(px(6.))
                        .items_center()
                        .text_size(px(11.))
                        .text_color(c.muted)
                        .child(
                            Icon::new(IconName::MessageSquarePlus)
                                .size(px(12.))
                                .text_color(c.accent),
                        )
                        .child(t(T::NotesOn))
                        .child(
                            div()
                                .font_family(mono.clone())
                                .text_color(c.text)
                                .child(d.anchor.place()),
                        ),
                )
                .child(text_box)
                .child(
                    h_flex()
                        .gap(px(6.))
                        .justify_end()
                        .child(
                            button("note-cancel", t(T::NotesCancel).to_string(), false)
                                .on_click(cx.listener(|this, _, window, cx| this.cancel_note(window, cx))),
                        )
                        .child(
                            button("note-save", t(T::NotesSave).to_string(), true)
                                .on_click(cx.listener(|this, _, window, cx| this.save_note(window, cx))),
                        ),
                )
        });

        let n = comments.len();
        let list = (n > 0).then(|| {
            let count = if n == 1 {
                format!("1 {}", t(T::NotesCountOne))
            } else {
                format!("{n} {}", t(T::NotesCount))
            };
            let send_label = format!(
                "{} {n} {} {}",
                t(T::NotesSendA),
                if n == 1 { t(T::NotesCountOne) } else { t(T::NotesCount) },
                t(T::NotesSendB)
            );
            let rows: Vec<AnyElement> = comments
                .iter()
                .map(|cm| {
                    let id = cm.id;
                    let key = usize::try_from(id).unwrap_or(usize::MAX);
                    let tip: SharedString =
                        format!("{}\n> {}\n\n{}", cm.anchor.place(), cm.anchor.quote, cm.text).into();
                    h_flex()
                        .id(("note-row", key))
                        .h(px(24.))
                        .px(px(10.))
                        .gap(px(8.))
                        .items_center()
                        .text_size(px(11.5))
                        .cursor_pointer()
                        .hover(move |s| s.bg(hover))
                        .tooltip(move |window, cx| Tooltip::new(tip.clone()).build(window, cx))
                        .on_click(cx.listener(move |this, _, window, cx| this.edit_note(id, window, cx)))
                        .child(Icon::new(IconName::MessageSquare).size(px(12.)).text_color(c.accent))
                        .child(
                            div()
                                .flex_shrink_0()
                                .font_family(mono.clone())
                                .text_color(c.muted)
                                .child(cm.anchor.place()),
                        )
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .whitespace_nowrap()
                                .overflow_hidden()
                                .text_ellipsis()
                                .text_color(c.text)
                                .child(cm.text.replace('\n', " ")),
                        )
                        .child(
                            small(format!("note-edit-{id}").into(), IconName::Pencil, t(T::NotesEdit)).on_click(
                                cx.listener(move |this, _, window, cx| {
                                    cx.stop_propagation();
                                    this.edit_note(id, window, cx);
                                }),
                            ),
                        )
                        .child(
                            small(format!("note-del-{id}").into(), IconName::Trash, t(T::NotesDelete)).on_click(
                                cx.listener(move |this, _, _, cx| {
                                    cx.stop_propagation();
                                    this.delete_note(id, cx);
                                }),
                            ),
                        )
                        .into_any_element()
                })
                .collect();
            v_flex()
                .border_t_1()
                .border_color(c.border)
                .child(
                    h_flex()
                        .h(px(34.))
                        .px(px(10.))
                        .gap(px(8.))
                        .items_center()
                        .child(
                            div()
                                .flex_1()
                                .text_size(px(11.5))
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(c.text)
                                .child(count),
                        )
                        .child(
                            button("notes-send", send_label, true)
                                .tooltip(|window, cx| Tooltip::new(t(T::NotesSendTip)).build(window, cx))
                                .on_click(cx.listener(move |this, _, window, cx| {
                                    this.send_notes(tab, path.clone(), window, cx);
                                })),
                        ),
                )
                .child(
                    v_flex()
                        .id("notes-list")
                        .max_h(px(150.))
                        .overflow_y_scroll()
                        .pb(px(4.))
                        .children(rows),
                )
        });
        v_flex()
            .flex_shrink_0()
            .children(editor)
            .children(list)
            .into_any_element()
    }

    /// Prueba de humo (`KUNTUR_SMOKE_DIFF_NOTES=texto|texto[|borrador]`): comentarios SINTÉTICOS
    /// en la 1.ª y la 3.ª línea agregada del primer diff que se calcula; un tercer texto queda
    /// en la caja abierta sobre la 5.ª.
    pub(super) fn smoke_notes(
        &mut self,
        tab: u64,
        lines: &[DiffLine],
        fallback: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Ok(spec) = std::env::var("KUNTUR_SMOKE_DIFF_NOTES") else {
            return;
        };
        if self.notes.list.len() > 0 {
            return;
        }
        let added: Vec<usize> = lines
            .iter()
            .enumerate()
            .filter(|(_, l)| l.kind == kuntur_preview::DiffLineKind::Added)
            .map(|(i, _)| i)
            .collect();
        let texts: Vec<&str> = spec.split('|').collect();
        for (n, text) in texts.iter().enumerate() {
            let Some(&row) = added.get(n * 2) else {
                break;
            };
            let Some(anchor) = notes::anchor_at(lines, row, fallback) else {
                continue;
            };
            if n < 2 {
                let _ = self.notes.list.put(tab, row, anchor, text);
            } else {
                self.open_note(tab, row, anchor, window, cx);
                if let Some(d) = self.notes.draft.as_mut() {
                    d.text = (*text).to_string();
                }
            }
        }
    }
}

//! Fase 3 · Notas por sesión: "Agregar una nota…" en el menú de la pestaña abre una caja sobre la
//! terminal (Enter guarda, Shift+Enter otra línea, Esc cancela; vacía, se borra). La nota queda
//! plegada sobre la terminal (su primera línea; clic la despliega), se guarda con la sesión en
//! `config.toml` y se ve en la tarjeta de la vista general. La lógica pura está en
//! `crate::session_note`.

use super::*;
use crate::i18n::{T, t};
use crate::session_note;

pub(super) struct NoteState {
    notes: HashMap<u64, String>,
    /// Sesiones con la nota desplegada.
    expanded: HashSet<u64>,
    /// Caja abierta: sesión y texto.
    draft: Option<(u64, String)>,
    focus: FocusHandle,
}

impl NoteState {
    pub(super) fn new(cx: &mut App) -> Self {
        Self {
            notes: HashMap::new(),
            expanded: HashSet::new(),
            draft: None,
            focus: cx.focus_handle(),
        }
    }

    /// Se está escribiendo una nota (el texto no va a la terminal).
    pub(super) fn editing(&self) -> bool {
        self.draft.is_some()
    }

    pub(super) fn of(&self, id: u64) -> Option<&str> {
        self.notes.get(&id).map(String::as_str)
    }
}

impl Workspace {
    /// Al restaurar una sesión guardada (o reabrir una cerrada).
    pub(super) fn restore_note(&mut self, id: u64, saved: &SessionConfig) {
        if let Some(note) = saved.note.as_deref().and_then(session_note::clean) {
            self.session_notes.notes.insert(id, note);
        }
    }

    /// Lo que se guarda en `config.toml`.
    pub(super) fn note_saved(&self, id: u64) -> Option<String> {
        self.session_notes.notes.get(&id).cloned()
    }

    /// Se cerró la sesión.
    pub(super) fn forget_note(&mut self, id: u64) {
        self.session_notes.notes.remove(&id);
        self.session_notes.expanded.remove(&id);
        if self.session_notes.draft.as_ref().is_some_and(|(d, _)| *d == id) {
            self.session_notes.draft = None;
        }
    }

    /// "Agregar una nota…" / "Editar la nota…": abre la caja con la nota que tenía.
    pub(super) fn start_note(&mut self, id: u64, window: &mut Window, cx: &mut Context<Self>) {
        let text = self.session_notes.notes.get(&id).cloned().unwrap_or_default();
        self.sessions.activate(id);
        self.session_notes.draft = Some((id, text));
        window.focus(&self.session_notes.focus, cx);
        cx.notify();
    }

    fn save_session_note(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some((id, text)) = self.session_notes.draft.take() else {
            return;
        };
        if let Some(note) = session_note::clean(&text) {
            self.session_notes.notes.insert(id, note);
        } else {
            self.session_notes.notes.remove(&id);
            self.session_notes.expanded.remove(&id);
        }
        self.persist();
        self.focus_active(window, cx);
        cx.notify();
    }

    fn cancel_session_note(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.session_notes.draft = None;
        self.focus_active(window, cx);
        cx.notify();
    }

    fn toggle_note_expanded(&mut self, id: u64, cx: &mut Context<Self>) {
        if !self.session_notes.expanded.remove(&id) {
            self.session_notes.expanded.insert(id);
        }
        cx.notify();
    }

    /// Teclado con la caja de la nota enfocada. `true` si la tecla era para ella.
    pub(super) fn session_note_key(&mut self, ev: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) -> bool {
        if self.session_notes.draft.is_none() || !self.session_notes.focus.is_focused(window) {
            return false;
        }
        let ks = &ev.keystroke;
        let m = ks.modifiers;
        let Some((_, text)) = self.session_notes.draft.as_mut() else {
            return false;
        };
        let room = session_note::room(text);
        match ks.key.as_str() {
            "escape" => {
                self.cancel_session_note(window, cx);
                return true;
            }
            "enter" if m.shift => {
                if room > 0 {
                    text.push('\n');
                }
            }
            "enter" => {
                self.save_session_note(window, cx);
                return true;
            }
            "backspace" if m.control => text.clear(),
            "backspace" => {
                text.pop();
            }
            "v" if m.control && !m.alt => {
                if let Some(paste) = cx.read_from_clipboard().and_then(|i| i.text()) {
                    text.extend(paste.chars().filter(|c| *c == '\n' || !c.is_control()).take(room));
                }
            }
            // AltGr llega como Ctrl+Alt: también escribe (por ejemplo "@").
            _ if m.control && !m.alt => return false,
            _ => match ks.key_char.as_deref() {
                Some(typed) => text.extend(typed.chars().filter(|c| !c.is_control()).take(room)),
                None => return false,
            },
        }
        cx.notify();
        true
    }

    /// Sobre la terminal principal: la caja abierta o la nota (plegada o desplegada).
    pub(super) fn render_session_note(&self, id: u64, cx: &mut Context<Self>) -> Option<AnyElement> {
        let c = &self.colors;
        if let Some((_, text)) = self.session_notes.draft.as_ref().filter(|(d, _)| *d == id) {
            return Some(self.render_note_editor(text, cx));
        }
        let note = self.session_notes.notes.get(&id)?;
        let expanded = self.session_notes.expanded.contains(&id);
        let hover = c.hover;
        let color = self.session_color(id, cx);
        let body = if expanded {
            v_flex()
                .flex_1()
                .min_w_0()
                .py(px(4.))
                .children(
                    session_note::shown_lines(note)
                        .into_iter()
                        .map(|l| div().min_w_0().overflow_hidden().child(l)),
                )
                .into_any_element()
        } else {
            div()
                .flex_1()
                .min_w_0()
                .whitespace_nowrap()
                .overflow_hidden()
                .text_ellipsis()
                .child(session_note::summary(note))
                .into_any_element()
        };
        let tip = if expanded { t(T::NoteFold) } else { t(T::NoteUnfold) };
        Some(
            h_flex()
                .id(("session-note", id))
                .flex_shrink_0()
                .min_h(px(26.))
                .px(px(12.))
                .gap(px(8.))
                .items_start()
                .rounded_t(px(crate::motion::CARD_RADIUS - 1.))
                .border_b_1()
                .border_color(c.border)
                .bg(color.opacity(0.08))
                .text_size(px(12.))
                .text_color(c.text)
                .cursor_pointer()
                .hover(move |s| s.bg(hover))
                .tooltip(move |window, cx| Tooltip::new(tip).build(window, cx))
                .on_click(cx.listener(move |this, _, _, cx| this.toggle_note_expanded(id, cx)))
                .child(
                    div()
                        .pt(px(6.))
                        .flex_shrink_0()
                        .child(Icon::new(IconName::StickyNote).size(px(13.)).text_color(color)),
                )
                .child(div().flex_1().min_w_0().py(px(5.)).child(body))
                .child(
                    div()
                        .id(("session-note-edit", id))
                        .flex_shrink_0()
                        .mt(px(4.))
                        .p(px(2.))
                        .rounded(px(4.))
                        .text_color(c.muted)
                        .hover(|s| s.bg(hover))
                        .tooltip(|window, cx| Tooltip::new(t(T::TabNoteEdit)).build(window, cx))
                        .on_click(cx.listener(move |this, _, window, cx| {
                            cx.stop_propagation();
                            this.start_note(id, window, cx);
                        }))
                        .child(Icon::new(IconName::Pencil).size(px(12.))),
                )
                .into_any_element(),
        )
    }

    fn render_note_editor(&self, text: &str, _cx: &mut Context<Self>) -> AnyElement {
        let c = &self.colors;
        let accent = c.accent;
        // `Div` no implementa `Clone`: el cursor se construye cada vez que se usa.
        let caret = move || div().w(px(1.5)).h(px(14.)).flex_shrink_0().bg(accent);
        let lines: Vec<&str> = if text.is_empty() {
            vec![""]
        } else {
            text.split('\n').collect()
        };
        let last = lines.len().saturating_sub(1);
        let content = v_flex()
            .min_w_0()
            .children(lines.into_iter().enumerate().map(|(i, line)| {
                let row = h_flex().min_h(px(17.)).items_center().min_w_0();
                if i == last {
                    if text.is_empty() {
                        row.child(caret())
                            .child(div().ml(px(2.)).text_color(c.muted).child(t(T::NotePlaceholder)))
                    } else {
                        row.child(div().min_w_0().child(line.to_string())).child(caret())
                    }
                } else {
                    row.child(div().min_w_0().child(line.to_string()))
                }
            }));
        v_flex()
            .id("session-note-editor")
            .track_focus(&self.session_notes.focus)
            .flex_shrink_0()
            .px(px(12.))
            .py(px(8.))
            .gap(px(6.))
            .rounded_t(px(crate::motion::CARD_RADIUS - 1.))
            .border_b_1()
            .border_color(c.accent.opacity(0.6))
            .bg(c.accent.opacity(0.06))
            .text_size(px(12.5))
            .text_color(c.text)
            .occlude()
            .child(
                h_flex()
                    .gap(px(6.))
                    .items_center()
                    .text_size(px(11.))
                    .text_color(c.muted)
                    .child(Icon::new(IconName::StickyNote).size(px(12.)))
                    .child(div().font_weight(FontWeight::SEMIBOLD).child(t(T::NoteTitle)))
                    .child(div().flex_1())
                    .child(t(T::NoteHint)),
            )
            .child(content)
            .into_any_element()
    }

    /// Prueba de humo (`KUNTUR_SMOKE_NOTES`): notas SINTÉTICAS en las sesiones (separadas por `|`;
    /// `\n` = otra línea), la primera desplegada; con "edit" al final, la caja abierta en la activa.
    pub(super) fn smoke_session_notes(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Ok(spec) = std::env::var("KUNTUR_SMOKE_NOTES") else {
            return;
        };
        self.config_path = None;
        let ids: Vec<u64> = self.sessions.iter().map(|e| e.id).collect();
        let edit = spec.ends_with("|edit");
        for (id, text) in ids.iter().zip(spec.split('|').filter(|t| *t != "edit")) {
            if let Some(note) = session_note::clean(&text.replace("\\n", "\n")) {
                self.session_notes.notes.insert(*id, note);
            }
        }
        if let Some(&first) = ids.first() {
            self.session_notes.expanded.insert(first);
        }
        if edit {
            let target = ids.get(1).copied().or(ids.first().copied());
            if let Some(id) = target {
                self.start_note(id, window, cx);
                if let Some((_, text)) = self.session_notes.draft.as_mut() {
                    text.push_str("\nprobar con 4 GB de RAM");
                }
            }
        }
    }
}

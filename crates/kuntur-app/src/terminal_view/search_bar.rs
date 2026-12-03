//! Buscar en la salida (Ctrl+Shift+F): barra arriba a la derecha de la terminal, como Windows
//! Terminal o VS Code. Lo escrito va a la búsqueda (no al programa) mientras la barra está abierta;
//! Enter / ↑ va a la coincidencia anterior (más arriba), Shift+Enter / ↓ a la siguiente y Esc
//! cierra. El motor está en `kuntur_term::Emulator::search`.

use gpui_kit::component::{h_flex, tooltip::Tooltip};
use gpui_kit::*;
use kuntur_term::{Emulator, SearchStatus};

use super::TerminalView;
use crate::i18n::{T, t};

#[derive(Default)]
pub struct SearchBar {
    query: String,
    status: SearchStatus,
}

/// Texto de la selección que sirve como búsqueda inicial (una sola línea, no muy larga).
fn initial_query(selection: Option<String>) -> String {
    selection
        .filter(|s| !s.contains('\n') && s.chars().count() <= 200)
        .map(|s| s.trim().to_string())
        .unwrap_or_default()
}

impl TerminalView {
    pub(super) fn search_open(&self) -> bool {
        self.search.is_some()
    }

    /// Abre la barra (con la selección como búsqueda, si hay una corta) o la cierra.
    pub(super) fn toggle_search(&mut self, cx: &mut Context<Self>) {
        if self.search.is_some() {
            self.close_search(cx);
            return;
        }
        let query = initial_query(self.pane.with_emulator(|e| e.selection_text()));
        let status = self.pane.with_emulator(|e| e.search(&query));
        self.search = Some(SearchBar { query, status });
        cx.notify();
    }

    pub(super) fn close_search(&mut self, cx: &mut Context<Self>) {
        self.search = None;
        self.pane.with_emulator(Emulator::search_clear);
        cx.notify();
    }

    fn set_query(&mut self, query: String, cx: &mut Context<Self>) {
        let status = self.pane.with_emulator(|e| e.search(&query));
        if let Some(bar) = &mut self.search {
            bar.query = query;
            bar.status = status;
        }
        cx.notify();
    }

    fn search_step(&mut self, older: bool, cx: &mut Context<Self>) {
        let status = self.pane.with_emulator(|e| e.search_step(older));
        if let Some(bar) = &mut self.search {
            bar.status = status;
        }
        cx.notify();
    }

    /// Texto escrito con la barra abierta.
    pub(super) fn search_type(&mut self, text: &str, cx: &mut Context<Self>) {
        let Some(bar) = &self.search else { return };
        let query = format!("{}{text}", bar.query);
        self.set_query(query, cx);
    }

    /// Teclas con la barra abierta. `true` = la usó la búsqueda (no va al programa). El texto llega
    /// aparte, por carácter ([`Self::search_type`]).
    pub(super) fn search_key(&mut self, ev: &KeyDownEvent, cx: &mut Context<Self>) -> bool {
        let Some(bar) = &self.search else { return false };
        let m = ev.keystroke.modifiers;
        match ev.keystroke.key.as_str() {
            "escape" => self.close_search(cx),
            "enter" | "f3" => self.search_step(!m.shift, cx),
            "up" => self.search_step(true, cx),
            "down" => self.search_step(false, cx),
            "backspace" if m.control => self.set_query(String::new(), cx),
            "backspace" => {
                let mut query = bar.query.clone();
                query.pop();
                self.set_query(query, cx);
            }
            "v" if m.control => {
                let text = cx.read_from_clipboard().and_then(|i| i.text()).unwrap_or_default();
                let line = text.lines().next().unwrap_or_default().to_string();
                self.search_type(&line, cx);
            }
            // Sin efecto mientras se busca (no mueven el cursor del programa).
            "left" | "right" | "home" | "end" | "tab" | "delete" | "insert" => {}
            _ => return false,
        }
        true
    }

    /// Prueba de humo (`KUNTUR_SMOKE_SEARCH`): abre la barra con `query` y elige la anterior.
    pub fn smoke_search(&mut self, query: &str, cx: &mut Context<Self>) {
        if self.search.is_none() {
            self.search = Some(SearchBar::default());
        }
        self.set_query(query.to_string(), cx);
        self.search_step(true, cx);
    }

    pub(super) fn render_search_bar(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let bar = self.search.as_ref()?;
        let fg = super::to_color(self.palette.fg);
        let muted = fg.opacity(0.6);
        let hover = fg.opacity(0.1);
        let count: SharedString = match (bar.query.is_empty(), bar.status) {
            (true, _) => "".into(),
            (false, SearchStatus { total: 0, .. }) => t(T::SearchNoResults).into(),
            (false, SearchStatus { total, current }) => format!("{}/{total}", current.unwrap_or(0)).into(),
        };
        let query: SharedString = if bar.query.is_empty() {
            t(T::SearchPlaceholder).into()
        } else {
            format!("{}▏", bar.query).into()
        };
        let button = |id: &'static str, label: &'static str, tip: T| {
            div()
                .id(id)
                .w(px(22.))
                .h(px(22.))
                .flex()
                .items_center()
                .justify_center()
                .rounded(px(4.))
                .text_size(px(12.))
                .text_color(muted)
                .cursor_pointer()
                .hover(move |s| s.bg(hover))
                .tooltip(move |window, cx| Tooltip::new(t(tip)).build(window, cx))
                .child(label)
        };
        Some(
            h_flex()
                .id("terminal-search")
                .absolute()
                .top(px(6.))
                .right(px(14.))
                .gap(px(4.))
                .pl(px(10.))
                .pr(px(4.))
                .h(px(30.))
                .items_center()
                .rounded(px(6.))
                .bg(self.background)
                .border_1()
                .border_color(fg.opacity(0.22))
                .shadow_md()
                .text_size(px(12.5))
                // Los clics en la barra no seleccionan texto de la terminal.
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .child(
                    div()
                        .min_w(px(180.))
                        .max_w(px(320.))
                        .overflow_hidden()
                        .whitespace_nowrap()
                        .text_color(if bar.query.is_empty() { muted } else { fg })
                        .child(query),
                )
                .child(div().min_w(px(56.)).text_color(muted).child(count))
                .child(
                    button("search-older", "↑", T::SearchOlder)
                        .on_click(cx.listener(|this, _, _, cx| this.search_step(true, cx))),
                )
                .child(
                    button("search-newer", "↓", T::SearchNewer)
                        .on_click(cx.listener(|this, _, _, cx| this.search_step(false, cx))),
                )
                .child(
                    button("search-close", "✕", T::SearchClose)
                        .on_click(cx.listener(|this, _, _, cx| this.close_search(cx))),
                )
                .into_any_element(),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::initial_query;

    #[test]
    fn la_seleccion_corta_es_la_busqueda_inicial() {
        assert_eq!(initial_query(Some(" error 42 ".into())), "error 42");
        assert_eq!(initial_query(Some("dos\nlineas".into())), "");
        assert_eq!(initial_query(None), "");
    }
}

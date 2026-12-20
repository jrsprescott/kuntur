//! Lectura (0.6.0):
//!
//! - **Markdown: formato o código** (idea E5): «Ver código» / «Ver formato» en la barra, o
//!   Ctrl+Shift+K, cambia entre el documento con formato y el texto con colores, en la misma
//!   parte del documento.
//! - **Recordar la posición**: al cerrar una pestaña (o terminar de editar) se guarda la línea, y
//!   al volver a abrir el archivo empieza ahí (`kuntur_preview::positions`, 500 archivos).

use gpui_kit::component::text::TextViewState;
use kuntur_preview::positions::Positions;

use super::*;
use crate::i18n::{T, t};

/// Documento Markdown con formato de una pestaña (su estado sobrevive a las recargas: el lector no
/// vuelve al comienzo cada vez que el agente cambia el archivo).
pub(super) struct MdView {
    pub(super) state: Entity<TextViewState>,
    /// Se ve el código en vez del formato.
    pub(super) source: bool,
}

/// Archivo de las posiciones: junto a la configuración de prueba (`KUNTUR_CONFIG`) o en la carpeta
/// local de Kuntur.
fn positions_file() -> PathBuf {
    match std::env::var_os("KUNTUR_CONFIG").map(PathBuf::from) {
        Some(config) => config
            .parent()
            .map_or_else(|| PathBuf::from("posiciones.txt"), |d| d.join("posiciones.txt")),
        None => kuntur_config::dirs::local_dir().join("posiciones.txt"),
    }
}

/// Primera línea visible de una lista (o a la que se pidió ir y todavía no se dibujó).
pub(super) fn top_line(h: &UniformListScrollHandle) -> usize {
    let state = h.0.borrow();
    state
        .deferred_scroll_to_item
        .as_ref()
        .map_or_else(|| state.base_handle.logical_scroll_top().0, |d| d.item_index)
}

/// Bytes hasta el comienzo de la línea `line` (desde 0).
fn line_start(text: &str, line: usize) -> usize {
    text.split_inclusive('\n').take(line).map(str::len).sum()
}

impl Workspace {
    /// Crea o actualiza el documento con formato de la pestaña `i` (tras leer el archivo).
    pub(super) fn sync_markdown(&mut self, i: usize, cx: &mut Context<Self>) {
        let Some(tab) = self.preview.tabs.get_mut(i) else {
            return;
        };
        let TabState::Ready {
            content: Content::Markdown(doc),
            ..
        } = &tab.state
        else {
            tab.md = None;
            return;
        };
        if let Some(md) = &tab.md {
            md.state.update(cx, |s, cx| s.set_text(&doc.text, cx));
        } else {
            let text = doc.text.clone();
            let state = cx.new(|cx| TextViewState::markdown(&text, cx).scrollable(true).selectable(true));
            tab.md = Some(MdView { state, source: false });
        }
    }

    /// Formato ↔ código, en la misma parte del documento.
    pub(super) fn toggle_md_source(&mut self, id: u64, cx: &mut Context<Self>) {
        let Some(tab) = self.tab_index(id).map(|i| &mut self.preview.tabs[i]) else {
            return;
        };
        let TabState::Ready {
            content: Content::Markdown(doc),
            lines,
            ..
        } = &tab.state
        else {
            return;
        };
        let Some(md) = tab.md.as_mut() else {
            return;
        };
        if md.source {
            // Código → formato: el bloque de la primera línea que se veía.
            let top = top_line(&tab.src_scroll);
            let at = line_start(&doc.text, top);
            md.source = false;
            md.state.update(cx, |s, cx| {
                if let Some(r) = s.rendered_text().range_for_source(at..at) {
                    let _ = s.reveal_range(r.start..r.start, cx);
                }
            });
        } else {
            // Formato → código: la misma proporción del documento (los bloques no son líneas).
            let list = md.state.read(cx).list_state().clone();
            let blocks = list.item_count().max(1);
            let line = list.logical_scroll_top().item_ix * lines.lines.len() / blocks;
            md.source = true;
            tab.src_scroll.scroll_to_item(line, ScrollStrategy::Top);
        }
        cx.notify();
    }

    /// Ctrl+Shift+K con un Markdown en la vista previa.
    pub(in crate::workspace) fn markdown_key(&mut self, ev: &KeyDownEvent, cx: &mut Context<Self>) -> bool {
        let ks = &ev.keystroke;
        let m = ks.modifiers;
        if !(m.control && m.shift) || m.alt || m.platform || !ks.key.eq_ignore_ascii_case("k") {
            return false;
        }
        let Some(tab) = self
            .preview
            .active_tab()
            .filter(|t| t.md.is_some() && t.editor.is_none())
        else {
            return false;
        };
        let id = tab.id;
        self.toggle_md_source(id, cx);
        true
    }

    pub(super) fn render_md_toggle(&self, tab: &PreviewTab, cx: &mut Context<Self>) -> Option<AnyElement> {
        let md = tab.md.as_ref().filter(|_| tab.editor.is_none() && !tab.diff_mode)?;
        let id = tab.id;
        let (icon, tip) = if md.source {
            (IconName::BookOpen, t(T::MdShowFormatted))
        } else {
            (IconName::FileCode, t(T::MdShowSource))
        };
        Some(
            icon_button("preview-md-source", icon, &self.colors, tip)
                .on_click(cx.listener(move |this, _, _, cx| this.toggle_md_source(id, cx)))
                .into_any_element(),
        )
    }

    // ── Posición ────────────────────────────────────────────────────────────

    fn positions(&mut self) -> &mut Positions {
        self.preview
            .positions
            .get_or_insert_with(|| Positions::load(&positions_file()))
    }

    /// Línea (desde 0) donde se dejó `path`, si se recuerda.
    pub(super) fn remembered_line(&mut self, path: &Path) -> Option<u32> {
        if !self.settings.editor.remember_position {
            return None;
        }
        self.positions().get(path)
    }

    /// Guarda la línea que se ve en la pestaña `i` (al cerrarla o terminar de editar).
    pub(super) fn remember_position(&mut self, i: usize, cx: &mut Context<Self>) {
        if !self.settings.editor.remember_position {
            return;
        }
        let Some(tab) = self.preview.tabs.get(i) else {
            return;
        };
        let Some(path) = tab.file().map(Path::to_path_buf) else {
            return;
        };
        let line = match (&tab.editor, &tab.md) {
            (Some(ed), _) => ed.state.read(cx).cursor_position().line,
            // El documento con formato no tiene líneas: no se cambia lo recordado.
            (None, Some(md)) if !md.source => return,
            (None, _) if tab.kind.is_textual() => u32::try_from(top_line(&tab.src_scroll)).unwrap_or(u32::MAX),
            _ => return,
        };
        self.positions().set(&path, line);
        let snapshot = self.positions().clone();
        cx.background_executor()
            .spawn(async move {
                let _ = snapshot.save(&positions_file());
            })
            .detach();
    }

    /// Tras leer el archivo: lleva la lista a la línea pedida (enlace) o recordada.
    pub(super) fn scroll_to_start(&mut self, i: usize, cx: &mut Context<Self>) {
        let Some(tab) = self.preview.tabs.get_mut(i) else {
            return;
        };
        let wanted = tab
            .line
            .map(|l| l.saturating_sub(1))
            .or(tab.scroll_to.take())
            .and_then(|l| usize::try_from(l).ok());
        let Some(line) = wanted.filter(|&l| l > 0) else {
            return;
        };
        tab.src_scroll.scroll_to_item(line, ScrollStrategy::Center);
        // El documento con formato: cuando termine de armarse.
        let Some(state) = tab.md.as_ref().map(|m| m.state.clone()) else {
            return;
        };
        let TabState::Ready {
            content: Content::Markdown(doc),
            ..
        } = &tab.state
        else {
            return;
        };
        let at = line_start(&doc.text, line);
        cx.spawn(async move |_, cx| {
            cx.background_executor().timer(Duration::from_millis(300)).await;
            state.update(cx, |s, cx| {
                if let Some(r) = s.rendered_text().range_for_source(at..at) {
                    let _ = s.reveal_range(r.start..r.start, cx);
                }
            });
        })
        .detach();
    }
}

#[cfg(test)]
mod tests {
    use super::line_start;

    #[test]
    fn comienzo_de_linea() {
        assert_eq!(line_start("ab\ncd\ne", 0), 0);
        assert_eq!(line_start("ab\ncd\ne", 2), 6);
        assert_eq!(line_start("ab", 9), 2);
    }
}

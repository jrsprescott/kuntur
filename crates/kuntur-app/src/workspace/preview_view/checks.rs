//! Errores de sintaxis de JSON, TOML y YAML mientras se edita (0.6.0): tras una pausa al escribir,
//! el texto se revisa en segundo plano y el primer error se subraya en el editor y se ve en la
//! barra («Error en la línea N»). Solo para esos formatos (`kuntur_preview::validate`).

use gpui_kit::base::input::{Diagnostic, DiagnosticSeverity};
use gpui_kit::component::input::Position;
use kuntur_preview::validate::{self, Problem};

use super::*;
use crate::i18n::{T, t};

/// Pausa tras la última tecla antes de revisar.
const CHECK_DELAY: Duration = Duration::from_millis(500);

impl Workspace {
    /// Revisa el texto del editor de la pestaña (con `delay`, para no hacerlo en cada tecla).
    pub(super) fn schedule_check(&mut self, id: u64, delay: bool, cx: &mut Context<Self>) {
        let Some(tab) = self.tab_index(id).map(|i| &mut self.preview.tabs[i]) else {
            return;
        };
        let Some(path) = tab
            .file()
            .filter(|p| validate::format_for(p).is_some())
            .map(Path::to_path_buf)
        else {
            return;
        };
        let Some(ed) = tab.editor.as_mut() else {
            return;
        };
        let state = ed.state.clone();
        ed.check = Some(cx.spawn(async move |this, cx| {
            if delay {
                cx.background_executor().timer(CHECK_DELAY).await;
            }
            let Ok(text) = this.update(cx, |_, cx| state.read(cx).value().to_string()) else {
                return;
            };
            let (problem, text) = cx
                .background_executor()
                .spawn(async move { (validate::check(&path, &text), text) })
                .await;
            let _ = this.update(cx, |w, cx| w.show_problem(id, problem, &text, cx));
        }));
    }

    fn show_problem(&mut self, id: u64, problem: Option<Problem>, text: &str, cx: &mut Context<Self>) {
        let Some(ed) = self.tab_index(id).and_then(|i| self.preview.tabs[i].editor.as_mut()) else {
            return;
        };
        // Se escribió algo mientras tanto: la próxima revisión lo cubre.
        if ed.state.read(cx).value().as_ref() != text {
            return;
        }
        let diagnostic = problem.as_ref().map(|p| {
            let line = u32::try_from(p.line).unwrap_or(u32::MAX);
            let col = u32::try_from(p.col).unwrap_or(u32::MAX);
            let range = Position::new(line, col)..Position::new(line, col.saturating_add(1));
            Diagnostic::new(range, p.message.clone()).with_severity(DiagnosticSeverity::Error)
        });
        ed.problem = problem;
        ed.state.update(cx, |s, cx| {
            let rope = s.text().clone();
            if let Some(set) = s.diagnostics_mut() {
                set.reset(&rope);
                if let Some(d) = diagnostic {
                    set.push(d);
                }
            }
            cx.notify();
        });
        cx.notify();
    }

    /// «Error en la línea N» en la barra del editor (clic: ir a esa línea).
    pub(super) fn render_problem(&self, tab: &PreviewTab, cx: &mut Context<Self>) -> Option<AnyElement> {
        let p = tab.editor.as_ref()?.problem.clone()?;
        let id = tab.id;
        let c = &self.colors;
        let message: SharedString = p.message.clone().into();
        let line = p.line;
        Some(
            div()
                .id("edit-problem")
                .px(px(6.))
                .rounded(px(4.))
                .flex_shrink_0()
                .cursor_pointer()
                .text_color(c.error)
                .hover(|s| s.bg(c.error.opacity(0.12)))
                .tooltip(move |window, cx| Tooltip::new(message.clone()).build(window, cx))
                .on_click(cx.listener(move |this, _, window, cx| {
                    if let Some(ed) = this.tab_index(id).and_then(|i| this.preview.tabs[i].editor.as_ref()) {
                        let pos = Position::new(u32::try_from(line).unwrap_or(0), 0);
                        ed.state.update(cx, |s, cx| {
                            s.set_cursor_position(pos, window, cx);
                            s.focus(window, cx);
                        });
                    }
                }))
                .child(format!("⚠ {} {}", t(T::EditProblemLine), line + 1))
                .into_any_element(),
        )
    }
}

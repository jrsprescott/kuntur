//! Mejora 6 (2026-12) · Marcas de cada prompt al agente en la barra de desplazamiento: el evento
//! `UserPromptSubmit` de los hooks de Claude Code llega por el pipe con la terminal de origen y el
//! comienzo del prompt; aquí se lleva a esa terminal (principal o acoplada), que lo marca en la línea
//! del cursor. Los agentes sin hooks pueden mandar un OSC 7501 con `prompt=` (lo marca la terminal
//! sola). El dibujo, la vista previa y el salto están en `terminal_view/scrollbar.rs`.

use kuntur_hook::{EventKind, HookEvent};

use super::*;

impl Workspace {
    /// Terminal (principal o acoplada) con ese `KUNTUR_SESSION`.
    pub(super) fn terminal_by_token(&self, token: &str) -> Option<Entity<TerminalView>> {
        self.sessions.iter().find_map(|e| {
            [false, true].into_iter().find_map(|docked| {
                (self.token_of(e.id, docked).map(String::as_str) == Some(token))
                    .then(|| self.terminal(e.id, docked).cloned())
                    .flatten()
            })
        })
    }

    /// Evento de un hook: un prompt del usuario se marca en la barra de su terminal.
    pub(super) fn note_prompt_event(&mut self, ev: &HookEvent, cx: &mut Context<Self>) {
        if ev.kind != EventKind::Prompt || ev.agent_id.is_some() {
            return;
        }
        let Some(view) = self.terminal_by_token(&ev.pane) else {
            return;
        };
        let text = ev.prompt.clone().unwrap_or_default();
        view.update(cx, |v, cx| v.add_prompt_mark(&text, cx));
    }

    /// Prueba de humo: a los `KUNTUR_SMOKE_PROMPT_HOVER` ms, la vista previa del último prompt de la
    /// primera sesión, como si el mouse estuviera sobre su marca.
    pub(super) fn smoke_prompt_hover(window: &mut Window, cx: &mut Context<Self>) {
        let Some(ms) = std::env::var("KUNTUR_SMOKE_PROMPT_HOVER")
            .ok()
            .and_then(|v| v.parse::<u64>().ok())
        else {
            return;
        };
        cx.spawn_in(window, async move |this, cx| {
            cx.background_executor().timer(Duration::from_millis(ms)).await;
            let _ = this.update(cx, |w, cx| {
                if let Some(view) = w.sessions.iter().next().map(|e| e.value.view.clone()) {
                    view.update(cx, TerminalView::smoke_hover_last_prompt);
                }
            });
        })
        .detach();
    }
}

//! Fase 3 · Reabrir la última pestaña cerrada (Ctrl+Shift+Z): al cerrar una pestaña se anota su
//! carpeta, shell, nombre (si se puso a mano), agente y nota (como mucho las 10 últimas, en
//! memoria). Reabrirla abre una sesión en esa carpeta con ese shell; si tenía un agente, la
//! bienvenida ofrece reanudarlo (nunca se relanza solo). La pila está en `crate::closed_tabs`.

use super::*;
use crate::i18n::{T, t};

impl Workspace {
    /// Antes de cerrar la sesión `id`: anota lo que hace falta para reabrirla.
    pub(super) fn remember_closed(&mut self, id: u64, cx: &App) {
        let Some(e) = self.sessions.get(id) else {
            return;
        };
        let cwd = match &e.value.remote {
            Some(r) => r.main.cwd(),
            None => e.value.view.read(cx).cwd().map(|p| p.to_string_lossy().into_owned()),
        };
        let tab = SessionConfig {
            name: e.name.clone(),
            shell: e.value.shell.clone(),
            connection: e.value.remote.as_ref().map(|r| r.connection.clone()),
            cwd,
            manual_name: e.value.manual_name,
            note: self.note_saved(id),
            agent: self.resume_saved(id),
            ..SessionConfig::default()
        };
        self.closed.push(tab);
    }

    /// Ctrl+Shift+Z: vuelve a abrir la última pestaña cerrada.
    pub(super) fn reopen_closed(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(tab) = self.closed.pop() else {
            self.show_notice(t(T::ReopenNone), cx);
            return;
        };
        let name = tab.manual_name.then(|| tab.name.clone());
        if let Some(conn) = &tab.connection {
            if !self.open_remote(conn, tab.cwd.clone(), name, None, window, cx) {
                self.show_notice(t(T::ReopenNone), cx);
                return;
            }
        } else {
            let dir = tab.cwd.as_ref().map(PathBuf::from).filter(|d| d.is_dir());
            let previous = std::mem::replace(&mut self.exact.next_session_dir, dir);
            self.add_session(name, tab.shell.clone(), None, window, cx);
            self.exact.next_session_dir = previous;
        }
        let Some(id) = self.sessions.active_id() else {
            return;
        };
        if let Some(e) = self.sessions.get_mut(id) {
            e.value.manual_name = tab.manual_name;
        }
        self.restore_note(id, &tab);
        if tab.agent.is_some() {
            self.restore_resume(id, &tab);
            self.open_welcome(id, cx);
        }
        self.persist();
        self.hide_usage();
        self.hide_audit();
        self.focus_active(window, cx);
        cx.notify();
    }
}

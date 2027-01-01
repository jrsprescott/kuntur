//! Nombre de las pestañas (0.9.0): el que puso el usuario; si no, con un agente, el título del chat
//! (el que anuncia en la terminal o el guardado en su historial) o el comienzo del pedido; si no, la
//! carpeta, numerada si se repite. El shell solo se ve al pasar el mouse.

use kuntur_hook::{EventKind, HookEvent};

use super::*;
use crate::sidebar::folder_label;

/// Títulos guardados de los chats abiertos.
#[derive(Default)]
pub(super) struct NamesState {
    /// Chat → su título (`None`: se leyó y todavía no tiene).
    titles: HashMap<String, Option<String>>,
    loading: HashSet<String>,
    /// Sesión → chat que se acaba de reanudar, hasta que avisen sus ganchos.
    resumed: HashMap<u64, String>,
}

/// ¿El nombre lo puso Kuntur por el shell? ("PowerShell", "nushell 2"…).
fn is_shell_name(name: &str, shell: Option<&str>) -> bool {
    if crate::sessions::is_default_name(name) {
        return true;
    }
    let label = crate::sessions::shell_label(shell);
    name.strip_prefix(label.as_str())
        .is_some_and(|rest| rest.trim_start().chars().all(|c| c.is_ascii_digit()))
}

/// ¿El título es solo el nombre del programa? ("Claude Code" antes del primer mensaje).
fn is_generic_title(title: &str, agent: &str) -> bool {
    [agent, "Claude Code", "claude", "codex", "opencode"]
        .iter()
        .any(|g| title.eq_ignore_ascii_case(g))
}

impl Workspace {
    /// Evento de un gancho: el título de su chat se lee la primera vez y al terminar cada turno (el
    /// agente se lo pone después de empezar).
    pub(super) fn note_chat_title(&mut self, ev: &HookEvent, cx: &mut Context<Self>) {
        let is_claude = ev.agent.as_deref().is_none_or(|a| a == "claude");
        if let Some(chat) = ev.chat.as_deref().filter(|_| is_claude)
            && (ev.kind == EventKind::Stop || !self.names.titles.contains_key(chat))
        {
            self.load_chat_title(chat.to_string(), cx);
        }
    }

    /// Reanudar un chat: su título, desde el primer momento.
    pub(super) fn note_resumed_chat(&mut self, id: u64, chat: &str, cx: &mut Context<Self>) {
        self.names.resumed.insert(id, chat.to_string());
        self.load_chat_title(chat.to_string(), cx);
    }

    /// La sesión donde ya está abierto ese chat (o se está retomando).
    pub(super) fn session_of_chat(&self, chat: &str) -> Option<u64> {
        let here = |id: u64, docked| self.exact_agent(id, docked).and_then(|e| e.chat.as_deref()) == Some(chat);
        self.sessions
            .iter()
            .map(|e| e.id)
            .find(|&id| here(id, false) || here(id, true) || self.names.resumed.get(&id).is_some_and(|c| c == chat))
    }

    /// Lee el título guardado, fuera del hilo de la interfaz. Las pruebas de humo nunca miran el
    /// historial real.
    fn load_chat_title(&mut self, chat: String, cx: &mut Context<Self>) {
        let Some(home) = self.home.clone().filter(|_| !crate::monitor::in_smoke_test()) else {
            return;
        };
        if !self.names.loading.insert(chat.clone()) {
            return;
        }
        cx.spawn(async move |this, cx| {
            let wanted = chat.clone();
            let title = cx
                .background_executor()
                .spawn(async move { kuntur_usage::claude::chat_title(&home.join(".claude").join("projects"), &wanted) })
                .await;
            let _ = this.update(cx, |w, cx| {
                w.names.loading.remove(&chat);
                if w.names.titles.get(&chat) != Some(&title) {
                    w.names.titles.insert(chat, title);
                    cx.notify();
                }
            });
        })
        .detach();
    }

    /// Olvida los títulos de los chats que ya no están abiertos.
    pub(super) fn prune_names(&mut self) {
        self.names.resumed.retain(|id, _| self.sessions.get(*id).is_some());
        let open: HashSet<&String> = self.exact.chats().chain(self.names.resumed.values()).collect();
        self.names.titles.retain(|chat, _| open.contains(chat));
    }

    /// La tarea del agente de una terminal: el título que anuncia, el guardado de su chat o el
    /// comienzo de su primer pedido. `None` sin agente o si todavía no se sabe.
    pub(super) fn agent_task(&self, id: u64, docked: bool, cx: &App) -> Option<String> {
        let running = self.running.iter().find(|(sid, d, _)| *sid == id && *d == docked);
        let exact = self.exact_agent(id, docked);
        if running.is_none() && exact.is_none() {
            return None;
        }
        let announced = running.and_then(|(_, _, agent)| {
            let name = self.agent_name(&agent.agent);
            let title = crate::sessions::agent_title(self.terminal(id, docked)?.read(cx).title()?)?;
            (!is_generic_title(&title, &name)).then_some(title)
        });
        let saved = || {
            let chat = exact
                .and_then(|e| e.chat.as_ref())
                .or_else(|| self.names.resumed.get(&id).filter(|_| !docked))?;
            self.names.titles.get(chat)?.clone()
        };
        announced.or_else(saved).or_else(|| exact?.task.clone())
    }

    /// La tarea de una fila de agentes: el nombre puesto a mano gana también aquí.
    pub(super) fn row_task(&self, id: u64, docked: bool, cx: &App) -> Option<String> {
        let manual = self.sessions.get(id).filter(|e| e.value.manual_name && !docked);
        manual
            .map(|e| e.name.clone())
            .or_else(|| self.agent_task(id, docked, cx))
    }

    /// Lo que muestra la pestaña.
    pub(super) fn tab_label(&self, id: u64, cx: &App) -> String {
        let Some(e) = self.sessions.get(id) else {
            return String::new();
        };
        if let Some(name) = self.own_name(id, cx) {
            return name;
        }
        let Some(folder) = self.folder_of(id, false, cx) else {
            return e.name.clone();
        };
        // Cuántas sesiones más viejas se llaman igual: la primera sin número.
        let before = self
            .sessions
            .iter()
            .filter(|o| o.id < id && self.own_name(o.id, cx).is_none())
            .filter(|o| self.folder_of(o.id, false, cx).as_deref() == Some(folder.as_str()))
            .count();
        if before == 0 {
            folder
        } else {
            format!("{folder} {}", before + 1)
        }
    }

    /// El nombre que no sale de la carpeta: el puesto a mano, la tarea del agente, el de una plantilla
    /// o el de la conexión.
    fn own_name(&self, id: u64, cx: &App) -> Option<String> {
        let e = self.sessions.get(id)?;
        if e.value.manual_name {
            return Some(e.name.clone());
        }
        self.agent_task(id, false, cx).or_else(|| {
            (e.value.remote.is_some() || !is_shell_name(&e.name, e.value.shell.as_deref())).then(|| e.name.clone())
        })
    }

    /// Nombre de la carpeta de una terminal, si se conoce.
    pub(super) fn folder_of(&self, id: u64, docked: bool, cx: &App) -> Option<String> {
        let cwd = self.terminal(id, docked)?.read(cx).cwd()?;
        Some(folder_label(&cwd.to_string_lossy()))
    }

    /// El programa de la sesión para el tooltip ("PowerShell", "bash"…).
    pub(super) fn session_shell(&self, id: u64) -> Option<String> {
        let e = self.sessions.get(id).filter(|e| e.value.remote.is_none())?;
        Some(crate::sessions::shell_label(e.value.shell.as_deref()))
    }
}

#[cfg(test)]
mod tests {
    use super::{is_generic_title, is_shell_name};

    #[test]
    fn nombres_que_puso_kuntur() {
        assert!(is_shell_name("PowerShell 2", None));
        assert!(is_shell_name("nushell-raro", Some("nushell-raro")));
        assert!(is_shell_name("nushell-raro 3", Some("nushell-raro")));
        assert!(!is_shell_name("nushell-raro de pruebas", Some("nushell-raro")));
        assert!(!is_shell_name("api", None));
    }

    #[test]
    fn el_nombre_del_programa_no_es_un_titulo() {
        assert!(is_generic_title("Claude Code", "Claude Code"));
        assert!(is_generic_title("gemini cli", "Gemini CLI"));
        assert!(!is_generic_title("Claude Code en el servidor", "Claude Code"));
    }
}

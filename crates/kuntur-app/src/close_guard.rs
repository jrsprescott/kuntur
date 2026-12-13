//! Avisar antes de cerrar (Fase 1, interfaz idea 6 / terminales idea 11): qué tiene en marcha una
//! sesión y si cerrar una pestaña o la ventana debe preguntar antes. Lógica pura, sin GPUI: el
//! diálogo está en `workspace/close_confirm_view.rs`.

use kuntur_agents::AgentState;

/// Lo que se perdería al cerrar una sesión.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Activity {
    /// Un agente espera una respuesta (la conversación sigue abierta).
    AgentWaiting,
    /// Un agente está trabajando.
    AgentWorking,
    /// Un programa (que no es un agente conocido) está corriendo en el shell.
    Process,
}

/// Qué tiene en marcha una sesión: el estado de sus agentes (si hay alguno) y si alguna de sus
/// terminales (la principal o la acoplada) tiene un programa corriendo. `None` = solo el shell en
/// el prompt: se cierra sin preguntar.
pub fn activity(agent: Option<AgentState>, program_running: bool) -> Option<Activity> {
    match agent {
        Some(AgentState::Waiting) => Some(Activity::AgentWaiting),
        Some(AgentState::Working) => Some(Activity::AgentWorking),
        None => program_running.then_some(Activity::Process),
    }
}

/// Qué se quiere cerrar.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CloseTarget {
    /// Una pestaña (sesión).
    Session(u64),
    /// La ventana entera (botón × o Alt+F4).
    Window,
}

/// ¿Hay que preguntar? Solo con el ajuste encendido y algo en marcha.
pub fn must_confirm(enabled: bool, active_sessions: usize) -> bool {
    enabled && active_sessions > 0
}

#[cfg(test)]
mod tests {
    use super::{Activity, activity, must_confirm};
    use kuntur_agents::AgentState;

    #[test]
    fn el_agente_manda_sobre_el_programa() {
        assert_eq!(activity(Some(AgentState::Waiting), true), Some(Activity::AgentWaiting));
        assert_eq!(activity(Some(AgentState::Working), false), Some(Activity::AgentWorking));
    }

    #[test]
    fn un_programa_sin_agente_tambien_cuenta() {
        assert_eq!(activity(None, true), Some(Activity::Process));
        assert_eq!(
            activity(None, false),
            None,
            "el shell en el prompt se cierra sin preguntar"
        );
    }

    #[test]
    fn solo_pregunta_con_algo_en_marcha_y_el_ajuste_encendido() {
        assert!(must_confirm(true, 1));
        assert!(!must_confirm(true, 0));
        assert!(!must_confirm(false, 3));
    }
}

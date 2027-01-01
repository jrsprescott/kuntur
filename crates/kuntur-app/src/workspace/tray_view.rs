//! Fase 3 · Las sesiones siguen vivas al cerrar la ventana: con "Al cerrar la ventana: seguir en la
//! bandeja" (`al_cerrar_ventana = "bandeja"`), el × y Alt+F4 ocultan la ventana en vez de cerrarla.
//! Los shells, los agentes, el monitor y las notificaciones siguen; GPUI no dibuja mientras la
//! ventana está oculta (Windows no le manda `WM_PAINT`). El ícono del área de notificación la vuelve
//! a mostrar (doble clic o "Mostrar Kuntur"); "Salir" pasa por el aviso de cierre si hay algo en
//! marcha. La parte de Windows está en `crate::tray`.

use super::*;
use crate::i18n::{T, t};
use crate::tray::{Tray, TrayEvent, TrayTexts};
use kuntur_config::CloseAction;

#[derive(Default)]
pub(super) struct TrayState {
    /// El ícono (solo en el modo bandeja).
    icon: Option<Tray>,
    /// La ventana está oculta en la bandeja.
    hidden: bool,
    /// Ya se avisó (una vez por ejecución) que Kuntur sigue en la bandeja.
    told: bool,
    /// Espera los clics del ícono (sin sondeo: `await` sobre el canal).
    _events: Option<Task<()>>,
}

fn tray_texts() -> TrayTexts {
    TrayTexts {
        tooltip: t(T::TrayTooltip).to_string(),
        show: t(T::TrayShow).to_string(),
        quit: t(T::TrayQuit).to_string(),
    }
}

impl Workspace {
    /// Pone o quita el ícono según el ajuste (al arrancar y al cambiarlo en Configuración).
    pub(super) fn sync_tray(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let wanted = self.settings.close_action == CloseAction::Tray;
        if !wanted {
            self.tray.icon = None;
            self.tray._events = None;
            if self.tray.hidden {
                self.show_from_tray(window, cx);
            }
            return;
        }
        if let Some(icon) = &self.tray.icon {
            icon.set_texts(&tray_texts());
            return;
        }
        let Some((icon, events)) = Tray::new(&tray_texts()) else {
            return;
        };
        self.tray.icon = Some(icon);
        self.tray._events = Some(cx.spawn_in(window, async move |this, cx| {
            while let Ok(event) = events.recv().await {
                if this
                    .update_in(cx, |w, window, cx| w.on_tray_event(event, window, cx))
                    .is_err()
                {
                    break;
                }
            }
        }));
    }

    /// Al cambiar el idioma: los textos del ícono y de su menú.
    pub(super) fn refresh_tray_texts(&self) {
        if let Some(icon) = &self.tray.icon {
            icon.set_texts(&tray_texts());
        }
    }

    /// Configuración: "Al cerrar la ventana".
    pub(super) fn set_close_action(&mut self, action: CloseAction, window: &mut Window, cx: &mut Context<Self>) {
        self.settings.close_action = action;
        self.persist();
        self.sync_tray(window, cx);
        cx.notify();
    }

    /// El × o Alt+F4 en el modo bandeja: oculta la ventana. `true` si la ocultó (no se cierra).
    pub(super) fn tray_takes_close(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        if self.settings.close_action != CloseAction::Tray || self.tray.icon.is_none() {
            return false;
        }
        self.hide_to_tray(window, cx);
        true
    }

    fn hide_to_tray(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        // Lo que flota se cierra (al volver se ve la terminal, como se dejó).
        self.palette = None;
        self.overview = None;
        self.tab_menu = None;
        self.shell_menu = None;
        crate::tray::set_window_shown(window, false);
        self.tray.hidden = true;
        self.window_active = false;
        if !self.tray.told && !crate::monitor::in_smoke_test() {
            self.tray.told = true;
            crate::notify::show_toast(t(T::TrayHiddenTitle).to_string(), t(T::TrayHiddenBody).to_string());
        }
        cx.notify();
    }

    pub(super) fn show_from_tray(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        crate::tray::set_window_shown(window, true);
        self.tray.hidden = false;
        window.activate_window();
        window.refresh();
        self.focus_active(window, cx);
        cx.notify();
    }

    fn on_tray_event(&mut self, event: TrayEvent, window: &mut Window, cx: &mut Context<Self>) {
        match event {
            TrayEvent::Show => self.show_from_tray(window, cx),
            TrayEvent::Quit => {
                // A la vista, por si el aviso de cierre tiene algo que preguntar.
                self.show_from_tray(window, cx);
                self.request_quit(window, cx);
            }
        }
    }

    /// Prueba de humo (`KUNTUR_SMOKE_TRAY`): "on" enciende el modo bandeja (sin guardar); "hide"
    /// además oculta la ventana a los 5 s, como el ×, para medir la RAM y la CPU con ella oculta.
    pub(super) fn smoke_tray(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Ok(mode) = std::env::var("KUNTUR_SMOKE_TRAY") else {
            return;
        };
        self.config_path = None;
        self.settings.close_action = CloseAction::Tray;
        if mode == "hide" {
            cx.spawn_in(window, async move |this, cx| {
                cx.background_executor().timer(Duration::from_secs(5)).await;
                let _ = this.update_in(cx, |w, window, cx| {
                    if !w.window_may_close(window, cx) {
                        cx.notify();
                    }
                });
            })
            .detach();
        }
    }
}

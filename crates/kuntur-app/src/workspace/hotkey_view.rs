//! Fase 3 · Terminal desplegable global: registra (o cambia, o quita) el atajo del sistema según
//! Configuración y, cuando trae Kuntur al frente, le devuelve el teclado a la terminal activa. El
//! hilo del atajo y la lógica pura están en `crate::global_hotkey`.

use kuntur_config::GlobalHotkey;

use super::*;
use crate::global_hotkey::{Toggle, combos};
use crate::i18n::{T, t};

/// Estado del atajo global dentro del `Workspace`.
#[derive(Default)]
pub(super) struct HotkeyState {
    /// Hilo que espera el atajo (soltarlo lo desregistra).
    #[cfg(windows)]
    thread: Option<crate::global_hotkey::HotkeyThread>,
    _events: Option<Task<()>>,
    /// Combinación registrada (con Win o con Ctrl+Alt).
    pub(super) active: Option<&'static str>,
    /// Windows no dejó registrar ninguna (otra app la usa).
    pub(super) taken: bool,
}

/// HWND de la ventana de GPUI, como entero.
#[cfg(windows)]
fn window_hwnd(window: &Window) -> Option<isize> {
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    let handle = HasWindowHandle::window_handle(window).ok()?;
    match handle.as_raw() {
        RawWindowHandle::Win32(h) => Some(h.hwnd.get()),
        _ => None,
    }
}

impl Workspace {
    /// Registra el atajo de Configuración (soltando el anterior). En las pruebas de humo nunca: un
    /// atajo global se le quitaría al resto de la PC.
    pub(super) fn apply_global_hotkey(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.hotkey = HotkeyState::default();
        let choice = self.settings.global_hotkey;
        let smoke = std::env::vars_os().any(|(k, _)| k.to_string_lossy().starts_with("KUNTUR_SMOKE_"));
        if choice == GlobalHotkey::Off || smoke {
            return;
        }
        #[cfg(windows)]
        {
            let Some(hwnd) = window_hwnd(window) else { return };
            let (tx, rx) = smol::channel::unbounded::<Toggle>();
            let started = crate::global_hotkey::HotkeyThread::start(
                combos(choice),
                hwnd,
                self.settings.global_hotkey_dropdown,
                move |toggle| {
                    let _ = tx.try_send(toggle);
                },
            );
            if let Ok(thread) = started {
                let first = combos(choice).first().map(|c| c.label);
                if first != Some(thread.label) {
                    self.show_notice(t(T::HotkeyFallback), cx);
                }
                self.hotkey.active = Some(thread.label);
                self.hotkey.thread = Some(thread);
                self.hotkey._events = Some(cx.spawn_in(window, async move |this, cx| {
                    while let Ok(toggle) = rx.recv().await {
                        if this
                            .update_in(cx, |w, window, cx| w.on_global_hotkey(toggle, window, cx))
                            .is_err()
                        {
                            break;
                        }
                    }
                }));
            } else {
                self.hotkey.taken = true;
                self.show_notice(t(T::HotkeyTaken), cx);
            }
        }
        #[cfg(not(windows))]
        let _ = (window, cx);
    }

    /// El hilo del atajo ya trajo la ventana al frente (o la minimizó): aquí solo se le devuelve el
    /// teclado a la terminal activa.
    fn on_global_hotkey(&mut self, toggle: Toggle, window: &mut Window, cx: &mut Context<Self>) {
        if toggle == Toggle::Show {
            self.focus_active(window, cx);
        }
    }

    /// Configuración: otro atajo (o ninguno).
    pub(super) fn set_global_hotkey(&mut self, choice: GlobalHotkey, window: &mut Window, cx: &mut Context<Self>) {
        self.settings.global_hotkey = choice;
        self.persist();
        self.apply_global_hotkey(window, cx);
    }

    /// Configuración: modo desplegable encendido o apagado (vuelve a registrar el atajo con él).
    pub(super) fn set_global_hotkey_dropdown(&mut self, on: bool, window: &mut Window, cx: &mut Context<Self>) {
        self.settings.global_hotkey_dropdown = on;
        self.persist();
        self.apply_global_hotkey(window, cx);
    }

    /// Explicación de la fila de Configuración cuando el atajo no es el elegido: ocupado por otra
    /// app, o Win ocupado y en uso Ctrl+Alt.
    pub(super) fn global_hotkey_status(&self) -> Option<&'static str> {
        if self.hotkey.taken {
            return Some(t(T::HotkeyTaken));
        }
        let first = combos(self.settings.global_hotkey).first().map(|c| c.label);
        match self.hotkey.active {
            Some(label) if Some(label) != first => Some(t(T::HotkeyFallback)),
            _ => None,
        }
    }
}

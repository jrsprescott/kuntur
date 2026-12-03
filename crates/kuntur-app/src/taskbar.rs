//! Progreso en el botón de la barra de tareas de Windows (`ITaskbarList3`), como Windows Terminal:
//! verde con el porcentaje, rojo si hubo error, amarillo en pausa, animado si es indeterminado.
//! Muestra el progreso más relevante de todas las sesiones (OSC 9;4, ver `kuntur_term::progress`).
//! En otros sistemas no hace nada.

use gpui_kit::Window;
use kuntur_term::progress::Progress;

/// Barra de tareas de la ventana; recuerda lo último que mostró para no repetir llamadas.
pub struct Taskbar {
    #[cfg(windows)]
    imp: Option<imp::Native>,
    last: Option<Progress>,
}

impl Taskbar {
    pub fn new(window: &Window) -> Self {
        #[cfg(not(windows))]
        let _ = window;
        Self {
            #[cfg(windows)]
            imp: imp::Native::new(window),
            last: None,
        }
    }

    /// Muestra `progress` (o lo quita con `None`).
    pub fn set(&mut self, progress: Option<Progress>) {
        if self.last == progress {
            return;
        }
        self.last = progress;
        #[cfg(windows)]
        if let Some(native) = &self.imp {
            native.set(progress);
        }
    }
}

#[cfg(windows)]
mod imp {
    use std::ffi::c_void;

    use gpui_kit::Window;
    use kuntur_term::progress::Progress;
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    use windows::Win32::Foundation::HWND;
    use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, CoCreateInstance};
    use windows::Win32::UI::Shell::{
        ITaskbarList3, TBPF_ERROR, TBPF_INDETERMINATE, TBPF_NOPROGRESS, TBPF_NORMAL, TBPF_PAUSED, TBPFLAG, TaskbarList,
    };

    /// Estado y porcentaje para `SetProgressState` / `SetProgressValue`.
    pub(super) fn flags(progress: Option<Progress>) -> (TBPFLAG, u64) {
        match progress {
            None => (TBPF_NOPROGRESS, 0),
            Some(Progress::Normal(n)) => (TBPF_NORMAL, u64::from(n)),
            Some(Progress::Error(n)) => (TBPF_ERROR, u64::from(n)),
            Some(Progress::Paused(n)) => (TBPF_PAUSED, u64::from(n)),
            Some(Progress::Indeterminate) => (TBPF_INDETERMINATE, 0),
        }
    }

    pub(super) struct Native {
        list: ITaskbarList3,
        hwnd: HWND,
    }

    impl Native {
        pub(super) fn new(window: &Window) -> Option<Self> {
            let handle = HasWindowHandle::window_handle(window).ok()?;
            let RawWindowHandle::Win32(h) = handle.as_raw() else {
                return None;
            };
            let hwnd = HWND(h.hwnd.get() as *mut c_void);
            // SAFETY: se llama en el hilo de la interfaz, donde GPUI ya inicializó COM con
            // `OleInitialize` (apartamento STA); `TaskbarList` es la clase registrada por el shell
            // para `ITaskbarList3` y el resultado se comprueba.
            let list: ITaskbarList3 = unsafe { CoCreateInstance(&TaskbarList, None, CLSCTX_INPROC_SERVER) }.ok()?;
            // SAFETY: `HrInit` es obligatorio antes de usar la interfaz recién creada.
            unsafe { list.HrInit() }.ok()?;
            Some(Self { list, hwnd })
        }

        pub(super) fn set(&self, progress: Option<Progress>) {
            let (state, value) = flags(progress);
            // Un error (por ejemplo, Explorer reiniciándose) se ignora: es solo un indicador.
            // SAFETY: `hwnd` es la ventana de GPUI que creó este `Native` y vive tanto como el
            // `Workspace` que lo guarda; `list` ya pasó `HrInit`.
            let _ = unsafe { self.list.SetProgressState(self.hwnd, state) };
            if state != TBPF_NOPROGRESS && state != TBPF_INDETERMINATE {
                // SAFETY: igual que arriba; `value` está entre 0 y 100.
                let _ = unsafe { self.list.SetProgressValue(self.hwnd, value, 100) };
            }
        }
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn estados_de_la_barra_de_tareas() {
            assert_eq!(flags(None), (TBPF_NOPROGRESS, 0));
            assert_eq!(flags(Some(Progress::Normal(40))), (TBPF_NORMAL, 40));
            assert_eq!(flags(Some(Progress::Error(30))), (TBPF_ERROR, 30));
            assert_eq!(flags(Some(Progress::Paused(70))), (TBPF_PAUSED, 70));
            assert_eq!(flags(Some(Progress::Indeterminate)).0, TBPF_INDETERMINATE);
        }
    }
}

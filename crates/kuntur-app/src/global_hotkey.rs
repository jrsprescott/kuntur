//! Fase 3 · Terminal desplegable global ("modo Quake"): un atajo del sistema (`RegisterHotKey`) que
//! trae Kuntur al frente —aunque esté minimizado o detrás de otra ventana— y, si ya tiene el foco,
//! lo minimiza. Opcional: modo "desplegable", que la coloca arriba de la pantalla donde está el
//! mouse, a lo ancho y con el 45 % del alto.
//!
//! Sin sondeos: un hilo propio registra el atajo y espera en `GetMessageW` (bloqueado, sin CPU)
//! hasta que llega `WM_HOTKEY` o `WM_QUIT` (al soltar [`HotkeyThread`]). Ese hilo decide y mueve la
//! ventana con llamadas asíncronas de Win32 (`ShowWindowAsync`, `SetWindowPos` con
//! `SWP_ASYNCWINDOWPOS`): nunca entra al bucle de GPUI desde dentro de un `update` (ver la nota de
//! `WebView2`), y avisa a la vista por un canal para que termine de darle el foco.
//!
//! Lógica pura arriba (con pruebas); lo nativo, abajo y solo en Windows.

use kuntur_config::GlobalHotkey;

/// Alto de la ventana en modo desplegable (fracción del área de trabajo de la pantalla).
pub const DROPDOWN_HEIGHT: f32 = 0.45;
/// Alto mínimo en modo desplegable (píxeles físicos): por debajo la terminal no sirve.
const DROPDOWN_MIN_HEIGHT: i32 = 320;

/// Modificadores de `RegisterHotKey`.
pub const MOD_ALT: u32 = 0x0001;
pub const MOD_CONTROL: u32 = 0x0002;
pub const MOD_WIN: u32 = 0x0008;

/// Qué hace el atajo.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Toggle {
    /// Traer Kuntur al frente (restaurarlo si estaba minimizado).
    Show,
    /// Minimizarlo (el foco vuelve a la ventana de antes).
    Hide,
}

/// Cómo está la ventana de Kuntur cuando se pulsa el atajo.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WindowState {
    /// A la vista y con el foco.
    Focused,
    /// A la vista, detrás de otra ventana o sin el foco.
    Behind,
    Minimized,
}

/// Con el foco → ocultar; minimizada, detrás de otra ventana o sin foco → mostrar.
pub fn decide(state: WindowState) -> Toggle {
    match state {
        WindowState::Focused => Toggle::Hide,
        WindowState::Behind | WindowState::Minimized => Toggle::Show,
    }
}

/// Una combinación posible del atajo: modificadores y su nombre para mostrar.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Combo {
    pub modifiers: u32,
    pub label: &'static str,
}

const WIN: Combo = Combo {
    modifiers: MOD_WIN,
    label: "Win+`",
};
const CTRL_ALT: Combo = Combo {
    modifiers: MOD_CONTROL | MOD_ALT,
    label: "Ctrl+Alt+`",
};

/// Combinaciones a probar, en orden: con Win ocupado (por ejemplo, por Windows Terminal) se cae
/// en Ctrl+Alt.
pub fn combos(choice: GlobalHotkey) -> &'static [Combo] {
    match choice {
        GlobalHotkey::WinBacktick => &[WIN, CTRL_ALT],
        GlobalHotkey::CtrlAltBacktick => &[CTRL_ALT],
        GlobalHotkey::Off => &[],
    }
}

/// Rectángulo en píxeles físicos.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rect {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
}

/// Lugar de la ventana en modo desplegable: arriba del área de trabajo (sin la barra de tareas), a
/// lo ancho y con el [`DROPDOWN_HEIGHT`] del alto (nunca menos de 320 px ni más que la pantalla).
pub fn dropdown_rect(work: Rect) -> Rect {
    let wanted = crate::num::round_i32(crate::num::to_f32(f64::from(work.h)) * DROPDOWN_HEIGHT);
    Rect {
        x: work.x,
        y: work.y,
        w: work.w,
        h: wanted.max(DROPDOWN_MIN_HEIGHT).min(work.h),
    }
}

#[cfg(windows)]
pub use imp::HotkeyThread;

#[cfg(windows)]
mod imp {
    use std::sync::mpsc;
    use std::thread::JoinHandle;

    use windows_sys::Win32::Foundation::{HWND, POINT};
    use windows_sys::Win32::Graphics::Gdi::{GetMonitorInfoW, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromPoint};
    use windows_sys::Win32::System::Threading::GetCurrentThreadId;
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
        MAPVK_VSC_TO_VK, MOD_NOREPEAT, MapVirtualKeyW, RegisterHotKey, UnregisterHotKey, VK_OEM_3,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        GetCursorPos, GetForegroundWindow, GetMessageW, HWND_TOP, IsIconic, IsZoomed, MSG, PM_NOREMOVE, PeekMessageW,
        PostThreadMessageW, SW_MINIMIZE, SW_RESTORE, SWP_ASYNCWINDOWPOS, SWP_SHOWWINDOW, SetForegroundWindow,
        SetWindowPos, ShowWindowAsync, WM_HOTKEY, WM_QUIT, WM_USER,
    };

    use super::{Combo, Rect, Toggle, WindowState, decide, dropdown_rect};

    /// Id del atajo dentro del hilo.
    const HOTKEY_ID: i32 = 0x4B55; // "KU"
    /// Código de exploración de la tecla bajo Esc (acento grave en EE. UU., º en España) en cualquier
    /// distribución de teclado.
    const SCAN_UNDER_ESC: u32 = 0x29;

    /// Tecla virtual de la tecla bajo Esc en la distribución actual (si no se sabe, `VK_OEM_3`).
    fn key_under_esc() -> u32 {
        // SAFETY: `MapVirtualKeyW` solo traduce códigos; no tiene precondiciones.
        let vk = unsafe { MapVirtualKeyW(SCAN_UNDER_ESC, MAPVK_VSC_TO_VK) };
        if vk == 0 { u32::from(VK_OEM_3) } else { vk }
    }

    fn hwnd_of(raw: isize) -> HWND {
        std::ptr::with_exposed_provenance_mut(raw.cast_unsigned())
    }

    /// Área de trabajo de la pantalla donde está el mouse.
    fn work_area_under_cursor() -> Option<Rect> {
        let mut pt = POINT { x: 0, y: 0 };
        // SAFETY: `pt` es un POINT válido para la salida.
        if unsafe { GetCursorPos(&raw mut pt) } == 0 {
            return None;
        }
        // SAFETY: sin precondiciones; con `MONITOR_DEFAULTTONEAREST` siempre devuelve una pantalla.
        let monitor = unsafe { MonitorFromPoint(pt, MONITOR_DEFAULTTONEAREST) };
        let mut info = empty_monitor_info(u32::try_from(std::mem::size_of::<MONITORINFO>()).ok()?);
        // SAFETY: `info` es un MONITORINFO con `cbSize` puesto; `monitor` lo devolvió el sistema.
        if unsafe { GetMonitorInfoW(monitor, &raw mut info) } == 0 {
            return None;
        }
        let r = info.rcWork;
        Some(Rect {
            x: r.left,
            y: r.top,
            w: r.right - r.left,
            h: r.bottom - r.top,
        })
    }

    /// `MONITORINFO` vacío con su tamaño puesto (lo pide `GetMonitorInfoW`).
    fn empty_monitor_info(size: u32) -> MONITORINFO {
        MONITORINFO {
            cbSize: size,
            rcMonitor: windows_sys::Win32::Foundation::RECT {
                left: 0,
                top: 0,
                right: 0,
                bottom: 0,
            },
            rcWork: windows_sys::Win32::Foundation::RECT {
                left: 0,
                top: 0,
                right: 0,
                bottom: 0,
            },
            dwFlags: 0,
        }
    }

    /// Lo que hace el atajo con la ventana. Todo asíncrono: el hilo de GPUI lo procesa en su
    /// propio bucle de mensajes, nunca desde aquí.
    fn toggle_window(hwnd: HWND, dropdown: bool) -> Toggle {
        // SAFETY: sin precondiciones.
        let foreground = unsafe { GetForegroundWindow() };
        // SAFETY: `hwnd` es la ventana de Kuntur (si ya no existe, la función devuelve 0).
        let minimized = unsafe { IsIconic(hwnd) } != 0;
        let state = if minimized {
            WindowState::Minimized
        } else if foreground == hwnd {
            WindowState::Focused
        } else {
            WindowState::Behind
        };
        let action = decide(state);
        match action {
            Toggle::Hide => {
                // SAFETY: pide minimizar sin esperar (lo procesa el hilo dueño de la ventana).
                unsafe { ShowWindowAsync(hwnd, SW_MINIMIZE) };
            }
            Toggle::Show => {
                // SAFETY: igual que arriba; `IsZoomed` solo consulta.
                let maximized = unsafe { IsZoomed(hwnd) } != 0;
                if minimized || (dropdown && maximized) {
                    // SAFETY: pide restaurar sin esperar.
                    unsafe { ShowWindowAsync(hwnd, SW_RESTORE) };
                }
                if dropdown && let Some(work) = work_area_under_cursor() {
                    let r = dropdown_rect(work);
                    // SAFETY: `SWP_ASYNCWINDOWPOS` deja el cambio en la cola del hilo de la ventana
                    // (no bloquea a este hilo ni entra al bucle de GPUI).
                    unsafe { SetWindowPos(hwnd, HWND_TOP, r.x, r.y, r.w, r.h, SWP_ASYNCWINDOWPOS | SWP_SHOWWINDOW) };
                }
                // El proceso acaba de recibir el atajo: Windows le deja tomar el primer plano.
                // SAFETY: sin precondiciones sobre `hwnd` (si no existe, falla sin más).
                unsafe { SetForegroundWindow(hwnd) };
            }
        }
        action
    }

    /// Hilo del atajo global; al soltarlo, se desregistra y termina.
    #[derive(Debug)]
    pub struct HotkeyThread {
        thread_id: u32,
        handle: Option<JoinHandle<()>>,
        /// Combinación que se registró (con Win o con Ctrl+Alt).
        pub label: &'static str,
    }

    impl HotkeyThread {
        /// Registra el primero de `combos` que Windows acepte para la ventana `hwnd` (su HWND como
        /// entero). `on_toggle` se llama desde el hilo del atajo cada vez que se pulsa. Falla si
        /// ninguna combinación está libre.
        pub fn start(
            combos: &'static [Combo],
            hwnd: isize,
            dropdown: bool,
            on_toggle: impl Fn(Toggle) + Send + 'static,
        ) -> std::io::Result<Self> {
            let (ready_tx, ready_rx) = mpsc::channel::<Result<(u32, &'static str), std::io::Error>>();
            let handle = std::thread::Builder::new().name("kuntur-atajo".into()).spawn(move || {
                let mut msg = MSG::default();
                // Crea la cola de mensajes del hilo antes de avisar (si no, `WM_QUIT` se perdería).
                // SAFETY: `msg` es un MSG válido; `PM_NOREMOVE` no saca nada.
                unsafe { PeekMessageW(&raw mut msg, std::ptr::null_mut(), WM_USER, WM_USER, PM_NOREMOVE) };
                // SAFETY: sin precondiciones.
                let thread_id = unsafe { GetCurrentThreadId() };
                let vk = key_under_esc();
                let mut registered = None;
                for combo in combos {
                    // SAFETY: atajo de este hilo (HWND nulo: `WM_HOTKEY` llega a su cola).
                    let ok =
                        unsafe { RegisterHotKey(std::ptr::null_mut(), HOTKEY_ID, combo.modifiers | MOD_NOREPEAT, vk) };
                    if ok != 0 {
                        registered = Some(combo.label);
                        break;
                    }
                }
                let Some(label) = registered else {
                    let _ = ready_tx.send(Err(std::io::Error::last_os_error()));
                    return;
                };
                let _ = ready_tx.send(Ok((thread_id, label)));
                let hwnd = hwnd_of(hwnd);
                // Bloqueado sin CPU hasta el próximo mensaje; 0 = WM_QUIT, -1 = error.
                // SAFETY: `msg` es un MSG válido para la salida; HWND nulo = mensajes del hilo.
                while unsafe { GetMessageW(&raw mut msg, std::ptr::null_mut(), 0, 0) } > 0 {
                    if msg.message == WM_HOTKEY && usize::try_from(HOTKEY_ID).ok() == Some(msg.wParam) {
                        on_toggle(toggle_window(hwnd, dropdown));
                    }
                }
                // SAFETY: el atajo lo registró este mismo hilo con este id.
                unsafe { UnregisterHotKey(std::ptr::null_mut(), HOTKEY_ID) };
            })?;
            match ready_rx.recv() {
                Ok(Ok((thread_id, label))) => Ok(Self {
                    thread_id,
                    handle: Some(handle),
                    label,
                }),
                Ok(Err(e)) => {
                    let _ = handle.join();
                    Err(e)
                }
                Err(_) => {
                    let _ = handle.join();
                    Err(std::io::Error::other("el hilo del atajo terminó antes de tiempo"))
                }
            }
        }
    }

    impl Drop for HotkeyThread {
        fn drop(&mut self) {
            // SAFETY: `thread_id` es el del hilo del atajo, que ya creó su cola de mensajes.
            unsafe { PostThreadMessageW(self.thread_id, WM_QUIT, 0, 0) };
            if let Some(h) = self.handle.take() {
                let _ = h.join();
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn con_foco_oculta_y_si_no_muestra() {
        assert_eq!(decide(WindowState::Focused), Toggle::Hide);
        assert_eq!(decide(WindowState::Behind), Toggle::Show);
        assert_eq!(decide(WindowState::Minimized), Toggle::Show);
    }

    #[test]
    fn win_cae_en_ctrl_alt_si_esta_ocupado() {
        let c = combos(GlobalHotkey::WinBacktick);
        assert_eq!(c.len(), 2);
        assert_eq!(c[0].modifiers, MOD_WIN);
        assert_eq!(c[1].modifiers, MOD_CONTROL | MOD_ALT);
        assert_eq!(combos(GlobalHotkey::CtrlAltBacktick), &[c[1]]);
        assert!(combos(GlobalHotkey::Off).is_empty());
    }

    #[test]
    fn desplegable_arriba_a_lo_ancho_y_al_45_por_ciento() {
        let work = Rect {
            x: 1920,
            y: 0,
            w: 2560,
            h: 1400,
        };
        assert_eq!(
            dropdown_rect(work),
            Rect {
                x: 1920,
                y: 0,
                w: 2560,
                h: 630,
            }
        );
    }

    #[test]
    fn desplegable_con_alto_minimo_sin_pasarse_de_la_pantalla() {
        let small = Rect {
            x: 0,
            y: 40,
            w: 800,
            h: 600,
        };
        assert_eq!(dropdown_rect(small).h, 320);
        assert_eq!(dropdown_rect(small).y, 40);
        let tiny = Rect { h: 200, ..small };
        assert_eq!(dropdown_rect(tiny).h, 200);
    }
}

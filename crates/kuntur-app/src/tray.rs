//! Ícono en el área de notificación de Windows (Fase 3, "las sesiones siguen vivas al cerrar la
//! ventana"): con `al_cerrar_ventana = "bandeja"`, el × oculta la ventana y queda este ícono. Doble
//! clic (o "Mostrar Kuntur" en su menú) la vuelve a mostrar; "Salir" cierra Kuntur.
//!
//! Sin sondeos: el ícono tiene su propia ventana oculta (de Win32, sin dibujo) y Windows le avisa con
//! mensajes; su procedimiento solo manda un [`TrayEvent`] por un canal que la vista espera con
//! `await`. También ocultar y mostrar la ventana de GPUI (`ShowWindow`): oculta, Windows no le manda
//! `WM_PAINT` y GPUI no dibuja nada. En otros sistemas no hace nada.

use gpui_kit::Window;

/// Lo que pidió el usuario desde el ícono.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TrayEvent {
    /// Doble clic o "Mostrar Kuntur".
    Show,
    /// "Salir".
    Quit,
}

/// Opciones del menú del ícono (el id de cada una en `AppendMenuW`).
const MENU_SHOW: usize = 1;
const MENU_QUIT: usize = 2;

/// Qué evento corresponde a la opción elegida del menú (0 = se cerró sin elegir).
pub fn menu_event(id: usize) -> Option<TrayEvent> {
    match id {
        MENU_SHOW => Some(TrayEvent::Show),
        MENU_QUIT => Some(TrayEvent::Quit),
        _ => None,
    }
}

/// Textos del ícono (en el idioma de la interfaz).
#[derive(Clone, Debug)]
pub struct TrayTexts {
    pub tooltip: String,
    pub show: String,
    pub quit: String,
}

/// El ícono, mientras vive. Al soltarlo se quita del área de notificación.
pub struct Tray {
    #[cfg(windows)]
    imp: imp::Native,
}

impl std::fmt::Debug for Tray {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Tray")
    }
}

impl Tray {
    /// Pone el ícono; los clics llegan por el canal devuelto. `None` si Windows no lo permite (o en
    /// otros sistemas).
    pub fn new(texts: &TrayTexts) -> Option<(Self, smol::channel::Receiver<TrayEvent>)> {
        #[cfg(windows)]
        {
            let (tx, rx) = smol::channel::unbounded();
            let imp = imp::Native::new(texts, tx)?;
            Some((Self { imp }, rx))
        }
        #[cfg(not(windows))]
        {
            let _ = texts;
            None
        }
    }

    /// Cambia los textos (al cambiar el idioma).
    pub fn set_texts(&self, texts: &TrayTexts) {
        #[cfg(windows)]
        self.imp.set_texts(texts);
        #[cfg(not(windows))]
        let _ = texts;
    }
}

/// Oculta (`false`) o muestra (`true`) la ventana de GPUI. Mostrarla la trae al frente.
pub fn set_window_shown(window: &Window, shown: bool) {
    #[cfg(windows)]
    imp::set_window_shown(window, shown);
    #[cfg(not(windows))]
    let _ = (window, shown);
}

#[cfg(windows)]
mod imp {
    use std::cell::RefCell;
    use std::ffi::c_void;
    use std::ptr::{null, null_mut};

    use gpui_kit::Window;
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, WPARAM};
    use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows_sys::Win32::UI::Shell::{
        NIF_ICON, NIF_MESSAGE, NIF_TIP, NIM_ADD, NIM_DELETE, NIM_MODIFY, NOTIFYICONDATAW, Shell_NotifyIconW,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        AppendMenuW, CreatePopupMenu, CreateWindowExW, DefWindowProcW, DestroyIcon, DestroyMenu, DestroyWindow,
        GetCursorPos, GetSystemMetrics, HICON, IDI_APPLICATION, IMAGE_ICON, IsIconic, LR_DEFAULTCOLOR, LoadIconW,
        LoadImageW, MF_SEPARATOR, MF_STRING, PostMessageW, RegisterClassW, RegisterWindowMessageW, SM_CXSMICON,
        SM_CYSMICON, SW_HIDE, SW_RESTORE, SW_SHOW, SetForegroundWindow, ShowWindow, TPM_RETURNCMD, TPM_RIGHTBUTTON,
        TrackPopupMenu, WM_APP, WM_CONTEXTMENU, WM_LBUTTONDBLCLK, WM_NULL, WM_RBUTTONUP, WNDCLASSW, WS_EX_TOOLWINDOW,
        WS_OVERLAPPED,
    };

    use super::{TrayEvent, TrayTexts, menu_event};

    /// Mensaje con el que Windows avisa los clics en el ícono.
    const CALLBACK: u32 = WM_APP + 0x4B;
    const ICON_ID: u32 = 1;

    /// Lo que necesita el procedimiento de la ventana del ícono (hilo de la interfaz).
    struct Shared {
        tx: smol::channel::Sender<TrayEvent>,
        show: Vec<u16>,
        quit: Vec<u16>,
        /// Para volver a poner el ícono si el Explorador se reinicia.
        data: NOTIFYICONDATAW,
        taskbar_created: u32,
    }

    thread_local! {
        static SHARED: RefCell<Option<Shared>> = const { RefCell::new(None) };
    }

    fn wide(text: &str) -> Vec<u16> {
        text.encode_utf16().chain(std::iter::once(0)).collect()
    }

    /// Copia `text` (cortado si no entra) en el campo de texto fijo `dst`, terminado en 0.
    fn copy_tip(dst: &mut [u16; 128], text: &str) {
        let mut n = 0;
        for (slot, unit) in dst.iter_mut().zip(text.encode_utf16().take(127)) {
            *slot = unit;
            n += 1;
        }
        if let Some(end) = dst.get_mut(n) {
            *end = 0;
        }
    }

    pub(super) struct Native {
        hwnd: HWND,
        icon: HICON,
        /// El ícono salió de `LoadImageW` (se libera) y no es el compartido del sistema.
        own_icon: bool,
    }

    impl Native {
        pub(super) fn new(texts: &TrayTexts, tx: smol::channel::Sender<TrayEvent>) -> Option<Self> {
            let class = wide("KunturTrayWindow");
            // SAFETY: `GetModuleHandleW(null)` devuelve el módulo del propio ejecutable; no se libera.
            let instance = unsafe { GetModuleHandleW(null()) };
            let wc = WNDCLASSW {
                lpfnWndProc: Some(wndproc),
                hInstance: instance,
                lpszClassName: class.as_ptr(),
                ..WNDCLASSW::default()
            };
            // SAFETY: `wc` apunta a datos válidos durante la llamada; registrar dos veces la misma
            // clase solo falla (devuelve 0) y la ventana se crea igual con la ya registrada.
            let _ = unsafe { RegisterClassW(&raw const wc) };
            let title = wide("Kuntur");
            // SAFETY: clase registrada arriba; ventana de herramientas nunca visible (sin
            // `WS_VISIBLE`), solo para recibir los mensajes del ícono y ser dueña de su menú.
            let hwnd = unsafe {
                CreateWindowExW(
                    WS_EX_TOOLWINDOW,
                    class.as_ptr(),
                    title.as_ptr(),
                    WS_OVERLAPPED,
                    0,
                    0,
                    0,
                    0,
                    null_mut(),
                    null_mut(),
                    instance,
                    null(),
                )
            };
            if hwnd.is_null() {
                return None;
            }
            let (icon, own_icon) = load_icon(instance);
            let mut data = NOTIFYICONDATAW {
                cbSize: u32::try_from(size_of::<NOTIFYICONDATAW>()).unwrap_or(0),
                hWnd: hwnd,
                uID: ICON_ID,
                uFlags: NIF_ICON | NIF_MESSAGE | NIF_TIP,
                uCallbackMessage: CALLBACK,
                hIcon: icon,
                ..NOTIFYICONDATAW::default()
            };
            copy_tip(&mut data.szTip, &texts.tooltip);
            let taskbar_created = wide("TaskbarCreated");
            // SAFETY: cadena terminada en 0 válida durante la llamada.
            let taskbar_created = unsafe { RegisterWindowMessageW(taskbar_created.as_ptr()) };
            // SAFETY: `data` está completo (tamaño, ventana, id, ícono y mensaje) y vive durante la llamada.
            let added = unsafe { Shell_NotifyIconW(NIM_ADD, &raw const data) } != 0;
            if !added {
                // SAFETY: la ventana la creó esta función y nadie más la usa.
                let _ = unsafe { DestroyWindow(hwnd) };
                if own_icon {
                    // SAFETY: el ícono salió de `LoadImageW` y no se usa en otro lado.
                    let _ = unsafe { DestroyIcon(icon) };
                }
                return None;
            }
            SHARED.with_borrow_mut(|s| {
                *s = Some(Shared {
                    tx,
                    show: wide(&texts.show),
                    quit: wide(&texts.quit),
                    data,
                    taskbar_created,
                });
            });
            Some(Self { hwnd, icon, own_icon })
        }

        pub(super) fn set_texts(&self, texts: &TrayTexts) {
            let data = SHARED.with_borrow_mut(|s| {
                let s = s.as_mut()?;
                s.data.hWnd = self.hwnd;
                s.show = wide(&texts.show);
                s.quit = wide(&texts.quit);
                copy_tip(&mut s.data.szTip, &texts.tooltip);
                Some(s.data)
            });
            if let Some(data) = data {
                // SAFETY: `data` es el del ícono puesto por `new` (misma ventana e id).
                let _ = unsafe { Shell_NotifyIconW(NIM_MODIFY, &raw const data) };
            }
        }
    }

    impl Drop for Native {
        fn drop(&mut self) {
            let data = NOTIFYICONDATAW {
                cbSize: u32::try_from(size_of::<NOTIFYICONDATAW>()).unwrap_or(0),
                hWnd: self.hwnd,
                uID: ICON_ID,
                ..NOTIFYICONDATAW::default()
            };
            // SAFETY: quita el ícono que puso `new` (misma ventana e id).
            let _ = unsafe { Shell_NotifyIconW(NIM_DELETE, &raw const data) };
            SHARED.with_borrow_mut(|s| *s = None);
            // SAFETY: la ventana es de este `Native` y ya no recibe nada de Kuntur.
            let _ = unsafe { DestroyWindow(self.hwnd) };
            if self.own_icon {
                // SAFETY: el ícono salió de `LoadImageW` y el área de notificación ya no lo usa.
                let _ = unsafe { DestroyIcon(self.icon) };
            }
        }
    }

    /// El ícono de Kuntur (recurso 1 del ejecutable, ver `build.rs`) en el tamaño chico del sistema;
    /// si no está, el genérico de Windows.
    fn load_icon(instance: *mut c_void) -> (HICON, bool) {
        // SAFETY: lectura de una métrica del sistema, sin punteros.
        let cx = unsafe { GetSystemMetrics(SM_CXSMICON) };
        // SAFETY: igual que arriba.
        let cy = unsafe { GetSystemMetrics(SM_CYSMICON) };
        // `MAKEINTRESOURCE(1)`: el id del recurso va en el valor del puntero.
        let name = std::ptr::without_provenance::<u16>(1);
        // SAFETY: `instance` es el módulo del ejecutable y `name` un id de recurso (no se lee como
        // texto); el resultado se comprueba.
        let icon = unsafe { LoadImageW(instance, name, IMAGE_ICON, cx, cy, LR_DEFAULTCOLOR) };
        if !icon.is_null() {
            return (icon, true);
        }
        // SAFETY: ícono compartido del sistema (no se libera).
        (unsafe { LoadIconW(null_mut(), IDI_APPLICATION) }, false)
    }

    /// Menú del clic derecho: "Mostrar Kuntur" / "Salir", junto al cursor.
    fn show_menu(hwnd: HWND) -> Option<TrayEvent> {
        let (show, quit) = SHARED.with_borrow(|s| s.as_ref().map(|s| (s.show.clone(), s.quit.clone())))?;
        // SAFETY: crea un menú vacío; se destruye abajo.
        let menu = unsafe { CreatePopupMenu() };
        if menu.is_null() {
            return None;
        }
        // SAFETY: `menu` es válido y los textos terminan en 0 y viven durante las llamadas.
        unsafe {
            AppendMenuW(menu, MF_STRING, super::MENU_SHOW, show.as_ptr());
        }
        // SAFETY: igual que arriba (separador sin texto).
        unsafe {
            AppendMenuW(menu, MF_SEPARATOR, 0, null());
        }
        // SAFETY: igual que arriba.
        unsafe {
            AppendMenuW(menu, MF_STRING, super::MENU_QUIT, quit.as_ptr());
        }
        let mut at = POINT { x: 0, y: 0 };
        // SAFETY: `at` es un `POINT` válido donde escribir.
        let _ = unsafe { GetCursorPos(&raw mut at) };
        // SAFETY: sin el foco en la ventana dueña, el menú no se cierra al hacer clic afuera
        // (documentado en `TrackPopupMenu`).
        let _ = unsafe { SetForegroundWindow(hwnd) };
        // SAFETY: `menu` y `hwnd` son válidos; con `TPM_RETURNCMD` devuelve la opción elegida.
        let picked = unsafe { TrackPopupMenu(menu, TPM_RETURNCMD | TPM_RIGHTBUTTON, at.x, at.y, 0, hwnd, null()) };
        // SAFETY: mensaje vacío para que el menú se cierre bien (documentado en `TrackPopupMenu`).
        let _ = unsafe { PostMessageW(hwnd, WM_NULL, 0, 0) };
        // SAFETY: el menú lo creó esta función y ya se cerró.
        let _ = unsafe { DestroyMenu(menu) };
        menu_event(usize::try_from(picked).unwrap_or(0))
    }

    fn send(event: TrayEvent) {
        SHARED.with_borrow(|s| {
            if let Some(s) = s {
                let _ = s.tx.try_send(event);
            }
        });
    }

    /// Procedimiento de la ventana del ícono: traduce los clics a [`TrayEvent`]. No llama a GPUI.
    unsafe extern "system" fn wndproc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
        if msg == CALLBACK {
            // Sin `NOTIFYICON_VERSION_4`, el mensaje del mouse llega en `lparam`.
            match u32::try_from(lparam).unwrap_or(0) {
                WM_LBUTTONDBLCLK => send(TrayEvent::Show),
                WM_RBUTTONUP | WM_CONTEXTMENU => {
                    if let Some(event) = show_menu(hwnd) {
                        send(event);
                    }
                }
                _ => {}
            }
            return 0;
        }
        let readd = SHARED.with_borrow(|s| s.as_ref().filter(|s| s.taskbar_created == msg).map(|s| s.data));
        if let Some(data) = readd {
            // SAFETY: el Explorador se reinició: se vuelve a poner el mismo ícono.
            let _ = unsafe { Shell_NotifyIconW(NIM_ADD, &raw const data) };
            return 0;
        }
        // SAFETY: lo demás, con el comportamiento por defecto de Windows.
        unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
    }

    /// `ShowWindow` sobre la ventana de GPUI.
    pub(super) fn set_window_shown(window: &Window, shown: bool) {
        let Ok(handle) = HasWindowHandle::window_handle(window) else {
            return;
        };
        let RawWindowHandle::Win32(h) = handle.as_raw() else {
            return;
        };
        let hwnd = h.hwnd.get() as HWND;
        if !shown {
            // SAFETY: `hwnd` es la ventana de GPUI, viva mientras dura esta llamada.
            let _ = unsafe { ShowWindow(hwnd, SW_HIDE) };
            return;
        }
        // SAFETY: igual que arriba.
        let minimized = unsafe { IsIconic(hwnd) } != 0;
        // SAFETY: igual que arriba.
        let _ = unsafe { ShowWindow(hwnd, if minimized { SW_RESTORE } else { SW_SHOW }) };
        // SAFETY: igual que arriba; la pidió el usuario (clic en el ícono), así que puede tomar el foco.
        let _ = unsafe { SetForegroundWindow(hwnd) };
    }

    #[cfg(test)]
    mod tests {
        use super::copy_tip;

        #[test]
        fn el_texto_del_icono_se_corta_y_termina_en_cero() {
            let mut tip = [7u16; 128];
            copy_tip(&mut tip, "Kuntur");
            assert_eq!(&tip[..7], &[75, 117, 110, 116, 117, 114, 0]);
            let long = "x".repeat(300);
            copy_tip(&mut tip, &long);
            assert_eq!(tip[127], 0, "el último lugar queda para el 0");
            assert_eq!(tip[126], u16::from(b'x'));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{TrayEvent, menu_event};

    #[test]
    fn las_opciones_del_menu() {
        assert_eq!(menu_event(1), Some(TrayEvent::Show));
        assert_eq!(menu_event(2), Some(TrayEvent::Quit));
        assert_eq!(menu_event(0), None, "cerrar el menú sin elegir no hace nada");
    }
}

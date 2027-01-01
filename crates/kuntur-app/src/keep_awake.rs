//! No suspender la PC mientras un agente trabaja (0.9.0). La pantalla sí se apaga, y cerrar la tapa
//! o suspender a mano siguen funcionando.

/// Pide (o deja de pedir) a Windows que no suspenda. El pedido es del hilo que llama y se pierde con
/// él: llamar siempre desde el hilo de la interfaz.
#[cfg(windows)]
pub fn set(on: bool) {
    use windows_sys::Win32::System::Power::{ES_CONTINUOUS, ES_SYSTEM_REQUIRED, SetThreadExecutionState};
    let flags = if on {
        ES_CONTINUOUS | ES_SYSTEM_REQUIRED
    } else {
        ES_CONTINUOUS
    };
    // SAFETY: solo recibe banderas válidas y no toca memoria del programa.
    unsafe { SetThreadExecutionState(flags) };
}

#[cfg(not(windows))]
pub fn set(_on: bool) {}

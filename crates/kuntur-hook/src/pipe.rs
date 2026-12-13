//! Named pipe local entre el gancho y Kuntur (`\\.\pipe\kuntur-<pid>`).
//!
//! - **Servidor** (Kuntur): un hilo espera clientes; cada conexión es un mensaje (el cliente escribe y
//!   cierra). Escuchan 4 instancias a la vez (ganchos de subagentes en paralelo). La primera
//!   instancia es exclusiva (otro proceso no puede adueñarse del nombre) y se rechazan clientes
//!   remotos. Fase 3: el pipe solo admite al usuario actual (y a SYSTEM): la DACL por defecto daba
//!   lectura a "Todos" y al usuario anónimo, que podían ocupar las instancias.
//! - **Cliente** (el gancho): abre, escribe y cierra. Si el pipe no existe (Kuntur cerrado) vuelve en
//!   el acto; si está ocupado reintenta ~1 s como mucho. Nunca se queda colgado.

/// Tamaño máximo de un mensaje que acepta el servidor (lo demás se descarta).
pub const MAX_MESSAGE_BYTES: usize = 1024 * 1024;

/// Nombre del pipe de la instancia de Kuntur con ese PID.
pub fn pipe_name(pid: u32) -> String {
    format!(r"\\.\pipe\kuntur-{pid}")
}

#[cfg(windows)]
mod imp {
    use std::io::{self, Write};
    use std::os::windows::ffi::OsStrExt;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::thread::JoinHandle;
    use std::time::Duration;

    use windows_sys::Win32::Foundation::{
        CloseHandle, ERROR_NO_DATA, ERROR_PIPE_BUSY, ERROR_PIPE_CONNECTED, GetLastError, HANDLE, INVALID_HANDLE_VALUE,
        LocalFree,
    };
    use windows_sys::Win32::Security::Authorization::{
        ConvertSidToStringSidW, ConvertStringSecurityDescriptorToSecurityDescriptorW, SDDL_REVISION_1,
    };
    use windows_sys::Win32::Security::{
        GetTokenInformation, PSECURITY_DESCRIPTOR, SECURITY_ATTRIBUTES, TOKEN_QUERY, TOKEN_USER, TokenUser,
    };
    use windows_sys::Win32::Storage::FileSystem::{FILE_FLAG_FIRST_PIPE_INSTANCE, PIPE_ACCESS_INBOUND, ReadFile};
    use windows_sys::Win32::System::Pipes::{
        ConnectNamedPipe, CreateNamedPipeW, DisconnectNamedPipe, PIPE_READMODE_BYTE, PIPE_REJECT_REMOTE_CLIENTS,
        PIPE_TYPE_BYTE, PIPE_UNLIMITED_INSTANCES, PIPE_WAIT, WaitNamedPipeW,
    };
    use windows_sys::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};

    use super::MAX_MESSAGE_BYTES;

    fn wide(s: &str) -> Vec<u16> {
        std::ffi::OsStr::new(s).encode_wide().chain(Some(0)).collect()
    }

    /// Handle de una instancia del pipe (se cierra al soltarlo).
    struct Instance(HANDLE);
    // SAFETY: el HANDLE es de este proceso y no está atado a un hilo; `Instance` no se clona y
    // cada instancia la usa un solo hilo a la vez (la que se le mueve al crearlo).
    unsafe impl Send for Instance {}

    impl Drop for Instance {
        fn drop(&mut self) {
            // SAFETY: `self.0` es un handle válido devuelto por `CreateNamedPipeW` (nunca
            // `INVALID_HANDLE_VALUE`: `create` no construye `Instance` en ese caso) y solo se cierra aquí.
            unsafe {
                CloseHandle(self.0);
            }
        }
    }

    /// Handle de un token (se cierra al soltarlo).
    struct Token(HANDLE);

    impl Drop for Token {
        fn drop(&mut self) {
            // SAFETY: `self.0` es el token que abrió `OpenProcessToken` con éxito; solo se cierra aquí.
            unsafe {
                CloseHandle(self.0);
            }
        }
    }

    /// SID del usuario del proceso en texto (`S-1-5-21-…`).
    fn current_user_sid() -> Option<String> {
        let mut token: HANDLE = std::ptr::null_mut();
        // SAFETY: pseudo-handle del proceso actual; no hay que cerrarlo y siempre es válido.
        let process = unsafe { GetCurrentProcess() };
        // SAFETY: `token` es un HANDLE válido para la salida; `process` es el pseudo-handle propio.
        if unsafe { OpenProcessToken(process, TOKEN_QUERY, &raw mut token) } == 0 {
            return None;
        }
        let token = Token(token);
        let mut len = 0u32;
        // SAFETY: con búfer nulo y largo 0 solo devuelve en `len` el tamaño necesario.
        unsafe { GetTokenInformation(token.0, TokenUser, std::ptr::null_mut(), 0, &raw mut len) };
        if (len as usize) < std::mem::size_of::<TOKEN_USER>() {
            return None;
        }
        // Búfer de u64: alineado de sobra para `TOKEN_USER` (punteros).
        let mut buf = vec![0u64; (len as usize).div_ceil(8)];
        // SAFETY: `buf` tiene al menos `len` bytes escribibles y vive durante la llamada.
        let ok = unsafe { GetTokenInformation(token.0, TokenUser, buf.as_mut_ptr().cast(), len, &raw mut len) };
        if ok == 0 {
            return None;
        }
        // SAFETY: `GetTokenInformation(TokenUser)` escribió un `TOKEN_USER` al principio de `buf`,
        // que está alineado (u64) y sigue vivo; el SID al que apunta está dentro del mismo búfer.
        let sid = unsafe { (*buf.as_ptr().cast::<TOKEN_USER>()).User.Sid };
        let mut text: *mut u16 = std::ptr::null_mut();
        // SAFETY: `sid` es el SID válido del token (vive en `buf`); `text` recibe un puntero que
        // reserva el sistema con `LocalAlloc`.
        if unsafe { ConvertSidToStringSidW(sid, &raw mut text) } == 0 || text.is_null() {
            return None;
        }
        let mut n = 0usize;
        // SAFETY: `text` es una cadena UTF-16 terminada en 0 (contrato de `ConvertSidToStringSidW`);
        // se lee hasta el 0.
        while unsafe { *text.wrapping_add(n) } != 0 {
            n += 1;
        }
        // SAFETY: los `n` u16 anteriores al 0 son parte de la misma cadena, viva hasta `LocalFree`.
        let sid_text = String::from_utf16_lossy(unsafe { std::slice::from_raw_parts(text, n) });
        // SAFETY: `text` lo reservó `ConvertSidToStringSidW` con `LocalAlloc` y no se usa más.
        unsafe { LocalFree(text.cast()) };
        Some(sid_text)
    }

    /// Descriptor de seguridad "solo el usuario actual y SYSTEM" (se libera al soltarlo).
    struct UserOnly(PSECURITY_DESCRIPTOR);

    impl UserOnly {
        fn new() -> Option<Self> {
            let sid = current_user_sid()?;
            // D:P = DACL protegida (no hereda); GA = acceso total; SY = SYSTEM. S:(ML;;NW;;;LW) =
            // etiqueta de integridad BAJA: los ganchos de un agente en modo aislado (`kuntur-sandbox`)
            // también pueden escribir en el pipe; quién puede abrirlo lo sigue diciendo la DACL.
            let sddl = wide(&format!("D:P(A;;GA;;;{sid})(A;;GA;;;SY)S:(ML;;NW;;;LW)"));
            let mut sd: PSECURITY_DESCRIPTOR = std::ptr::null_mut();
            // SAFETY: `sddl` es UTF-16 terminado en 0 y vive durante la llamada; `sd` recibe un
            // descriptor reservado con `LocalAlloc` (se libera en `Drop`); el largo de salida es opcional.
            let ok = unsafe {
                ConvertStringSecurityDescriptorToSecurityDescriptorW(
                    sddl.as_ptr(),
                    SDDL_REVISION_1,
                    &raw mut sd,
                    std::ptr::null_mut(),
                )
            };
            (ok != 0 && !sd.is_null()).then_some(Self(sd))
        }

        fn attributes(&self) -> SECURITY_ATTRIBUTES {
            SECURITY_ATTRIBUTES {
                nLength: u32::try_from(std::mem::size_of::<SECURITY_ATTRIBUTES>()).unwrap_or(u32::MAX),
                lpSecurityDescriptor: self.0,
                bInheritHandle: 0,
            }
        }
    }

    impl Drop for UserOnly {
        fn drop(&mut self) {
            // SAFETY: `self.0` lo reservó `ConvertStringSecurityDescriptorToSecurityDescriptorW` con
            // `LocalAlloc` y solo se libera aquí.
            unsafe { LocalFree(self.0.cast()) };
        }
    }

    fn create(name: &[u16], first: bool, security: Option<&UserOnly>) -> io::Result<Instance> {
        let mut open = PIPE_ACCESS_INBOUND;
        if first {
            open |= FILE_FLAG_FIRST_PIPE_INSTANCE;
        }
        let mode = PIPE_TYPE_BYTE | PIPE_READMODE_BYTE | PIPE_WAIT | PIPE_REJECT_REMOTE_CLIENTS;
        let attrs = security.map(UserOnly::attributes);
        let attrs_ptr = attrs.as_ref().map_or(std::ptr::null(), std::ptr::from_ref);
        // SAFETY: `name` es UTF-16 terminado en 0 (de `wide`) y vive durante la llamada; `attrs_ptr`
        // es nulo (seguridad por defecto) o apunta a `attrs`, cuyo descriptor (`security`) sigue vivo.
        let h = unsafe {
            CreateNamedPipeW(
                name.as_ptr(),
                open,
                mode,
                PIPE_UNLIMITED_INSTANCES,
                0,
                64 * 1024,
                0,
                attrs_ptr,
            )
        };
        if h == INVALID_HANDLE_VALUE {
            Err(io::Error::last_os_error())
        } else {
            Ok(Instance(h))
        }
    }

    /// Espera un cliente en la instancia. `true` si se conectó. Un cliente rápido puede conectarse,
    /// escribir y cerrar antes de `ConnectNamedPipe` (`ERROR_PIPE_CONNECTED` / `ERROR_NO_DATA`): lo
    /// que escribió sigue en el búfer y se lee igual.
    fn connect(inst: &Instance) -> bool {
        // SAFETY: `inst.0` es un handle de pipe válido mientras viva `inst`; OVERLAPPED nulo es
        // válido porque el pipe no se abrió en modo superpuesto.
        let ok = unsafe { ConnectNamedPipe(inst.0, std::ptr::null_mut()) };
        // SAFETY: `GetLastError` solo lee el último error de este hilo; no tiene precondiciones.
        ok != 0 || matches!(unsafe { GetLastError() }, ERROR_PIPE_CONNECTED | ERROR_NO_DATA)
    }

    /// Lee hasta que el cliente cierra.
    fn read_all(inst: &Instance) -> Vec<u8> {
        let mut out = Vec::new();
        let mut buf = vec![0u8; 16 * 1024];
        loop {
            let mut n = 0u32;
            // SAFETY: `buf` tiene `buf.len()` bytes escribibles y vive durante la llamada (16 KiB,
            // cabe en u32); `n` es un u32 válido para la salida; sin OVERLAPPED (pipe síncrono).
            let ok = unsafe {
                ReadFile(
                    inst.0,
                    buf.as_mut_ptr(),
                    u32::try_from(buf.len()).expect("el búfer de 16 KiB cabe en u32"),
                    &raw mut n,
                    std::ptr::null_mut(),
                )
            };
            if ok == 0 {
                // ERROR_BROKEN_PIPE: el cliente cerró (fin normal); cualquier otro error también termina.
                break;
            }
            if n == 0 {
                continue;
            }
            if out.len() < MAX_MESSAGE_BYTES {
                out.extend_from_slice(&buf[..n as usize]);
            }
        }
        out.truncate(MAX_MESSAGE_BYTES);
        out
    }

    /// Instancias que escuchan a la vez: hasta 4 ganchos (p. ej. subagentes en paralelo) se atienden
    /// sin esperar; los demás reintentan.
    pub const LISTENERS: usize = 4;

    /// Servidor del pipe; al soltarlo deja de escuchar.
    #[derive(Debug)]
    pub struct PipeServer {
        name: String,
        stop: Arc<AtomicBool>,
        threads: Vec<JoinHandle<()>>,
    }

    impl PipeServer {
        /// Empieza a escuchar en `name`; `on_message` recibe cada mensaje (desde los hilos del
        /// servidor). Falla si el nombre ya está en uso.
        pub fn start(name: &str, on_message: impl Fn(Vec<u8>) + Send + Sync + 'static) -> io::Result<Self> {
            Self::start_with(name, LISTENERS, on_message)
        }

        /// Como [`PipeServer::start`] con `listeners` instancias (mínimo 1): el gancho espera la
        /// respuesta del guardarraíl con una sola.
        pub fn start_with(
            name: &str,
            listeners: usize,
            on_message: impl Fn(Vec<u8>) + Send + Sync + 'static,
        ) -> io::Result<Self> {
            let wname = wide(name);
            // Solo el usuario actual; si no se pudo armar el descriptor, la seguridad por defecto.
            let security = UserOnly::new();
            // La primera, exclusiva: si otro proceso ya tiene el nombre, falla aquí.
            let mut instances = vec![create(&wname, true, security.as_ref())?];
            for _ in 1..listeners.max(1) {
                instances.push(create(&wname, false, security.as_ref())?);
            }
            let stop = Arc::new(AtomicBool::new(false));
            let on_message: Arc<dyn Fn(Vec<u8>) + Send + Sync> = Arc::new(on_message);
            let mut threads = Vec::new();
            for inst in instances {
                let (stop, on_message) = (Arc::clone(&stop), Arc::clone(&on_message));
                threads.push(std::thread::Builder::new().name("kuntur-pipe".into()).spawn(move || {
                    // Cada hilo reutiliza su instancia: conectar, leer, desconectar.
                    loop {
                        let connected = connect(&inst);
                        if stop.load(Ordering::SeqCst) {
                            break;
                        }
                        let msg = if connected { read_all(&inst) } else { Vec::new() };
                        // SAFETY: `inst.0` es el handle válido de esta instancia, que es de este hilo.
                        unsafe {
                            DisconnectNamedPipe(inst.0);
                        }
                        if !msg.is_empty() {
                            on_message(msg);
                        }
                        if !connected {
                            std::thread::sleep(Duration::from_millis(50));
                        }
                    }
                })?);
            }
            Ok(Self {
                name: name.to_string(),
                stop,
                threads,
            })
        }

        pub fn name(&self) -> &str {
            &self.name
        }
    }

    impl Drop for PipeServer {
        fn drop(&mut self) {
            self.stop.store(true, Ordering::SeqCst);
            // Una conexión vacía por hilo desbloquea su ConnectNamedPipe.
            for _ in 0..self.threads.len() {
                let _ = send(&self.name, b"");
            }
            for t in self.threads.drain(..) {
                let _ = t.join();
            }
        }
    }

    /// Manda un mensaje y cierra. Si Kuntur no escucha vuelve enseguida con error; si todas las
    /// instancias están ocupadas reintenta durante ~1 s como mucho.
    pub fn send(name: &str, bytes: &[u8]) -> io::Result<()> {
        const ATTEMPTS: usize = 20;
        let wname = wide(name);
        for attempt in 0..ATTEMPTS {
            match std::fs::OpenOptions::new().write(true).open(name) {
                Ok(mut f) => {
                    f.write_all(bytes)?;
                    return f.flush();
                }
                Err(e) if e.raw_os_error() == Some(ERROR_PIPE_BUSY.cast_signed()) && attempt + 1 < ATTEMPTS => {
                    // SAFETY: `wname` es UTF-16 terminado en 0 y vive durante la llamada.
                    unsafe {
                        WaitNamedPipeW(wname.as_ptr(), 50);
                    }
                }
                Err(e) => return Err(e),
            }
        }
        Err(io::Error::from(io::ErrorKind::TimedOut))
    }
}

#[cfg(windows)]
pub use imp::{PipeServer, send};

/// PIDs de las instancias de Kuntur abiertas (sus pipes `kuntur-<pid>`), de menor a mayor.
#[cfg(windows)]
pub fn instances() -> Vec<u32> {
    let Ok(entries) = std::fs::read_dir(r"\\.\pipe\") else {
        return Vec::new();
    };
    let mut pids: Vec<u32> = entries
        .filter_map(Result::ok)
        .filter_map(|e| crate::cli::parse_instance(&e.file_name().to_string_lossy()))
        .collect();
    pids.sort_unstable();
    pids.dedup();
    pids
}

#[cfg(not(windows))]
pub fn instances() -> Vec<u32> {
    Vec::new()
}

#[cfg(not(windows))]
pub fn send(_name: &str, _bytes: &[u8]) -> std::io::Result<()> {
    Err(std::io::Error::from(std::io::ErrorKind::Unsupported))
}

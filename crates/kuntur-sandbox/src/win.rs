//! La parte de Windows del modo aislado: token de integridad baja, etiquetas de integridad en las
//! carpetas permitidas y el Job Object del árbol de procesos del agente.
//!
//! Por qué integridad baja y no `AppContainer`: ver `docs/sandbox.md` (en resumen, dentro de un
//! `AppContainer` el agente no puede leer su propio ejecutable, `node`, `git` ni el perfil del usuario
//! sin abrir ACL por todo el disco, y ConPTY/la red necesitan capacidades extra).

use std::ffi::{OsStr, c_void};
use std::io;
use std::os::windows::ffi::OsStrExt;
use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
use std::path::Path;
use std::ptr::{null, null_mut};

use windows_sys::Win32::Foundation::{ERROR_SUCCESS, FALSE, HANDLE, LocalFree, TRUE, WAIT_FAILED};
use windows_sys::Win32::Security::Authorization::{
    ConvertSecurityDescriptorToStringSecurityDescriptorW, ConvertStringSecurityDescriptorToSecurityDescriptorW,
    ConvertStringSidToSidW, GetNamedSecurityInfoW, SDDL_REVISION_1, SE_FILE_OBJECT, SetNamedSecurityInfoW,
};
use windows_sys::Win32::Security::{
    ACL, CreateRestrictedToken, DISABLE_MAX_PRIVILEGE, GetLengthSid, GetSecurityDescriptorSacl,
    LABEL_SECURITY_INFORMATION, PSECURITY_DESCRIPTOR, PSID, SID_AND_ATTRIBUTES, SetTokenInformation,
    TOKEN_ADJUST_DEFAULT, TOKEN_ASSIGN_PRIMARY, TOKEN_DUPLICATE, TOKEN_MANDATORY_LABEL, TOKEN_QUERY,
    TokenIntegrityLevel,
};
use windows_sys::Win32::System::Console::SetConsoleCtrlHandler;
use windows_sys::Win32::System::JobObjects::{
    AssignProcessToJobObject, CreateJobObjectW, JOB_OBJECT_CPU_RATE_CONTROL_ENABLE,
    JOB_OBJECT_CPU_RATE_CONTROL_HARD_CAP, JOB_OBJECT_LIMIT_JOB_MEMORY, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
    JOBOBJECT_CPU_RATE_CONTROL_INFORMATION, JOBOBJECT_CPU_RATE_CONTROL_INFORMATION_0,
    JOBOBJECT_EXTENDED_LIMIT_INFORMATION, JobObjectCpuRateControlInformation, JobObjectExtendedLimitInformation,
    SetInformationJobObject,
};
use windows_sys::Win32::System::Threading::{
    CREATE_SUSPENDED, CREATE_UNICODE_ENVIRONMENT, CreateProcessAsUserW, GetCurrentProcess, GetExitCodeProcess,
    INFINITE, OpenProcessToken, PROCESS_INFORMATION, ResumeThread, STARTUPINFOW, TerminateProcess, WaitForSingleObject,
};

use crate::cmdline::{Limits, join_command_line};
use crate::label::{LOW_INTEGRITY_SID, Label, SDDL_LOW_DIR, SDDL_LOW_FILE, SDDL_NONE, parse_label};

/// `SE_GROUP_INTEGRITY` (winnt.h): el SID de `TOKEN_MANDATORY_LABEL` es un nivel de integridad.
const SE_GROUP_INTEGRITY: u32 = 0x20;

fn wide(s: &OsStr) -> Vec<u16> {
    s.encode_wide().chain(Some(0)).collect()
}

/// `Err(último error)` si una función de Win32 devolvió `FALSE`.
fn check(ok: i32) -> io::Result<()> {
    if ok == 0 {
        Err(io::Error::last_os_error())
    } else {
        Ok(())
    }
}

/// Memoria que devuelve Windows y se libera con `LocalFree`.
struct LocalMem(*mut c_void);

impl Drop for LocalMem {
    fn drop(&mut self) {
        if !self.0.is_null() {
            // SAFETY: el puntero lo reservó Windows con `LocalAlloc` (lo documentan las funciones que
            // lo devuelven) y solo se libera aquí, una vez.
            unsafe {
                LocalFree(self.0);
            }
        }
    }
}

/// Toma posesión de un handle devuelto por Windows (`None` si es nulo).
fn owned(handle: HANDLE) -> io::Result<OwnedHandle> {
    if handle.is_null() {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: `handle` es un handle válido y abierto que acaba de devolver Windows y nadie más lo
    // cierra: a partir de aquí lo cierra el `OwnedHandle`.
    Ok(unsafe { OwnedHandle::from_raw_handle(handle) })
}

// ── Token ───────────────────────────────────────────────────────────────────

/// Token primario del proceso actual sin privilegios (salvo los mínimos) y con integridad baja.
pub fn low_integrity_token() -> io::Result<OwnedHandle> {
    let mut token: HANDLE = null_mut();
    let access = TOKEN_DUPLICATE | TOKEN_QUERY | TOKEN_ADJUST_DEFAULT | TOKEN_ASSIGN_PRIMARY;
    // SAFETY: `GetCurrentProcess` no tiene precondiciones y devuelve un pseudo-handle siempre válido.
    let process = unsafe { GetCurrentProcess() };
    // SAFETY: `process` es el pseudo-handle del proceso actual y `token` apunta a una variable local.
    check(unsafe { OpenProcessToken(process, access, &raw mut token) })?;
    let token = owned(token)?;

    let mut restricted: HANDLE = null_mut();
    // SAFETY: `token` es un token abierto con TOKEN_DUPLICATE; las listas van vacías (conteo 0 y
    // punteros nulos, como permite la documentación) y `restricted` apunta a una variable local.
    check(unsafe {
        CreateRestrictedToken(
            token.as_raw_handle(),
            DISABLE_MAX_PRIVILEGE,
            0,
            null(),
            0,
            null(),
            0,
            null(),
            &raw mut restricted,
        )
    })?;
    let restricted = owned(restricted)?;

    let sid_text = wide(OsStr::new(LOW_INTEGRITY_SID));
    let mut sid: PSID = null_mut();
    // SAFETY: `sid_text` termina en 0; `sid` recibe memoria de `LocalAlloc` que libera `LocalMem`.
    check(unsafe { ConvertStringSidToSidW(sid_text.as_ptr(), &raw mut sid) })?;
    let _sid_mem = LocalMem(sid);
    let label = TOKEN_MANDATORY_LABEL {
        Label: SID_AND_ATTRIBUTES {
            Sid: sid,
            Attributes: SE_GROUP_INTEGRITY,
        },
    };
    // SAFETY: `sid` es un SID válido (lo acaba de crear Windows).
    let sid_len = unsafe { GetLengthSid(sid) };
    let size = u32::try_from(size_of::<TOKEN_MANDATORY_LABEL>()).unwrap_or(u32::MAX) + sid_len;
    // SAFETY: `restricted` se abrió con TOKEN_ADJUST_DEFAULT (lo hereda de `token`); `label` vive
    // hasta el final de la llamada y su SID también (`_sid_mem`).
    check(unsafe {
        SetTokenInformation(
            restricted.as_raw_handle(),
            TokenIntegrityLevel,
            (&raw const label).cast::<c_void>(),
            size,
        )
    })?;
    Ok(restricted)
}

// ── Etiquetas de las carpetas ───────────────────────────────────────────────

/// Etiqueta de integridad propia de un archivo o carpeta.
pub fn read_label(path: &Path) -> io::Result<Label> {
    let name = wide(path.as_os_str());
    let mut sacl: *mut ACL = null_mut();
    let mut sd: PSECURITY_DESCRIPTOR = null_mut();
    // SAFETY: `name` termina en 0; los punteros de salida apuntan a variables locales; `sd` se libera
    // con `LocalFree` (lo indica la documentación de `GetNamedSecurityInfoW`).
    let err = unsafe {
        GetNamedSecurityInfoW(
            name.as_ptr(),
            SE_FILE_OBJECT,
            LABEL_SECURITY_INFORMATION,
            null_mut(),
            null_mut(),
            null_mut(),
            &raw mut sacl,
            &raw mut sd,
        )
    };
    if err != ERROR_SUCCESS {
        return Err(io::Error::from_raw_os_error(i32::try_from(err).unwrap_or(i32::MAX)));
    }
    let _sd_mem = LocalMem(sd);
    let mut text: *mut u16 = null_mut();
    // SAFETY: `sd` es el descriptor que acaba de devolver Windows; `text` recibe una cadena de
    // `LocalAlloc` que libera `LocalMem`.
    check(unsafe {
        ConvertSecurityDescriptorToStringSecurityDescriptorW(
            sd,
            SDDL_REVISION_1,
            LABEL_SECURITY_INFORMATION,
            &raw mut text,
            null_mut(),
        )
    })?;
    let _text_mem = LocalMem(text.cast());
    let mut len = 0usize;
    // SAFETY: `text` es una cadena UTF-16 terminada en 0 que devolvió Windows: se lee hasta el 0, sin
    // pasarlo.
    while unsafe { *text.wrapping_add(len) } != 0 {
        len += 1;
    }
    // SAFETY: los `len` elementos anteriores al 0 son parte de la cadena.
    let sddl = String::from_utf16_lossy(unsafe { std::slice::from_raw_parts(text, len) });
    Ok(parse_label(&sddl))
}

/// Pone una SACL de etiqueta (en SDDL) y la propaga a lo de adentro (Windows recorre el árbol: en
/// carpetas grandes tarda).
fn set_label_sddl(path: &Path, sddl: &str) -> io::Result<()> {
    let text = wide(OsStr::new(sddl));
    let mut sd: PSECURITY_DESCRIPTOR = null_mut();
    // SAFETY: `text` termina en 0; `sd` recibe memoria de `LocalAlloc` que libera `LocalMem`.
    check(unsafe {
        ConvertStringSecurityDescriptorToSecurityDescriptorW(text.as_ptr(), SDDL_REVISION_1, &raw mut sd, null_mut())
    })?;
    let _sd_mem = LocalMem(sd);
    let (mut present, mut defaulted) = (FALSE, FALSE);
    let mut sacl: *mut ACL = null_mut();
    // SAFETY: `sd` es un descriptor válido; los punteros de salida apuntan a variables locales.
    check(unsafe { GetSecurityDescriptorSacl(sd, &raw mut present, &raw mut sacl, &raw mut defaulted) })?;
    let name = wide(path.as_os_str());
    // SAFETY: `name` termina en 0 y `sacl` apunta dentro de `sd`, que vive hasta el final.
    let err = unsafe {
        SetNamedSecurityInfoW(
            name.as_ptr(),
            SE_FILE_OBJECT,
            LABEL_SECURITY_INFORMATION,
            null_mut(),
            null_mut(),
            null(),
            sacl,
        )
    };
    if err == ERROR_SUCCESS {
        Ok(())
    } else {
        Err(io::Error::from_raw_os_error(i32::try_from(err).unwrap_or(i32::MAX)))
    }
}

/// Marca una carpeta (y lo que tiene adentro, y lo que se cree después) como de integridad baja.
/// Devuelve `false` si ya estaba marcada (no se hace nada).
pub fn mark_dir(path: &Path) -> io::Result<bool> {
    if read_label(path)? == (Label::Low { inherits: true }) {
        return Ok(false);
    }
    set_label_sddl(path, SDDL_LOW_DIR)?;
    Ok(true)
}

/// Marca un archivo suelto como de integridad baja.
pub fn mark_file(path: &Path) -> io::Result<bool> {
    if read_label(path)? == (Label::Low { inherits: false }) {
        return Ok(false);
    }
    set_label_sddl(path, SDDL_LOW_FILE)?;
    Ok(true)
}

/// Quita la etiqueta propia (y las heredadas de lo de adentro): vuelve a la integridad media de
/// siempre.
pub fn unmark(path: &Path) -> io::Result<()> {
    set_label_sddl(path, SDDL_NONE)
}

// ── Proceso aislado ─────────────────────────────────────────────────────────

/// Job Object que mata todo el árbol al cerrarse, con los límites pedidos.
pub fn job_with_limits(limits: Limits) -> io::Result<OwnedHandle> {
    // SAFETY: sin atributos ni nombre (punteros nulos, permitidos).
    let job = owned(unsafe { CreateJobObjectW(null(), null()) })?;
    // SAFETY: la estructura es POD; todo en cero es un valor válido ("sin límites").
    let mut info: JOBOBJECT_EXTENDED_LIMIT_INFORMATION = unsafe { std::mem::zeroed() };
    info.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
    if let Some(mb) = limits.memory_mb {
        info.BasicLimitInformation.LimitFlags |= JOB_OBJECT_LIMIT_JOB_MEMORY;
        info.JobMemoryLimit = usize::try_from(mb).unwrap_or(usize::MAX).saturating_mul(1024 * 1024);
    }
    let size = u32::try_from(size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>()).unwrap_or(u32::MAX);
    // SAFETY: `job` es un Job Object abierto con todos los permisos; `info` vive durante la llamada y
    // `size` es su tamaño.
    check(unsafe {
        SetInformationJobObject(
            job.as_raw_handle(),
            JobObjectExtendedLimitInformation,
            (&raw const info).cast::<c_void>(),
            size,
        )
    })?;
    if let Some(pct) = limits.cpu_percent {
        let cpu = JOBOBJECT_CPU_RATE_CONTROL_INFORMATION {
            ControlFlags: JOB_OBJECT_CPU_RATE_CONTROL_ENABLE | JOB_OBJECT_CPU_RATE_CONTROL_HARD_CAP,
            // En centésimas de porcentaje: 50 % = 5000.
            Anonymous: JOBOBJECT_CPU_RATE_CONTROL_INFORMATION_0 {
                CpuRate: u32::from(pct.clamp(1, 100)) * 100,
            },
        };
        let size = u32::try_from(size_of::<JOBOBJECT_CPU_RATE_CONTROL_INFORMATION>()).unwrap_or(u32::MAX);
        // SAFETY: igual que arriba, con la estructura de la CPU.
        check(unsafe {
            SetInformationJobObject(
                job.as_raw_handle(),
                JobObjectCpuRateControlInformation,
                (&raw const cpu).cast::<c_void>(),
                size,
            )
        })?;
    }
    Ok(job)
}

/// Bloque de entorno UTF-16 (`CLAVE=valor\0…\0`): el del proceso actual con `extra` encima
/// (comparando las claves sin mayúsculas, como Windows).
fn environment_block(extra: &[(String, String)]) -> Vec<u16> {
    let mut vars: Vec<(String, String)> = std::env::vars_os()
        .map(|(k, v)| (k.to_string_lossy().into_owned(), v.to_string_lossy().into_owned()))
        .filter(|(k, _)| !extra.iter().any(|(e, _)| e.eq_ignore_ascii_case(k)))
        .collect();
    vars.extend(extra.iter().cloned());
    vars.sort_by_key(|(k, _)| k.to_uppercase());
    let mut block: Vec<u16> = Vec::new();
    for (k, v) in vars {
        block.extend(OsStr::new(&format!("{k}={v}")).encode_wide());
        block.push(0);
    }
    block.push(0);
    block
}

/// El manejador de Ctrl+C del envoltorio: lo ignora (el programa aislado, que comparte la consola,
/// lo recibe igual y decide). A diferencia de `SetConsoleCtrlHandler(NULL, TRUE)`, esto no se hereda.
unsafe extern "system" fn ignore_ctrl(_kind: u32) -> i32 {
    TRUE
}

/// Abre `program` con integridad baja, en la misma consola, dentro de un Job Object con `limits`
/// y con `env` agregado al entorno; espera a que termine y devuelve su código de salida. Si este
/// proceso muere, el Job Object se cierra y se lleva todo el árbol del agente.
pub fn run_isolated(program: &[String], env: &[(String, String)], limits: Limits) -> io::Result<u32> {
    let token = low_integrity_token()?;
    let job = job_with_limits(limits)?;
    let mut cmdline = wide(OsStr::new(&join_command_line(program)));
    let envblock = environment_block(env);
    // SAFETY: STARTUPINFOW es POD; en cero + `cb` es la forma documentada de "lo de siempre".
    let mut si: STARTUPINFOW = unsafe { std::mem::zeroed() };
    si.cb = u32::try_from(size_of::<STARTUPINFOW>()).unwrap_or(u32::MAX);
    // SAFETY: PROCESS_INFORMATION es POD; Windows la llena.
    let mut pi: PROCESS_INFORMATION = unsafe { std::mem::zeroed() };
    // SAFETY: `ignore_ctrl` es una función `extern "system"` válida durante todo el programa.
    unsafe {
        SetConsoleCtrlHandler(Some(ignore_ctrl), TRUE);
    }
    // SAFETY: `token` es un token primario con TOKEN_ASSIGN_PRIMARY/DUPLICATE/QUERY derivado del de
    // este proceso (no hace falta ningún privilegio); `cmdline` es mutable y termina en 0;
    // `envblock` es un bloque UTF-16 doblemente terminado en 0 (CREATE_UNICODE_ENVIRONMENT); `si` y
    // `pi` viven durante la llamada. Sin herencia de handles: la consola se comparte igual.
    check(unsafe {
        CreateProcessAsUserW(
            token.as_raw_handle(),
            null(),
            cmdline.as_mut_ptr(),
            null(),
            null(),
            FALSE,
            CREATE_SUSPENDED | CREATE_UNICODE_ENVIRONMENT,
            envblock.as_ptr().cast::<c_void>(),
            null(),
            &raw const si,
            &raw mut pi,
        )
    })?;
    let process = owned(pi.hProcess)?;
    let thread = owned(pi.hThread)?;
    // SAFETY: `job` y `process` son handles válidos y abiertos.
    if let Err(e) = check(unsafe { AssignProcessToJobObject(job.as_raw_handle(), process.as_raw_handle()) }) {
        // Sin Job Object no hay garantía de matar el árbol: no se arranca.
        // SAFETY: `process` es válido; el proceso está suspendido y es nuestro.
        unsafe {
            TerminateProcess(process.as_raw_handle(), 1);
        }
        return Err(e);
    }
    // SAFETY: `thread` es el hilo principal (suspendido) del proceso recién creado.
    if unsafe { ResumeThread(thread.as_raw_handle()) } == u32::MAX {
        return Err(io::Error::last_os_error());
    }
    drop(thread);
    // SAFETY: `process` es un handle válido con SYNCHRONIZE.
    if unsafe { WaitForSingleObject(process.as_raw_handle(), INFINITE) } == WAIT_FAILED {
        return Err(io::Error::last_os_error());
    }
    let mut code = 0u32;
    // SAFETY: `process` es válido y `code` es una variable local.
    check(unsafe { GetExitCodeProcess(process.as_raw_handle(), &raw mut code) })?;
    drop(job);
    Ok(code)
}

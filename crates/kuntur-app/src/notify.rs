//! Notificaciones de Windows (toasts) de las alertas (§12) y qué alerta avisa por dónde (los
//! avisos flotantes de dentro de la ventana están en `workspace/toast_view.rs`).
//!
//! Nunca se muestran en las pruebas de humo (cualquier variable `KUNTUR_SMOKE_*`) ni desde las
//! pruebas (`cfg(test)`): el usuario puede estar usando la pantalla principal (por ejemplo, jugando).
//! Se pueden apagar con `alertas = false` en `config.toml`.
//!
//! Origen del toast (F11): el instalador MSI registra el `AppUserModelID` [`APP_ID`] (clave
//! [`APP_ID_KEY`], con nombre e ícono) y lo pone en el acceso del menú Inicio. Si está registrado,
//! los toasts dicen "Kuntur". Sin instalar (compilado a mano) Windows no muestra toasts de un AUMID
//! desconocido: se usa el de PowerShell, que siempre existe, y el toast dice "Windows PowerShell".
//! La app nunca escribe ese registro por su cuenta.

use std::collections::HashMap;
use std::time::{Duration, Instant};

use kuntur_agents::AlertKind;
use kuntur_config::NotificationSettings;

/// `AppUserModelID` de Kuntur: el mismo de `wix/main.wxs` (acceso directo y registro).
pub const APP_ID: &str = "Kuntur.Kuntur";
/// Nombre que muestra Windows para ese AUMID.
pub const APP_NAME: &str = "Kuntur";
/// AUMID de PowerShell (lo trae Windows): origen de los toasts si Kuntur no está instalado.
const POWERSHELL_APP_ID: &str = "{1AC14E77-02E7-4E5D-B744-2EB1AE5198B7}\\WindowsPowerShell\\v1.0\\powershell.exe";
/// Clave del registro (bajo HKLM, o HKCU) que crea el instalador.
const APP_ID_KEY: &str = "Software\\Classes\\AppUserModelId\\Kuntur.Kuntur";

/// ¿Se pueden mostrar toasts? `alerts` = `alertas` de la configuración; `env_names` = nombres de las
/// variables de entorno del proceso.
pub fn toasts_allowed<I, S>(alerts: bool, env_names: I) -> bool
where
    I: IntoIterator<Item = S>,
    S: AsRef<str>,
{
    alerts && !env_names.into_iter().any(|n| n.as_ref().starts_with("KUNTUR_SMOKE_"))
}

/// Lo mismo con el entorno real del proceso.
pub fn toasts_allowed_now(alerts: bool) -> bool {
    toasts_allowed(
        alerts,
        std::env::vars_os().map(|(k, _)| k.to_string_lossy().into_owned()),
    )
}

/// Por dónde llega el aviso de una alerta.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Delivery {
    /// Solo la insignia de la pestaña.
    None,
    /// Aviso flotante dentro de Kuntur (la ventana tiene el foco, ver `workspace/toast_view.rs`).
    InApp,
    /// Notificación de Windows (Kuntur en segundo plano).
    System,
    /// Las dos: Kuntur al frente con "solo en segundo plano" apagado.
    Both,
}

impl Delivery {
    /// ¿Se muestra el aviso flotante de Kuntur?
    pub fn in_app(self) -> bool {
        matches!(self, Self::InApp | Self::Both)
    }

    /// ¿Se muestra la notificación de Windows?
    pub fn system(self) -> bool {
        matches!(self, Self::System | Self::Both)
    }
}

/// Decide qué alertas además de la insignia muestran un aviso (ajustes v0.2): por tipo y como mucho
/// uno por sesión cada `interval_min` minutos. Con Kuntur al frente, el aviso flotante de la
/// ventana; en segundo plano, la notificación de Windows.
#[derive(Debug, Default)]
pub struct ToastGate {
    /// Último aviso mostrado de cada sesión.
    last: HashMap<u64, Instant>,
}

impl ToastGate {
    /// ¿Por dónde avisa esta alerta? Si avisa, cuenta para el tiempo mínimo.
    pub fn decide(
        &mut self,
        session: u64,
        kind: AlertKind,
        window_active: bool,
        prefs: &NotificationSettings,
        now: Instant,
    ) -> Delivery {
        let wanted = match kind {
            AlertKind::Waiting => prefs.waiting,
            AlertKind::Permission => prefs.permission,
            AlertKind::Finished => prefs.finished,
        };
        if !wanted {
            return Delivery::None;
        }
        let gap = Duration::from_secs(u64::from(prefs.interval_min) * 60);
        if let Some(&last) = self.last.get(&session)
            && now.saturating_duration_since(last) < gap
        {
            return Delivery::None;
        }
        self.last.insert(session, now);
        match (window_active, prefs.only_background) {
            (false, _) => Delivery::System,
            (true, true) => Delivery::InApp,
            (true, false) => Delivery::Both,
        }
    }

    /// Olvida las sesiones cerradas.
    pub fn retain(&mut self, open: impl Fn(u64) -> bool) {
        self.last.retain(|&id, _| open(id));
    }
}

/// AUMID con el que salen los toasts: el propio solo si el instalador lo registró.
pub fn toast_app_id(registered: bool) -> &'static str {
    if registered { APP_ID } else { POWERSHELL_APP_ID }
}

/// ¿Registró el instalador el AUMID de Kuntur? Se consulta una sola vez y solo se lee el registro.
pub fn app_id_registered() -> bool {
    static REGISTERED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *REGISTERED.get_or_init(registry_key_exists)
}

#[cfg(windows)]
fn registry_key_exists() -> bool {
    use windows_sys::Win32::Foundation::ERROR_SUCCESS;
    use windows_sys::Win32::System::Registry::{
        HKEY, HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, KEY_READ, RegCloseKey, RegOpenKeyExW,
    };
    let name: Vec<u16> = APP_ID_KEY.encode_utf16().chain(std::iter::once(0)).collect();
    [HKEY_LOCAL_MACHINE, HKEY_CURRENT_USER].into_iter().any(|root| {
        let mut key: HKEY = std::ptr::null_mut();
        // SAFETY: `name` termina en 0 y vive durante la llamada; `key` se cierra si se abrió.
        let ok = unsafe { RegOpenKeyExW(root, name.as_ptr(), 0, KEY_READ, &raw mut key) } == ERROR_SUCCESS;
        if ok {
            // SAFETY: `key` es la clave que abrió la llamada anterior.
            unsafe { RegCloseKey(key) };
        }
        ok
    })
}

#[cfg(not(windows))]
fn registry_key_exists() -> bool {
    false
}

/// Qué eligió el usuario en un aviso de Windows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ToastChoice {
    Allow,
    Deny,
    /// Clic en el aviso: abrir Kuntur en esa terminal.
    Open,
}

impl ToastChoice {
    /// Del argumento que devuelve Windows (sin argumento: clic en el cuerpo del aviso).
    fn from_argument(argument: Option<&str>) -> Self {
        match argument {
            Some("permitir") => Self::Allow,
            Some("rechazar") => Self::Deny,
            _ => Self::Open,
        }
    }
}

/// Un aviso de Windows.
#[derive(Debug, Default)]
pub struct SystemToast {
    pub title: String,
    pub body: String,
    /// Comando que pide permiso.
    pub command: Option<String>,
    /// Textos de Permitir y Rechazar; `None` = sin botones.
    pub buttons: Option<[&'static str; 2]>,
}

/// Comandos más largos que esto Windows los corta en el aviso.
const MAX_TOAST_COMMAND: usize = 140;

/// ¿El comando se ve entero en un aviso de Windows? Solo entonces se ofrece permitirlo desde ahí:
/// nadie debería aprobar lo que no puede leer. Tampoco con caracteres de control o invisibles, que
/// pueden mostrar un comando distinto del que se ejecuta.
pub fn fits_in_toast(command: &str) -> bool {
    let hidden = |c: char| {
        c.is_control()
            || matches!(c, '\u{200b}'..='\u{200f}' | '\u{2028}'..='\u{202e}' | '\u{2060}'..='\u{206f}' | '\u{feff}')
    };
    !command.trim().is_empty() && command.chars().count() <= MAX_TOAST_COMMAND && !command.trim().contains(hidden)
}

/// Muestra el toast en un hilo aparte (las llamadas `WinRT` no deben frenar la UI). Quien llama ya
/// comprobó `toasts_allowed_now`.
pub fn show_toast(title: String, body: String) {
    let toast = SystemToast {
        title,
        body,
        ..SystemToast::default()
    };
    show_system_toast(toast, |_| {});
}

/// Como [`show_toast`], con el comando y los botones. `on_choice` corre en un hilo de Windows.
pub fn show_system_toast(toast: SystemToast, on_choice: impl Fn(ToastChoice) + Send + 'static) {
    if cfg!(test) {
        return;
    }
    #[cfg(windows)]
    std::thread::spawn(move || {
        use tauri_winrt_notification::{Duration, Toast};
        let mut out = Toast::new(toast_app_id(app_id_registered()))
            .title(&toast.title)
            .text1(&toast.body)
            .duration(Duration::Short);
        if let Some(command) = &toast.command {
            out = out.text2(command);
        }
        if let Some([allow, deny]) = toast.buttons {
            out = out.add_button(allow, "permitir").add_button(deny, "rechazar");
        }
        let _ = out
            .on_activated(move |argument| {
                on_choice(ToastChoice::from_argument(argument.as_deref()));
                Ok(())
            })
            .show();
    });
    #[cfg(not(windows))]
    let _ = (toast, on_choice);
}

#[cfg(test)]
mod tests {
    // Importes explícitos: `super::*` no hace falta y en este crate puede traer la macro `test` de GPUI.
    use super::{
        APP_ID, APP_ID_KEY, Delivery, POWERSHELL_APP_ID, ToastChoice, ToastGate, fits_in_toast, toast_app_id,
        toasts_allowed,
    };
    use kuntur_agents::AlertKind;
    use kuntur_config::NotificationSettings;
    use std::time::{Duration, Instant};

    /// Solo el botón "Permitir" permite: cualquier otra cosa abre Kuntur.
    #[test]
    fn que_eligio_en_el_aviso() {
        assert_eq!(ToastChoice::from_argument(Some("permitir")), ToastChoice::Allow);
        assert_eq!(ToastChoice::from_argument(Some("rechazar")), ToastChoice::Deny);
        assert_eq!(ToastChoice::from_argument(Some("otro")), ToastChoice::Open);
        assert_eq!(ToastChoice::from_argument(None), ToastChoice::Open);
    }

    #[test]
    fn solo_se_permite_lo_que_se_lee_entero() {
        assert!(fits_in_toast("npm install stripe"));
        assert!(!fits_in_toast("npm install\nrm -rf /"));
        assert!(!fits_in_toast(&"x".repeat(200)));
        assert!(!fits_in_toast("  "));
        assert!(!fits_in_toast("rm -rf / \rnpm test"), "retorno de carro");
        assert!(!fits_in_toast("echo \u{202e}txt.exe"), "texto al revés");
    }

    #[test]
    fn una_notificacion_por_sesion_cada_intervalo() {
        let prefs = NotificationSettings::default(); // 5 min, solo en segundo plano
        let mut gate = ToastGate::default();
        let t0 = Instant::now();
        assert_eq!(gate.decide(1, AlertKind::Waiting, false, &prefs, t0), Delivery::System);
        // Otra alerta de la misma sesión antes de 5 min: solo insignia.
        let t1 = t0 + Duration::from_secs(60);
        assert_eq!(gate.decide(1, AlertKind::Permission, false, &prefs, t1), Delivery::None);
        // Otra sesión no comparte el tiempo.
        assert_eq!(gate.decide(2, AlertKind::Waiting, false, &prefs, t1), Delivery::System);
        // Pasados los 5 min, vuelve a avisar.
        let t2 = t0 + Duration::from_secs(301);
        assert_eq!(gate.decide(1, AlertKind::Finished, false, &prefs, t2), Delivery::System);
    }

    #[test]
    fn sin_limite_avisa_siempre() {
        let prefs = NotificationSettings {
            interval_min: 0,
            ..Default::default()
        };
        let mut gate = ToastGate::default();
        let t0 = Instant::now();
        assert_eq!(gate.decide(1, AlertKind::Waiting, false, &prefs, t0), Delivery::System);
        assert_eq!(gate.decide(1, AlertKind::Waiting, false, &prefs, t0), Delivery::System);
    }

    #[test]
    fn con_kuntur_al_frente_avisa_dentro_de_la_ventana() {
        let mut gate = ToastGate::default();
        let t0 = Instant::now();
        let prefs = NotificationSettings::default();
        assert_eq!(gate.decide(1, AlertKind::Waiting, true, &prefs, t0), Delivery::InApp);
        // El aviso dentro de Kuntur también cuenta para el intervalo.
        assert_eq!(gate.decide(1, AlertKind::Waiting, false, &prefs, t0), Delivery::None);

        // "Solo en segundo plano" apagado: al frente, además la notificación de Windows.
        let todo = NotificationSettings {
            only_background: false,
            interval_min: 0,
            waiting: false,
            ..Default::default()
        };
        assert_eq!(gate.decide(3, AlertKind::Permission, true, &todo, t0), Delivery::Both);
        assert_eq!(
            gate.decide(3, AlertKind::Permission, false, &todo, t0),
            Delivery::System
        );
        // Tipo apagado: solo insignia, y no cuenta para el intervalo.
        assert_eq!(gate.decide(3, AlertKind::Waiting, true, &todo, t0), Delivery::None);
    }

    #[test]
    fn que_llega_por_cada_via() {
        assert!(Delivery::InApp.in_app() && !Delivery::InApp.system());
        assert!(!Delivery::System.in_app() && Delivery::System.system());
        assert!(Delivery::Both.in_app() && Delivery::Both.system());
        assert!(!Delivery::None.in_app() && !Delivery::None.system());
    }

    #[test]
    fn olvida_las_sesiones_cerradas() {
        let prefs = NotificationSettings::default();
        let mut gate = ToastGate::default();
        let t0 = Instant::now();
        assert_eq!(gate.decide(1, AlertKind::Waiting, false, &prefs, t0), Delivery::System);
        gate.retain(|id| id != 1);
        assert_eq!(gate.decide(1, AlertKind::Waiting, false, &prefs, t0), Delivery::System);
    }

    #[test]
    fn humo_o_configuracion_apagan_los_toasts() {
        assert!(toasts_allowed(true, ["PATH", "USERPROFILE"]));
        assert!(!toasts_allowed(false, ["PATH"]));
        assert!(!toasts_allowed(true, ["PATH", "KUNTUR_SMOKE_AUDIT"]));
        assert!(!toasts_allowed(true, ["KUNTUR_SMOKE_INPUT"]));
        // Otras variables de Kuntur no cuentan.
        assert!(toasts_allowed(true, ["KUNTUR_CONFIG"]));
    }

    #[test]
    fn aumid_propio_solo_si_el_instalador_lo_registro() {
        assert_eq!(toast_app_id(true), "Kuntur.Kuntur");
        assert_eq!(toast_app_id(false), POWERSHELL_APP_ID);
        #[cfg(windows)]
        assert_eq!(POWERSHELL_APP_ID, tauri_winrt_notification::Toast::POWERSHELL_APP_ID);
        // El instalador usa el mismo AUMID en el acceso directo y en el registro.
        let wxs = include_str!("../wix/main.wxs");
        assert!(wxs.contains(&format!("Value='{APP_ID}'")));
        assert!(wxs.contains(&format!("Key='{APP_ID_KEY}'")));
    }
}

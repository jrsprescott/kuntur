//! Control desde el celular (Fase 3): un servidor HTTP mínimo, **solo en la red local** y apagado por
//! defecto, con una página liviana que muestra el estado de los agentes y permite responder
//! Permitir / Denegar (permisos y guardarraíl) y mandar un texto corto a una sesión que espera.
//!
//! Seguridad (detalle en `docs/control-movil.md`):
//! - Escucha solo en la IP privada de la red local (nunca en `0.0.0.0`).
//! - Emparejamiento con un token aleatorio de 128 bits **de un solo uso** (en el código QR); al
//!   usarlo, el celular recibe una cookie `HttpOnly` y `SameSite=Strict` de 256 bits, que se exige en
//!   cada petición. Como mucho [`auth::MAX_DEVICES`] celulares a la vez.
//! - Comprueba `Host` (contra *DNS rebinding*) y `Origin`, y exige `X-Kuntur: 1` en los POST.
//! - Límite de tamaño (cabeceras 8 KB, cuerpo 4 KB), de frecuencia por IP y de conexiones, y bloqueo
//!   de la IP tras varios intentos fallidos.
//! - Solo tres acciones, validadas contra el último estado publicado: nada de escritura arbitraria.
//!
//! El estado llega por *long-poll* (`GET /api/state?since=N` espera hasta 25 s un cambio): el
//! servidor nunca sondea; Kuntur publica un [`Snapshot`] nuevo cuando algo cambia.

pub mod auth;
pub mod http;
pub mod net;
pub mod qr;
mod server;
pub mod state;

pub use server::{RemoteServer, ServerOptions};
pub use state::{Action, AgentInfo, GuardInfo, Snapshot};

#[derive(Debug, thiserror::Error)]
pub enum RemoteError {
    #[error("no se encontró una IP de la red local (Wi-Fi o cable)")]
    NoLanIp,
    #[error("no se pudo abrir el puerto {port}: {source}")]
    Bind { port: u16, source: std::io::Error },
    #[error("no se pudo generar el código de emparejamiento: {0}")]
    Random(String),
}

//! Ida y vuelta del guardarraíl: el gancho abre su propio pipe de respuesta, le manda a Kuntur el
//! evento con el pedido ([`GuardAsk`](crate::event::GuardAsk)) y espera la decisión del usuario.
//!
//! **Nunca bloquea de más**: si Kuntur no está abierto el envío falla al instante y el gancho sigue
//! (decide el agente, con sus permisos de siempre); si Kuntur no responde en [`WAIT_SECS`], también.
//! Claude Code espera al gancho hasta el `timeout` de su configuración: el instalador le pone a
//! `PreToolUse` [`crate::install::GUARD_HOOK_TIMEOUT`] (más que esta espera).

use std::time::Duration;

use crate::event::{GuardReply, HookEvent};

/// Segundos que el gancho espera la respuesta del usuario antes de dejar decidir al agente.
pub const WAIT_SECS: u64 = 55;

/// Nombre del pipe de respuesta de un gancho (único por proceso y momento).
pub fn reply_pipe_name(pid: u32, nonce: u64) -> String {
    format!(r"\\.\pipe\kuntur-guard-{pid}-{nonce}")
}

/// Por qué no llegó la respuesta de una ida y vuelta.
#[derive(Debug, thiserror::Error)]
pub enum RoundtripError {
    #[error("Kuntur no está abierto")]
    Unreachable(#[source] std::io::Error),
    #[error("Kuntur no respondió a tiempo")]
    Timeout,
    #[error("no se pudo abrir el pipe de respuesta")]
    ReplyPipe(#[source] std::io::Error),
}

/// Abre el pipe de respuesta `reply`, manda `bytes` a Kuntur por `pipe` y espera lo que Kuntur
/// escriba en `reply` hasta `wait`. Si Kuntur no está, vuelve enseguida.
#[cfg(windows)]
pub fn roundtrip(pipe: &str, bytes: &[u8], reply: &str, wait: Duration) -> Result<Vec<u8>, RoundtripError> {
    let (tx, rx) = std::sync::mpsc::channel::<Vec<u8>>();
    let server = crate::pipe::PipeServer::start_with(reply, 1, move |m| {
        let _ = tx.send(m);
    })
    .map_err(RoundtripError::ReplyPipe)?;
    crate::pipe::send(pipe, bytes).map_err(RoundtripError::Unreachable)?;
    let answer = rx.recv_timeout(wait).map_err(|_| RoundtripError::Timeout);
    drop(server);
    answer
}

#[cfg(not(windows))]
pub fn roundtrip(_pipe: &str, _bytes: &[u8], _reply: &str, _wait: Duration) -> Result<Vec<u8>, RoundtripError> {
    Err(RoundtripError::Unreachable(std::io::Error::from(
        std::io::ErrorKind::Unsupported,
    )))
}

/// Manda `ev` (con `guard` ya puesto) a Kuntur por `pipe` y espera la respuesta en el pipe
/// `ev.guard.reply` hasta `wait`. `None` si Kuntur no está, no respondió a tiempo o respondió algo
/// inválido.
pub fn ask(pipe: &str, ev: &HookEvent, wait: Duration) -> Option<GuardReply> {
    let reply = ev.guard.as_ref()?.reply.clone();
    let answer = roundtrip(pipe, &ev.encode(), &reply, wait).ok()?;
    GuardReply::decode(&answer)
}

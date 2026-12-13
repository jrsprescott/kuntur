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

/// Manda `ev` (con `guard` ya puesto) a Kuntur por `pipe` y espera la respuesta en el pipe
/// `ev.guard.reply` hasta `wait`. `None` si Kuntur no está, no respondió a tiempo o respondió algo
/// inválido.
#[cfg(windows)]
pub fn ask(pipe: &str, ev: &HookEvent, wait: Duration) -> Option<GuardReply> {
    let reply = ev.guard.as_ref()?.reply.clone();
    let (tx, rx) = std::sync::mpsc::channel::<Vec<u8>>();
    let server = crate::pipe::PipeServer::start_with(&reply, 1, move |m| {
        let _ = tx.send(m);
    })
    .ok()?;
    // Kuntur cerrado: vuelve enseguida.
    crate::pipe::send(pipe, &ev.encode()).ok()?;
    let answer = rx.recv_timeout(wait).ok().and_then(|m| GuardReply::decode(&m));
    drop(server);
    answer
}

#[cfg(not(windows))]
pub fn ask(_pipe: &str, _ev: &HookEvent, _wait: Duration) -> Option<GuardReply> {
    None
}

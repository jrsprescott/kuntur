//! `kuntur-tmux.exe` (`tmux.exe` en el PATH de las terminales de Kuntur con la compatibilidad tmux
//! encendida). Lee la línea de comando como tmux, le pide a Kuntur lo que haga falta por el pipe que
//! va en `TMUX` y escribe la respuesta como tmux (`%N`, una línea por panel…).
//!
//! Sale con 0 si todo salió bien y con 1 (y el motivo en stderr, como tmux) si no: Claude Code
//! entonces vuelve a sus compañeros dentro de la misma terminal.

use std::io::Write;
use std::process::ExitCode;
use std::time::Duration;

use kuntur_tmux::plan::{self, Plan};
use kuntur_tmux::protocol::{self, ENV_TMUX, ENV_TMUX_PANE, Op, Request, Response};
use kuntur_tmux::{VERSION, parse};

/// Espera máxima de la respuesta de Kuntur (abrir una pestaña es inmediato).
const WAIT: Duration = Duration::from_secs(8);

fn fail(message: &str) -> ExitCode {
    let mut err = std::io::stderr().lock();
    let _ = writeln!(err, "{message}");
    ExitCode::from(1)
}

fn nonce() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| u64::try_from(d.as_nanos() % u128::from(u64::MAX)).unwrap_or(0))
}

/// Manda el pedido y espera la respuesta en un pipe propio.
#[cfg(windows)]
fn ask(pipe: &str, caller: Option<u32>, op: Op) -> Result<Response, String> {
    let reply = protocol::reply_pipe_name(std::process::id(), nonce());
    let (tx, rx) = std::sync::mpsc::channel::<Vec<u8>>();
    let server = kuntur_hook::PipeServer::start_with(&reply, 1, move |m| {
        let _ = tx.send(m);
    })
    .map_err(|e| format!("kuntur-tmux: no se pudo esperar la respuesta: {e}"))?;
    let req = Request { reply, caller, op };
    kuntur_hook::send(pipe, &req.encode()).map_err(|_| "no server running on Kuntur".to_string())?;
    let answer = rx
        .recv_timeout(WAIT)
        .map_err(|_| "kuntur-tmux: Kuntur no respondió".to_string())?;
    drop(server);
    Response::decode(&answer).ok_or_else(|| "kuntur-tmux: respuesta inválida".to_string())
}

#[cfg(not(windows))]
fn ask(_pipe: &str, _caller: Option<u32>, _op: Op) -> Result<Response, String> {
    Err("kuntur-tmux solo funciona en Windows".into())
}

fn run() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let inv = match parse(&args) {
        Ok(inv) => inv,
        Err(e) => return fail(&e.to_string()),
    };
    let mut out = std::io::stdout().lock();
    if inv.version {
        let _ = writeln!(out, "{VERSION}");
        return ExitCode::SUCCESS;
    }
    let tmux = std::env::var(ENV_TMUX).unwrap_or_default();
    let Some(pipe) = protocol::pipe_from_env(&tmux) else {
        return fail("no server running (kuntur-tmux solo funciona dentro de Kuntur)");
    };
    let caller = std::env::var(ENV_TMUX_PANE)
        .ok()
        .and_then(|p| protocol::parse_pane_id(&p));
    for cmd in &inv.commands {
        let Plan::Remote(op, output) = plan::plan(cmd) else {
            continue;
        };
        match ask(pipe, caller, op) {
            Ok(resp) => {
                if let Some(e) = resp.error.as_deref() {
                    return fail(e);
                }
                let _ = out.write_all(plan::render(&output, &resp).as_bytes());
            }
            Err(e) => return fail(&e),
        }
    }
    let _ = out.flush();
    ExitCode::SUCCESS
}

fn main() -> ExitCode {
    run()
}

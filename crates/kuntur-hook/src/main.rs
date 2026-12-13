//! `kuntur-hook.exe`: lo invocan los hooks de Claude Code (`kuntur-hook`) y su línea de estado
//! (`kuntur-hook statusline`). Lee el JSON de stdin, arma un evento compacto y lo manda al named pipe
//! de Kuntur (`KUNTUR_PIPE`) con la terminal de origen (`KUNTUR_SESSION`).
//!
//! Reglas: rápido, nunca bloquea al agente (si Kuntur no está, vuelve enseguida) y nunca falla de
//! forma visible: siempre sale con 0, sin escribir en stderr, y como gancho no escribe nada en stdout
//! (en `UserPromptSubmit` lo escrito se agregaría al contexto del agente). La única excepción es el
//! guardarraíl: en `PreToolUse` de un comando peligroso que el usuario rechazó en Kuntur, escribe la
//! decisión `deny` en JSON (ver `kuntur_hook::ask`).

use std::io::{Read, Write};
use std::time::Duration;

use kuntur_hook::event::{self, MAX_GUARD_COMMAND, clip};
use kuntur_hook::{ENV_PIPE, ENV_SESSION, EventKind, GuardAsk, GuardReply, HookEvent, ask, guard, send};
use serde_json::Value;

/// Entrada máxima que se lee (un `Write` grande trae el archivo entero en `tool_input`).
const MAX_INPUT: u64 = 8 * 1024 * 1024;

fn read_input() -> Option<Value> {
    let mut buf = Vec::new();
    std::io::stdin().lock().take(MAX_INPUT).read_to_end(&mut buf).ok()?;
    serde_json::from_slice(&buf).ok()
}

fn target() -> Option<(String, String)> {
    let pipe = std::env::var(ENV_PIPE).ok().filter(|p| !p.is_empty())?;
    let pane = std::env::var(ENV_SESSION).ok().filter(|p| !p.is_empty())?;
    Some((pipe, pane))
}

fn env(name: &str) -> Option<String> {
    std::env::var(name).ok().filter(|v| !v.is_empty())
}

/// Pedido del guardarraíl si `ev` es un comando de Bash o PowerShell peligroso.
fn guard_ask(input: &Value, ev: &HookEvent) -> Option<GuardAsk> {
    if ev.kind != EventKind::PreTool {
        return None;
    }
    let tool = ev.tool.as_deref().filter(|t| matches!(*t, "Bash" | "PowerShell"))?;
    let command = input.get("tool_input")?.get("command")?.as_str()?;
    let cwd = input.get("cwd").and_then(Value::as_str).filter(|c| !c.is_empty());
    // La carpeta del proyecto de Claude Code; si no, la del agente.
    let root = env("CLAUDE_PROJECT_DIR");
    let root = root.as_deref().or(cwd);
    let home = env("USERPROFILE").or_else(|| env("HOME"));
    let ctx = guard::Ctx {
        root,
        cwd,
        home: home.as_deref(),
        env: &env,
        fs: &guard::RealFs,
    };
    let verdict = guard::analyze(command, &ctx);
    if !verdict.is_risky() {
        return None;
    }
    Some(GuardAsk {
        reply: ask::reply_pipe_name(std::process::id(), event::now_micros()),
        reason: verdict.reason(),
        command: clip(command, MAX_GUARD_COMMAND),
        tool: tool.to_string(),
        cwd: root.map(str::to_string),
    })
}

fn run() {
    let statusline = std::env::args()
        .nth(1)
        .is_some_and(|a| a.eq_ignore_ascii_case("statusline"));
    let input = read_input();
    if statusline {
        // La línea de estado se muestra aunque Kuntur no esté.
        let text = input.as_ref().map(event::statusline_text).unwrap_or_default();
        let mut out = std::io::stdout().lock();
        let _ = writeln!(out, "{text}");
        let _ = out.flush();
    }
    let (Some(input), Some((pipe, pane))) = (input, target()) else {
        return;
    };
    let ev = if statusline {
        event::from_statusline(&input, &pane)
    } else {
        event::from_claude(&input, &pane)
    };
    let Some(mut ev) = ev else { return };
    if !statusline && let Some(req) = guard_ask(&input, &ev) {
        let reason = req.reason.clone();
        ev.guard = Some(req);
        // Sin respuesta (Kuntur cerrado o el usuario no contestó a tiempo): decide el agente.
        if ask::ask(&pipe, &ev, Duration::from_secs(ask::WAIT_SECS)) == Some(GuardReply::Deny) {
            let mut out = std::io::stdout().lock();
            let _ = writeln!(out, "{}", event::deny_output(&reason));
            let _ = out.flush();
        }
        return;
    }
    let _ = send(&pipe, &ev.encode());
}

fn main() {
    // `kuntur-hook.exe aislar …`: el envoltorio del modo aislado (no es un gancho: sale con el código
    // del programa aislado). Ver docs/sandbox.md.
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.first().is_some_and(|a| a == kuntur_sandbox::SUBCOMMAND) {
        std::process::exit(kuntur_sandbox::cli_main(&args[1..]));
    }
    // Ni un pánico debe llegar al agente (ni su mensaje a stderr).
    std::panic::set_hook(Box::new(|_| {}));
    let _ = std::panic::catch_unwind(run);
    std::process::exit(0);
}

//! `kuntur-hook.exe`: lo invocan los hooks de Claude Code (`kuntur-hook`) y su línea de estado
//! (`kuntur-hook statusline`). Lee el JSON de stdin, arma un evento compacto y lo manda al named pipe
//! de Kuntur (`KUNTUR_PIPE`) con la terminal de origen (`KUNTUR_SESSION`).
//!
//! Reglas: rápido, nunca bloquea al agente (si Kuntur no está, vuelve enseguida) y nunca falla de
//! forma visible: siempre sale con 0, sin escribir en stderr, y como gancho no escribe nada en stdout
//! (en `UserPromptSubmit` lo escrito se agregaría al contexto del agente). La única excepción es el
//! guardarraíl: en `PreToolUse` de un comando peligroso que el usuario rechazó en Kuntur, escribe la
//! decisión `deny` en JSON (ver `kuntur_hook::ask`).
//!
//! Fase 3: con un subcomando (`new-session`, `send`, `notify`, `badge`, `list`, `help`) es la CLI
//! para controlar Kuntur desde scripts y agentes (`docs/cli.md`). Ahí sí escribe en stdout/stderr y
//! sale con 0 (bien), 1 (Kuntur rechazó el pedido o no respondió) o 2 (argumentos inválidos).

use std::io::{Read, Write};
use std::time::Duration;

use kuntur_hook::cli::{self, Cli};
use kuntur_hook::ctl::{self, Op, Reply, Request};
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
    // `kuntur-hook codex`: el gancho de Codex (mismo stdin que Claude Code).
    if std::env::args()
        .nth(1)
        .is_some_and(|a| a == kuntur_hook::install::CODEX_ARG)
    {
        ev.agent = Some("codex".into());
    }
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

/// Escribe en la salida estándar (la CLI; el gancho nunca).
fn say(text: &str) {
    let mut out = std::io::stdout().lock();
    let _ = writeln!(out, "{text}");
    let _ = out.flush();
}

/// Escribe un error de la CLI en stderr.
fn complain(text: &str) {
    let _ = writeln!(std::io::stderr().lock(), "kuntur-hook: {text}");
}

/// Lee el texto de `send` / `notify` de la entrada estándar (`-`), con el tope de `send`.
fn stdin_text() -> String {
    let mut buf = Vec::new();
    let max = u64::try_from(ctl::MAX_SEND_TEXT).unwrap_or(u64::MAX) + 1;
    let _ = std::io::stdin().lock().take(max).read_to_end(&mut buf);
    String::from_utf8_lossy(&buf).trim_end_matches(['\r', '\n']).to_string()
}

/// La CLI: arma el pedido, lo manda a Kuntur y muestra la respuesta. Devuelve el código de salida.
fn cli_main(args: &[String]) -> i32 {
    let (mut op, instance, from_stdin) = match cli::parse(args) {
        Ok(Cli::Help) => {
            say(cli::USAGE.trim_end());
            return 0;
        }
        Ok(Cli::Run {
            op,
            instance,
            stdin_text,
        }) => (op, instance, stdin_text),
        Err(e) => {
            complain(&format!("{e}\n(kuntur-hook help: ayuda)"));
            return 2;
        }
    };
    if from_stdin {
        let text = stdin_text();
        match &mut op {
            Op::Send { text: t, .. } => *t = text,
            Op::Notify { message, .. } => *message = text,
            _ => {}
        }
    }
    // La carpeta de `new-session`, relativa a donde se llama: Kuntur la recibe absoluta.
    if let Op::NewSession { dir: Some(dir), .. } = &mut op {
        let path = std::path::absolute(&*dir).unwrap_or_else(|_| std::path::PathBuf::from(&*dir));
        if !path.is_dir() {
            complain(&format!("la carpeta no existe: {}", path.display()));
            return 2;
        }
        *dir = path.to_string_lossy().into_owned();
    }
    let env_pipe = env(ENV_PIPE);
    let pipe = match cli::pick_pipe(instance, env_pipe.as_deref(), &kuntur_hook::instances()) {
        Ok(p) => p,
        Err(e) => {
            complain(&e.to_string());
            return 1;
        }
    };
    // La terminal que llama solo cuenta en su propia instancia de Kuntur.
    let caller = env(ENV_SESSION).filter(|_| env_pipe.as_deref() == Some(pipe.as_str()));
    let reply = ctl::reply_pipe_name(std::process::id(), event::now_micros());
    let list = matches!(op, Op::List);
    let request = Request::new(op, Some(reply.clone()), caller);
    if let Err(e) = request.validate() {
        complain(&e.to_string());
        return 2;
    }
    let wait = Duration::from_secs(ctl::WAIT_SECS);
    let answer = match ask::roundtrip(&pipe, &request.encode(), &reply, wait) {
        Ok(bytes) => Reply::decode(&bytes),
        Err(e) => {
            complain(&e.to_string());
            return 1;
        }
    };
    match answer {
        Some(Reply { ok: true, data, .. }) => {
            if let Some(data) = data {
                let text = if list {
                    serde_json::to_string_pretty(&data)
                } else {
                    serde_json::to_string(&data)
                };
                say(&text.unwrap_or_default());
            }
            0
        }
        Some(Reply { error, .. }) => {
            complain(&error.unwrap_or_else(|| "Kuntur rechazó el pedido".into()));
            1
        }
        None => {
            complain("respuesta inválida de Kuntur");
            1
        }
    }
}

/// `kuntur-hook install-claude [--settings RUTA] [--hook-exe RUTA] [--dry-run]` (0.7.0): instala los ganchos y la
/// línea de estado de Kuntur en el `settings.json` de Claude Code, como el diálogo de Kuntur (con
/// copia de seguridad), apuntando a este `kuntur-hook.exe` (o al de `--hook-exe`). Sale con 0 si quedó instalado.
fn install_claude(args: &[String], codex: bool) -> i32 {
    let mut settings = None;
    let mut dry_run = false;
    let mut hook_exe = None;
    let mut it = args.iter();
    while let Some(a) = it.next() {
        match a.as_str() {
            "--settings" => settings = it.next().map(std::path::PathBuf::from),
            "--hook-exe" => hook_exe = it.next().map(std::path::PathBuf::from),
            "--dry-run" => dry_run = true,
            other => {
                complain(&format!("opción desconocida: {other}"));
                return 2;
            }
        }
    }
    let home = env("USERPROFILE").or_else(|| env("HOME"));
    // Codex: `$CODEX_HOME/hooks.json` o `~/.codex/hooks.json`.
    let default = if codex {
        env("CODEX_HOME")
            .map(std::path::PathBuf::from)
            .or_else(|| home.map(|h| std::path::Path::new(&h).join(".codex")))
            .map(|d| d.join("hooks.json"))
    } else {
        home.map(|h| std::path::Path::new(&h).join(".claude").join("settings.json"))
    };
    let Some(settings) = settings.or(default) else {
        complain("no se encontró la carpeta personal");
        return 1;
    };
    let Some(exe) = hook_exe
        .or_else(|| std::env::current_exe().ok())
        .filter(|p| p.is_file())
    else {
        complain("no se encontró la ruta de kuntur-hook.exe");
        return 1;
    };
    let existing = std::fs::read_to_string(&settings).ok();
    let planned = if codex {
        kuntur_hook::install::plan_codex(existing.as_deref(), &exe)
    } else {
        kuntur_hook::install::plan(existing.as_deref(), &exe)
    };
    let plan = match planned {
        Ok(p) => p,
        Err(e) => {
            complain(&e);
            return 1;
        }
    };
    say(&format!("archivo: {}", settings.display()));
    say(&format!("comando: {}", plan.command));
    say(&format!("eventos nuevos: {}", plan.added_events.join(", ")));
    say(&format!("eventos actualizados: {}", plan.updated_events.join(", ")));
    say(&format!("línea de estado: {:?}", plan.statusline));
    if !plan.changes() {
        say("ya estaba instalado: no hay cambios");
        return 0;
    }
    if dry_run {
        say("--dry-run: no se escribió nada");
        return 0;
    }
    let stamp = event::now_micros().to_string();
    match kuntur_hook::install::apply(&settings, &plan, &stamp) {
        Ok(backup) => {
            if let Some(b) = backup {
                say(&format!("copia de seguridad: {}", b.display()));
            }
            say(if codex {
                "instalado: en Codex, revisa y aprueba los ganchos con /hooks (Codex no ejecuta ganchos sin aprobar)"
            } else {
                "instalado: reinicia Claude Code para que tome los ganchos"
            });
            0
        }
        Err(e) => {
            complain(&format!("no se pudo escribir: {e}"));
            1
        }
    }
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.first().is_some_and(|a| a == "install-claude") {
        std::process::exit(install_claude(&args[1..], false));
    }
    if args.first().is_some_and(|a| a == "install-codex") {
        std::process::exit(install_claude(&args[1..], true));
    }
    // `kuntur-hook.exe aislar …`: el envoltorio del modo aislado (no es un gancho: sale con el código
    // del programa aislado). Ver docs/sandbox.md.
    if args.first().is_some_and(|a| a == kuntur_sandbox::SUBCOMMAND) {
        std::process::exit(kuntur_sandbox::cli_main(&args[1..]));
    }
    if args.first().is_some_and(|a| cli::is_cli(a)) {
        std::process::exit(cli_main(&args));
    }
    // Ni un pánico debe llegar al agente (ni su mensaje a stderr).
    std::panic::set_hook(Box::new(|_| {}));
    let _ = std::panic::catch_unwind(run);
    std::process::exit(0);
}

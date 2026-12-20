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
use std::path::PathBuf;
use std::time::Duration;

use kuntur_hook::cli::{self, Cli};
use kuntur_hook::ctl::{self, Op, Reply, Request};
use kuntur_hook::event::{self, MAX_GUARD_COMMAND, clip};
use kuntur_hook::source::Source;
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

/// Pedido del guardarraíl si `ev` es un comando de terminal peligroso (Bash o PowerShell en Claude
/// Code y Codex, `run_shell_command` en Gemini CLI, `run_command` en Antigravity).
fn guard_ask(source: Source, input: &Value, ev: &HookEvent) -> Option<GuardAsk> {
    if ev.kind != EventKind::PreTool {
        return None;
    }
    let tool = ev.tool.as_deref().filter(|t| source.is_shell_tool(t))?;
    let command = source.shell_command(input)?;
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

/// `kuntur-hook [agente]` (gancho) o `kuntur-hook statusline [agente]` (línea de estado). El agente:
/// nada (Claude Code), `codex`, `gemini` o `agy`.
fn run() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let statusline = args.first().is_some_and(|a| a.eq_ignore_ascii_case("statusline"));
    let source = Source::from_arg(args.get(usize::from(statusline)).map(String::as_str));
    let input = read_input();
    if statusline {
        // La línea de estado se muestra aunque Kuntur no esté.
        let text = input.as_ref().map(event::statusline_text).unwrap_or_default();
        write_out(&text);
        if let Some(input) = input {
            forward_statusline(source, &input);
        }
        return;
    }
    let reply = input.and_then(|input| forward_hook(source, &input));
    if let Some(text) = reply.as_deref().or_else(|| source.quiet_output()) {
        write_out(text);
    }
}

/// Manda a Kuntur el modelo y el contexto de la línea de estado.
fn forward_statusline(source: Source, input: &Value) {
    let Some((pipe, pane)) = target() else { return };
    if let Some(mut ev) = event::from_statusline(input, &pane) {
        ev.agent = Some(source.agent_id().into());
        let _ = send(&pipe, &ev.encode());
    }
}

/// Manda el evento del gancho a Kuntur. Devuelve la respuesta para el agente si el usuario rechazó
/// en Kuntur un comando peligroso.
fn forward_hook(source: Source, input: &Value) -> Option<String> {
    let (pipe, pane) = target()?;
    let mut ev = source.event(input, &pane)?;
    let Some(req) = guard_ask(source, input, &ev) else {
        let _ = send(&pipe, &ev.encode());
        return None;
    };
    let reason = req.reason.clone();
    ev.guard = Some(req);
    // Sin respuesta (Kuntur cerrado o el usuario no contestó a tiempo): decide el agente.
    (ask::ask(&pipe, &ev, Duration::from_secs(ask::WAIT_SECS)) == Some(GuardReply::Deny))
        .then(|| source.deny_output(&reason))
}

/// Escribe una línea en la salida estándar (lo que lee el agente).
fn write_out(text: &str) {
    let mut out = std::io::stdout().lock();
    let _ = writeln!(out, "{text}");
    let _ = out.flush();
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

/// Archivos que escribe `install-<agente>`: dónde (por defecto) y con qué plan.
type Planner = fn(Option<&str>, &std::path::Path) -> Result<kuntur_hook::install::InstallPlan, String>;

/// `kuntur-hook install-claude|install-codex|install-gemini|install-agy [--settings RUTA]
/// [--hook-exe RUTA] [--dry-run]`: agrega el gancho de Kuntur a la configuración del agente sin tocar
/// lo demás y con copia de seguridad. `--settings` cambia el primer archivo (el de los ganchos).
fn install_agent(args: &[String], source: Source) -> i32 {
    use kuntur_hook::install;
    let mut settings = None;
    let mut dry_run = false;
    let mut hook_exe = None;
    let mut it = args.iter();
    while let Some(a) = it.next() {
        match a.as_str() {
            "--settings" => settings = it.next().map(PathBuf::from),
            "--hook-exe" => hook_exe = it.next().map(PathBuf::from),
            "--dry-run" => dry_run = true,
            other => {
                complain(&format!("opción desconocida: {other}"));
                return 2;
            }
        }
    }
    let Some(home) = env("USERPROFILE").or_else(|| env("HOME")).map(PathBuf::from) else {
        complain("no se encontró la carpeta personal");
        return 1;
    };
    let gemini = home.join(".gemini");
    let mut files: Vec<(PathBuf, Planner)> = match source {
        Source::Claude => vec![(home.join(".claude").join("settings.json"), install::plan as Planner)],
        // `$CODEX_HOME/hooks.json` o `~/.codex/hooks.json`.
        Source::Codex => vec![(
            env("CODEX_HOME")
                .map_or_else(|| home.join(".codex"), PathBuf::from)
                .join("hooks.json"),
            install::plan_codex,
        )],
        Source::Gemini => vec![(gemini.join("settings.json"), install::plan_gemini)],
        Source::Antigravity => vec![
            (gemini.join("config").join("hooks.json"), install::plan_antigravity),
            (
                gemini.join("antigravity-cli").join("settings.json"),
                install::plan_antigravity_statusline,
            ),
        ],
    };
    // `--settings`: solo ese archivo (el de los ganchos). Los demás del agente no se tocan, para que
    // una prueba con otra ruta nunca escriba la configuración real.
    if let Some(path) = settings {
        files.truncate(1);
        if let Some(first) = files.first_mut() {
            first.0 = path;
        }
    }
    let Some(exe) = hook_exe
        .or_else(|| std::env::current_exe().ok())
        .filter(|p| p.is_file())
    else {
        complain("no se encontró la ruta de kuntur-hook.exe");
        return 1;
    };
    let stamp = event::now_micros().to_string();
    let mut wrote = false;
    for (path, planner) in files {
        let existing = std::fs::read_to_string(&path).ok();
        let plan = match planner(existing.as_deref(), &exe) {
            Ok(p) => p,
            Err(e) => {
                complain(&format!("{}: {e}", path.display()));
                return 1;
            }
        };
        say(&format!("archivo: {}", path.display()));
        say(&format!("comando: {}", plan.command));
        if !plan.added_events.is_empty() {
            say(&format!("eventos nuevos: {}", plan.added_events.join(", ")));
        }
        if !plan.updated_events.is_empty() {
            say(&format!("eventos actualizados: {}", plan.updated_events.join(", ")));
        }
        // Los archivos que solo llevan ganchos no tienen línea de estado que informar.
        if source == Source::Claude || plan.statusline != install::StatusLineChange::AlreadyKuntur {
            say(&format!("línea de estado: {:?}", plan.statusline));
        }
        if !plan.changes() {
            say("ya estaba instalado: no hay cambios");
            continue;
        }
        if dry_run {
            say("--dry-run: no se escribió nada");
            continue;
        }
        match install::apply(&path, &plan, &stamp) {
            Ok(backup) => {
                if let Some(b) = backup {
                    say(&format!("copia de seguridad: {}", b.display()));
                }
                wrote = true;
            }
            Err(e) => {
                complain(&format!("no se pudo escribir {}: {e}", path.display()));
                return 1;
            }
        }
    }
    if wrote {
        say(match source {
            Source::Claude => "instalado: reinicia Claude Code para que tome los ganchos",
            Source::Codex => {
                "instalado: en Codex, revisa y aprueba los ganchos con /hooks (no ejecuta ganchos sin aprobar)"
            }
            Source::Gemini => "instalado: reinicia Gemini CLI; con /hooks se ven y se activan o desactivan",
            Source::Antigravity => "instalado: reinicia Antigravity CLI; con /hooks se ven los ganchos activos",
        });
    }
    0
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    // `install-claude`, `install-codex`, `install-gemini`, `install-agy`.
    if let Some(agent) = args.first().and_then(|a| a.strip_prefix("install-")) {
        let source = match agent {
            "claude" => Some(Source::Claude),
            other => Some(Source::from_arg(Some(other))).filter(|s| *s != Source::Claude),
        };
        let Some(source) = source else {
            complain(&format!("agente desconocido: {agent} (claude, codex, gemini o agy)"));
            std::process::exit(2);
        };
        std::process::exit(install_agent(&args[1..], source));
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

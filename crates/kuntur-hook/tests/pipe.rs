//! Integración real del named pipe: servidor y cliente en el mismo proceso.
#![cfg(windows)]

use std::sync::mpsc;
use std::time::{Duration, Instant};

use kuntur_hook::{EventKind, HookEvent, PipeServer, decode, pipe_name, send};

fn unique(tag: &str) -> String {
    format!("{}-{tag}-prueba", pipe_name(std::process::id()))
}

fn ev(pane: &str, kind: EventKind) -> HookEvent {
    HookEvent {
        pane: pane.into(),
        kind,
        ts: kuntur_hook::event::now_micros(),
        agent: Some("claude".into()),
        ..HookEvent::default()
    }
}

#[test]
fn entrega_mensajes_y_el_sello_recupera_el_orden() {
    let name = unique("orden");
    let (tx, rx) = mpsc::channel();
    let server = PipeServer::start(&name, move |m| tx.send(m).unwrap()).unwrap();
    assert_eq!(server.name(), name);
    for kind in [EventKind::Prompt, EventKind::PreTool, EventKind::Stop] {
        send(&name, &ev("k1", kind).encode()).unwrap();
    }
    // Varias instancias escuchan a la vez: pueden llegar desordenados; el sello `ts` los ordena.
    let mut got: Vec<HookEvent> = (0..3)
        .map(|_| decode(&rx.recv_timeout(Duration::from_secs(5)).unwrap()).remove(0))
        .collect();
    got.sort_by_key(|e| e.ts);
    let got: Vec<EventKind> = got.iter().map(|e| e.kind).collect();
    assert_eq!(got, [EventKind::Prompt, EventKind::PreTool, EventKind::Stop]);
    drop(server);
}

#[test]
fn varios_clientes_a_la_vez() {
    let name = unique("varios");
    let (tx, rx) = mpsc::channel();
    let _server = PipeServer::start(&name, move |m| tx.send(m).unwrap()).unwrap();
    let threads: Vec<_> = (0..24)
        .map(|i| {
            let name = name.clone();
            std::thread::spawn(move || send(&name, &ev(&format!("k{i}"), EventKind::PreTool).encode()))
        })
        .collect();
    let ok = threads
        .into_iter()
        .map(std::thread::JoinHandle::join)
        .filter(|r| matches!(r, Ok(Ok(()))))
        .count();
    assert_eq!(ok, 24, "ningún gancho debe perder su mensaje");
    let mut panes: Vec<String> = (0..24)
        .map(|_| {
            decode(&rx.recv_timeout(Duration::from_secs(5)).unwrap())[0]
                .pane
                .clone()
        })
        .collect();
    panes.sort();
    let mut want: Vec<String> = (0..24).map(|i| format!("k{i}")).collect();
    want.sort();
    assert_eq!(panes, want);
}

#[test]
fn sin_kuntur_vuelve_enseguida() {
    let start = Instant::now();
    assert!(send(&unique("nadie"), b"{}\n").is_err());
    assert!(start.elapsed() < Duration::from_millis(500));
}

#[test]
fn el_nombre_no_se_puede_robar_y_se_libera_al_cerrar() {
    let name = unique("dueno");
    let first = PipeServer::start(&name, |_| {}).unwrap();
    assert!(
        PipeServer::start(&name, |_| {}).is_err(),
        "la primera instancia es exclusiva"
    );
    drop(first);
    let (tx, rx) = mpsc::channel();
    let _again = PipeServer::start(&name, move |m| tx.send(m).unwrap()).unwrap();
    send(&name, &ev("k", EventKind::Stop).encode()).unwrap();
    assert_eq!(decode(&rx.recv_timeout(Duration::from_secs(5)).unwrap()).len(), 1);
}

/// El binario real: con stdin de un hook, manda el evento y no escribe nada.
#[test]
fn el_binario_reenvia_y_calla() {
    use std::io::Write;
    use std::process::{Command, Stdio};
    let name = unique("binario");
    let (tx, rx) = mpsc::channel();
    let _server = PipeServer::start(&name, move |m| tx.send(m).unwrap()).unwrap();
    let run = |args: &[&str], env: bool, input: &str| {
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_kuntur-hook"));
        cmd.args(args)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .env_remove("KUNTUR_PIPE")
            .env_remove("KUNTUR_SESSION");
        if env {
            cmd.env("KUNTUR_PIPE", &name).env("KUNTUR_SESSION", "k7");
        }
        let mut child = cmd.spawn().unwrap();
        child.stdin.take().unwrap().write_all(input.as_bytes()).unwrap();
        child.wait_with_output().unwrap()
    };
    let hook = r#"{"hook_event_name":"PreToolUse","tool_name":"Bash","tool_input":{"command":"npm test"}}"#;
    let out = run(&[], true, hook);
    assert!(out.status.success());
    assert!(out.stdout.is_empty() && out.stderr.is_empty());
    let e = &decode(&rx.recv_timeout(Duration::from_secs(5)).unwrap())[0];
    assert_eq!((e.pane.as_str(), e.kind), ("k7", EventKind::PreTool));
    assert_eq!(e.detail.as_deref(), Some("npm test"));

    // Fuera de Kuntur, con basura o sin nada: sale con 0 y en silencio.
    for (env, input) in [(false, hook), (true, "no es json"), (true, "")] {
        let out = run(&[], env, input);
        assert!(out.status.success() && out.stdout.is_empty() && out.stderr.is_empty());
    }

    // Línea de estado: imprime su texto y manda los límites.
    let status = r#"{"model":{"display_name":"Opus"},"rate_limits":{"five_hour":{"used_percentage":40}}}"#;
    let out = run(&["statusline"], true, status);
    assert!(out.status.success());
    assert_eq!(String::from_utf8_lossy(&out.stdout).trim(), "Opus · 5 h 40 %");
    let e = &decode(&rx.recv_timeout(Duration::from_secs(5)).unwrap())[0];
    assert_eq!(e.kind, EventKind::StatusLine);
    assert_eq!(e.limits.as_ref().unwrap().five_hour_pct, Some(40.0));
    // Nada más llegó al pipe (las ejecuciones sin Kuntur o con basura no mandan).
    assert!(rx.recv_timeout(Duration::from_millis(300)).is_err());
}

/// Guardarraíl: el gancho manda el pedido y espera; "Kuntur" responde en el pipe del gancho.
#[test]
fn guardarrail_ida_y_vuelta() {
    use kuntur_hook::{GuardAsk, GuardReply, ask};
    let kuntur = unique("guard-kuntur");
    let reply = ask::reply_pipe_name(std::process::id(), kuntur_hook::event::now_micros());
    let mut e = ev("k1", EventKind::PreTool);
    e.guard = Some(GuardAsk {
        reply,
        reason: "Borra la raíz de la unidad C:\\".into(),
        command: "rm -rf /".into(),
        tool: "Bash".into(),
        cwd: None,
    });
    // Kuntur: lee el pedido y responde "denegar" en el pipe que trae.
    let _server = PipeServer::start(&kuntur, move |m| {
        let got = decode(&m).remove(0);
        let to = got.guard.unwrap().reply;
        std::thread::spawn(move || send(&to, GuardReply::Deny.encode()).unwrap());
    })
    .unwrap();
    let answer = ask::ask(&kuntur, &e, Duration::from_secs(10));
    assert_eq!(answer, Some(GuardReply::Deny));
}

/// Sin Kuntur (pipe inexistente) el gancho vuelve enseguida, sin decisión.
#[test]
fn guardarrail_sin_kuntur_no_bloquea() {
    use kuntur_hook::{GuardAsk, ask};
    let mut e = ev("k1", EventKind::PreTool);
    e.guard = Some(GuardAsk {
        reply: ask::reply_pipe_name(std::process::id(), 7),
        ..GuardAsk::default()
    });
    let t0 = Instant::now();
    assert_eq!(ask::ask(&unique("nadie"), &e, Duration::from_secs(30)), None);
    assert!(t0.elapsed() < Duration::from_secs(5), "{:?}", t0.elapsed());
}

/// Kuntur abierto pero sin respuesta: se rinde al cumplirse la espera.
#[test]
fn guardarrail_sin_respuesta_se_rinde() {
    use kuntur_hook::{GuardAsk, ask};
    let kuntur = unique("guard-mudo");
    let _server = PipeServer::start(&kuntur, |_| {}).unwrap();
    let mut e = ev("k1", EventKind::PreTool);
    e.guard = Some(GuardAsk {
        reply: ask::reply_pipe_name(std::process::id(), 8),
        ..GuardAsk::default()
    });
    let t0 = Instant::now();
    assert_eq!(ask::ask(&kuntur, &e, Duration::from_millis(600)), None);
    assert!(t0.elapsed() < Duration::from_secs(5), "{:?}", t0.elapsed());
}

/// Fase 3: la CLI manda el pedido por el pipe de Kuntur y muestra la respuesta de su pipe propio.
#[test]
fn la_cli_pide_y_muestra_la_respuesta() {
    use std::process::{Command, Stdio};

    use kuntur_hook::ctl::{self, Op, Reply};
    let name = unique("cli");
    // Un "Kuntur" de prueba: contesta cada pedido en el pipe de respuesta.
    let (tx, rx) = mpsc::channel();
    let _server = PipeServer::start(&name, move |m| {
        let req = ctl::decode_request(&m).unwrap().unwrap();
        let reply = match &req.op {
            Op::List => Reply::ok(Some(serde_json::json!([{"number": 1, "name": "demo"}]))),
            _ => Reply::err("sesión 9: no existe"),
        };
        send(req.reply.as_deref().unwrap(), &reply.encode()).unwrap();
        tx.send(req).unwrap();
    })
    .unwrap();
    let run = |args: &[&str]| {
        Command::new(env!("CARGO_BIN_EXE_kuntur-hook"))
            .args(args)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .env("KUNTUR_PIPE", &name)
            .env("KUNTUR_SESSION", "k3")
            .output()
            .unwrap()
    };
    let out = run(&["list"]);
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    let shown: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(shown[0]["name"], "demo");
    let req = rx.recv_timeout(Duration::from_secs(5)).unwrap();
    assert_eq!(req.caller.as_deref(), Some("k3"));

    // Kuntur rechaza: código 1 y el motivo en stderr.
    let out = run(&["send", "--session", "9", "hola"]);
    assert_eq!(out.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&out.stderr).contains("no existe"));

    // Argumentos inválidos: código 2 sin hablar con Kuntur.
    let out = run(&["badge"]);
    assert_eq!(out.status.code(), Some(2));
    let out = run(&["help"]);
    assert!(out.status.success() && String::from_utf8_lossy(&out.stdout).contains("new-session"));
}

/// Fase 3: sin Kuntur abierto la CLI falla enseguida (código 1), sin colgarse.
#[test]
fn la_cli_sin_kuntur_falla_enseguida() {
    let start = Instant::now();
    let out = std::process::Command::new(env!("CARGO_BIN_EXE_kuntur-hook"))
        .args(["list", "--kuntur", "4294967295"])
        .env_remove("KUNTUR_PIPE")
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(1));
    assert!(start.elapsed() < Duration::from_secs(3));
}

/// Fase 3: fuera de Kuntur, la CLI encuentra las instancias abiertas por el nombre de su pipe.
#[test]
fn encuentra_las_instancias_abiertas() {
    let fake = 4_000_000_000 - std::process::id();
    let server = PipeServer::start(&pipe_name(fake), |_| {}).unwrap();
    assert!(kuntur_hook::instances().contains(&fake));
    drop(server);
    assert!(!kuntur_hook::instances().contains(&fake));
}

/// Modo aislado (Fase 3): el gancho de un agente con integridad baja (`kuntur-hook.exe aislar`)
/// también llega al pipe, que lleva la etiqueta de integridad baja.
#[test]
fn el_gancho_de_un_agente_aislado_llega() {
    use std::process::Command;
    let name = unique("aislado");
    let (tx, rx) = mpsc::channel();
    let _server = PipeServer::start(&name, move |m| tx.send(m).unwrap()).unwrap();
    // Sin espacios en las rutas: `cmd /c` no entiende comillas escapadas.
    let dir = std::env::temp_dir().join(format!("kuntur-gancho-aislado-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let input = dir.join("in.json");
    std::fs::write(&input, r#"{"hook_event_name":"Stop"}"#).unwrap();
    let hook = env!("CARGO_BIN_EXE_kuntur-hook");
    let script = format!("{hook} < {}", input.display());
    let status = Command::new(hook)
        .args([
            "aislar",
            "--escribir",
            &dir.display().to_string(),
            "--",
            "cmd.exe",
            "/d",
            "/c",
            &script,
        ])
        .env("KUNTUR_PIPE", &name)
        .env("KUNTUR_SESSION", "k9")
        .status()
        .unwrap();
    let _ = Command::new(hook)
        .args(["aislar", "--quitar", &dir.display().to_string()])
        .status();
    let _ = std::fs::remove_dir_all(&dir);
    assert!(status.success());
    let e = &decode(&rx.recv_timeout(Duration::from_secs(5)).unwrap())[0];
    assert_eq!((e.pane.as_str(), e.kind), ("k9", EventKind::Stop));
}

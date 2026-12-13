//! El servidor: un hilo acepta conexiones y cada una se atiende en su hilo (como mucho
//! [`MAX_CONNECTIONS`] a la vez). Se detiene al soltarlo.

use std::io::{BufReader, Write};
use std::net::{IpAddr, SocketAddr, TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use crate::RemoteError;
use crate::auth::{self, COOKIE, Pairing, RateLimiter};
use crate::http::{self, ReadError, Request, Response};
use crate::state::{self, Action, Rejected, Snapshot};

/// Conexiones atendidas a la vez (cada celular tiene una abierta esperando el estado).
const MAX_CONNECTIONS: usize = 12;
/// Lo que espera un *long-poll* antes de responder sin cambios.
const LONG_POLL: Duration = Duration::from_secs(25);

const PAGE: &str = include_str!("web/index.html");
const SCRIPT: &str = include_str!("web/app.js");
const LOCKED: &str = include_str!("web/locked.html");

/// Dónde escuchar y con qué token emparejar.
#[derive(Debug, Clone)]
pub struct ServerOptions {
    pub ip: IpAddr,
    /// 0 = cualquiera libre.
    pub port: u16,
    pub token: String,
}

/// Estado publicado: versión, el estado y su JSON (se arma una vez por cambio).
#[derive(Debug, Default)]
struct Published {
    version: u64,
    snapshot: Snapshot,
    json: String,
}

struct Shared {
    /// `ip:puerto`, lo que debe traer `Host`.
    host: String,
    stop: AtomicBool,
    connections: AtomicUsize,
    pairing: Mutex<Pairing>,
    limiter: Mutex<RateLimiter>,
    last_use: Mutex<Instant>,
    state: Mutex<Published>,
    changed: Condvar,
    on_action: Box<dyn Fn(Action) + Send + Sync>,
}

/// Bloquea sin pánico: un hilo que se cayó con el candado tomado no deja todo trabado.
fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

/// El servidor en marcha.
pub struct RemoteServer {
    shared: Arc<Shared>,
    addr: SocketAddr,
    accept: Option<JoinHandle<()>>,
}

impl std::fmt::Debug for RemoteServer {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("RemoteServer")
            .field("addr", &self.addr)
            .finish_non_exhaustive()
    }
}

impl RemoteServer {
    /// Empieza a escuchar. `on_action` recibe cada acción ya validada (desde los hilos del servidor).
    pub fn start(opts: ServerOptions, on_action: impl Fn(Action) + Send + Sync + 'static) -> Result<Self, RemoteError> {
        let listener = TcpListener::bind((opts.ip, opts.port)).map_err(|source| RemoteError::Bind {
            port: opts.port,
            source,
        })?;
        let addr = listener.local_addr().map_err(|source| RemoteError::Bind {
            port: opts.port,
            source,
        })?;
        let shared = Arc::new(Shared {
            host: addr.to_string(),
            stop: AtomicBool::new(false),
            connections: AtomicUsize::new(0),
            pairing: Mutex::new(Pairing::new(opts.token)),
            limiter: Mutex::new(RateLimiter::default()),
            last_use: Mutex::new(Instant::now()),
            state: Mutex::new(Published {
                json: snapshot_json(0, &Snapshot::default()),
                ..Default::default()
            }),
            changed: Condvar::new(),
            on_action: Box::new(on_action),
        });
        let accept_shared = Arc::clone(&shared);
        let accept = std::thread::Builder::new()
            .name("kuntur-movil".into())
            .spawn(move || accept_loop(&listener, &accept_shared))
            .map_err(|source| RemoteError::Bind {
                port: opts.port,
                source,
            })?;
        Ok(Self {
            shared,
            addr,
            accept: Some(accept),
        })
    }

    pub fn addr(&self) -> SocketAddr {
        self.addr
    }

    /// URL de emparejamiento (la del QR); `None` si el token ya se usó.
    pub fn pairing_url(&self) -> Option<String> {
        lock(&self.shared.pairing)
            .token()
            .map(|t| format!("http://{}/?t={t}", self.shared.host))
    }

    /// Token nuevo para emparejar otro celular.
    pub fn new_pairing(&self) -> Result<(), RemoteError> {
        let token = auth::random_hex(16).map_err(RemoteError::Random)?;
        lock(&self.shared.pairing).renew(token);
        Ok(())
    }

    /// Desconecta a todos los celulares emparejados.
    pub fn revoke_all(&self) {
        lock(&self.shared.pairing).revoke_all();
    }

    pub fn devices(&self) -> usize {
        lock(&self.shared.pairing).devices()
    }

    /// Último uso (página o acción; no cuenta la espera del estado).
    pub fn last_use(&self) -> Instant {
        *lock(&self.shared.last_use)
    }

    /// Publica un estado nuevo; si cambió, despierta a los celulares que esperan.
    pub fn publish(&self, snapshot: Snapshot) {
        let snapshot = snapshot.bounded();
        let mut st = lock(&self.shared.state);
        if st.snapshot == snapshot && st.version > 0 {
            return;
        }
        st.version += 1;
        st.json = snapshot_json(st.version, &snapshot);
        st.snapshot = snapshot;
        drop(st);
        self.shared.changed.notify_all();
    }
}

impl Drop for RemoteServer {
    fn drop(&mut self) {
        self.shared.stop.store(true, Ordering::SeqCst);
        self.shared.changed.notify_all();
        // Una conexión propia desbloquea `accept`.
        let _ = TcpStream::connect_timeout(&self.addr, Duration::from_millis(300));
        if let Some(t) = self.accept.take() {
            let _ = t.join();
        }
    }
}

fn snapshot_json(version: u64, s: &Snapshot) -> String {
    serde_json::json!({ "v": version, "agents": s.agents, "guards": s.guards }).to_string()
}

fn accept_loop(listener: &TcpListener, shared: &Arc<Shared>) {
    for stream in listener.incoming() {
        if shared.stop.load(Ordering::SeqCst) {
            break;
        }
        let Ok(mut stream) = stream else { continue };
        if shared.connections.fetch_add(1, Ordering::SeqCst) >= MAX_CONNECTIONS {
            shared.connections.fetch_sub(1, Ordering::SeqCst);
            let _ = stream.write_all(&Response::text("503 Service Unavailable", "Ocupado").to_bytes());
            continue;
        }
        let worker = Arc::clone(shared);
        let spawned = std::thread::Builder::new()
            .name("kuntur-movil-con".into())
            .spawn(move || {
                handle(stream, &worker);
                worker.connections.fetch_sub(1, Ordering::SeqCst);
            });
        if spawned.is_err() {
            // El hilo no se creó (la conexión se cerró al soltarse): se descuenta aquí.
            shared.connections.fetch_sub(1, Ordering::SeqCst);
        }
    }
}

fn handle(stream: TcpStream, shared: &Shared) {
    let _ = stream.set_read_timeout(Some(Duration::from_secs(10)));
    let _ = stream.set_write_timeout(Some(Duration::from_secs(10)));
    let Ok(peer) = stream.peer_addr() else { return };
    let Ok(read_half) = stream.try_clone() else { return };
    let mut reader = BufReader::new(read_half);
    let mut out = stream;
    let resp = match http::read_head(&mut reader) {
        Ok(req) => route(&req, &mut reader, peer.ip(), shared),
        Err(ReadError::TooLarge) => Response::text("431 Request Header Fields Too Large", "Demasiado grande"),
        Err(ReadError::Bad) => Response::text("400 Bad Request", "Petición no válida"),
    };
    let _ = out.write_all(&resp.to_bytes());
    let _ = out.flush();
}

/// Cookie válida de la petición.
fn authorized(req: &Request, shared: &Shared) -> bool {
    req.cookie
        .as_deref()
        .and_then(|c| auth::cookie_value(c, COOKIE))
        .is_some_and(|c| lock(&shared.pairing).check(c))
}

fn touch(shared: &Shared) {
    *lock(&shared.last_use) = Instant::now();
}

fn denied(ip: IpAddr, shared: &Shared, count: bool) -> Response {
    if count {
        lock(&shared.limiter).fail(ip);
        lock(&shared.pairing).failed();
    }
    Response::new("401 Unauthorized", "text/html; charset=utf-8", LOCKED.as_bytes())
}

fn route(req: &Request, reader: &mut BufReader<TcpStream>, ip: IpAddr, shared: &Shared) -> Response {
    if !lock(&shared.limiter).allow(ip, Instant::now()) {
        return Response::text("429 Too Many Requests", "Demasiadas peticiones");
    }
    if !http::host_ok(req.host.as_deref(), &shared.host) {
        return Response::text("421 Misdirected Request", "Host no válido");
    }
    let has_cookie = req
        .cookie
        .as_deref()
        .and_then(|c| auth::cookie_value(c, COOKIE))
        .is_some();
    match (req.method.as_str(), req.path.as_str()) {
        ("GET", "/") => {
            if let Some(t) = http::query_param(req.query.as_deref(), "t") {
                let Ok(cookie) = auth::random_hex(32) else {
                    return Response::text("500 Internal Server Error", "Sin aleatoriedad");
                };
                if lock(&shared.pairing).pair(t, cookie.clone()) {
                    touch(shared);
                    return page().with_header("Set-Cookie", auth::set_cookie(&cookie));
                }
                lock(&shared.limiter).fail(ip);
                // Un celular ya emparejado que vuelve a escanear un código viejo entra igual.
                if authorized(req, shared) {
                    touch(shared);
                    return page();
                }
                return denied(ip, shared, false);
            }
            if authorized(req, shared) {
                touch(shared);
                page()
            } else {
                denied(ip, shared, has_cookie)
            }
        }
        ("GET", "/app.js") => {
            if authorized(req, shared) {
                Response::new("200 OK", "text/javascript; charset=utf-8", SCRIPT.as_bytes())
            } else {
                denied(ip, shared, has_cookie)
            }
        }
        ("GET", "/api/state") => {
            if !authorized(req, shared) {
                return denied(ip, shared, has_cookie);
            }
            let since = http::query_param(req.query.as_deref(), "since")
                .and_then(|v| v.parse::<u64>().ok())
                .unwrap_or(0);
            Response::json("200 OK", wait_state(shared, since).into_bytes())
        }
        ("POST", "/api/action") => {
            if !authorized(req, shared) {
                return denied(ip, shared, has_cookie);
            }
            if !req.x_kuntur
                || !http::origin_ok(req.origin.as_deref(), &shared.host)
                || !req
                    .content_type
                    .as_deref()
                    .is_some_and(|c| c.starts_with("application/json"))
            {
                return Response::text("403 Forbidden", "Origen no válido");
            }
            let body = match http::read_body(reader, req.content_length) {
                Ok(b) => b,
                Err(ReadError::TooLarge) => return Response::text("413 Content Too Large", "Demasiado grande"),
                Err(ReadError::Bad) => return Response::text("400 Bad Request", "Cuerpo incompleto"),
            };
            touch(shared);
            let Ok(action) = serde_json::from_slice::<Action>(&body) else {
                return Response::json("400 Bad Request", r#"{"ok":false,"error":"accion"}"#);
            };
            let checked = state::validate(action, &lock(&shared.state).snapshot);
            match checked {
                Ok(action) => {
                    (shared.on_action)(action);
                    Response::json("200 OK", r#"{"ok":true}"#)
                }
                Err(Rejected::Stale) => Response::json("409 Conflict", r#"{"ok":false,"error":"vencido"}"#),
                Err(Rejected::BadText) => Response::json("400 Bad Request", r#"{"ok":false,"error":"texto"}"#),
            }
        }
        _ => Response::text("404 Not Found", "No existe"),
    }
}

fn page() -> Response {
    Response::new("200 OK", "text/html; charset=utf-8", PAGE.as_bytes())
}

/// Espera hasta que la versión pase de `since` (o [`LONG_POLL`]) y devuelve el JSON del estado.
fn wait_state(shared: &Shared, since: u64) -> String {
    let deadline = Instant::now() + LONG_POLL;
    let mut st = lock(&shared.state);
    while st.version <= since && !shared.stop.load(Ordering::SeqCst) {
        let left = deadline.saturating_duration_since(Instant::now());
        if left.is_zero() {
            break;
        }
        st = shared
            .changed
            .wait_timeout(st, left)
            .map_or_else(|e| e.into_inner().0, |(g, _)| g);
    }
    st.json.clone()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::AgentInfo;
    use std::io::Read;
    use std::sync::mpsc;

    fn start() -> (RemoteServer, mpsc::Receiver<Action>) {
        let (tx, rx) = mpsc::channel();
        let tx = Mutex::new(tx);
        let server = RemoteServer::start(
            ServerOptions {
                ip: IpAddr::from([127, 0, 0, 1]),
                port: 0,
                token: "tok".into(),
            },
            move |a| {
                let _ = lock(&tx).send(a);
            },
        )
        .unwrap();
        (server, rx)
    }

    fn raw(addr: SocketAddr, req: &str) -> String {
        let mut s = TcpStream::connect(addr).unwrap();
        s.write_all(req.as_bytes()).unwrap();
        let mut out = String::new();
        s.read_to_string(&mut out).unwrap();
        out
    }

    fn get(addr: SocketAddr, path: &str, cookie: Option<&str>) -> String {
        let cookie = cookie
            .map(|c| format!("Cookie: kuntur_movil={c}\r\n"))
            .unwrap_or_default();
        raw(addr, &format!("GET {path} HTTP/1.1\r\nHost: {addr}\r\n{cookie}\r\n"))
    }

    fn post(addr: SocketAddr, cookie: &str, body: &str, x: bool) -> String {
        let x = if x { "X-Kuntur: 1\r\n" } else { "" };
        raw(
            addr,
            &format!(
                "POST /api/action HTTP/1.1\r\nHost: {addr}\r\nCookie: kuntur_movil={cookie}\r\n{x}\
                 Content-Type: application/json\r\nContent-Length: {}\r\n\r\n{body}",
                body.len()
            ),
        )
    }

    fn cookie_of(resp: &str) -> String {
        let line = resp.lines().find(|l| l.starts_with("Set-Cookie:")).unwrap();
        let v = line.split_once("kuntur_movil=").unwrap().1;
        v.split(';').next().unwrap().to_string()
    }

    #[test]
    fn emparejar_una_vez_y_usar_la_cookie() {
        let (server, _rx) = start();
        let addr = server.addr();
        assert!(server.pairing_url().unwrap().ends_with("/?t=tok"));
        let first = get(addr, "/?t=tok", None);
        assert!(first.starts_with("HTTP/1.1 200"), "{first}");
        let cookie = cookie_of(&first);
        assert_eq!(server.devices(), 1);
        assert!(server.pairing_url().is_none(), "token gastado");
        // Segundo intento con el mismo token: no.
        assert!(get(addr, "/?t=tok", None).starts_with("HTTP/1.1 401"));
        // Con la cookie, la página y el guion.
        assert!(get(addr, "/", Some(&cookie)).starts_with("HTTP/1.1 200"));
        assert!(get(addr, "/app.js", Some(&cookie)).contains("text/javascript"));
        assert!(get(addr, "/app.js", None).starts_with("HTTP/1.1 401"));
    }

    #[test]
    fn host_ajeno_se_rechaza() {
        let (server, _rx) = start();
        let r = raw(server.addr(), "GET /?t=tok HTTP/1.1\r\nHost: evil.test\r\n\r\n");
        assert!(r.starts_with("HTTP/1.1 421"));
        assert_eq!(server.devices(), 0);
    }

    #[test]
    fn estado_por_long_poll() {
        let (server, _rx) = start();
        let addr = server.addr();
        let cookie = cookie_of(&get(addr, "/?t=tok", None));
        server.publish(Snapshot {
            agents: vec![AgentInfo {
                id: "k1".into(),
                session: "api".into(),
                ..Default::default()
            }],
            guards: Vec::new(),
        });
        let r = get(addr, "/api/state?since=0", Some(&cookie));
        assert!(r.contains("\"v\":1") && r.contains("\"api\""), "{r}");
        // Con since=1 espera; un cambio lo despierta.
        let cookie2 = cookie.clone();
        let waiter = std::thread::spawn(move || get(addr, "/api/state?since=1", Some(&cookie2)));
        std::thread::sleep(Duration::from_millis(200));
        server.publish(Snapshot::default());
        let r = waiter.join().unwrap();
        assert!(r.contains("\"v\":2"), "{r}");
        // Publicar lo mismo no cambia la versión.
        server.publish(Snapshot::default());
        assert!(get(addr, "/api/state?since=0", Some(&cookie)).contains("\"v\":2"));
    }

    #[test]
    fn acciones_validadas_y_con_cabecera() {
        let (server, rx) = start();
        let addr = server.addr();
        let cookie = cookie_of(&get(addr, "/?t=tok", None));
        server.publish(Snapshot {
            agents: vec![AgentInfo {
                id: "k1".into(),
                can_answer: true,
                ..Default::default()
            }],
            guards: Vec::new(),
        });
        let body = r#"{"kind":"permission","id":"k1","allow":true}"#;
        assert!(
            post(addr, &cookie, body, false).starts_with("HTTP/1.1 403"),
            "sin X-Kuntur"
        );
        assert!(post(addr, &cookie, body, true).starts_with("HTTP/1.1 200"));
        assert_eq!(
            rx.recv_timeout(Duration::from_secs(2)).unwrap(),
            Action::Permission {
                id: "k1".into(),
                allow: true
            }
        );
        let stale = r#"{"kind":"send","id":"k1","text":"hola"}"#;
        assert!(post(addr, &cookie, stale, true).starts_with("HTTP/1.1 409"));
        assert!(post(addr, "otra", body, true).starts_with("HTTP/1.1 401"));
        let big = format!(r#"{{"kind":"send","id":"k1","text":"{}"}}"#, "x".repeat(5000));
        assert!(post(addr, &cookie, &big, true).starts_with("HTTP/1.1 413"));
    }

    #[test]
    fn nuevo_codigo_y_desconectar() {
        let (server, _rx) = start();
        let addr = server.addr();
        let cookie = cookie_of(&get(addr, "/?t=tok", None));
        server.new_pairing().unwrap();
        assert!(server.pairing_url().is_some());
        server.revoke_all();
        assert!(get(addr, "/", Some(&cookie)).starts_with("HTTP/1.1 401"));
    }

    #[test]
    fn soltar_el_servidor_lo_detiene() {
        let (server, _rx) = start();
        let addr = server.addr();
        drop(server);
        // Ya no acepta (o cierra enseguida sin responder).
        match TcpStream::connect_timeout(&addr, Duration::from_millis(300)) {
            Err(_) => {}
            Ok(mut s) => {
                let _ = s.write_all(b"GET / HTTP/1.1\r\n\r\n");
                let mut out = String::new();
                let _ = s.read_to_string(&mut out);
                assert!(out.is_empty());
            }
        }
    }
}

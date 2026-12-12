//! Servidor web local para probar páginas, como Live Server: sirve una carpeta en
//! `http://127.0.0.1:<puerto>/` y recarga el navegador (o la vista previa) cuando cambia un archivo.
//!
//! Sin dependencias pesadas: `std::net` con un hilo por conexión (es para una persona probando su
//! página) y `notify` para vigilar la carpeta.
//!
//! Seguridad: escucha solo en `127.0.0.1`, rechaza `Host` ajenos (contra *DNS rebinding*), no sale
//! de la carpeta servida (ni con `..` ni con enlaces simbólicos) y no sirve archivos ocultos
//! (`.env`, `.git`…).

mod http;
mod mime;
mod reload;
mod resolve;

use std::io;
use std::net::{Ipv4Addr, SocketAddr, TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread::JoinHandle;

use notify::RecommendedWatcher;

use crate::reload::Reload;

/// Puertos que se prueban primero (los de Live Server); si todos están ocupados, uno libre.
const PREFERRED_PORTS: std::ops::RangeInclusive<u16> = 5500..=5599;

#[derive(Debug, thiserror::Error)]
pub enum ServeError {
    #[error("no es una carpeta: {}", .0.display())]
    NotADirectory(PathBuf),
    #[error("no se pudo abrir la carpeta {}: {source}", path.display())]
    Root { path: PathBuf, source: io::Error },
    #[error("no se pudo abrir un puerto en 127.0.0.1: {0}")]
    Bind(io::Error),
}

/// Lo que comparten el hilo que acepta conexiones, los que las atienden y el vigilante.
#[derive(Debug)]
struct Shared {
    /// Carpeta servida, canónica (para comparar con `starts_with`).
    root: PathBuf,
    port: u16,
    stop: AtomicBool,
    reload: Reload,
}

/// Un servidor en marcha. Se detiene al soltarlo.
#[derive(Debug)]
pub struct WebServer {
    shared: Arc<Shared>,
    accept: Option<JoinHandle<()>>,
    /// Vigila la carpeta para la recarga automática (`None` si no se pudo: sirve igual).
    _watcher: Option<RecommendedWatcher>,
}

impl WebServer {
    /// Empieza a servir `root`.
    pub fn start(root: &Path) -> Result<Self, ServeError> {
        if !root.is_dir() {
            return Err(ServeError::NotADirectory(root.to_path_buf()));
        }
        let canonical = root.canonicalize().map_err(|source| ServeError::Root {
            path: root.to_path_buf(),
            source,
        })?;
        let listener = bind()?;
        let port = listener.local_addr().map_err(ServeError::Bind)?.port();
        let shared = Arc::new(Shared {
            root: canonical,
            port,
            stop: AtomicBool::new(false),
            reload: Reload::default(),
        });
        let watcher = reload::watch(&shared.root, Arc::clone(&shared)).ok();
        let accept = {
            let shared = Arc::clone(&shared);
            std::thread::Builder::new()
                .name(format!("kuntur-serve:{port}"))
                .spawn(move || accept_loop(&listener, &shared))
                .map_err(ServeError::Bind)?
        };
        Ok(Self {
            shared,
            accept: Some(accept),
            _watcher: watcher,
        })
    }

    /// `http://127.0.0.1:<puerto>/`
    pub fn url(&self) -> String {
        format!("http://127.0.0.1:{}/", self.shared.port)
    }

    pub fn port(&self) -> u16 {
        self.shared.port
    }

    /// Carpeta servida (canónica).
    pub fn root(&self) -> &Path {
        &self.shared.root
    }

    /// ¿Sirve esta carpeta? (Compara rutas canónicas: `C:\web` y `c:\WEB\` son la misma.)
    pub fn serves(&self, dir: &Path) -> bool {
        dir.canonicalize().is_ok_and(|d| d == self.shared.root)
    }
}

impl Drop for WebServer {
    fn drop(&mut self) {
        self.shared.stop.store(true, Ordering::SeqCst);
        self.shared.reload.wake_all();
        // Despierta el `accept` bloqueado con una conexión propia.
        let _ = TcpStream::connect((Ipv4Addr::LOCALHOST, self.shared.port));
        if let Some(h) = self.accept.take() {
            let _ = h.join();
        }
    }
}

fn bind() -> Result<TcpListener, ServeError> {
    for port in PREFERRED_PORTS {
        if let Ok(l) = TcpListener::bind(SocketAddr::from((Ipv4Addr::LOCALHOST, port))) {
            return Ok(l);
        }
    }
    TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).map_err(ServeError::Bind)
}

fn accept_loop(listener: &TcpListener, shared: &Arc<Shared>) {
    for stream in listener.incoming() {
        if shared.stop.load(Ordering::SeqCst) {
            break;
        }
        let Ok(stream) = stream else {
            continue;
        };
        let shared = Arc::clone(shared);
        // Si no se puede crear el hilo, la conexión se cierra al soltarla: el navegador reintenta.
        let _ = std::thread::Builder::new()
            .name("kuntur-serve-conn".into())
            .spawn(move || http::handle(stream, &shared));
    }
}

#[cfg(test)]
mod tests {
    use std::io::{Read, Write};
    use std::time::Duration;

    use super::*;

    fn get(port: u16, path: &str, host: &str) -> String {
        let mut s = TcpStream::connect((Ipv4Addr::LOCALHOST, port)).unwrap();
        s.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
        write!(s, "GET {path} HTTP/1.1\r\nHost: {host}\r\n\r\n").unwrap();
        let mut out = String::new();
        s.read_to_string(&mut out).unwrap();
        out
    }

    #[test]
    fn sirve_index_inyecta_recarga_y_protege() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("index.html"), "<html><body>Hola</body></html>").unwrap();
        std::fs::write(dir.path().join("estilo.css"), "body{}").unwrap();
        std::fs::write(dir.path().join(".env"), "SECRETO=1").unwrap();
        std::fs::create_dir(dir.path().join("sub")).unwrap();
        let server = WebServer::start(dir.path()).unwrap();
        let port = server.port();
        let host = format!("127.0.0.1:{port}");
        assert!(server.url().starts_with("http://127.0.0.1:"));
        assert!(server.serves(dir.path()));

        let index = get(port, "/", &host);
        assert!(index.starts_with("HTTP/1.1 200"), "{index}");
        assert!(index.contains("text/html"));
        assert!(index.contains("Hola"));
        assert!(index.contains("/__kuntur/reload"), "falta el script de recarga");

        let css = get(port, "/estilo.css?v=2", &host);
        assert!(css.starts_with("HTTP/1.1 200"), "{css}");
        assert!(css.contains("text/css"));
        assert!(!css.contains("__kuntur"));

        assert!(get(port, "/.env", &host).starts_with("HTTP/1.1 404"));
        assert!(get(port, "/../../Windows/win.ini", &host).starts_with("HTTP/1.1 404"));
        assert!(get(port, "/no-existe.html", &host).starts_with("HTTP/1.1 404"));
        assert!(get(port, "/sub", &host).starts_with("HTTP/1.1 301"));
        assert!(get(port, "/sub/", &host).starts_with("HTTP/1.1 200"));
        assert!(get(port, "/", "evil.example.com").starts_with("HTTP/1.1 403"));
        drop(server);
    }

    #[test]
    fn avisa_recarga_al_cambiar_un_archivo() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("index.html"), "<p>1</p>").unwrap();
        let server = WebServer::start(dir.path()).unwrap();
        let mut s = TcpStream::connect((Ipv4Addr::LOCALHOST, server.port())).unwrap();
        s.set_read_timeout(Some(Duration::from_secs(10))).unwrap();
        write!(
            s,
            "GET /__kuntur/reload HTTP/1.1\r\nHost: localhost:{}\r\n\r\n",
            server.port()
        )
        .unwrap();
        // Espera las cabeceras antes de tocar el archivo.
        let mut buf = [0u8; 512];
        let n = s.read(&mut buf).unwrap();
        assert!(String::from_utf8_lossy(&buf[..n]).contains("text/event-stream"));
        std::thread::sleep(Duration::from_millis(200));
        std::fs::write(dir.path().join("index.html"), "<p>2</p>").unwrap();
        let mut out = String::new();
        let _ = s.read_to_string(&mut out);
        assert!(out.contains("data: reload"), "{out}");
    }
}

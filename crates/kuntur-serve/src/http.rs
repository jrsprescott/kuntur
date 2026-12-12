//! Una conexión: lee la petición, responde y cierra (`Connection: close`; para probar una página
//! en la misma PC no hace falta más).

use std::fmt::Write as _;
use std::fs::File;
use std::io::{self, BufRead, BufReader, Read, Write};
use std::net::TcpStream;
use std::path::Path;
use std::time::Duration;

use crate::Shared;
use crate::mime::{content_type, is_html};
use crate::reload::{RELOAD_PATH, Wait, inject};
use crate::resolve::{Target, path_only, resolve};

/// Cabeceras de la petición: como mucho esto (las de un navegador ocupan 1–2 KB).
const MAX_HEADER_BYTES: u64 = 16 * 1024;
/// Una página HTML a la que se le agrega el guion se lee entera en memoria: hasta este tamaño.
const MAX_INJECT_BYTES: u64 = 20 * 1024 * 1024;

#[derive(Debug, PartialEq, Eq)]
struct Request {
    method: String,
    target: String,
    host: Option<String>,
}

/// Lee la línea de petición y la cabecera `Host`. `None` si no parece HTTP.
fn read_request(reader: &mut impl BufRead) -> Option<Request> {
    let mut limited = reader.take(MAX_HEADER_BYTES);
    let mut line = String::new();
    limited.read_line(&mut line).ok()?;
    let mut parts = line.split_whitespace();
    let method = parts.next()?.to_string();
    let target = parts.next()?.to_string();
    parts.next().filter(|v| v.starts_with("HTTP/"))?;
    let mut host = None;
    loop {
        line.clear();
        if limited.read_line(&mut line).ok()? == 0 {
            return None;
        }
        let header = line.trim_end();
        if header.is_empty() {
            break;
        }
        if let Some((name, value)) = header.split_once(':')
            && name.trim().eq_ignore_ascii_case("host")
        {
            host = Some(value.trim().to_string());
        }
    }
    Some(Request { method, target, host })
}

/// ¿El `Host` es esta PC? Otro nombre que resuelva a `127.0.0.1` (*DNS rebinding*) no entra.
fn local_host(host: Option<&str>) -> bool {
    let Some(host) = host else {
        // HTTP/1.0 sin `Host`: solo puede venir de esta PC (escuchamos en 127.0.0.1).
        return true;
    };
    let name = if let Some(v6) = host.strip_prefix('[') {
        v6.split_once(']').map_or(v6, |(h, _)| h)
    } else {
        host.rsplit_once(':').map_or(host, |(h, _)| h)
    };
    let name = name.to_ascii_lowercase();
    name == "localhost" || name == "127.0.0.1" || name == "::1"
}

pub(crate) fn handle(stream: TcpStream, shared: &Shared) {
    let _ = stream.set_read_timeout(Some(Duration::from_secs(10)));
    let _ = stream.set_write_timeout(Some(Duration::from_secs(30)));
    let Ok(read_half) = stream.try_clone() else {
        return;
    };
    let mut reader = BufReader::new(read_half);
    let mut out = stream;
    let Some(req) = read_request(&mut reader) else {
        let _ = respond_text(&mut out, "400 Bad Request", "Petición no válida", true);
        return;
    };
    let _ = serve(&mut out, &req, shared);
}

fn serve(out: &mut TcpStream, req: &Request, shared: &Shared) -> io::Result<()> {
    let head_only = match req.method.as_str() {
        "GET" => false,
        "HEAD" => true,
        _ => return respond_text(out, "405 Method Not Allowed", "Solo GET y HEAD", false),
    };
    if !local_host(req.host.as_deref()) {
        return respond_text(out, "403 Forbidden", "Solo desde esta PC", head_only);
    }
    if path_only(&req.target) == RELOAD_PATH {
        return reload_events(out, shared);
    }
    match resolve(&shared.root, &req.target) {
        Target::File(path) => send_file(out, &path, head_only),
        Target::Listing(dir) => {
            let page = listing(&shared.root, &dir);
            respond(out, "200 OK", "text/html; charset=utf-8", page.as_bytes(), head_only)
        }
        Target::AddSlash(location) => {
            let head = format!(
                "HTTP/1.1 301 Moved Permanently\r\nLocation: {location}\r\nContent-Length: 0\r\n\
                 Connection: close\r\n\r\n"
            );
            out.write_all(head.as_bytes())
        }
        Target::NotFound => respond_text(out, "404 Not Found", "No encontrado", head_only),
    }
}

fn head(status: &str, kind: &str, len: u64) -> String {
    format!(
        "HTTP/1.1 {status}\r\nContent-Type: {kind}\r\nContent-Length: {len}\r\n\
         Cache-Control: no-store\r\nX-Content-Type-Options: nosniff\r\nConnection: close\r\n\r\n"
    )
}

fn respond(out: &mut impl Write, status: &str, kind: &str, body: &[u8], head_only: bool) -> io::Result<()> {
    out.write_all(head(status, kind, body.len() as u64).as_bytes())?;
    if !head_only {
        out.write_all(body)?;
    }
    out.flush()
}

fn respond_text(out: &mut impl Write, status: &str, text: &str, head_only: bool) -> io::Result<()> {
    respond(out, status, "text/plain; charset=utf-8", text.as_bytes(), head_only)
}

fn send_file(out: &mut impl Write, path: &Path, head_only: bool) -> io::Result<()> {
    let Ok(mut file) = File::open(path) else {
        return respond_text(out, "404 Not Found", "No encontrado", head_only);
    };
    let len = file.metadata()?.len();
    let kind = content_type(path);
    if is_html(path) && len <= MAX_INJECT_BYTES {
        let mut bytes = Vec::new();
        file.read_to_end(&mut bytes)?;
        let html = inject(&String::from_utf8_lossy(&bytes));
        return respond(out, "200 OK", kind, html.as_bytes(), head_only);
    }
    out.write_all(head("200 OK", kind, len).as_bytes())?;
    if !head_only {
        io::copy(&mut file, out)?;
    }
    out.flush()
}

/// *Server-Sent Events*: un `reload` cuando cambia la carpeta (y la página se recarga sola).
fn reload_events(out: &mut impl Write, shared: &Shared) -> io::Result<()> {
    out.write_all(
        b"HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nCache-Control: no-store\r\n\
          Connection: close\r\n\r\n",
    )?;
    out.flush()?;
    let seen = shared.reload.current();
    loop {
        match shared.reload.wait(shared, seen) {
            Wait::Changed => {
                out.write_all(b"data: reload\n\n")?;
                return out.flush();
            }
            // Si la página se cerró, escribir falla y el hilo termina.
            Wait::Timeout => {
                out.write_all(b": ping\n\n")?;
                out.flush()?;
            }
            Wait::Stopped => return Ok(()),
        }
    }
}

/// Escapa texto para HTML.
fn escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            c => out.push(c),
        }
    }
    out
}

/// Codifica un nombre para usarlo en un enlace (`mi web` → `mi%20web`).
fn encode(name: &str) -> String {
    let mut out = String::with_capacity(name.len());
    for b in name.bytes() {
        if b.is_ascii_alphanumeric() || b"-._~".contains(&b) {
            out.push(char::from(b));
        } else {
            let _ = write!(out, "%{b:02X}");
        }
    }
    out
}

/// Página con el contenido de una carpeta sin `index.html` (carpetas primero, ocultos fuera).
fn listing(root: &Path, dir: &Path) -> String {
    let mut entries: Vec<(bool, String)> = std::fs::read_dir(dir)
        .map(|rd| {
            rd.flatten()
                .filter_map(|e| {
                    let name = e.file_name().to_str()?.to_string();
                    (!name.starts_with('.')).then(|| (!e.path().is_dir(), name))
                })
                .collect()
        })
        .unwrap_or_default();
    entries.sort_by(|a, b| a.0.cmp(&b.0).then_with(|| a.1.to_lowercase().cmp(&b.1.to_lowercase())));
    let shown = dir
        .strip_prefix(root)
        .map_or_else(|_| String::new(), |p| p.display().to_string());
    let title = escape(&format!("/{}", shown.replace('\\', "/")));
    let mut page = format!(
        "<!DOCTYPE html><html lang=\"es\"><head><meta charset=\"utf-8\"><title>{title}</title>\
         <style>body{{font:15px system-ui,sans-serif;margin:2rem;color:#222}}\
         a{{text-decoration:none;color:#0b63c5}}li{{margin:.2rem 0}}</style></head><body>\
         <h1>{title}</h1><ul>"
    );
    if dir != root {
        page.push_str("<li><a href=\"../\">../</a></li>");
    }
    for (is_file, name) in &entries {
        let slash = if *is_file { "" } else { "/" };
        let _ = write!(
            page,
            "<li><a href=\"{}{slash}\">{}{slash}</a></li>",
            encode(name),
            escape(name)
        );
    }
    page.push_str("</ul></body></html>");
    page
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lee_la_peticion() {
        let raw = "GET /a.html?x=1 HTTP/1.1\r\nhost: localhost:5500\r\nAccept: */*\r\n\r\n";
        let req = read_request(&mut raw.as_bytes()).unwrap();
        assert_eq!(req.method, "GET");
        assert_eq!(req.target, "/a.html?x=1");
        assert_eq!(req.host.as_deref(), Some("localhost:5500"));
        assert_eq!(read_request(&mut "basura\r\n\r\n".as_bytes()), None);
        assert_eq!(read_request(&mut "GET / HTTP/1.1\r\nHost: x".as_bytes()), None);
    }

    #[test]
    fn solo_host_local() {
        assert!(local_host(Some("127.0.0.1:5500")));
        assert!(local_host(Some("LOCALHOST:5500")));
        assert!(local_host(Some("[::1]:5500")));
        assert!(local_host(None));
        assert!(!local_host(Some("evil.example.com")));
        assert!(!local_host(Some("127.0.0.1.evil.com:5500")));
    }

    #[test]
    fn listado_escapa_y_codifica() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().canonicalize().unwrap();
        std::fs::write(root.join("a &b.html"), "").unwrap();
        std::fs::write(root.join(".secreto"), "").unwrap();
        std::fs::create_dir(root.join("css")).unwrap();
        let page = listing(&root, &root);
        assert!(page.contains("href=\"css/\""));
        assert!(page.contains("href=\"a%20%26b.html\">a &amp;b.html<"));
        assert!(!page.contains("secreto"));
        assert!(
            page.find("css/").unwrap() < page.find("a%20").unwrap(),
            "carpetas primero"
        );
        // `<` y `>` no caben en un nombre de Windows, pero sí en Linux.
        assert_eq!(escape("<a href='x'>\"&"), "&lt;a href=&#39;x&#39;&gt;&quot;&amp;");
    }
}

//! Lo mínimo de HTTP/1.1: leer la petición (con límites de tamaño) y escribir la respuesta con las
//! cabeceras de seguridad. Una petición por conexión (`Connection: close`).

use std::io::{BufRead, Read};

/// Cabeceras de la petición: como mucho esto.
pub const MAX_HEAD: u64 = 8 * 1024;
/// Cuerpo de un POST: como mucho esto (una acción ocupa menos de 1 KB).
pub const MAX_BODY: usize = 4 * 1024;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Request {
    pub method: String,
    pub path: String,
    pub query: Option<String>,
    pub host: Option<String>,
    pub origin: Option<String>,
    pub cookie: Option<String>,
    pub content_type: Option<String>,
    pub content_length: usize,
    /// Cabecera `X-Kuntur: 1` (los POST la exigen: un formulario de otra página no puede ponerla).
    pub x_kuntur: bool,
}

#[derive(Debug, PartialEq, Eq)]
pub enum ReadError {
    /// No parece HTTP.
    Bad,
    TooLarge,
}

/// Lee la línea de petición y las cabeceras que importan.
pub fn read_head(reader: &mut impl BufRead) -> Result<Request, ReadError> {
    let mut limited = reader.take(MAX_HEAD);
    let mut line = String::new();
    limited.read_line(&mut line).map_err(|_| ReadError::Bad)?;
    let mut parts = line.split_whitespace();
    let method = parts.next().ok_or(ReadError::Bad)?.to_string();
    let target = parts.next().ok_or(ReadError::Bad)?;
    if !parts.next().is_some_and(|v| v.starts_with("HTTP/1.")) {
        return Err(ReadError::Bad);
    }
    let (path, query) = match target.split_once('?') {
        Some((p, q)) => (p.to_string(), Some(q.to_string())),
        None => (target.to_string(), None),
    };
    let mut req = Request {
        method,
        path,
        query,
        ..Default::default()
    };
    loop {
        line.clear();
        let n = limited.read_line(&mut line).map_err(|_| ReadError::Bad)?;
        if n == 0 {
            // Se cortó antes de la línea vacía: o es muy grande o la conexión se cerró.
            return Err(if limited.limit() == 0 {
                ReadError::TooLarge
            } else {
                ReadError::Bad
            });
        }
        let header = line.trim_end();
        if header.is_empty() {
            break;
        }
        let Some((name, value)) = header.split_once(':') else {
            continue;
        };
        let value = value.trim().to_string();
        match name.trim().to_ascii_lowercase().as_str() {
            "host" => req.host = Some(value),
            "origin" => req.origin = Some(value),
            "cookie" => req.cookie = Some(value),
            "content-type" => req.content_type = Some(value),
            "content-length" => req.content_length = value.parse().map_err(|_| ReadError::Bad)?,
            "x-kuntur" => req.x_kuntur = value == "1",
            _ => {}
        }
    }
    Ok(req)
}

/// Lee el cuerpo (ya comprobado su largo).
pub fn read_body(reader: &mut impl Read, len: usize) -> Result<Vec<u8>, ReadError> {
    if len > MAX_BODY {
        return Err(ReadError::TooLarge);
    }
    let mut body = vec![0u8; len];
    reader.read_exact(&mut body).map_err(|_| ReadError::Bad)?;
    Ok(body)
}

/// Valor de un parámetro de la consulta (`t=…`). Los tokens son hexadecimales: sin decodificar `%`.
pub fn query_param<'a>(query: Option<&'a str>, name: &str) -> Option<&'a str> {
    query?.split('&').find_map(|kv| {
        let (k, v) = kv.split_once('=')?;
        (k == name).then_some(v)
    })
}

/// ¿El `Host` es exactamente la dirección donde escuchamos? (contra *DNS rebinding*).
pub fn host_ok(host: Option<&str>, expected: &str) -> bool {
    host.is_some_and(|h| h.trim().eq_ignore_ascii_case(expected))
}

/// ¿El `Origin` (si viene) es esta misma página?
pub fn origin_ok(origin: Option<&str>, expected_host: &str) -> bool {
    match origin {
        None => true,
        Some(o) => o
            .trim()
            .strip_prefix("http://")
            .is_some_and(|h| h.eq_ignore_ascii_case(expected_host)),
    }
}

/// Una respuesta lista para escribir.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Response {
    pub status: &'static str,
    pub content_type: &'static str,
    pub body: Vec<u8>,
    pub headers: Vec<(&'static str, String)>,
}

/// Política de contenido de la página: solo sus propios recursos, sin marcos ni formularios.
const CSP: &str = "default-src 'none'; script-src 'self'; style-src 'unsafe-inline'; connect-src 'self'; \
                   img-src 'self' data:; base-uri 'none'; form-action 'none'; frame-ancestors 'none'";

impl Response {
    pub fn new(status: &'static str, content_type: &'static str, body: impl Into<Vec<u8>>) -> Self {
        Self {
            status,
            content_type,
            body: body.into(),
            headers: Vec::new(),
        }
    }

    pub fn text(status: &'static str, body: &str) -> Self {
        Self::new(status, "text/plain; charset=utf-8", body.as_bytes())
    }

    pub fn json(status: &'static str, body: impl Into<Vec<u8>>) -> Self {
        Self::new(status, "application/json; charset=utf-8", body)
    }

    #[must_use]
    pub fn with_header(mut self, name: &'static str, value: String) -> Self {
        self.headers.push((name, value));
        self
    }

    /// Bytes de la respuesta con las cabeceras de seguridad.
    pub fn to_bytes(&self) -> Vec<u8> {
        let mut head = format!(
            "HTTP/1.1 {}\r\nContent-Type: {}\r\nContent-Length: {}\r\nConnection: close\r\n\
             Cache-Control: no-store\r\nX-Content-Type-Options: nosniff\r\nReferrer-Policy: no-referrer\r\n\
             X-Frame-Options: DENY\r\nContent-Security-Policy: {CSP}\r\n",
            self.status,
            self.content_type,
            self.body.len()
        );
        for (name, value) in &self.headers {
            head.push_str(name);
            head.push_str(": ");
            head.push_str(value);
            head.push_str("\r\n");
        }
        head.push_str("\r\n");
        let mut out = head.into_bytes();
        out.extend_from_slice(&self.body);
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(raw: &str) -> Result<Request, ReadError> {
        read_head(&mut std::io::Cursor::new(raw.as_bytes().to_vec()))
    }

    #[test]
    fn lee_metodo_ruta_consulta_y_cabeceras() {
        let r = read("GET /?t=abc HTTP/1.1\r\nHost: 192.168.1.5:8765\r\nCookie: kuntur_movil=x\r\nX-Kuntur: 1\r\n\r\n")
            .unwrap();
        assert_eq!(r.method, "GET");
        assert_eq!(r.path, "/");
        assert_eq!(query_param(r.query.as_deref(), "t"), Some("abc"));
        assert_eq!(r.host.as_deref(), Some("192.168.1.5:8765"));
        assert_eq!(r.cookie.as_deref(), Some("kuntur_movil=x"));
        assert!(r.x_kuntur);
    }

    #[test]
    fn cabeceras_sin_distinguir_mayusculas() {
        let r =
            read("POST /api/action HTTP/1.1\r\nCONTENT-LENGTH: 12\r\ncontent-type: application/json\r\n\r\n").unwrap();
        assert_eq!(r.content_length, 12);
        assert_eq!(r.content_type.as_deref(), Some("application/json"));
        assert!(!r.x_kuntur);
    }

    #[test]
    fn no_http_es_invalido() {
        assert_eq!(read("hola\r\n\r\n"), Err(ReadError::Bad));
        assert_eq!(read("GET / SSH-2.0\r\n\r\n"), Err(ReadError::Bad));
        assert_eq!(read("GET / HTTP/1.1\r\nContent-Length: x\r\n\r\n"), Err(ReadError::Bad));
        assert_eq!(
            read("GET / HTTP/1.1\r\nHost: a\r\n"),
            Err(ReadError::Bad),
            "sin línea vacía"
        );
    }

    #[test]
    fn cabeceras_demasiado_grandes() {
        let big = format!("GET / HTTP/1.1\r\nX-Relleno: {}\r\n\r\n", "a".repeat(9000));
        assert_eq!(read(&big), Err(ReadError::TooLarge));
    }

    #[test]
    fn cuerpo_con_limite() {
        let mut c = std::io::Cursor::new(b"{\"a\":1}".to_vec());
        assert_eq!(read_body(&mut c, 7).unwrap(), b"{\"a\":1}");
        let mut c = std::io::Cursor::new(Vec::new());
        assert_eq!(read_body(&mut c, MAX_BODY + 1), Err(ReadError::TooLarge));
        let mut c = std::io::Cursor::new(b"ab".to_vec());
        assert_eq!(read_body(&mut c, 5), Err(ReadError::Bad), "cuerpo incompleto");
    }

    #[test]
    fn parametros_de_consulta() {
        assert_eq!(query_param(Some("a=1&since=7"), "since"), Some("7"));
        assert_eq!(query_param(Some("since"), "since"), None);
        assert_eq!(query_param(None, "t"), None);
    }

    #[test]
    fn host_exacto() {
        assert!(host_ok(Some("192.168.1.5:8765"), "192.168.1.5:8765"));
        assert!(!host_ok(Some("evil.test:8765"), "192.168.1.5:8765"));
        assert!(!host_ok(Some("192.168.1.5"), "192.168.1.5:8765"));
        assert!(!host_ok(None, "192.168.1.5:8765"));
    }

    #[test]
    fn origin_de_la_misma_pagina() {
        assert!(origin_ok(None, "10.0.0.2:8765"));
        assert!(origin_ok(Some("http://10.0.0.2:8765"), "10.0.0.2:8765"));
        assert!(!origin_ok(Some("http://evil.test"), "10.0.0.2:8765"));
        assert!(!origin_ok(Some("null"), "10.0.0.2:8765"));
    }

    #[test]
    fn respuesta_con_cabeceras_de_seguridad() {
        let r = Response::text("200 OK", "hola").with_header("Set-Cookie", "a=b".into());
        let text = String::from_utf8(r.to_bytes()).unwrap();
        assert!(text.starts_with("HTTP/1.1 200 OK\r\n"));
        assert!(text.contains("Content-Length: 4\r\n"));
        assert!(text.contains("Cache-Control: no-store"));
        assert!(text.contains("Referrer-Policy: no-referrer"));
        assert!(text.contains("frame-ancestors 'none'"));
        assert!(text.contains("Set-Cookie: a=b\r\n"));
        assert!(text.ends_with("\r\n\r\nhola"));
    }
}

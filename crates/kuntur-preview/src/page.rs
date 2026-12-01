//! Páginas web en la vista previa: qué direcciones se abren dentro de Kuntur (los servidores de
//! desarrollo de esta misma PC) y cómo se muestran en la pestaña y en la barra de dirección.

use std::net::Ipv4Addr;

/// Quita `prefix` del comienzo sin distinguir mayúsculas (`HTTP://` también vale).
fn strip_prefix_ignore_case<'url>(text: &'url str, prefix: &str) -> Option<&'url str> {
    let head = text.get(..prefix.len())?;
    head.eq_ignore_ascii_case(prefix).then(|| &text[prefix.len()..])
}

/// `http(s)://autoridad/resto` → (autoridad, resto). `None` si no es `http` ni `https`.
fn split(url: &str) -> Option<(&str, &str)> {
    let rest = strip_prefix_ignore_case(url, "http://").or_else(|| strip_prefix_ignore_case(url, "https://"))?;
    let end = rest.find(['/', '?', '#']).unwrap_or(rest.len());
    Some(rest.split_at(end))
}

/// Nombre del equipo de la autoridad, sin usuario, puerto ni corchetes de IPv6.
fn host(authority: &str) -> &str {
    let authority = authority.rsplit_once('@').map_or(authority, |(_, host)| host);
    if let Some(v6) = authority.strip_prefix('[') {
        return v6.split_once(']').map_or(v6, |(host, _)| host);
    }
    authority.split_once(':').map_or(authority, |(host, _)| host)
}

/// ¿Es una página de esta misma PC (`localhost`, `127.x.x.x`, `[::1]`, `0.0.0.0`)? Con Ctrl+clic
/// esas se abren en la vista previa; las de internet, en el navegador.
pub fn is_local_url(url: &str) -> bool {
    let Some((authority, _)) = split(url) else {
        return false;
    };
    let host = host(authority).to_ascii_lowercase();
    host == "localhost"
        || host.ends_with(".localhost")
        || host == "::1"
        || host == "0.0.0.0"
        || host.parse::<Ipv4Addr>().is_ok_and(|ip| ip.is_loopback())
}

/// Texto corto de la dirección para la pestaña y la barra: sin `http://` ni la barra final.
pub fn page_label(url: &str) -> String {
    match split(url) {
        Some((authority, rest)) => format!("{authority}{}", rest.trim_end_matches('/')),
        None => url.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn las_paginas_de_esta_pc_son_locales() {
        for url in [
            "http://localhost:3000",
            "http://localhost:3000/encuesta?x=1",
            "https://LOCALHOST/",
            "HTTP://127.0.0.1:8080",
            "http://127.1.2.3",
            "http://[::1]:5173/",
            "http://0.0.0.0:8000",
            "http://app.localhost:3000",
            "http://usuario@localhost:3000",
        ] {
            assert!(is_local_url(url), "{url} debería ser local");
        }
    }

    #[test]
    fn las_paginas_de_internet_no_son_locales() {
        for url in [
            "https://aivote.tech",
            "https://localhost.example.com",
            "http://192.168.1.10:3000",
            "http://localhost@evil.com",
            "file:///C:/a.html",
            "localhost:3000",
            "",
        ] {
            assert!(!is_local_url(url), "{url} no debería ser local");
        }
    }

    #[test]
    fn etiqueta_sin_esquema_ni_barra_final() {
        assert_eq!(page_label("http://localhost:3000/"), "localhost:3000");
        assert_eq!(page_label("https://localhost:3000/a/b/"), "localhost:3000/a/b");
        assert_eq!(page_label("http://localhost:3000?q=1"), "localhost:3000?q=1");
        assert_eq!(page_label("file:///C:/a.html"), "file:///C:/a.html");
    }
}

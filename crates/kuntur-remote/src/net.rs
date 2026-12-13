//! La IP de la red local: la que el sistema usaría para salir (sin mandar nada) y solo si es
//! privada (RFC 1918). Nunca se escucha en `0.0.0.0` ni en una IP pública.

use std::net::{IpAddr, Ipv4Addr, UdpSocket};

/// ¿Es una IPv4 privada de red local? (10/8, 172.16/12, 192.168/16).
pub fn is_lan(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(v4) => v4.is_private(),
        IpAddr::V6(_) => false,
    }
}

/// IP local con la que se sale a la red (un `connect` UDP elige la ruta sin enviar paquetes).
/// `None` sin red o si no es privada.
pub fn lan_ip() -> Option<IpAddr> {
    let socket = UdpSocket::bind((Ipv4Addr::UNSPECIFIED, 0)).ok()?;
    socket.connect((Ipv4Addr::new(192, 0, 2, 1), 9)).ok()?;
    let ip = socket.local_addr().ok()?.ip();
    is_lan(ip).then_some(ip)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn solo_redes_privadas() {
        assert!(is_lan(IpAddr::from([192, 168, 1, 20])));
        assert!(is_lan(IpAddr::from([10, 1, 2, 3])));
        assert!(is_lan(IpAddr::from([172, 16, 0, 1])));
        assert!(is_lan(IpAddr::from([172, 31, 255, 1])));
        assert!(!is_lan(IpAddr::from([172, 32, 0, 1])));
        assert!(!is_lan(IpAddr::from([8, 8, 8, 8])));
        assert!(!is_lan(IpAddr::from([127, 0, 0, 1])));
        assert!(!is_lan(IpAddr::from([0, 0, 0, 0])));
        assert!(!is_lan("::1".parse().unwrap()));
    }

    #[test]
    fn la_ip_local_si_hay_es_privada() {
        if let Some(ip) = lan_ip() {
            assert!(is_lan(ip));
        }
    }
}

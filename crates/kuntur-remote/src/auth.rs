//! Emparejamiento, cookies, límite de frecuencia y apagado por falta de uso. Lógica pura (el tiempo
//! entra como parámetro), salvo [`random_hex`].

use std::collections::{HashMap, HashSet};
use std::fmt::Write as _;
use std::net::IpAddr;
use std::time::{Duration, Instant};

/// Nombre de la cookie de sesión.
pub const COOKIE: &str = "kuntur_movil";
/// Celulares emparejados a la vez como máximo (el más viejo sale al entrar otro).
pub const MAX_DEVICES: usize = 4;
/// Intentos fallidos (token o cookie inválidos) tras los que una IP queda bloqueada.
pub const MAX_FAILURES_PER_IP: u32 = 8;
/// Intentos fallidos en total tras los que el token de emparejamiento se invalida.
pub const MAX_FAILURES_TOTAL: u32 = 30;
/// IPs que se recuerdan en el limitador (contra un barrido que llene la memoria).
const MAX_TRACKED_IPS: usize = 64;
/// Ráfaga y ritmo por IP: 30 peticiones de golpe, después una cada 2 s.
const BURST: f64 = 30.0;
const REFILL_EVERY: Duration = Duration::from_secs(2);

/// `bytes` bytes aleatorios del sistema, en hexadecimal.
pub fn random_hex(bytes: usize) -> Result<String, String> {
    let mut buf = vec![0u8; bytes];
    getrandom::fill(&mut buf).map_err(|e| e.to_string())?;
    Ok(buf.iter().fold(String::with_capacity(bytes * 2), |mut out, b| {
        let _ = write!(out, "{b:02x}");
        out
    }))
}

/// Comparación en tiempo constante (no filtra cuántos caracteres coinciden).
pub fn ct_eq(a: &str, b: &str) -> bool {
    if a.len() != b.len() {
        return false;
    }
    a.bytes().zip(b.bytes()).fold(0u8, |acc, (x, y)| acc | (x ^ y)) == 0
}

/// Valor de la cookie `name` en una cabecera `Cookie`.
pub fn cookie_value<'a>(header: &'a str, name: &str) -> Option<&'a str> {
    header.split(';').find_map(|part| {
        let (k, v) = part.trim().split_once('=')?;
        (k.trim() == name).then(|| v.trim())
    })
}

/// Cabecera `Set-Cookie` de la sesión.
pub fn set_cookie(value: &str) -> String {
    format!("{COOKIE}={value}; HttpOnly; SameSite=Strict; Path=/")
}

/// Emparejamiento: el token de un solo uso del QR y las cookies de los celulares emparejados.
#[derive(Debug, Default)]
pub struct Pairing {
    token: Option<String>,
    devices: Vec<String>,
    failures: u32,
}

impl Pairing {
    pub fn new(token: String) -> Self {
        Self {
            token: Some(token),
            ..Default::default()
        }
    }

    /// Token vigente (para armar la URL del QR); `None` si ya se usó.
    pub fn token(&self) -> Option<&str> {
        self.token.as_deref()
    }

    /// Un token nuevo para emparejar otro celular.
    pub fn renew(&mut self, token: String) {
        self.token = Some(token);
        self.failures = 0;
    }

    /// Intenta emparejar con `candidate`: si es el token vigente, lo gasta y registra `cookie`.
    pub fn pair(&mut self, candidate: &str, cookie: String) -> bool {
        let ok = self.token.as_deref().is_some_and(|t| ct_eq(t, candidate));
        if ok {
            self.token = None;
            if self.devices.len() >= MAX_DEVICES {
                self.devices.remove(0);
            }
            self.devices.push(cookie);
        } else {
            self.failed();
        }
        ok
    }

    /// Un intento fallido: demasiados y el token deja de valer.
    pub fn failed(&mut self) {
        self.failures = self.failures.saturating_add(1);
        if self.failures >= MAX_FAILURES_TOTAL {
            self.token = None;
        }
    }

    pub fn check(&self, cookie: &str) -> bool {
        // Se recorren todas (sin cortar) para no filtrar cuál coincidió.
        self.devices.iter().fold(false, |acc, d| acc | ct_eq(d, cookie))
    }

    pub fn devices(&self) -> usize {
        self.devices.len()
    }

    /// Desconecta a todos los celulares.
    pub fn revoke_all(&mut self) {
        self.devices.clear();
    }
}

#[derive(Debug, Clone, Copy)]
struct Bucket {
    tokens: f64,
    last: Instant,
}

/// Límite de frecuencia por IP y bloqueo tras intentos fallidos.
#[derive(Debug, Default)]
pub struct RateLimiter {
    buckets: HashMap<IpAddr, Bucket>,
    failures: HashMap<IpAddr, u32>,
    blocked: HashSet<IpAddr>,
}

impl RateLimiter {
    /// ¿Se atiende esta petición de `ip`?
    pub fn allow(&mut self, ip: IpAddr, now: Instant) -> bool {
        if self.blocked.contains(&ip) {
            return false;
        }
        if !self.buckets.contains_key(&ip) && self.buckets.len() >= MAX_TRACKED_IPS {
            // Se olvida la IP con el balde más lleno (la que menos pidió).
            if let Some(old) = self
                .buckets
                .iter()
                .max_by(|a, b| a.1.tokens.total_cmp(&b.1.tokens))
                .map(|(ip, _)| *ip)
            {
                self.buckets.remove(&old);
            }
        }
        let b = self.buckets.entry(ip).or_insert(Bucket {
            tokens: BURST,
            last: now,
        });
        let refill = now.saturating_duration_since(b.last).as_secs_f64() / REFILL_EVERY.as_secs_f64();
        b.tokens = (b.tokens + refill).min(BURST);
        b.last = now;
        if b.tokens >= 1.0 {
            b.tokens -= 1.0;
            true
        } else {
            false
        }
    }

    /// Un intento fallido de `ip`; devuelve si quedó bloqueada.
    pub fn fail(&mut self, ip: IpAddr) -> bool {
        if self.failures.len() >= MAX_TRACKED_IPS && !self.failures.contains_key(&ip) {
            self.failures.clear();
        }
        let n = self.failures.entry(ip).or_insert(0);
        *n += 1;
        if *n >= MAX_FAILURES_PER_IP {
            self.blocked.insert(ip);
            true
        } else {
            false
        }
    }

    pub fn is_blocked(&self, ip: IpAddr) -> bool {
        self.blocked.contains(&ip)
    }
}

/// ¿Pasaron `hours` horas sin uso desde `last`? (0 horas = nunca se apaga solo).
pub fn idle_expired(last: Instant, now: Instant, hours: u32) -> bool {
    hours > 0 && now.saturating_duration_since(last) >= Duration::from_secs(u64::from(hours) * 3600)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ip(last: u8) -> IpAddr {
        IpAddr::from([192, 168, 1, last])
    }

    #[test]
    fn tokens_aleatorios_distintos_y_en_hexadecimal() {
        let a = random_hex(16).unwrap();
        let b = random_hex(16).unwrap();
        assert_eq!(a.len(), 32);
        assert_ne!(a, b);
        assert!(a.chars().all(|c| c.is_ascii_hexdigit()));
    }

    #[test]
    fn comparacion_constante() {
        assert!(ct_eq("abc", "abc"));
        assert!(!ct_eq("abc", "abd"));
        assert!(!ct_eq("abc", "abcd"));
        assert!(ct_eq("", ""));
    }

    #[test]
    fn lee_la_cookie() {
        assert_eq!(cookie_value("a=1; kuntur_movil=xyz; b=2", COOKIE), Some("xyz"));
        assert_eq!(cookie_value("kuntur_movil_x=1", COOKIE), None);
        assert_eq!(cookie_value("", COOKIE), None);
        assert!(set_cookie("v").contains("HttpOnly"));
        assert!(set_cookie("v").contains("SameSite=Strict"));
    }

    #[test]
    fn el_token_sirve_una_sola_vez() {
        let mut p = Pairing::new("t1".into());
        assert!(p.pair("t1", "c1".into()));
        assert_eq!(p.token(), None);
        assert!(!p.pair("t1", "c2".into()), "un solo uso");
        assert!(p.check("c1"));
        assert!(!p.check("c2"));
    }

    #[test]
    fn token_equivocado_no_empareja() {
        let mut p = Pairing::new("bueno".into());
        assert!(!p.pair("malo", "c".into()));
        assert_eq!(p.devices(), 0);
        assert_eq!(p.token(), Some("bueno"));
    }

    #[test]
    fn demasiados_fallos_invalidan_el_token() {
        let mut p = Pairing::new("bueno".into());
        for _ in 0..MAX_FAILURES_TOTAL {
            p.failed();
        }
        assert_eq!(p.token(), None);
        assert!(!p.pair("bueno", "c".into()));
        p.renew("otro".into());
        assert!(p.pair("otro", "c".into()));
    }

    #[test]
    fn como_mucho_cuatro_celulares() {
        let mut p = Pairing::default();
        for i in 0..=MAX_DEVICES {
            p.renew(format!("t{i}"));
            assert!(p.pair(&format!("t{i}"), format!("c{i}")));
        }
        assert_eq!(p.devices(), MAX_DEVICES);
        assert!(!p.check("c0"), "el más viejo salió");
        assert!(p.check(&format!("c{MAX_DEVICES}")));
        p.revoke_all();
        assert!(!p.check("c1"));
    }

    #[test]
    fn limite_de_frecuencia_con_rafaga_y_recarga() {
        let mut r = RateLimiter::default();
        let t0 = Instant::now();
        let burst = 30;
        for _ in 0..burst {
            assert!(r.allow(ip(2), t0));
        }
        assert!(!r.allow(ip(2), t0), "se acabó la ráfaga");
        assert!(r.allow(ip(3), t0), "otra IP tiene su propio balde");
        assert!(r.allow(ip(2), t0 + Duration::from_secs(2)), "se recarga con el tiempo");
    }

    #[test]
    fn bloquea_tras_fallos() {
        let mut r = RateLimiter::default();
        for i in 1..MAX_FAILURES_PER_IP {
            assert!(!r.fail(ip(9)), "intento {i}");
        }
        assert!(r.fail(ip(9)));
        assert!(r.is_blocked(ip(9)));
        assert!(!r.allow(ip(9), Instant::now()));
        assert!(!r.is_blocked(ip(8)));
    }

    #[test]
    fn el_limitador_no_crece_sin_limite() {
        let mut r = RateLimiter::default();
        let now = Instant::now();
        for i in 0..200u16 {
            let [a, b] = i.to_be_bytes();
            r.allow(IpAddr::from([10, 0, a, b]), now);
        }
        assert!(r.buckets.len() <= MAX_TRACKED_IPS);
    }

    #[test]
    fn se_apaga_tras_horas_sin_uso() {
        let t0 = Instant::now();
        assert!(!idle_expired(t0, t0 + Duration::from_secs(3599), 1));
        assert!(idle_expired(t0, t0 + Duration::from_secs(3600), 1));
        assert!(!idle_expired(t0, t0 + Duration::from_secs(100_000), 0), "0 = nunca");
    }
}

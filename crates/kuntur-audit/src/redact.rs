//! Redacción de secretos (Fase 2, 2026-12): oculta claves de API, tokens, claves privadas y
//! contraseñas en textos que Kuntur muestra, exporta o le pasa a un agente (Auditoría, CSV,
//! "Enviar salida al agente", "Copiar salida").
//!
//! Lógica pura, sin expresiones regulares: se recorre el texto buscando prefijos conocidos al
//! comienzo de una palabra y se reemplaza el resto del secreto por `…[oculto]`, dejando el prefijo
//! para saber qué era (`sk-ant-…[oculto]`). Formatos:
//! - Anthropic `sk-ant-…`, `OpenAI` `sk-…` / `sk-proj-…`, GitHub `ghp_` `gho_` `ghu_` `ghs_` `ghr_`
//!   `github_pat_`, GitLab `glpat-`, AWS `AKIA…` / `ASIA…`, Slack `xoxb-` `xoxp-` `xoxa-` `xoxr-`
//!   `xoxs-` `xapp-`, Google `AIza…`, npm `npm_…`, Hugging Face `hf_…`, Stripe `sk_live_` /
//!   `rk_live_`;
//! - JWT (`eyJ….….…`);
//! - bloques `-----BEGIN … PRIVATE KEY-----` (hasta su `-----END`);
//! - la contraseña de una URL de conexión (`postgres://usuario:clave@host`);
//! - `password=…`, `pwd=…`, `secret=…`, `token=…`, `api_key=…` (cadenas de conexión, URLs);
//! - `Authorization: Bearer …`.
//!
//! Para no dar falsos positivos: cada secreto pide un largo mínimo y caracteres de su formato (un
//! hash de git, 40 hexadecimales sin prefijo, nunca coincide), y un valor que es una variable
//! (`password=$DB_PASS`, `%TOKEN%`) no se oculta.

use std::borrow::Cow;

/// Lo que reemplaza al secreto.
pub const MASK: &str = "…[oculto]";

/// Prefijo, largo mínimo del resto y qué caracteres admite el resto.
struct Prefix {
    text: &'static str,
    min: usize,
    /// Largo exacto del resto (claves de AWS); 0 = sin máximo.
    exact: usize,
    allowed: fn(char) -> bool,
}

fn token_char(c: char) -> bool {
    c.is_ascii_alphanumeric() || c == '_' || c == '-'
}

fn alnum(c: char) -> bool {
    c.is_ascii_alphanumeric()
}

fn alnum_underscore(c: char) -> bool {
    c.is_ascii_alphanumeric() || c == '_'
}

fn upper_digit(c: char) -> bool {
    c.is_ascii_uppercase() || c.is_ascii_digit()
}

/// En orden: el más largo primero (`sk-ant-` antes que `sk-`).
const PREFIXES: &[Prefix] = &[
    Prefix {
        text: "sk-ant-",
        min: 20,
        exact: 0,
        allowed: token_char,
    },
    Prefix {
        text: "sk-proj-",
        min: 20,
        exact: 0,
        allowed: token_char,
    },
    Prefix {
        text: "sk_live_",
        min: 16,
        exact: 0,
        allowed: alnum,
    },
    Prefix {
        text: "rk_live_",
        min: 16,
        exact: 0,
        allowed: alnum,
    },
    Prefix {
        text: "sk-",
        min: 20,
        exact: 0,
        allowed: token_char,
    },
    Prefix {
        text: "github_pat_",
        min: 30,
        exact: 0,
        allowed: alnum_underscore,
    },
    Prefix {
        text: "ghp_",
        min: 30,
        exact: 0,
        allowed: alnum,
    },
    Prefix {
        text: "gho_",
        min: 30,
        exact: 0,
        allowed: alnum,
    },
    Prefix {
        text: "ghu_",
        min: 30,
        exact: 0,
        allowed: alnum,
    },
    Prefix {
        text: "ghs_",
        min: 30,
        exact: 0,
        allowed: alnum,
    },
    Prefix {
        text: "ghr_",
        min: 30,
        exact: 0,
        allowed: alnum,
    },
    Prefix {
        text: "glpat-",
        min: 20,
        exact: 0,
        allowed: token_char,
    },
    Prefix {
        text: "AKIA",
        min: 16,
        exact: 16,
        allowed: upper_digit,
    },
    Prefix {
        text: "ASIA",
        min: 16,
        exact: 16,
        allowed: upper_digit,
    },
    Prefix {
        text: "xoxb-",
        min: 10,
        exact: 0,
        allowed: token_char,
    },
    Prefix {
        text: "xoxp-",
        min: 10,
        exact: 0,
        allowed: token_char,
    },
    Prefix {
        text: "xoxa-",
        min: 10,
        exact: 0,
        allowed: token_char,
    },
    Prefix {
        text: "xoxr-",
        min: 10,
        exact: 0,
        allowed: token_char,
    },
    Prefix {
        text: "xoxs-",
        min: 10,
        exact: 0,
        allowed: token_char,
    },
    Prefix {
        text: "xapp-",
        min: 10,
        exact: 0,
        allowed: token_char,
    },
    Prefix {
        text: "AIza",
        min: 30,
        exact: 0,
        allowed: token_char,
    },
    Prefix {
        text: "npm_",
        min: 30,
        exact: 0,
        allowed: alnum,
    },
    Prefix {
        text: "hf_",
        min: 30,
        exact: 0,
        allowed: alnum,
    },
];

/// Claves de `clave=valor` cuyo valor se oculta (en minúsculas).
const SECRET_KEYS: &[&str] = &[
    "password",
    "passwd",
    "pwd",
    "pass",
    "secret",
    "client_secret",
    "token",
    "access_token",
    "refresh_token",
    "auth_token",
    "api_key",
    "apikey",
    "api-key",
    "private_key",
];

/// Largo mínimo de un valor de `clave=valor` para ocultarlo.
const MIN_VALUE: usize = 4;

/// Texto con los secretos ocultos y cuántos se ocultaron. Sin secretos no copia nada.
pub fn redact(text: &str) -> (Cow<'_, str>, usize) {
    // Atajo: casi ningún texto trae algo parecido.
    if !maybe_secret(text) {
        return (Cow::Borrowed(text), 0);
    }
    let mut out = String::with_capacity(text.len());
    let mut count = 0usize;
    let mut i = 0usize;
    let bytes = text.as_bytes();
    while i < text.len() {
        if let Some((keep, skip)) = secret_at(text, i) {
            out.push_str(&text[i..i + keep]);
            out.push_str(MASK);
            count += 1;
            i += skip;
            continue;
        }
        // Avanza un carácter entero.
        let len = utf8_len(bytes[i]);
        out.push_str(&text[i..(i + len).min(text.len())]);
        i += len;
    }
    if count == 0 {
        (Cow::Borrowed(text), 0)
    } else {
        (Cow::Owned(out), count)
    }
}

/// Solo el texto (ver [`redact`]).
pub fn redact_text(text: &str) -> Cow<'_, str> {
    redact(text).0
}

/// Dónde están los secretos (rangos de bytes de la parte que [`redact`] ocultaría, sin el
/// prefijo que deja a la vista), en orden. Para tapar los valores en el editor sin cambiar el
/// texto.
pub fn secret_ranges(text: &str) -> Vec<std::ops::Range<usize>> {
    let mut out = Vec::new();
    if !maybe_secret(text) {
        return out;
    }
    let bytes = text.as_bytes();
    let mut i = 0usize;
    while i < text.len() {
        if let Some((keep, skip)) = secret_at(text, i) {
            if skip > keep {
                out.push(i + keep..i + skip);
            }
            i += skip.max(1);
            continue;
        }
        i += utf8_len(bytes[i]);
    }
    out
}

fn utf8_len(first: u8) -> usize {
    match first {
        0xC0..0xE0 => 2,
        0xE0..0xF0 => 3,
        0xF0.. => 4,
        // ASCII, o byte de continuación (no debería tocarse al avanzar de a caracteres).
        _ => 1,
    }
}

fn maybe_secret(text: &str) -> bool {
    const HINTS: &[&str] = &[
        "sk-",
        "sk_",
        "rk_",
        "gh",
        "github_pat_",
        "glpat-",
        "AKIA",
        "ASIA",
        "xox",
        "xapp-",
        "AIza",
        "npm_",
        "hf_",
        "eyJ",
        "PRIVATE KEY",
        "://",
        "=",
        "Bearer",
        "bearer",
    ];
    HINTS.iter().any(|h| text.contains(h))
}

/// ¿Empieza una palabra en `i`? (lo anterior no es letra, número, `_` ni `-`).
fn word_start(text: &str, i: usize) -> bool {
    text[..i]
        .chars()
        .next_back()
        .is_none_or(|c| !(c.is_alphanumeric() || c == '_' || c == '-'))
}

/// Largo (en bytes) de la racha de caracteres `allowed` desde `i`.
fn run(text: &str, i: usize, allowed: fn(char) -> bool) -> usize {
    text[i..].chars().take_while(|&c| allowed(c)).map(char::len_utf8).sum()
}

/// ¿Hay un secreto que empieza en `i`? Devuelve cuántos bytes se dejan a la vista (el prefijo) y
/// cuántos ocupa el secreto entero.
fn secret_at(text: &str, i: usize) -> Option<(usize, usize)> {
    let rest = &text[i..];
    let first = rest.chars().next()?;
    if !first.is_ascii() {
        return None;
    }
    if first == '-' && rest.starts_with("-----BEGIN ") {
        return pem(rest);
    }
    if !word_start(text, i) {
        // `clave=valor` y la URL se buscan desde su separador.
        return match first {
            '=' | ':' => key_value(text, i).or_else(|| url_password(text, i)),
            _ => None,
        };
    }
    if let Some(found) = prefix_secret(rest) {
        return Some(found);
    }
    if rest.len() > 7 && rest.is_char_boundary(7) && rest[..7].eq_ignore_ascii_case("bearer ") {
        let n = run(&rest[7..], 0, |c| {
            token_char(c) || c == '.' || c == '~' || c == '+' || c == '/' || c == '='
        });
        let value = &rest[7..7 + n];
        if n >= 16 && !is_variable(value) {
            return Some((7, 7 + n));
        }
    }
    None
}

/// Secreto con un prefijo conocido (o un JWT) al comienzo de `rest`.
fn prefix_secret(rest: &str) -> Option<(usize, usize)> {
    for p in PREFIXES {
        if let Some(after) = rest.strip_prefix(p.text) {
            let n = run(after, 0, p.allowed);
            let ok = if p.exact > 0 { n == p.exact } else { n >= p.min };
            // Que lo que sigue no sea parte de una palabra más larga (`-` sí puede seguir).
            let next = after[n..].chars().next();
            if ok && next.is_none_or(|c| !(c.is_ascii_alphanumeric() || c == '_')) {
                return Some((p.text.len(), p.text.len() + n));
            }
        }
    }
    if rest.starts_with("eyJ") {
        return jwt(rest);
    }
    None
}

/// JWT: tres partes base64url separadas por punto, la primera empieza con `eyJ`.
fn jwt(rest: &str) -> Option<(usize, usize)> {
    let b64 = |c: char| c.is_ascii_alphanumeric() || c == '_' || c == '-';
    let a = run(rest, 0, b64);
    if a < 10 || !rest[a..].starts_with('.') {
        return None;
    }
    let b = run(rest, a + 1, b64);
    if b < 10 || !rest[a + 1 + b..].starts_with('.') {
        return None;
    }
    let c = run(rest, a + 2 + b, b64);
    if c < 10 {
        return None;
    }
    Some((3, a + b + c + 2))
}

/// `-----BEGIN … PRIVATE KEY-----` hasta su `-----END … -----` (o el final del texto).
fn pem(rest: &str) -> Option<(usize, usize)> {
    let header_end = rest[11..].find("-----")? + 11 + 5;
    let header = &rest[..header_end];
    if !header.contains("PRIVATE KEY") {
        return None;
    }
    let end = match rest[header_end..].find("-----END ") {
        Some(e) => {
            let start = header_end + e;
            rest[start + 9..]
                .find("-----")
                .map_or(rest.len(), |f| start + 9 + f + 5)
        }
        None => rest.len(),
    };
    Some((header_end, end))
}

fn is_variable(value: &str) -> bool {
    value.starts_with('$') || value.starts_with('%') || value.starts_with("{{") || value.starts_with('<')
}

/// `clave=valor` o `clave: valor` con la clave en [`SECRET_KEYS`]; `i` apunta al `=` o `:`.
fn key_value(text: &str, i: usize) -> Option<(usize, usize)> {
    let before = &text[..i];
    let key_len: usize = before
        .chars()
        .rev()
        .take_while(|&c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
        .map(char::len_utf8)
        .sum();
    let key = before[before.len() - key_len..].to_ascii_lowercase();
    if !SECRET_KEYS
        .iter()
        .any(|k| key == *k || key.ends_with(&format!("_{k}")) || key.ends_with(&format!("-{k}")))
    {
        return None;
    }
    let sep = text[i..].chars().next()?;
    let mut start = i + sep.len_utf8();
    // `clave: valor` (encabezados, YAML): se salta un espacio.
    if sep == ':' {
        start += text[start..].chars().take_while(|&c| c == ' ').count();
    }
    // Comillas alrededor del valor.
    let quote = text[start..].chars().next().filter(|c| *c == '"' || *c == '\'');
    if let Some(q) = quote {
        start += q.len_utf8();
    }
    let n: usize = text[start..]
        .chars()
        .take_while(|&c| match quote {
            Some(q) => c != q && c != '\n',
            None => !(c.is_whitespace() || matches!(c, ';' | '&' | ',' | '"' | '\'' | ')' | '}' | ']')),
        })
        .map(char::len_utf8)
        .sum();
    let value = &text[start..start + n];
    // Un secreto con formato conocido (`TOKEN=ghp_…`) se oculta dejando su prefijo a la vista.
    if n < MIN_VALUE || is_variable(value) || prefix_secret(value).is_some() {
        return None;
    }
    Some((start - i, start - i + n))
}

/// La contraseña de una URL `esquema://usuario:clave@host`; `i` apunta al `:` después del usuario.
fn url_password(text: &str, i: usize) -> Option<(usize, usize)> {
    // Lo anterior al `:` tiene que ser `esquema://usuario`.
    let before = &text[..i];
    let scheme = before.rfind("://")?;
    let user = &before[scheme + 3..];
    if user.is_empty() || user.contains(['/', '@', ' ', ':']) {
        return None;
    }
    let after = &text[i + 1..];
    let n: usize = after
        .chars()
        .take_while(|&c| !(c.is_whitespace() || matches!(c, '@' | '/' | '"' | '\'')))
        .map(char::len_utf8)
        .sum();
    if !after[n..].starts_with('@') || n == 0 || is_variable(&after[..n]) {
        return None;
    }
    Some((1, 1 + n))
}

/// Nombre de archivo con secretos (`.env`, claves privadas, credenciales): la Auditoría avisa cuando
/// un agente lo lee. `.env.example` y parecidos no cuentan.
pub fn is_sensitive_file(path: &str) -> bool {
    let name = path
        .rsplit(['/', '\\'])
        .find(|p| !p.is_empty())
        .unwrap_or(path)
        .to_ascii_lowercase();
    if name == ".env" || name.starts_with(".env.") {
        return ![".example", ".sample", ".template", ".dist", ".defaults"]
            .iter()
            .any(|s| name.ends_with(s));
    }
    if matches!(
        name.as_str(),
        "id_rsa"
            | "id_dsa"
            | "id_ecdsa"
            | "id_ed25519"
            | ".netrc"
            | "_netrc"
            | ".pgpass"
            | "credentials"
            | ".npmrc"
            | ".pypirc"
    ) {
        return true;
    }
    [".pem", ".key", ".p12", ".pfx", ".ppk", ".jks", ".keystore"]
        .iter()
        .any(|ext| name.ends_with(ext))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rangos_de_secretos() {
        let text = "ANTHROPIC_API_KEY=sk-ant-api03-abcdefghijklmnopqrstuvwxyz0123456789\nhash=0123abcd";
        let r = secret_ranges(text);
        assert_eq!(r.len(), 1, "{r:?}");
        // Deja a la vista el prefijo, como `redact`.
        assert!(text[r[0].clone()].starts_with("api03"), "{}", &text[r[0].clone()]);
        assert!(text[..r[0].start].ends_with("sk-ant-"));
        assert!(secret_ranges("hola mundo").is_empty());
        let pwd = "db: postgres://yo:clave-secreta@host/x";
        let r = secret_ranges(pwd);
        assert_eq!(r.iter().map(|r| &pwd[r.clone()]).collect::<Vec<_>>(), ["clave-secreta"]);
    }

    // Secretos FALSOS armados con `concat!` para que ningún escáner de secretos los tome por reales.
    const GHP: &str = concat!("gh", "p_AbCdEfGhIjKlMnOpQrStUvWxYz0123456789");
    const ANT: &str = concat!("sk-", "ant-api03-AbCdEfGhIjKlMnOpQrStUvWxYz0123456789_-abcd");

    fn r(text: &str) -> String {
        redact(text).0.into_owned()
    }

    #[test]
    fn claves_de_api_comunes() {
        assert_eq!(
            r(&format!("export ANTHROPIC_API_KEY={ANT}")),
            "export ANTHROPIC_API_KEY=sk-ant-…[oculto]"
        );
        assert_eq!(r("key sk-proj-AbCdEfGhIjKlMnOpQrStUv123"), "key sk-proj-…[oculto]");
        assert_eq!(r("sk-AbCdEfGhIjKlMnOpQrStUvWx"), "sk-…[oculto]");
        assert_eq!(r(&format!("token {GHP}")), "token ghp_…[oculto]");
        assert_eq!(
            r(concat!("github", "_pat_11ABCDEFG0123456789_abcdefghijklmnopqrstuvwxyz")),
            "github_pat_…[oculto]"
        );
        assert_eq!(r("aws AKIAIOSFODNN7EXAMPLE listo"), "aws AKIA…[oculto] listo");
        assert_eq!(r(concat!("xo", "xb-123456789012-abcdefABCDEF")), "xoxb-…[oculto]");
        assert_eq!(
            r(concat!("AI", "zaSyA-abcdefghijklmnopqrstuvwxyz12345")),
            "AIza…[oculto]"
        );
        assert_eq!(r(concat!("gl", "pat-abcdefghij0123456789")), "glpat-…[oculto]");
        assert_eq!(r(concat!("sk", "_live_abcdefghij0123456789")), "sk_live_…[oculto]");
        let (_, n) = redact(&format!("{ANT} y {GHP}"));
        assert_eq!(n, 2);
    }

    #[test]
    fn la_url_dentro_de_un_comando() {
        assert_eq!(
            r(&format!("git remote set-url origin https://{GHP}@github.com/a/b.git")),
            "git remote set-url origin https://ghp_…[oculto]@github.com/a/b.git"
        );
        assert_eq!(
            r("psql postgres://admin:s3cr3t-clave@localhost:5432/tienda"),
            "psql postgres://admin:…[oculto]@localhost:5432/tienda"
        );
        assert_eq!(
            r("mongodb+srv://u:p4ssw0rd@cluster0.example.net/db"),
            "mongodb+srv://u:…[oculto]@cluster0.example.net/db"
        );
        // Puerto sin usuario ni clave: nada.
        assert_eq!(r("curl http://localhost:8080/api"), "curl http://localhost:8080/api");
        assert_eq!(r("https://example.com:443/x@y"), "https://example.com:443/x@y");
    }

    #[test]
    fn clave_igual_valor_y_bearer() {
        assert_eq!(
            r("Server=db;User Id=sa;Password=Sup3rClave!;Database=x"),
            "Server=db;User Id=sa;Password=…[oculto];Database=x"
        );
        assert_eq!(
            r("https://api.x.com/v1?api_key=abcd1234efgh&q=1"),
            "https://api.x.com/v1?api_key=…[oculto]&q=1"
        );
        assert_eq!(r("DB_PASSWORD=\"mi clave larga\""), "DB_PASSWORD=\"…[oculto]\"");
        assert_eq!(r("client_secret: abcdefghijkl"), "client_secret: …[oculto]");
        assert_eq!(
            r("curl -H \"Authorization: Bearer abcdefghijklmnop1234\" x"),
            "curl -H \"Authorization: Bearer …[oculto]\" x"
        );
        // Variables y valores cortos: no son el secreto.
        assert_eq!(r("password=$DB_PASS"), "password=$DB_PASS");
        assert_eq!(r("set PASSWORD=%CLAVE%"), "set PASSWORD=%CLAVE%");
        assert_eq!(r("pwd=abc"), "pwd=abc");
        assert_eq!(r("Bearer $TOKEN"), "Bearer $TOKEN");
    }

    #[test]
    fn jwt_y_clave_privada() {
        let jwt = "eyJhbGciOiJIUzI1NiJ9.eyJzdWIiOiIxMjM0NTY3ODkwIn0.dozjgNryP4J3jVmNHl0w5N_XgL0n3I9PlFUP0THsR8U";
        assert_eq!(r(&format!("jwt {jwt} fin")), "jwt eyJ…[oculto] fin");
        let pem = "a\n-----BEGIN RSA PRIVATE KEY-----\nMIIEowIBAAKCAQEA\nabc\n-----END RSA PRIVATE KEY-----\nb";
        assert_eq!(r(pem), "a\n-----BEGIN RSA PRIVATE KEY-----…[oculto]\nb");
        let cortado = "-----BEGIN OPENSSH PRIVATE KEY-----\nb3BlbnNzaC1rZXk";
        assert_eq!(r(cortado), "-----BEGIN OPENSSH PRIVATE KEY-----…[oculto]");
        // Un certificado público no es secreto.
        let cert = "-----BEGIN CERTIFICATE-----\nMIIB\n-----END CERTIFICATE-----";
        assert_eq!(r(cert), cert);
    }

    #[test]
    fn sin_falsos_positivos() {
        for text in [
            "git log 3f2a9c1e5b7d2a4f6e8c0b1d3f5a7c9e1b3d5f7a",
            "git checkout a1b2c3d4e5f60718293a4b5c6d7e8f9012345678",
            "sha256:9f86d081884c7d659a2feaa0c55ad015a3bf4f1b2b0b822cd15d6c15b0f00a08",
            "cargo test --risk-assessment-abcdefghijklmnopqrstuvwxyz",
            "npm run task-abcdefghijklmnopqrstuvwxyz",
            "ls desk-abcdefghijklmnopqrstuvwxyz",
            "echo AKIA corto",
            "AKIAIOSFODNN7EXAMPLE1234",
            "x=1 y=2",
            "Get-ChildItem -Path C:\\ -Filter *.rs",
            "https://github.com/jrsprescott/kuntur",
            "sk-corto",
            "eyJ.no.jwt",
            "ghp_corto",
            "Ñandú password",
        ] {
            assert_eq!(redact(text), (Cow::Borrowed(text), 0), "{text}");
        }
    }

    #[test]
    fn texto_sin_secretos_no_se_copia() {
        assert!(matches!(redact("cargo test").0, Cow::Borrowed(_)));
        assert!(matches!(redact("a=b; c=d").0, Cow::Borrowed(_)));
        assert!(matches!(redact(GHP).0, Cow::Owned(_)));
        // Caracteres de varios bytes alrededor.
        assert_eq!(r("¿clave? → token=ñandú-largo-123 ✓"), "¿clave? → token=…[oculto] ✓");
    }

    #[test]
    fn archivos_sensibles() {
        for p in [
            ".env",
            "C:\\proy\\.env",
            "/srv/app/.env.local",
            ".env.production",
            "id_rsa",
            "/home/u/.ssh/id_ed25519",
            "certs\\servidor.pem",
            "clave.key",
            "firma.pfx",
            "~/.aws/credentials",
            ".npmrc",
        ] {
            assert!(is_sensitive_file(p), "{p}");
        }
        for p in [
            ".env.example",
            ".env.sample",
            "README.md",
            "id_rsa.pub",
            "env.rs",
            "keys.rs",
            "src/.environment",
        ] {
            assert!(!is_sensitive_file(p), "{p}");
        }
    }
}

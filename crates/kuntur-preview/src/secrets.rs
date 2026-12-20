//! Archivos con secretos (`.env`, claves, credenciales) y dónde están sus valores, para taparlos en
//! el editor y en la vista previa sin cambiar el archivo (Camouflage, Warp «Hide secrets»). Los
//! tokens con formato conocido (`sk-ant-…`, `ghp_…`) en cualquier archivo los encuentra
//! `kuntur_audit::redact::secret_ranges`; aquí van los valores de `CLAVE=valor` de los archivos de
//! secretos, que se tapan todos aunque no tengan formato conocido.

use std::ops::Range;
use std::path::Path;

/// ¿Es un archivo de secretos? (`.env`, `.env.local`, `*.pem`, `*.key`, `secrets.*`,
/// `credentials*`, `appsettings*.json`, `settings.local.json`, `.npmrc`, `.pypirc`, `id_rsa`…).
#[expect(
    clippy::case_sensitive_file_extension_comparisons,
    reason = "el nombre ya se pasó a minúsculas"
)]
pub fn is_secret_file(path: &Path) -> bool {
    let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
        return false;
    };
    let name = name.to_ascii_lowercase();
    let ext = name.rsplit_once('.').map(|(_, e)| e).unwrap_or_default();
    name == ".env"
        || name.starts_with(".env.")
        || name.ends_with(".env")
        || matches!(ext, "pem" | "key" | "p12" | "pfx" | "keystore")
        || name.starts_with("secrets.")
        || name.starts_with("credentials")
        || (name.starts_with("appsettings") && ext == "json")
        || name == "settings.local.json"
        || matches!(
            name.as_str(),
            ".npmrc" | ".pypirc" | ".netrc" | "_netrc" | ".git-credentials"
        )
        || matches!(name.as_str(), "id_rsa" | "id_ed25519" | "id_ecdsa" | "id_dsa")
}

/// ¿Es un archivo `CLAVE=valor` (donde se tapan todos los valores)?
#[expect(
    clippy::case_sensitive_file_extension_comparisons,
    reason = "el nombre ya se pasó a minúsculas"
)]
fn is_key_value(path: &Path) -> bool {
    let name = path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or_default()
        .to_ascii_lowercase();
    name == ".env"
        || name.starts_with(".env.")
        || name.ends_with(".env")
        || matches!(
            name.as_str(),
            ".npmrc" | ".pypirc" | ".netrc" | "_netrc" | ".git-credentials"
        )
}

/// Rangos (bytes) de los valores a tapar en un archivo de secretos: en los `CLAVE=valor`, cada
/// valor (sin comillas); en claves privadas, todo el contenido. Vacío si no es de secretos.
pub fn secret_value_ranges(path: &Path, text: &str) -> Vec<Range<usize>> {
    if !is_secret_file(path) {
        return Vec::new();
    }
    if is_key_value(path) {
        return key_value_ranges(text);
    }
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or_default()
        .to_ascii_lowercase();
    let name = path.file_name().and_then(|n| n.to_str()).unwrap_or_default();
    if matches!(ext.as_str(), "pem" | "key") || name.starts_with("id_") {
        // Todo salvo las líneas `-----BEGIN/END …-----`.
        return lines(text)
            .filter(|(_, l)| !l.trim().is_empty() && !l.starts_with("-----"))
            .map(|(start, l)| start..start + l.len())
            .collect();
    }
    // JSON y otros: los valores de cadenas junto a claves sospechosas.
    json_like_ranges(text)
}

/// Cada línea con su posición (sin el `\n` ni el `\r`).
fn lines(text: &str) -> impl Iterator<Item = (usize, &str)> {
    let mut start = 0;
    text.split('\n').map(move |l| {
        let s = start;
        start += l.len() + 1;
        (s, l.strip_suffix('\r').unwrap_or(l))
    })
}

fn key_value_ranges(text: &str) -> Vec<Range<usize>> {
    let mut out = Vec::new();
    for (start, line) in lines(text) {
        let trimmed = line.trim_start();
        if trimmed.is_empty() || trimmed.starts_with(['#', ';']) || trimmed.starts_with("//") {
            continue;
        }
        let Some(eq) = line.find(['=', ':']) else {
            continue;
        };
        let value = &line[eq + 1..];
        let lead = value.len() - value.trim_start().len();
        let mut v = value.trim();
        let mut from = start + eq + 1 + lead;
        // Comentario al final sin comillas (`A=1 # nota`).
        if !v.starts_with(['"', '\'']) {
            if let Some(h) = v.find(" #") {
                v = v[..h].trim_end();
            }
        } else if v.len() >= 2 && v.ends_with(&v[..1]) {
            v = &v[1..v.len() - 1];
            from += 1;
        }
        if !v.is_empty() {
            out.push(from..from + v.len());
        }
    }
    out
}

/// Claves que delatan un secreto (en minúsculas, como parte del nombre).
const SUSPICIOUS: &[&str] = &[
    "password",
    "passwd",
    "pwd",
    "secret",
    "token",
    "apikey",
    "api_key",
    "api-key",
    "credential",
    "private",
    "connectionstring",
    "auth",
    "key",
];

/// En JSON y similares: el valor de `"clave": "valor"` cuando la clave es sospechosa.
fn json_like_ranges(text: &str) -> Vec<Range<usize>> {
    let mut out = Vec::new();
    for (start, line) in lines(text) {
        let Some(colon) = line.find("\":") else {
            continue;
        };
        let key = line[..colon]
            .rsplit('"')
            .next()
            .unwrap_or_default()
            .to_ascii_lowercase();
        if !SUSPICIOUS.iter().any(|s| key.contains(s)) {
            continue;
        }
        let rest = &line[colon + 2..];
        let Some(q1) = rest.find('"') else {
            continue;
        };
        let Some(q2) = rest[q1 + 1..].find('"') else {
            continue;
        };
        if q2 > 0 {
            let from = start + colon + 2 + q1 + 1;
            out.push(from..from + q2);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn archivos_de_secretos() {
        for n in [
            ".env",
            ".env.local",
            "prod.env",
            "cert.pem",
            "secrets.yaml",
            "appsettings.Development.json",
            "id_rsa",
        ] {
            assert!(is_secret_file(Path::new(n)), "{n}");
        }
        for n in ["main.rs", "env.rs", "README.md", "package.json"] {
            assert!(!is_secret_file(Path::new(n)), "{n}");
        }
    }

    #[test]
    fn valores_de_un_env() {
        let text = "# comentario\nAPI_KEY=abc123\nVACIO=\nNOMBRE=\"con comillas\"\nexport X = valor # nota\r\n";
        let r = secret_value_ranges(Path::new(".env"), text);
        let vals: Vec<&str> = r.iter().map(|r| &text[r.clone()]).collect();
        assert_eq!(vals, ["abc123", "con comillas", "valor"]);
    }

    #[test]
    fn json_con_claves_sospechosas() {
        let text =
            "{\n  \"ConnectionString\": \"Server=x;Password=y\",\n  \"Logging\": \"Info\",\n  \"ApiKey\": \"zzz\"\n}";
        let r = secret_value_ranges(Path::new("appsettings.json"), text);
        let vals: Vec<&str> = r.iter().map(|r| &text[r.clone()]).collect();
        assert_eq!(vals, ["Server=x;Password=y", "zzz"]);
        assert!(secret_value_ranges(Path::new("package.json"), text).is_empty());
    }

    #[test]
    fn clave_privada_sin_las_lineas_de_marca() {
        let text = "-----BEGIN PRIVATE KEY-----\nMIIabc\nDEF==\n-----END PRIVATE KEY-----\n";
        let r = secret_value_ranges(Path::new("a.pem"), text);
        let vals: Vec<&str> = r.iter().map(|r| &text[r.clone()]).collect();
        assert_eq!(vals, ["MIIabc", "DEF=="]);
    }
}

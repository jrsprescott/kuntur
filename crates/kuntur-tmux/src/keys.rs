//! Teclas de `send-keys`: cada argumento es un nombre de tecla (`Enter`, `C-c`, `Up`, `M-x`…) o, si
//! no lo es, texto literal (como en tmux). Con `-l` todo es literal; con `-H`, bytes en hexadecimal.

/// Repeticiones máximas de `-N` (contra un pedido que llene la terminal).
pub const MAX_REPEAT: usize = 100;

/// Bytes de una tecla con nombre. `None` si `name` no es un nombre de tecla.
pub fn key_bytes(name: &str) -> Option<Vec<u8>> {
    const NAMED: &[(&str, &[u8])] = &[
        ("Enter", b"\r"),
        ("Escape", b"\x1b"),
        ("Tab", b"\t"),
        ("BTab", b"\x1b[Z"),
        ("Space", b" "),
        ("BSpace", b"\x7f"),
        ("Up", b"\x1b[A"),
        ("Down", b"\x1b[B"),
        ("Right", b"\x1b[C"),
        ("Left", b"\x1b[D"),
        ("Home", b"\x1b[H"),
        ("End", b"\x1b[F"),
        ("PageUp", b"\x1b[5~"),
        ("PgUp", b"\x1b[5~"),
        ("PPage", b"\x1b[5~"),
        ("PageDown", b"\x1b[6~"),
        ("PgDn", b"\x1b[6~"),
        ("NPage", b"\x1b[6~"),
        ("DC", b"\x1b[3~"),
        ("Delete", b"\x1b[3~"),
        ("IC", b"\x1b[2~"),
        ("Insert", b"\x1b[2~"),
    ];
    if let Some((_, bytes)) = NAMED.iter().find(|(n, _)| n.eq_ignore_ascii_case(name)) {
        return Some(bytes.to_vec());
    }
    // Alt: ESC y la tecla (o el texto) que sigue.
    if let Some(rest) = name.strip_prefix("M-").filter(|r| !r.is_empty()) {
        let mut out = vec![0x1b];
        out.extend(key_bytes(rest).unwrap_or_else(|| rest.as_bytes().to_vec()));
        return Some(out);
    }
    // Control: `C-x` o `^x` con un solo carácter.
    let ctrl = name.strip_prefix("C-").or_else(|| name.strip_prefix('^'));
    if let Some(rest) = ctrl {
        let mut chars = rest.chars();
        if let (Some(c), None) = (chars.next(), chars.next()) {
            return control_byte(c).map(|b| vec![b]);
        }
    }
    None
}

/// Byte de Ctrl+`c`: letras, `@[\]^_` y `?` (DEL).
fn control_byte(c: char) -> Option<u8> {
    if c == '?' {
        return Some(0x7f);
    }
    let upper = c.to_ascii_uppercase();
    if upper == ' ' {
        return Some(0);
    }
    if ('@'..='_').contains(&upper) {
        // '@' (0x40) → 0x00 … '_' (0x5F) → 0x1F.
        return u8::try_from(u32::from(upper) - 0x40).ok();
    }
    None
}

/// Bytes de los argumentos de `send-keys` (`literal` = `-l`).
pub fn keys_to_bytes(args: &[String], literal: bool) -> Vec<u8> {
    let mut out = Vec::new();
    for arg in args {
        match (!literal).then(|| key_bytes(arg)).flatten() {
            Some(bytes) => out.extend(bytes),
            None => out.extend_from_slice(arg.as_bytes()),
        }
    }
    out
}

/// `send-keys -H`: cada argumento es un byte en hexadecimal (los inválidos se saltan).
pub fn hex_bytes(args: &[String]) -> Vec<u8> {
    args.iter()
        .filter_map(|a| u8::from_str_radix(a.trim(), 16).ok())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn s(args: &[&str]) -> Vec<String> {
        args.iter().map(|a| (*a).to_string()).collect()
    }

    #[test]
    fn teclas_con_nombre() {
        assert_eq!(key_bytes("Enter"), Some(b"\r".to_vec()));
        assert_eq!(key_bytes("enter"), Some(b"\r".to_vec()), "sin distinguir mayúsculas");
        assert_eq!(key_bytes("Escape"), Some(b"\x1b".to_vec()));
        assert_eq!(key_bytes("BSpace"), Some(b"\x7f".to_vec()));
        assert_eq!(key_bytes("Up"), Some(b"\x1b[A".to_vec()));
        assert_eq!(key_bytes("NPage"), Some(b"\x1b[6~".to_vec()));
        assert_eq!(key_bytes("hola"), None);
    }

    #[test]
    fn control_y_alt() {
        assert_eq!(key_bytes("C-c"), Some(vec![3]));
        assert_eq!(key_bytes("C-C"), Some(vec![3]));
        assert_eq!(key_bytes("C-m"), Some(b"\r".to_vec()));
        assert_eq!(key_bytes("C-j"), Some(b"\n".to_vec()));
        assert_eq!(key_bytes("C-["), Some(vec![0x1b]));
        assert_eq!(key_bytes("^D"), Some(vec![4]));
        assert_eq!(key_bytes("C-?"), Some(vec![0x7f]));
        assert_eq!(key_bytes("C-Space"), None, "C- con más de un carácter no es tecla");
        assert_eq!(key_bytes("M-x"), Some(b"\x1bx".to_vec()));
        assert_eq!(key_bytes("M-Enter"), Some(b"\x1b\r".to_vec()));
        assert_eq!(key_bytes("C-é"), None);
    }

    #[test]
    fn texto_y_teclas_mezclados() {
        assert_eq!(
            keys_to_bytes(&s(&["cd 'C:\\repo' && claude", "Enter"]), false),
            b"cd 'C:\\repo' && claude\r".to_vec()
        );
        assert_eq!(keys_to_bytes(&s(&["C-c", "C-u"]), false), vec![3, 0x15]);
    }

    #[test]
    fn literal_no_traduce() {
        assert_eq!(keys_to_bytes(&s(&["Enter", "C-c"]), true), b"EnterC-c".to_vec());
    }

    #[test]
    fn texto_con_acentos_pasa_en_utf8() {
        assert_eq!(keys_to_bytes(&s(&["revisá"]), false), "revisá".as_bytes().to_vec());
    }

    #[test]
    fn hexadecimal() {
        assert_eq!(hex_bytes(&s(&["1b", "5B", "41", "zz"])), b"\x1b[A".to_vec());
    }
}

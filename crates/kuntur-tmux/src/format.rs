//! Formatos de tmux (`-F`, `display-message -p`): `#{variable}`, los alias cortos (`#D`, `#P`, `#S`…),
//! `##` y el condicional `#{?variable,si,no}`. Los modificadores (`#{=10:pane_title}`) se ignoran y
//! una variable desconocida queda vacía, como en tmux.

use crate::protocol::PaneInfo;

/// Formato por defecto de `split-window -P` y `new-window -P`.
pub const SPLIT_DEFAULT: &str = "#{session_name}:#{window_index}.#{pane_index}";
/// Formato por defecto de `list-panes` (sin la línea del historial).
pub const LIST_DEFAULT: &str = "#{pane_index}: [#{pane_width}x#{pane_height}] #{pane_id}#{?pane_active, (active),}";

/// Valor de una variable para un panel.
pub fn var(p: &PaneInfo, name: &str) -> Option<String> {
    let flag = |b: bool| if b { "1" } else { "0" }.to_string();
    Some(match name {
        "pane_id" => format!("%{}", p.id),
        "pane_index" => p.index.to_string(),
        "pane_title" => p.title.clone(),
        "pane_current_path" | "pane_start_path" => p.cwd.clone(),
        "pane_pid" => p.pid.to_string(),
        "pane_active" => flag(p.active),
        "pane_width" => p.width.to_string(),
        "pane_height" => p.height.to_string(),
        "pane_dead" | "pane_in_mode" | "pane_marked" | "window_zoomed_flag" => flag(false),
        "pane_current_command" | "pane_start_command" => p.command.clone(),
        // La "ventana" de tmux es la pestaña del líder: se llama igual que la sesión.
        "session_name" | "window_name" => p.session.clone(),
        "session_id" => "$0".to_string(),
        "session_attached" | "window_active" => flag(true),
        "session_windows" => "1".to_string(),
        "window_index" => "0".to_string(),
        "window_id" => "@0".to_string(),
        "window_panes" => p.window_panes.to_string(),
        "host" | "host_short" => "kuntur".to_string(),
        "client_termname" => "xterm-256color".to_string(),
        "version" => crate::VERSION.trim_start_matches("tmux ").to_string(),
        _ => return None,
    })
}

/// Variable de un alias corto (`#D` = `#{pane_id}`…).
fn short(c: char) -> Option<&'static str> {
    Some(match c {
        'D' => "pane_id",
        'P' => "pane_index",
        'T' => "pane_title",
        'S' => "session_name",
        'I' => "window_index",
        'W' => "window_name",
        'H' => "host",
        'h' => "host_short",
        _ => return None,
    })
}

/// ¿Es verdadera la condición? (no vacía y distinta de "0").
fn truthy(v: &str) -> bool {
    !v.is_empty() && v != "0"
}

/// Parte por las comas de primer nivel (fuera de `#{…}` anidados).
fn split_top_commas(s: &str) -> Vec<&str> {
    let mut out = Vec::new();
    let (mut depth, mut start) = (0usize, 0usize);
    let bytes = s.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            b'#' if bytes.get(i + 1) == Some(&b'{') => {
                depth += 1;
                i += 1;
            }
            b'}' if depth > 0 => depth -= 1,
            b',' if depth == 0 => {
                out.push(&s[start..i]);
                start = i + 1;
            }
            _ => {}
        }
        i += 1;
    }
    out.push(&s[start..]);
    out
}

/// Cuerpo de `#{…}`: condicional, variable con o sin modificador.
fn eval_inner(inner: &str, p: &PaneInfo) -> String {
    if let Some(cond) = inner.strip_prefix('?') {
        let parts = split_top_commas(cond);
        let test = parts.first().copied().unwrap_or_default();
        let test_value = if test.contains("#{") {
            expand(test, p)
        } else {
            var(p, test.trim()).unwrap_or_default()
        };
        let pick = if truthy(&test_value) {
            parts.get(1)
        } else {
            parts.get(2)
        };
        return pick.map(|s| expand(s, p)).unwrap_or_default();
    }
    // `#{=10:pane_title}`, `#{b:pane_current_path}`…: se ignora el modificador.
    let name = match inner.rsplit_once(':') {
        Some((modifier, name)) if !modifier.contains('{') => name,
        _ => inner,
    };
    var(p, name.trim()).unwrap_or_default()
}

/// Busca la `}` que cierra la `#{` que empieza en `start` (el índice de `#`).
fn closing(bytes: &[u8], start: usize) -> Option<usize> {
    let mut depth = 0usize;
    let mut i = start;
    while i < bytes.len() {
        if bytes[i] == b'#' && bytes.get(i + 1) == Some(&b'{') {
            depth += 1;
            i += 2;
            continue;
        }
        if bytes[i] == b'}' {
            depth = depth.saturating_sub(1);
            if depth == 0 {
                return Some(i);
            }
        }
        i += 1;
    }
    None
}

/// Expande el formato para un panel.
pub fn expand(fmt: &str, p: &PaneInfo) -> String {
    let bytes = fmt.as_bytes();
    let mut out = String::with_capacity(fmt.len());
    let mut i = 0;
    let mut plain = 0;
    while i < bytes.len() {
        if bytes[i] != b'#' {
            i += 1;
            continue;
        }
        out.push_str(&fmt[plain..i]);
        match bytes.get(i + 1) {
            Some(b'#') => {
                out.push('#');
                i += 2;
            }
            Some(b'{') => {
                if let Some(end) = closing(bytes, i) {
                    out.push_str(&eval_inner(&fmt[i + 2..end], p));
                    i = end + 1;
                } else {
                    // Sin cierre: se deja tal cual.
                    out.push_str(&fmt[i..]);
                    i = bytes.len();
                }
            }
            Some(&c) if short(char::from(c)).is_some() => {
                let name = short(char::from(c)).unwrap_or_default();
                out.push_str(&var(p, name).unwrap_or_default());
                i += 2;
            }
            _ => {
                out.push('#');
                i += 1;
            }
        }
        plain = i;
    }
    out.push_str(&fmt[plain.min(fmt.len())..]);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pane() -> PaneInfo {
        PaneInfo {
            id: 4,
            index: 1,
            title: "investigador".into(),
            cwd: "C:\\repo".into(),
            pid: 1234,
            active: false,
            width: 120,
            height: 40,
            session: "kuntur".into(),
            window_panes: 3,
            command: "pwsh".into(),
        }
    }

    #[test]
    fn variables_basicas() {
        let p = pane();
        assert_eq!(expand("#{pane_id}", &p), "%4");
        assert_eq!(
            expand("#{session_name}:#{window_index}.#{pane_index}", &p),
            "kuntur:0.1"
        );
        assert_eq!(expand("#{window_panes}", &p), "3");
        assert_eq!(expand("#{pane_current_path}", &p), "C:\\repo");
    }

    #[test]
    fn alias_cortos_y_almohadillas() {
        let p = pane();
        assert_eq!(expand("#D #P #S", &p), "%4 1 kuntur");
        assert_eq!(expand("## #{pane_id}", &p), "# %4");
        assert_eq!(expand("#Z", &p), "#Z", "alias desconocido queda igual");
    }

    #[test]
    fn desconocida_queda_vacia() {
        assert_eq!(expand("[#{no_existe}]", &pane()), "[]");
    }

    #[test]
    fn condicional() {
        let mut p = pane();
        assert_eq!(expand("#{?pane_active,activo,inactivo}", &p), "inactivo");
        p.active = true;
        assert_eq!(expand("#{?pane_active,activo,inactivo}", &p), "activo");
        assert_eq!(expand("#{?pane_active,#{pane_id},no}", &p), "%4");
        assert_eq!(expand("#{?pane_active,solo}", &pane()), "");
    }

    #[test]
    fn modificador_se_ignora() {
        assert_eq!(expand("#{=5:pane_title}", &pane()), "investigador");
    }

    #[test]
    fn sin_cierre_se_deja() {
        assert_eq!(expand("a #{pane_id", &pane()), "a #{pane_id");
    }

    #[test]
    fn texto_con_utf8_alrededor() {
        assert_eq!(expand("panel «#{pane_id}» ñ", &pane()), "panel «%4» ñ");
    }

    #[test]
    fn formato_por_defecto_de_list_panes() {
        let mut p = pane();
        assert_eq!(expand(LIST_DEFAULT, &p), "1: [120x40] %4");
        p.active = true;
        assert_eq!(expand(LIST_DEFAULT, &p), "1: [120x40] %4 (active)");
    }
}

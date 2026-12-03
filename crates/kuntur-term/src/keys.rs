/// Teclas que la UI traduce a bytes para el programa.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Key {
    Char(char),
    Enter,
    Backspace,
    Tab,
    Escape,
    Up,
    Down,
    Left,
    Right,
    Home,
    End,
    PageUp,
    PageDown,
    Delete,
    Insert,
    F(u8),
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Mods {
    pub ctrl: bool,
    pub alt: bool,
    pub shift: bool,
}

impl Mods {
    pub const NONE: Mods = Mods {
        ctrl: false,
        alt: false,
        shift: false,
    };

    /// Parámetro xterm de modificadores: 1 + shift + 2·alt + 4·ctrl.
    fn xterm_param(self) -> u8 {
        1 + u8::from(self.shift) + 2 * u8::from(self.alt) + 4 * u8::from(self.ctrl)
    }

    fn any(self) -> bool {
        self.ctrl || self.alt || self.shift
    }
}

/// Convierte una tecla en los bytes que espera una terminal tipo xterm.
/// `app_cursor` = modo DECCKM activo (lo activan nvim, less, etc.).
pub fn encode_key(key: &Key, mods: Mods, app_cursor: bool) -> Option<Vec<u8>> {
    let csi = |final_byte: char| -> Vec<u8> {
        if mods.any() {
            format!("\x1b[1;{}{}", mods.xterm_param(), final_byte).into_bytes()
        } else if app_cursor {
            format!("\x1bO{final_byte}").into_bytes()
        } else {
            format!("\x1b[{final_byte}").into_bytes()
        }
    };
    let tilde = |n: u8| -> Vec<u8> {
        if mods.any() {
            format!("\x1b[{n};{}~", mods.xterm_param()).into_bytes()
        } else {
            format!("\x1b[{n}~").into_bytes()
        }
    };

    let bytes = match key {
        Key::Char(c) => {
            let mut out = Vec::new();
            if mods.alt {
                out.push(0x1b);
            }
            if mods.ctrl {
                let b = match c.to_ascii_lowercase() {
                    l @ 'a'..='z' => l as u8 - b'a' + 1,
                    ' ' | '2' | '@' => 0,
                    '[' | '3' => 0x1b,
                    '\\' | '4' => 0x1c,
                    ']' | '5' => 0x1d,
                    '6' | '^' => 0x1e,
                    '-' | '_' | '7' => 0x1f,
                    _ => return None,
                };
                out.push(b);
            } else {
                let mut buf = [0u8; 4];
                out.extend_from_slice(c.encode_utf8(&mut buf).as_bytes());
            }
            out
        }
        Key::Enter => {
            if mods.alt {
                b"\x1b\r".to_vec()
            } else {
                b"\r".to_vec()
            }
        }
        Key::Backspace => {
            if mods.ctrl {
                vec![0x08]
            } else if mods.alt {
                vec![0x1b, 0x7f]
            } else {
                vec![0x7f]
            }
        }
        Key::Tab => {
            if mods.shift {
                b"\x1b[Z".to_vec()
            } else {
                b"\t".to_vec()
            }
        }
        Key::Escape => vec![0x1b],
        Key::Up => csi('A'),
        Key::Down => csi('B'),
        Key::Right => csi('C'),
        Key::Left => csi('D'),
        Key::Home => csi('H'),
        Key::End => csi('F'),
        Key::Insert => tilde(2),
        Key::Delete => tilde(3),
        Key::PageUp => tilde(5),
        Key::PageDown => tilde(6),
        Key::F(n @ 1..=4) => {
            let f = b"PQRS"[(*n - 1) as usize] as char;
            if mods.any() {
                format!("\x1b[1;{}{}", mods.xterm_param(), f).into_bytes()
            } else {
                format!("\x1bO{f}").into_bytes()
            }
        }
        Key::F(n @ 5..=12) => {
            let code = [15, 17, 18, 19, 20, 21, 23, 24][(*n - 5) as usize];
            tilde(code)
        }
        Key::F(_) => return None,
    };
    Some(bytes)
}

/// A quién va la tecla. Decide cómo se mandan las que xterm no distingue (Shift+Enter, Ctrl+Enter,
/// Ctrl+I frente a Tab…): ver [`encode_key_for`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct KeyTarget {
    /// Modo DECCKM (flechas de aplicación).
    pub app_cursor: bool,
    /// El programa pidió el protocolo de teclado de kitty (`CSI > flags u`).
    pub kitty: bool,
    pub input: InputSide,
}

/// Quién lee la línea que se escribe.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum InputSide {
    /// Un programa (un agente de CLI, un editor…): el shell no está en su prompt.
    #[default]
    Program,
    /// El prompt del shell (OSC 133), por una terminal remota o sin `win32-input-mode`.
    Shell,
    /// El prompt del shell local, con `ConPTY` en `win32-input-mode` (`CSI ? 9001 h`).
    ShellWin32,
}

/// Como [`encode_key`], pero con las teclas ambiguas resueltas según quién las recibe:
/// - si el programa pidió el protocolo de kitty, nivel "disambiguate" (`CSI código ; mods u`);
/// - Shift+Enter y Ctrl+Enter en el prompt del shell local van como `win32-input-mode`, así
///   `PSReadLine` los recibe tal cual (Shift+Enter agrega una línea);
/// - Shift+Enter en un programa manda `ESC CR` (Alt+Enter): los agentes de CLI (Claude Code…) lo
///   toman como salto de línea, no como enviar.
pub fn encode_key_for(key: &Key, mods: Mods, target: KeyTarget) -> Option<Vec<u8>> {
    if target.kitty
        && let Some(bytes) = encode_kitty(key, mods)
    {
        return Some(bytes);
    }
    if *key == Key::Enter && !mods.alt && (mods.shift || mods.ctrl) {
        match target.input {
            InputSide::ShellWin32 => return Some(win32_enter(mods)),
            InputSide::Shell => return Some(b"\r".to_vec()),
            InputSide::Program if !mods.ctrl => return Some(b"\x1b\r".to_vec()),
            InputSide::Program => {}
        }
    }
    encode_key(key, mods, target.app_cursor)
}

/// Protocolo de teclado de kitty, nivel 1 ("disambiguate escape codes",
/// <https://sw.kovidgoyal.net/kitty/keyboard-protocol/>): Esc, las teclas de texto con Ctrl/Alt y
/// Enter/Tab/Retroceso con modificadores van como `CSI código ; mods u`. Lo demás (texto, flechas,
/// F1–F12) no cambia: `None` = usar la codificación de siempre.
fn encode_kitty(key: &Key, mods: Mods) -> Option<Vec<u8>> {
    let csi_u = |code: u32| -> Vec<u8> {
        if mods.any() {
            format!("\x1b[{code};{}u", mods.xterm_param()).into_bytes()
        } else {
            format!("\x1b[{code}u").into_bytes()
        }
    };
    match key {
        Key::Escape => Some(csi_u(27)),
        Key::Enter if mods.any() => Some(csi_u(13)),
        Key::Tab if mods.any() => Some(csi_u(9)),
        Key::Backspace if mods.any() => Some(csi_u(127)),
        Key::Char(c) if mods.ctrl || mods.alt => {
            // El código es el de la tecla sin Shift ("a", no "A"); Shift va en los modificadores.
            let base = c.to_lowercase().next().unwrap_or(*c);
            Some(csi_u(u32::from(base)))
        }
        _ => None,
    }
}

/// Enter con Shift/Ctrl como `win32-input-mode` (bajar y soltar): `CSI Vk ; Sc ; Uc ; Kd ; Cs ; Rc _`
/// con `VK_RETURN` (13), su código de escaneo (28), el carácter (CR, o LF con Ctrl) y el estado de
/// los modificadores (`SHIFT_PRESSED` 0x10, `LEFT_CTRL_PRESSED` 0x08).
fn win32_enter(mods: Mods) -> Vec<u8> {
    let state = if mods.shift { 0x10 } else { 0 } | if mods.ctrl { 0x08 } else { 0 };
    let ch = if mods.ctrl { 10 } else { 13 };
    format!("\x1b[13;28;{ch};1;{state};1_\x1b[13;28;{ch};0;{state};1_").into_bytes()
}

/// ¿La salida de `ConPTY` prende (`Some(true)`) o apaga (`Some(false)`) `win32-input-mode`? Cuenta la
/// última aparición. `ConPTY` lo pide una vez, al arrancar.
pub fn win32_input_mode_change(output: &[u8]) -> Option<bool> {
    const ON: &[u8] = b"\x1b[?9001h";
    const OFF: &[u8] = b"\x1b[?9001l";
    let last = |needle: &[u8]| output.windows(needle.len()).rposition(|w| w == needle);
    match (last(ON), last(OFF)) {
        (Some(on), Some(off)) => Some(on > off),
        (Some(_), None) => Some(true),
        (None, Some(_)) => Some(false),
        (None, None) => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const CTRL: Mods = Mods {
        ctrl: true,
        alt: false,
        shift: false,
    };
    const ALT: Mods = Mods {
        ctrl: false,
        alt: true,
        shift: false,
    };
    const SHIFT: Mods = Mods {
        ctrl: false,
        alt: false,
        shift: true,
    };

    #[test]
    fn letras_y_utf8() {
        assert_eq!(encode_key(&Key::Char('a'), Mods::NONE, false), Some(b"a".to_vec()));
        assert_eq!(
            encode_key(&Key::Char('ñ'), Mods::NONE, false),
            Some("ñ".as_bytes().to_vec())
        );
    }

    #[test]
    fn ctrl_c_es_interrupcion() {
        assert_eq!(encode_key(&Key::Char('c'), CTRL, false), Some(vec![0x03]));
        assert_eq!(encode_key(&Key::Char('C'), CTRL, false), Some(vec![0x03]));
    }

    #[test]
    fn alt_antepone_escape() {
        assert_eq!(encode_key(&Key::Char('b'), ALT, false), Some(vec![0x1b, b'b']));
    }

    #[test]
    fn flechas_normales_y_modo_aplicacion() {
        assert_eq!(encode_key(&Key::Up, Mods::NONE, false), Some(b"\x1b[A".to_vec()));
        assert_eq!(encode_key(&Key::Up, Mods::NONE, true), Some(b"\x1bOA".to_vec()));
        assert_eq!(encode_key(&Key::Right, CTRL, false), Some(b"\x1b[1;5C".to_vec()));
    }

    #[test]
    fn teclas_especiales() {
        assert_eq!(encode_key(&Key::Enter, Mods::NONE, false), Some(b"\r".to_vec()));
        assert_eq!(encode_key(&Key::Backspace, Mods::NONE, false), Some(vec![0x7f]));
        assert_eq!(encode_key(&Key::Tab, SHIFT, false), Some(b"\x1b[Z".to_vec()));
        assert_eq!(encode_key(&Key::Delete, Mods::NONE, false), Some(b"\x1b[3~".to_vec()));
        assert_eq!(encode_key(&Key::F(1), Mods::NONE, false), Some(b"\x1bOP".to_vec()));
        assert_eq!(encode_key(&Key::F(5), Mods::NONE, false), Some(b"\x1b[15~".to_vec()));
    }

    fn target(kitty: bool, input: InputSide) -> KeyTarget {
        KeyTarget {
            app_cursor: false,
            kitty,
            input,
        }
    }

    #[test]
    fn shift_enter_segun_quien_lo_recibe() {
        // Un agente de CLI (Claude Code): salto de línea, no enviar.
        assert_eq!(
            encode_key_for(&Key::Enter, SHIFT, target(false, InputSide::Program)),
            Some(b"\x1b\r".to_vec())
        );
        // PSReadLine en ConPTY: la tecla de verdad, con Shift.
        assert_eq!(
            encode_key_for(&Key::Enter, SHIFT, target(false, InputSide::ShellWin32)),
            Some(b"\x1b[13;28;13;1;16;1_\x1b[13;28;13;0;16;1_".to_vec())
        );
        assert_eq!(
            encode_key_for(&Key::Enter, CTRL, target(false, InputSide::ShellWin32)),
            Some(b"\x1b[13;28;10;1;8;1_\x1b[13;28;10;0;8;1_".to_vec())
        );
        // Shell remoto: como siempre.
        assert_eq!(
            encode_key_for(&Key::Enter, SHIFT, target(false, InputSide::Shell)),
            Some(b"\r".to_vec())
        );
        // Enter solo no cambia en ningún caso.
        for side in [InputSide::Program, InputSide::Shell, InputSide::ShellWin32] {
            assert_eq!(
                encode_key_for(&Key::Enter, Mods::NONE, target(false, side)),
                Some(b"\r".to_vec())
            );
        }
    }

    #[test]
    fn protocolo_de_kitty_desambigua() {
        let k = target(true, InputSide::Program);
        assert_eq!(encode_key_for(&Key::Enter, SHIFT, k), Some(b"\x1b[13;2u".to_vec()));
        assert_eq!(encode_key_for(&Key::Escape, Mods::NONE, k), Some(b"\x1b[27u".to_vec()));
        assert_eq!(encode_key_for(&Key::Tab, SHIFT, k), Some(b"\x1b[9;2u".to_vec()));
        assert_eq!(encode_key_for(&Key::Char('i'), CTRL, k), Some(b"\x1b[105;5u".to_vec()));
        let ctrl_shift = Mods {
            ctrl: true,
            alt: false,
            shift: true,
        };
        assert_eq!(
            encode_key_for(&Key::Char('A'), ctrl_shift, k),
            Some(b"\x1b[97;6u".to_vec())
        );
        assert_eq!(encode_key_for(&Key::Char('b'), ALT, k), Some(b"\x1b[98;3u".to_vec()));
        // Sin modificadores, Enter/Tab y las flechas siguen igual.
        assert_eq!(encode_key_for(&Key::Enter, Mods::NONE, k), Some(b"\r".to_vec()));
        assert_eq!(encode_key_for(&Key::Tab, Mods::NONE, k), Some(b"\t".to_vec()));
        assert_eq!(encode_key_for(&Key::Up, CTRL, k), Some(b"\x1b[1;5A".to_vec()));
    }

    #[test]
    fn detecta_win32_input_mode() {
        assert_eq!(win32_input_mode_change(b"\x1b[6n\x1b[?9001h\x1b[?1004h"), Some(true));
        assert_eq!(win32_input_mode_change(b"\x1b[?9001h hola \x1b[?9001l"), Some(false));
        assert_eq!(win32_input_mode_change(b"PS C:\\> "), None);
    }
}

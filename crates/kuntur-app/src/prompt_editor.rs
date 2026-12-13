//! Editor de prompt y cola de prompts (Fase 2, mejoras 12 y 18): la lógica pura, sin GPUI.
//!
//! - **Teclas**: Enter = nueva línea y Ctrl+Enter = enviar (o al revés, con el ajuste).
//! - **`@archivo`**: qué se está escribiendo después de `@` (carpeta y comienzo del nombre), qué
//!   archivos de la carpeta de la sesión se ofrecen y cómo queda el texto al elegir uno.
//! - **Historial por carpeta**: acotado ([`HISTORY_PER_FOLDER`] prompts en cada una y
//!   [`HISTORY_FOLDERS`] carpetas), en JSON en la carpeta de datos de Kuntur; ↑/↓ con la caja vacía.
//! - **Cola**: prompts que esperan a que el agente termine. Se envía uno solo cuando el estado
//!   exacto pasa a "espera respuesta" o "terminó"; nunca mientras pide permiso.
//!
//! La vista está en `workspace/prompt_editor_view.rs`.

use std::collections::VecDeque;

use kuntur_agents::ExactState;
use kuntur_complete::paths::Entry;

/// Prompts que se recuerdan por carpeta.
pub const HISTORY_PER_FOLDER: usize = 50;
/// Carpetas que recuerda el historial (las usadas hace más tiempo se olvidan).
pub const HISTORY_FOLDERS: usize = 100;
/// Prompts en cola por sesión como mucho.
pub const MAX_QUEUE: usize = 10;
/// Archivos que muestra el menú de `@`.
pub const MAX_MENU: usize = 8;

// ── Teclas ──────────────────────────────────────────────────────────────────

/// Qué hace una pulsación de Enter en el editor.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EnterAction {
    NewLine,
    Send,
}

/// Qué tecla envía (el ajuste `prompt_ctrl_enter_envia`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SendKey {
    /// Ctrl+Enter envía y Enter escribe una línea nueva (por defecto).
    CtrlEnter,
    /// Enter envía; Ctrl+Enter o Shift+Enter, línea nueva.
    Enter,
}

impl SendKey {
    pub fn from_setting(ctrl_enter_sends: bool) -> Self {
        if ctrl_enter_sends {
            SendKey::CtrlEnter
        } else {
            SendKey::Enter
        }
    }
}

/// Una pulsación de Enter: con Ctrl (o Cmd) y con Shift.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct EnterPress {
    pub ctrl: bool,
    pub shift: bool,
}

/// Shift+Enter siempre es línea nueva.
pub fn enter_action(press: EnterPress, send: SendKey) -> EnterAction {
    if press.shift && !press.ctrl {
        return EnterAction::NewLine;
    }
    if press.ctrl == (send == SendKey::CtrlEnter) {
        EnterAction::Send
    } else {
        EnterAction::NewLine
    }
}

/// El texto que se envía: sin espacios ni líneas vacías al final y con saltos `\n`. `None` si no
/// hay nada que enviar.
pub fn clean_prompt(text: &str) -> Option<String> {
    let text = text.replace("\r\n", "\n");
    let text = text.trim_end();
    (!text.trim().is_empty()).then(|| text.to_string())
}

/// Una línea para el chip de la cola: los saltos como espacios, cortada en `max` caracteres.
pub fn preview(text: &str, max: usize) -> String {
    let flat = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if flat.chars().count() <= max {
        return flat;
    }
    let cut: String = flat.chars().take(max.saturating_sub(1)).collect();
    format!("{}…", cut.trim_end())
}

// ── @archivo ────────────────────────────────────────────────────────────────

/// Lo que se escribe después de `@` (hasta el cursor).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AtQuery {
    /// Posición (en bytes) de la `@`.
    pub start: usize,
    /// Carpeta relativa ya escrita, con su separador final (`src/`), o vacía.
    pub dir: String,
    /// Comienzo del nombre que se busca en esa carpeta.
    pub prefix: String,
}

/// `@algo` justo antes del cursor (`cursor` en bytes): la `@` debe estar al comienzo de una
/// palabra (después de un espacio o al principio). Rutas absolutas o con `..` no se ofrecen.
pub fn at_query(text: &str, cursor: usize) -> Option<AtQuery> {
    let cursor = floor_char_boundary(text, cursor);
    let before = &text[..cursor];
    let word_start = before
        .rfind(char::is_whitespace)
        .map_or(0, |i| i + before[i..].chars().next().map_or(1, char::len_utf8));
    let word = &before[word_start..];
    let body = word.strip_prefix('@')?;
    if body.contains(':') || body.starts_with(['/', '\\']) || body.split(['/', '\\']).any(|p| p == "..") {
        return None;
    }
    let cut = body.rfind(['/', '\\']).map_or(0, |i| i + 1);
    let (dir, prefix) = body.split_at(cut);
    Some(AtQuery {
        start: word_start,
        dir: dir.to_string(),
        prefix: prefix.to_string(),
    })
}

/// El índice de byte más cercano por debajo que cae en el borde de un carácter.
fn floor_char_boundary(text: &str, index: usize) -> usize {
    let mut i = index.min(text.len());
    while i > 0 && !text.is_char_boundary(i) {
        i -= 1;
    }
    i
}

/// Los archivos y carpetas que se ofrecen para `prefix`, como mucho [`MAX_MENU`]: primero los que
/// empiezan así y después los que lo contienen (sin distinguir mayúsculas); en cada grupo, las
/// carpetas antes y luego en orden alfabético. Los ocultos solo si `prefix` empieza con punto.
pub fn menu_entries(entries: &[Entry], prefix: &str) -> Vec<Entry> {
    let needle = prefix.to_lowercase();
    let dotted = prefix.starts_with('.');
    let mut found: Vec<(u8, &Entry)> = entries
        .iter()
        .filter(|e| dotted || (!e.hidden && !e.name.starts_with('.')))
        .filter_map(|e| {
            let name = e.name.to_lowercase();
            if name.starts_with(&needle) {
                Some((0, e))
            } else if name.contains(&needle) {
                Some((1, e))
            } else {
                None
            }
        })
        .collect();
    found.sort_by(|(ga, a), (gb, b)| {
        ga.cmp(gb)
            .then(b.is_dir.cmp(&a.is_dir))
            .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
    });
    found.into_iter().take(MAX_MENU).map(|(_, e)| e.clone()).collect()
}

/// Texto con la elección del menú en lugar de `@…` (de `q.start` al cursor) y la posición nueva
/// del cursor (en bytes). Una carpeta queda abierta (`@src/`) para seguir eligiendo; un archivo
/// termina con un espacio.
pub fn apply_choice(text: &str, cursor: usize, q: &AtQuery, entry: &Entry) -> (String, usize) {
    let cursor = floor_char_boundary(text, cursor).max(q.start);
    let tail = if entry.is_dir { "/" } else { " " };
    let dir = q.dir.replace('\\', "/");
    let insert = format!("@{dir}{}{tail}", entry.name);
    let mut out = String::with_capacity(text.len() + insert.len());
    out.push_str(&text[..q.start]);
    out.push_str(&insert);
    let at = out.len();
    out.push_str(&text[cursor..]);
    (out, at)
}

// ── Historial por carpeta ───────────────────────────────────────────────────

/// Prompts enviados, por carpeta (clave de `kuntur_complete::history::dir_key`).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PromptHistory {
    /// La carpeta usada más recientemente primero; en cada una, del prompt más viejo al más nuevo.
    folders: Vec<(String, Vec<String>)>,
}

impl PromptHistory {
    /// Los prompts de la carpeta, del más viejo al más nuevo.
    pub fn entries(&self, folder: &str) -> &[String] {
        self.folders
            .iter()
            .find(|(k, _)| k == folder)
            .map_or(&[], |(_, v)| v.as_slice())
    }

    /// Recuerda `prompt` en `folder` (sin repetir: uno igual pasa al final) y respeta los límites.
    pub fn push(&mut self, folder: &str, prompt: &str) {
        let pos = self.folders.iter().position(|(k, _)| k == folder);
        let mut list = pos.map(|i| self.folders.remove(i).1).unwrap_or_default();
        list.retain(|p| p != prompt);
        list.push(prompt.to_string());
        let extra = list.len().saturating_sub(HISTORY_PER_FOLDER);
        list.drain(..extra);
        self.folders.insert(0, (folder.to_string(), list));
        self.folders.truncate(HISTORY_FOLDERS);
    }

    /// Agrega lo de `other` (más nuevo) a este historial.
    pub fn merge(&mut self, other: &PromptHistory) {
        for (folder, prompts) in other.folders.iter().rev() {
            for prompt in prompts {
                self.push(folder, prompt);
            }
        }
    }

    /// `{"carpetas":[{"carpeta":"…","prompts":["…"]}]}`.
    pub fn to_json(&self) -> String {
        let folders: Vec<serde_json::Value> = self
            .folders
            .iter()
            .map(|(k, v)| serde_json::json!({ "carpeta": k, "prompts": v }))
            .collect();
        serde_json::json!({ "carpetas": folders }).to_string()
    }

    /// Lee lo que escribió [`Self::to_json`]; un archivo roto o ajeno da un historial vacío, y
    /// uno editado a mano se recorta a los límites.
    pub fn from_json(text: &str) -> Self {
        let Ok(value) = serde_json::from_str::<serde_json::Value>(text) else {
            return Self::default();
        };
        let folders = value
            .get("carpetas")
            .and_then(serde_json::Value::as_array)
            .map(|list| {
                list.iter()
                    .filter_map(|f| {
                        let key = f.get("carpeta")?.as_str()?.to_string();
                        let mut prompts: Vec<String> = f
                            .get("prompts")?
                            .as_array()?
                            .iter()
                            .filter_map(|p| p.as_str().map(str::to_string))
                            .collect();
                        let extra = prompts.len().saturating_sub(HISTORY_PER_FOLDER);
                        prompts.drain(..extra);
                        Some((key, prompts))
                    })
                    .take(HISTORY_FOLDERS)
                    .collect()
            })
            .unwrap_or_default();
        Self { folders }
    }
}

/// Recorrido del historial con ↑/↓: solo con la caja vacía o mostrando lo que trajo el recorrido
/// (si el usuario lo cambió, las flechas vuelven a mover el cursor).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct HistoryNav {
    /// Cuántos pasos hacia atrás (0 = el más nuevo).
    pos: Option<usize>,
}

impl HistoryNav {
    pub fn reset(&mut self) {
        self.pos = None;
    }

    fn shown<'a>(&self, entries: &'a [String]) -> Option<&'a String> {
        let p = self.pos?;
        entries.len().checked_sub(p + 1).and_then(|i| entries.get(i))
    }

    fn navigating(&self, entries: &[String], current: &str) -> bool {
        self.shown(entries).is_some_and(|s| s == current)
    }

    /// ↑: el prompt anterior, si corresponde.
    pub fn up(&mut self, entries: &[String], current: &str) -> Option<String> {
        let next = if current.is_empty() && self.pos.is_none() {
            0
        } else if self.navigating(entries, current) {
            self.pos.map_or(0, |p| p + 1)
        } else {
            return None;
        };
        let i = entries.len().checked_sub(next + 1)?;
        self.pos = Some(next);
        entries.get(i).cloned()
    }

    /// ↓: el siguiente más nuevo; después del más nuevo, la caja vacía.
    pub fn down(&mut self, entries: &[String], current: &str) -> Option<String> {
        if !self.navigating(entries, current) {
            return None;
        }
        match self.pos? {
            0 => {
                self.pos = None;
                Some(String::new())
            }
            p => {
                self.pos = Some(p - 1);
                self.shown(entries).cloned()
            }
        }
    }
}

// ── Cola ────────────────────────────────────────────────────────────────────

/// Lo que se sabe del agente de la terminal, para decidir si se le envía lo que está en cola.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Phase {
    Working,
    /// Pide permiso: nunca se le escribe (el texto respondería la pregunta).
    Permission,
    /// Espera una respuesta o terminó su turno.
    Ready,
    /// Sin estado exacto (sin ganchos ni OSC 7501): no se envía solo.
    Unknown,
}

impl Phase {
    pub fn from_exact(state: Option<ExactState>) -> Self {
        match state {
            Some(ExactState::Working) => Phase::Working,
            Some(ExactState::Permission) => Phase::Permission,
            Some(ExactState::Reply | ExactState::Done) => Phase::Ready,
            None => Phase::Unknown,
        }
    }
}

/// Prompts en cola de una sesión.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PromptQueue {
    items: VecDeque<String>,
    /// Se envió uno y el agente todavía no empezó a trabajar en él: no se manda el siguiente
    /// aunque el estado siga diciendo "terminó".
    in_flight: bool,
}

impl PromptQueue {
    /// Encola; `false` si está llena o el prompt está vacío.
    pub fn push(&mut self, prompt: String) -> bool {
        if self.items.len() >= MAX_QUEUE || prompt.trim().is_empty() {
            return false;
        }
        self.items.push_back(prompt);
        true
    }

    pub fn len(&self) -> usize {
        self.items.len()
    }

    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }

    /// El próximo que se enviará.
    pub fn front(&self) -> Option<&str> {
        self.items.front().map(String::as_str)
    }

    /// "Quitar": descarta el próximo.
    pub fn remove_front(&mut self) -> Option<String> {
        self.items.pop_front()
    }

    /// "Enviar ahora": el próximo, sin esperar al agente.
    pub fn take_now(&mut self) -> Option<String> {
        let p = self.items.pop_front()?;
        self.in_flight = true;
        Some(p)
    }

    /// El agente empezó un turno (llegó el prompt enviado): el siguiente puede salir cuando termine.
    pub fn turn_started(&mut self) {
        self.in_flight = false;
    }

    /// Con el estado actual del agente: el prompt que hay que enviar ahora, si hay.
    pub fn on_phase(&mut self, phase: Phase) -> Option<String> {
        match phase {
            Phase::Working | Phase::Permission => {
                self.in_flight = false;
                None
            }
            Phase::Ready if !self.in_flight => self.take_now(),
            Phase::Ready | Phase::Unknown => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(name: &str, is_dir: bool) -> Entry {
        Entry {
            name: name.to_string(),
            is_dir,
            hidden: false,
        }
    }

    #[test]
    fn ctrl_enter_envia_y_enter_es_nueva_linea_o_al_reves() {
        let p = |ctrl, shift| EnterPress { ctrl, shift };
        let (ctrl_mode, enter_mode) = (SendKey::from_setting(true), SendKey::from_setting(false));
        assert_eq!(enter_action(p(false, false), ctrl_mode), EnterAction::NewLine);
        assert_eq!(enter_action(p(true, false), ctrl_mode), EnterAction::Send);
        assert_eq!(enter_action(p(false, false), enter_mode), EnterAction::Send);
        assert_eq!(enter_action(p(true, false), enter_mode), EnterAction::NewLine);
        // Shift+Enter: siempre nueva línea.
        assert_eq!(enter_action(p(false, true), enter_mode), EnterAction::NewLine);
        assert_eq!(enter_action(p(false, true), ctrl_mode), EnterAction::NewLine);
    }

    #[test]
    fn el_prompt_se_limpia_al_final_y_vacio_no_se_envia() {
        assert_eq!(clean_prompt("hola\r\nmundo\n\n  "), Some("hola\nmundo".into()));
        assert_eq!(clean_prompt("  sangría\n"), Some("  sangría".into()));
        assert_eq!(clean_prompt(" \n\t "), None);
        assert_eq!(clean_prompt(""), None);
    }

    #[test]
    fn vista_previa_en_una_linea() {
        assert_eq!(preview("arregla\n  el test", 40), "arregla el test");
        assert_eq!(preview("uno dos tres cuatro", 9), "uno dos…");
    }

    #[test]
    fn arroba_al_comienzo_de_palabra() {
        let q = at_query("revisa @src/ma", 14).unwrap();
        assert_eq!(q.start, 7);
        assert_eq!(q.dir, "src/");
        assert_eq!(q.prefix, "ma");
        let q = at_query("@", 1).unwrap();
        assert_eq!((q.start, q.dir.as_str(), q.prefix.as_str()), (0, "", ""));
        // Con salto de línea antes y caracteres de varios bytes.
        let text = "año\n@crá";
        let q = at_query(text, text.len()).unwrap();
        assert_eq!((q.start, q.prefix.as_str()), (5, "crá"));
        // Un correo no es una mención; tampoco después del cursor.
        assert_eq!(at_query("hola@x", 6), None);
        assert_eq!(at_query("@abc def", 8), None);
        // Fuera de la carpeta de la sesión, no.
        assert_eq!(at_query("@../secreto", 11), None);
        assert_eq!(at_query("@C:\\Windows", 11), None);
        assert_eq!(at_query("@/etc", 5), None);
        // Un cursor a mitad de un carácter no rompe nada.
        assert!(at_query("@ñ", 2).is_some());
    }

    #[test]
    fn el_menu_prefiere_comienzos_y_carpetas_y_se_acota() {
        let entries = vec![
            entry("Cargo.toml", false),
            entry("crates", true),
            entry("docs", true),
            entry("scripts", true),
            entry(".git", true),
            entry("README.md", false),
        ];
        let names = |v: Vec<Entry>| v.into_iter().map(|e| e.name).collect::<Vec<_>>();
        assert_eq!(
            names(menu_entries(&entries, "c")),
            ["crates", "Cargo.toml", "docs", "scripts"]
        );
        assert_eq!(names(menu_entries(&entries, "")).len(), 5, "sin ocultos");
        assert_eq!(names(menu_entries(&entries, ".g")), [".git"]);
        let many: Vec<Entry> = (0..30).map(|i| entry(&format!("a{i:02}"), false)).collect();
        assert_eq!(menu_entries(&many, "a").len(), MAX_MENU);
        let mut hidden = entry("oculto", false);
        hidden.hidden = true;
        assert!(menu_entries(&[hidden], "o").is_empty());
    }

    #[test]
    fn elegir_reemplaza_la_mencion() {
        let text = "mira @src/ma y dime";
        let q = at_query(text, 12).unwrap();
        let (out, at) = apply_choice(text, 12, &q, &entry("main.rs", false));
        assert_eq!(out, "mira @src/main.rs  y dime");
        assert_eq!(&out[..at], "mira @src/main.rs ");
        let q = at_query("@cr", 3).unwrap();
        let (out, at) = apply_choice("@cr", 3, &q, &entry("crates", true));
        assert_eq!((out.as_str(), at), ("@crates/", 8));
        // Barras de Windows: se escriben como `/`.
        let q = at_query("@src\\a", 6).unwrap();
        assert_eq!(
            apply_choice("@src\\a", 6, &q, &entry("app.rs", false)).0,
            "@src/app.rs "
        );
    }

    #[test]
    fn historial_por_carpeta_sin_repetir_y_acotado() {
        let mut h = PromptHistory::default();
        h.push("c:\\a", "uno");
        h.push("c:\\a", "dos");
        h.push("c:\\a", "uno");
        assert_eq!(h.entries("c:\\a"), ["dos", "uno"]);
        assert!(h.entries("c:\\b").is_empty());
        for i in 0..(HISTORY_PER_FOLDER + 5) {
            h.push("c:\\a", &format!("p{i}"));
        }
        assert_eq!(h.entries("c:\\a").len(), HISTORY_PER_FOLDER);
        assert_eq!(h.entries("c:\\a").last().map(String::as_str), Some("p54"));
        for i in 0..(HISTORY_FOLDERS + 3) {
            h.push(&format!("d{i}"), "x");
        }
        assert_eq!(h.folders.len(), HISTORY_FOLDERS);
        assert!(
            h.entries("c:\\a").is_empty(),
            "la carpeta usada hace más tiempo se olvida"
        );
    }

    #[test]
    fn historial_en_json_ida_y_vuelta() {
        let mut h = PromptHistory::default();
        h.push("c:\\proyecto", "línea 1\nlínea 2 \"con comillas\"");
        h.push("d:\\otro", "hola");
        let back = PromptHistory::from_json(&h.to_json());
        assert_eq!(back, h);
        assert_eq!(PromptHistory::from_json("no es json"), PromptHistory::default());
        assert_eq!(PromptHistory::from_json("{\"carpetas\": 3}"), PromptHistory::default());
    }

    #[test]
    fn unir_lo_enviado_mientras_se_leia() {
        let mut leido = PromptHistory::default();
        leido.push("a", "viejo");
        leido.push("b", "otro");
        let mut nuevo = PromptHistory::default();
        nuevo.push("a", "nuevo");
        leido.merge(&nuevo);
        assert_eq!(leido.entries("a"), ["viejo", "nuevo"]);
        assert_eq!(leido.folders.first().map(|f| f.0.as_str()), Some("a"));
    }

    #[test]
    fn flechas_recorren_el_historial_solo_con_la_caja_vacia() {
        let entries: Vec<String> = ["viejo", "medio", "nuevo"].map(String::from).to_vec();
        let mut nav = HistoryNav::default();
        // Con texto propio, las flechas no tocan nada.
        assert_eq!(nav.up(&entries, "escribiendo"), None);
        assert_eq!(nav.up(&entries, "").as_deref(), Some("nuevo"));
        assert_eq!(nav.up(&entries, "nuevo").as_deref(), Some("medio"));
        assert_eq!(nav.up(&entries, "medio").as_deref(), Some("viejo"));
        assert_eq!(nav.up(&entries, "viejo"), None, "no hay más viejos");
        assert_eq!(nav.down(&entries, "viejo").as_deref(), Some("medio"));
        assert_eq!(nav.down(&entries, "medio").as_deref(), Some("nuevo"));
        assert_eq!(nav.down(&entries, "nuevo").as_deref(), Some(""));
        assert_eq!(nav.down(&entries, ""), None);
        // Si el usuario cambia el texto traído, deja de recorrer.
        assert_eq!(nav.up(&entries, "").as_deref(), Some("nuevo"));
        assert_eq!(nav.up(&entries, "nuevo y algo más"), None);
        assert_eq!(nav.up(&[], ""), None);
    }

    #[test]
    fn fase_desde_el_estado_exacto() {
        assert_eq!(Phase::from_exact(Some(ExactState::Working)), Phase::Working);
        assert_eq!(Phase::from_exact(Some(ExactState::Permission)), Phase::Permission);
        assert_eq!(Phase::from_exact(Some(ExactState::Reply)), Phase::Ready);
        assert_eq!(Phase::from_exact(Some(ExactState::Done)), Phase::Ready);
        assert_eq!(Phase::from_exact(None), Phase::Unknown);
    }

    #[test]
    fn la_cola_espera_al_agente_y_envia_de_a_uno() {
        let mut q = PromptQueue::default();
        assert!(q.push("primero".into()));
        assert!(q.push("segundo".into()));
        assert!(!q.push("   ".into()));
        // Trabajando o pidiendo permiso: nada.
        assert_eq!(q.on_phase(Phase::Working), None);
        assert_eq!(q.on_phase(Phase::Permission), None);
        assert_eq!(q.on_phase(Phase::Unknown), None);
        assert_eq!(q.len(), 2);
        // Terminó: sale uno solo, aunque lleguen más avisos de "terminó".
        assert_eq!(q.on_phase(Phase::Ready).as_deref(), Some("primero"));
        assert_eq!(q.on_phase(Phase::Ready), None);
        // Empezó a trabajar en él y volvió a terminar: sale el siguiente.
        assert_eq!(q.on_phase(Phase::Working), None);
        assert_eq!(q.on_phase(Phase::Ready).as_deref(), Some("segundo"));
        assert!(q.is_empty());
        assert_eq!(q.on_phase(Phase::Ready), None);
    }

    #[test]
    fn la_cola_sigue_si_el_turno_empezo_entre_dos_lecturas() {
        let mut q = PromptQueue::default();
        q.push("a".into());
        q.push("b".into());
        assert_eq!(q.on_phase(Phase::Ready).as_deref(), Some("a"));
        // El aviso del prompt llegó y el agente terminó antes de que se viera "trabajando".
        q.turn_started();
        assert_eq!(q.on_phase(Phase::Ready).as_deref(), Some("b"));
    }

    #[test]
    fn enviar_ahora_quitar_y_limite() {
        let mut q = PromptQueue::default();
        for i in 0..MAX_QUEUE {
            assert!(q.push(format!("p{i}")));
        }
        assert!(!q.push("de más".into()));
        assert_eq!(q.front(), Some("p0"));
        assert_eq!(q.remove_front().as_deref(), Some("p0"));
        assert_eq!(q.take_now().as_deref(), Some("p1"));
        // Tras "Enviar ahora" no sale otro hasta que el agente trabaje en el enviado.
        assert_eq!(q.on_phase(Phase::Ready), None);
        assert_eq!(q.len(), MAX_QUEUE - 2);
    }
}

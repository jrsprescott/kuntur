//! "Instalar ganchos de Claude Code": qué se agrega a `~/.claude/settings.json` y cómo se escribe.
//!
//! Lógica pura sobre el texto del archivo ([`plan`]) más la escritura con copia de seguridad
//! ([`apply`]). Kuntur muestra el plan y solo llama a `apply` cuando el usuario pulsa "Instalar".
//! Nunca se reemplaza lo que el usuario ya tiene: se agrega un gancho por evento (si no está ya) y la
//! línea de estado solo si no hay otra.

use std::path::{Path, PathBuf};

use serde_json::{Map, Value, json};

/// Eventos de Claude Code que usa Kuntur y si llevan `matcher` (los de herramientas).
pub const HOOK_EVENTS: &[(&str, bool)] = &[
    ("SessionStart", false),
    ("UserPromptSubmit", false),
    ("PreToolUse", true),
    ("PostToolUse", true),
    ("PostToolUseFailure", true),
    ("PermissionRequest", true),
    ("Notification", false),
    ("Stop", false),
    ("SubagentStart", false),
    ("SubagentStop", false),
    ("SessionEnd", false),
    // 0.6.0 (nombres de la documentación oficial de hooks de Claude Code).
    ("StopFailure", false),
    ("Interrupt", false),
    ("PostModelSwitch", false),
    // 0.7.0: compactado del contexto y tareas.
    ("PostCompact", false),
    ("TaskCreated", false),
    ("TaskCompleted", false),
    // 0.7.2: un compañero del equipo de agentes queda libre.
    ("TeammateIdle", false),
];

/// Segundos máximos que Claude Code espera al gancho (tarda milisegundos).
pub const HOOK_TIMEOUT: u64 = 5;
/// `PreToolUse` espera más: el guardarraíl puede quedar esperando la decisión del usuario
/// ([`crate::ask::WAIT_SECS`]). Solo tarda si el comando es peligroso y Kuntur está abierto.
pub const GUARD_HOOK_TIMEOUT: u64 = crate::ask::WAIT_SECS + 10;

/// Tiempo de espera del gancho de Kuntur en ese evento.
pub fn timeout_for(event: &str) -> u64 {
    // `BeforeTool`: el mismo momento en Gemini CLI.
    if matches!(event, "PreToolUse" | "BeforeTool") {
        GUARD_HOOK_TIMEOUT
    } else {
        HOOK_TIMEOUT
    }
}

/// Qué pasa con la línea de estado.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum StatusLineChange {
    /// No había ninguna: se agrega la de Kuntur.
    Added,
    /// Ya está la de Kuntur.
    AlreadyKuntur,
    /// El usuario tiene otra (su comando): no se toca; el anillo de Claude queda sin datos.
    KeptExisting(String),
}

#[derive(Clone, Debug, PartialEq)]
pub struct InstallPlan {
    /// Eventos a los que se les agrega el gancho.
    pub added_events: Vec<String>,
    /// Eventos cuyo gancho de Kuntur ya estaba con un tiempo de espera corto y se alarga (el
    /// guardarraíl de `PreToolUse`).
    pub updated_events: Vec<String>,
    pub statusline: StatusLineChange,
    /// Comando que se registra (`C:/…/kuntur-hook.exe`).
    pub command: String,
    /// Fragmento JSON exacto que se agrega (para mostrarlo antes de confirmar).
    pub preview: String,
    /// Archivo completo después de instalar.
    pub new_text: String,
}

impl InstallPlan {
    /// ¿Hay algo que escribir?
    pub fn changes(&self) -> bool {
        !self.added_events.is_empty() || !self.updated_events.is_empty() || self.statusline == StatusLineChange::Added
    }
}

/// Comando para un ejecutable: barras `/` (sirven en Git Bash, cmd y PowerShell); entre comillas
/// solo si la ruta tiene espacios.
pub fn command_for(exe: &Path, arg: Option<&str>) -> String {
    let path = exe.to_string_lossy().replace('\\', "/");
    let path = if path.contains(' ') {
        format!("\"{path}\"")
    } else {
        path
    };
    match arg {
        Some(a) => format!("{path} {a}"),
        None => path,
    }
}

fn is_kuntur(command: &str) -> bool {
    command.to_ascii_lowercase().contains("kuntur-hook")
}

/// ¿Algún gancho del evento ya llama a kuntur-hook?
fn has_kuntur_hook(groups: &Value) -> bool {
    let ours = |h: &Value| h.get("command").and_then(Value::as_str).is_some_and(is_kuntur);
    groups.as_array().into_iter().flatten().any(|g| {
        // Un grupo con `hooks`, o (Antigravity) el comando directo en la lista del evento.
        ours(g) || g.get("hooks").and_then(Value::as_array).into_iter().flatten().any(ours)
    })
}

/// Alarga el tiempo de espera de los ganchos de Kuntur del evento si es menor que `min`. `true` si
/// cambió alguno.
fn raise_timeout(groups: &mut Value, min: u64) -> bool {
    let mut changed = false;
    for group in groups.as_array_mut().into_iter().flatten() {
        let Some(hooks) = group.get_mut("hooks").and_then(Value::as_array_mut) else {
            continue;
        };
        for hook in hooks {
            let ours = hook.get("command").and_then(Value::as_str).is_some_and(is_kuntur);
            let short = hook.get("timeout").and_then(Value::as_u64).is_none_or(|t| t < min);
            if ours
                && short
                && let Some(obj) = hook.as_object_mut()
            {
                obj.insert("timeout".into(), Value::from(min));
                changed = true;
            }
        }
    }
    changed
}

fn hook_group(command: &str, event: &str, matcher: bool) -> Value {
    let hook = json!({ "type": "command", "command": command, "timeout": timeout_for(event) });
    if matcher {
        json!({ "matcher": "*", "hooks": [hook] })
    } else {
        json!({ "hooks": [hook] })
    }
}

/// Plan de instalación sobre el contenido actual (`None` = el archivo no existe). Error si el archivo
/// no es un objeto JSON válido (no se toca).
pub fn plan(existing: Option<&str>, hook_exe: &Path) -> Result<InstallPlan, String> {
    let mut root = parse_root(existing, "settings.json")?;
    let command = command_for(hook_exe, None);
    let mut preview_hooks = Map::new();
    let mut added_events = Vec::new();
    let mut updated_events = Vec::new();

    let hooks = root.entry("hooks").or_insert_with(|| Value::Object(Map::new()));
    let Some(hooks) = hooks.as_object_mut() else {
        return Err("\"hooks\" de settings.json no es un objeto".into());
    };
    for &(event, matcher) in HOOK_EVENTS {
        let groups = hooks.entry(event).or_insert_with(|| Value::Array(Vec::new()));
        if has_kuntur_hook(groups) {
            if raise_timeout(groups, timeout_for(event)) {
                updated_events.push(event.to_string());
            }
            continue;
        }
        let Some(list) = groups.as_array_mut() else {
            return Err(format!("\"hooks.{event}\" de settings.json no es una lista"));
        };
        let group = hook_group(&command, event, matcher);
        list.push(group.clone());
        preview_hooks.insert(event.into(), Value::Array(vec![group]));
        added_events.push(event.to_string());
    }

    let status_command = command_for(hook_exe, Some("statusline"));
    let statusline = match root
        .get("statusLine")
        .and_then(|s| s.get("command"))
        .and_then(Value::as_str)
    {
        Some(c) if is_kuntur(c) => StatusLineChange::AlreadyKuntur,
        Some(c) => StatusLineChange::KeptExisting(c.to_string()),
        None => StatusLineChange::Added,
    };
    let mut preview = Map::new();
    if !preview_hooks.is_empty() {
        preview.insert("hooks".into(), Value::Object(preview_hooks));
    }
    if statusline == StatusLineChange::Added {
        let value = json!({ "type": "command", "command": status_command, "padding": 0 });
        root.insert("statusLine".into(), value.clone());
        preview.insert("statusLine".into(), value);
    }
    let mut new_text = serde_json::to_string_pretty(&Value::Object(root)).map_err(|e| e.to_string())?;
    new_text.push('\n');
    let preview = if preview.is_empty() {
        String::new()
    } else {
        serde_json::to_string_pretty(&Value::Object(preview)).map_err(|e| e.to_string())?
    };
    Ok(InstallPlan {
        added_events,
        updated_events,
        statusline,
        command,
        preview,
        new_text,
    })
}

/// Eventos de Codex que usa Kuntur (`~/.codex/hooks.json`, 0.7.0). Nombres de
/// <https://developers.openai.com/codex/hooks>; el stdin es como el de Claude Code.
pub const CODEX_EVENTS: &[&str] = &[
    "SessionStart",
    "UserPromptSubmit",
    "PreToolUse",
    "PostToolUse",
    "PermissionRequest",
    "Stop",
    "SubagentStart",
    "SubagentStop",
    "PostCompact",
    "Interrupt",
    "SessionEnd",
];

/// Argumento con el que Codex llama al gancho: así el evento queda a nombre de Codex.
pub const CODEX_ARG: &str = "codex";

/// Eventos de Gemini CLI que usa Kuntur (`~/.gemini/settings.json`, 0.7.2). Nombres de
/// <https://geminicli.com/docs/hooks/reference/>. Sin `BeforeModel` / `AfterModel`: llegan en cada
/// fragmento de la respuesta.
pub const GEMINI_EVENTS: &[&str] = &[
    "SessionStart",
    "BeforeAgent",
    "BeforeTool",
    "AfterTool",
    "AfterAgent",
    "Notification",
    "PreCompress",
    "SessionEnd",
];

/// Eventos de Antigravity CLI que usa Kuntur (`~/.gemini/config/hooks.json`, 0.7.2). Nombres de
/// <https://antigravity.google/docs/hooks/>.
pub const ANTIGRAVITY_EVENTS: &[&str] = &["SessionStart", "PreInvocation", "PreToolUse", "PostToolUse", "Stop"];

/// Nombre del grupo de ganchos de Kuntur en `hooks.json` de Antigravity (la clave de primer nivel).
pub const ANTIGRAVITY_GROUP: &str = "kuntur";

/// Codex corta `SessionEnd` e `Interrupt` a 3 s como máximo.
fn codex_timeout(event: &str) -> u64 {
    match event {
        "SessionEnd" | "Interrupt" => 3,
        e => timeout_for(e),
    }
}

/// Dónde y cómo se registran los ganchos de un agente.
struct Layout {
    /// Nombre del archivo, para los errores.
    file: &'static str,
    /// Clave de primer nivel que guarda los eventos (`hooks`, o el nombre del grupo en Antigravity).
    container: &'static str,
    events: &'static [&'static str],
    /// La entrada de la lista del evento para un comando.
    entry: fn(command: &str, event: &str) -> Value,
}

/// Codex: sin `matcher` (lo toma como expresión regular; sin él, vale para todas las herramientas).
fn codex_entry(command: &str, event: &str) -> Value {
    json!({ "hooks": [{ "type": "command", "command": command, "timeout": codex_timeout(event) }] })
}

/// Gemini CLI: tiempo de espera en milisegundos; con nombre, para `/hooks enable|disable kuntur`.
fn gemini_entry(command: &str, event: &str) -> Value {
    let ms = timeout_for(event).saturating_mul(1000);
    json!({ "hooks": [{ "name": "kuntur", "type": "command", "command": command, "timeout": ms }] })
}

/// Antigravity: `matcher` solo en los eventos de herramientas; en los demás, el comando va directo.
fn antigravity_entry(command: &str, event: &str) -> Value {
    let handler = json!({ "type": "command", "command": command, "timeout": timeout_for(event) });
    if event.ends_with("ToolUse") {
        json!({ "matcher": "*", "hooks": [handler] })
    } else {
        handler
    }
}

const CODEX: Layout = Layout {
    file: "hooks.json",
    container: "hooks",
    events: CODEX_EVENTS,
    entry: codex_entry,
};
const GEMINI: Layout = Layout {
    file: "settings.json",
    container: "hooks",
    events: GEMINI_EVENTS,
    entry: gemini_entry,
};
const ANTIGRAVITY: Layout = Layout {
    file: "hooks.json",
    container: ANTIGRAVITY_GROUP,
    events: ANTIGRAVITY_EVENTS,
    entry: antigravity_entry,
};

/// Plan para `hooks.json` de Codex (`~/.codex/hooks.json`). Sin línea de estado: Codex no tiene una
/// para programas externos.
pub fn plan_codex(existing: Option<&str>, hook_exe: &Path) -> Result<InstallPlan, String> {
    plan_layout(existing, &CODEX, &command_for(hook_exe, Some(CODEX_ARG)))
}

/// Plan para `~/.gemini/settings.json` de Gemini CLI (solo la clave `hooks`; el resto no se toca).
pub fn plan_gemini(existing: Option<&str>, hook_exe: &Path) -> Result<InstallPlan, String> {
    plan_layout(existing, &GEMINI, &command_for(hook_exe, Some("gemini")))
}

/// Plan para `~/.gemini/config/hooks.json` de Antigravity CLI: un grupo `kuntur` propio.
pub fn plan_antigravity(existing: Option<&str>, hook_exe: &Path) -> Result<InstallPlan, String> {
    plan_layout(existing, &ANTIGRAVITY, &command_for(hook_exe, Some("agy")))
}

/// Objeto JSON del archivo (`None` o vacío: uno nuevo). Error si no es un objeto (no se toca).
fn parse_root(existing: Option<&str>, file: &str) -> Result<Map<String, Value>, String> {
    // Los editores de Windows suelen guardar con BOM: no es parte del JSON.
    match existing.map(|t| t.trim_start_matches('\u{feff}').trim()) {
        None | Some("") => Ok(Map::new()),
        Some(text) => match serde_json::from_str::<Value>(text) {
            Ok(Value::Object(m)) => Ok(m),
            Ok(_) => Err(format!("{file} no es un objeto JSON")),
            Err(e) => Err(format!("{file} no es JSON válido: {e}")),
        },
    }
}

/// Agrega el gancho de Kuntur a cada evento de `layout` que no lo tenga. Lo del usuario se conserva.
fn plan_layout(existing: Option<&str>, layout: &Layout, command: &str) -> Result<InstallPlan, String> {
    let file = layout.file;
    let mut root = parse_root(existing, file)?;
    let mut preview_hooks = Map::new();
    let mut added_events = Vec::new();
    let mut updated_events = Vec::new();
    let container = root
        .entry(layout.container)
        .or_insert_with(|| Value::Object(Map::new()));
    let Some(events) = container.as_object_mut() else {
        return Err(format!("\"{}\" de {file} no es un objeto", layout.container));
    };
    for &event in layout.events {
        let groups = events.entry(event).or_insert_with(|| Value::Array(Vec::new()));
        if has_kuntur_hook(groups) {
            // El guardarraíl de Codex espera la decisión del usuario: su tiempo se alarga.
            if layout.events == CODEX_EVENTS && event == "PreToolUse" && raise_timeout(groups, codex_timeout(event)) {
                updated_events.push(event.to_string());
            }
            continue;
        }
        let Some(list) = groups.as_array_mut() else {
            return Err(format!("\"{}.{event}\" de {file} no es una lista", layout.container));
        };
        let entry = (layout.entry)(command, event);
        list.push(entry.clone());
        preview_hooks.insert(event.into(), Value::Array(vec![entry]));
        added_events.push(event.to_string());
    }
    let mut new_text = serde_json::to_string_pretty(&Value::Object(root)).map_err(|e| e.to_string())?;
    new_text.push('\n');
    let preview = if preview_hooks.is_empty() {
        String::new()
    } else {
        serde_json::to_string_pretty(&json!({ layout.container: preview_hooks })).map_err(|e| e.to_string())?
    };
    Ok(InstallPlan {
        added_events,
        updated_events,
        statusline: StatusLineChange::AlreadyKuntur,
        command: command.to_string(),
        preview,
        new_text,
    })
}

/// Plan para la línea de estado de Antigravity CLI (`~/.gemini/antigravity-cli/settings.json`,
/// <https://antigravity.google/docs/cli/statusline/>): se agrega solo si no hay otra. Trae el modelo
/// y el % de contexto con los mismos nombres que la de Claude Code.
pub fn plan_antigravity_statusline(existing: Option<&str>, hook_exe: &Path) -> Result<InstallPlan, String> {
    let mut root = parse_root(existing, "settings.json")?;
    let command = command_for(hook_exe, Some("statusline agy"));
    let statusline = match root
        .get("statusLine")
        .and_then(|s| s.get("command"))
        .and_then(Value::as_str)
    {
        Some(c) if is_kuntur(c) => StatusLineChange::AlreadyKuntur,
        Some(c) => StatusLineChange::KeptExisting(c.to_string()),
        // Hay una línea de estado sin comando de texto (otro tipo o a medio escribir): es del
        // usuario y no se toca.
        None if root.contains_key("statusLine") => StatusLineChange::KeptExisting("(sin comando)".into()),
        None => StatusLineChange::Added,
    };
    let mut preview = String::new();
    if statusline == StatusLineChange::Added {
        let value = json!({ "type": "command", "command": command, "padding": 0 });
        preview = serde_json::to_string_pretty(&json!({ "statusLine": value })).map_err(|e| e.to_string())?;
        root.insert("statusLine".into(), value);
    }
    let mut new_text = serde_json::to_string_pretty(&Value::Object(root)).map_err(|e| e.to_string())?;
    new_text.push('\n');
    Ok(InstallPlan {
        added_events: Vec::new(),
        updated_events: Vec::new(),
        statusline,
        command,
        preview,
        new_text,
    })
}

/// Ruta de la copia de seguridad: `settings.json.kuntur-<sello>.bak` junto al archivo.
pub fn backup_path(settings: &Path, stamp: &str) -> PathBuf {
    let name = settings
        .file_name()
        .map_or_else(|| "settings.json".into(), |n| n.to_string_lossy().into_owned());
    settings.with_file_name(format!("{name}.kuntur-{stamp}.bak"))
}

/// Escribe el plan: primero la copia de seguridad (si el archivo existía) y luego el archivo nuevo
/// (a través de un temporal, para no dejarlo a medias). Devuelve la ruta de la copia.
pub fn apply(settings: &Path, plan: &InstallPlan, stamp: &str) -> std::io::Result<Option<PathBuf>> {
    let backup = if settings.exists() {
        let b = backup_path(settings, stamp);
        std::fs::copy(settings, &b)?;
        Some(b)
    } else {
        if let Some(dir) = settings.parent() {
            std::fs::create_dir_all(dir)?;
        }
        None
    };
    let tmp = settings.with_extension("json.kuntur-tmp");
    std::fs::write(&tmp, &plan.new_text)?;
    std::fs::rename(&tmp, settings)?;
    Ok(backup)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn exe() -> PathBuf {
        PathBuf::from(r"C:\Programas\Kuntur\kuntur-hook.exe")
    }

    #[test]
    fn codex_agrega_sus_eventos_sin_matcher_y_respeta_lo_existente() {
        let existing = r#"{"hooks":{"Stop":[{"hooks":[{"type":"command","command":"notificar.exe"}]}]}}"#;
        let p = plan_codex(Some(existing), &exe()).unwrap();
        assert_eq!(p.added_events.len(), CODEX_EVENTS.len());
        assert!(p.changes());
        let v: Value = serde_json::from_str(&p.new_text).unwrap();
        let stop = v["hooks"]["Stop"].as_array().unwrap();
        assert_eq!(stop.len(), 2, "el gancho del usuario se conserva");
        assert_eq!(stop[0]["hooks"][0]["command"], "notificar.exe");
        let ours = &v["hooks"]["PreToolUse"][0];
        assert!(ours.get("matcher").is_none());
        assert_eq!(ours["hooks"][0]["command"], "C:/Programas/Kuntur/kuntur-hook.exe codex");
        assert_eq!(v["hooks"]["SessionEnd"][0]["hooks"][0]["timeout"], 3);
        // Segunda vez: nada que hacer.
        let again = plan_codex(Some(&p.new_text), &exe()).unwrap();
        assert!(!again.changes());
    }

    #[test]
    fn gemini_en_settings_con_milisegundos_y_sin_tocar_lo_demas() {
        let existing = r#"{"theme":"Dracula","hooks":{"BeforeTool":[{"matcher":"write_file","hooks":[{"type":"command","command":"check.sh"}]}]}}"#;
        let p = plan_gemini(Some(existing), &exe()).unwrap();
        assert_eq!(p.added_events.len(), GEMINI_EVENTS.len());
        let v: Value = serde_json::from_str(&p.new_text).unwrap();
        assert_eq!(v["theme"], "Dracula");
        let before = v["hooks"]["BeforeTool"].as_array().unwrap();
        assert_eq!(before.len(), 2, "el gancho del usuario se conserva");
        let ours = &before[1]["hooks"][0];
        assert_eq!(ours["command"], "C:/Programas/Kuntur/kuntur-hook.exe gemini");
        assert_eq!(ours["timeout"], GUARD_HOOK_TIMEOUT * 1000);
        assert_eq!(
            v["hooks"]["SessionStart"][0]["hooks"][0]["timeout"],
            HOOK_TIMEOUT * 1000
        );
        assert!(!plan_gemini(Some(&p.new_text), &exe()).unwrap().changes());
    }

    #[test]
    fn antigravity_grupo_propio_y_linea_de_estado() {
        let p = plan_antigravity(None, &exe()).unwrap();
        let v: Value = serde_json::from_str(&p.new_text).unwrap();
        let group = &v[ANTIGRAVITY_GROUP];
        assert_eq!(group["PreToolUse"][0]["matcher"], "*");
        assert_eq!(
            group["PreToolUse"][0]["hooks"][0]["command"],
            "C:/Programas/Kuntur/kuntur-hook.exe agy"
        );
        assert_eq!(group["Stop"][0]["command"], "C:/Programas/Kuntur/kuntur-hook.exe agy");
        assert!(group["Stop"][0].get("matcher").is_none());
        assert!(!plan_antigravity(Some(&p.new_text), &exe()).unwrap().changes());

        let s = plan_antigravity_statusline(Some(r#"{"model":"x"}"#), &exe()).unwrap();
        assert_eq!(s.statusline, StatusLineChange::Added);
        let v: Value = serde_json::from_str(&s.new_text).unwrap();
        assert_eq!(
            v["statusLine"]["command"],
            "C:/Programas/Kuntur/kuntur-hook.exe statusline agy"
        );
        let mine = r#"{"statusLine":{"type":"command","command":"mi-linea.sh"}}"#;
        let kept = plan_antigravity_statusline(Some(mine), &exe()).unwrap();
        assert_eq!(kept.statusline, StatusLineChange::KeptExisting("mi-linea.sh".into()));
        assert!(!kept.changes());
        let odd = plan_antigravity_statusline(Some(r#"{"statusLine":{"type":"otro"}}"#), &exe()).unwrap();
        assert!(matches!(odd.statusline, StatusLineChange::KeptExisting(_)));
        assert!(!odd.changes(), "una statusLine sin comando no se pisa");
    }

    #[test]
    fn archivo_nuevo_agrega_todos_los_eventos_y_la_linea_de_estado() {
        let p = plan(None, &exe()).unwrap();
        assert_eq!(p.added_events.len(), HOOK_EVENTS.len());
        assert_eq!(p.statusline, StatusLineChange::Added);
        assert_eq!(p.command, "C:/Programas/Kuntur/kuntur-hook.exe");
        let v: Value = serde_json::from_str(&p.new_text).unwrap();
        assert_eq!(
            v["hooks"]["PreToolUse"][0]["hooks"][0]["command"],
            "C:/Programas/Kuntur/kuntur-hook.exe"
        );
        assert_eq!(v["hooks"]["PreToolUse"][0]["matcher"], "*");
        assert!(v["hooks"]["Stop"][0].get("matcher").is_none());
        assert_eq!(v["hooks"]["Stop"][0]["hooks"][0]["timeout"], 5);
        assert_eq!(
            v["statusLine"]["command"],
            "C:/Programas/Kuntur/kuntur-hook.exe statusline"
        );
        assert!(p.preview.contains("SubagentStop"));
        assert!(p.changes());
    }

    #[test]
    fn conserva_lo_del_usuario_y_su_orden() {
        let existing = r#"{
  "model": "opus",
  "hooks": {
    "PreToolUse": [ { "matcher": "Bash", "hooks": [ { "type": "command", "command": "mi-script.sh" } ] } ]
  },
  "statusLine": { "type": "command", "command": "mi-linea.sh" },
  "zeta": 1,
  "alfa": 2
}"#;
        let p = plan(Some(existing), &exe()).unwrap();
        assert_eq!(p.statusline, StatusLineChange::KeptExisting("mi-linea.sh".into()));
        assert!(!p.preview.contains("statusLine"));
        let v: Value = serde_json::from_str(&p.new_text).unwrap();
        // El gancho del usuario sigue primero; el de Kuntur va después.
        assert_eq!(v["hooks"]["PreToolUse"][0]["hooks"][0]["command"], "mi-script.sh");
        assert_eq!(
            v["hooks"]["PreToolUse"][1]["hooks"][0]["command"],
            "C:/Programas/Kuntur/kuntur-hook.exe"
        );
        assert_eq!(v["statusLine"]["command"], "mi-linea.sh");
        let keys: Vec<&String> = v.as_object().unwrap().keys().collect();
        assert_eq!(keys, ["model", "hooks", "statusLine", "zeta", "alfa"]);
    }

    #[test]
    fn instalar_dos_veces_no_duplica() {
        let first = plan(None, &exe()).unwrap();
        let second = plan(Some(&first.new_text), &exe()).unwrap();
        assert_eq!(second.added_events, [] as [std::string::String; 0]);
        assert_eq!(second.statusline, StatusLineChange::AlreadyKuntur);
        assert!(!second.changes());
        assert_eq!(second.preview, "");
        assert_eq!(second.new_text, first.new_text);
    }

    #[test]
    fn pre_tool_use_espera_al_guardarrail_y_se_actualiza_el_viejo() {
        let p = plan(None, &exe()).unwrap();
        let v: Value = serde_json::from_str(&p.new_text).unwrap();
        assert_eq!(v["hooks"]["PreToolUse"][0]["hooks"][0]["timeout"], GUARD_HOOK_TIMEOUT);
        const { assert!(GUARD_HOOK_TIMEOUT > crate::ask::WAIT_SECS) };
        // Una instalación anterior (5 s en todos): solo se alarga el de Kuntur en PreToolUse.
        let viejo = r#"{"hooks": {
            "PreToolUse": [
                {"matcher": "Bash", "hooks": [{"type": "command", "command": "mio.sh", "timeout": 3}]},
                {"matcher": "*", "hooks": [{"type": "command", "command": "C:/K/kuntur-hook.exe", "timeout": 5}]}
            ],
            "Stop": [{"hooks": [{"type": "command", "command": "C:/K/kuntur-hook.exe", "timeout": 5}]}]
        }}"#;
        let p = plan(Some(viejo), &exe()).unwrap();
        assert_eq!(p.updated_events, ["PreToolUse"]);
        assert!(p.changes());
        let v: Value = serde_json::from_str(&p.new_text).unwrap();
        assert_eq!(v["hooks"]["PreToolUse"][0]["hooks"][0]["timeout"], 3);
        assert_eq!(v["hooks"]["PreToolUse"][1]["hooks"][0]["timeout"], GUARD_HOOK_TIMEOUT);
        assert_eq!(v["hooks"]["Stop"][0]["hooks"][0]["timeout"], 5);
        // Ya actualizado: nada que hacer en ese evento.
        let again = plan(Some(&p.new_text), &exe()).unwrap();
        assert!(again.updated_events.is_empty());
    }

    #[test]
    fn rutas_con_espacios_van_entre_comillas() {
        let c = command_for(
            Path::new(r"C:\Program Files\Kuntur\kuntur-hook.exe"),
            Some("statusline"),
        );
        assert_eq!(c, "\"C:/Program Files/Kuntur/kuntur-hook.exe\" statusline");
    }

    #[test]
    fn archivo_invalido_no_se_toca() {
        assert!(plan(Some("{ esto no es json"), &exe()).is_err());
        assert!(plan(Some("[1, 2]"), &exe()).is_err());
        assert!(plan(Some(r#"{"hooks": 3}"#), &exe()).is_err());
        assert!(plan(Some(r#"{"hooks": {"Stop": {}}}"#), &exe()).is_err());
        // Vacío cuenta como nuevo.
        assert!(plan(Some("  "), &exe()).is_ok());
        // Con BOM (como lo guarda el Bloc de notas o PowerShell 5.1) sí es válido.
        let p = plan(Some("\u{feff}{\"model\": \"opus\"}"), &exe()).unwrap();
        assert!(p.new_text.starts_with('{'));
        assert!(p.new_text.contains("\"model\": \"opus\""));
    }

    /// Siempre sobre una carpeta temporal: nunca contra `~/.claude`.
    #[test]
    fn escribe_con_copia_de_seguridad_en_un_archivo_temporal() {
        let dir = std::env::temp_dir().join(format!("kuntur-install-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let settings = dir.join(".claude").join("settings.json");
        // Sin archivo: se crea la carpeta y no hay copia.
        let p = plan(None, &exe()).unwrap();
        assert_eq!(apply(&settings, &p, "1").unwrap(), None);
        assert_eq!(std::fs::read_to_string(&settings).unwrap(), p.new_text);
        // Con archivo: copia idéntica al original.
        std::fs::write(&settings, r#"{"model": "sonnet"}"#).unwrap();
        let p = plan(Some(r#"{"model": "sonnet"}"#), &exe()).unwrap();
        let backup = apply(&settings, &p, "20261123-1200").unwrap().unwrap();
        assert!(backup.ends_with("settings.json.kuntur-20261123-1200.bak"));
        assert_eq!(std::fs::read_to_string(&backup).unwrap(), r#"{"model": "sonnet"}"#);
        let v: Value = serde_json::from_str(&std::fs::read_to_string(&settings).unwrap()).unwrap();
        assert_eq!(v["model"], "sonnet");
        assert!(v["hooks"]["SessionEnd"].is_array());
        assert!(!dir.join(".claude").join("settings.json.kuntur-tmp").exists());
        let _ = std::fs::remove_dir_all(&dir);
    }
}

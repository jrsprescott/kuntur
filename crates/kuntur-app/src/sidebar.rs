//! Lógica de la barra lateral tipo Finder (ronda 2): secciones plegables (Sesiones, Agentes,
//! Carpetas, Conexiones), carpetas favoritas y recientes, y el estado que se lee en cada fila. Sin
//! GPUI: se prueba aparte; la vista vive en `workspace/side_panel.rs`.

use kuntur_agents::{AgentState, ExactState};
use kuntur_ssh::LinkState;

use crate::agents_panel::AgentRow;
use crate::i18n::T;

/// Secciones de la barra, en el orden en que se ven.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Section {
    Sessions,
    Agents,
    Folders,
    Connections,
}

impl Section {
    pub const ALL: [Section; 4] = [
        Section::Sessions,
        Section::Agents,
        Section::Folders,
        Section::Connections,
    ];

    /// Clave estable en `config.toml` (lista de secciones plegadas).
    pub fn key(self) -> &'static str {
        match self {
            Section::Sessions => "sesiones",
            Section::Agents => "agentes",
            Section::Folders => "carpetas",
            Section::Connections => "conexiones",
        }
    }

    /// Título del encabezado.
    pub fn title(self) -> T {
        match self {
            Section::Sessions => T::SideSessions,
            Section::Agents => T::SideAgents,
            Section::Folders => T::SideFolders,
            Section::Connections => T::SideConnections,
        }
    }
}

/// ¿La sección está plegada? (`collapsed` = claves guardadas en la configuración.)
pub fn is_collapsed(collapsed: &[String], s: Section) -> bool {
    collapsed.iter().any(|k| k == s.key())
}

/// Pliega o despliega la sección.
pub fn toggle_collapsed(collapsed: &mut Vec<String>, s: Section) {
    if is_collapsed(collapsed, s) {
        collapsed.retain(|k| k != s.key());
    } else {
        collapsed.push(s.key().to_string());
    }
}

// ── Carpetas ────────────────────────────────────────────────────────────────

/// Carpetas recientes que se guardan como máximo.
pub const MAX_RECENT: usize = 10;
/// Recientes que se muestran (además de las favoritas): todas las que se recuerdan.
pub const SHOWN_RECENT: usize = MAX_RECENT;

/// Ruta comparable: separadores `/`, sin barra final (salvo la raíz). En Windows, sin mayúsculas.
fn normalize(path: &str) -> String {
    let unified = path.trim().replace('\\', "/");
    let trimmed = unified.trim_end_matches('/');
    let base = if trimmed.is_empty() { unified.as_str() } else { trimmed };
    if cfg!(windows) {
        base.to_lowercase()
    } else {
        base.to_string()
    }
}

/// ¿Las dos rutas son la misma carpeta? (`C:\a\` = `c:/a` en Windows.)
pub fn same_folder(a: &str, b: &str) -> bool {
    normalize(a) == normalize(b)
}

/// Anota `path` como la carpeta más reciente (sin duplicados, como mucho [`MAX_RECENT`]). No anota
/// vacíos ni `skip` (la carpeta de inicio: toda sesión nueva arranca ahí). `true` si cambió algo.
pub fn push_recent(recents: &mut Vec<String>, path: &str, skip: Option<&str>) -> bool {
    if path.trim().is_empty() || skip.is_some_and(|s| same_folder(s, path)) {
        return false;
    }
    if recents.first().is_some_and(|first| same_folder(first, path)) {
        return false;
    }
    recents.retain(|r| !same_folder(r, path));
    recents.insert(0, path.to_string());
    recents.truncate(MAX_RECENT);
    true
}

/// Marca o desmarca `path` como favorita. Devuelve si quedó como favorita.
pub fn toggle_favorite(favorites: &mut Vec<String>, path: &str) -> bool {
    if favorites.iter().any(|f| same_folder(f, path)) {
        favorites.retain(|f| !same_folder(f, path));
        false
    } else {
        favorites.push(path.to_string());
        true
    }
}

/// Una fila de la sección Carpetas.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FolderRow {
    pub path: String,
    pub favorite: bool,
}

/// Filas de Carpetas: primero las favoritas (en su orden), después las recientes que no lo son
/// (como mucho `max_recent`).
pub fn folder_rows(favorites: &[String], recents: &[String], max_recent: usize) -> Vec<FolderRow> {
    let favs = favorites.iter().map(|p| FolderRow {
        path: p.clone(),
        favorite: true,
    });
    let rest = recents
        .iter()
        .filter(|r| !favorites.iter().any(|f| same_folder(f, r)))
        .take(max_recent)
        .map(|p| FolderRow {
            path: p.clone(),
            favorite: false,
        });
    favs.chain(rest).collect()
}

/// Nombre corto de una carpeta: su último tramo ("nodoterm"); la raíz, tal cual ("C:\").
pub fn folder_label(path: &str) -> String {
    path.split(['/', '\\'])
        .rev()
        .find(|s| !s.is_empty() && !s.ends_with(':'))
        .map_or_else(|| path.trim().to_string(), str::to_string)
}

/// Sesión (local) que ya está en esa carpeta, para cambiar a ella en vez de abrir otra.
pub fn session_in_folder<'a>(sessions: impl IntoIterator<Item = (u64, &'a str)>, path: &str) -> Option<u64> {
    sessions
        .into_iter()
        .find(|(_, cwd)| same_folder(cwd, path))
        .map(|(id, _)| id)
}

// ── Agentes ─────────────────────────────────────────────────────────────────

/// Estado de un agente tal como se lee en su fila (el exacto si llegan eventos; si no, el de la
/// actividad de su terminal).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AgentStatus {
    Working,
    Permission,
    Reply,
    /// Sin eventos y sin salida reciente.
    Waiting,
    Done,
}

/// Color del estado.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tone {
    Ok,
    Warn,
    Muted,
}

impl AgentStatus {
    pub fn of(row: &AgentRow) -> Self {
        match (row.exact_state(), row.state) {
            (Some(ExactState::Working), _) | (None, AgentState::Working) => AgentStatus::Working,
            (Some(ExactState::Permission), _) => AgentStatus::Permission,
            (Some(ExactState::Reply), _) => AgentStatus::Reply,
            (Some(ExactState::Done), _) => AgentStatus::Done,
            (None, AgentState::Waiting) => AgentStatus::Waiting,
        }
    }

    pub fn label(self) -> T {
        match self {
            AgentStatus::Working => T::StatusWorking,
            AgentStatus::Permission => T::StatusPermission,
            AgentStatus::Reply => T::StatusReply,
            AgentStatus::Waiting => T::StatusWaiting,
            AgentStatus::Done => T::StatusDone,
        }
    }

    pub fn tone(self) -> Tone {
        match self {
            AgentStatus::Working => Tone::Ok,
            AgentStatus::Permission | AgentStatus::Reply | AgentStatus::Waiting => Tone::Warn,
            AgentStatus::Done => Tone::Muted,
        }
    }
}

// ── Conexiones ──────────────────────────────────────────────────────────────

/// Pestaña remota abierta con la conexión `name`: la conectada si hay varias, si no la primera.
pub fn tab_for_connection<'a>(
    tabs: impl IntoIterator<Item = (u64, &'a str, LinkState)>,
    name: &str,
) -> Option<(u64, LinkState)> {
    let mut found = None;
    for (id, conn, state) in tabs {
        if conn != name {
            continue;
        }
        if state == LinkState::Connected {
            return Some((id, state));
        }
        found.get_or_insert((id, state));
    }
    found
}

/// Color del punto de una conexión: verde conectada, ámbar conectando o preguntando, sin punto si no
/// hay pestaña y tenue si se cayó.
pub fn link_tone(state: Option<LinkState>) -> Option<Tone> {
    match state? {
        LinkState::Connected => Some(Tone::Ok),
        LinkState::Connecting | LinkState::Asking => Some(Tone::Warn),
        LinkState::Disconnected => Some(Tone::Muted),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn list(items: &[&str]) -> Vec<String> {
        items.iter().map(ToString::to_string).collect()
    }

    #[test]
    fn plegar_y_desplegar_secciones() {
        let mut c = Vec::new();
        assert!(!is_collapsed(&c, Section::Folders));
        toggle_collapsed(&mut c, Section::Folders);
        assert!(is_collapsed(&c, Section::Folders));
        assert!(!is_collapsed(&c, Section::Agents));
        assert_eq!(c, list(&["carpetas"]));
        toggle_collapsed(&mut c, Section::Folders);
        assert!(c.is_empty());
        // Claves únicas.
        let keys: std::collections::HashSet<_> = Section::ALL.iter().map(|s| s.key()).collect();
        assert_eq!(keys.len(), Section::ALL.len());
    }

    #[test]
    fn misma_carpeta_sin_barra_final() {
        assert!(same_folder(r"C:\demo\api\", r"C:\demo\api"));
        assert!(same_folder("C:/demo/api", r"C:\demo\api"));
        assert!(!same_folder(r"C:\demo\api", r"C:\demo\ap"));
        assert!(same_folder("/", "/"));
    }

    #[cfg(windows)]
    #[test]
    fn en_windows_sin_mayusculas() {
        assert!(same_folder(r"c:\Demo\API", r"C:\demo\api"));
    }

    #[test]
    fn recientes_sin_duplicados_y_con_limite() {
        let mut r = Vec::new();
        assert!(push_recent(&mut r, r"C:\demo\a", None));
        assert!(push_recent(&mut r, r"C:\demo\b", None));
        // La misma que ya está primera: nada cambia.
        assert!(!push_recent(&mut r, r"C:\demo\b\", None));
        // Una que ya estaba sube al principio, sin repetirse.
        assert!(push_recent(&mut r, r"C:\demo\a", None));
        assert_eq!(r, list(&[r"C:\demo\a", r"C:\demo\b"]));
        // Vacía o la carpeta de inicio: no se anotan.
        assert!(!push_recent(&mut r, "  ", None));
        assert!(!push_recent(&mut r, r"C:\inicio", Some(r"C:\inicio\")));
        for i in 0..20 {
            push_recent(&mut r, &format!(r"C:\demo\n{i}"), None);
        }
        assert_eq!(r.len(), MAX_RECENT);
        assert_eq!(r[0], r"C:\demo\n19");
    }

    #[test]
    fn favoritas_se_marcan_y_desmarcan() {
        let mut f = Vec::new();
        assert!(toggle_favorite(&mut f, r"C:\demo\a"));
        assert!(toggle_favorite(&mut f, r"C:\demo\b"));
        assert!(!toggle_favorite(&mut f, r"C:\demo\a\"));
        assert_eq!(f, list(&[r"C:\demo\b"]));
    }

    #[test]
    fn filas_de_carpetas_favoritas_primero() {
        let favs = list(&[r"C:\demo\fav"]);
        let recents = list(&[r"C:\demo\r1", r"C:\demo\fav", r"C:\demo\r2", r"C:\demo\r3"]);
        let rows = folder_rows(&favs, &recents, 2);
        let got: Vec<(&str, bool)> = rows.iter().map(|r| (r.path.as_str(), r.favorite)).collect();
        assert_eq!(
            got,
            [(r"C:\demo\fav", true), (r"C:\demo\r1", false), (r"C:\demo\r2", false)]
        );
        assert!(folder_rows(&[], &[], SHOWN_RECENT).is_empty());
    }

    #[test]
    fn nombre_corto_de_la_carpeta() {
        assert_eq!(folder_label(r"C:\demo\nodoterm"), "nodoterm");
        assert_eq!(folder_label(r"C:\demo\nodoterm\"), "nodoterm");
        assert_eq!(folder_label("/home/demo/api"), "api");
        assert_eq!(folder_label(r"C:\"), r"C:\");
        assert_eq!(folder_label("/"), "/");
    }

    #[test]
    fn cambia_a_la_sesion_que_ya_esta_en_la_carpeta() {
        let sessions = [(1, r"C:\demo\a"), (2, r"C:\demo\b\")];
        assert_eq!(session_in_folder(sessions, r"C:\demo\b"), Some(2));
        assert_eq!(session_in_folder(sessions, r"C:\demo\c"), None);
    }

    fn row(state: AgentState) -> AgentRow {
        AgentRow {
            session_id: 1,
            session_name: "web".into(),
            task: None,
            folder: None,
            docked: false,
            agent: "claude".into(),
            name: "Claude Code".into(),
            pid: 10,
            state,
            started_at: 0,
            exact: None,
        }
    }

    #[test]
    fn estado_del_agente_exacto_o_por_actividad() {
        use kuntur_agents::ExactTracker;
        use kuntur_hook::{EventKind, HookEvent};
        assert_eq!(AgentStatus::of(&row(AgentState::Working)), AgentStatus::Working);
        assert_eq!(AgentStatus::of(&row(AgentState::Waiting)), AgentStatus::Waiting);
        let mut r = row(AgentState::Working);
        let mut t = ExactTracker::default();
        let ev = |kind| HookEvent {
            pane: "k1".into(),
            kind,
            ..HookEvent::default()
        };
        t.apply(&ev(EventKind::Permission), 1);
        r.exact = t.get("k1").cloned();
        assert_eq!(AgentStatus::of(&r), AgentStatus::Permission);
        assert_eq!(AgentStatus::of(&r).tone(), Tone::Warn);
        t.apply(&ev(EventKind::Stop), 2);
        r.exact = t.get("k1").cloned();
        assert_eq!(AgentStatus::of(&r), AgentStatus::Done);
        assert_eq!(AgentStatus::of(&r).tone(), Tone::Muted);
        assert_eq!(AgentStatus::Working.tone(), Tone::Ok);
    }

    #[test]
    fn pestana_de_una_conexion_prefiere_la_conectada() {
        let tabs = [
            (1, "staging", LinkState::Disconnected),
            (2, "produccion", LinkState::Connecting),
            (3, "staging", LinkState::Connected),
        ];
        assert_eq!(tab_for_connection(tabs, "staging"), Some((3, LinkState::Connected)));
        assert_eq!(tab_for_connection(tabs, "produccion"), Some((2, LinkState::Connecting)));
        assert_eq!(tab_for_connection(tabs, "gpu-lab"), None);
        assert_eq!(link_tone(None), None);
        assert_eq!(link_tone(Some(LinkState::Connected)), Some(Tone::Ok));
        assert_eq!(link_tone(Some(LinkState::Asking)), Some(Tone::Warn));
        assert_eq!(link_tone(Some(LinkState::Disconnected)), Some(Tone::Muted));
    }
}

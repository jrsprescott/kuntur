//! Qué carpetas puede escribir un agente aislado (lógica pura, sin tocar el disco salvo lo que se
//! le pasa en [`Roots`]).
//!
//! Regla de oro: nunca se marca una carpeta "grande" (la raíz de una unidad, la carpeta personal
//! entera, Windows, Archivos de programa…): marcarla dejaría escribir en casi todo, que es justo lo
//! que el modo aislado quiere impedir.

use std::path::{Path, PathBuf};

/// Carpetas del sistema y del usuario que sirven para decidir qué se puede marcar.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Roots {
    /// `%USERPROFILE%`.
    pub home: Option<PathBuf>,
    /// `%SystemRoot%`, `%ProgramFiles%`, `%ProgramFiles(x86)%`, `%ProgramData%`…: ni ellas ni nada
    /// dentro de ellas.
    pub forbidden: Vec<PathBuf>,
}

impl Roots {
    /// Las del proceso actual (variables de entorno de Windows).
    pub fn from_env() -> Self {
        let var = |name: &str| std::env::var_os(name).filter(|v| !v.is_empty()).map(PathBuf::from);
        let forbidden = [
            "SystemRoot",
            "ProgramFiles",
            "ProgramFiles(x86)",
            "ProgramW6432",
            "ProgramData",
        ]
        .iter()
        .filter_map(|n| var(n))
        .collect();
        Self {
            home: var("USERPROFILE").or_else(|| var("HOME")),
            forbidden,
        }
    }
}

/// Por qué una carpeta no se puede marcar como escribible.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum Rejected {
    #[error("la ruta no es absoluta: {0}")]
    NotAbsolute(String),
    #[error("las carpetas de red no se aíslan: {0}")]
    Network(String),
    #[error("es la raíz de una unidad: {0}")]
    DriveRoot(String),
    #[error("es la carpeta personal o la contiene: {0}")]
    Home(String),
    #[error("es una carpeta del sistema: {0}")]
    System(String),
}

/// Forma comparable de una ruta de Windows: minúsculas, `\` como separador, sin `\` final, sin
/// `.` y resolviendo `..` (sin tocar el disco).
pub fn normalize(path: &Path) -> String {
    let text = path.to_string_lossy().replace('/', "\\");
    let text = text.strip_prefix(r"\\?\").unwrap_or(&text);
    let mut parts: Vec<&str> = Vec::new();
    let unc = text.starts_with(r"\\");
    for part in text.split('\\').filter(|p| !p.is_empty()) {
        match part {
            "." => {}
            // Nunca se sube por encima de la unidad (o del servidor y recurso compartido).
            ".." => {
                if parts.len() > if unc { 2 } else { 1 } {
                    parts.pop();
                }
            }
            p => parts.push(p),
        }
    }
    let joined = parts.join("\\").to_lowercase();
    if unc {
        format!(r"\\{joined}")
    } else if parts.len() == 1 {
        // `C:` → `c:\` (la raíz).
        format!("{joined}\\")
    } else {
        joined
    }
}

/// `inner` es `outer` o está dentro de ella (comparando rutas normalizadas).
pub fn is_within(inner: &Path, outer: &Path) -> bool {
    let (i, o) = (normalize(inner), normalize(outer));
    let o = o.trim_end_matches('\\');
    i == o || i.trim_end_matches('\\') == o || i.starts_with(&format!("{o}\\"))
}

/// Valida una carpeta para marcarla escribible. Devuelve la ruta tal cual (sin normalizar) si se
/// puede.
pub fn check_writable(path: &Path, roots: &Roots) -> Result<PathBuf, Rejected> {
    let shown = path.display().to_string();
    let norm = normalize(path);
    if norm.starts_with(r"\\") {
        return Err(Rejected::Network(shown));
    }
    let bytes = norm.as_bytes();
    let has_drive = bytes.len() >= 2 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':';
    if !has_drive {
        return Err(Rejected::NotAbsolute(shown));
    }
    if norm.len() <= 3 {
        return Err(Rejected::DriveRoot(shown));
    }
    if let Some(home) = &roots.home
        && is_within(home, path)
    {
        return Err(Rejected::Home(shown));
    }
    if roots.forbidden.iter().any(|f| is_within(path, f) || is_within(f, path)) {
        return Err(Rejected::System(shown));
    }
    // `C:\Users` (la carpeta de todos los perfiles) también es demasiado.
    if let Some(home) = roots.home.as_deref().and_then(Path::parent)
        && is_within(home, path)
    {
        return Err(Rejected::Home(shown));
    }
    Ok(path.to_path_buf())
}

/// Carpetas de configuración de los agentes conocidos, relativas a la carpeta personal. Solo se
/// marcan las que ya existen (no se crean carpetas de agentes que no están instalados).
pub const AGENT_CONFIG_DIRS: &[&str] = &[
    ".claude",
    ".codex",
    r".config\opencode",
    r".local\share\opencode",
    r".local\state\opencode",
    r".cache\opencode",
];

/// Archivos sueltos de la carpeta personal que los agentes reescriben (se marcan sin herencia).
pub const AGENT_CONFIG_FILES: &[&str] = &[".claude.json"];

/// Qué se marca para una sesión aislada.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct WritePlan {
    /// Carpetas escribibles (con herencia), sin repetidas ni anidadas.
    pub dirs: Vec<PathBuf>,
    /// Archivos sueltos escribibles.
    pub files: Vec<PathBuf>,
    /// Carpetas pedidas que no se aceptaron, con el motivo (para avisar al usuario).
    pub rejected: Vec<Rejected>,
}

/// Arma el plan: la carpeta del proyecto, las de configuración de los agentes que existan (según
/// `exists`), los archivos de configuración sueltos y las extra del usuario. Lo que no pasa
/// [`check_writable`] queda en `rejected`.
pub fn write_plan(project: &Path, extra: &[PathBuf], roots: &Roots, exists: &dyn Fn(&Path) -> bool) -> WritePlan {
    let mut plan = WritePlan::default();
    let mut wanted: Vec<PathBuf> = vec![project.to_path_buf()];
    if let Some(home) = &roots.home {
        wanted.extend(AGENT_CONFIG_DIRS.iter().map(|d| home.join(d)).filter(|d| exists(d)));
        plan.files = AGENT_CONFIG_FILES
            .iter()
            .map(|f| home.join(f))
            .filter(|f| exists(f))
            .collect();
    }
    wanted.extend(extra.iter().cloned());
    for dir in wanted {
        match check_writable(&dir, roots) {
            Ok(d) => plan.dirs.push(d),
            Err(e) => plan.rejected.push(e),
        }
    }
    plan.dirs = dedupe_nested(plan.dirs);
    plan
}

/// Quita repetidas y las que están dentro de otra de la lista (la de afuera ya las cubre). Conserva
/// el orden de la primera aparición.
pub fn dedupe_nested(dirs: Vec<PathBuf>) -> Vec<PathBuf> {
    let mut out: Vec<PathBuf> = Vec::with_capacity(dirs.len());
    for dir in dirs {
        if out.iter().any(|o| is_within(&dir, o)) {
            continue;
        }
        out.retain(|o| !is_within(o, &dir));
        out.push(dir);
    }
    out
}

/// Variables de entorno que se agregan al agente aislado: su carpeta temporal (dentro de
/// `LocalLow`, que ya es de integridad baja), la marca `KUNTUR_AISLADO` y cachés que de otro modo
/// irían a carpetas que no puede escribir.
pub fn sandbox_env(temp: &Path, cache: &Path) -> Vec<(String, String)> {
    let temp = temp.display().to_string();
    vec![
        ("TEMP".into(), temp.clone()),
        ("TMP".into(), temp),
        (crate::ENV_MARK.into(), "1".into()),
        // npx (servidores MCP) guarda su caché en %LOCALAPPDATA%, que el agente aislado no puede
        // escribir.
        ("npm_config_cache".into(), cache.join("npm").display().to_string()),
        // El actualizador de Claude Code escribe en ~/.local: fallaría en cada arranque.
        ("DISABLE_AUTOUPDATER".into(), "1".into()),
    ]
}

/// `%USERPROFILE%\AppData\LocalLow\Kuntur` (de integridad baja de fábrica).
pub fn low_base(home: &Path) -> PathBuf {
    home.join("AppData").join("LocalLow").join("Kuntur")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn roots() -> Roots {
        Roots {
            home: Some(PathBuf::from(r"C:\Users\Ana")),
            forbidden: vec![
                PathBuf::from(r"C:\Windows"),
                PathBuf::from(r"C:\Program Files"),
                PathBuf::from(r"C:\ProgramData"),
            ],
        }
    }

    #[test]
    fn normaliza_rutas() {
        assert_eq!(normalize(Path::new(r"C:\Proyectos\Web\")), r"c:\proyectos\web");
        assert_eq!(normalize(Path::new("c:/proyectos/./web")), r"c:\proyectos\web");
        assert_eq!(normalize(Path::new(r"C:\a\b\..\c")), r"c:\a\c");
        assert_eq!(normalize(Path::new(r"C:\..\..")), r"c:\");
        assert_eq!(normalize(Path::new(r"C:\")), r"c:\");
        assert_eq!(normalize(Path::new(r"\\?\D:\Repo")), r"d:\repo");
        assert_eq!(normalize(Path::new(r"\\srv\comp\x")), r"\\srv\comp\x");
    }

    #[test]
    fn dentro_de_otra() {
        assert!(is_within(Path::new(r"C:\a\b"), Path::new(r"c:\A")));
        assert!(is_within(Path::new(r"C:\a"), Path::new(r"C:\a\")));
        assert!(!is_within(Path::new(r"C:\ab"), Path::new(r"C:\a")));
        assert!(is_within(Path::new(r"C:\a"), Path::new(r"C:\")));
    }

    #[test]
    fn acepta_carpetas_de_proyecto() {
        let r = roots();
        assert!(check_writable(Path::new(r"D:\DESARROLLO\kuntur"), &r).is_ok());
        assert!(check_writable(Path::new(r"C:\Users\Ana\proyectos\web"), &r).is_ok());
        assert!(check_writable(Path::new(r"C:\Users\Ana\.claude"), &r).is_ok());
    }

    #[test]
    fn rechaza_carpetas_grandes() {
        let r = roots();
        assert!(matches!(
            check_writable(Path::new(r"C:\"), &r),
            Err(Rejected::DriveRoot(_))
        ));
        assert!(matches!(
            check_writable(Path::new("D:"), &r),
            Err(Rejected::DriveRoot(_))
        ));
        assert!(matches!(
            check_writable(Path::new(r"C:\Users\Ana"), &r),
            Err(Rejected::Home(_))
        ));
        assert!(matches!(
            check_writable(Path::new(r"c:\users\ana\"), &r),
            Err(Rejected::Home(_))
        ));
        assert!(matches!(
            check_writable(Path::new(r"C:\Users"), &r),
            Err(Rejected::Home(_))
        ));
        assert!(matches!(
            check_writable(Path::new(r"C:\Users\Ana\proyectos\.."), &r),
            Err(Rejected::Home(_))
        ));
        assert!(matches!(
            check_writable(Path::new(r"C:\Windows\Temp"), &r),
            Err(Rejected::System(_))
        ));
        assert!(matches!(
            check_writable(Path::new(r"C:\Program Files\X"), &r),
            Err(Rejected::System(_))
        ));
        assert!(matches!(
            check_writable(Path::new(r"\\srv\comp\x"), &r),
            Err(Rejected::Network(_))
        ));
        assert!(matches!(
            check_writable(Path::new(r"proyecto"), &r),
            Err(Rejected::NotAbsolute(_))
        ));
    }

    #[test]
    fn plan_con_configuracion_de_agentes() {
        let r = roots();
        let existing = [r"C:\Users\Ana\.claude", r"C:\Users\Ana\.claude.json"];
        let exists = |p: &Path| existing.iter().any(|e| Path::new(e) == p);
        let plan = write_plan(
            Path::new(r"D:\repo"),
            &[PathBuf::from(r"D:\repo\sub"), PathBuf::from(r"C:\")],
            &r,
            &exists,
        );
        assert_eq!(
            plan.dirs,
            vec![PathBuf::from(r"D:\repo"), PathBuf::from(r"C:\Users\Ana\.claude")]
        );
        assert_eq!(plan.files, vec![PathBuf::from(r"C:\Users\Ana\.claude.json")]);
        assert_eq!(plan.rejected, vec![Rejected::DriveRoot(r"C:\".into())]);
    }

    #[test]
    fn proyecto_prohibido_queda_rechazado() {
        let plan = write_plan(Path::new(r"C:\Users\Ana"), &[], &roots(), &|_| false);
        assert!(plan.dirs.is_empty());
        assert_eq!(plan.rejected.len(), 1);
    }

    #[test]
    fn sin_repetidas_ni_anidadas() {
        let d = dedupe_nested(vec![
            PathBuf::from(r"D:\a\b"),
            PathBuf::from(r"D:\c"),
            PathBuf::from(r"d:\A"),
            PathBuf::from(r"D:\c\"),
        ]);
        assert_eq!(d, vec![PathBuf::from(r"D:\c"), PathBuf::from(r"d:\A")]);
    }

    #[test]
    fn entorno_del_agente() {
        let env = sandbox_env(Path::new(r"C:\L\tmp"), Path::new(r"C:\L\cache"));
        let get = |k: &str| env.iter().find(|(n, _)| n == k).map(|(_, v)| v.as_str());
        assert_eq!(get("TEMP"), Some(r"C:\L\tmp"));
        assert_eq!(get("TMP"), Some(r"C:\L\tmp"));
        assert_eq!(get("KUNTUR_AISLADO"), Some("1"));
        assert_eq!(get("npm_config_cache"), Some(r"C:\L\cache\npm"));
    }
}

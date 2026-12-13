//! Preparación del worktree de un agente (mejora 5, 2026-12): copiar lo que lista `.worktreeinclude`
//! en la raíz del repositorio (`.env`, certificados… que git no versiona y por eso no llegan al
//! worktree) y encontrar el script de preparación (`kuntur-setup.ps1` o `.kuntur/setup.ps1`).
//!
//! Formato de `.worktreeinclude`, estilo `.gitignore` simple: una regla por línea; `#` comenta; `!`
//! niega (gana la última regla que coincide); `/` al final = solo carpetas; con `/` al principio o en
//! medio se mide desde la raíz, sin `/` coincide con el nombre a cualquier profundidad; `*`, `?` y
//! `**`. Una carpeta que coincide se copia entera.
//!
//! Seguridad: solo rutas DENTRO del repositorio. Se descartan las reglas absolutas (`C:\…`, `\\…`)
//! o con `..`; nunca se siguen enlaces simbólicos ni *junctions* (ni al leer del repositorio ni al
//! escribir en el worktree); nunca se sobreescribe un archivo que ya existe. Todo tiene tope (archivos,
//! bytes y entradas recorridas). Sin UI: la app lo llama en segundo plano.

use std::fs;
use std::io;
use std::path::{Component, Path, PathBuf};

/// Nombre del archivo de reglas en la raíz del repositorio.
pub const INCLUDE_FILE: &str = ".worktreeinclude";
/// Scripts de preparación que se buscan (en este orden), relativos a la raíz.
pub const SETUP_SCRIPTS: [&str; 2] = ["kuntur-setup.ps1", ".kuntur/setup.ps1"];
/// Archivos que se copian como mucho.
pub const MAX_FILES: usize = 5_000;
/// Bytes que se copian como mucho (1 GiB).
pub const MAX_BYTES: u64 = 1 << 30;
/// Entradas del repositorio que se recorren como mucho buscando coincidencias.
pub const MAX_VISITED: usize = 50_000;
/// Profundidad máxima de carpetas.
const MAX_DEPTH: usize = 24;
/// Carpetas pesadas en las que no se busca un patrón sin carpeta (`*.pem`), salvo que una regla
/// las nombre (entonces se copian enteras).
const HEAVY_DIRS: [&str; 9] = [
    ".git",
    "node_modules",
    "target",
    ".venv",
    "venv",
    "__pycache__",
    ".next",
    "dist",
    "build",
];

/// Una regla de `.worktreeinclude` ya validada.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Rule {
    /// Partes del patrón separadas por `/` (sin vacías).
    parts: Vec<String>,
    /// Se mide desde la raíz (tenía `/` al principio o en medio).
    anchored: bool,
    /// Solo carpetas (terminaba en `/`).
    dir_only: bool,
    /// Regla negada (`!`).
    pub negated: bool,
}

/// Reglas leídas y líneas descartadas por inseguras o inválidas.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Rules {
    pub rules: Vec<Rule>,
    pub rejected: Vec<String>,
}

/// ¿Una línea apunta fuera del repositorio? (absoluta, unidad, UNC o con `..`).
fn escapes_repo(pattern: &str) -> bool {
    let p = pattern.replace('\\', "/");
    let drive = p.len() >= 2 && p.as_bytes()[1] == b':' && p.as_bytes()[0].is_ascii_alphabetic();
    drive || p.starts_with("//") || p.starts_with('~') || p.split('/').any(|c| c == "..")
}

/// Lee el texto de `.worktreeinclude`.
pub fn parse(text: &str) -> Rules {
    let mut out = Rules::default();
    for raw in text.lines() {
        let line = raw.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let (negated, body) = match line.strip_prefix('!') {
            Some(rest) => (true, rest.trim()),
            None => (false, line),
        };
        if body.is_empty() || escapes_repo(body) || body.chars().any(char::is_control) {
            out.rejected.push(line.to_string());
            continue;
        }
        let body = body.replace('\\', "/");
        let dir_only = body.ends_with('/');
        let trimmed = body.trim_end_matches('/');
        let anchored = trimmed.contains('/');
        let parts: Vec<String> = trimmed
            .split('/')
            .filter(|p| !p.is_empty() && *p != ".")
            .map(str::to_string)
            .collect();
        if parts.is_empty() {
            out.rejected.push(line.to_string());
            continue;
        }
        out.rules.push(Rule {
            parts,
            anchored,
            dir_only,
            negated,
        });
    }
    out
}

/// `*` y `?` dentro de una parte de la ruta (sin `/`). Sin distinguir mayúsculas (Windows).
pub fn glob_match(pattern: &str, text: &str) -> bool {
    let p: Vec<char> = pattern.to_lowercase().chars().collect();
    let t: Vec<char> = text.to_lowercase().chars().collect();
    let (mut pi, mut ti) = (0, 0);
    let mut star: Option<(usize, usize)> = None;
    while ti < t.len() {
        if pi < p.len() && (p[pi] == '?' || p[pi] == t[ti]) {
            pi += 1;
            ti += 1;
        } else if pi < p.len() && p[pi] == '*' {
            star = Some((pi, ti));
            pi += 1;
        } else if let Some((sp, st)) = star {
            pi = sp + 1;
            ti = st + 1;
            star = Some((sp, st + 1));
        } else {
            return false;
        }
    }
    p[pi..].iter().all(|&c| c == '*')
}

/// Partes del patrón (con `**`) contra las partes de la ruta, enteras.
fn match_parts(pat: &[String], path: &[&str]) -> bool {
    match pat.split_first() {
        None => path.is_empty(),
        Some((first, rest)) if first == "**" => (0..=path.len()).any(|i| match_parts(rest, &path[i..])),
        Some((first, rest)) => path
            .split_first()
            .is_some_and(|(p, prest)| glob_match(first, p) && match_parts(rest, prest)),
    }
}

/// Partes del patrón contra el principio de la ruta: ¿la ruta puede ser madre de algo que
/// coincida? (para no recorrer carpetas que nunca darán nada).
fn could_match_below(pat: &[String], path: &[&str]) -> bool {
    match (pat.split_first(), path.split_first()) {
        (_, None) => true,
        (None, Some(_)) => false,
        (Some((first, _)), Some(_)) if first == "**" => true,
        (Some((first, rest)), Some((p, prest))) => glob_match(first, p) && could_match_below(rest, prest),
    }
}

impl Rule {
    /// ¿La regla coincide con la ruta relativa (`a/b/c`, separada por `/`)?
    pub fn matches(&self, rel: &str, is_dir: bool) -> bool {
        if self.dir_only && !is_dir {
            return false;
        }
        let path: Vec<&str> = rel.split('/').filter(|p| !p.is_empty()).collect();
        if self.anchored {
            match_parts(&self.parts, &path)
        } else {
            // Sin `/`: el nombre, a cualquier profundidad.
            path.last().is_some_and(|name| match_parts(&self.parts, &[name]))
        }
    }

    /// ¿Vale la pena entrar en la carpeta `rel` buscando coincidencias de esta regla?
    fn descend(&self, rel: &str) -> bool {
        if !self.anchored {
            return true;
        }
        let path: Vec<&str> = rel.split('/').filter(|p| !p.is_empty()).collect();
        could_match_below(&self.parts, &path)
    }
}

impl Rules {
    /// Decide la ruta: `Some(true)` incluida, `Some(false)` excluida por una negación, `None` sin
    /// regla. Gana la última que coincide (como en `.gitignore`).
    pub fn decide(&self, rel: &str, is_dir: bool) -> Option<bool> {
        self.rules
            .iter()
            .rev()
            .find(|r| r.matches(rel, is_dir))
            .map(|r| !r.negated)
    }

    /// ¿Hay que entrar en la carpeta `rel` (que no coincidió entera)?
    fn should_descend(&self, rel: &str, name: &str) -> bool {
        let heavy = HEAVY_DIRS.iter().any(|h| h.eq_ignore_ascii_case(name));
        self.rules
            .iter()
            .filter(|r| !r.negated)
            .any(|r| r.descend(rel) && (r.anchored || !heavy))
    }
}

/// ¿Es una ruta relativa simple (solo nombres, sin `..`, raíz, unidad ni `.`)?
pub fn is_safe_relative(rel: &Path) -> bool {
    let mut any = false;
    for c in rel.components() {
        match c {
            Component::Normal(_) => any = true,
            _ => return false,
        }
    }
    any
}

/// ¿Es un enlace (simbólico o *junction*, cualquier punto de reanálisis)?
fn is_link(meta: &fs::Metadata) -> bool {
    if meta.file_type().is_symlink() {
        return true;
    }
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x400;
        if meta.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0 {
            return true;
        }
    }
    false
}

/// Destino seguro dentro de `root`: la ruta relativa es simple y ninguna carpeta intermedia que ya
/// exista es un enlace (escribir a través de uno podría salir del worktree). `None` si no es seguro.
pub fn safe_dest(root: &Path, rel: &Path) -> Option<PathBuf> {
    if !is_safe_relative(rel) {
        return None;
    }
    let mut cur = root.to_path_buf();
    let parts: Vec<_> = rel.components().collect();
    for (i, c) in parts.iter().enumerate() {
        cur.push(c);
        match fs::symlink_metadata(&cur) {
            Ok(meta) if is_link(&meta) => return None,
            // Una carpeta intermedia que existe como archivo: no se puede escribir debajo.
            Ok(meta) if i + 1 < parts.len() && !meta.is_dir() => return None,
            _ => {}
        }
    }
    Some(cur)
}

/// Lo que hizo la preparación.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct IncludeReport {
    /// Archivos copiados (relativos).
    pub copied: Vec<PathBuf>,
    /// Ya existían en el worktree: no se tocaron.
    pub existing: usize,
    /// Enlaces simbólicos o *junctions* que no se siguieron.
    pub links: usize,
    /// Reglas descartadas por inseguras o inválidas.
    pub rejected: Vec<String>,
    /// Se llegó a algún tope (archivos, bytes o entradas recorridas).
    pub truncated: bool,
    pub errors: Vec<String>,
}

struct Copier<'a> {
    repo: &'a Path,
    worktree: &'a Path,
    rules: &'a Rules,
    report: IncludeReport,
    bytes: u64,
    visited: usize,
}

impl Copier<'_> {
    fn full(&mut self) -> bool {
        let full = self.report.copied.len() >= MAX_FILES || self.bytes >= MAX_BYTES || self.visited >= MAX_VISITED;
        if full {
            self.report.truncated = true;
        }
        full
    }

    /// Recorre la carpeta `rel` del repositorio. `whole`: una carpeta madre coincidió y se copia
    /// todo lo de abajo (salvo lo negado).
    fn walk(&mut self, rel: &Path, whole: bool, depth: usize) {
        if depth > MAX_DEPTH || self.full() {
            self.report.truncated |= depth > MAX_DEPTH;
            return;
        }
        let dir = self.repo.join(rel);
        let Ok(entries) = fs::read_dir(&dir) else {
            return;
        };
        let mut entries: Vec<_> = entries.filter_map(Result::ok).collect();
        entries.sort_by_key(fs::DirEntry::file_name);
        for entry in entries {
            if self.full() {
                return;
            }
            self.visited += 1;
            let name = entry.file_name();
            let name_str = name.to_string_lossy().into_owned();
            // El `.git` del repositorio (carpeta o archivo) nunca se copia.
            if depth == 0 && name_str.eq_ignore_ascii_case(".git") {
                continue;
            }
            let child = rel.join(&name);
            let rel_str = child.to_string_lossy().replace('\\', "/");
            // `symlink_metadata`: no sigue el enlace.
            let Ok(meta) = fs::symlink_metadata(entry.path()) else {
                continue;
            };
            let link = is_link(&meta);
            // Un enlace a carpeta cuenta como carpeta para las reglas (`enlace/`), pero no se sigue.
            let is_dir = meta.is_dir() || (link && entry.path().is_dir());
            let decision = self.rules.decide(&rel_str, is_dir);
            let included = decision.unwrap_or(whole);
            if link {
                if included {
                    self.report.links += 1;
                }
                continue;
            }
            if is_dir {
                if included {
                    self.walk(&child, true, depth + 1);
                } else if decision != Some(false) && self.rules.should_descend(&rel_str, &name_str) {
                    self.walk(&child, false, depth + 1);
                }
            } else if included && meta.is_file() {
                self.copy(&child, meta.len());
            }
        }
    }

    fn copy(&mut self, rel: &Path, len: u64) {
        let Some(dest) = safe_dest(self.worktree, rel) else {
            self.report.links += 1;
            return;
        };
        if fs::symlink_metadata(&dest).is_ok() {
            self.report.existing += 1;
            return;
        }
        if self.bytes.saturating_add(len) > MAX_BYTES {
            self.report.truncated = true;
            return;
        }
        let result = (|| -> io::Result<()> {
            if let Some(parent) = dest.parent() {
                fs::create_dir_all(parent)?;
            }
            let mut input = fs::File::open(self.repo.join(rel))?;
            // `create_new`: si apareció entre la comprobación y ahora, no se sobreescribe.
            let mut output = fs::OpenOptions::new().write(true).create_new(true).open(&dest)?;
            io::copy(&mut input, &mut output)?;
            Ok(())
        })();
        match result {
            Ok(()) => {
                self.bytes += len;
                self.report.copied.push(rel.to_path_buf());
            }
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => self.report.existing += 1,
            Err(e) => self.report.errors.push(format!("{}: {e}", rel.display())),
        }
    }
}

/// Copia del repositorio al worktree lo que lista `.worktreeinclude` (si existe). Nunca
/// sobreescribe ni sigue enlaces; ver el comentario del módulo.
pub fn copy_included(repo: &Path, worktree: &Path) -> IncludeReport {
    let file = repo.join(INCLUDE_FILE);
    // El archivo de reglas tampoco puede ser un enlace (podría apuntar a cualquier lado).
    let text = match fs::symlink_metadata(&file) {
        Ok(meta) if meta.is_file() && !is_link(&meta) => fs::read_to_string(&file).unwrap_or_default(),
        _ => return IncludeReport::default(),
    };
    let rules = parse(&text);
    let mut copier = Copier {
        repo,
        worktree,
        rules: &rules,
        report: IncludeReport {
            rejected: rules.rejected.clone(),
            ..IncludeReport::default()
        },
        bytes: 0,
        visited: 0,
    };
    if !rules.rules.is_empty() {
        copier.walk(Path::new(""), false, 0);
    }
    copier.report
}

/// Script de preparación del worktree: el del worktree (versionado) o, si no, el de la raíz del
/// repositorio. Debe ser un archivo común (no un enlace).
pub fn setup_script(worktree: &Path, repo: &Path) -> Option<PathBuf> {
    [worktree, repo].into_iter().find_map(|root| {
        SETUP_SCRIPTS.iter().find_map(|rel| {
            let path = safe_dest(root, Path::new(rel))?;
            fs::symlink_metadata(&path)
                .ok()
                .filter(|m| m.is_file() && !is_link(m))
                .map(|_| path)
        })
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rules(text: &str) -> Rules {
        parse(text)
    }

    #[test]
    fn comodines() {
        assert!(glob_match("*.env", "dev.env"));
        assert!(glob_match(".env*", ".env.local"));
        assert!(glob_match("*", ".env"));
        assert!(glob_match("a?c", "abc"));
        assert!(glob_match("*.PEM", "cert.pem"), "sin distinguir mayúsculas");
        assert!(!glob_match("*.env", "env"));
        assert!(!glob_match("a?c", "ac"));
        assert!(glob_match("a*b*c", "a-x-b-y-c"));
        assert!(!glob_match("a*b*c", "a-x-b-y"));
    }

    #[test]
    fn reglas_estilo_gitignore() {
        let r = rules("# comentario\n\n.env\n*.pem\nconfig/local.toml\n/secrets/\n!prueba.pem\ncerts/**/*.key\n");
        assert_eq!(r.rules.len(), 6);
        assert!(r.rejected.is_empty());
        // Sin `/`: el nombre a cualquier profundidad.
        assert_eq!(r.decide(".env", false), Some(true));
        assert_eq!(r.decide("web/app/.env", false), Some(true));
        assert_eq!(r.decide("a/b/cert.pem", false), Some(true));
        // La negación posterior gana.
        assert_eq!(r.decide("x/prueba.pem", false), Some(false));
        // Con `/`: desde la raíz.
        assert_eq!(r.decide("config/local.toml", false), Some(true));
        assert_eq!(r.decide("web/config/local.toml", false), None);
        // `/` al final: solo carpetas.
        assert_eq!(r.decide("secrets", true), Some(true));
        assert_eq!(r.decide("secrets", false), None);
        // `**`: cualquier cantidad de carpetas.
        assert_eq!(r.decide("certs/a.key", false), Some(true));
        assert_eq!(r.decide("certs/x/y/a.key", false), Some(true));
        assert_eq!(r.decide("otros/a.key", false), None);
    }

    #[test]
    fn rutas_maliciosas_se_descartan() {
        let r = rules(
            "..\\secreto.txt\n../fuera\nC:\\Windows\\win.ini\nc:/x\n\\\\servidor\\c$\\x\n//servidor/x\na/../../b\n~/.ssh/id_rsa\n!..\\x\n.env\n",
        );
        assert_eq!(r.rules.len(), 1, "solo .env es válida: {r:?}");
        assert_eq!(r.rejected.len(), 9);
        // `/` al principio NO es absoluta: es "desde la raíz del repositorio" (como en gitignore).
        let anclada = rules("/.env\n");
        assert_eq!(anclada.rules.len(), 1);
        assert_eq!(anclada.decide(".env", false), Some(true));
        assert_eq!(anclada.decide("sub/.env", false), None);
    }

    #[test]
    fn rutas_relativas_seguras() {
        assert!(is_safe_relative(Path::new("a/b.txt")));
        assert!(is_safe_relative(Path::new(".env")));
        assert!(!is_safe_relative(Path::new("")));
        assert!(!is_safe_relative(Path::new("../a")));
        assert!(!is_safe_relative(Path::new("a/../../b")));
        assert!(!is_safe_relative(Path::new("./a")));
        #[cfg(windows)]
        {
            assert!(!is_safe_relative(Path::new(r"C:\Windows")));
            assert!(!is_safe_relative(Path::new(r"\\servidor\c$")));
            assert!(!is_safe_relative(Path::new(r"\raiz")));
        }
        #[cfg(not(windows))]
        assert!(!is_safe_relative(Path::new("/etc/passwd")));
    }

    #[test]
    fn no_recorre_carpetas_que_no_pueden_coincidir() {
        let r = rules("config/dev/.env\n*.pem\n");
        assert!(r.should_descend("config", "config"));
        assert!(r.should_descend("config/dev", "dev"));
        // `*.pem` (sin carpeta) busca en todas, salvo en las pesadas.
        assert!(r.should_descend("src", "src"));
        assert!(!r.should_descend("node_modules", "node_modules"));
        let solo_anclada = rules("config/dev/.env\n");
        assert!(!solo_anclada.should_descend("src", "src"));
        // Una regla que nombra la carpeta pesada sí entra (y la copia entera).
        assert_eq!(rules("node_modules/\n").decide("node_modules", true), Some(true));
    }

    fn tmp(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("kuntur-wtinc-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    /// Prueba de integración en %TEMP%: copia, no sobreescribe, no sigue enlaces.
    #[test]
    fn copia_en_un_repositorio_temporal() {
        let base = tmp("copia");
        let (repo, wt, fuera) = (base.join("repo"), base.join("wt"), base.join("fuera"));
        for d in [&repo, &wt, &fuera] {
            fs::create_dir_all(d).unwrap();
        }
        fs::create_dir_all(repo.join("web").join("certs")).unwrap();
        fs::create_dir_all(repo.join("node_modules").join("x")).unwrap();
        fs::create_dir_all(repo.join(".git")).unwrap();
        fs::write(repo.join(".env"), "SECRETO=1").unwrap();
        fs::write(repo.join("web").join(".env"), "WEB=1").unwrap();
        fs::write(repo.join("web").join("certs").join("a.pem"), "pem").unwrap();
        fs::write(repo.join("web").join("certs").join("prueba.pem"), "no").unwrap();
        fs::write(repo.join("node_modules").join("x").join("c.pem"), "no").unwrap();
        fs::write(repo.join(".git").join("config"), "no").unwrap();
        fs::write(repo.join("leeme.txt"), "no").unwrap();
        fs::write(fuera.join("robado.pem"), "fuera del repo").unwrap();
        fs::write(
            repo.join(INCLUDE_FILE),
            ".env\n*.pem\n!prueba.pem\n../fuera/robado.pem\nenlace/\n",
        )
        .unwrap();
        // En el worktree ya hay un .env: no se toca.
        fs::write(wt.join(".env"), "PROPIO").unwrap();
        // Enlace a una carpeta fuera del repositorio (junction en Windows, symlink en Unix).
        let link_ok = make_dir_link(&repo.join("enlace"), &fuera);

        let report = copy_included(&repo, &wt);
        let mut copied: Vec<String> = report
            .copied
            .iter()
            .map(|p| p.to_string_lossy().replace('\\', "/"))
            .collect();
        copied.sort();
        assert_eq!(copied, vec!["web/.env", "web/certs/a.pem"], "{report:?}");
        assert_eq!(report.existing, 1);
        assert_eq!(report.rejected, vec!["../fuera/robado.pem".to_string()]);
        assert_eq!(fs::read_to_string(wt.join(".env")).unwrap(), "PROPIO");
        assert!(!wt.join("node_modules").exists());
        assert!(!wt.join(".git").exists());
        assert!(!wt.join("robado.pem").exists());
        if link_ok {
            assert_eq!(report.links, 1, "el enlace no se sigue");
            assert!(!wt.join("enlace").exists());
        }
        // Una segunda vez no copia nada (ya existen).
        let again = copy_included(&repo, &wt);
        assert!(again.copied.is_empty());
        assert_eq!(again.existing, 3);
        let _ = fs::remove_dir_all(&base);
    }

    /// Un enlace dentro del worktree no sirve para escribir fuera.
    #[test]
    fn no_escribe_a_traves_de_un_enlace_del_worktree() {
        let base = tmp("destino");
        let (repo, wt, fuera) = (base.join("repo"), base.join("wt"), base.join("fuera"));
        for d in [&repo, &wt, &fuera] {
            fs::create_dir_all(d).unwrap();
        }
        fs::create_dir_all(repo.join("cfg")).unwrap();
        fs::write(repo.join("cfg").join(".env"), "X").unwrap();
        fs::write(repo.join(INCLUDE_FILE), "cfg/.env\n").unwrap();
        if make_dir_link(&wt.join("cfg"), &fuera) {
            assert_eq!(safe_dest(&wt, Path::new("cfg/.env")), None);
            let report = copy_included(&repo, &wt);
            assert!(report.copied.is_empty(), "{report:?}");
            assert!(!fuera.join(".env").exists(), "no escribió fuera del worktree");
        }
        assert_eq!(safe_dest(&wt, Path::new("../x")), None);
        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn script_de_preparacion() {
        let base = tmp("script");
        let (repo, wt) = (base.join("repo"), base.join("wt"));
        fs::create_dir_all(repo.join(".kuntur")).unwrap();
        fs::create_dir_all(&wt).unwrap();
        assert_eq!(setup_script(&wt, &repo), None);
        fs::write(repo.join(".kuntur").join("setup.ps1"), "Write-Host hola").unwrap();
        assert_eq!(setup_script(&wt, &repo), Some(repo.join(".kuntur").join("setup.ps1")));
        // El del worktree (versionado) gana.
        fs::write(wt.join("kuntur-setup.ps1"), "Write-Host wt").unwrap();
        assert_eq!(setup_script(&wt, &repo), Some(wt.join("kuntur-setup.ps1")));
        let _ = fs::remove_dir_all(&base);
    }

    /// Crea un enlace a una carpeta: *junction* en Windows (no pide permisos), symlink en Unix.
    /// `false` si el sistema no lo permitió (la parte de la prueba se omite).
    fn make_dir_link(link: &Path, target: &Path) -> bool {
        #[cfg(windows)]
        {
            std::process::Command::new("cmd")
                .args(["/C", "mklink", "/J"])
                .arg(link)
                .arg(target)
                .output()
                .is_ok_and(|o| o.status.success())
        }
        #[cfg(unix)]
        {
            std::os::unix::fs::symlink(target, link).is_ok()
        }
    }
}

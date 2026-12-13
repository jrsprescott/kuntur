//! Bienvenida en una sesión nueva (Ronda 2, propuesta 10): la lógica pura (qué carpetas recientes
//! mostrar, la línea de `cd` para cada shell, la rama de git de una carpeta y qué teclas la cierran).
//! El dibujo y el estado por sesión están en `workspace/welcome_view.rs`.

use std::path::Path;

use kuntur_agents::{ShellFlavor, quote_arg};
use kuntur_complete::folders::Folder;
use kuntur_complete::history::dir_key;
use kuntur_term::Mods;

/// Carpetas recientes (sin contar las favoritas) que se muestran como mucho: las mismas que recuerda
/// la barra lateral.
pub const MAX_FOLDERS: usize = crate::sidebar::MAX_RECENT;
/// Agentes instalados que se ofrecen como mucho.
pub const MAX_AGENTS: usize = 4;

/// Las carpetas más recientes de la memoria de carpetas (la de `cd` del autocompletado), de la más
/// nueva a la más vieja (a igual hora, la más visitada), sin la carpeta actual y solo las que
/// `exists` confirma (las borradas o de un disco desconectado no se ofrecen).
pub fn pick_recent(folders: &[Folder], cwd: Option<&str>, max: usize, exists: impl Fn(&str) -> bool) -> Vec<String> {
    let here = cwd.map(dir_key);
    let mut sorted: Vec<&Folder> = folders.iter().collect();
    sorted.sort_by(|a, b| b.last.cmp(&a.last).then(b.visits.cmp(&a.visits)));
    let mut seen: Vec<String> = Vec::new();
    let mut out = Vec::new();
    for f in sorted {
        if out.len() >= max {
            break;
        }
        let key = dir_key(&f.path);
        if f.path.trim().is_empty() || here.as_deref() == Some(key.as_str()) || seen.contains(&key) {
            continue;
        }
        seen.push(key);
        if exists(&f.path) {
            out.push(f.path.clone());
        }
    }
    out
}

/// Carpetas que ofrece la bienvenida, en orden: primero las favoritas (en su orden), después las
/// recientes de la barra lateral y, si no alcanzan, las de la memoria de `cd`, hasta `max_recent`
/// que no sean favoritas. Sin repetidas, sin `skip` (la carpeta donde arranca la sesión; una favorita
/// sí se queda) y solo las que `exists` confirma.
pub fn welcome_folders(
    favorites: &[String],
    recents: &[String],
    remembered: &[Folder],
    skip: Option<&str>,
    max_recent: usize,
    exists: impl Fn(&str) -> bool,
) -> Vec<String> {
    let skip = skip.map(dir_key);
    let mut seen: Vec<String> = Vec::new();
    let mut out = Vec::new();
    for path in favorites {
        let key = dir_key(path);
        if path.trim().is_empty() || seen.contains(&key) {
            continue;
        }
        seen.push(key);
        if exists(path) {
            out.push(path.clone());
        }
    }
    let favs = out.len();
    let remembered = pick_recent(remembered, None, usize::MAX, |_| true);
    for path in recents.iter().chain(&remembered) {
        if out.len() - favs >= max_recent {
            break;
        }
        let key = dir_key(path);
        if path.trim().is_empty() || skip.as_deref() == Some(key.as_str()) || seen.contains(&key) {
            continue;
        }
        seen.push(key);
        if exists(path) {
            out.push(path.clone());
        }
    }
    out
}

/// ¿`path` está entre las favoritas? (misma carpeta aunque cambien mayúsculas o la barra final.)
pub fn is_favorite(favorites: &[String], path: &str) -> bool {
    let key = dir_key(path);
    favorites.iter().any(|f| dir_key(f) == key)
}

/// Nombre que se ve de una carpeta: su último componente (`C:\` queda tal cual).
pub fn folder_name(path: &str) -> String {
    let trimmed = path.trim_end_matches(['\\', '/']);
    match trimmed.rsplit(['\\', '/']).next() {
        Some(name) if !name.is_empty() && !name.ends_with(':') => name.to_string(),
        _ => path.to_string(),
    }
}

/// Línea (sin Enter) que lleva el shell a `path`. cmd necesita `/d` para cambiar de unidad.
pub fn cd_line(path: &str, shell: ShellFlavor) -> String {
    let quoted = quote_arg(path, shell);
    match shell {
        ShellFlavor::Cmd => format!("cd /d {quoted}"),
        ShellFlavor::PowerShell | ShellFlavor::Posix => format!("cd {quoted}"),
    }
}

/// Rama de un `HEAD` de git (`ref: refs/heads/main` → `main`); `None` si está desacoplado.
pub fn branch_from_head(head: &str) -> Option<String> {
    let rest = head.trim().strip_prefix("ref:")?.trim();
    let branch = rest.strip_prefix("refs/heads/")?;
    (!branch.is_empty()).then(|| branch.to_string())
}

/// Carpeta de git de un `.git` que es archivo (worktrees y submódulos: `gitdir: <ruta>`), relativa
/// a la carpeta del repositorio si no es absoluta.
pub fn gitdir_from_file(text: &str, repo: &Path) -> Option<std::path::PathBuf> {
    let dir = text.trim().strip_prefix("gitdir:")?.trim();
    if dir.is_empty() {
        return None;
    }
    let dir = Path::new(dir);
    Some(if dir.is_absolute() {
        dir.to_path_buf()
    } else {
        repo.join(dir)
    })
}

/// Rama actual si `dir` es la raíz de un repositorio de git (solo lee `.git/HEAD`; nada de procesos).
pub fn git_branch(dir: &Path) -> Option<String> {
    let dot_git = dir.join(".git");
    let git_dir = if dot_git.is_dir() {
        dot_git
    } else {
        gitdir_from_file(&std::fs::read_to_string(&dot_git).ok()?, dir)?
    };
    branch_from_head(&std::fs::read_to_string(git_dir.join("HEAD")).ok()?)
}

/// Qué hace una tecla (que llega a la terminal) con la bienvenida a la vista.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum KeyEffect {
    /// Esc: la cierra y no sigue al shell.
    Close,
    /// El usuario empezó a escribir (o mandó una tecla al programa): se cierra y la tecla sigue.
    Dismiss,
    /// Atajo de Kuntur (Ctrl+Shift+…, Ctrl+Tab, Ctrl+1…9, la acoplada…): la bienvenida se queda.
    Keep,
    /// Alt+1…9: ir a la carpeta n.º `n` de la tarjeta (desde 0) y no seguir al shell.
    Open(usize),
}

/// Efecto de una tecla (nombre de GPUI: `a`, `enter`, `escape`, `tab`…) con sus modificadores.
pub fn key_effect(key: &str, mods: Mods) -> KeyEffect {
    let Mods { ctrl, alt, shift } = mods;
    if key == "escape" && !ctrl && !shift && !alt {
        return KeyEffect::Close;
    }
    if ctrl && shift {
        return KeyEffect::Keep;
    }
    if alt
        && !ctrl
        && !shift
        && let Some(n) = key.parse::<usize>().ok().filter(|n| (1..=9).contains(n))
    {
        return KeyEffect::Open(n - 1);
    }
    // Ctrl + letra va al programa (Ctrl+C, Ctrl+L…); Ctrl + otra cosa es de Kuntur (Ctrl+Tab,
    // Ctrl+1, Ctrl+`, Ctrl+, Ctrl+= …).
    if ctrl && !alt {
        let mut chars = key.chars();
        let letter = matches!((chars.next(), chars.next()), (Some(c), None) if c.is_alphabetic());
        return if letter { KeyEffect::Dismiss } else { KeyEffect::Keep };
    }
    KeyEffect::Dismiss
}

#[cfg(test)]
mod tests {
    use super::*;

    fn folder(path: &str, visits: u32, last: u64) -> Folder {
        Folder {
            path: path.into(),
            visits,
            last,
        }
    }

    #[test]
    fn recientes_primero_sin_la_actual_ni_las_que_no_existen() {
        let folders = [
            folder(r"C:\demo\viejo", 50, 10),
            folder(r"C:\demo\nuevo", 1, 300),
            folder(r"C:\demo\actual", 9, 400),
            folder(r"C:\demo\borrado", 3, 200),
            folder(r"C:\demo\medio", 2, 100),
            folder(r"C:\demo\medio-mas", 7, 100),
        ];
        let exists = |p: &str| !p.ends_with("borrado");
        let got = pick_recent(&folders, Some(r"c:\DEMO\actual\"), 3, exists);
        assert_eq!(got, [r"C:\demo\nuevo", r"C:\demo\medio-mas", r"C:\demo\medio"]);
    }

    #[test]
    fn sin_memoria_no_hay_recientes() {
        assert!(pick_recent(&[], None, MAX_FOLDERS, |_| true).is_empty());
        let only_here = [folder(r"C:\demo", 1, 1)];
        assert!(pick_recent(&only_here, Some(r"C:\demo"), MAX_FOLDERS, |_| true).is_empty());
    }

    fn list(items: &[&str]) -> Vec<String> {
        items.iter().map(|s| (*s).to_string()).collect()
    }

    #[test]
    fn favoritas_primero_y_recientes_hasta_el_maximo() {
        let favorites = list(&[r"C:\demo\fav", r"C:\demo\borrado-fav", r"C:\inicio"]);
        let recents = list(&[
            r"C:\demo\a",
            r"C:\DEMO\FAV\",
            r"C:\inicio",
            r"C:\demo\borrado",
            r"C:\demo\b",
        ]);
        let remembered = [
            folder(r"C:\demo\c", 1, 50),
            folder(r"C:\demo\a", 9, 90),
            folder(r"C:\demo\d", 1, 10),
        ];
        let exists = |p: &str| !p.contains("borrado");
        let got = welcome_folders(&favorites, &recents, &remembered, Some(r"C:\inicio\"), 3, exists);
        // La carpeta de inicio queda si es favorita; como reciente, no.
        assert_eq!(
            got,
            [r"C:\demo\fav", r"C:\inicio", r"C:\demo\a", r"C:\demo\b", r"C:\demo\c"]
        );
        let all = welcome_folders(&[], &recents, &remembered, None, MAX_FOLDERS, exists);
        assert_eq!(all.len(), 6);
    }

    #[test]
    fn favorita_sin_importar_mayusculas() {
        let favorites = list(&[r"C:\demo\Fav"]);
        assert!(is_favorite(&favorites, r"c:\demo\fav\"));
        assert!(!is_favorite(&favorites, r"C:\demo\otra"));
    }

    #[test]
    fn nombre_de_la_carpeta() {
        assert_eq!(folder_name(r"C:\proyectos\web-tienda"), "web-tienda");
        assert_eq!(folder_name(r"C:\proyectos\web-tienda\"), "web-tienda");
        assert_eq!(folder_name("/home/demo/api"), "api");
        assert_eq!(folder_name(r"C:\"), r"C:\");
    }

    #[test]
    fn cd_segun_el_shell() {
        assert_eq!(cd_line(r"C:\Windows", ShellFlavor::PowerShell), r"cd C:\Windows");
        assert_eq!(
            cd_line(r"C:\Mis datos\o'neil", ShellFlavor::PowerShell),
            r"cd 'C:\Mis datos\o''neil'"
        );
        assert_eq!(cd_line(r"D:\Mis datos", ShellFlavor::Cmd), r#"cd /d "D:\Mis datos""#);
        assert_eq!(
            cd_line("/home/demo/mi carpeta", ShellFlavor::Posix),
            "cd '/home/demo/mi carpeta'"
        );
    }

    #[test]
    fn rama_del_head() {
        assert_eq!(branch_from_head("ref: refs/heads/main\n").as_deref(), Some("main"));
        assert_eq!(
            branch_from_head("ref: refs/heads/feat/pagos").as_deref(),
            Some("feat/pagos")
        );
        assert_eq!(branch_from_head("6b8aa59c0ffee\n"), None);
        assert_eq!(branch_from_head(""), None);
    }

    #[test]
    fn gitdir_de_un_worktree() {
        let repo = Path::new(r"C:\demo\wt");
        assert_eq!(
            gitdir_from_file("gitdir: ../repo/.git/worktrees/wt\n", repo),
            Some(repo.join("../repo/.git/worktrees/wt"))
        );
        assert_eq!(gitdir_from_file("otra cosa", repo), None);
    }

    #[test]
    fn rama_leida_del_disco() {
        let dir = std::env::temp_dir().join(format!("kuntur-welcome-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join(".git")).unwrap();
        std::fs::write(dir.join(".git").join("HEAD"), "ref: refs/heads/demo\n").unwrap();
        assert_eq!(git_branch(&dir).as_deref(), Some("demo"));
        assert_eq!(git_branch(&dir.join("no-existe")), None);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Modificadores por letra: `c` = Ctrl, `s` = Shift, `a` = Alt.
    fn m(flags: &str) -> Mods {
        Mods {
            ctrl: flags.contains('c'),
            alt: flags.contains('a'),
            shift: flags.contains('s'),
        }
    }

    #[test]
    fn teclas_que_la_cierran() {
        assert_eq!(key_effect("escape", m("")), KeyEffect::Close);
        assert_eq!(key_effect("a", m("")), KeyEffect::Dismiss);
        assert_eq!(key_effect("enter", m("")), KeyEffect::Dismiss);
        assert_eq!(key_effect("up", m("")), KeyEffect::Dismiss);
        assert_eq!(key_effect("c", m("c")), KeyEffect::Dismiss);
        // AltGr (Ctrl+Alt) escribe texto.
        assert_eq!(key_effect("q", m("ca")), KeyEffect::Dismiss);
        // Atajos de Kuntur.
        assert_eq!(key_effect("p", m("cs")), KeyEffect::Keep);
        assert_eq!(key_effect("space", m("cs")), KeyEffect::Keep);
        assert_eq!(key_effect("tab", m("c")), KeyEffect::Keep);
        assert_eq!(key_effect("`", m("c")), KeyEffect::Keep);
        assert_eq!(key_effect("1", m("c")), KeyEffect::Keep);
        assert_eq!(key_effect(",", m("c")), KeyEffect::Keep);
        // Alt+1…9 abre una carpeta; Alt+0, Alt+letra o AltGr+número siguen al shell.
        assert_eq!(key_effect("1", m("a")), KeyEffect::Open(0));
        assert_eq!(key_effect("9", m("a")), KeyEffect::Open(8));
        assert_eq!(key_effect("0", m("a")), KeyEffect::Dismiss);
        assert_eq!(key_effect("b", m("a")), KeyEffect::Dismiss);
        assert_eq!(key_effect("2", m("ca")), KeyEffect::Dismiss);
    }
}

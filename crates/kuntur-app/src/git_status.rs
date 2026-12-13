//! Estado de git por carpeta (Fase 1, mejora 1): rama, cambios sin confirmar (●), commits por subir
//! y por bajar respecto de la rama remota (↑N ↓M) y líneas cambiadas en el árbol de trabajo (+A −B).
//!
//! Aquí está la lógica pura (leer la salida de `git status --porcelain=v2 --branch` y de
//! `git diff --numstat`, los textos y la caché acotada con su antirrebote) y la lectura en sí, que
//! lanza `git` sin ventana y con límite de tiempo. Nunca se llama al dibujar: la vista
//! (`workspace/git_view.rs`) pide las lecturas en segundo plano y dibuja lo que hay en la caché.

use std::io::Read;
use std::path::Path;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use kuntur_complete::history::dir_key;

use crate::i18n::{Lang, T, tr};

/// Carpetas que recuerda la caché como mucho (las de la bienvenida, la barra lateral y las sesiones
/// caben de sobra).
pub const CACHE_SIZE: usize = 32;
/// Antirrebote: una carpeta se vuelve a leer como mucho una vez cada tanto.
pub const MIN_INTERVAL: Duration = Duration::from_secs(5);
/// Límite de tiempo de cada proceso `git` (un repositorio enorme o un disco de red no traban nada).
pub const TIMEOUT: Duration = Duration::from_secs(2);

/// Estado de un repositorio de git.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct GitStatus {
    /// Rama actual; `None` con el `HEAD` desacoplado.
    pub branch: Option<String>,
    /// Rama remota que sigue (`origin/main`), si tiene.
    pub upstream: Option<String>,
    /// Commits por subir y por bajar respecto de `upstream`.
    pub ahead: u32,
    pub behind: u32,
    /// Archivos con cambios sin confirmar (incluye los nuevos sin seguimiento).
    pub changed: u32,
    /// Líneas agregadas y quitadas en el árbol de trabajo respecto de `HEAD`.
    pub added: u32,
    pub removed: u32,
}

impl GitStatus {
    /// ¿Hay cambios sin confirmar?
    pub fn dirty(&self) -> bool {
        self.changed > 0
    }

    /// "↑2 ↓1" (solo las partes mayores que cero); `None` si está al día o no tiene rama remota.
    pub fn ahead_behind(&self) -> Option<String> {
        let mut parts = Vec::new();
        if self.ahead > 0 {
            parts.push(format!("↑{}", self.ahead));
        }
        if self.behind > 0 {
            parts.push(format!("↓{}", self.behind));
        }
        (!parts.is_empty()).then(|| parts.join(" "))
    }

    /// ("+12", "−3") si hay líneas cambiadas.
    pub fn lines(&self) -> Option<(String, String)> {
        (self.added > 0 || self.removed > 0).then(|| (format!("+{}", self.added), format!("−{}", self.removed)))
    }

    /// Texto del tooltip: rama, cambios, commits por subir/bajar y líneas, una cosa por línea.
    pub fn summary(&self, lang: Lang) -> String {
        let mut out = Vec::new();
        out.push(match &self.branch {
            Some(b) => format!("{} {b}", tr(lang, T::GitBranch)),
            None => tr(lang, T::GitDetached).to_string(),
        });
        out.push(if self.dirty() {
            format!("● {} {}", self.changed, tr(lang, T::GitChangedFiles))
        } else {
            tr(lang, T::GitClean).to_string()
        });
        match &self.upstream {
            Some(up) if self.ahead > 0 || self.behind > 0 => out.push(format!(
                "↑{} {} · ↓{} {} ({up})",
                self.ahead,
                tr(lang, T::GitToPush),
                self.behind,
                tr(lang, T::GitToPull)
            )),
            Some(up) => out.push(format!("{} {up}", tr(lang, T::GitUpToDate))),
            None => out.push(tr(lang, T::GitNoUpstream).to_string()),
        }
        if let Some((plus, minus)) = self.lines() {
            out.push(format!("{plus} {minus} {}", tr(lang, T::GitLines)));
        }
        out.join("\n")
    }
}

/// Lee la salida de `git status --porcelain=v2 --branch` (sin las líneas cambiadas).
pub fn parse_status(text: &str) -> GitStatus {
    let mut status = GitStatus::default();
    for line in text.lines() {
        if let Some(header) = line.strip_prefix("# ") {
            let (key, value) = header.split_once(' ').unwrap_or((header, ""));
            match key {
                "branch.head" if value != "(detached)" && !value.is_empty() => {
                    status.branch = Some(value.to_string());
                }
                "branch.upstream" if !value.is_empty() => status.upstream = Some(value.to_string()),
                "branch.ab" => {
                    for part in value.split_whitespace() {
                        if let Some(n) = part.strip_prefix('+') {
                            status.ahead = n.parse().unwrap_or(0);
                        } else if let Some(n) = part.strip_prefix('-') {
                            status.behind = n.parse().unwrap_or(0);
                        }
                    }
                }
                _ => {}
            }
        } else if matches!(line.as_bytes().first(), Some(b'1' | b'2' | b'u' | b'?')) {
            // Entradas: 1 = cambiado, 2 = renombrado o copiado, u = en conflicto, ? = sin seguimiento
            // (las ignoradas, `!`, no cuentan).
            status.changed += 1;
        }
    }
    status
}

/// Suma las líneas agregadas y quitadas de `git diff --numstat` (los binarios, `-`, no cuentan).
pub fn parse_numstat(text: &str) -> (u32, u32) {
    text.lines().fold((0u32, 0u32), |(add, del), line| {
        let mut cols = line.split('\t');
        let a = cols.next().and_then(|n| n.trim().parse::<u32>().ok()).unwrap_or(0);
        let d = cols.next().and_then(|n| n.trim().parse::<u32>().ok()).unwrap_or(0);
        (add.saturating_add(a), del.saturating_add(d))
    })
}

/// ¿Se muestra la rama en la barra lateral? Solo si no es la principal (`main`/`master`) o si otra
/// fila se llama igual (así se distinguen).
pub fn show_branch(branch: &str, name_repeated: bool) -> bool {
    name_repeated || !matches!(branch, "main" | "master")
}

/// Lo que se sabe de una carpeta.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Entry {
    Repo(GitStatus),
    /// No está dentro de un repositorio: no se muestra nada.
    NotRepo,
}

/// Resultado de una lectura.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Outcome {
    Repo(GitStatus),
    NotRepo,
    /// No hay `git` en el PATH: no se vuelve a intentar en toda la sesión de Kuntur.
    GitMissing,
    /// Se pasó del límite de tiempo o falló de otra forma: queda lo que se sabía.
    Failed,
}

#[derive(Debug)]
struct Slot {
    key: String,
    path: String,
    entry: Option<Entry>,
    /// Cuándo se pidió la última lectura.
    asked: Instant,
    in_flight: bool,
    /// Se pidió otra lectura antes de tiempo (antirrebote) o durante una lectura: se hace cuando toque.
    stale: bool,
}

/// Caché del estado de git por carpeta, acotada a `cap` carpetas, con antirrebote por carpeta.
#[derive(Debug)]
pub struct Cache {
    slots: Vec<Slot>,
    cap: usize,
    min_interval: Duration,
    git_missing: bool,
}

impl Default for Cache {
    fn default() -> Self {
        Self::new(CACHE_SIZE, MIN_INTERVAL)
    }
}

impl Cache {
    pub fn new(cap: usize, min_interval: Duration) -> Self {
        Self {
            slots: Vec::new(),
            cap: cap.max(1),
            min_interval,
            git_missing: false,
        }
    }

    /// Estado conocido de la carpeta (la misma aunque cambien mayúsculas o la barra final).
    pub fn get(&self, path: &str) -> Option<&Entry> {
        let key = dir_key(path);
        self.slots.iter().find(|s| s.key == key).and_then(|s| s.entry.as_ref())
    }

    /// Estado de git de la carpeta, si es un repositorio y ya se leyó.
    pub fn status(&self, path: &str) -> Option<&GitStatus> {
        match self.get(path)? {
            Entry::Repo(s) => Some(s),
            Entry::NotRepo => None,
        }
    }

    #[cfg(test)]
    pub fn len(&self) -> usize {
        self.slots.len()
    }

    /// Se quiere leer la carpeta. `true` si hay que lanzar la lectura ahora (queda marcada "en
    /// curso"); si se leyó hace menos del antirrebote o ya hay una en curso, queda pendiente para
    /// [`Self::take_due`]. Sin `git` en el PATH, nunca.
    pub fn want(&mut self, path: &str, now: Instant) -> bool {
        if self.git_missing || path.trim().is_empty() {
            return false;
        }
        let key = dir_key(path);
        if let Some(slot) = self.slots.iter_mut().find(|s| s.key == key) {
            if slot.in_flight || now.saturating_duration_since(slot.asked) < self.min_interval {
                slot.stale = true;
                return false;
            }
            slot.in_flight = true;
            slot.stale = false;
            slot.asked = now;
            return true;
        }
        if self.slots.len() >= self.cap {
            // Sale la que se pidió hace más tiempo (y no está en curso).
            if let Some(oldest) = self
                .slots
                .iter()
                .enumerate()
                .filter(|(_, s)| !s.in_flight)
                .min_by_key(|(_, s)| s.asked)
                .map(|(i, _)| i)
            {
                self.slots.swap_remove(oldest);
            } else {
                return false;
            }
        }
        self.slots.push(Slot {
            key,
            path: path.to_string(),
            entry: None,
            asked: now,
            in_flight: true,
            stale: false,
        });
        true
    }

    /// Carpetas pendientes cuyo antirrebote ya pasó: se marcan "en curso" y hay que leerlas.
    pub fn take_due(&mut self, now: Instant) -> Vec<String> {
        if self.git_missing {
            return Vec::new();
        }
        let min = self.min_interval;
        self.slots
            .iter_mut()
            .filter(|s| s.stale && !s.in_flight && now.saturating_duration_since(s.asked) >= min)
            .map(|s| {
                s.stale = false;
                s.in_flight = true;
                s.asked = now;
                s.path.clone()
            })
            .collect()
    }

    /// Guarda el resultado de una lectura. `true` si cambió algo que se ve.
    pub fn store(&mut self, path: &str, outcome: Outcome) -> bool {
        let key = dir_key(path);
        let Some(slot) = self.slots.iter_mut().find(|s| s.key == key) else {
            return false;
        };
        slot.in_flight = false;
        let entry = match outcome {
            Outcome::Repo(s) => Entry::Repo(s),
            Outcome::NotRepo => Entry::NotRepo,
            Outcome::GitMissing => {
                self.git_missing = true;
                self.slots.clear();
                return false;
            }
            Outcome::Failed => return false,
        };
        let changed = slot.entry.as_ref() != Some(&entry);
        slot.entry = Some(entry);
        changed
    }

    /// ¿Se comprobó que no hay `git` en el PATH?
    pub fn git_missing(&self) -> bool {
        self.git_missing
    }
}

/// Lee el estado de git de `dir` (bloquea: llamar en segundo plano). Si ninguna carpeta de arriba
/// tiene `.git` ni se lanza el proceso.
pub fn read(dir: &Path, timeout: Duration) -> Outcome {
    if kuntur_agents::worktree::find_repo_root(dir).is_none() {
        return Outcome::NotRepo;
    }
    let text = match run_git(dir, &["status", "--porcelain=v2", "--branch"], timeout) {
        Ok(Some(text)) => text,
        // `git` respondió con error: no es un repositorio que se pueda leer (o no es seguro).
        Ok(None) => return Outcome::NotRepo,
        Err(RunError::Missing) => return Outcome::GitMissing,
        Err(RunError::Failed) => return Outcome::Failed,
    };
    let mut status = parse_status(&text);
    if status.dirty() {
        // Contra HEAD: lo preparado y lo no preparado. Sin commits todavía, no hay HEAD: sin líneas.
        if let Ok(Some(numstat)) = run_git(dir, &["diff", "HEAD", "--numstat"], timeout) {
            (status.added, status.removed) = parse_numstat(&numstat);
        }
    }
    Outcome::Repo(status)
}

enum RunError {
    Missing,
    Failed,
}

/// Corre `git -C dir <args>` sin ventana y sin tomar el candado del índice. `Ok(None)` si `git`
/// terminó con error; `Err(Failed)` si se pasó de `timeout` (se mata).
fn run_git(dir: &Path, args: &[&str], timeout: Duration) -> Result<Option<String>, RunError> {
    let mut cmd = Command::new("git");
    cmd.arg("--no-optional-locks")
        .arg("-C")
        .arg(dir)
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        // Sin ventana de consola.
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    let mut child = cmd.spawn().map_err(|e| match e.kind() {
        std::io::ErrorKind::NotFound => RunError::Missing,
        _ => RunError::Failed,
    })?;
    // La salida se lee en otro hilo para que un repositorio con muchos cambios no llene el caño y
    // trabe a `git` mientras se espera.
    let mut stdout = child.stdout.take().ok_or(RunError::Failed)?;
    let reader = std::thread::Builder::new()
        .name("kuntur-git".into())
        .stack_size(64 * 1024)
        .spawn(move || {
            let mut buf = Vec::new();
            let _ = stdout.read_to_end(&mut buf);
            buf
        })
        .map_err(|_| RunError::Failed)?;
    let deadline = Instant::now() + timeout;
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) if Instant::now() >= deadline => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(RunError::Failed);
            }
            Ok(None) => std::thread::sleep(Duration::from_millis(10)),
            Err(_) => return Err(RunError::Failed),
        }
    };
    let out = reader.join().map_err(|_| RunError::Failed)?;
    Ok(status.success().then(|| String::from_utf8_lossy(&out).into_owned()))
}

#[cfg(test)]
mod tests {
    use super::*;

    const STATUS: &str = "# branch.oid 6b8aa59c0ffee\n\
        # branch.head feat/pagos\n\
        # branch.upstream origin/feat/pagos\n\
        # branch.ab +2 -1\n\
        1 .M N... 100644 100644 100644 aaa bbb src/main.rs\n\
        2 R. N... 100644 100644 100644 aaa bbb R100 nuevo.rs\tviejo.rs\n\
        u UU N... 100644 100644 100644 100644 a b c conflicto.rs\n\
        ? notas.txt\n\
        ! target/\n";

    #[test]
    fn lee_rama_remota_y_cambios() {
        let s = parse_status(STATUS);
        assert_eq!(s.branch.as_deref(), Some("feat/pagos"));
        assert_eq!(s.upstream.as_deref(), Some("origin/feat/pagos"));
        assert_eq!((s.ahead, s.behind), (2, 1));
        assert_eq!(s.changed, 4);
        assert!(s.dirty());
        assert_eq!(s.ahead_behind().as_deref(), Some("↑2 ↓1"));
    }

    #[test]
    fn limpio_sin_rama_remota_y_desacoplado() {
        let s = parse_status("# branch.oid abc\n# branch.head main\n");
        assert_eq!(s.branch.as_deref(), Some("main"));
        assert_eq!(s.upstream, None);
        assert!(!s.dirty());
        assert_eq!(s.ahead_behind(), None);
        let d = parse_status("# branch.oid abc\n# branch.head (detached)\n");
        assert_eq!(d.branch, None);
        let solo_sube = parse_status("# branch.head main\n# branch.upstream origin/main\n# branch.ab +3 -0\n");
        assert_eq!(solo_sube.ahead_behind().as_deref(), Some("↑3"));
    }

    #[test]
    fn suma_las_lineas_sin_los_binarios() {
        let numstat = "10\t2\tsrc/main.rs\n-\t-\tlogo.png\n3\t0\tREADME.md\n";
        assert_eq!(parse_numstat(numstat), (13, 2));
        assert_eq!(parse_numstat(""), (0, 0));
        let s = GitStatus {
            added: 13,
            removed: 2,
            ..GitStatus::default()
        };
        assert_eq!(s.lines(), Some(("+13".into(), "−2".into())));
        assert_eq!(GitStatus::default().lines(), None);
    }

    #[test]
    fn rama_en_la_barra_solo_si_aporta() {
        assert!(!show_branch("main", false));
        assert!(!show_branch("master", false));
        assert!(show_branch("main", true));
        assert!(show_branch("feat/pagos", false));
    }

    #[test]
    fn resumen_para_el_tooltip() {
        let mut s = parse_status(STATUS);
        s.added = 12;
        s.removed = 3;
        assert_eq!(
            s.summary(Lang::Es),
            "Rama feat/pagos\n● 4 archivos con cambios sin confirmar\n\
             ↑2 por subir · ↓1 por bajar (origin/feat/pagos)\n+12 −3 líneas cambiadas"
        );
        let limpio = parse_status("# branch.head main\n# branch.upstream origin/main\n# branch.ab +0 -0\n");
        assert_eq!(
            limpio.summary(Lang::En),
            "Branch main\nNo uncommitted changes\nUp to date with origin/main"
        );
    }

    fn at(base: Instant, secs: u64) -> Instant {
        base + Duration::from_secs(secs)
    }

    #[test]
    fn antirrebote_por_carpeta() {
        let t0 = Instant::now();
        let mut cache = Cache::new(4, Duration::from_secs(5));
        assert!(cache.want(r"C:\demo\web", t0));
        // En curso: no se lanza otra, queda pendiente.
        assert!(!cache.want(r"c:\DEMO\web\", at(t0, 1)));
        assert!(cache.store(r"C:\demo\web", Outcome::Repo(parse_status("# branch.head main\n"))));
        assert_eq!(
            cache.status(r"C:\demo\web").and_then(|s| s.branch.as_deref()),
            Some("main")
        );
        // Antes de los 5 s, nada; después, la pendiente sale una sola vez.
        assert!(cache.take_due(at(t0, 3)).is_empty());
        assert_eq!(cache.take_due(at(t0, 6)), [r"C:\demo\web"]);
        assert!(cache.take_due(at(t0, 20)).is_empty());
        // El mismo resultado no cuenta como cambio.
        assert!(!cache.store(r"C:\demo\web", Outcome::Repo(parse_status("# branch.head main\n"))));
    }

    #[test]
    fn recuerda_las_que_no_son_repo_y_los_fallos_no_borran() {
        let t0 = Instant::now();
        let mut cache = Cache::new(4, Duration::from_secs(5));
        assert!(cache.want(r"C:\demo\notas", t0));
        cache.store(r"C:\demo\notas", Outcome::NotRepo);
        assert_eq!(cache.get(r"C:\demo\notas"), Some(&Entry::NotRepo));
        assert_eq!(cache.status(r"C:\demo\notas"), None);
        assert!(!cache.want(r"C:\demo\notas", at(t0, 1)));
        assert!(cache.want(r"C:\demo\api", t0));
        cache.store(r"C:\demo\api", Outcome::Repo(GitStatus::default()));
        assert!(cache.want(r"C:\demo\api", at(t0, 10)));
        assert!(!cache.store(r"C:\demo\api", Outcome::Failed));
        assert_eq!(cache.status(r"C:\demo\api"), Some(&GitStatus::default()));
    }

    #[test]
    fn tamano_acotado() {
        let t0 = Instant::now();
        let mut cache = Cache::new(3, Duration::from_secs(5));
        for (i, p) in ["a", "b", "c", "d"].iter().enumerate() {
            let path = format!(r"C:\demo\{p}");
            assert!(cache.want(&path, at(t0, i as u64)));
            cache.store(&path, Outcome::NotRepo);
        }
        assert_eq!(cache.len(), 3);
        // Salió la más vieja.
        assert_eq!(cache.get(r"C:\demo\a"), None);
        assert!(cache.get(r"C:\demo\d").is_some());
    }

    #[test]
    fn sin_git_no_se_reintenta() {
        let t0 = Instant::now();
        let mut cache = Cache::new(4, Duration::from_secs(5));
        assert!(cache.want(r"C:\demo\web", t0));
        cache.store(r"C:\demo\web", Outcome::GitMissing);
        assert!(cache.git_missing());
        assert!(!cache.want(r"C:\demo\web", at(t0, 60)));
        assert!(!cache.want(r"C:\demo\otra", at(t0, 60)));
        assert!(cache.take_due(at(t0, 60)).is_empty());
    }

    /// `git` de prueba en `dir` (sin la configuración del usuario).
    fn git_in(dir: &Path, args: &[&str]) -> bool {
        Command::new("git")
            .arg("-C")
            .arg(dir)
            .args(["-c", "user.name=Kuntur", "-c", "user.email=prueba@kuntur.test"])
            .args(args)
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .is_ok_and(|s| s.success())
    }

    #[test]
    fn lee_un_repositorio_de_verdad() {
        let dir = std::env::temp_dir().join(format!("kuntur-git-repo-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        // Sin git en la máquina de pruebas no hay nada que comprobar.
        if !git_in(&dir, &["init", "-q", "-b", "demo"]) {
            let _ = std::fs::remove_dir_all(&dir);
            return;
        }
        std::fs::write(dir.join("a.txt"), "uno\ndos\n").unwrap();
        assert!(git_in(&dir, &["add", "."]));
        assert!(git_in(&dir, &["commit", "-q", "-m", "inicio"]));
        assert_eq!(
            read(&dir, TIMEOUT),
            Outcome::Repo(GitStatus {
                branch: Some("demo".into()),
                ..GitStatus::default()
            })
        );
        std::fs::write(dir.join("a.txt"), "uno\ntres\ncuatro\n").unwrap();
        std::fs::write(dir.join("nuevo.txt"), "x\n").unwrap();
        let Outcome::Repo(s) = read(&dir.join("."), TIMEOUT) else {
            panic!("debía ser un repositorio");
        };
        assert_eq!((s.changed, s.added, s.removed), (2, 2, 1));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn carpeta_sin_git_no_lanza_procesos() {
        // Una carpeta temporal sin `.git` arriba (en %TEMP% no suele haber): no es repositorio.
        let dir = std::env::temp_dir().join(format!("kuntur-git-norepo-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        if kuntur_agents::worktree::find_repo_root(&dir).is_none() {
            assert_eq!(read(&dir, TIMEOUT), Outcome::NotRepo);
        }
        let _ = std::fs::remove_dir_all(&dir);
    }
}

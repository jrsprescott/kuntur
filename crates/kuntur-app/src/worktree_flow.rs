//! Ciclo del worktree y estado del PR (Fase 2, mejoras 10 y 11).
//!
//! - Qué es cada sesión para git: su repositorio, su rama y, si está en un `git worktree`
//!   enlazado, la carpeta principal y la rama base (la que tiene la carpeta principal). Se lee del
//!   disco (`.git`, `HEAD`, `commondir`), sin lanzar procesos.
//! - Las líneas que se escriben en la terminal acoplada (fusionar, crear el PR) y los comandos
//!   sin ventana y con límite de tiempo (diff contra la base, comprobar antes de archivar, archivar).
//! - El estado del PR y del CI (`gh pr view --json …`) y su caché acotada, con la política de
//!   refresco: al abrir la sesión, al terminar un `git push`/`gh` y como mucho cada 2 minutos.
//!
//! La vista está en `workspace/worktree_view.rs`.

use std::io::Read;
use std::path::{Component, Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use kuntur_agents::{ShellFlavor, quote_arg};
use kuntur_complete::history::dir_key;

use crate::i18n::{Lang, T, tr};
use crate::welcome::{branch_from_head, gitdir_from_file};

/// Límite de tiempo de `gh pr view`.
pub const PR_TIMEOUT: Duration = Duration::from_secs(5);
/// Límite de los comandos de git sin ventana (diff, comprobar).
pub const GIT_TIMEOUT: Duration = Duration::from_secs(5);
/// Borrar un worktree grande puede tardar.
pub const ARCHIVE_TIMEOUT: Duration = Duration::from_secs(30);
/// PR que recuerda la caché como mucho.
pub const PR_CACHE_SIZE: usize = 16;
/// Refresco periódico (con la ventana con foco), por rama.
pub const PR_PERIOD: Duration = Duration::from_secs(120);
/// Antirrebote de los refrescos por evento (abrir la sesión, `git push`).
pub const PR_MIN_GAP: Duration = Duration::from_secs(10);

// ── Repositorio de una sesión ───────────────────────────────────────────────

/// Sesión en un `git worktree` enlazado.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WtInfo {
    /// Raíz del worktree.
    pub path: PathBuf,
    /// Carpeta principal del repositorio (donde está la rama base).
    pub main: PathBuf,
    pub branch: String,
    /// Rama de la carpeta principal; `None` si está desacoplada (no se puede fusionar).
    pub base: Option<String>,
}

/// Lo que se sabe de la carpeta de una sesión.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RepoInfo {
    pub root: PathBuf,
    /// Rama actual; `None` con el `HEAD` desacoplado.
    pub branch: Option<String>,
    pub worktree: Option<WtInfo>,
}

impl RepoInfo {
    /// Rama que puede tener PR: ni `main` ni `master`.
    pub fn pr_branch(&self) -> Option<&str> {
        self.branch
            .as_deref()
            .filter(|b| crate::git_status::show_branch(b, false))
    }
}

/// Quita los `.` y `..` de una ruta sin tocar el disco (`commondir` suele ser `../..`).
fn normalize(path: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for c in path.components() {
        match c {
            Component::CurDir => {}
            Component::ParentDir => {
                out.pop();
            }
            other => out.push(other),
        }
    }
    out
}

/// Carpeta común de git de un worktree enlazado: lo que dice su `commondir`, relativo a `gitdir`.
pub fn common_dir(gitdir: &Path, commondir: &str) -> Option<PathBuf> {
    let text = commondir.trim();
    if text.is_empty() {
        return None;
    }
    let p = Path::new(text);
    Some(normalize(&if p.is_absolute() {
        p.to_path_buf()
    } else {
        gitdir.join(p)
    }))
}

/// Lee del disco qué es `dir` para git (bloquea poco, pero toca el disco: llamar en segundo plano).
pub fn probe(dir: &Path) -> Option<RepoInfo> {
    let root = kuntur_agents::worktree::find_repo_root(dir)?;
    let dot = root.join(".git");
    let read = |p: PathBuf| std::fs::read_to_string(p).ok();
    if dot.is_dir() {
        return Some(RepoInfo {
            branch: read(dot.join("HEAD")).and_then(|h| branch_from_head(&h)),
            root,
            worktree: None,
        });
    }
    let gitdir = gitdir_from_file(&read(dot)?, &root)?;
    let branch = read(gitdir.join("HEAD")).and_then(|h| branch_from_head(&h));
    // Un worktree enlazado tiene `commondir`; un submódulo, no.
    let worktree = read(gitdir.join("commondir"))
        .and_then(|t| common_dir(&gitdir, &t))
        .filter(|common| common.file_name().is_some_and(|n| n == ".git"))
        .and_then(|common| {
            let branch = branch.clone()?;
            Some(WtInfo {
                path: root.clone(),
                main: common.parent()?.to_path_buf(),
                branch,
                base: read(common.join("HEAD")).and_then(|h| branch_from_head(&h)),
            })
        });
    Some(RepoInfo { root, branch, worktree })
}

// ── Acciones del worktree ───────────────────────────────────────────────────

/// Acciones del menú de la pestaña de una sesión en un worktree (y las del PR).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WtAction {
    /// Diff contra la rama base, en la vista previa.
    ViewChanges,
    Merge,
    Squash,
    CreatePr,
    Archive,
    /// Abrir el PR en el navegador.
    OpenPr,
    /// Pegarle al agente el check que falla.
    FixCi,
}

/// `a` y, si salió bien, `b`, en una sola línea del shell (PowerShell 5 no tiene `&&`).
fn and_then(a: &str, b: &str, shell: ShellFlavor) -> String {
    match shell {
        ShellFlavor::PowerShell => format!("{a}; if ($?) {{ {b} }}"),
        ShellFlavor::Cmd | ShellFlavor::Posix => format!("{a} && {b}"),
    }
}

fn git_c(dir: &Path, shell: ShellFlavor) -> String {
    format!("git -C {}", quote_arg(&dir.to_string_lossy(), shell))
}

/// Línea para la terminal acoplada que fusiona la rama del worktree en la base (en la carpeta
/// principal). `None` sin rama base.
pub fn merge_line(wt: &WtInfo, squash: bool, shell: ShellFlavor, lang: Lang) -> Option<String> {
    wt.base.as_ref()?;
    let git = git_c(&wt.main, shell);
    let branch = quote_arg(&wt.branch, shell);
    if !squash {
        return Some(format!("{git} merge --no-ff --no-edit {branch}"));
    }
    let msg = quote_arg(&format!("{} {}", tr(lang, T::WtSquashMessage), wt.branch), shell);
    Some(and_then(
        &format!("{git} merge --squash {branch}"),
        &format!("{git} commit -m {msg}"),
        shell,
    ))
}

/// Línea para la terminal acoplada que crea el PR de la rama del worktree.
pub fn pr_create_line(wt: &WtInfo, shell: ShellFlavor) -> String {
    and_then(
        &crate::welcome::cd_line(&wt.path.to_string_lossy(), shell),
        "gh pr create --fill",
        shell,
    )
}

/// Lo que se comprueba antes de fusionar o archivar.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Check {
    /// Archivos con cambios sin commit en el worktree (también los nuevos).
    pub dirty: u32,
    /// Commits de la rama que no están en la base.
    pub unmerged: u32,
}

impl Check {
    /// Archivar con algo que se perdería pide una confirmación extra.
    pub fn needs_extra(self, action: WtAction) -> bool {
        action == WtAction::Archive && (self.dirty > 0 || self.unmerged > 0)
    }

    /// Avisos para el diálogo de confirmación.
    pub fn warnings(self, action: WtAction, base: &str, lang: Lang) -> Vec<String> {
        let mut out = Vec::new();
        match action {
            WtAction::Archive => {
                if self.dirty > 0 {
                    out.push(format!("{} {}", self.dirty, tr(lang, T::WtWarnDirtyLost)));
                }
                if self.unmerged > 0 {
                    out.push(format!(
                        "{} {} {base}{}",
                        self.unmerged,
                        tr(lang, T::WtWarnUnmergedA),
                        tr(lang, T::WtWarnUnmergedLost)
                    ));
                }
            }
            WtAction::Merge | WtAction::Squash => {
                if self.dirty > 0 {
                    out.push(format!("{} {}", self.dirty, tr(lang, T::WtWarnDirtyOut)));
                }
                if self.unmerged == 0 {
                    out.push(format!("{} {base}", tr(lang, T::WtWarnNothing)));
                }
            }
            _ => {}
        }
        out
    }
}

/// Cuenta las entradas de `git status --porcelain`.
pub fn count_porcelain(text: &str) -> u32 {
    u32::try_from(text.lines().filter(|l| !l.trim().is_empty()).count()).unwrap_or(u32::MAX)
}

/// Comandos de git (argumentos para `git -C <principal>`) que archivan el worktree: lo quitan y
/// borran su rama. Con `force`, aunque tenga cambios sin commit o commits sin fusionar.
pub fn archive_args(wt: &WtInfo, force: bool) -> Vec<Vec<String>> {
    let path = wt.path.to_string_lossy().into_owned();
    let mut remove = vec!["worktree".to_string(), "remove".into()];
    if force {
        remove.push("--force".into());
    }
    remove.push(path);
    let delete = vec![
        "branch".to_string(),
        if force { "-D" } else { "-d" }.into(),
        wt.branch.clone(),
    ];
    vec![remove, delete]
}

/// ¿El comando que terminó puede haber cambiado el PR? (`git push …`, `gh …`, también dentro de
/// una cadena con `;`, `&&` o `|`).
pub fn wants_pr_refresh(command: &str) -> bool {
    command.split([';', '&', '|']).any(|part| {
        let mut words = part.split_whitespace();
        match words.next().map(|w| w.trim_end_matches(".exe").to_ascii_lowercase()) {
            Some(w) if w == "gh" => true,
            Some(w) if w == "git" => words.any(|w| w == "push"),
            _ => false,
        }
    })
}

// ── PR y CI ─────────────────────────────────────────────────────────────────

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PrState {
    Open,
    Merged,
    Closed,
}

/// Estado del CI del PR.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Ci {
    /// Sin checks.
    None,
    Pending,
    Passing,
    /// El primer check que falla y su enlace.
    Failing {
        name: String,
        url: Option<String>,
    },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PrInfo {
    pub number: u64,
    pub url: String,
    pub state: PrState,
    pub ci: Ci,
}

/// Color del chip.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PrTone {
    Pending,
    Ok,
    Failing,
    Merged,
    Closed,
}

impl PrInfo {
    pub fn tone(&self) -> PrTone {
        match (self.state, &self.ci) {
            (PrState::Merged, _) => PrTone::Merged,
            (PrState::Closed, _) => PrTone::Closed,
            (PrState::Open, Ci::Failing { .. }) => PrTone::Failing,
            (PrState::Open, Ci::Pending) => PrTone::Pending,
            (PrState::Open, Ci::Passing | Ci::None) => PrTone::Ok,
        }
    }

    /// `#123`.
    pub fn label(&self) -> String {
        format!("#{}", self.number)
    }

    /// Tooltip del chip: número, estado y CI.
    pub fn summary(&self, lang: Lang) -> String {
        let state = match self.tone() {
            PrTone::Merged => tr(lang, T::PrMerged).to_string(),
            PrTone::Closed => tr(lang, T::PrClosed).to_string(),
            PrTone::Pending => tr(lang, T::PrCiPending).to_string(),
            PrTone::Ok if self.ci == Ci::None => tr(lang, T::PrNoChecks).to_string(),
            PrTone::Ok => tr(lang, T::PrCiOk).to_string(),
            PrTone::Failing => match &self.ci {
                Ci::Failing { name, .. } => format!("{}: {name}", tr(lang, T::PrCiFailing)),
                _ => tr(lang, T::PrCiFailing).to_string(),
            },
        };
        format!("PR {} · {state}\n{}", self.label(), tr(lang, T::PrOpenTip))
    }
}

/// Lo que se le pega al agente para que arregle el CI (`None` si no falla).
pub fn fix_ci_message(pr: &PrInfo, lang: Lang) -> Option<String> {
    let Ci::Failing { name, url } = &pr.ci else {
        return None;
    };
    let url = url.as_deref().unwrap_or(&pr.url);
    Some(format!(
        "{} «{name}» {} {}: {url}\n{}",
        tr(lang, T::PrFixA),
        tr(lang, T::PrFixB),
        pr.label(),
        tr(lang, T::PrFixC)
    ))
}

/// Lee la salida de `gh pr view --json number,state,statusCheckRollup,url`.
pub fn parse_pr(json: &str) -> Option<PrInfo> {
    let v: serde_json::Value = serde_json::from_str(json).ok()?;
    let number = v.get("number")?.as_u64()?;
    let url = v.get("url").and_then(|u| u.as_str()).unwrap_or_default().to_string();
    let state = match v.get("state").and_then(|s| s.as_str()).unwrap_or("OPEN") {
        "MERGED" => PrState::Merged,
        "CLOSED" => PrState::Closed,
        _ => PrState::Open,
    };
    let checks = v
        .get("statusCheckRollup")
        .and_then(|c| c.as_array())
        .map_or_default(Vec::as_slice);
    let mut pending = false;
    let mut failing = None;
    for c in checks {
        let s = |k: &str| c.get(k).and_then(|x| x.as_str()).unwrap_or_default();
        // CheckRun: `status` + `conclusion`; StatusContext: `state`.
        let (name, url, failed, waiting) = if c.get("context").is_some() {
            let state = s("state");
            (
                s("context"),
                s("targetUrl"),
                matches!(state, "FAILURE" | "ERROR"),
                matches!(state, "PENDING" | "EXPECTED"),
            )
        } else {
            let conclusion = s("conclusion");
            (
                s("name"),
                s("detailsUrl"),
                matches!(
                    conclusion,
                    "FAILURE" | "TIMED_OUT" | "CANCELLED" | "ACTION_REQUIRED" | "STARTUP_FAILURE"
                ),
                s("status") != "COMPLETED",
            )
        };
        if failed && failing.is_none() {
            failing = Some(Ci::Failing {
                name: name.to_string(),
                url: (!url.is_empty()).then(|| url.to_string()),
            });
        }
        pending |= waiting;
    }
    let ci = match failing {
        Some(f) => f,
        None if pending => Ci::Pending,
        None if checks.is_empty() => Ci::None,
        None => Ci::Passing,
    };
    Some(PrInfo { number, url, state, ci })
}

/// Resultado de una consulta a `gh`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PrOutcome {
    Found(PrInfo),
    /// La rama no tiene PR.
    NoPr,
    /// No hay `gh` en el PATH: no se vuelve a intentar.
    GhMissing,
    /// Sin sesión iniciada, sin red, se pasó del límite…: queda lo que se sabía.
    Failed,
}

/// Por qué se pide el estado del PR.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Why {
    /// Se abrió la sesión (o apareció su rama).
    Opened,
    /// Terminó un `git push` o un `gh` en la sesión.
    Command,
    /// Refresco periódico con la ventana con foco.
    Periodic,
}

#[derive(Debug)]
struct PrSlot {
    key: String,
    pr: Option<PrInfo>,
    asked: Instant,
    in_flight: bool,
}

/// Estado del PR por rama, acotado a `cap` ramas.
#[derive(Debug)]
pub struct PrCache {
    slots: Vec<PrSlot>,
    cap: usize,
    gh_missing: bool,
}

impl Default for PrCache {
    fn default() -> Self {
        Self::new(PR_CACHE_SIZE)
    }
}

fn pr_key(dir: &Path, branch: &str) -> String {
    format!("{}|{branch}", dir_key(&dir.to_string_lossy()))
}

impl PrCache {
    pub fn new(cap: usize) -> Self {
        Self {
            slots: Vec::new(),
            cap: cap.max(1),
            gh_missing: false,
        }
    }

    /// Se quiere el estado del PR de la rama. `true` si hay que consultarlo ahora (queda "en
    /// curso"). Sin `gh`, nunca.
    pub fn want(&mut self, dir: &Path, branch: &str, why: Why, now: Instant) -> bool {
        if self.gh_missing {
            return false;
        }
        let key = pr_key(dir, branch);
        if let Some(slot) = self.slots.iter_mut().find(|s| s.key == key) {
            let gap = match why {
                Why::Opened | Why::Command => PR_MIN_GAP,
                Why::Periodic => PR_PERIOD,
            };
            if slot.in_flight || now.saturating_duration_since(slot.asked) < gap {
                return false;
            }
            slot.in_flight = true;
            slot.asked = now;
            return true;
        }
        if self.slots.len() >= self.cap {
            let Some(oldest) = self
                .slots
                .iter()
                .enumerate()
                .filter(|(_, s)| !s.in_flight)
                .min_by_key(|(_, s)| s.asked)
                .map(|(i, _)| i)
            else {
                return false;
            };
            self.slots.swap_remove(oldest);
        }
        self.slots.push(PrSlot {
            key,
            pr: None,
            asked: now,
            in_flight: true,
        });
        true
    }

    /// Guarda una consulta. `true` si cambió lo que se ve.
    pub fn store(&mut self, dir: &Path, branch: &str, outcome: PrOutcome) -> bool {
        let key = pr_key(dir, branch);
        let Some(slot) = self.slots.iter_mut().find(|s| s.key == key) else {
            return false;
        };
        slot.in_flight = false;
        let pr = match outcome {
            PrOutcome::Found(pr) => Some(pr),
            PrOutcome::NoPr => None,
            PrOutcome::GhMissing => {
                self.gh_missing = true;
                self.slots.clear();
                return true;
            }
            PrOutcome::Failed => return false,
        };
        let changed = slot.pr != pr;
        slot.pr = pr;
        changed
    }

    /// PR conocido de la rama (solo la caché: se puede llamar al dibujar).
    pub fn get(&self, dir: &Path, branch: &str) -> Option<&PrInfo> {
        let key = pr_key(dir, branch);
        self.slots.iter().find(|s| s.key == key).and_then(|s| s.pr.as_ref())
    }

    /// Prueba de humo: un estado inventado, sin consultar nada.
    pub fn inject(&mut self, dir: &Path, branch: &str, pr: PrInfo) {
        let key = pr_key(dir, branch);
        self.slots.retain(|s| s.key != key);
        if self.slots.len() >= self.cap {
            self.slots.remove(0);
        }
        self.slots.push(PrSlot {
            key,
            pr: Some(pr),
            asked: Instant::now(),
            in_flight: false,
        });
    }

    #[cfg(test)]
    fn gh_missing(&self) -> bool {
        self.gh_missing
    }

    #[cfg(test)]
    fn len(&self) -> usize {
        self.slots.len()
    }
}

// ── Procesos sin ventana ────────────────────────────────────────────────────

/// Salida de un proceso.
#[derive(Debug)]
pub struct RunOutput {
    pub ok: bool,
    pub stdout: String,
    pub stderr: String,
}

#[derive(Debug, PartialEq, Eq)]
pub enum RunError {
    /// El programa no está en el PATH.
    Missing,
    /// Se pasó del límite de tiempo (se mató) o no se pudo lanzar.
    Failed,
}

fn spawn_reader<R: Read + Send + 'static>(mut r: R) -> Option<std::thread::JoinHandle<Vec<u8>>> {
    std::thread::Builder::new()
        .name("kuntur-wt".into())
        .stack_size(64 * 1024)
        .spawn(move || {
            let mut buf = Vec::new();
            let _ = r.read_to_end(&mut buf);
            buf
        })
        .ok()
}

/// Corre `program args` en `dir`, sin ventana y con límite de tiempo (bloquea: llamar en segundo
/// plano).
pub fn run_hidden(program: &str, dir: &Path, args: &[&str], timeout: Duration) -> Result<RunOutput, RunError> {
    let mut cmd = Command::new(program);
    cmd.current_dir(dir).args(args);
    run_command(cmd, timeout)
}

/// Como [`run_hidden`], con el comando ya armado (para darle variables de entorno propias).
pub fn run_command(mut cmd: Command, timeout: Duration) -> Result<RunOutput, RunError> {
    cmd.env("GH_PROMPT_DISABLED", "1")
        .env("GH_NO_UPDATE_NOTIFIER", "1")
        .env("GIT_TERMINAL_PROMPT", "0")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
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
    // Las salidas se leen en otros hilos para que un caño lleno no trabe al proceso.
    let out = child.stdout.take().and_then(spawn_reader);
    let err = child.stderr.take().and_then(spawn_reader);
    let deadline = Instant::now() + timeout;
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) if Instant::now() >= deadline => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(RunError::Failed);
            }
            Ok(None) => std::thread::sleep(Duration::from_millis(20)),
            Err(_) => return Err(RunError::Failed),
        }
    };
    let text = |h: Option<std::thread::JoinHandle<Vec<u8>>>| {
        h.and_then(|h| h.join().ok())
            .map_or_default(|b| String::from_utf8_lossy(&b).into_owned())
    };
    Ok(RunOutput {
        ok: status.success(),
        stdout: text(out),
        stderr: text(err),
    })
}

fn git(dir: &Path, args: &[&str], timeout: Duration) -> Result<RunOutput, String> {
    let mut all = vec!["-c", "core.quotepath=false"];
    all.extend_from_slice(args);
    run_hidden("git", dir, &all, timeout).map_err(|e| match e {
        RunError::Missing => "git no está instalado".to_string(),
        RunError::Failed => "git no respondió a tiempo".to_string(),
    })
}

/// ¿Está `gh` instalado? (Se pregunta una sola vez.)
pub fn gh_available() -> bool {
    run_hidden("gh", &std::env::temp_dir(), &["--version"], Duration::from_secs(3)).is_ok_and(|o| o.ok)
}

/// Consulta el PR de la rama con `gh` (bloquea hasta [`PR_TIMEOUT`]).
pub fn read_pr(dir: &Path, branch: &str) -> PrOutcome {
    match run_hidden(
        "gh",
        dir,
        &["pr", "view", branch, "--json", "number,state,statusCheckRollup,url"],
        PR_TIMEOUT,
    ) {
        Err(RunError::Missing) => PrOutcome::GhMissing,
        Ok(o) if o.ok => parse_pr(&o.stdout).map_or(PrOutcome::Failed, PrOutcome::Found),
        Ok(o) if o.stderr.to_ascii_lowercase().contains("no pull requests found") => PrOutcome::NoPr,
        Err(RunError::Failed) | Ok(_) => PrOutcome::Failed,
    }
}

/// Diff de todo el worktree (lo commiteado y lo que no) contra donde se separó de la base.
pub fn branch_diff(wt: &WtInfo) -> Result<String, String> {
    let base = wt.base.as_deref().ok_or("La carpeta principal no está en una rama")?;
    let mb = git(&wt.path, &["merge-base", base, "HEAD"], GIT_TIMEOUT)?;
    if !mb.ok {
        return Err(mb.stderr.trim().to_string());
    }
    let mb = mb.stdout.trim().to_string();
    let out = git(&wt.path, &["diff", "--no-color", "--no-ext-diff", &mb], GIT_TIMEOUT)?;
    if out.ok {
        Ok(out.stdout)
    } else {
        Err(out.stderr.trim().to_string())
    }
}

/// Cambios sin commit y commits sin fusionar (para avisar antes de fusionar o archivar).
pub fn check(wt: &WtInfo) -> Result<Check, String> {
    let status = git(&wt.path, &["status", "--porcelain"], GIT_TIMEOUT)?;
    if !status.ok {
        return Err(status.stderr.trim().to_string());
    }
    let unmerged = match wt.base.as_deref() {
        Some(base) => {
            let range = format!("{base}..{}", wt.branch);
            let out = git(&wt.main, &["rev-list", "--count", &range], GIT_TIMEOUT)?;
            if !out.ok {
                return Err(out.stderr.trim().to_string());
            }
            out.stdout.trim().parse().unwrap_or(0)
        }
        None => 0,
    };
    Ok(Check {
        dirty: count_porcelain(&status.stdout),
        unmerged,
    })
}

/// Archiva el worktree (lo quita y borra su rama). Si Windows todavía tiene la carpeta abierta (los
/// shells de la pestaña recién cerrada), se reintenta una vez.
pub fn archive(wt: &WtInfo, force: bool) -> Result<String, String> {
    let mut done = Vec::new();
    for (i, args) in archive_args(wt, force).iter().enumerate() {
        let args: Vec<&str> = args.iter().map(String::as_str).collect();
        let mut out = git(&wt.main, &args, ARCHIVE_TIMEOUT)?;
        if !out.ok && i == 0 {
            std::thread::sleep(Duration::from_millis(1_500));
            out = git(&wt.main, &args, ARCHIVE_TIMEOUT)?;
        }
        if !out.ok {
            return Err(format!("git {}: {}", args.join(" "), out.stderr.trim()));
        }
        done.push(format!("git {}", args.join(" ")));
    }
    Ok(done.join("\n"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn wt() -> WtInfo {
        WtInfo {
            path: PathBuf::from(r"D:\proy\web-claude-1"),
            main: PathBuf::from(r"D:\proy\web"),
            branch: "kuntur/claude-1".into(),
            base: Some("main".into()),
        }
    }

    #[test]
    fn lee_un_worktree_enlazado_del_disco() {
        let base = std::env::temp_dir().join(format!("kuntur-wtflow-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let main = base.join("web");
        let gitdir = main.join(".git").join("worktrees").join("web-claude-1");
        let wt_dir = base.join("web-claude-1");
        std::fs::create_dir_all(&gitdir).unwrap();
        std::fs::create_dir_all(wt_dir.join("src")).unwrap();
        std::fs::write(main.join(".git").join("HEAD"), "ref: refs/heads/main\n").unwrap();
        std::fs::write(gitdir.join("HEAD"), "ref: refs/heads/kuntur/claude-1\n").unwrap();
        std::fs::write(gitdir.join("commondir"), "../..\n").unwrap();
        std::fs::write(wt_dir.join(".git"), format!("gitdir: {}\n", gitdir.display())).unwrap();

        let info = probe(&wt_dir.join("src")).unwrap();
        assert_eq!(info.root, wt_dir);
        assert_eq!(info.pr_branch(), Some("kuntur/claude-1"));
        let w = info.worktree.unwrap();
        assert_eq!(w.main, main);
        assert_eq!(w.base.as_deref(), Some("main"));
        // La carpeta principal no es un worktree enlazado y `main` no tiene PR.
        let m = probe(&main).unwrap();
        assert_eq!(m.pr_branch(), None);
        assert_eq!(m.worktree, None);
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn commondir_relativo_o_absoluto() {
        let gitdir = Path::new(r"C:\r\.git\worktrees\wt");
        assert_eq!(common_dir(gitdir, "../..\n"), Some(PathBuf::from(r"C:\r\.git")));
        assert_eq!(common_dir(gitdir, ""), None);
    }

    #[test]
    fn lineas_de_fusion_segun_el_shell() {
        let w = wt();
        assert_eq!(
            merge_line(&w, false, ShellFlavor::PowerShell, Lang::Es).unwrap(),
            r"git -C D:\proy\web merge --no-ff --no-edit kuntur/claude-1"
        );
        assert_eq!(
            merge_line(&w, true, ShellFlavor::PowerShell, Lang::Es).unwrap(),
            r"git -C D:\proy\web merge --squash kuntur/claude-1; if ($?) { git -C D:\proy\web commit -m 'Squash de kuntur/claude-1' }"
        );
        assert_eq!(
            merge_line(&w, true, ShellFlavor::Cmd, Lang::En).unwrap(),
            r#"git -C D:\proy\web merge --squash kuntur/claude-1 && git -C D:\proy\web commit -m "Squash of kuntur/claude-1""#
        );
        let sin_base = WtInfo { base: None, ..wt() };
        assert_eq!(merge_line(&sin_base, false, ShellFlavor::Posix, Lang::Es), None);
        assert_eq!(
            pr_create_line(&w, ShellFlavor::PowerShell),
            r"cd D:\proy\web-claude-1; if ($?) { gh pr create --fill }"
        );
    }

    #[test]
    fn archivar_quita_el_worktree_y_la_rama() {
        let w = wt();
        assert_eq!(
            archive_args(&w, false),
            vec![
                vec!["worktree", "remove", r"D:\proy\web-claude-1"],
                vec!["branch", "-d", "kuntur/claude-1"]
            ]
        );
        let forced = archive_args(&w, true);
        assert_eq!(forced[0][2], "--force");
        assert_eq!(forced[1][1], "-D");
    }

    #[test]
    fn avisos_antes_de_archivar_o_fusionar() {
        let limpio = Check::default();
        assert!(!limpio.needs_extra(WtAction::Archive));
        let sucio = Check { dirty: 3, unmerged: 2 };
        assert!(sucio.needs_extra(WtAction::Archive));
        assert!(
            !sucio.needs_extra(WtAction::Merge),
            "fusionar no pide la confirmación extra"
        );
        assert_eq!(
            sucio.warnings(WtAction::Archive, "main", Lang::Es),
            vec![
                "3 archivos con cambios sin commit: se pierden".to_string(),
                "2 commits que no están en main: se pierden".to_string()
            ]
        );
        assert_eq!(
            limpio.warnings(WtAction::Merge, "main", Lang::Es),
            vec!["No hay commits nuevos para fusionar en main".to_string()]
        );
        assert_eq!(count_porcelain(" M a.rs\n?? b.rs\n\n"), 2);
    }

    #[test]
    fn comandos_que_refrescan_el_pr() {
        assert!(wants_pr_refresh("git push"));
        assert!(wants_pr_refresh("git add . && git push -u origin HEAD"));
        assert!(wants_pr_refresh("gh pr create --fill"));
        assert!(wants_pr_refresh("gh.exe run rerun 12"));
        assert!(!wants_pr_refresh("git status"));
        assert!(!wants_pr_refresh("cargo test"));
        assert!(!wants_pr_refresh("echo git push"));
    }

    const PR_JSON: &str = r#"{"number":123,"state":"OPEN","url":"https://github.com/o/r/pull/123",
        "statusCheckRollup":[
          {"__typename":"CheckRun","name":"lint","status":"COMPLETED","conclusion":"SUCCESS","detailsUrl":"https://x/1"},
          {"__typename":"CheckRun","name":"build","status":"COMPLETED","conclusion":"FAILURE","detailsUrl":"https://x/2"},
          {"__typename":"StatusContext","context":"ci/deploy","state":"PENDING","targetUrl":""}]}"#;

    #[test]
    fn lee_el_pr_y_su_ci() {
        let pr = parse_pr(PR_JSON).unwrap();
        assert_eq!((pr.number, pr.state, pr.tone()), (123, PrState::Open, PrTone::Failing));
        assert_eq!(
            pr.ci,
            Ci::Failing {
                name: "build".into(),
                url: Some("https://x/2".into())
            }
        );
        assert_eq!(pr.label(), "#123");
        let pending = parse_pr(
            r#"{"number":5,"state":"OPEN","url":"u","statusCheckRollup":[{"name":"t","status":"IN_PROGRESS","conclusion":""}]}"#,
        )
        .unwrap();
        assert_eq!(pending.tone(), PrTone::Pending);
        let ok = parse_pr(
            r#"{"number":5,"state":"OPEN","url":"u","statusCheckRollup":[{"context":"c","state":"SUCCESS"}]}"#,
        )
        .unwrap();
        assert_eq!((ok.ci.clone(), ok.tone()), (Ci::Passing, PrTone::Ok));
        let merged = parse_pr(r#"{"number":7,"state":"MERGED","url":"u","statusCheckRollup":[]}"#).unwrap();
        assert_eq!((merged.ci.clone(), merged.tone()), (Ci::None, PrTone::Merged));
        assert_eq!(parse_pr("no es json"), None);
    }

    #[test]
    fn mensaje_para_arreglar_el_ci() {
        let pr = parse_pr(PR_JSON).unwrap();
        assert_eq!(
            fix_ci_message(&pr, Lang::Es).unwrap(),
            "El check «build» falla en el PR #123: https://x/2\n\
             Revisa su log (por ejemplo con `gh run view --log-failed`) y arréglalo."
        );
        let ok = PrInfo { ci: Ci::Passing, ..pr };
        assert_eq!(fix_ci_message(&ok, Lang::Es), None);
        assert!(ok.summary(Lang::Es).starts_with("PR #123 · CI en verde"));
    }

    fn at(base: Instant, secs: u64) -> Instant {
        base + Duration::from_secs(secs)
    }

    #[test]
    fn politica_de_refresco_del_pr() {
        let t0 = Instant::now();
        let dir = Path::new(r"C:\demo\web");
        let mut c = PrCache::new(4);
        assert!(c.want(dir, "feat/x", Why::Opened, t0));
        // En curso: nada más.
        assert!(!c.want(dir, "feat/x", Why::Command, at(t0, 30)));
        let pr = parse_pr(PR_JSON).unwrap();
        assert!(c.store(dir, "feat/x", PrOutcome::Found(pr.clone())));
        assert_eq!(c.get(Path::new(r"c:\DEMO\web\"), "feat/x"), Some(&pr));
        // Periódico: no antes de los 2 minutos.
        assert!(!c.want(dir, "feat/x", Why::Periodic, at(t0, 60)));
        assert!(c.want(dir, "feat/x", Why::Periodic, at(t0, 121)));
        assert!(!c.store(dir, "feat/x", PrOutcome::Found(pr)), "igual: no redibuja");
        // Después de un `git push`, a los 10 s ya se puede.
        assert!(!c.want(dir, "feat/x", Why::Command, at(t0, 125)));
        assert!(c.want(dir, "feat/x", Why::Command, at(t0, 132)));
        // Un fallo no borra lo que se sabía; "sin PR" sí.
        assert!(!c.store(dir, "feat/x", PrOutcome::Failed));
        assert!(c.get(dir, "feat/x").is_some());
        assert!(c.want(dir, "feat/x", Why::Command, at(t0, 150)));
        assert!(c.store(dir, "feat/x", PrOutcome::NoPr));
        assert_eq!(c.get(dir, "feat/x"), None);
    }

    #[test]
    fn sin_gh_no_se_reintenta_y_la_cache_esta_acotada() {
        let t0 = Instant::now();
        let mut c = PrCache::new(2);
        for (i, b) in ["a", "b", "c"].iter().enumerate() {
            assert!(c.want(Path::new(r"C:\r"), b, Why::Opened, at(t0, i as u64)));
            c.store(Path::new(r"C:\r"), b, PrOutcome::NoPr);
        }
        assert_eq!(c.len(), 2);
        assert!(c.want(Path::new(r"C:\r"), "d", Why::Opened, t0));
        c.store(Path::new(r"C:\r"), "d", PrOutcome::GhMissing);
        assert!(c.gh_missing());
        assert!(!c.want(Path::new(r"C:\r"), "e", Why::Opened, at(t0, 999)));
        assert!(!c.want(Path::new(r"C:\r"), "e", Why::Periodic, at(t0, 9999)));
    }
}

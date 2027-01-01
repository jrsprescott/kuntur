//! Pasos de un agente (0.10.0): lo que cambió en el repositorio entre que se le pidió algo y que
//! terminó, para verlo y deshacerlo (o rehacerlo) como una sola cosa.
//!
//! Al empezar y al terminar se guarda un árbol de git con el estado de la carpeta. Nada se escribe en
//! el repositorio del usuario: se usa una copia del índice y los objetos van a una carpeta de Kuntur
//! (una por paso, así borrar un paso es borrar su carpeta). Deshacer aplica el parche al revés: git lo
//! comprueba entero antes de tocar nada, de modo que lo que el usuario cambió después queda como está
//! y, si choca con el paso, no se modifica ningún archivo.
//!
//! Todo bloquea (lanza `git`): llamar en segundo plano.

use std::ffi::OsStr;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use anyhow::{Context as _, Result, anyhow, bail};
use serde::{Deserialize, Serialize};

use crate::worktree_flow::{RunError, RunOutput, run_command};

const TIMEOUT: Duration = Duration::from_secs(20);
/// Cuánto se guarda un paso y cuántos por repositorio.
const KEEP: Duration = Duration::from_hours(7 * 24);
const MAX_STEPS: usize = 30;
/// Un paso que copiaría más que esto (archivos enormes sin seguimiento) no se guarda.
const MAX_STEP_BYTES: u64 = 200 * 1024 * 1024;
const MAX_TITLE: usize = 120;
const STEP_FILE: &str = "paso.json";

/// Qué pasó al deshacer o rehacer.
#[derive(Debug, PartialEq, Eq)]
pub enum Applied {
    Done(Step),
    /// El paso choca con cambios posteriores en estos archivos: no se tocó nada.
    Conflict(String),
}

/// Un archivo del paso; sin líneas si es binario.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct StepFile {
    pub path: String,
    pub lines: Option<(u32, u32)>,
}

/// Un paso terminado.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Step {
    /// Nombre de su carpeta (ordena por fecha).
    pub id: String,
    pub root: PathBuf,
    pub agent: String,
    pub title: String,
    /// Segundos Unix en que terminó.
    pub at: u64,
    before: String,
    after: String,
    pub files: Vec<StepFile>,
    /// Rutas que aparecen en `after` pero ya existían antes del paso (estaban ignoradas).
    #[serde(default)]
    skip: Vec<String>,
    /// Otro agente trabajó en la misma carpeta al mismo tiempo: sus cambios también están.
    #[serde(default)]
    pub shared: bool,
    #[serde(default)]
    pub undone: bool,
}

/// Un paso en curso: se tomó la foto del comienzo.
#[derive(Debug)]
pub struct OpenStep {
    pub root: PathBuf,
    pub shared: bool,
    dir: PathBuf,
    id: String,
    agent: String,
    title: String,
    started: SystemTime,
    before: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Direction {
    Undo,
    Redo,
}

/// Carpeta del repositorio, su índice y sus objetos.
struct Repo {
    root: PathBuf,
    index: PathBuf,
    objects: PathBuf,
}

fn git<I, S>(dir: &Path, store: Option<(&Path, &Repo)>, args: I) -> Result<RunOutput>
where
    I: IntoIterator<Item = S>,
    S: AsRef<OsStr>,
{
    let mut cmd = Command::new("git");
    cmd.current_dir(dir)
        .env_remove("GIT_DIR")
        .env_remove("GIT_WORK_TREE")
        .env_remove("GIT_INDEX_FILE")
        .args(["-c", "core.quotepath=false", "-c", "core.fsmonitor=false"])
        .args(["-c", "core.safecrlf=false", "-c", "advice.addEmbeddedRepo=false"])
        .args(args);
    if let Some((store, repo)) = store {
        cmd.env("GIT_INDEX_FILE", store.join("index"))
            .env("GIT_OBJECT_DIRECTORY", store.join("objects"))
            .env("GIT_ALTERNATE_OBJECT_DIRECTORIES", &repo.objects);
    }
    run_command(cmd, TIMEOUT).map_err(|e| match e {
        RunError::Missing => anyhow!("git no está instalado"),
        RunError::Failed => anyhow!("git no respondió a tiempo"),
    })
}

fn checked(out: RunOutput) -> Result<String> {
    if !out.ok {
        bail!("{}", out.stderr.trim());
    }
    Ok(out.stdout)
}

fn repo_of(dir: &Path) -> Option<Repo> {
    let args = [
        "rev-parse",
        "--path-format=absolute",
        "--show-toplevel",
        "--git-path",
        "index",
        "--git-path",
        "objects",
    ];
    let out = checked(git(dir, None, args).ok()?).ok()?;
    let mut lines = out.lines().map(PathBuf::from);
    Some(Repo {
        root: lines.next()?,
        index: lines.next()?,
        objects: lines.next()?,
    })
}

/// Raíz del repositorio de una carpeta.
pub fn root_of(dir: &Path) -> Option<PathBuf> {
    repo_of(dir).map(|r| r.root)
}

/// Carpeta de los pasos de un repositorio: un nombre fijo por ruta, sin caracteres raros.
fn repo_dir(store: &Path, root: &Path) -> PathBuf {
    // FNV-1a: estable entre versiones (el de `std` no lo promete).
    let key = root.to_string_lossy().to_lowercase();
    let hash = key.bytes().fold(0xcbf2_9ce4_8422_2325_u64, |h, b| {
        (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3)
    });
    store.join(format!("{hash:016x}"))
}

/// Árbol con el estado actual de la carpeta: lo seguido y lo nuevo que git no ignora.
fn snapshot(repo: &Repo, dir: &Path) -> Result<String> {
    std::fs::create_dir_all(dir.join("objects"))?;
    // Partir del índice real evita volver a leer lo que no cambió. Sin él (repositorio vacío), de cero.
    let index = dir.join("index");
    if repo.index.is_file() {
        std::fs::copy(&repo.index, &index)?;
    } else if index.exists() {
        std::fs::remove_file(&index)?;
    }
    // Sin `--ignore-errors`: una foto a la que le falta un archivo haría pasar por nuevo lo que ya estaba.
    checked(git(&repo.root, Some((dir, repo)), ["add", "-A"])?)?;
    let tree = checked(git(&repo.root, Some((dir, repo)), ["write-tree"])?)?;
    Ok(tree.trim().to_string())
}

fn dir_size(dir: &Path) -> u64 {
    let Ok(entries) = std::fs::read_dir(dir) else { return 0 };
    entries
        .flatten()
        .map(|e| match e.metadata() {
            Ok(m) if m.is_dir() => dir_size(&e.path()),
            Ok(m) => m.len(),
            Err(_) => 0,
        })
        .sum()
}

fn unix(t: SystemTime) -> Duration {
    t.duration_since(UNIX_EPOCH).unwrap_or_default()
}

/// Carpeta nueva para un paso: su nombre es la fecha, que ordena la lista y dice cuándo borrarla.
fn new_step_dir(parent: &Path, now: SystemTime) -> Result<(String, PathBuf)> {
    std::fs::create_dir_all(parent)?;
    // Dos agentes pueden empezar en el mismo milisegundo: `create_dir` decide quién se queda el nombre.
    let base = unix(now).as_millis();
    (0..100_u128)
        .map(|n| format!("{:015}", base + n))
        .map(|id| (id.clone(), parent.join(id)))
        .find(|(_, dir)| std::fs::create_dir(dir).is_ok())
        .context("no se pudo crear la carpeta del paso")
}

/// Foto del comienzo. `None` si la carpeta no es de un repositorio.
pub fn begin(store: &Path, cwd: &Path, agent: &str, prompt: &str) -> Result<Option<OpenStep>> {
    let Some(repo) = repo_of(cwd) else { return Ok(None) };
    let started = SystemTime::now();
    let (id, dir) = new_step_dir(&repo_dir(store, &repo.root), started)?;
    let before = snapshot(&repo, &dir).and_then(|tree| {
        if dir_size(&dir) > MAX_STEP_BYTES {
            bail!("el paso ocupa demasiado para guardarlo");
        }
        Ok(tree)
    });
    let before = before.inspect_err(|_| forget(&dir))?;
    let first = prompt.trim().lines().next().unwrap_or_default().trim();
    Ok(Some(OpenStep {
        root: repo.root,
        shared: false,
        dir,
        id,
        agent: agent.to_string(),
        title: first.chars().take(MAX_TITLE).collect(),
        started,
        before,
    }))
}

/// Borra la carpeta de un paso. Si Windows la tiene tomada, la quita la limpieza siguiente.
fn forget(dir: &Path) {
    let _ = std::fs::remove_dir_all(dir);
}

impl OpenStep {
    /// Descarta el paso (empezó tarde o el agente se cerró antes de hacer algo).
    pub fn cancel(self) {
        forget(&self.dir);
    }
}

/// Foto del final. `None` si no cambió nada.
pub fn finish(open: OpenStep) -> Result<Option<Step>> {
    let dir = open.dir.clone();
    let step = close(open);
    if !matches!(step, Ok(Some(_))) {
        forget(&dir);
    }
    step
}

fn close(open: OpenStep) -> Result<Option<Step>> {
    let Some(repo) = repo_of(&open.root) else {
        return Ok(None);
    };
    let after = snapshot(&repo, &open.dir)?;
    if after == open.before {
        return Ok(None);
    }
    let mut step = Step {
        id: open.id,
        root: open.root,
        agent: open.agent,
        title: open.title,
        at: unix(SystemTime::now()).as_secs(),
        before: open.before,
        after,
        files: Vec::new(),
        skip: Vec::new(),
        shared: open.shared,
        undone: false,
    };
    step.skip = already_there(&repo, &open.dir, &step, open.started)?;
    step.files = numstat(&repo, &open.dir, &step)?;
    if step.files.is_empty() {
        return Ok(None);
    }
    let _ = std::fs::remove_file(open.dir.join("index"));
    save(&open.dir, &step)?;
    Ok(Some(step))
}

/// Punto de partida de una copia del proyecto (comparar agentes): el commit del que salió.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Baseline {
    id: String,
    root: PathBuf,
    commit: String,
    agent: String,
    title: String,
}

impl Baseline {
    /// Recuerda el commit actual de la copia `dir`.
    pub fn new(store: &Path, dir: &Path, agent: &str, title: &str) -> Result<Self> {
        let repo = repo_of(dir).context("la copia no es un repositorio")?;
        let head = checked(git(&repo.root, None, ["rev-parse", "--verify", "HEAD"])?)?;
        let (id, _) = new_step_dir(&repo_dir(store, &repo.root), SystemTime::now())?;
        Ok(Self {
            id,
            root: repo.root,
            commit: head.trim().to_string(),
            agent: agent.to_string(),
            title: title.to_string(),
        })
    }

    /// Todo lo que cambió desde entonces, con commit o sin él y con los archivos nuevos. No queda en
    /// la lista de pasos.
    pub fn measure(&self, store: &Path) -> Result<Step> {
        let repo = repo_of(&self.root).context("la copia ya no existe")?;
        let dir = repo_dir(store, &self.root).join(&self.id);
        let mut step = Step {
            id: self.id.clone(),
            root: self.root.clone(),
            agent: self.agent.clone(),
            title: self.title.clone(),
            at: unix(SystemTime::now()).as_secs(),
            before: self.commit.clone(),
            after: snapshot(&repo, &dir)?,
            files: Vec::new(),
            skip: Vec::new(),
            shared: false,
            undone: false,
        };
        step.files = numstat(&repo, &dir, &step)?;
        Ok(step)
    }
}

fn numstat(repo: &Repo, dir: &Path, step: &Step) -> Result<Vec<StepFile>> {
    let mut args = diff_args(step);
    args.splice(1..1, ["--numstat", "-z"].map(String::from));
    Ok(parse_numstat(&checked(git(&repo.root, Some((dir, repo)), &args)?)?))
}

/// Archivos "nuevos" que en realidad ya estaban: si el agente cambió un `.gitignore`, lo que dejó de
/// ignorarse aparece recién en la foto final, y deshacer el paso lo borraría del disco.
fn already_there(repo: &Repo, dir: &Path, step: &Step, started: SystemTime) -> Result<Vec<String>> {
    let mut args = diff_args(step);
    args.insert(1, "--name-status".into());
    args.insert(2, "-z".into());
    let out = checked(git(&repo.root, Some((dir, repo)), &args)?)?;
    let mut parts = out.split('\0');
    let mut entries = Vec::new();
    while let (Some(status), Some(path)) = (parts.next(), parts.next()) {
        entries.push((status, path));
    }
    if !entries
        .iter()
        .any(|(_, p)| *p == ".gitignore" || p.ends_with("/.gitignore"))
    {
        return Ok(Vec::new());
    }
    // Sin fecha de creación no se puede saber: se deja fuera, que es lo que no pierde nada.
    let older = |p: &str| {
        let created = std::fs::metadata(repo.root.join(p)).and_then(|m| m.created());
        created.map_or(true, |c| c < started)
    };
    Ok(entries
        .into_iter()
        .filter(|(status, path)| *status == "A" && older(path))
        .map(|(_, path)| path.to_string())
        .collect())
}

/// Comparación entre las dos fotos, sin que la configuración del usuario cambie el formato.
fn diff_args(step: &Step) -> Vec<String> {
    let mut args: Vec<String> = [
        "diff-tree",
        "-r",
        "--no-renames",
        "--no-color",
        "--no-ext-diff",
        "--no-textconv",
        "--ignore-submodules=all",
        "--src-prefix=a/",
        "--dst-prefix=b/",
        &step.before,
        &step.after,
        "--",
    ]
    .map(String::from)
    .to_vec();
    if !step.skip.is_empty() {
        args.push(".".into());
        args.extend(step.skip.iter().map(|p| format!(":(exclude,literal,top){p}")));
    }
    args
}

fn parse_numstat(out: &str) -> Vec<StepFile> {
    out.split('\0')
        .filter_map(|line| {
            let mut cols = line.splitn(3, '\t');
            let (added, removed, path) = (cols.next()?, cols.next()?, cols.next()?);
            Some(StepFile {
                path: path.to_string(),
                lines: added.parse().ok().zip(removed.parse().ok()),
            })
        })
        .collect()
}

fn save(dir: &Path, step: &Step) -> Result<()> {
    let text = serde_json::to_vec(step)?;
    let temp = dir.join("paso.tmp");
    std::fs::write(&temp, text)?;
    Ok(std::fs::rename(temp, dir.join(STEP_FILE))?)
}

fn step_dir(store: &Path, step: &Step) -> PathBuf {
    repo_dir(store, &step.root).join(&step.id)
}

/// Cambios del paso, para mostrarlos.
pub fn diff(store: &Path, step: &Step) -> Result<String> {
    let repo = repo_of(&step.root).context("la carpeta ya no es un repositorio")?;
    let mut args = diff_args(step);
    args.insert(1, "-p".into());
    checked(git(&repo.root, Some((&step_dir(store, step), &repo)), &args)?)
}

/// Deshace o rehace el paso en los archivos (no toca el índice ni los commits) y lo deja anotado.
pub fn apply(store: &Path, step: &Step, direction: Direction) -> Result<Applied> {
    let repo = repo_of(&step.root).context("la carpeta ya no es un repositorio")?;
    let dir = step_dir(store, step);
    let patch = dir.join("paso.patch");
    let mut args = diff_args(step);
    args.splice(1..1, ["-p", "--binary", "--full-index"].map(String::from));
    args.insert(4, format!("--output={}", patch.display()));
    checked(git(&repo.root, Some((&dir, &repo)), &args)?)?;
    let mut apply: Vec<&OsStr> = ["apply", "-p1", "--whitespace=nowarn"].map(OsStr::new).to_vec();
    if direction == Direction::Undo {
        apply.push(OsStr::new("-R"));
    }
    apply.push(patch.as_os_str());
    let out = git(&repo.root, None, apply);
    let _ = std::fs::remove_file(&patch);
    let out = out?;
    if !out.ok {
        return Ok(Applied::Conflict(conflict_files(&out.stderr)));
    }
    let done = Step {
        undone: direction == Direction::Undo,
        ..step.clone()
    };
    save(&dir, &done)?;
    Ok(Applied::Done(done))
}

/// Archivos que impidieron aplicar el parche, sacados de los mensajes de git.
fn conflict_files(stderr: &str) -> String {
    let mut files: Vec<&str> = stderr
        .lines()
        .filter_map(|l| l.strip_prefix("error: "))
        .filter_map(|l| match l.strip_prefix("patch failed: ") {
            Some(place) => place.rsplit_once(':').map(|(file, _)| file),
            None => l.rsplit_once(": ").map(|(file, _)| file),
        })
        .collect();
    files.sort_unstable();
    files.dedup();
    if files.is_empty() {
        stderr.trim().to_string()
    } else {
        files.join(", ")
    }
}

/// Pasos guardados del repositorio, del más nuevo al más viejo.
pub fn load(store: &Path, root: &Path) -> Vec<Step> {
    let Ok(entries) = std::fs::read_dir(repo_dir(store, root)) else {
        return Vec::new();
    };
    let mut steps: Vec<Step> = entries
        .flatten()
        .filter_map(|e| std::fs::read(e.path().join(STEP_FILE)).ok())
        .filter_map(|bytes| serde_json::from_slice(&bytes).ok())
        .filter(|s: &Step| s.root == root)
        .collect();
    steps.sort_by(|a, b| b.id.cmp(&a.id));
    steps.truncate(MAX_STEPS);
    steps
}

/// Borra los pasos viejos y los que sobran de cada repositorio. Los que quedaron a medias (Kuntur se
/// cerró con un agente trabajando) se van con la misma edad.
pub fn prune(store: &Path, now: SystemTime) {
    let Ok(repos) = std::fs::read_dir(store) else { return };
    let limit = unix(now).saturating_sub(KEEP).as_millis();
    for repo in repos.flatten().map(|e| e.path()).filter(|p| p.is_dir()) {
        let mut steps: Vec<(u128, PathBuf)> = std::fs::read_dir(&repo)
            .into_iter()
            .flatten()
            .flatten()
            .filter_map(|e| Some((e.file_name().to_str()?.parse().ok()?, e.path())))
            .collect();
        steps.sort_unstable_by(|a, b| b.cmp(a));
        for (i, (at, dir)) in steps.iter().enumerate() {
            if i >= MAX_STEPS || *at < limit {
                forget(dir);
            }
        }
        // Solo se borra si quedó vacía.
        let _ = std::fs::remove_dir(&repo);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Repositorio temporal con su almacén de pasos; se borra al terminar.
    struct Sandbox {
        base: PathBuf,
    }

    impl Sandbox {
        fn new(name: &str, autocrlf: &str) -> Self {
            let base = std::env::temp_dir().join(format!("kuntur-pasos-{}-{name}", std::process::id()));
            let _ = std::fs::remove_dir_all(&base);
            std::fs::create_dir_all(base.join("repo")).unwrap();
            let s = Self { base };
            s.git(&["init", "-q"]);
            s.git(&["config", "core.autocrlf", autocrlf]);
            s.git(&["config", "user.name", "Kuntur"]);
            s.git(&["config", "user.email", "prueba@kuntur.test"]);
            s.git(&["config", "commit.gpgsign", "false"]);
            s
        }

        fn repo(&self) -> PathBuf {
            self.base.join("repo")
        }

        fn store(&self) -> PathBuf {
            self.base.join("pasos")
        }

        fn git(&self, args: &[&str]) -> String {
            checked(git(&self.repo(), None, args).unwrap()).unwrap()
        }

        fn write(&self, file: &str, text: &str) {
            let path = self.repo().join(file);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, text).unwrap();
        }

        fn read(&self, file: &str) -> Option<String> {
            std::fs::read_to_string(self.repo().join(file)).ok()
        }

        fn apply(&self, step: &Step, direction: Direction) -> Step {
            match apply(&self.store(), step, direction).unwrap() {
                Applied::Done(step) => step,
                Applied::Conflict(files) => panic!("no debía chocar: {files}"),
            }
        }

        /// Un paso completo: lo que hace `work` entre las dos fotos.
        fn step(&self, title: &str, work: impl FnOnce()) -> Option<Step> {
            let open = begin(&self.store(), &self.repo(), "claude", title).unwrap().unwrap();
            work();
            finish(open).unwrap()
        }
    }

    impl Drop for Sandbox {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.base);
        }
    }

    #[test]
    fn deshace_y_rehace_sin_tocar_el_repositorio() {
        let s = Sandbox::new("basico", "false");
        s.write("a.txt", "uno\ndos\n");
        s.write("borrado.bin", "\0\u{1}dato");
        s.git(&["add", "."]);
        s.git(&["commit", "-qm", "inicio"]);
        // Trabajo del usuario sin confirmar, de antes del paso: nunca se pierde.
        s.write("mio.txt", "mi nota\n");
        let status = s.git(&["status", "--porcelain"]);
        let objects = s.git(&["count-objects"]);

        let step = s
            .step("Cambia el dos\nsegunda línea", || {
                s.write("a.txt", "uno\nDOS\n");
                s.write("nueva/ñandú.txt", "hola\n");
                std::fs::remove_file(s.repo().join("borrado.bin")).unwrap();
            })
            .unwrap();
        assert_eq!(step.title, "Cambia el dos");
        let mut paths: Vec<_> = step.files.iter().map(|f| (f.path.as_str(), f.lines)).collect();
        paths.sort_unstable();
        assert_eq!(
            paths,
            [
                ("a.txt", Some((1, 1))),
                ("borrado.bin", None),
                ("nueva/ñandú.txt", Some((1, 0)))
            ]
        );
        assert!(diff(&s.store(), &step).unwrap().contains("+DOS"));
        assert_eq!(s.git(&["count-objects"]), objects, "no se escribe en el repositorio");

        let undone = s.apply(&step, Direction::Undo);
        assert!(undone.undone);
        assert_eq!(s.read("a.txt").as_deref(), Some("uno\ndos\n"));
        assert_eq!(s.read("borrado.bin").as_deref(), Some("\0\u{1}dato"));
        assert_eq!(s.read("nueva/ñandú.txt"), None);
        assert_eq!(s.read("mio.txt").as_deref(), Some("mi nota\n"));
        assert_eq!(s.git(&["status", "--porcelain"]), status);
        assert_eq!(load(&s.store(), &step.root), std::slice::from_ref(&undone));

        let again = s.apply(&undone, Direction::Redo);
        assert!(!again.undone);
        assert_eq!(s.read("a.txt").as_deref(), Some("uno\nDOS\n"));
        assert_eq!(s.read("nueva/ñandú.txt").as_deref(), Some("hola\n"));
    }

    #[test]
    fn respeta_los_finales_de_linea_de_windows() {
        let s = Sandbox::new("crlf", "true");
        s.write("a.txt", "uno\r\ndos\r\n");
        s.write("viejo.txt", "x\r\n");
        s.git(&["add", "."]);
        s.git(&["commit", "-qm", "inicio"]);
        let step = s
            .step("cambia", || {
                s.write("a.txt", "uno\r\nDOS\r\n");
                std::fs::remove_file(s.repo().join("viejo.txt")).unwrap();
            })
            .unwrap();
        s.apply(&step, Direction::Undo);
        assert_eq!(s.read("a.txt").as_deref(), Some("uno\r\ndos\r\n"));
        assert_eq!(s.read("viejo.txt").as_deref(), Some("x\r\n"));
    }

    #[test]
    fn conserva_lo_que_el_usuario_cambio_despues_o_no_toca_nada() {
        let s = Sandbox::new("choque", "false");
        let text = |first: &str, last: &str| format!("{first}\n{}{last}\n", "igual\n".repeat(20));
        s.write("a.txt", &text("uno", "fin"));
        s.write("b.txt", "b\n");
        s.git(&["add", "."]);
        s.git(&["commit", "-qm", "inicio"]);
        let step = s
            .step("cambia", || {
                s.write("a.txt", &text("UNO", "fin"));
                s.write("b.txt", "B\n");
            })
            .unwrap();
        // En otra parte del mismo archivo: se conserva.
        s.write("a.txt", &text("UNO", "mi final"));
        let undone = s.apply(&step, Direction::Undo);
        assert_eq!(s.read("a.txt"), Some(text("uno", "mi final")));
        s.apply(&undone, Direction::Redo);

        // En la misma línea: no se toca ningún archivo, ni los que sí se podían.
        s.write("a.txt", &text("lo mío", "fin"));
        assert_eq!(
            apply(&s.store(), &step, Direction::Undo).unwrap(),
            Applied::Conflict("a.txt".into())
        );
        assert_eq!(s.read("a.txt"), Some(text("lo mío", "fin")));
        assert_eq!(s.read("b.txt").as_deref(), Some("B\n"));
    }

    #[test]
    fn nunca_borra_un_archivo_que_ya_estaba_ignorado() {
        let s = Sandbox::new("ignorado", "false");
        s.write(".gitignore", "secreto.env\n");
        s.write("secreto.env", "CLAVE=1\n");
        s.git(&["add", "."]);
        s.git(&["commit", "-qm", "inicio"]);
        std::thread::sleep(Duration::from_millis(50));
        let step = s
            .step("quita la regla", || {
                s.write(".gitignore", "nada\n");
                s.write("nuevo.txt", "n\n");
            })
            .unwrap();
        assert!(step.files.iter().all(|f| f.path != "secreto.env"), "{:?}", step.files);
        s.apply(&step, Direction::Undo);
        assert_eq!(s.read("secreto.env").as_deref(), Some("CLAVE=1\n"));
        assert_eq!(s.read("nuevo.txt"), None);
    }

    #[test]
    fn sin_cambios_no_hay_paso_y_los_viejos_se_limpian() {
        let s = Sandbox::new("limpieza", "false");
        s.write("a.txt", "a\n");
        assert_eq!(
            s.step("solo leer", || ()),
            None,
            "también en un repositorio sin commits"
        );
        let step = s.step("edita", || s.write("a.txt", "b\n")).unwrap();
        prune(&s.store(), SystemTime::now());
        assert_eq!(load(&s.store(), &step.root).len(), 1);
        prune(&s.store(), SystemTime::now() + KEEP * 2);
        assert!(load(&s.store(), &step.root).is_empty());
        assert!(
            begin(&s.store(), &s.base, "claude", "x").unwrap().is_none(),
            "no es un repositorio"
        );
    }

    #[test]
    fn mide_una_copia_con_sus_commits_y_archivos_nuevos() {
        let s = Sandbox::new("copia", "false");
        s.write("a.txt", "a\n");
        s.git(&["add", "."]);
        s.git(&["commit", "-qm", "inicio"]);
        let base = Baseline::new(&s.store(), &s.repo(), "codex", "tarea").unwrap();
        assert!(base.measure(&s.store()).unwrap().files.is_empty());
        s.write("a.txt", "b\n");
        s.git(&["commit", "-qam", "del agente"]);
        s.write("nuevo.txt", "1\n2\n");
        let step = base.measure(&s.store()).unwrap();
        let lines: Vec<_> = step.files.iter().map(|f| (f.path.as_str(), f.lines)).collect();
        assert_eq!(lines, [("a.txt", Some((1, 1))), ("nuevo.txt", Some((2, 0)))]);
        assert!(diff(&s.store(), &step).unwrap().contains("+2"));
        assert!(load(&s.store(), &step.root).is_empty(), "no es un paso de la lista");
    }

    #[test]
    fn archivos_en_conflicto_segun_git() {
        let err = "error: patch failed: src/a b.rs:12\nerror: src/a b.rs: patch does not apply\n\
                   error: nuevo.txt: already exists in working directory\n";
        assert_eq!(conflict_files(err), "nuevo.txt, src/a b.rs");
        assert_eq!(conflict_files("fatal: algo"), "fatal: algo");
    }
}

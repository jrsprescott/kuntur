//! Botones del proyecto (0.10.0): ejecutar, compilar, probar y revisar según los archivos de la
//! carpeta (`Cargo.toml`, `package.json`, `go.mod`, `pyproject.toml`, un `.sln`/`.csproj`), y cómo les
//! fue a las pruebas según lo que imprimieron. Sin GPUI.

use std::path::{Path, PathBuf};

/// Carpetas que se suben buscando el proyecto.
const MAX_UP: usize = 8;
/// Un `package.json` más grande no es de un proyecto.
const MAX_MANIFEST: u64 = 1024 * 1024;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum TaskKind {
    Run,
    Build,
    Test,
    Check,
}

/// Un botón: qué hace y el comando que escribe en la terminal. Los comandos son fijos: nada que
/// venga de los archivos del proyecto llega al shell.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ProjectTask {
    pub kind: TaskKind,
    pub command: &'static str,
}

/// El proyecto de una carpeta.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Project {
    pub root: PathBuf,
    /// Archivo del que salieron los botones.
    pub source: String,
    pub tasks: Vec<ProjectTask>,
}

/// El proyecto más cercano a `dir`, hacia arriba y sin salir de su repositorio ni llegar a `home`.
pub fn detect(dir: &Path, home: Option<&Path>) -> Option<Project> {
    for at in dir.ancestors().take(MAX_UP) {
        if home.is_some_and(|h| h == at) {
            return None;
        }
        if let Some(found) = project_at(at) {
            return Some(found);
        }
        if at.join(".git").exists() {
            return None;
        }
    }
    None
}

fn project_at(root: &Path) -> Option<Project> {
    use TaskKind::{Build, Check, Run, Test};
    let task = |kind, command| ProjectTask { kind, command };
    let project = |source: &str, tasks: Vec<ProjectTask>| {
        (!tasks.is_empty()).then(|| Project {
            root: root.to_path_buf(),
            source: source.to_string(),
            tasks,
        })
    };
    if root.join("Cargo.toml").is_file() {
        return project(
            "Cargo.toml",
            vec![
                task(Run, "cargo run"),
                task(Build, "cargo build"),
                task(Test, "cargo test"),
                task(Check, "cargo fmt --all --check"),
            ],
        );
    }
    let package = root.join("package.json");
    if package.is_file() {
        return project("package.json", node_tasks(root, &package));
    }
    if root.join("go.mod").is_file() {
        return project(
            "go.mod",
            vec![
                task(Run, "go run ."),
                task(Build, "go build ./..."),
                task(Test, "go test ./..."),
                task(Check, "gofmt -l ."),
            ],
        );
    }
    if let Some(name) = dotnet_file(root) {
        return project(
            &name,
            vec![
                task(Run, "dotnet run"),
                task(Build, "dotnet build"),
                task(Test, "dotnet test"),
                task(Check, "dotnet format --verify-no-changes"),
            ],
        );
    }
    if root.join("pyproject.toml").is_file() {
        return project("pyproject.toml", vec![task(Test, "python -m pytest")]);
    }
    None
}

fn dotnet_file(root: &Path) -> Option<String> {
    let mut names: Vec<String> = std::fs::read_dir(root)
        .ok()?
        .filter_map(Result::ok)
        .map(|f| f.file_name().to_string_lossy().into_owned())
        .filter(|n| [".sln", ".slnx", ".csproj"].iter().any(|e| n.ends_with(e)))
        .collect();
    names.sort_by_key(|n| (n.ends_with(".csproj"), n.clone()));
    names.into_iter().next()
}

/// Comandos de cada gestor de paquetes: (script, comando).
type Scripts = [(&'static str, &'static str); 7];
const NPM: Scripts = [
    ("dev", "npm run dev"),
    ("start", "npm run start"),
    ("build", "npm run build"),
    ("test", "npm run test"),
    ("lint", "npm run lint"),
    ("check", "npm run check"),
    ("format", "npm run format"),
];
const PNPM: Scripts = [
    ("dev", "pnpm run dev"),
    ("start", "pnpm run start"),
    ("build", "pnpm run build"),
    ("test", "pnpm run test"),
    ("lint", "pnpm run lint"),
    ("check", "pnpm run check"),
    ("format", "pnpm run format"),
];
const YARN: Scripts = [
    ("dev", "yarn run dev"),
    ("start", "yarn run start"),
    ("build", "yarn run build"),
    ("test", "yarn run test"),
    ("lint", "yarn run lint"),
    ("check", "yarn run check"),
    ("format", "yarn run format"),
];
const BUN: Scripts = [
    ("dev", "bun run dev"),
    ("start", "bun run start"),
    ("build", "bun run build"),
    ("test", "bun run test"),
    ("lint", "bun run lint"),
    ("check", "bun run check"),
    ("format", "bun run format"),
];

/// Los scripts conocidos que tenga el `package.json`, con su gestor de paquetes.
fn node_tasks(root: &Path, package: &Path) -> Vec<ProjectTask> {
    let small = std::fs::metadata(package).is_ok_and(|m| m.len() <= MAX_MANIFEST);
    let Some(manifest) = small
        .then(|| std::fs::read_to_string(package).ok())
        .flatten()
        .and_then(|text| serde_json::from_str::<serde_json::Value>(&text).ok())
    else {
        return Vec::new();
    };
    let commands = if root.join("pnpm-lock.yaml").is_file() {
        PNPM
    } else if root.join("yarn.lock").is_file() {
        YARN
    } else if root.join("bun.lock").is_file() || root.join("bun.lockb").is_file() {
        BUN
    } else {
        NPM
    };
    let wanted: [(TaskKind, &[&str]); 4] = [
        (TaskKind::Run, &["dev", "start"]),
        (TaskKind::Build, &["build"]),
        (TaskKind::Test, &["test"]),
        (TaskKind::Check, &["lint", "check", "format"]),
    ];
    wanted
        .into_iter()
        .filter_map(|(kind, scripts)| {
            let script = scripts.iter().find(|s| manifest["scripts"][**s].is_string())?;
            let (_, command) = commands.iter().find(|(name, _)| name == script)?;
            Some(ProjectTask { kind, command })
        })
        .collect()
}

/// Cuántas pruebas pasaron y cuántas no.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct TestCount {
    pub passed: u32,
    pub failed: u32,
}

/// Lee los resúmenes de cargo, jest, vitest, pytest y dotnet. `None` si no hay ninguno.
pub fn test_count(output: &str) -> Option<TestCount> {
    let mut total: Option<TestCount> = None;
    for line in output.lines().map(str::trim) {
        // "test result: ok. 12 passed; 0 failed; …", "Tests: 1 failed, 12 passed, 13 total",
        // "Tests  12 passed (12)", "==== 2 failed, 12 passed in 0.31s ====".
        let summary = line.starts_with("test result:")
            || line.starts_with("Tests")
            || (line.starts_with('=') && line.ends_with('='))
            || (line.starts_with("Passed!") || line.starts_with("Failed!"));
        if !summary {
            continue;
        }
        let words: Vec<&str> = line
            .split(|c: char| !c.is_alphanumeric())
            .filter(|w| !w.is_empty())
            .collect();
        // "12 passed"; en dotnet, al revés: "Passed: 12".
        let name_first = line.starts_with("Passed!") || line.starts_with("Failed!");
        let count = |word: &str| -> Option<u32> {
            words.array_windows().find_map(|&[a, b]| {
                let (name, n) = if name_first { (a, b) } else { (b, a) };
                name.eq_ignore_ascii_case(word).then(|| n.parse().ok()).flatten()
            })
        };
        let (passed, failed) = (count("passed"), count("failed"));
        if passed.is_some() || failed.is_some() {
            let t = total.get_or_insert_default();
            t.passed = t.passed.saturating_add(passed.unwrap_or(0));
            t.failed = t.failed.saturating_add(failed.unwrap_or(0));
        }
    }
    total
}

#[cfg(test)]
mod tests {
    use super::*;

    fn command(p: &Project, kind: TaskKind) -> Option<&'static str> {
        p.tasks.iter().find(|t| t.kind == kind).map(|t| t.command)
    }

    fn folder(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("kuntur-botones-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("src").join("dentro")).unwrap();
        dir
    }

    #[test]
    fn sube_hasta_el_proyecto_sin_salir_del_repositorio() {
        let root = folder("cargo");
        std::fs::write(root.join("Cargo.toml"), "[package]").unwrap();
        let p = detect(&root.join("src").join("dentro"), None).unwrap();
        assert_eq!((p.root.as_path(), p.source.as_str()), (root.as_path(), "Cargo.toml"));
        assert_eq!(command(&p, TaskKind::Test), Some("cargo test"));
        assert_eq!(
            detect(&root.join("src"), Some(&root)),
            None,
            "la carpeta personal no es un proyecto"
        );
        // Un repositorio adentro corta la búsqueda.
        std::fs::create_dir_all(root.join("src").join(".git")).unwrap();
        assert_eq!(detect(&root.join("src").join("dentro"), None), None);
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn solo_los_scripts_conocidos_de_package_json() {
        let root = folder("node");
        std::fs::write(
            root.join("package.json"),
            r#"{"scripts":{"start":"x","test":"y; rm -rf /","raro && calc":"z","lint":3}}"#,
        )
        .unwrap();
        std::fs::write(root.join("pnpm-lock.yaml"), "").unwrap();
        let p = detect(&root, None).unwrap();
        let commands: Vec<&str> = p.tasks.iter().map(|t| t.command).collect();
        assert_eq!(commands, ["pnpm run start", "pnpm run test"]);
        std::fs::write(root.join("package.json"), "{}").unwrap();
        assert_eq!(project_at(&root), None, "sin scripts no hay botones");
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn resumen_de_las_pruebas() {
        let t = |passed, failed| Some(TestCount { passed, failed });
        let cargo = "test result: ok. 12 passed; 0 failed; 1 ignored\ntest result: FAILED. 3 passed; 2 failed;";
        assert_eq!(test_count(cargo), t(15, 2));
        assert_eq!(test_count("Tests:       1 failed, 12 passed, 13 total"), t(12, 1));
        assert_eq!(test_count("      Tests  12 passed (12)"), t(12, 0));
        assert_eq!(test_count("===== 2 failed, 8 passed in 0.31s ====="), t(8, 2));
        assert_eq!(
            test_count("Passed!  - Failed:     0, Passed:    12, Skipped:     0, Total:    12"),
            t(12, 0)
        );
        assert_eq!(test_count("el agente dijo: 12 passed"), None);
    }
}

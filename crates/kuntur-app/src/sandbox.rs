//! Modo aislado (Fase 3, experimental): lógica pura del lado de Kuntur. Cómo se envuelve el shell
//! de una sesión con `kuntur-hook.exe aislar` y qué carpeta del proyecto se permite. Lo de Windows
//! (token de integridad baja, etiquetas, Job Object) vive en `kuntur-sandbox`; la vista, en
//! `workspace/sandbox_view.rs`. Ver `docs/sandbox.md`.

use std::path::{Path, PathBuf};

use kuntur_config::SandboxSettings;
use kuntur_sandbox::{Limits, Rejected, Roots, RunSpec, WritePlan, wrapper_args, write_plan};
use kuntur_term::PaneOptions;

/// Límites del Job Object según la configuración.
pub fn limits(settings: &SandboxSettings) -> Limits {
    Limits::from_settings(settings.memory_mb, settings.cpu_percent)
}

/// Qué puede escribir una sesión aislada en `project`: el proyecto, la configuración de los agentes
/// que existan y las carpetas extra de la configuración.
pub fn plan_for(
    project: &Path,
    settings: &SandboxSettings,
    roots: &Roots,
    exists: &dyn Fn(&Path) -> bool,
) -> WritePlan {
    let extra: Vec<PathBuf> = settings
        .extra_dirs
        .iter()
        .map(|d| d.trim())
        .filter(|d| !d.is_empty())
        .map(PathBuf::from)
        .collect();
    write_plan(project, &extra, roots, exists)
}

/// La carpeta del proyecto para una sesión aislada: la de la sesión activa, si se puede marcar.
pub fn project_dir(cwd: Option<&Path>, roots: &Roots) -> Result<PathBuf, ProjectError> {
    let cwd = cwd.ok_or(ProjectError::NoFolder)?;
    kuntur_sandbox::policy::check_writable(cwd, roots).map_err(ProjectError::Rejected)
}

/// Por qué no se puede abrir una sesión aislada en la carpeta actual.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ProjectError {
    /// La sesión no informó su carpeta (o es remota).
    NoFolder,
    Rejected(Rejected),
}

/// Las opciones del shell envueltas: `kuntur-hook.exe aislar --escribir … -- <shell> <args>`. La
/// carpeta, el tamaño y las variables quedan igual (el envoltorio las pasa al shell aislado).
pub fn wrap_options(opts: PaneOptions, hook: &Path, plan: &WritePlan, limits: Limits) -> PaneOptions {
    let mut program = vec![opts.program.clone()];
    program.extend(opts.args.iter().cloned());
    let spec = RunSpec {
        dirs: plan.dirs.clone(),
        files: plan.files.clone(),
        limits,
        program,
    };
    PaneOptions {
        program: hook.display().to_string(),
        args: wrapper_args(&spec),
        ..opts
    }
}

/// Qué marcas quitar del registro `all`: ninguna que use una sesión aislada abierta (`in_use`, sus
/// carpetas de proyecto) y, si hay alguna abierta, tampoco la configuración de los agentes (la
/// comparten todas).
pub fn to_unmark(all: &[PathBuf], in_use: &[PathBuf], home: Option<&Path>) -> Vec<PathBuf> {
    use kuntur_sandbox::policy::{AGENT_CONFIG_DIRS, AGENT_CONFIG_FILES, is_within};
    let shared: Vec<PathBuf> = home
        .map(|h| {
            AGENT_CONFIG_DIRS
                .iter()
                .chain(AGENT_CONFIG_FILES)
                .map(|d| h.join(d))
                .collect()
        })
        .unwrap_or_default();
    all.iter()
        .filter(|p| !in_use.iter().any(|u| is_within(p, u) || is_within(u, p)))
        .filter(|p| in_use.is_empty() || !shared.iter().any(|c| is_within(p, c)))
        .cloned()
        .collect()
}

/// PowerShell aislado: el historial de `PSReadLine` va a la carpeta temporal del modo aislado (la de
/// siempre, en `%APPDATA%`, no se puede escribir y PowerShell avisaría en cada comando). Solo toca el
/// shell predeterminado de Kuntur (`-Command <gancho del prompt>`); otros quedan igual.
pub fn powershell_history_in_temp(mut opts: PaneOptions) -> PaneOptions {
    const HISTORY: &str =
        "; try { Set-PSReadLineOption -HistorySavePath (Join-Path $env:TEMP 'historial-powershell.txt') } catch {}";
    let stem = Path::new(&opts.program)
        .file_stem()
        .map(|s| s.to_string_lossy().to_ascii_lowercase());
    if !matches!(stem.as_deref(), Some("pwsh" | "powershell")) {
        return opts;
    }
    let command = opts.args.iter().position(|a| a.eq_ignore_ascii_case("-Command"));
    if let Some(script) = command.and_then(|i| opts.args.get_mut(i + 1)) {
        script.push_str(HISTORY);
    }
    opts
}

/// `kuntur-hook.exe` junto a `kuntur.exe` (el envoltorio viaja en el mismo instalador).
pub fn hook_exe() -> Option<PathBuf> {
    std::env::current_exe()
        .ok()
        .map(|e| e.with_file_name("kuntur-hook.exe"))
        .filter(|p| p.is_file())
}

#[cfg(test)]
mod tests {
    use super::*;
    use kuntur_sandbox::Request;
    use kuntur_term::GridSize;

    fn roots() -> Roots {
        Roots {
            home: Some(PathBuf::from(r"C:\Users\Ana")),
            forbidden: vec![PathBuf::from(r"C:\Windows")],
        }
    }

    #[test]
    fn envuelve_el_shell_sin_perder_carpeta_ni_entorno() {
        let opts = PaneOptions {
            program: "pwsh.exe".into(),
            args: vec!["-NoLogo".into(), "-Command".into(), "function prompt { 'x' }".into()],
            cwd: Some(PathBuf::from(r"D:\web")),
            size: GridSize::new(100, 30),
            env: vec![("KUNTUR_SESSION".into(), "k1".into())],
            preamble: Vec::new(),
        };
        let plan = WritePlan {
            dirs: vec![PathBuf::from(r"D:\web")],
            files: Vec::new(),
            rejected: Vec::new(),
        };
        let limits = Limits {
            memory_mb: Some(1024),
            cpu_percent: None,
        };
        let wrapped = wrap_options(opts.clone(), Path::new(r"C:\Kuntur\kuntur-hook.exe"), &plan, limits);
        assert_eq!(wrapped.program, r"C:\Kuntur\kuntur-hook.exe");
        assert_eq!((wrapped.cwd.clone(), wrapped.env.clone()), (opts.cwd, opts.env));
        assert_eq!(wrapped.args[0], "aislar");
        let Ok(Request::Run(spec)) = kuntur_sandbox::parse_args(&wrapped.args[1..]) else {
            panic!("argumentos inválidos: {:?}", wrapped.args);
        };
        assert_eq!(spec.dirs, plan.dirs);
        assert_eq!(spec.limits, limits);
        assert_eq!(spec.program[0], "pwsh.exe");
        assert_eq!(spec.program[3], "function prompt { 'x' }");
    }

    #[test]
    fn quitar_marcas_que_no_se_usan() {
        let all = vec![
            PathBuf::from(r"D:\web"),
            PathBuf::from(r"D:\api"),
            PathBuf::from(r"C:\Users\Ana\.claude"),
            PathBuf::from(r"C:\Users\Ana\.claude.json"),
        ];
        let home = Some(Path::new(r"C:\Users\Ana"));
        // Sin sesiones aisladas abiertas: todas.
        assert_eq!(to_unmark(&all, &[], home), all);
        // Con una abierta en D:\web: ni esa ni la configuración compartida.
        assert_eq!(
            to_unmark(&all, &[PathBuf::from(r"d:\WEB\")], home),
            vec![PathBuf::from(r"D:\api")]
        );
    }

    #[test]
    fn historial_de_powershell_en_la_carpeta_temporal() {
        let size = GridSize::new(80, 24);
        let ps = powershell_history_in_temp(PaneOptions::for_shell(Some("powershell.exe"), size));
        let script = ps.args.last().unwrap();
        assert!(
            script.ends_with("catch {}") && script.contains("HistorySavePath"),
            "{script}"
        );
        let cmd = PaneOptions::for_shell(Some("cmd.exe"), size);
        assert_eq!(powershell_history_in_temp(cmd.clone()), cmd);
    }

    #[test]
    fn carpeta_del_proyecto() {
        let r = roots();
        assert_eq!(project_dir(None, &r), Err(ProjectError::NoFolder));
        assert_eq!(
            project_dir(Some(Path::new(r"D:\web")), &r),
            Ok(PathBuf::from(r"D:\web"))
        );
        assert!(matches!(
            project_dir(Some(Path::new(r"C:\Users\Ana")), &r),
            Err(ProjectError::Rejected(Rejected::Home(_)))
        ));
    }

    #[test]
    fn plan_con_carpetas_extra_y_limites() {
        let settings = SandboxSettings {
            enabled: true,
            memory_mb: 0,
            cpu_percent: 40,
            extra_dirs: vec![r"E:\datos".into(), "  ".into()],
        };
        let plan = plan_for(Path::new(r"D:\web"), &settings, &roots(), &|_| false);
        assert_eq!(plan.dirs, vec![PathBuf::from(r"D:\web"), PathBuf::from(r"E:\datos")]);
        assert_eq!(
            limits(&settings),
            Limits {
                memory_mb: None,
                cpu_percent: Some(40)
            }
        );
    }
}

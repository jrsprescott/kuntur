//! Mejora 5 (2026-12) · Preparación del worktree de un agente: al crearlo se copian los archivos de
//! `.worktreeinclude` (en segundo plano, junto con `git worktree add`) y, si el repositorio tiene
//! `kuntur-setup.ps1` (o `.kuntur/setup.ps1`), se corre en la terminal acoplada de la sesión, con su
//! salida a la vista. La lógica (reglas, rutas seguras, copia) vive en
//! `kuntur_agents::worktree_include`.

use kuntur_agents::worktree::WorktreePlan;
use kuntur_agents::worktree_include::{self, IncludeReport};

use super::*;
use crate::dock::Slot;
use crate::i18n::{Lang, T, tr};

/// Espera antes de escribir en la acoplada recién abierta (que su shell arranque).
const DOCK_DELAY: Duration = Duration::from_millis(1_500);

/// Lo que se preparó en segundo plano para el worktree nuevo.
#[derive(Debug, Default)]
pub(super) struct WorktreePrep {
    report: IncludeReport,
    script: Option<PathBuf>,
}

/// Copia lo de `.worktreeinclude` y busca el script de preparación. Toca el disco: se llama fuera
/// del hilo de la UI.
pub(super) fn prepare(plan: &WorktreePlan) -> WorktreePrep {
    WorktreePrep {
        report: worktree_include::copy_included(&plan.repo, &plan.path),
        script: worktree_include::setup_script(&plan.path, &plan.repo),
    }
}

/// Línea que corre el script en PowerShell (la acoplada del worktree usa el shell de la sesión,
/// que para un worktree es el predeterminado). Respeta la política de ejecución del usuario.
fn script_line(script: &Path, shell: ShellFlavor) -> String {
    let path = script.to_string_lossy();
    match shell {
        ShellFlavor::PowerShell => format!("& {}", kuntur_agents::quote_arg(&path, shell)),
        ShellFlavor::Cmd | ShellFlavor::Posix => launch_line(
            "powershell",
            &["-NoProfile".into(), "-File".into(), path.into_owned()],
            shell,
        ),
    }
}

/// Aviso de lo que se hizo: "Worktree en la rama X · 2 archivos de .worktreeinclude · …".
fn summary(branch: &str, prep: &WorktreePrep, lang: Lang) -> String {
    let t = |key| tr(lang, key);
    let r = &prep.report;
    let mut parts = vec![format!("{} {branch}", t(T::WtBranch))];
    if !r.copied.is_empty() {
        parts.push(format!("{} {}", r.copied.len(), t(T::WtCopied)));
    }
    if r.existing > 0 {
        parts.push(format!("{} {}", r.existing, t(T::WtExisting)));
    }
    if r.links > 0 || !r.rejected.is_empty() {
        parts.push(format!("{} {}", r.links + r.rejected.len(), t(T::WtSkipped)));
    }
    if r.truncated {
        parts.push(t(T::WtTruncated).to_string());
    }
    if !r.errors.is_empty() {
        parts.push(format!("{} {}", r.errors.len(), t(T::WtErrors)));
    }
    if let Some(name) = prep.script.as_ref().and_then(|s| s.file_name()) {
        parts.push(format!("{} {}", t(T::WtScript), name.to_string_lossy()));
    }
    parts.join(" · ")
}

impl Workspace {
    /// Después de abrir la sesión del worktree: avisa lo copiado y corre el script de preparación
    /// en la acoplada (abierta, a la vista, en la carpeta del worktree).
    pub(super) fn finish_worktree_setup(
        &mut self,
        plan: &WorktreePlan,
        prep: &WorktreePrep,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.show_notice(summary(&plan.branch, prep, crate::i18n::current()), cx);
        let Some(script) = prep.script.as_deref() else {
            return;
        };
        let Some(sid) = self.sessions.active_id() else {
            return;
        };
        if let Some(e) = self.sessions.get_mut(sid)
            && !e.value.dock_state.open
        {
            e.value.dock_state.toggle(Slot::Main);
        }
        let existed = self.sessions.get(sid).is_some_and(|e| e.value.dock.is_some());
        self.ensure_dock(sid, window, cx);
        let shell = self.sessions.get(sid).and_then(|e| e.value.shell.clone());
        let line = script_line(script, ShellFlavor::from_program(shell.as_deref()));
        if let Some(dock) = self.sessions.get(sid).and_then(|e| e.value.dock.clone()) {
            dock.read(cx)
                .send_line(line, if existed { Duration::ZERO } else { DOCK_DELAY });
        }
        // El agente sigue en la principal: el teclado vuelve ahí.
        if let Some(e) = self.sessions.get_mut(sid) {
            e.value.dock_state.set_focus(Slot::Main);
        }
        self.focus_active(window, cx);
        cx.notify();
    }
}

#[cfg(test)]
mod tests {
    // Sin `use super::*`: gpui-kit exporta su propio `test`.
    use std::path::{Path, PathBuf};

    use kuntur_agents::ShellFlavor;
    use kuntur_agents::worktree_include::IncludeReport;

    use super::{Lang, WorktreePrep, script_line, summary};

    #[test]
    fn linea_del_script_segun_el_shell() {
        let p = Path::new(r"D:\proy\web-claude-1\kuntur-setup.ps1");
        assert_eq!(
            script_line(p, ShellFlavor::PowerShell),
            r"& D:\proy\web-claude-1\kuntur-setup.ps1"
        );
        let con_espacio = Path::new(r"D:\mis proy\kuntur-setup.ps1");
        assert_eq!(
            script_line(con_espacio, ShellFlavor::PowerShell),
            r"& 'D:\mis proy\kuntur-setup.ps1'"
        );
        assert_eq!(
            script_line(con_espacio, ShellFlavor::Cmd),
            r#"powershell -NoProfile -File "D:\mis proy\kuntur-setup.ps1""#
        );
    }

    #[test]
    fn resumen_del_aviso() {
        let prep = WorktreePrep {
            report: IncludeReport {
                copied: vec![PathBuf::from(".env"), PathBuf::from("a.pem")],
                existing: 1,
                ..IncludeReport::default()
            },
            script: Some(PathBuf::from(r"D:\w\kuntur-setup.ps1")),
        };
        assert_eq!(
            summary("kuntur/claude-1", &prep, Lang::Es),
            "Worktree en la rama kuntur/claude-1 · 2 archivos copiados de .worktreeinclude · 1 ya existían · preparando con kuntur-setup.ps1"
        );
        assert_eq!(
            summary("kuntur/codex-2", &WorktreePrep::default(), Lang::Es),
            "Worktree en la rama kuntur/codex-2"
        );
    }
}

//! Modo aislado para agentes (Fase 3, experimental; apagado por defecto: Configuración → Terminal).
//!
//! "Agentes: abrir X aislado" (paleta) o una plantilla con `aislada = true` abren una sesión nueva
//! cuyo shell corre con `kuntur-hook.exe aislar` (integridad baja + Job Object): el agente y sus
//! hijos solo escriben en la carpeta del proyecto, en la configuración del agente y en una carpeta
//! temporal propia. La pestaña lleva un candado. Al cerrarla, un aviso ofrece quitar las marcas de
//! las carpetas (también desde la paleta). Lógica pura en `crate::sandbox` y `kuntur-sandbox`; ver
//! `docs/sandbox.md`.

use kuntur_sandbox::Roots;

use super::toast_view::{Toast, ToastAction, ToastButton, ToastIcon};
use super::*;
use crate::i18n::{T, t};
use crate::sandbox::ProjectError;

/// Estado del modo aislado en la ventana.
#[derive(Default)]
pub(super) struct SandboxState {
    /// Sesiones aisladas y la carpeta del proyecto de cada una.
    isolated: HashMap<u64, PathBuf>,
    /// La próxima sesión que se abra va aislada en esta carpeta.
    next: Option<PathBuf>,
    /// Prueba de humo: solo se marca la carpeta SINTÉTICA, nunca la configuración real de los agentes.
    smoke: bool,
}

impl Workspace {
    /// El modo aislado está encendido (solo Windows).
    pub(super) fn sandbox_enabled(&self) -> bool {
        cfg!(windows) && self.settings.sandbox.enabled
    }

    pub(super) fn is_isolated(&self, id: u64) -> bool {
        self.sandbox.isolated.contains_key(&id)
    }

    /// Enganche de `add_session`: si la próxima sesión va aislada, envuelve su shell con
    /// `kuntur-hook.exe aislar` (y arranca en la carpeta del proyecto). Devuelve la carpeta.
    pub(super) fn sandbox_prepare(
        &mut self,
        opts: PaneOptions,
        cx: &mut Context<Self>,
    ) -> (PaneOptions, Option<PathBuf>) {
        let Some(project) = self.sandbox.next.take() else {
            return (opts, None);
        };
        let Some(hook) = crate::sandbox::hook_exe() else {
            self.show_notice(t(T::SandboxNoHook), cx);
            return (opts, None);
        };
        let smoke = self.sandbox.smoke;
        let exists = move |p: &Path| !smoke && p.exists();
        let plan = crate::sandbox::plan_for(&project, &self.settings.sandbox, &Roots::from_env(), &exists);
        if !plan.rejected.is_empty() {
            let why: Vec<String> = plan.rejected.iter().map(ToString::to_string).collect();
            self.show_notice(format!("{}: {}", t(T::SandboxSkipped), why.join(" · ")), cx);
        }
        let opts = crate::sandbox::powershell_history_in_temp(opts);
        let mut opts = crate::sandbox::wrap_options(opts, &hook, &plan, crate::sandbox::limits(&self.settings.sandbox));
        opts.cwd = Some(project.clone());
        (opts, Some(project))
    }

    /// Enganche de `add_session`: recuerda que la sesión `id` es aislada.
    pub(super) fn sandbox_register(&mut self, id: u64, project: Option<PathBuf>) {
        if let Some(project) = project {
            self.sandbox.isolated.insert(id, project);
        }
    }

    /// Al restaurar una sesión guardada aislada (y con el modo encendido), la próxima va aislada.
    pub(super) fn sandbox_restore(&mut self, saved: &SessionConfig) {
        if self.sandbox_enabled()
            && let Some(dir) = &saved.sandbox
        {
            self.sandbox.next = Some(PathBuf::from(dir));
        }
    }

    /// Lo que se guarda de la sesión en `config.toml`.
    pub(super) fn sandbox_saved(&self, id: u64) -> Option<String> {
        self.sandbox.isolated.get(&id).map(|p| p.display().to_string())
    }

    /// Enganche de `close_session`: si era la última sesión aislada de su carpeta, un aviso ofrece
    /// quitar las marcas.
    pub(super) fn sandbox_closed(&mut self, id: u64, cx: &mut Context<Self>) {
        let Some(project) = self.sandbox.isolated.remove(&id) else {
            return;
        };
        if self.sandbox.isolated.values().any(|p| p == &project) {
            return;
        }
        self.sandbox_offer_unmark(Some(&project), cx);
    }

    /// Aviso con "Quitar marcas" (al cerrar una sesión aislada o apagar el modo).
    pub(super) fn sandbox_offer_unmark(&mut self, project: Option<&Path>, cx: &mut Context<Self>) {
        let toast = Toast {
            icon: ToastIcon::Done,
            title: t(T::SandboxClosedTitle).to_string(),
            body: Some(match project {
                Some(p) => format!("{} {}", t(T::SandboxClosedBody), p.display()),
                None => t(T::SandboxMarksLeft).to_string(),
            }),
            mono: false,
            buttons: vec![
                ToastButton {
                    label: t(T::SandboxUnmark).to_string(),
                    action: ToastAction::UnmarkIsolated,
                    primary: true,
                },
                ToastButton {
                    label: t(T::SandboxKeep).to_string(),
                    action: ToastAction::Dismiss,
                    primary: false,
                },
            ],
            sticky: false,
        };
        self.show_toast(toast, cx);
    }

    /// "Agentes: abrir X aislado": sesión nueva aislada en la carpeta de la sesión activa y el
    /// agente adentro.
    pub(super) fn launch_isolated(&mut self, agent_id: &str, window: &mut Window, cx: &mut Context<Self>) {
        if !self.sandbox_enabled() {
            self.show_notice(t(T::SandboxOff), cx);
            return;
        }
        let Some(agent) = self.catalog.get(agent_id).cloned() else {
            return;
        };
        let project = match crate::sandbox::project_dir(self.active_cwd(cx).as_deref(), &Roots::from_env()) {
            Ok(p) => p,
            Err(ProjectError::NoFolder) => {
                self.show_notice(t(T::SandboxNoFolder), cx);
                return;
            }
            Err(ProjectError::Rejected(e)) => {
                self.show_notice(format!("{}: {e}", t(T::SandboxBadFolder)), cx);
                return;
            }
        };
        let Some(session) = self.open_isolated_session(project, Some(agent.name.clone()), window, cx) else {
            return;
        };
        let line = self.agent_launch_line(session, &agent, ShellFlavor::from_program(None), cx);
        if let Some(view) = self.terminal(session, false) {
            // Marcar la carpeta la primera vez puede tardar: la línea espera en la entrada del shell.
            view.read(cx).send_line(line, Duration::from_millis(2_500));
        }
        self.busy.insert((session, false));
        self.focus_active(window, cx);
        cx.notify();
    }

    /// Sesión nueva aislada en `project` (el shell predeterminado). Devuelve su id si quedó aislada.
    pub(super) fn open_isolated_session(
        &mut self,
        project: PathBuf,
        name: Option<String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<u64> {
        self.sandbox.next = Some(project);
        self.add_session(name, None, None, window, cx);
        self.sandbox.next = None;
        let session = self.sessions.active_id().filter(|&id| self.is_isolated(id))?;
        self.hide_usage();
        self.hide_audit();
        self.persist();
        Some(session)
    }

    /// Quita la marca de integridad baja de las carpetas registradas (menos las que usa una sesión
    /// aislada abierta), en segundo plano.
    pub(super) fn unmark_isolated(&mut self, cx: &mut Context<Self>) {
        let in_use: Vec<PathBuf> = self.sandbox.isolated.values().cloned().collect();
        let home = Roots::from_env().home;
        cx.spawn(async move |this, cx| {
            let (done, failed) = cx
                .background_executor()
                .spawn(async move {
                    let Some(record) = kuntur_sandbox::record::record_path() else {
                        return (0, Vec::new());
                    };
                    let all = kuntur_sandbox::record::load(&record);
                    let todo = crate::sandbox::to_unmark(&all, &in_use, home.as_deref());
                    let (done, failed) = kuntur_sandbox::unmark_all(&todo);
                    let _ = kuntur_sandbox::record::remove(&record, &done);
                    (done.len(), failed)
                })
                .await;
            let _ = this.update(cx, |w, cx| {
                let text = if failed.is_empty() {
                    format!("{}: {done}", t(T::SandboxUnmarked))
                } else {
                    let names: Vec<String> = failed.iter().map(|(p, e)| format!("{} ({e})", p.display())).collect();
                    format!("{}: {}", t(T::SandboxUnmarkFailed), names.join(" · "))
                };
                w.show_toast(Toast::confirm(text), cx);
            });
        })
        .detach();
    }

    /// Candado de la pestaña de una sesión aislada.
    pub(super) fn sandbox_lock(&self, id: u64) -> Option<AnyElement> {
        self.is_isolated(id).then(|| {
            Icon::new(IconName::Lock)
                .size(px(12.))
                .flex_shrink_0()
                .text_color(self.colors.accent)
                .into_any_element()
        })
    }

    /// Texto de ayuda de la pestaña con "Aislado: solo escribe en <carpeta>".
    pub(super) fn sandbox_tip(&self, id: u64, tip: SharedString) -> SharedString {
        match self.sandbox.isolated.get(&id) {
            Some(p) => format!("{tip}\n{} {}", t(T::SandboxTabTip), p.display()).into(),
            None => tip,
        }
    }

    // ── Prueba de humo ──────────────────────────────────────────────────────

    /// `KUNTUR_SMOKE_SANDBOX=<carpeta SINTÉTICA>`: a los 3 s, una sesión aislada en esa carpeta (el
    /// modo se enciende solo en memoria) que prueba escribir dentro y fuera.
    pub(super) fn smoke_sandbox(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Ok(dir) = std::env::var("KUNTUR_SMOKE_SANDBOX") else {
            return;
        };
        self.config_path = None;
        self.settings.sandbox.enabled = true;
        self.sandbox.smoke = true;
        cx.spawn_in(window, async move |this, cx| {
            cx.background_executor().timer(Duration::from_millis(3_000)).await;
            let _ = this.update_in(cx, |w, window, cx| {
                let Some(id) = w.open_isolated_session(PathBuf::from(dir), Some("agente-demo".into()), window, cx)
                else {
                    return;
                };
                if let Some(view) = w.terminal(id, false) {
                    let demo = concat!(
                        "cls; Write-Host 'Integridad:' (whoami /groups | Select-String 'S-1-16' | ",
                        "% { ($_ -split '\\s+')[0..2] -join ' ' }); ",
                        "'hola' > dentro.txt; Write-Host 'Dentro del proyecto:' (Test-Path dentro.txt); ",
                        "try { Set-Content \"$env:USERPROFILE\\fuera-kuntur.txt\" x -ErrorAction Stop } ",
                        "catch { Write-Host 'Fuera del proyecto:' $_.Exception.Message -ForegroundColor Red }"
                    );
                    view.read(cx).send_line(demo.to_string(), Duration::from_millis(2_500));
                }
                w.focus_active(window, cx);
                cx.notify();
            });
        })
        .detach();
    }
}

impl Workspace {
    /// Nombres de los agentes instalados (en el orden de la paleta) para "abrir … aislado"; `None`
    /// con el modo apagado.
    pub(super) fn sandbox_palette_names(&self) -> Option<Vec<String>> {
        self.sandbox_enabled().then(|| {
            self.installed
                .iter()
                .filter_map(|id| self.catalog.get(id).map(|a| a.name.clone()))
                .collect()
        })
    }
}

impl Workspace {
    /// Plantilla con `aislada = true`: la próxima sesión va aislada en su carpeta (si el modo está
    /// encendido y la carpeta se puede marcar; si no, avisa y se abre normal).
    pub(super) fn sandbox_for_template(&mut self, isolated: bool, dir: Option<&Path>, cx: &mut Context<Self>) {
        if !isolated {
            return;
        }
        if !self.sandbox_enabled() {
            self.show_notice(t(T::SandboxOff), cx);
            return;
        }
        match crate::sandbox::project_dir(dir, &Roots::from_env()) {
            Ok(project) => self.sandbox.next = Some(project),
            Err(ProjectError::NoFolder) => self.show_notice(t(T::SandboxNoFolder), cx),
            Err(ProjectError::Rejected(e)) => self.show_notice(format!("{}: {e}", t(T::SandboxBadFolder)), cx),
        }
    }
}

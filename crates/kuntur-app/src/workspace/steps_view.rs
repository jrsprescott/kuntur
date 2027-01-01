//! Pestaña "Pasos" del panel de archivos (0.10.0): cada pedido a un agente con lo que cambió, para
//! verlo, deshacerlo y rehacerlo. La lógica está en `crate::agent_steps`; aquí, un hilo de trabajo
//! que hace todo en orden (las fotos de git no se pisan con un "deshacer") y el dibujo.

use std::time::{Instant, SystemTime};

use kuntur_hook::{EventKind, HookEvent};

use super::*;
use crate::agent_steps::{self, Applied, Direction, OpenStep, Step, StepFile};
use crate::i18n::{T, current, t};

/// Archivos que se listan en cada tarjeta.
const FILES_SHOWN: usize = 6;
/// Si la foto del comienzo sale más tarde que esto, el agente ya pudo haber cambiado algo y el paso
/// quedaría incompleto: no se guarda.
const LATE: Duration = Duration::from_secs(5);

enum Job {
    Begin {
        pane: String,
        cwd: PathBuf,
        agent: String,
        prompt: String,
        asked: Instant,
    },
    End {
        pane: String,
    },
    Load {
        cwd: PathBuf,
    },
    Apply {
        step: Arc<Step>,
        direction: Direction,
    },
}

enum Report {
    Opened {
        pane: String,
        root: PathBuf,
    },
    Closed {
        pane: String,
    },
    Root {
        cwd: PathBuf,
        root: Option<PathBuf>,
    },
    List {
        root: PathBuf,
        steps: Vec<Arc<Step>>,
    },
    Applied {
        direction: Direction,
        result: Result<Applied, String>,
    },
    Busy,
}

#[derive(Default)]
pub(super) struct StepsState {
    jobs: Option<smol::channel::Sender<Job>>,
    /// Repositorio de cada carpeta consultada.
    roots: HashMap<PathBuf, Option<PathBuf>>,
    lists: HashMap<PathBuf, Vec<Arc<Step>>>,
    /// Terminales con un agente a mitad de un paso, y en qué repositorio.
    open: HashMap<String, PathBuf>,
    /// Sesiones cuyo panel muestra los pasos.
    shown: HashSet<u64>,
    /// Tarjeta abierta (si no, la primera) y la que espera confirmación.
    selected: Option<String>,
    confirm: Option<String>,
    applying: bool,
}

/// Dónde se guardan. En las pruebas de humo, solo si se pide, y nunca en la carpeta real.
pub(super) fn store_dir() -> Option<PathBuf> {
    if let Some(dir) = std::env::var_os("KUNTUR_SMOKE_STEPS") {
        return Some(dir.into());
    }
    let smoke = std::env::vars_os().any(|(k, _)| k.to_string_lossy().starts_with("KUNTUR_SMOKE_"));
    (!smoke && !cfg!(test)).then(|| kuntur_config::dirs::local_dir().join("pasos"))
}

/// Lo que hace el hilo de trabajo, con los pasos en curso.
struct Recorder {
    store: PathBuf,
    open: HashMap<String, OpenStep>,
}

impl Recorder {
    fn list(&self, root: PathBuf) -> Report {
        let steps = agent_steps::load(&self.store, &root);
        Report::List {
            root,
            steps: steps.into_iter().map(Arc::new).collect(),
        }
    }

    fn end(&mut self, pane: String) -> Vec<Report> {
        let Some(open) = self.open.remove(&pane) else {
            return Vec::new();
        };
        let root = open.root.clone();
        // Si git falla (un archivo tomado por otro programa) no hay paso: mejor ninguno que uno incompleto.
        let saved = matches!(agent_steps::finish(open), Ok(Some(_)));
        let mut out = vec![Report::Closed { pane }];
        if saved {
            out.push(self.list(root));
        }
        out
    }

    fn run(&mut self, job: Job) -> Vec<Report> {
        match job {
            Job::Begin {
                pane,
                cwd,
                agent,
                prompt,
                asked,
            } => {
                // Un pedido nuevo sin que avisara el final del anterior (se interrumpió).
                let mut out = self.end(pane.clone());
                let Ok(Some(mut open)) = agent_steps::begin(&self.store, &cwd, &agent, &prompt) else {
                    return out;
                };
                if asked.elapsed() > LATE {
                    open.cancel();
                    return out;
                }
                for other in self.open.values_mut().filter(|o| o.root == open.root) {
                    other.shared = true;
                    open.shared = true;
                }
                out.push(Report::Opened {
                    pane: pane.clone(),
                    root: open.root.clone(),
                });
                self.open.insert(pane, open);
                out
            }
            Job::End { pane } => self.end(pane),
            Job::Load { cwd } => {
                let root = agent_steps::root_of(&cwd);
                let list = root.clone().map(|r| self.list(r));
                std::iter::once(Report::Root { cwd, root }).chain(list).collect()
            }
            Job::Apply { step, direction } => {
                if self.open.values().any(|o| o.root == step.root) {
                    return vec![Report::Busy];
                }
                let result = agent_steps::apply(&self.store, &step, direction).map_err(|e| format!("{e:#}"));
                vec![Report::Applied { direction, result }, self.list(step.root.clone())]
            }
        }
    }
}

impl Workspace {
    // ── Registrar los pasos ─────────────────────────────────────────────────

    /// Manda un trabajo; el hilo se crea con el primero.
    fn steps_send(&mut self, job: Job, cx: &mut Context<Self>) {
        if self.steps.jobs.is_none() {
            let Some(store) = store_dir() else { return };
            let (jobs, todo) = smol::channel::unbounded::<Job>();
            let (reports, news) = smol::channel::unbounded::<Report>();
            cx.background_executor()
                .spawn(async move {
                    agent_steps::prune(&store, SystemTime::now());
                    let mut recorder = Recorder {
                        store,
                        open: HashMap::new(),
                    };
                    while let Ok(job) = todo.recv().await {
                        for report in recorder.run(job) {
                            if reports.send(report).await.is_err() {
                                return;
                            }
                        }
                    }
                })
                .detach();
            cx.spawn(async move |this, cx| {
                while let Ok(report) = news.recv().await {
                    if this.update(cx, |w, cx| w.steps_report(report, cx)).is_err() {
                        break;
                    }
                }
            })
            .detach();
            self.steps.jobs = Some(jobs);
        }
        if let Some(jobs) = &self.steps.jobs {
            // Sin límite y el hilo vive lo mismo que la ventana: solo falla al cerrarse.
            let _ = jobs.try_send(job);
        }
    }

    /// Evento de un gancho: un pedido abre el paso y el final del turno lo cierra.
    pub(super) fn note_step_event(&mut self, ev: &HookEvent, cx: &mut Context<Self>) {
        if !self.settings.deshacer_pasos || ev.agent_id.is_some() {
            return;
        }
        let pane = ev.pane.clone();
        match ev.kind {
            EventKind::Prompt => {
                let folder = ev.cwd.as_ref().map(PathBuf::from);
                let Some(cwd) = folder.or_else(|| self.terminal_by_token(&pane)?.read(cx).cwd()) else {
                    return;
                };
                let prompt = ev.prompt.as_deref().unwrap_or_default();
                let job = Job::Begin {
                    pane,
                    cwd,
                    agent: ev.agent.clone().unwrap_or_else(|| "claude".into()),
                    prompt: kuntur_audit::redact::redact_text(prompt).into_owned(),
                    asked: Instant::now(),
                };
                self.steps_send(job, cx);
            }
            EventKind::Stop | EventKind::StopFailure | EventKind::Interrupt | EventKind::SessionEnd
                if self.steps.jobs.is_some() =>
            {
                self.steps_send(Job::End { pane }, cx);
            }
            _ => {}
        }
    }

    fn steps_report(&mut self, report: Report, cx: &mut Context<Self>) {
        match report {
            Report::Opened { pane, root } => {
                self.steps.open.insert(pane, root);
            }
            Report::Closed { pane } => {
                self.steps.open.remove(&pane);
            }
            Report::Root { cwd, root } => {
                self.steps.roots.insert(cwd, root);
            }
            Report::List { root, steps } => {
                self.steps.lists.insert(root, steps);
            }
            Report::Busy => {
                self.steps.applying = false;
                self.show_notice(t(T::StepBusy), cx);
            }
            Report::Applied { direction, result } => {
                self.steps.applying = false;
                let done = match direction {
                    Direction::Undo => T::StepUndone,
                    Direction::Redo => T::StepRedone,
                };
                let notice = match result {
                    Ok(Applied::Done(_)) => t(done).to_string(),
                    Ok(Applied::Conflict(files)) => format!("{}: {files}", t(T::StepConflict)),
                    Err(e) => format!("{}: {e}", t(T::StepFailed)),
                };
                self.show_notice(notice, cx);
                self.files_marks_stale();
            }
        }
        cx.notify();
    }

    /// En cada lectura del monitor: los pasos de la carpeta a la vista y los agentes que se cerraron.
    pub(super) fn steps_on_sample(&mut self, cx: &mut Context<Self>) {
        if !self.settings.deshacer_pasos {
            return;
        }
        if !self.steps.open.is_empty() {
            let live = self.live_terminals();
            let gone: Vec<String> = self
                .steps
                .open
                .keys()
                .filter(|p| !live.contains_key(*p))
                .cloned()
                .collect();
            for pane in gone {
                self.steps.open.remove(&pane);
                self.steps_send(Job::End { pane }, cx);
            }
        }
        // Solo con el panel abierto: saber el repositorio cuesta lanzar git una vez por carpeta.
        if self.files_open()
            && let Some(cwd) = self.steps_cwd(cx)
            && !self.steps.roots.contains_key(&cwd)
        {
            self.steps.roots.insert(cwd.clone(), None);
            self.steps_send(Job::Load { cwd }, cx);
        }
    }

    // ── Panel ───────────────────────────────────────────────────────────────

    fn steps_cwd(&self, cx: &App) -> Option<PathBuf> {
        let active = self.sessions.active().filter(|e| e.value.remote.is_none())?;
        active.value.view.read(cx).cwd()
    }

    /// Pasos del repositorio de la sesión activa.
    fn steps_here(&self, cx: &App) -> Option<(&PathBuf, &[Arc<Step>])> {
        let root = self.steps.roots.get(&self.steps_cwd(cx)?)?.as_ref()?;
        Some((root, self.steps.lists.get(root).map_or(&[], Vec::as_slice)))
    }

    pub(super) fn steps_shown(&self, cx: &App) -> bool {
        let active = self.sessions.active_id();
        self.settings.deshacer_pasos
            && active.is_some_and(|id| self.steps.shown.contains(&id))
            && self.steps_here(cx).is_some()
    }

    /// Cantidad para la pestaña; `None` si la carpeta no es de un repositorio (no hay pestaña).
    pub(super) fn steps_count(&self, cx: &App) -> Option<usize> {
        if !self.settings.deshacer_pasos {
            return None;
        }
        self.steps_here(cx).map(|(_, steps)| steps.len())
    }

    pub(super) fn show_steps(&mut self, show: bool, cx: &mut Context<Self>) {
        let Some(id) = self.sessions.active_id() else { return };
        if show {
            self.steps.shown.insert(id);
        } else {
            self.steps.shown.remove(&id);
        }
        self.steps.confirm = None;
        cx.notify();
    }

    fn apply_step(&mut self, step: &Arc<Step>, cx: &mut Context<Self>) {
        let direction = if step.undone { Direction::Redo } else { Direction::Undo };
        if direction == Direction::Undo && self.steps.confirm.as_ref() != Some(&step.id) {
            self.steps.confirm = Some(step.id.clone());
            cx.notify();
            return;
        }
        self.steps.confirm = None;
        self.steps.applying = true;
        let step = Arc::clone(step);
        self.steps_send(Job::Apply { step, direction }, cx);
        cx.notify();
    }

    pub(super) fn render_steps(&self, cx: &mut Context<Self>) -> AnyElement {
        let c = &self.colors;
        let Some((root, steps)) = self.steps_here(cx) else {
            return Empty.into_any_element();
        };
        let working = self.steps.open.values().any(|r| r == root);
        if steps.is_empty() {
            let (title, hint) = if working {
                (T::StepWorking, T::StepWorkingHint)
            } else {
                (T::StepsEmpty, T::StepsEmptyHint)
            };
            return files_panel::empty_note(c, t(title), t(hint)).into_any_element();
        }
        let chosen = self.steps.selected.as_ref();
        let open = steps.iter().position(|s| Some(&s.id) == chosen).unwrap_or_default();
        let steps = steps.to_vec();
        let cards: Vec<AnyElement> = steps
            .iter()
            .enumerate()
            .map(|(i, step)| {
                let actions = (i == open).then(|| self.step_actions(step, working, cx));
                self.step_card(step, actions, cx)
            })
            .collect();
        v_flex()
            .id("steps")
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .p(px(8.))
            .gap(px(8.))
            .when(working, |d| {
                d.child(
                    div()
                        .px(px(6.))
                        .text_size(px(12.))
                        .text_color(c.muted)
                        .child(t(T::StepWorking)),
                )
            })
            .children(cards)
            .into_any_element()
    }

    /// Una tarjeta; la abierta trae sus botones (`actions`).
    fn step_card(&self, step: &Arc<Step>, actions: Option<AnyElement>, cx: &mut Context<Self>) -> AnyElement {
        let c = &self.colors;
        let open = actions.is_some();
        let id = step.id.clone();
        let title = if step.title.is_empty() {
            t(T::StepNoTitle).to_string()
        } else {
            step.title.clone()
        };
        let now = now_secs();
        let more = step.files.len().saturating_sub(FILES_SHOWN);
        let tip = SharedString::from(title.clone());
        v_flex()
            .id(SharedString::from(format!("step-{id}")))
            .flex_shrink_0()
            .p(px(12.))
            .gap(px(8.))
            .rounded(px(10.))
            .border_1()
            .border_color(if open { c.accent.opacity(0.7) } else { c.border })
            .bg(c.surface_2)
            .when(step.undone, |d| d.opacity(0.75))
            .when(!open, |d| {
                d.cursor_pointer().on_click(cx.listener(move |this, _, _, cx| {
                    this.steps.selected = Some(id.clone());
                    this.steps.confirm = None;
                    cx.notify();
                }))
            })
            .child(
                h_flex()
                    .gap(px(8.))
                    .items_center()
                    .child(self.agent_mark(&step.agent, 15.))
                    .child(
                        div()
                            .id("step-title")
                            .flex_1()
                            .min_w_0()
                            .whitespace_nowrap()
                            .overflow_hidden()
                            .text_ellipsis()
                            .text_size(px(13.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .when(step.undone, Styled::line_through)
                            .tooltip(move |window, cx| Tooltip::new(tip.clone()).build(window, cx))
                            .child(title),
                    )
                    .child(
                        div()
                            .flex_shrink_0()
                            .text_size(px(11.5))
                            .text_color(c.muted)
                            .child(crate::agent_resume::age_label(now, step.at, current())),
                    ),
            )
            .children(step.files.iter().take(FILES_SHOWN).map(|f| self.step_file(f)))
            .when(more > 0, |d| {
                d.child(
                    div()
                        .pl(px(22.))
                        .text_size(px(12.))
                        .text_color(c.muted)
                        .child(format!("+{more} {}", t(T::StepMoreFiles))),
                )
            })
            .when(open && step.shared, |d| {
                d.child(div().text_size(px(12.)).text_color(c.warn).child(t(T::StepShared)))
            })
            .children(actions)
            .into_any_element()
    }

    fn step_file(&self, file: &StepFile) -> AnyElement {
        let c = &self.colors;
        let (folder, name) = file.path.rsplit_once('/').unwrap_or(("", &file.path));
        h_flex()
            .gap(px(7.))
            .items_center()
            .text_size(px(12.5))
            .whitespace_nowrap()
            .child(
                Icon::new(IconName::File)
                    .size(px(13.))
                    .flex_shrink_0()
                    .text_color(c.muted),
            )
            .child(
                div()
                    .flex_shrink_0()
                    .max_w(px(170.))
                    .overflow_hidden()
                    .text_ellipsis()
                    .child(name.to_string()),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .overflow_hidden()
                    .text_ellipsis()
                    .text_size(px(11.5))
                    .text_color(c.muted)
                    .child(folder.to_string()),
            )
            .children(file.lines.map(|(added, removed)| {
                h_flex()
                    .gap(px(8.))
                    .flex_shrink_0()
                    .child(div().text_color(c.ok).child(format!("+{added}")))
                    .child(div().text_color(c.error).child(format!("−{removed}")))
            }))
            .into_any_element()
    }

    /// "Deshacer este paso" (pide confirmar) o "Rehacer", y "Ver cambios".
    fn step_actions(&self, step: &Arc<Step>, working: bool, cx: &mut Context<Self>) -> AnyElement {
        let c = &self.colors;
        let confirming = self.steps.confirm.as_ref() == Some(&step.id);
        let blocked = working || self.steps.applying;
        let label = match (step.undone, confirming) {
            (true, _) => T::StepRedo,
            (false, true) => T::StepUndoYes,
            (false, false) => T::StepUndo,
        };
        let (act, view) = (Arc::clone(step), Arc::clone(step));
        let second = if confirming { T::StepCancel } else { T::StepDiff };
        let buttons = h_flex()
            .gap(px(8.))
            .child(
                self.small_button("step-apply".into(), t(label), confirming)
                    .when(blocked, |b| b.opacity(0.45).cursor_default())
                    .when(!blocked, |b| {
                        b.on_click(cx.listener(move |this, _, _, cx| this.apply_step(&act, cx)))
                    }),
            )
            .child(
                self.small_button("step-view".into(), t(second), false)
                    .on_click(cx.listener(move |this, _, window, cx| {
                        if this.steps.confirm.take().is_none() {
                            this.open_step_diff(Arc::clone(&view), window, cx);
                        }
                        cx.notify();
                    })),
            );
        v_flex()
            .gap(px(8.))
            .when(confirming, |d| {
                d.child(div().text_size(px(12.)).text_color(c.muted).child(t(T::StepUndoHint)))
            })
            .child(buttons)
            .into_any_element()
    }

    /// Cambios del paso (lo llama la vista previa, en segundo plano).
    pub(super) fn step_diff(step: &Step) -> Result<String, String> {
        let store = store_dir().ok_or("sin carpeta de pasos")?;
        agent_steps::diff(&store, step).map_err(|e| format!("{e:#}"))
    }

    /// Prueba de humo: tres pasos de verdad en el repositorio SINTÉTICO, y el panel abierto.
    pub(super) fn smoke_steps(window: &mut Window, cx: &mut Context<Self>) {
        let (Some(store), Some(repos)) = (
            std::env::var_os("KUNTUR_SMOKE_STEPS").map(PathBuf::from),
            std::env::var("KUNTUR_SMOKE_GIT").ok(),
        ) else {
            return;
        };
        let Some(repo) = repos.split(';').next().map(PathBuf::from) else {
            return;
        };
        cx.spawn_in(window, async move |this, cx| {
            let work = move || -> anyhow::Result<()> {
                let steps: [(&str, &[(&str, &str)]); 3] = [
                    ("Leer los precios del archivo", &[("src/precios.js", "const leer = require('fs');\nmodule.exports = leer;\n")]),
                    ("Agregar pruebas del pago", &[("src/pago.test.js", "test('cobra', () => {});\ntest('descuenta', () => {});\n")]),
                    (
                        "Corregir el total con descuento",
                        &[
                            ("src/pago.js", "const neto = subtotal - descuento;\nconst total = neto + impuesto(neto);\n"),
                            ("src/precios.js", "const leer = require('fs');\nconst impuesto = (n) => n * 0.18;\nmodule.exports = { leer, impuesto };\n"),
                        ],
                    ),
                ];
                std::fs::create_dir_all(repo.join("src"))?;
                for (title, files) in steps {
                    let open = agent_steps::begin(&store, &repo, "claude", title)?;
                    for (name, text) in files {
                        std::fs::write(repo.join(name), text)?;
                    }
                    open.map(agent_steps::finish).transpose()?;
                }
                Ok(())
            };
            let made = cx.background_executor().spawn(async move { work() }).await;
            let _ = this.update_in(cx, |w, window, cx| {
                if let Err(e) = made {
                    w.show_notice(format!("{e:#}"), cx);
                }
                if !w.files_open() {
                    w.toggle_files(window, cx);
                }
                w.show_steps(true, cx);
                w.steps_on_sample(cx);
            });
            if std::env::var_os("KUNTUR_SMOKE_STEP_DIFF").is_some() {
                // La lista llega cuando el shell dijo su carpeta y git respondió.
                for _ in 0..20 {
                    cx.background_executor().timer(Duration::from_millis(500)).await;
                    let opened = this.update_in(cx, |w, window, cx| {
                        let first = w.steps_here(cx).and_then(|(_, s)| s.first().cloned());
                        first.map(|step| w.open_step_diff(step, window, cx)).is_some()
                    });
                    if opened.unwrap_or(true) {
                        break;
                    }
                }
            }
        })
        .detach();
    }
}

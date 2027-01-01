//! Botones del proyecto sobre la terminal (0.10.0): ejecutar, compilar, probar, revisar y los que
//! agregue el usuario. Corren en la terminal acoplada, para no escribirle al agente de la principal; al
//! terminar, el botón dice cómo le fue. Qué botones hay lo decide `crate::project_tasks`.

use kuntur_agents::ShellFlavor;
use kuntur_config::ProjectButton;

use super::*;
use crate::i18n::{T, t};
use crate::project_tasks::{Project, TaskKind, TestCount, detect, test_count};

const BAR_HEIGHT: f32 = 40.;
const MAX_COMMAND: usize = 300;
/// Un shell que no avisa cuándo termina un comando (cmd, bash): pasado esto, el botón deja de decir
/// "en marcha".
const NO_MARKS: Duration = Duration::from_secs(15);
/// Cada cuánto se vuelve a mirar si la carpeta tiene (o dejó de tener) un proyecto.
const RECHECK: Duration = Duration::from_secs(30);

/// Cómo le fue a un comando.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Outcome {
    Running,
    Done { ok: bool, tests: Option<TestCount> },
}

/// El proyecto de una sesión y el último resultado de cada botón.
struct SessionProject {
    dir: PathBuf,
    checked: std::time::Instant,
    project: Option<Arc<Project>>,
    results: HashMap<String, Outcome>,
    /// Comando en marcha y el último que había terminado cuando se envió.
    waiting: Option<Waiting>,
}

#[derive(Clone)]
struct Waiting {
    command: String,
    before: Option<i64>,
    since: std::time::Instant,
}

#[derive(Default)]
pub(super) struct ProjectState {
    sessions: HashMap<u64, SessionProject>,
    /// Comando nuevo que se está escribiendo, y en qué sesión.
    draft: Option<(u64, String)>,
    looking: HashSet<u64>,
}

impl ProjectState {
    pub(super) fn editing(&self) -> bool {
        self.draft.is_some()
    }
}

fn kind_look(kind: TaskKind) -> (IconName, T) {
    match kind {
        TaskKind::Run => (IconName::Play, T::TaskRun),
        TaskKind::Build => (IconName::Hammer, T::TaskBuild),
        TaskKind::Test => (IconName::FlaskConical, T::TaskTest),
        TaskKind::Check => (IconName::WandSparkles, T::TaskCheck),
    }
}

impl Workspace {
    // ── Qué proyecto hay y cómo fue cada comando ────────────────────────────

    /// En cada lectura del monitor: el proyecto de las sesiones a la vista y lo que ya terminó.
    pub(super) fn projects_on_sample(&mut self, cx: &mut Context<Self>) {
        self.project.sessions.retain(|id, _| self.sessions.get(*id).is_some());
        // Las tarjetas de una comparación ofrecen "Probar" aunque la barra esté apagada.
        if !self.settings.botones_proyecto && !self.compare_cards_shown() {
            return;
        }
        for id in self.shown_sessions() {
            self.look_for_project(id, cx);
        }
        self.note_finished_tasks(cx);
    }

    fn look_for_project(&mut self, id: u64, cx: &mut Context<Self>) {
        let Some(e) = self.sessions.get(id).filter(|e| e.value.remote.is_none()) else {
            return;
        };
        let Some(dir) = e.value.view.read(cx).cwd() else { return };
        let known = self.project.sessions.get(&id);
        if known.is_some_and(|p| p.dir == dir && p.checked.elapsed() < RECHECK) || !self.project.looking.insert(id) {
            return;
        }
        let home = self.home.clone();
        cx.spawn(async move |this, cx| {
            let at = dir.clone();
            let found = cx
                .background_executor()
                .spawn(async move { detect(&at, home.as_deref()).map(Arc::new) })
                .await;
            let _ = this.update(cx, |w, cx| {
                w.project.looking.remove(&id);
                let now = std::time::Instant::now();
                match w.project.sessions.get_mut(&id) {
                    Some(p) if p.project == found => (p.dir, p.checked) = (dir, now),
                    _ => {
                        let fresh = SessionProject {
                            dir,
                            checked: now,
                            project: found,
                            results: HashMap::new(),
                            waiting: None,
                        };
                        w.project.sessions.insert(id, fresh);
                        cx.notify();
                    }
                }
            });
        })
        .detach();
    }

    /// El comando enviado a la acoplada terminó: su código y, si son pruebas, cuántas pasaron.
    fn note_finished_tasks(&mut self, cx: &mut Context<Self>) {
        for (id, p) in &mut self.project.sessions {
            let Some(Waiting { command, before, since }) = p.waiting.clone() else {
                continue;
            };
            let Some(dock) = self.sessions.get(*id).and_then(|e| e.value.dock.as_ref()) else {
                // Se cerró la acoplada: ya no se sabrá.
                p.waiting = None;
                p.results.remove(&command);
                cx.notify();
                continue;
            };
            let dock = dock.read(cx);
            let (phase, exit) = dock.shell_summary();
            if phase == kuntur_term::ShellPhase::Unknown && since.elapsed() > NO_MARKS {
                p.waiting = None;
                p.results.remove(&command);
                cx.notify();
                continue;
            }
            if phase == kuntur_term::ShellPhase::Running || dock.last_block_start() == before {
                continue;
            }
            let tests = dock.last_block_text().and_then(|b| test_count(&b.output));
            let ok = exit.is_none_or(|code| code == 0) && tests.is_none_or(|t| t.failed == 0);
            p.results.insert(command, Outcome::Done { ok, tests });
            p.waiting = None;
            cx.notify();
        }
    }

    /// Escribe el comando en la acoplada de la sesión (la abre si hace falta), en la raíz del proyecto.
    fn run_project_command(&mut self, id: u64, command: &str, window: &mut Window, cx: &mut Context<Self>) {
        let Some(root) = self.project_of(id).map(|p| p.root.clone()) else {
            return;
        };
        let running = |v: &Entity<TerminalView>| v.read(cx).shell_summary().0 == kuntur_term::ShellPhase::Running;
        if self.busy.contains(&(id, true)) || self.terminal(id, true).is_some_and(running) {
            self.show_notice(t(T::TaskBusy), cx);
            return;
        }
        self.sessions.activate(id);
        if !self.dock_open() {
            self.toggle_dock(window, cx);
        }
        self.ensure_dock(id, window, cx);
        let shell = self.sessions.get(id).and_then(|e| e.value.shell.clone());
        let Some(dock) = self.terminal(id, true).cloned() else {
            return;
        };
        let dock = dock.read(cx);
        // Recién abierta todavía no dijo su carpeta: arranca en la de la sesión.
        let at = dock.cwd().or_else(|| self.terminal(id, false)?.read(cx).cwd());
        let here = at.is_some_and(|d| d == root);
        let folder = root.to_string_lossy();
        let line = crate::agent_resume::resume_line(
            (!here).then_some(&*folder),
            command,
            ShellFlavor::from_program(shell.as_deref()),
        );
        let before = dock.last_block_start();
        dock.run_line(line);
        if let Some(p) = self.project.sessions.get_mut(&id) {
            p.results.insert(command.to_string(), Outcome::Running);
            p.waiting = Some(Waiting {
                command: command.to_string(),
                before,
                since: std::time::Instant::now(),
            });
        }
        cx.notify();
    }

    /// Comando de pruebas del proyecto de la sesión y cómo le fue la última vez.
    pub(super) fn session_tests(&self, id: u64) -> Option<(&'static str, Option<Outcome>)> {
        let p = self.project.sessions.get(&id)?;
        let task = p.project.as_ref()?.tasks.iter().find(|t| t.kind == TaskKind::Test)?;
        Some((task.command, p.results.get(task.command).copied()))
    }

    pub(super) fn run_session_tests(&mut self, id: u64, window: &mut Window, cx: &mut Context<Self>) {
        if let Some((command, _)) = self.session_tests(id) {
            self.run_project_command(id, command, window, cx);
        }
    }

    fn project_of(&self, id: u64) -> Option<&Arc<Project>> {
        self.project.sessions.get(&id)?.project.as_ref()
    }

    // ── Botones propios ─────────────────────────────────────────────────────

    fn start_project_button(&mut self, id: u64, window: &mut Window, cx: &mut Context<Self>) {
        self.project.draft = Some((id, String::new()));
        window.focus(&self.focus, cx);
        cx.notify();
    }

    fn end_project_button(&mut self, save: bool, window: &mut Window, cx: &mut Context<Self>) {
        let Some((id, command)) = self.project.draft.take() else {
            return;
        };
        let command = command.trim().to_string();
        if let Some(root) = self.project_of(id).map(|p| p.root.display().to_string())
            && save
            && !command.is_empty()
        {
            let button = ProjectButton {
                carpeta: root,
                comando: command,
            };
            if !self.settings.botones.contains(&button) {
                self.settings.botones.push(button);
                self.persist();
            }
        }
        self.focus_active(window, cx);
        cx.notify();
    }

    fn remove_project_button(&mut self, button: &ProjectButton, cx: &mut Context<Self>) {
        self.settings.botones.retain(|b| b != button);
        self.persist();
        cx.notify();
    }

    /// Teclado mientras se escribe el comando de un botón nuevo. `true` si la tecla era para él.
    pub(super) fn project_key(&mut self, ev: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let Some((_, text)) = self.project.draft.as_mut() else {
            return false;
        };
        let ks = &ev.keystroke;
        let m = ks.modifiers;
        let room = MAX_COMMAND.saturating_sub(text.chars().count());
        match ks.key.as_str() {
            "escape" => self.end_project_button(false, window, cx),
            "enter" => self.end_project_button(true, window, cx),
            "backspace" if m.control => text.clear(),
            "backspace" => {
                text.pop();
            }
            "v" if m.control && !m.alt => {
                // Una sola línea: un salto pegado correría lo de arriba sin que se vea.
                if let Some(paste) = cx.read_from_clipboard().and_then(|i| i.text()) {
                    let first = paste.trim().lines().next().unwrap_or_default();
                    text.extend(first.chars().filter(|c| !c.is_control()).take(room));
                }
            }
            _ if !m.control || m.alt => {
                if let Some(typed) = ks.key_char.as_deref() {
                    text.extend(typed.chars().filter(|c| !c.is_control()).take(room));
                }
            }
            _ => {}
        }
        cx.notify();
        true
    }

    // ── Dibujo ──────────────────────────────────────────────────────────────

    /// La barra de la sesión; nada si su carpeta no es de un proyecto o mientras se ve la bienvenida.
    pub(super) fn render_project_bar(&self, id: u64, cx: &mut Context<Self>) -> Option<AnyElement> {
        if !self.settings.botones_proyecto || self.welcome_visible(id) {
            return None;
        }
        let project = self.project_of(id)?;
        let c = &self.colors;
        let (hover, text) = (c.hover, c.text);
        let bar = h_flex()
            .id(("project-bar", id))
            .h(px(BAR_HEIGHT))
            .flex_shrink_0()
            .px(px(8.))
            .gap(px(6.))
            .items_center()
            .overflow_hidden()
            .bg(c.terminal)
            .border_b_1()
            .border_color(c.border)
            .text_size(px(12.5));
        if let Some((_, draft)) = self.project.draft.as_ref().filter(|(d, _)| *d == id) {
            let field = h_flex()
                .flex_1()
                .min_w_0()
                .overflow_hidden()
                .whitespace_nowrap()
                .font_family(self.mono_font.clone())
                .when(draft.is_empty(), |d| d.text_color(c.muted).child("cargo run --release"))
                .child(draft.clone())
                .child(div().w(px(2.)).h(px(16.)).flex_shrink_0().bg(c.accent));
            return Some(
                bar.child(div().flex_shrink_0().text_color(c.muted).child(t(T::TaskNew)))
                    .child(field)
                    .child(div().flex_shrink_0().text_color(c.muted).child(t(T::TaskNewKeys)))
                    .into_any_element(),
            );
        }
        let root = project.root.display().to_string();
        let mut buttons: Vec<AnyElement> = Vec::with_capacity(project.tasks.len());
        for task in &project.tasks {
            let (icon, label) = kind_look(task.kind);
            buttons.push(self.project_button(id, icon, t(label).into(), task.command, None, cx));
        }
        for b in self.settings.botones.iter().filter(|b| b.carpeta == root) {
            let label = b.comando.clone().into();
            buttons.push(self.project_button(id, IconName::SquareTerminal, label, &b.comando, Some(b.clone()), cx));
        }
        Some(
            bar.children(buttons)
                .child(div().flex_1())
                .child(
                    div()
                        .flex_shrink_0()
                        .text_size(px(12.))
                        .text_color(c.muted)
                        .child(format!("{} {}", t(T::TaskFrom), project.source)),
                )
                .child(
                    div()
                        .id(("project-add", id))
                        .size(px(24.))
                        .flex_shrink_0()
                        .rounded(px(6.))
                        .flex()
                        .items_center()
                        .justify_center()
                        .text_color(c.muted)
                        .cursor_pointer()
                        .hover(move |s| s.bg(hover).text_color(text))
                        .tooltip(|window, cx| Tooltip::new(t(T::TaskAdd)).build(window, cx))
                        .on_click(cx.listener(move |this, _, window, cx| this.start_project_button(id, window, cx)))
                        .child(Icon::new(IconName::Plus).size(px(14.))),
                )
                .into_any_element(),
        )
    }

    /// Un botón con su último resultado; los propios se quitan con la × que sale al pasar el mouse.
    fn project_button(
        &self,
        id: u64,
        icon: IconName,
        label: SharedString,
        command: &str,
        own: Option<ProjectButton>,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let c = &self.colors;
        let hover = c.hover;
        let outcome = self.project.sessions.get(&id).and_then(|p| p.results.get(command));
        let result = outcome.map(|o| match *o {
            Outcome::Running => (t(T::TaskRunning).to_string(), c.muted),
            Outcome::Done {
                tests: Some(TestCount { passed, failed: 0 }),
                ok: true,
            } => (format!("{passed} {}", t(T::TaskPassed)), c.ok),
            Outcome::Done { tests: Some(n), .. } if n.failed > 0 => {
                (format!("{} {}", n.failed, t(T::TaskFailedN)), c.error)
            }
            Outcome::Done { ok: true, .. } => (t(T::TaskOk).to_string(), c.ok),
            Outcome::Done { ok: false, .. } => (t(T::TaskFailed).to_string(), c.error),
        });
        let group = SharedString::from(format!("project-{id}-{command}"));
        let (run, tip) = (command.to_string(), SharedString::from(command.to_string()));
        h_flex()
            .id(ElementId::Name(group.clone()))
            .group(group.clone())
            .h(px(28.))
            .flex_shrink_0()
            .max_w(px(240.))
            .px(px(10.))
            .gap(px(7.))
            .items_center()
            .rounded(px(8.))
            .border_1()
            .border_color(c.border)
            .bg(c.surface_2)
            .whitespace_nowrap()
            .cursor_pointer()
            .hover(move |s| s.bg(hover))
            .tooltip(move |window, cx| Tooltip::new(tip.clone()).build(window, cx))
            .on_click(cx.listener(move |this, _, window, cx| this.run_project_command(id, &run, window, cx)))
            .child(Icon::new(icon).size(px(13.)).flex_shrink_0().text_color(c.muted))
            .child(div().min_w_0().overflow_hidden().text_ellipsis().child(label))
            .children(
                result.map(|(text, color)| div().flex_shrink_0().text_size(px(12.)).text_color(color).child(text)),
            )
            .children(own.map(|button| {
                div()
                    .id("project-remove")
                    .flex_shrink_0()
                    .invisible()
                    .group_hover(group, gpui_kit::Styled::visible)
                    .tooltip(|window, cx| Tooltip::new(t(T::TaskRemove)).build(window, cx))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        cx.stop_propagation();
                        this.remove_project_button(&button, cx);
                    }))
                    .child(Icon::new(IconName::Close).size(px(11.)).text_color(c.muted))
            }))
            .into_any_element()
    }
}

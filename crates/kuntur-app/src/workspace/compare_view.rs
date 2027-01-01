//! Comparar agentes (0.10.0): la misma tarea hecha por dos o tres a la vez, cada uno en su copia del
//! proyecto (un worktree). Se pide desde el menú del "+", vive en una sola pestaña y termina al
//! elegir: la copia elegida sigue abierta como una sesión más y las otras se borran.
//!
//! La carpeta principal del usuario no se toca nunca: llevar los cambios a su rama es lo de siempre
//! (menú de la pestaña: fusionar o abrir un PR).

use std::time::Instant;

use kuntur_agents::worktree::{self, WorktreePlan};
use kuntur_agents::{AgentDef, ExactState};

use super::project_view::Outcome;
use super::side_panel::one_line;
use super::worktree_setup::{self, WorktreePrep};
use super::*;
use crate::agent_steps::{Baseline, Step};
use crate::i18n::{T, t};
use crate::project_tasks::TestCount;
use crate::split::Side;
use crate::worktree_flow::{self as flow, WtInfo};

const MIN_AGENTS: usize = 2;
const MAX_AGENTS: usize = 3;
const MAX_TASK: usize = 4_000;
/// Cada cuánto se vuelven a contar los cambios de las copias, con las tarjetas a la vista.
const MEASURE_EVERY: Duration = Duration::from_secs(15);
/// Lo mismo con la ventana sin foco: son varias llamadas a git por copia.
const MEASURE_UNFOCUSED: Duration = Duration::from_secs(60);

#[derive(Default)]
pub(super) struct CompareState {
    form: Option<Form>,
    runs: Vec<Run>,
}

/// El cuadro para empezar.
struct Form {
    task: String,
    dir: PathBuf,
    chosen: Vec<String>,
    starting: bool,
    error: Option<String>,
}

/// Una comparación en marcha.
struct Run {
    task: String,
    project: String,
    members: Vec<Member>,
    /// Se ven las terminales en vez de las tarjetas.
    terminals: bool,
    /// Sesión elegida, a falta de confirmar.
    confirm: Option<u64>,
    measured: Option<Instant>,
}

struct Member {
    session: u64,
    agent: String,
    wt: WtInfo,
    baseline: Option<Baseline>,
    changes: Option<Arc<Step>>,
    started: Instant,
    /// Se lo vio trabajar: antes de eso, "terminó" solo significa que acaba de abrirse.
    worked: bool,
    took: Option<Duration>,
}

/// Una copia recién creada, todavía sin sesión.
struct Copy {
    def: AgentDef,
    plan: WorktreePlan,
    prep: WorktreePrep,
    wt: WtInfo,
    baseline: Baseline,
}

/// Lo que decide cuál destacar: si pasó las pruebas y cuántas líneas cambió.
#[derive(Clone, Copy, Debug)]
struct Score {
    tests_ok: Option<bool>,
    lines: u32,
}

/// El que pasa las pruebas con menos cambios. Nada mientras falte probar alguno: no se recomienda a
/// medias.
fn best(scores: &[Score]) -> Option<usize> {
    if scores.iter().any(|s| s.tests_ok.is_none()) {
        return None;
    }
    let passed = scores.iter().enumerate().filter(|(_, s)| s.tests_ok == Some(true));
    passed.min_by_key(|(_, s)| s.lines).map(|(i, _)| i)
}

/// "3 s", "45 s", "12 min"…
fn elapsed(secs: u64) -> String {
    if secs < 60 {
        format!("{secs} s")
    } else {
        crate::agents_panel::format_elapsed(secs)
    }
}

fn changed_lines(step: &Step) -> (u32, u32) {
    step.files
        .iter()
        .filter_map(|f| f.lines)
        .fold((0, 0), |(a, r), (x, y)| (a.saturating_add(x), r.saturating_add(y)))
}

fn make_copy(store: &Path, dir: &Path, def: AgentDef, task: &str) -> Result<Copy, String> {
    let plan = worktree::create_for(dir, &def.id)?;
    let made = (|| {
        let wt = flow::probe(&plan.path).and_then(|r| r.worktree);
        let wt = wt.ok_or("no se pudo leer la copia")?;
        // Antes de preparar nada: lo que copie o genere la preparación no es del agente.
        let baseline = Baseline::new(store, &plan.path, &def.id, task).map_err(|e| format!("{e:#}"))?;
        Ok((wt, baseline))
    })();
    match made {
        Ok((wt, baseline)) => Ok(Copy {
            prep: worktree_setup::prepare(&plan),
            def,
            plan,
            wt,
            baseline,
        }),
        Err(e) => {
            discard(&plan);
            Err(e)
        }
    }
}

/// Quita una copia recién creada, sin nada dentro todavía.
fn discard(plan: &WorktreePlan) {
    let wt = WtInfo {
        path: plan.path.clone(),
        main: plan.repo.clone(),
        branch: plan.branch.clone(),
        base: None,
    };
    // Si falla queda una carpeta vacía de trabajo; el error que importa es el que se está informando.
    let _ = flow::archive(&wt, true);
}

/// Una copia por agente, o ninguna: si una falla se quitan las ya creadas.
fn make_copies(store: &Path, dir: &Path, agents: Vec<AgentDef>, task: &str) -> Result<Vec<Copy>, String> {
    let mut made: Vec<Copy> = Vec::with_capacity(agents.len());
    for def in agents {
        match make_copy(store, dir, def, task) {
            Ok(copy) => made.push(copy),
            Err(e) => {
                for copy in &made {
                    discard(&copy.plan);
                }
                return Err(e);
            }
        }
    }
    Ok(made)
}

impl Workspace {
    // ── Empezar ─────────────────────────────────────────────────────────────

    pub(super) fn compare_form_open(&self) -> bool {
        self.compare.form.is_some()
    }

    /// Menú del "+" y paleta.
    pub(super) fn open_compare(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(dir) = self.active_cwd(cx) else {
            self.show_notice(t(T::CompareNoFolder), cx);
            return;
        };
        let dir = worktree::find_repo_root(&dir);
        let Some(dir) = dir else {
            self.show_notice(t(T::CompareNoRepo), cx);
            return;
        };
        let chosen: Vec<String> = self.prompt_agents().take(MIN_AGENTS).map(|a| a.id.clone()).collect();
        if chosen.len() < MIN_AGENTS {
            self.show_notice(t(T::CompareFewAgents), cx);
            return;
        }
        self.compare.form = Some(Form {
            task: String::new(),
            dir,
            chosen,
            starting: false,
            error: None,
        });
        window.focus(&self.focus, cx);
        cx.notify();
    }

    fn close_compare(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.compare.form = None;
        self.focus_active(window, cx);
        cx.notify();
    }

    fn choose_agent(&mut self, id: &str, cx: &mut Context<Self>) {
        let Some(form) = self.compare.form.as_mut() else { return };
        if let Some(at) = form.chosen.iter().position(|c| c == id) {
            form.chosen.remove(at);
        } else if form.chosen.len() < MAX_AGENTS {
            form.chosen.push(id.to_string());
        }
        cx.notify();
    }

    /// Crea las copias en segundo plano y abre en cada una su agente con la tarea.
    fn start_compare(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(form) = self.compare.form.as_mut() else { return };
        let task = form.task.trim().to_string();
        if form.starting || task.is_empty() || form.chosen.len() < MIN_AGENTS {
            return;
        }
        let Some(store) = steps_view::store_dir() else { return };
        form.starting = true;
        form.error = None;
        let dir = form.dir.clone();
        let agents: Vec<AgentDef> = form
            .chosen
            .iter()
            .filter_map(|id| self.catalog.get(id).cloned())
            .collect();
        cx.notify();
        cx.spawn_in(window, async move |this, cx| {
            let (folder, text) = (dir.clone(), task.clone());
            let result = cx
                .background_executor()
                .spawn(async move { make_copies(&store, &folder, agents, &text) })
                .await;
            let _ = this.update_in(cx, |w, window, cx| match result {
                Ok(copies) => w.open_copies(task, &dir, copies, window, cx),
                Err(e) => {
                    if let Some(form) = w.compare.form.as_mut() {
                        form.starting = false;
                        form.error = Some(e);
                    }
                    cx.notify();
                }
            });
        })
        .detach();
    }

    fn open_copies(
        &mut self,
        task: String,
        dir: &Path,
        copies: Vec<Copy>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.compare.form = None;
        let mut members: Vec<Member> = Vec::with_capacity(copies.len());
        for copy in copies {
            let mut def = copy.def;
            def.args
                .extend(kuntur_agents::prompt_args(&def.id, &task).unwrap_or_default());
            if let Ok(fake) = std::env::var("KUNTUR_SMOKE_COMPARE_AGENT") {
                // Prueba de humo: nunca un agente de verdad.
                def.command = fake;
            }
            let Some(session) = self.open_worktree_session(&copy.plan, &def, window, cx) else {
                continue;
            };
            self.finish_worktree_setup(&copy.plan, &copy.prep, window, cx);
            if let Some(last) = members.last() {
                self.place_session(session, last.session, Side::Right, window, cx);
            }
            members.push(Member {
                session,
                agent: def.id,
                wt: copy.wt,
                baseline: Some(copy.baseline),
                changes: None,
                started: Instant::now(),
                worked: false,
                took: None,
            });
        }
        let first = members.first().map(|m| m.session);
        self.compare.runs.push(Run {
            task,
            project: dir.file_name().map_or_default(|n| n.to_string_lossy().into_owned()),
            members,
            terminals: false,
            confirm: None,
            measured: None,
        });
        if let Some(first) = first {
            self.activate(first, window, cx);
        }
        cx.notify();
    }

    /// Teclado con el cuadro abierto. `true` si la tecla era para él.
    pub(super) fn compare_key(&mut self, ev: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let Some(form) = self.compare.form.as_mut() else {
            return false;
        };
        let ks = &ev.keystroke;
        let m = ks.modifiers;
        let room = MAX_TASK.saturating_sub(form.task.chars().count());
        match ks.key.as_str() {
            // Mientras se crean las copias no se puede echar atrás a medias.
            _ if form.starting => {}
            "escape" => self.close_compare(window, cx),
            "enter" if m.shift => form.task.push('\n'),
            "enter" => self.start_compare(window, cx),
            "backspace" if m.control => form.task.clear(),
            "backspace" => {
                form.task.pop();
            }
            "v" if m.control && !m.alt => {
                if let Some(paste) = cx.read_from_clipboard().and_then(|i| i.text()) {
                    let clean = paste.chars().filter(|c| !c.is_control() || *c == '\n');
                    form.task.extend(clean.take(room));
                }
            }
            _ if !m.control || m.alt => {
                if let Some(typed) = ks.key_char.as_deref() {
                    form.task.extend(typed.chars().filter(|c| !c.is_control()).take(room));
                }
            }
            _ => {}
        }
        cx.notify();
        true
    }

    // ── Mientras trabajan ───────────────────────────────────────────────────

    fn run_of(&self, session: u64) -> Option<&Run> {
        let has = |r: &&Run| r.members.iter().any(|m| m.session == session);
        self.compare.runs.iter().find(has)
    }

    fn run_of_mut(&mut self, session: u64) -> Option<&mut Run> {
        let has = |r: &&mut Run| r.members.iter().any(|m| m.session == session);
        self.compare.runs.iter_mut().find(has)
    }

    /// Comparación de la pestaña activa, si se ven sus tarjetas.
    fn cards(&self) -> Option<&Run> {
        self.run_of(self.sessions.active_id()?).filter(|r| !r.terminals)
    }

    /// Con las tarjetas a la vista no hay terminal que reciba el teclado.
    pub(super) fn compare_cards_shown(&self) -> bool {
        self.cards().is_some()
    }

    /// En cada lectura del monitor: quién terminó, y los cambios de las copias a la vista.
    pub(super) fn compare_on_sample(&mut self, cx: &mut Context<Self>) {
        if self.compare.runs.is_empty() {
            return;
        }
        let mut runs = std::mem::take(&mut self.compare.runs);
        for run in &mut runs {
            run.members.retain(|m| self.sessions.get(m.session).is_some());
            for m in &mut run.members {
                self.follow(m, cx);
            }
        }
        // Con una sola sesión ya no hay qué comparar: queda como una pestaña más.
        runs.retain(|r| r.members.len() >= MIN_AGENTS);
        self.compare.runs = runs;
        self.measure_copies(cx);
        cx.notify();
    }

    /// Anota cuánto tardó un agente. Sin ganchos, hasta lo último que escribió.
    fn follow(&self, m: &mut Member, cx: &App) {
        match self.exact_agent(m.session, false).map(|e| e.state) {
            Some(ExactState::Done) if m.worked => {
                m.took.get_or_insert_with(|| m.started.elapsed());
            }
            Some(ExactState::Done) => {}
            Some(_) => {
                m.worked = true;
                m.took = None;
            }
            None => {
                let quiet = self.terminal(m.session, false).map(|v| v.read(cx).last_output_age());
                m.took = quiet.map(|q| m.started.elapsed().saturating_sub(q));
            }
        }
    }

    fn measure_copies(&mut self, cx: &mut Context<Self>) {
        let every = if self.window_active {
            MEASURE_EVERY
        } else {
            MEASURE_UNFOCUSED
        };
        let Some(active) = self.sessions.active_id() else {
            return;
        };
        let Some(store) = steps_view::store_dir() else { return };
        let Some(run) = self.run_of(active) else { return };
        // Lo que dejan las pruebas al correr (cachés, archivos de bloqueo) no lo hizo el agente: una vez
        // probada, la copia solo se vuelve a contar si el agente sigue trabajando.
        let settled: HashSet<u64> = run
            .members
            .iter()
            .filter(|m| m.changes.is_some() && self.session_tests(m.session).is_some_and(|(_, o)| o.is_some()))
            .map(|m| m.session)
            .filter(|&id| {
                self.exact_agent(id, false)
                    .is_none_or(|e| e.state != ExactState::Working)
            })
            .collect();
        let Some(run) = self.run_of_mut(active).filter(|r| !r.terminals) else {
            return;
        };
        if run.measured.is_some_and(|at| at.elapsed() < every) {
            return;
        }
        run.measured = Some(Instant::now());
        let jobs: Vec<(u64, Baseline)> = run
            .members
            .iter()
            .filter(|m| !settled.contains(&m.session))
            .filter_map(|m| Some((m.session, m.baseline.clone()?)))
            .collect();
        cx.spawn(async move |this, cx| {
            let found = cx
                .background_executor()
                .spawn(async move {
                    let measure = |(id, b): (u64, Baseline)| Some((id, b.measure(&store).ok()?));
                    jobs.into_iter().filter_map(measure).collect::<Vec<_>>()
                })
                .await;
            let _ = this.update(cx, |w, cx| {
                let Some(run) = w.run_of_mut(active) else { return };
                // Desde que terminó: en un repositorio lento las lecturas no se encadenan.
                run.measured = Some(Instant::now());
                for (id, step) in found {
                    if let Some(m) = run.members.iter_mut().find(|m| m.session == id) {
                        m.changes = Some(Arc::new(step));
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// Corre las pruebas de una copia. Antes cuenta lo que hizo el agente: una vez probada ya no se
    /// vuelve a contar.
    fn test_copy(&mut self, session: u64, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(run) = self.run_of_mut(session) {
            run.measured = None;
        }
        self.measure_copies(cx);
        self.run_session_tests(session, window, cx);
    }

    fn show_terminals(&mut self, session: u64, show: bool, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(run) = self.run_of_mut(session) {
            run.terminals = show;
            run.confirm = None;
        }
        self.activate(session, window, cx);
        cx.notify();
    }

    /// Fin de la comparación sin elegir: las sesiones quedan como una división común.
    fn end_compare(&mut self, session: u64, window: &mut Window, cx: &mut Context<Self>) {
        self.compare
            .runs
            .retain(|r| r.members.iter().all(|m| m.session != session));
        self.show_notice(t(T::CompareEnded), cx);
        self.focus_active(window, cx);
        cx.notify();
    }

    /// "Quedarme con este": pide confirmar y después borra las otras copias.
    fn keep(&mut self, session: u64, window: &mut Window, cx: &mut Context<Self>) {
        let Some(run) = self.run_of_mut(session) else { return };
        if run.confirm != Some(session) {
            run.confirm = Some(session);
            cx.notify();
            return;
        }
        let Some(at) = self
            .compare
            .runs
            .iter()
            .position(|r| r.members.iter().any(|m| m.session == session))
        else {
            return;
        };
        let run = self.compare.runs.remove(at);
        let (kept, others): (Vec<Member>, Vec<Member>) = run.members.into_iter().partition(|m| m.session == session);
        for m in others {
            self.close_session(m.session, window, cx);
            self.archive_worktree(m.wt, true, window, cx);
        }
        self.activate(session, window, cx);
        if let Some(m) = kept.first() {
            self.show_notice(format!("{} {}", t(T::CompareKept), m.wt.branch), cx);
        }
        cx.notify();
    }

    // ── Lista de agentes y pestaña ──────────────────────────────────────────

    /// Los agentes que llevan fila propia: los de una comparación van en la suya, salvo que pidan algo.
    pub(super) fn rows_outside_compare(&self, rows: &[AgentRow]) -> Vec<AgentRow> {
        let own = |r: &&AgentRow| self.run_of(r.session_id).is_none() || r.needs_user();
        rows.iter().filter(own).cloned().collect()
    }

    /// Una fila por comparación en la lista "Agentes".
    pub(super) fn compare_rows(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let c = &self.colors;
        let active = self.sessions.active_id();
        let (hover, on) = (c.hover, c.hover);
        let mut out = Vec::new();
        for run in &self.compare.runs {
            let Some(first) = run.members.first().map(|m| m.session) else {
                continue;
            };
            let here = run.members.iter().any(|m| Some(m.session) == active);
            let row = h_flex()
                .id(("compare-row", first))
                .py(px(6.))
                .px(px(10.))
                .gap(px(9.))
                .items_start()
                .rounded(px(8.))
                .cursor_pointer()
                .map(|d| if here { d.bg(on) } else { d.hover(move |s| s.bg(hover)) })
                .on_click(cx.listener(move |this, _, window, cx| this.show_terminals(first, false, window, cx)))
                .child(
                    Icon::new(IconName::Columns3)
                        .size(px(16.))
                        .flex_shrink_0()
                        .text_color(c.accent),
                )
                .child(
                    v_flex()
                        .min_w_0()
                        .child(
                            one_line(run.task.clone())
                                .text_size(px(12.5))
                                .font_weight(FontWeight::MEDIUM),
                        )
                        .child(div().text_size(px(11.5)).text_color(c.muted).child(format!(
                            "{} · {} {}",
                            t(T::CompareTab),
                            run.members.len(),
                            t(T::CompareAgents)
                        ))),
                );
            out.push(row.into_any_element());
        }
        out
    }

    /// Una sola pestaña para la comparación ("Comparar: …"); nada si `panes` no es una.
    pub(super) fn render_compare_tab(&self, panes: &[u64], cx: &mut Context<Self>) -> Option<AnyElement> {
        let first = *panes.first()?;
        let run = self.run_of(first)?;
        let c = &self.colors;
        let on = self.sessions.active_id().is_some_and(|id| panes.contains(&id));
        let tip = SharedString::from(run.task.clone());
        let hover = c.hover;
        Some(
            h_flex()
                .id(("compare-tab", first))
                .flex_shrink_0()
                .h(px(self.tab_height()))
                .px(px(11.))
                .gap(px(8.))
                .items_center()
                .rounded(px(super::title_bar::TAB_RADIUS))
                .border_1()
                .occlude()
                .cursor_pointer()
                .text_size(px(UI_TEXT))
                .map(|d| {
                    if on {
                        super::title_bar::tab_look(d, self.settings.tab_style, c.accent, c)
                    } else {
                        d.border_color(gpui_kit::transparent_black())
                            .text_color(c.muted)
                            .hover(move |s| s.bg(hover))
                    }
                })
                .tooltip(move |window, cx| Tooltip::new(tip.clone()).build(window, cx))
                .on_click(cx.listener(move |this, _, window, cx| this.show_terminals(first, false, window, cx)))
                .child(Icon::new(IconName::Columns3).size(px(15.)).text_color(c.accent))
                .child(
                    one_line(format!("{}: {}", t(T::CompareTab), run.task))
                        .max_w(px(150.))
                        .when(on, |d| d.font_weight(FontWeight::MEDIUM)),
                )
                .when(on, |d| {
                    d.child(
                        div()
                            .id("compare-end")
                            .text_color(c.muted)
                            .tooltip(|window, cx| Tooltip::new(t(T::CompareEnd)).build(window, cx))
                            .on_click(cx.listener(move |this, _, window, cx| {
                                cx.stop_propagation();
                                this.end_compare(first, window, cx);
                            }))
                            .child(Icon::new(IconName::Close).size(px(12.))),
                    )
                })
                .into_any_element(),
        )
    }

    // ── Tarjetas ────────────────────────────────────────────────────────────

    /// Las tarjetas de la comparación activa (ocupan el lugar de las terminales).
    pub(super) fn render_compare_cards(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let run = self.cards()?;
        let c = &self.colors;
        let first = run.members.first()?.session;
        let scores: Vec<Score> = run.members.iter().map(|m| self.score(m)).collect();
        let best = best(&scores);
        let cards: Vec<AnyElement> = run
            .members
            .iter()
            .enumerate()
            .map(|(i, m)| self.member_card(run, m, best == Some(i), cx))
            .collect();
        Some(
            v_flex()
                .id("compare")
                .size_full()
                .overflow_y_scroll()
                .rounded(px(crate::motion::CARD_RADIUS))
                .border_1()
                .border_color(c.border)
                .bg(c.terminal)
                .p(px(28.))
                .gap(px(16.))
                .child(
                    h_flex()
                        .justify_between()
                        .items_start()
                        .child(
                            v_flex()
                                .gap(px(4.))
                                .child(
                                    div()
                                        .text_size(px(19.))
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .child(t(T::CompareTitle)),
                                )
                                .child(div().text_color(c.muted).text_size(px(13.)).child(t(T::CompareLead))),
                        )
                        .child(
                            self.small_button("compare-terminals".into(), t(T::CompareTerminals), false)
                                .on_click(cx.listener(move |this, _, window, cx| {
                                    this.show_terminals(first, true, window, cx);
                                })),
                        ),
                )
                .child(
                    h_flex()
                        .px(px(14.))
                        .py(px(12.))
                        .gap(px(12.))
                        .rounded(px(10.))
                        .border_1()
                        .border_color(c.border)
                        .bg(c.surface_2)
                        .text_size(px(13.))
                        .child(div().flex_1().min_w_0().line_clamp(4).child(run.task.clone()))
                        .child(div().flex_shrink_0().text_color(c.muted).child(run.project.clone())),
                )
                .child(h_flex().items_stretch().gap(px(14.)).children(cards))
                .into_any_element(),
        )
    }

    fn score(&self, m: &Member) -> Score {
        let tests = self.session_tests(m.session).and_then(|(_, outcome)| outcome);
        let (added, removed) = m.changes.as_deref().map_or_default(changed_lines);
        Score {
            tests_ok: match tests {
                Some(Outcome::Done { ok, .. }) => Some(ok),
                Some(Outcome::Running) | None => None,
            },
            lines: added.saturating_add(removed),
        }
    }

    /// En qué está el agente, con sus palabras de siempre.
    fn member_state(&self, m: &Member) -> (T, Hsla) {
        let c = &self.colors;
        match self.exact_agent(m.session, false).map(|e| e.state) {
            Some(ExactState::Permission | ExactState::Reply) => (T::MemoryNeeds, c.warn),
            Some(ExactState::Done) if m.worked => (T::CompareDone, c.muted),
            Some(ExactState::Done) => (T::CompareStarting, c.muted),
            Some(_) => (T::MemoryWorking, c.ok),
            None => (T::CompareCopy, c.muted),
        }
    }

    fn member_card(&self, run: &Run, m: &Member, best: bool, cx: &mut Context<Self>) -> AnyElement {
        let c = &self.colors;
        let session = m.session;
        let name = self
            .catalog
            .get(&m.agent)
            .map_or_else(|| m.agent.clone(), |a| a.name.clone());
        let (state, color) = self.member_state(m);
        let none = || ("—".to_string(), c.muted);
        let tests = match self.session_tests(session) {
            Some((_, Some(Outcome::Running))) => Some((t(T::TaskRunning).to_string(), c.muted)),
            Some((
                _,
                Some(Outcome::Done {
                    tests: Some(TestCount { passed, failed }),
                    ok,
                }),
            )) => Some((
                format!("{passed} {} {} {}", t(T::CompareOf), passed + failed, t(T::TaskPassed)),
                if ok { c.ok } else { c.error },
            )),
            Some((_, Some(Outcome::Done { ok: true, .. }))) => Some((t(T::TaskOk).to_string(), c.ok)),
            Some((_, Some(Outcome::Done { ok: false, .. }))) => Some((t(T::TaskFailed).to_string(), c.error)),
            Some((_, None)) => None,
            None => Some(none()),
        };
        let run_tests = tests.is_none().then(|| {
            self.small_button(format!("compare-test-{session}").into(), t(T::TaskTest), false)
                .on_click(cx.listener(move |this, _, window, cx| this.test_copy(session, window, cx)))
        });
        let (files, lines) = m.changes.as_ref().map_or_else(
            || (none(), none()),
            |s| {
                let (added, removed) = changed_lines(s);
                (
                    (s.files.len().to_string(), c.text),
                    (format!("+{added} −{removed}"), c.text),
                )
            },
        );
        let time = m.took.unwrap_or_else(|| m.started.elapsed()).as_secs();
        let cost = self
            .exact_agent(session, false)
            .and_then(|e| e.cost_cents)
            .map_or_else(none, |cents| {
                (format!("US$ {},{:02}", cents / 100, cents % 100), c.text)
            });
        let row = |label: T, value: AnyElement| {
            h_flex()
                .h(px(34.))
                .justify_between()
                .items_center()
                .border_t_1()
                .border_color(c.border)
                .child(div().text_color(c.muted).child(t(label)))
                .child(value)
        };
        let text = |(value, color): (String, Hsla)| {
            div()
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(color)
                .child(value)
                .into_any_element()
        };
        let confirming = run.confirm == Some(session);
        let changes = m.changes.clone().filter(|s| !s.files.is_empty());
        v_flex()
            .flex_1()
            .min_w_0()
            .p(px(16.))
            .rounded(px(12.))
            .border_1()
            .border_color(if best { c.ok } else { c.border })
            .bg(c.surface_2)
            .text_size(px(13.))
            .child(
                h_flex()
                    .pb(px(14.))
                    .gap(px(10.))
                    .items_center()
                    .child(self.agent_mark(&m.agent, 22.))
                    .child(
                        v_flex()
                            .min_w_0()
                            .child(one_line(name).text_size(px(14.)).font_weight(FontWeight::SEMIBOLD))
                            .child(div().text_size(px(12.)).text_color(color).child(t(state))),
                    ),
            )
            .child(row(
                T::CompareTests,
                match (run_tests, tests) {
                    (Some(button), _) => button.into_any_element(),
                    (None, tests) => text(tests.unwrap_or_else(none)),
                },
            ))
            .child(row(T::CompareFiles, text(files)))
            .child(row(T::CompareLines, text(lines)))
            .child(row(T::CompareTime, text((elapsed(time), c.text))))
            .child(row(T::CompareCost, text(cost)))
            .when(confirming, |d| {
                d.child(
                    div()
                        .pt(px(10.))
                        .text_size(px(12.))
                        .text_color(c.warn)
                        .child(t(T::CompareKeepHint)),
                )
            })
            .child(
                h_flex()
                    .pt(px(12.))
                    .gap(px(8.))
                    .flex_wrap()
                    .child(
                        self.small_button(
                            format!("compare-keep-{session}").into(),
                            t(if confirming { T::CompareKeepYes } else { T::CompareKeep }),
                            best || confirming,
                        )
                        .on_click(cx.listener(move |this, _, window, cx| this.keep(session, window, cx))),
                    )
                    .when(confirming, |d| {
                        d.child(
                            self.small_button("compare-keep-cancel".into(), t(T::StepCancel), false)
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    if let Some(run) = this.run_of_mut(session) {
                                        run.confirm = None;
                                    }
                                    cx.notify();
                                })),
                        )
                    })
                    .when_some(changes.filter(|_| !confirming), |d, step| {
                        d.child(
                            self.small_button(format!("compare-diff-{session}").into(), t(T::StepDiff), false)
                                .on_click(cx.listener(move |this, _, window, cx| {
                                    this.open_step_diff(Arc::clone(&step), window, cx);
                                })),
                        )
                    }),
            )
            .into_any_element()
    }

    // ── El cuadro ───────────────────────────────────────────────────────────

    pub(super) fn render_compare_form(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let form = self.compare.form.as_ref()?;
        let c = &self.colors;
        let label = |key: T| div().pt(px(6.)).text_size(px(12.)).text_color(c.muted).child(t(key));
        let field = || {
            div()
                .px(px(12.))
                .py(px(9.))
                .rounded(px(9.))
                .border_1()
                .border_color(c.border)
                .bg(c.surface_2)
        };
        let agents: Vec<AnyElement> = self
            .prompt_agents()
            .map(|a| {
                let id = a.id.clone();
                let on = form.chosen.contains(&a.id);
                let full = !on && form.chosen.len() >= MAX_AGENTS;
                let hover = c.hover;
                h_flex()
                    .id(SharedString::from(format!("compare-agent-{id}")))
                    .h(px(38.))
                    .px(px(4.))
                    .gap(px(10.))
                    .items_center()
                    .border_t_1()
                    .border_color(c.border)
                    .when(full, |d| d.opacity(0.45))
                    .when(!full, |d| {
                        d.cursor_pointer()
                            .hover(move |s| s.bg(hover))
                            .on_click(cx.listener(move |this, _, _, cx| this.choose_agent(&id, cx)))
                    })
                    .child(self.agent_mark(&a.id, 16.))
                    .child(div().flex_1().child(a.name.clone()))
                    .child(
                        div()
                            .size(px(16.))
                            .rounded_full()
                            .border_1()
                            .flex()
                            .items_center()
                            .justify_center()
                            .border_color(if on { c.accent } else { c.muted })
                            .when(on, |d| {
                                d.bg(c.accent)
                                    .child(Icon::new(IconName::Check).size(px(11.)).text_color(c.on_accent))
                            }),
                    )
                    .into_any_element()
            })
            .collect();
        let ready = !form.starting && !form.task.trim().is_empty() && form.chosen.len() >= MIN_AGENTS;
        let start = if form.starting {
            T::CompareCreating
        } else {
            T::CompareStart
        };
        let card = v_flex()
            .id("compare-form")
            .w(px(480.))
            .max_h(relative(0.85))
            .overflow_y_scroll()
            .p(px(20.))
            .gap(px(8.))
            .bg(c.popover)
            .border_1()
            .border_color(c.border)
            .rounded(px(14.))
            .shadow(crate::motion::popover_shadow(c.light))
            .text_size(px(13.))
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .child(
                div()
                    .text_size(px(16.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(t(T::CompareTitle)),
            )
            .child(label(T::CompareTask))
            .child(
                field()
                    .min_h(px(72.))
                    .border_color(c.accent)
                    .when(form.task.is_empty(), |d| {
                        d.text_color(c.muted).child(t(T::CompareTaskHint))
                    })
                    .when(!form.task.is_empty(), |d| d.child(format!("{}▏", form.task))),
            )
            .child(label(T::CompareProject))
            .child(field().child(kuntur_files::display_path(&form.dir, self.home.as_deref())))
            .child(
                div()
                    .text_size(px(12.))
                    .text_color(c.muted)
                    .child(t(T::CompareCopyHint)),
            )
            .child(label(T::CompareAgentsLabel))
            .children(agents)
            .children(
                form.error
                    .clone()
                    .map(|e| div().text_size(px(12.)).text_color(c.error).child(e)),
            )
            .child(
                h_flex()
                    .pt(px(10.))
                    .gap(px(8.))
                    .items_center()
                    .child(
                        self.small_button("compare-start".into(), t(start), true)
                            .when(!ready, |b| b.opacity(0.45).cursor_default())
                            .when(ready, |b| {
                                b.on_click(cx.listener(|this, _, window, cx| this.start_compare(window, cx)))
                            }),
                    )
                    .when(!form.starting, |d| {
                        d.child(
                            self.small_button("compare-cancel".into(), t(T::StepCancel), false)
                                .on_click(cx.listener(|this, _, window, cx| this.close_compare(window, cx))),
                        )
                    })
                    .child(div().flex_1())
                    .child(div().text_size(px(12.)).text_color(c.warn).child(format!(
                        "{} {} {}",
                        t(T::CompareUses),
                        form.chosen.len(),
                        t(T::CompareLimits)
                    ))),
            );
        let backdrop = div()
            .id("compare-backdrop")
            .absolute()
            .inset_0()
            .occlude()
            .flex()
            .items_center()
            .justify_center()
            .bg(gpui_kit::black().opacity(0.35))
            .child(crate::motion::appear(card, "compare-appear"));
        Some(deferred(backdrop).with_priority(2).into_any_element())
    }

    // ── Pruebas de humo ─────────────────────────────────────────────────────

    /// `form`: el cuadro con una tarea escrita. `run`: la comparación entera en el repositorio
    /// SINTÉTICO, con un programa inventado en lugar de los agentes.
    pub(super) fn smoke_compare(window: &mut Window, cx: &mut Context<Self>) {
        let Ok(mode) = std::env::var("KUNTUR_SMOKE_COMPARE") else {
            return;
        };
        let run = mode == "run" && std::env::var_os("KUNTUR_SMOKE_COMPARE_AGENT").is_some();
        cx.spawn_in(window, async move |this, cx| {
            cx.background_executor().timer(Duration::from_secs(3)).await;
            let _ = this.update_in(cx, |w, window, cx| {
                w.installed = ["claude", "codex", "opencode"].map(String::from).to_vec();
                w.open_compare(window, cx);
                if let Some(form) = w.compare.form.as_mut() {
                    form.task = "Corrige el total cuando hay descuento y agrega pruebas".into();
                    if run {
                        form.chosen.clone_from(&w.installed);
                    }
                }
                if run {
                    w.start_compare(window, cx);
                }
                cx.notify();
            });
            if !run {
                return;
            }
            cx.background_executor().timer(Duration::from_secs(12)).await;
            let ids = this.update(cx, |w, _| {
                let members = w.compare.runs.first().map(|r| &r.members);
                members.map_or_default(|m| m.iter().map(|m| m.session).collect::<Vec<_>>())
            });
            for id in ids.unwrap_or_default() {
                let _ = this.update_in(cx, |w, window, cx| w.test_copy(id, window, cx));
            }
            if std::env::var_os("KUNTUR_SMOKE_COMPARE_TERMINALS").is_some() {
                let _ = this.update_in(cx, |w, window, cx| {
                    if let Some(id) = w.sessions.active_id() {
                        w.show_terminals(id, true, window, cx);
                    }
                });
            }
            if std::env::var_os("KUNTUR_SMOKE_COMPARE_KEEP").is_some() {
                cx.background_executor().timer(Duration::from_secs(8)).await;
                let _ = this.update_in(cx, |w, window, cx| {
                    if let Some(id) = w.compare.runs.first().and_then(|r| Some(r.members.first()?.session)) {
                        w.keep(id, window, cx);
                        w.keep(id, window, cx);
                    }
                });
            }
        })
        .detach();
    }
}

#[cfg(test)]
mod tests {
    use super::{Score, best};

    #[test]
    fn destaca_el_que_pasa_las_pruebas_con_menos_cambios() {
        let s = |tests_ok, lines| Score { tests_ok, lines };
        assert_eq!(
            best(&[s(Some(true), 90), s(Some(true), 20), s(Some(false), 3)]),
            Some(1)
        );
        assert_eq!(best(&[s(Some(true), 90), s(None, 20)]), None, "falta probar uno");
        assert_eq!(best(&[s(Some(false), 1), s(Some(false), 2)]), None);
    }
}

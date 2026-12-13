//! Fase 2, mejoras 10 y 11: cerrar el ciclo del worktree y el estado del PR y del CI.
//!
//! - Menú de la pestaña (clic derecho en la pestaña o en su fila de Sesiones) de una sesión en un
//!   `git worktree`: "Ver cambios contra <base>" (diff en la vista previa), "Fusionar en <base>"
//!   (merge o squash, con confirmación, en la terminal acoplada y a la vista), "Crear PR"
//!   (`gh pr create --fill` en la acoplada; sin `gh`, deshabilitado) y "Archivar worktree…" (con
//!   confirmación; si hay cambios sin commit o commits sin fusionar lo dice y pide una
//!   confirmación más).
//! - Chip `#123` del PR en la fila de la sesión (ámbar pendiente, verde OK, rojo falla, morado
//!   fusionado); clic = abrirlo; si el CI falla, el menú ofrece "Pedir al agente que arregle el CI".
//!
//! Rendimiento: lo de git de cada sesión se lee del disco en segundo plano solo cuando cambia su
//! carpeta o termina un comando (en la lectura del monitor que ya existe, sin temporizadores
//! propios). `gh pr view` corre sin ventana, con límite de 5 s, solo al aparecer la rama, al
//! terminar un `git push`/`gh` en la sesión y como mucho cada 2 minutos por rama con la ventana con
//! foco; sin `gh` no se vuelve a intentar. La lógica pura está en `crate::worktree_flow`.

use std::time::Instant;

use super::*;
use crate::dock::Slot;
use crate::i18n::{T, current, t};
use crate::worktree_flow::{self as flow, Check, PrInfo, PrOutcome, PrTone, RepoInfo, Why, WtAction, WtInfo};

/// Morado de "fusionado" (el de GitHub): fijo, se reconoce en cualquier tema.
const MERGED_PURPLE: u32 = 0x00a3_71f7;

/// Diálogo de confirmación de fusionar o archivar.
pub(super) struct Confirm {
    session: u64,
    action: WtAction,
    wt: WtInfo,
    /// `None` mientras se comprueba.
    check: Option<Result<Check, String>>,
    /// La confirmación extra (archivar con algo que se perdería).
    extra: bool,
}

/// Carpeta y último comando terminado de la terminal principal y de la acoplada.
type Seen = (Option<PathBuf>, Option<i64>, Option<i64>);

#[derive(Default)]
pub(super) struct WtState {
    /// Lo que se leyó de la carpeta de cada sesión local.
    repos: HashMap<u64, RepoInfo>,
    /// Por sesión: carpeta y último comando de la principal y de la acoplada que se vieron.
    seen: HashMap<u64, Seen>,
    prs: flow::PrCache,
    /// ¿Hay `gh`? `None` = todavía no se sabe.
    gh: Option<bool>,
    gh_checking: bool,
    confirm: Option<Confirm>,
    /// Prueba de humo: PR inventados por rama (nunca se consulta GitHub).
    smoke_prs: Option<Vec<(String, PrInfo)>>,
}

impl WtState {
    /// Diálogo abierto (se queda con el teclado y tapa el visor web).
    pub(super) fn confirm_open(&self) -> bool {
        self.confirm.is_some()
    }
}

/// Estado de un PR de prueba: `123:failing`, `124:pending`, `125:ok`, `120:merged`.
fn smoke_pr(spec: &str) -> Option<PrInfo> {
    let (number, tone) = spec.split_once(':')?;
    let number: u64 = number.trim().parse().ok()?;
    let (state, ci) = match tone.trim() {
        "failing" => (
            flow::PrState::Open,
            flow::Ci::Failing {
                name: "build (windows-latest)".into(),
                url: Some(format!("https://github.com/demo/tienda/actions/runs/{number}")),
            },
        ),
        "pending" => (flow::PrState::Open, flow::Ci::Pending),
        "merged" => (flow::PrState::Merged, flow::Ci::Passing),
        "closed" => (flow::PrState::Closed, flow::Ci::None),
        _ => (flow::PrState::Open, flow::Ci::Passing),
    };
    Some(PrInfo {
        number,
        url: format!("https://github.com/demo/tienda/pull/{number}"),
        state,
        ci,
    })
}

impl Workspace {
    // ── Lecturas ────────────────────────────────────────────────────────────

    /// En cada lectura del monitor (barato: solo compara): las sesiones que cambiaron de carpeta o
    /// terminaron un comando se vuelven a leer; si el comando fue un `git push`/`gh`, su PR se
    /// refresca. Con la ventana con foco, los PR de más de 2 minutos también.
    pub(super) fn wt_on_sample(&mut self, cx: &mut Context<Self>) {
        let mut probe = Vec::new();
        let mut pushed = Vec::new();
        let mut alive = Vec::new();
        for e in self.sessions.iter().filter(|e| e.value.remote.is_none()) {
            alive.push(e.id);
            let view = e.value.view.read(cx);
            let dock = e.value.dock.as_ref().map(|d| d.read(cx));
            let now = (
                view.cwd(),
                view.last_block_start(),
                dock.and_then(TerminalView::last_block_start),
            );
            let prev = self.wt.seen.get(&e.id).cloned();
            if prev.as_ref() == Some(&now) {
                continue;
            }
            // Solo se lee el texto del comando que acaba de terminar (una vez por comando).
            if let Some(prev) = &prev {
                let main_done = prev.1 != now.1 && now.1.is_some();
                let dock_done = prev.2 != now.2 && now.2.is_some();
                let ran = |v: &TerminalView| v.last_block_text().is_some_and(|b| flow::wants_pr_refresh(&b.command));
                if (main_done && ran(view)) || (dock_done && dock.is_some_and(ran)) {
                    pushed.push(e.id);
                }
            }
            if let Some(cwd) = &now.0 {
                probe.push((e.id, cwd.clone()));
            }
            self.wt.seen.insert(e.id, now);
        }
        self.wt.seen.retain(|id, _| alive.contains(id));
        self.wt.repos.retain(|id, _| alive.contains(id));
        if !probe.is_empty() {
            Self::wt_probe(probe, pushed, cx);
        }
        if self.window_active {
            let due = self.pr_wants(&self.wt.repos.keys().copied().collect::<Vec<_>>(), Why::Periodic);
            Self::pr_spawn(due, cx);
        }
    }

    /// Lee del disco qué es cada carpeta para git (en segundo plano) y pide los PR que tocan.
    fn wt_probe(probe: Vec<(u64, PathBuf)>, pushed: Vec<u64>, cx: &mut Context<Self>) {
        cx.spawn(async move |this, cx| {
            let found = cx
                .background_executor()
                .spawn(async move {
                    probe
                        .into_iter()
                        .map(|(id, dir)| (id, flow::probe(&dir)))
                        .collect::<Vec<_>>()
                })
                .await;
            let _ = this.update(cx, |w, cx| w.wt_apply_probe(found, &pushed, cx));
        })
        .detach();
    }

    fn wt_apply_probe(&mut self, found: Vec<(u64, Option<RepoInfo>)>, pushed: &[u64], cx: &mut Context<Self>) {
        let mut opened = Vec::new();
        let mut changed = false;
        for (id, info) in found {
            if self.sessions.get(id).is_none() {
                continue;
            }
            let old = match info {
                Some(info) => self.wt.repos.insert(id, info),
                None => self.wt.repos.remove(&id),
            };
            let new = self.wt.repos.get(&id);
            if old.as_ref() != new {
                changed = true;
                // Apareció la rama (o cambió): se pide su PR.
                let key = |r: Option<&RepoInfo>| r.and_then(|r| r.pr_branch().map(|b| (r.root.clone(), b.to_string())));
                if key(old.as_ref()) != key(new) {
                    opened.push(id);
                }
            }
        }
        self.wt_smoke_inject();
        let mut due = self.pr_wants(&opened, Why::Opened);
        due.extend(self.pr_wants(pushed, Why::Command));
        Self::pr_spawn(due, cx);
        if changed {
            cx.notify();
        }
    }

    /// Las consultas de PR que el antirrebote deja hacer ahora (las marca "en curso"). La primera
    /// vez se averigua si hay `gh`.
    fn pr_wants(&mut self, ids: &[u64], why: Why) -> Vec<(PathBuf, String)> {
        if self.wt.smoke_prs.is_some() {
            return Vec::new();
        }
        let wanted: Vec<(PathBuf, String)> = ids
            .iter()
            .filter_map(|id| self.wt.repos.get(id))
            .filter_map(|r| r.pr_branch().map(|b| (r.root.clone(), b.to_string())))
            .collect();
        if wanted.is_empty() {
            return Vec::new();
        }
        match self.wt.gh {
            Some(true) => {}
            Some(false) => return Vec::new(),
            None => {
                self.wt.gh_checking = true;
                return Vec::new();
            }
        }
        let now = Instant::now();
        let mut due: Vec<(PathBuf, String)> = Vec::new();
        for (root, branch) in wanted {
            if self.wt.prs.want(&root, &branch, why, now) {
                due.push((root, branch));
            }
        }
        due
    }

    /// Consulta los PR en segundo plano, uno tras otro, y redibuja solo si algo cambió.
    fn pr_spawn(jobs: Vec<(PathBuf, String)>, cx: &mut Context<Self>) {
        if jobs.is_empty() {
            return;
        }
        cx.spawn(async move |this, cx| {
            let results = cx
                .background_executor()
                .spawn(async move {
                    jobs.into_iter()
                        .map(|(dir, branch)| {
                            let outcome = flow::read_pr(&dir, &branch);
                            (dir, branch, outcome)
                        })
                        .collect::<Vec<_>>()
                })
                .await;
            let _ = this.update(cx, |w, cx| {
                let mut changed = false;
                for (dir, branch, outcome) in results {
                    if outcome == PrOutcome::GhMissing {
                        w.wt.gh = Some(false);
                    }
                    changed |= w.wt.prs.store(&dir, &branch, outcome);
                }
                if changed {
                    cx.notify();
                }
            });
        })
        .detach();
    }

    /// Averigua una sola vez si `gh` está instalado; si está, pide los PR de las sesiones.
    pub(super) fn wt_check_gh(&mut self, cx: &mut Context<Self>) {
        if !self.wt.gh_checking || self.wt.gh.is_some() {
            return;
        }
        self.wt.gh_checking = false;
        cx.spawn(async move |this, cx| {
            let ok = cx
                .background_executor()
                .spawn(async move { flow::gh_available() })
                .await;
            let _ = this.update(cx, |w, cx| {
                w.wt.gh = Some(ok);
                let ids: Vec<u64> = w.wt.repos.keys().copied().collect();
                let due = w.pr_wants(&ids, Why::Opened);
                Self::pr_spawn(due, cx);
                cx.notify();
            });
        })
        .detach();
    }

    /// PR de la rama de la sesión (solo la caché: se puede llamar al dibujar).
    pub(super) fn session_pr(&self, id: u64) -> Option<&PrInfo> {
        let r = self.wt.repos.get(&id)?;
        self.wt.prs.get(&r.root, r.pr_branch()?)
    }

    /// Worktree de la sesión, si su carpeta está en uno.
    pub(super) fn session_wt(&self, id: u64) -> Option<&WtInfo> {
        self.wt.repos.get(&id)?.worktree.as_ref()
    }

    // ── Menú de la pestaña ──────────────────────────────────────────────────

    /// Opciones del worktree y del PR para el menú de la pestaña (`None` = separador).
    pub(super) fn wt_menu_items(&self, id: u64) -> Vec<Option<WtAction>> {
        let mut out = Vec::new();
        if self.session_wt(id).is_some() {
            out.extend([
                None,
                Some(WtAction::ViewChanges),
                Some(WtAction::Merge),
                Some(WtAction::Squash),
                Some(WtAction::CreatePr),
                Some(WtAction::Archive),
            ]);
        }
        if let Some(pr) = self.session_pr(id) {
            out.push(None);
            out.push(Some(WtAction::OpenPr));
            if pr.tone() == PrTone::Failing {
                out.push(Some(WtAction::FixCi));
            }
        }
        out
    }

    /// Texto, ícono, dato a la derecha y si se puede usar.
    pub(super) fn wt_item_look(&self, id: u64, action: WtAction) -> (String, IconName, Option<String>, bool) {
        let wt = self.session_wt(id);
        let base = wt.and_then(|w| w.base.clone());
        let base_text = base.clone().unwrap_or_else(|| "?".into());
        let pr = self.session_pr(id);
        match action {
            WtAction::ViewChanges => (
                format!("{} {base_text}", t(T::WtViewChanges)),
                IconName::GitCompare,
                None,
                base.is_some(),
            ),
            WtAction::Merge => (
                format!("{} {base_text}", t(T::WtMergeInto)),
                IconName::GitMerge,
                Some("merge".into()),
                base.is_some(),
            ),
            WtAction::Squash => (
                format!("{} {base_text}", t(T::WtMergeInto)),
                IconName::GitMerge,
                Some("squash".into()),
                base.is_some(),
            ),
            WtAction::CreatePr => {
                let gh = self.wt.gh == Some(true);
                (
                    t(T::WtCreatePr).to_string(),
                    IconName::GitPullRequestCreate,
                    (!gh).then(|| t(T::WtNeedsGh).to_string()),
                    gh,
                )
            }
            WtAction::Archive => (t(T::WtArchive).to_string(), IconName::Archive, None, true),
            WtAction::OpenPr => (
                t(T::PrOpen).to_string(),
                IconName::GitPullRequest,
                pr.map(PrInfo::label),
                pr.is_some(),
            ),
            WtAction::FixCi => (t(T::PrFixCi).to_string(), IconName::Wrench, None, pr.is_some()),
        }
    }

    /// Hace la acción del menú de la pestaña de la sesión `id`.
    pub(super) fn run_wt_action(&mut self, id: u64, action: WtAction, window: &mut Window, cx: &mut Context<Self>) {
        let enabled = self.wt_item_look(id, action).3;
        if !enabled {
            if action == WtAction::CreatePr {
                self.show_notice(t(T::WtNeedsGh), cx);
            }
            return;
        }
        match action {
            WtAction::OpenPr => {
                if let Some(url) = self.session_pr(id).map(|p| p.url.clone()) {
                    cx.open_url(&url);
                }
            }
            WtAction::FixCi => {
                let msg = self.session_pr(id).and_then(|p| flow::fix_ci_message(p, current()));
                if let Some(msg) = msg
                    && !self.paste_to_agent(id, msg, window, cx)
                {
                    self.show_notice(t(T::NotesNoAgent), cx);
                }
            }
            WtAction::ViewChanges => {
                if let Some(wt) = self.session_wt(id).cloned() {
                    self.open_changes(wt, window, cx);
                }
            }
            WtAction::CreatePr => {
                if let Some(wt) = self.session_wt(id).cloned() {
                    let shell = ShellFlavor::from_program(self.sessions.get(id).and_then(|e| e.value.shell.as_deref()));
                    self.run_in_dock(id, flow::pr_create_line(&wt, shell), window, cx);
                }
            }
            WtAction::Merge | WtAction::Squash | WtAction::Archive => {
                if let Some(wt) = self.session_wt(id).cloned() {
                    self.open_wt_confirm(id, action, wt, cx);
                }
            }
        }
        cx.notify();
    }

    // ── Terminal acoplada y agente ──────────────────────────────────────────

    /// Ejecuta `line` en la terminal acoplada de la sesión (la abre si hace falta), a la vista.
    fn run_in_dock(&mut self, session: u64, line: String, window: &mut Window, cx: &mut Context<Self>) {
        if self.busy.contains(&(session, true)) {
            self.show_notice(
                "La terminal acoplada tiene otro programa corriendo: no se le escribe encima",
                cx,
            );
            return;
        }
        self.hide_usage();
        self.hide_audit();
        self.sessions.activate(session);
        let existed = self.sessions.get(session).is_some_and(|e| e.value.dock.is_some());
        if let Some(e) = self.sessions.get_mut(session) {
            if e.value.dock_state.open {
                e.value.dock_state.set_focus(Slot::Dock);
            } else {
                e.value.dock_state.toggle(Slot::Main);
            }
        }
        self.ensure_dock(session, window, cx);
        // Una terminal recién abierta espera a que arranque su shell.
        let delay = if existed {
            Duration::ZERO
        } else {
            Duration::from_millis(1_500)
        };
        if let Some(dock) = self.sessions.get(session).and_then(|e| e.value.dock.clone()) {
            dock.read(cx).send_line(line, delay);
        }
        self.focus_active(window, cx);
        cx.notify();
    }

    /// Pega `text` (sin Enter) en el agente de la sesión y le da el teclado. `false` si la sesión
    /// no tiene un agente corriendo.
    pub(super) fn paste_to_agent(
        &mut self,
        session: u64,
        text: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        // El de la terminal principal primero (ahí suele estar el agente).
        let docked = self
            .running
            .iter()
            .filter(|(s, _, _)| *s == session)
            .map(|(_, d, _)| *d)
            .min();
        let Some(docked) = docked else {
            return false;
        };
        let Some(view) = self.terminal(session, docked).cloned() else {
            return false;
        };
        view.read(cx).paste_text(text, Duration::ZERO);
        self.hide_usage();
        self.hide_audit();
        self.sessions.activate(session);
        if let Some(e) = self.sessions.get_mut(session) {
            e.value
                .dock_state
                .set_focus(if docked { Slot::Dock } else { Slot::Main });
        }
        self.focus_active(window, cx);
        cx.notify();
        true
    }

    // ── Confirmación ────────────────────────────────────────────────────────

    fn open_wt_confirm(&mut self, session: u64, action: WtAction, wt: WtInfo, cx: &mut Context<Self>) {
        let probe = wt.clone();
        self.wt.confirm = Some(Confirm {
            session,
            action,
            wt,
            check: None,
            extra: false,
        });
        cx.spawn(async move |this, cx| {
            let result = cx.background_executor().spawn(async move { flow::check(&probe) }).await;
            let _ = this.update(cx, |w, cx| {
                if let Some(c) = w.wt.confirm.as_mut()
                    && c.session == session
                    && c.action == action
                {
                    c.check = Some(result);
                    cx.notify();
                }
            });
        })
        .detach();
        cx.notify();
    }

    fn close_wt_confirm(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.wt.confirm = None;
        self.focus_active(window, cx);
        cx.notify();
    }

    /// ¿Se puede confirmar ya? (Comprobado y, si hace falta, con la confirmación extra.)
    fn confirm_ready(c: &Confirm) -> bool {
        match &c.check {
            Some(Ok(check)) => !check.needs_extra(c.action) || c.extra,
            // Si no se pudo comprobar, archivar no se ofrece (podría perder algo sin avisar).
            Some(Err(_)) => c.action != WtAction::Archive,
            None => false,
        }
    }

    fn accept_wt_confirm(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(c) = self.wt.confirm.as_ref() else {
            return;
        };
        if !Self::confirm_ready(c) {
            return;
        }
        let Some(c) = self.wt.confirm.take() else {
            return;
        };
        let shell = ShellFlavor::from_program(self.sessions.get(c.session).and_then(|e| e.value.shell.as_deref()));
        match c.action {
            WtAction::Merge | WtAction::Squash => {
                if let Some(line) = flow::merge_line(&c.wt, c.action == WtAction::Squash, shell, current()) {
                    self.run_in_dock(c.session, line, window, cx);
                }
            }
            WtAction::Archive => {
                let force = matches!(&c.check, Some(Ok(check)) if check.needs_extra(WtAction::Archive));
                self.archive_worktree(c.wt, force, window, cx);
            }
            _ => {}
        }
        cx.notify();
    }

    /// Cierra las pestañas que están dentro del worktree (sus shells tienen la carpeta abierta) y lo
    /// archiva sin ventana; el resultado sale en un aviso.
    fn archive_worktree(&mut self, wt: WtInfo, force: bool, window: &mut Window, cx: &mut Context<Self>) {
        let inside: Vec<u64> = self
            .wt
            .repos
            .iter()
            .filter(|(_, r)| r.root == wt.path)
            .map(|(id, _)| *id)
            .collect();
        for id in inside {
            self.close_session(id, window, cx);
        }
        cx.spawn(async move |this, cx| {
            // Que terminen los shells de las pestañas cerradas.
            cx.background_executor().timer(Duration::from_millis(800)).await;
            let result = cx
                .background_executor()
                .spawn(async move { flow::archive(&wt, force) })
                .await;
            let _ = this.update(cx, |w, cx| {
                let mut toast = super::toast_view::Toast::confirm(match &result {
                    Ok(_) => t(T::WtArchived),
                    Err(_) => t(T::WtArchiveFailed),
                });
                toast.body = Some(match result {
                    Ok(done) => done,
                    Err(e) => e,
                });
                toast.mono = true;
                w.show_toast(toast, cx);
            });
        })
        .detach();
    }

    /// Teclado con el diálogo abierto: Enter confirma, Esc cancela; lo demás no sigue. `true` si
    /// estaba abierto.
    pub(super) fn wt_confirm_key(&mut self, ev: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) -> bool {
        if self.wt.confirm.is_none() {
            return false;
        }
        match ev.keystroke.key.as_str() {
            "escape" => self.close_wt_confirm(window, cx),
            "enter" => self.accept_wt_confirm(window, cx),
            _ => {}
        }
        true
    }

    // ── Dibujo ──────────────────────────────────────────────────────────────

    /// Chip `#123` del PR de la sesión, coloreado por su estado; clic = abrir el PR.
    pub(super) fn pr_chip(&self, id: u64, selected: bool, cx: &mut Context<Self>) -> Option<AnyElement> {
        let pr = self.session_pr(id)?;
        let c = &self.colors;
        let color = match pr.tone() {
            PrTone::Pending => c.warn,
            PrTone::Ok => c.ok,
            PrTone::Failing => c.error,
            PrTone::Merged => rgb(MERGED_PURPLE).into(),
            PrTone::Closed => c.muted,
        };
        let tip: SharedString = pr.summary(current()).into();
        let url = pr.url.clone();
        Some(
            div()
                .id(("pr-chip", usize::try_from(id).unwrap_or(usize::MAX)))
                .flex_shrink_0()
                .h(px(16.))
                .px(px(5.))
                .rounded(px(8.))
                .flex()
                .items_center()
                .text_size(px(10.5))
                .font_weight(FontWeight::SEMIBOLD)
                .cursor_pointer()
                .map(|this| {
                    if selected {
                        this.bg(white().opacity(0.22))
                            .text_color(white())
                            .border_1()
                            .border_color(color)
                    } else {
                        this.bg(color.opacity(0.18)).text_color(color)
                    }
                })
                .hover(move |s| s.bg(color.opacity(0.32)))
                .tooltip(move |window, cx| Tooltip::new(tip.clone()).build(window, cx))
                .on_click(cx.listener(move |_, _, _, cx| {
                    cx.stop_propagation();
                    cx.open_url(&url);
                }))
                .child(pr.label())
                .into_any_element(),
        )
    }

    /// Diálogo de confirmación de fusionar o archivar.
    #[expect(clippy::too_many_lines, reason = "vista de GPUI: título, comando, avisos y botones")]
    pub(super) fn render_wt_confirm(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let conf = self.wt.confirm.as_ref()?;
        let c = self.colors.clone();
        let base = conf.wt.base.clone().unwrap_or_else(|| "?".into());
        let shell = ShellFlavor::from_program(self.sessions.get(conf.session).and_then(|e| e.value.shell.as_deref()));
        let archive = conf.action == WtAction::Archive;
        let title = if archive {
            format!("{} {}?", t(T::WtArchiveTitle), conf.wt.branch)
        } else {
            format!(
                "{} {} → {base}? ({})",
                t(T::WtMergeTitle),
                conf.wt.branch,
                if conf.action == WtAction::Squash {
                    "squash"
                } else {
                    "merge"
                }
            )
        };
        let commands: Vec<String> = if archive {
            let force = matches!(&conf.check, Some(Ok(k)) if k.needs_extra(WtAction::Archive));
            flow::archive_args(&conf.wt, force)
                .into_iter()
                .map(|a| format!("git -C {} {}", conf.wt.main.display(), a.join(" ")))
                .collect()
        } else {
            match flow::merge_line(&conf.wt, conf.action == WtAction::Squash, shell, current()) {
                Some(line) => vec![line],
                None => vec![t(T::WtNoBase).to_string()],
            }
        };
        let note = |text: String, color: Hsla| div().text_size(px(12.)).text_color(color).child(text);
        let (warnings, status): (Vec<String>, Option<(String, Hsla)>) = match &conf.check {
            None => (Vec::new(), Some((t(T::WtChecking).to_string(), c.muted))),
            Some(Err(e)) => (Vec::new(), Some((format!("{}: {e}", t(T::WtCheckFailed)), c.error))),
            Some(Ok(k)) => (k.warnings(conf.action, &base, current()), None),
        };
        let needs_extra = matches!(&conf.check, Some(Ok(k)) if k.needs_extra(conf.action));
        let ready = Self::confirm_ready(conf);
        let extra = conf.extra;
        let mono = self.mono_font.clone();
        let body = v_flex()
            .gap(px(10.))
            .px(px(18.))
            .py(px(14.))
            .child(note(
                t(if archive { T::WtArchiveRuns } else { T::WtRunsInDock }).to_string(),
                c.muted,
            ))
            .child(
                v_flex()
                    .p(px(10.))
                    .gap(px(2.))
                    .rounded(px(6.))
                    .bg(c.terminal)
                    .border_1()
                    .border_color(c.border)
                    .font_family(mono)
                    .text_size(px(11.5))
                    .text_color(c.text)
                    .children(commands.into_iter().map(|l| div().child(l))),
            )
            .children(status.map(|(s, color)| note(s, color)))
            .children(warnings.into_iter().map(|w| {
                h_flex()
                    .gap(px(8.))
                    .items_center()
                    .child(Icon::new(IconName::TriangleAlert).size(px(14.)).text_color(if archive {
                        c.error
                    } else {
                        c.warn
                    }))
                    .child(note(w, c.text))
            }))
            .when(needs_extra, |this| {
                let accent = c.accent;
                this.child(
                    h_flex()
                        .id("wt-extra")
                        .gap(px(8.))
                        .items_center()
                        .cursor_pointer()
                        .on_click(cx.listener(|this, _, _, cx| {
                            if let Some(c) = this.wt.confirm.as_mut() {
                                c.extra = !c.extra;
                            }
                            cx.notify();
                        }))
                        .child(
                            div()
                                .size(px(16.))
                                .rounded(px(4.))
                                .border_1()
                                .border_color(if extra { accent } else { c.muted })
                                .when(extra, |d| d.bg(accent))
                                .flex()
                                .items_center()
                                .justify_center()
                                .when(extra, |d| {
                                    d.child(Icon::new(IconName::Check).size(px(12.)).text_color(white()))
                                }),
                        )
                        .child(note(t(T::WtExtraConfirm).to_string(), c.text)),
                )
            });
        let button = |id: &'static str, label: &'static str, primary: bool, enabled: bool| {
            let accent = c.accent;
            let hover = c.hover;
            let danger = c.error;
            div()
                .id(id)
                .h(px(28.))
                .px(px(12.))
                .rounded(px(6.))
                .flex()
                .items_center()
                .text_size(px(12.5))
                .map(|this| {
                    if !enabled {
                        this.bg(c.hover.opacity(0.4)).text_color(c.muted.opacity(0.7))
                    } else if primary {
                        let fill = if archive { danger } else { accent };
                        this.bg(fill.opacity(0.9))
                            .text_color(white())
                            .font_weight(FontWeight::MEDIUM)
                            .cursor_pointer()
                            .hover(move |s| s.bg(fill))
                    } else {
                        this.bg(c.hover.opacity(0.6))
                            .text_color(c.text)
                            .cursor_pointer()
                            .hover(move |s| s.bg(hover))
                    }
                })
                .child(label)
        };
        let footer = h_flex()
            .px(px(18.))
            .py(px(12.))
            .gap(px(8.))
            .justify_end()
            .border_t_1()
            .border_color(c.border)
            .child(
                button("wt-cancel", t(T::NotesCancel), false, true)
                    .on_click(cx.listener(|this, _, window, cx| this.close_wt_confirm(window, cx))),
            )
            .child(
                button(
                    "wt-ok",
                    t(if archive { T::WtDoArchive } else { T::WtDoMerge }),
                    true,
                    ready,
                )
                .on_click(cx.listener(|this, _, window, cx| this.accept_wt_confirm(window, cx))),
            );
        // Fase 3: en una ventana baja, sube y el contenido se desplaza por dentro.
        let top = crate::fit::dialog_top(self.viewport_h, 40.);
        let panel = v_flex()
            .id("wt-confirm")
            .max_h(px(crate::fit::dialog_max(self.viewport_h, top)))
            .w(px(600.))
            .max_w(relative(0.94))
            .bg(c.popover)
            .border_1()
            .border_color(c.border)
            .rounded(px(10.))
            .shadow(crate::motion::popover_shadow(c.light))
            .overflow_hidden()
            .occlude()
            .child(
                div()
                    .px(px(18.))
                    .pt(px(16.))
                    .text_size(px(14.))
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(c.text)
                    .child(title),
            )
            .child(div().id("wt-confirm-body").min_h_0().overflow_y_scroll().child(body))
            .child(footer.flex_shrink_0());
        Some(
            deferred(
                div()
                    .id("wt-confirm-backdrop")
                    .absolute()
                    .top(TITLE_BAR_HEIGHT)
                    .left_0()
                    .right_0()
                    .bottom_0()
                    .flex()
                    .items_start()
                    .justify_center()
                    .pt(px(top))
                    .bg(hsla(0., 0., 0., 0.25))
                    .occlude()
                    .child(crate::motion::appear(panel, "wt-confirm-appear")),
            )
            .with_priority(2)
            .into_any_element(),
        )
    }

    // ── Prueba de humo ──────────────────────────────────────────────────────

    /// `KUNTUR_SMOKE_PR=rama=123:failing;otra=124:pending…`: estados de PR inventados por rama
    /// (nunca se consulta GitHub; `gh` se da por instalado). `KUNTUR_SMOKE_WT_CONFIRM=archive|merge`
    /// abre el diálogo de la primera sesión en un worktree cuando se conoce.
    pub(super) fn smoke_worktree(&mut self) {
        if let Ok(spec) = std::env::var("KUNTUR_SMOKE_PR") {
            self.config_path = None;
            self.wt.gh = Some(true);
            self.wt.smoke_prs = Some(
                spec.split(';')
                    .filter_map(|p| {
                        let (branch, pr) = p.split_once('=')?;
                        Some((branch.trim().to_string(), smoke_pr(pr)?))
                    })
                    .collect(),
            );
        }
    }

    /// `KUNTUR_SMOKE_WT_DIFF=1` abre los cambios de la primera sesión en un worktree y
    /// `KUNTUR_SMOKE_WT_CONFIRM=archive|merge|squash`, su diálogo, a los `KUNTUR_SMOKE_WT_MS` ms
    /// (7000: cuando la sesión ya entró al worktree y se leyó).
    pub(super) fn smoke_wt_actions(window: &mut Window, cx: &mut Context<Self>) {
        let diff = std::env::var_os("KUNTUR_SMOKE_WT_DIFF").is_some();
        let confirm = std::env::var("KUNTUR_SMOKE_WT_CONFIRM").ok().map(|v| match v.as_str() {
            "merge" => WtAction::Merge,
            "squash" => WtAction::Squash,
            _ => WtAction::Archive,
        });
        if !diff && confirm.is_none() {
            return;
        }
        let delay = Duration::from_millis(
            std::env::var("KUNTUR_SMOKE_WT_MS")
                .ok()
                .and_then(|v| v.parse().ok())
                .unwrap_or(7_000),
        );
        cx.spawn_in(window, async move |this, cx| {
            cx.background_executor().timer(delay).await;
            let _ = this.update_in(cx, |w, window, cx| {
                w.config_path = None;
                let found = w
                    .sessions
                    .iter()
                    .find_map(|e| w.session_wt(e.id).cloned().map(|wt| (e.id, wt)));
                let Some((id, wt)) = found else {
                    return;
                };
                if diff {
                    w.open_changes(wt.clone(), window, cx);
                }
                if let Some(action) = confirm {
                    w.open_wt_confirm(id, action, wt, cx);
                }
            });
        })
        .detach();
    }

    /// Pone los PR de prueba en la caché de las sesiones conocidas.
    fn wt_smoke_inject(&mut self) {
        let Some(prs) = &self.wt.smoke_prs else {
            return;
        };
        for r in self.wt.repos.values() {
            let Some(branch) = r.pr_branch() else {
                continue;
            };
            if let Some((_, pr)) = prs.iter().find(|(b, _)| b == branch) {
                self.wt.prs.inject(&r.root, branch, pr.clone());
            }
        }
    }
}

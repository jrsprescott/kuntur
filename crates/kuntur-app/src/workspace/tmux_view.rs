//! Fase 3 · Paneles para los *agent teams* de Claude Code en Windows ("Compatibilidad tmux para
//! agent teams", apagada por defecto). Con el ajuste encendido, cada terminal nueva recibe `TMUX`
//! (con el pipe de este Kuntur), `TMUX_PANE=%N` y la carpeta de `tmux.exe` (`kuntur-tmux.exe`)
//! primero en el PATH. Claude Code cree estar dentro de tmux y abre a cada compañero con
//! `split-window`: aquí eso abre una **pestaña nueva agrupada bajo la del líder** (en la barra lateral
//! va sangrada debajo de él), y `send-keys`, `list-panes`, `kill-pane`, `select-pane -T` y
//! `display-message -p` actúan sobre esas pestañas.
//!
//! Por qué pestañas y no la terminal acoplada: un equipo suele tener 3 a 5 compañeros y cada sesión
//! tiene una sola acoplada; una pestaña por compañero tiene además su propio estado de agente
//! (ganchos, alertas, bandeja, control desde el celular) como cualquier sesión.
//!
//! La lógica pura (paneles, destinos, nombres, orden) vive en `crate::agent_teams` y el parseo de
//! tmux en `kuntur-tmux`; sus limitaciones, en `docs/agent-teams.md`.

use std::time::Instant;

use kuntur_tmux::protocol::{self, ENV_TMUX, ENV_TMUX_PANE, Op, PaneInfo, Request, Response};

use super::*;
use crate::agent_teams::{MAX_MATES, TeamPanes, insert_position, teammate_name};

/// Espera antes de escribir en un panel recién abierto (que arranque su shell).
const SHELL_STARTUP: Duration = Duration::from_millis(1_500);
/// Tamaño que se informa de un panel (las terminales de Kuntur se adaptan a la ventana).
const PANE_COLS: u16 = 120;
const PANE_ROWS: u16 = 40;

#[derive(Default)]
pub(super) struct TmuxState {
    panes: TeamPanes,
    /// Sesión de un compañero → sesión de su líder.
    mates: HashMap<u64, u64>,
    /// Pipe de esta instancia (vacío = apagado).
    pipe: String,
    /// Carpeta con `tmux.exe` (va primero en el PATH).
    shim_dir: Option<PathBuf>,
    /// Variables (`split-window -e`) para la próxima terminal que se abra.
    pending_env: Vec<(String, String)>,
    /// Cuándo se abrió cada panel de compañero y lo que espera para escribirse en él.
    born: HashMap<u32, Instant>,
    queued: HashMap<u32, Vec<u8>>,
    #[cfg(windows)]
    _server: Option<kuntur_hook::PipeServer>,
    _requests: Option<Task<()>>,
}

impl TmuxState {
    fn enabled(&self) -> bool {
        !self.pipe.is_empty()
    }
}

/// Carpeta de `tmux.exe`: `tmux\` junto a `kuntur.exe` (la instala el MSI); en una compilación de
/// desarrollo se crea ahí copiando `kuntur-tmux.exe` y, si no se puede escribir, en la carpeta local
/// de Kuntur. La copia se hace en segundo plano: la ruta se sabe antes (el PATH solo la nombra).
fn shim_dir() -> Option<(PathBuf, Option<PathBuf>)> {
    let exe_dir = std::env::current_exe().ok()?.parent()?.to_path_buf();
    let beside = exe_dir.join("tmux");
    if beside.join("tmux.exe").is_file() {
        return Some((beside, None));
    }
    let source = exe_dir.join("kuntur-tmux.exe");
    if !source.is_file() {
        return None;
    }
    let writable = std::fs::create_dir_all(&beside).is_ok();
    let dir = if writable {
        beside
    } else {
        kuntur_config::dirs::local_dir().join("tmux")
    };
    Some((dir, Some(source)))
}

/// Copia `kuntur-tmux.exe` como `tmux.exe` si falta o cambió de tamaño.
fn install_shim(source: &Path, dir: &Path) {
    let target = dir.join("tmux.exe");
    let same = matches!(
        (std::fs::metadata(source), std::fs::metadata(&target)),
        (Ok(a), Ok(b)) if a.len() == b.len()
    );
    if !same && std::fs::create_dir_all(dir).is_ok() {
        let _ = std::fs::copy(source, &target);
    }
}

impl Workspace {
    /// Al arrancar (antes de abrir las terminales): enciende la compatibilidad si está en el ajuste
    /// o en la prueba de humo (`KUNTUR_SMOKE_TMUX`, sin guardar nada).
    pub(super) fn start_tmux(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if std::env::var_os("KUNTUR_SMOKE_TMUX").is_some() {
            self.config_path = None;
            self.settings.tmux_compat = true;
        }
        if self.settings.tmux_compat {
            self.enable_tmux(window, cx);
        }
    }

    /// Configuración: encender o apagar. Afecta a las terminales que se abran desde ahora.
    pub(super) fn set_tmux_compat(&mut self, on: bool, window: &mut Window, cx: &mut Context<Self>) {
        self.settings.tmux_compat = on;
        self.persist();
        if on {
            self.enable_tmux(window, cx);
        } else {
            // Las terminales ya abiertas conservan `TMUX`, pero sin pipe `tmux` falla y Claude Code
            // vuelve a sus compañeros dentro de la misma terminal.
            self.tmux = TmuxState::default();
        }
        cx.notify();
    }

    fn enable_tmux(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.tmux.enabled() {
            return;
        }
        let nonce = kuntur_hook::event::now_micros();
        let pipe = protocol::pipe_name(std::process::id(), nonce);
        let (tx, rx) = smol::channel::bounded::<Vec<u8>>(64);
        #[cfg(windows)]
        {
            match kuntur_hook::PipeServer::start_with(&pipe, 2, move |m| {
                let _ = tx.try_send(m);
            }) {
                Ok(server) => self.tmux._server = Some(server),
                Err(_) => return,
            }
        }
        #[cfg(not(windows))]
        drop(tx);
        if let Some((dir, source)) = shim_dir() {
            if let Some(source) = source {
                let target = dir.clone();
                cx.background_executor()
                    .spawn(async move { install_shim(&source, &target) })
                    .detach();
            }
            self.tmux.shim_dir = Some(dir);
        }
        self.tmux.pipe = pipe;
        self.tmux._requests = Some(cx.spawn_in(window, async move |this, cx| {
            while let Ok(msg) = rx.recv().await {
                let Some(req) = Request::decode(&msg) else {
                    continue;
                };
                let reply = req.reply.clone();
                let Ok(resp) = this.update_in(cx, |w, window, cx| w.tmux_request(req, window, cx)) else {
                    break;
                };
                // Fuera del hilo de la UI: el envío puede reintentar ~1 s.
                cx.background_executor()
                    .spawn(async move {
                        let _ = kuntur_hook::send(&reply, &resp.encode());
                    })
                    .detach();
            }
        }));
    }

    /// Variables de una terminal nueva (desde `new_terminal`): `TMUX`, `TMUX_PANE` y el PATH.
    pub(super) fn tmux_env(&mut self, opts: &mut PaneOptions, token: &str) {
        if !self.tmux.enabled() {
            return;
        }
        let pane = self.tmux.panes.assign(token);
        opts.env.push((
            ENV_TMUX.into(),
            protocol::tmux_env_value(&self.tmux.pipe, std::process::id()),
        ));
        opts.env.push((ENV_TMUX_PANE.into(), protocol::pane_id(pane)));
        if let Some(dir) = &self.tmux.shim_dir {
            let current = std::env::var("PATH").unwrap_or_default();
            opts.env.push(("PATH".into(), format!("{};{current}", dir.display())));
        }
        opts.env.append(&mut self.tmux.pending_env);
    }

    /// Líder de una sesión de compañero (la barra lateral la dibuja sangrada debajo).
    pub(super) fn teammate_leader(&self, session: u64) -> Option<u64> {
        self.tmux
            .mates
            .get(&session)
            .copied()
            .filter(|l| self.sessions.get(*l).is_some())
    }

    /// Sesión y terminal (¿acoplada?) de un identificador `KUNTUR_SESSION`.
    fn tmux_place(&self, token: &str) -> Option<(u64, bool)> {
        self.sessions.iter().find_map(|e| {
            [false, true]
                .into_iter()
                .find(|&d| self.token_of(e.id, d).is_some_and(|t| t == token))
                .map(|d| (e.id, d))
        })
    }

    /// Olvida paneles y compañeros de terminales cerradas.
    fn tmux_prune(&mut self) {
        let live: HashSet<String> = self
            .sessions
            .iter()
            .flat_map(|e| [self.token_of(e.id, false).cloned(), self.token_of(e.id, true).cloned()])
            .flatten()
            .collect();
        self.tmux.panes.retain(|t| live.contains(t));
        let open: HashSet<u64> = self.sessions.iter().map(|e| e.id).collect();
        self.tmux.mates.retain(|m, l| open.contains(m) && open.contains(l));
        let panes = &self.tmux.panes;
        self.tmux.born.retain(|p, _| panes.token_of(*p).is_some());
        self.tmux.queued.retain(|p, _| panes.token_of(*p).is_some());
    }

    /// Datos de un panel para los formatos de tmux.
    fn tmux_pane_info(&self, pane: u32, cx: &App) -> Option<PaneInfo> {
        let window_panes = self.tmux.panes.window(pane);
        let leader = self.tmux.panes.leader(pane);
        let (sid, docked) = self.tmux_place(self.tmux.panes.token_of(pane)?)?;
        let (leader_sid, _) = self.tmux_place(self.tmux.panes.token_of(leader)?)?;
        let entry = self.sessions.get(sid)?;
        let view = self.terminal(sid, docked)?.read(cx);
        Some(PaneInfo {
            id: pane,
            index: window_panes.iter().position(|&p| p == pane).unwrap_or(0),
            title: self
                .tmux
                .panes
                .title(pane)
                .map_or_else(|| entry.name.clone(), str::to_string),
            cwd: view.cwd().map(|p| p.display().to_string()).unwrap_or_default(),
            pid: view.pid().unwrap_or(0),
            active: self.sessions.active_id() == Some(sid) && !docked,
            width: PANE_COLS,
            height: PANE_ROWS,
            session: self
                .sessions
                .get(leader_sid)
                .map(|e| e.name.clone())
                .unwrap_or_default(),
            window_panes: window_panes.len(),
            command: crate::sessions::shell_label(entry.value.shell.as_deref()),
        })
    }

    /// Atiende un pedido de `kuntur-tmux`.
    fn tmux_request(&mut self, req: Request, window: &mut Window, cx: &mut Context<Self>) -> Response {
        self.tmux_prune();
        let caller = req.caller;
        let not_found = |t: &kuntur_tmux::Target| {
            let what = match *t {
                kuntur_tmux::Target::Pane(p) => protocol::pane_id(p),
                kuntur_tmux::Target::Index(i) => format!(".{i}"),
                kuntur_tmux::Target::Current => "(TMUX_PANE)".into(),
            };
            Response::err(format!("can't find pane: {what}"))
        };
        match req.op {
            Op::Ping => Response::ok(Vec::new()),
            Op::Split {
                target,
                cwd,
                command,
                env,
                name,
                ..
            } => {
                let Some(from) = self.tmux.panes.resolve(target, caller) else {
                    return not_found(&target);
                };
                match self.tmux_split(from, cwd, command, env, name, window, cx) {
                    Ok(pane) => Response::ok(self.tmux_pane_info(pane, cx).into_iter().collect()),
                    Err(e) => Response::err(e),
                }
            }
            Op::SendKeys { target, keys } => {
                let Some(pane) = self.tmux.panes.resolve(target, caller) else {
                    return not_found(&target);
                };
                // Solo en los paneles de compañeros: el resto de las terminales es del usuario.
                if !self.tmux.panes.is_mate(pane) {
                    return Response::err("kuntur-tmux: solo se escribe en los paneles de compañeros");
                }
                if self.tmux.panes.title(pane).is_none()
                    && let Some(name) = teammate_name(&String::from_utf8_lossy(&keys))
                {
                    self.tmux_rename(pane, &name, cx);
                }
                self.tmux_write(pane, keys, cx);
                Response::ok(Vec::new())
            }
            Op::ListPanes { target } => {
                let Some(pane) = self.tmux.panes.resolve(target, caller) else {
                    return not_found(&target);
                };
                let infos = self
                    .tmux
                    .panes
                    .window(pane)
                    .into_iter()
                    .filter_map(|p| self.tmux_pane_info(p, cx))
                    .collect();
                Response::ok(infos)
            }
            Op::Describe { target } => match self.tmux.panes.resolve(target, caller) {
                Some(pane) => Response::ok(self.tmux_pane_info(pane, cx).into_iter().collect()),
                None => not_found(&target),
            },
            Op::KillPane { target } => {
                let Some(pane) = self.tmux.panes.resolve(target, caller) else {
                    return not_found(&target);
                };
                if !self.tmux.panes.is_mate(pane) {
                    return Response::err("kuntur-tmux: solo se cierran los paneles de compañeros");
                }
                let place = self.tmux.panes.token_of(pane).and_then(|t| self.tmux_place(t));
                if let Some((sid, false)) = place {
                    self.close_session(sid, window, cx);
                }
                Response::ok(Vec::new())
            }
            Op::SelectPane { target, title } => {
                let Some(pane) = self.tmux.panes.resolve(target, caller) else {
                    return not_found(&target);
                };
                if let Some(title) = title.filter(|_| self.tmux.panes.is_mate(pane)) {
                    self.tmux_rename(pane, &title, cx);
                }
                Response::ok(Vec::new())
            }
        }
    }

    /// Abre la pestaña de un compañero del líder de `from`. Devuelve su panel.
    #[expect(
        clippy::too_many_arguments,
        reason = "son los datos de split-window; agruparlos solo movería el problema"
    )]
    fn tmux_split(
        &mut self,
        from: u32,
        cwd: Option<String>,
        command: Option<String>,
        env: Vec<(String, String)>,
        name: Option<String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<u32, String> {
        let leader = self.tmux.panes.leader(from);
        let (leader_sid, _) = self
            .tmux
            .panes
            .token_of(leader)
            .and_then(|t| self.tmux_place(t))
            .ok_or("can't find pane")?;
        if self.tmux.panes.mates(leader) >= MAX_MATES {
            return Err("create pane failed: pane too small".into());
        }
        let Some(leader_entry) = self.sessions.get(leader_sid) else {
            return Err("can't find pane".into());
        };
        let shell = leader_entry.value.shell.clone();
        let dir = cwd
            .map(PathBuf::from)
            .filter(|p| p.is_dir())
            .or_else(|| leader_entry.value.view.read(cx).cwd());
        let label = name
            .or_else(|| command.as_deref().and_then(teammate_name))
            .unwrap_or_else(|| crate::i18n::t(crate::i18n::T::TmuxTeammate).to_string());

        // Pestaña nueva sin quitarle el foco al usuario.
        let previous = self.sessions.active_id();
        let saved_dir = std::mem::replace(&mut self.exact.next_session_dir, dir);
        self.tmux.pending_env = env
            .into_iter()
            .filter(|(k, _)| !k.trim().is_empty() && !k.eq_ignore_ascii_case("PATH"))
            .take(32)
            .collect();
        self.add_session(Some(label.clone()), shell, None, window, cx);
        self.tmux.pending_env.clear();
        self.exact.next_session_dir = saved_dir;
        let new_sid = self.sessions.active_id().ok_or("create pane failed")?;
        if let Some(prev) = previous {
            self.sessions.activate(prev);
        }
        if let Some(e) = self.sessions.get_mut(new_sid) {
            e.value.manual_name = true;
        }
        // Junto a su líder, después de los compañeros que ya tenga.
        let mates: HashSet<u64> = self.tmux.mates.keys().copied().collect();
        let order: Vec<u64> = self.sessions.iter().map(|e| e.id).filter(|&id| id != new_sid).collect();
        self.sessions
            .move_to(new_sid, insert_position(&order, leader_sid, &mates));

        let pane = self
            .token_of(new_sid, false)
            .and_then(|t| self.tmux.panes.pane_of(t))
            .ok_or("create pane failed")?;
        self.tmux.panes.add_mate(pane, leader);
        self.tmux.panes.set_title(pane, &label);
        self.tmux.mates.insert(new_sid, leader_sid);
        self.tmux.born.insert(pane, Instant::now());
        if let Some(cmd) = command {
            let mut bytes = cmd.into_bytes();
            bytes.push(b'\r');
            self.tmux_write(pane, bytes, cx);
        }
        cx.notify();
        Ok(pane)
    }

    /// Nombre de la pestaña de un compañero.
    fn tmux_rename(&mut self, pane: u32, name: &str, cx: &mut Context<Self>) {
        self.tmux.panes.set_title(pane, name);
        let Some(title) = self.tmux.panes.title(pane).map(str::to_string) else {
            return;
        };
        if let Some((sid, false)) = self.tmux.panes.token_of(pane).and_then(|t| self.tmux_place(t)) {
            self.sessions.rename(sid, title);
            cx.notify();
        }
    }

    /// Escribe en el panel; si se abrió hace muy poco, espera a que arranque su shell (en orden).
    fn tmux_write(&mut self, pane: u32, bytes: Vec<u8>, cx: &mut Context<Self>) {
        let age = self.tmux.born.get(&pane).map_or(SHELL_STARTUP, Instant::elapsed);
        if age >= SHELL_STARTUP && !self.tmux.queued.contains_key(&pane) {
            self.tmux_write_now(pane, &bytes, cx);
            return;
        }
        let first = !self.tmux.queued.contains_key(&pane);
        self.tmux.queued.entry(pane).or_default().extend(bytes);
        if first {
            let wait = SHELL_STARTUP.saturating_sub(age);
            cx.spawn(async move |this, cx| {
                cx.background_executor().timer(wait).await;
                let _ = this.update(cx, |w, cx| {
                    if let Some(bytes) = w.tmux.queued.remove(&pane) {
                        w.tmux_write_now(pane, &bytes, cx);
                    }
                });
            })
            .detach();
        }
    }

    fn tmux_write_now(&self, pane: u32, bytes: &[u8], cx: &App) {
        let place = self.tmux.panes.token_of(pane).and_then(|t| self.tmux_place(t));
        if let Some(view) = place.and_then(|(sid, docked)| self.terminal(sid, docked)) {
            view.read(cx).write_bytes(bytes);
        }
    }
}

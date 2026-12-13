//! Estado de git por carpeta y por sesión (Fase 1, mejora 1): ● si hay cambios sin confirmar,
//! ↑N ↓M respecto de la rama remota y +A −B líneas, en las carpetas de la bienvenida, en las filas
//! de Carpetas y de Sesiones de la barra lateral y en sus tooltips. La lógica pura y la lectura
//! están en `crate::git_status`.
//!
//! Rendimiento: dibujar solo mira la caché (acotada a 32 carpetas). Las lecturas corren en el
//! `background_executor` y se piden únicamente al abrir la bienvenida, al cambiar la carpeta de una
//! sesión (OSC 7), al terminar un comando en ella (OSC 133) y al aparecer una carpeta nueva en la
//! barra lateral; esos cambios se notan en la lectura del monitor que ya existe (nada de
//! temporizadores propios). Cada carpeta se lee como mucho una vez cada 5 s (antirrebote).

use std::time::Instant;

use super::*;
use crate::git_status::{self, GitStatus};
use crate::sidebar::{SHOWN_RECENT, folder_rows};

/// Dónde van las marcas de git.
#[derive(Clone, Copy)]
pub(super) enum MarksPlace {
    /// Bienvenida: con +A −B (la rama ya se muestra aparte).
    Welcome,
    /// Barra lateral: sin líneas (van en el tooltip); la rama si `branch`; en blanco si la fila está
    /// `selected` (fondo de acento).
    Sidebar { branch: bool, selected: bool },
}

#[derive(Default)]
pub(super) struct GitState {
    cache: git_status::Cache,
    /// Por sesión local: la carpeta y el último comando terminado que se vieron.
    seen: HashMap<u64, (Option<PathBuf>, Option<i64>)>,
    /// Carpetas de la barra lateral ya pedidas: si la lista cambia, se piden las nuevas.
    folders: Vec<String>,
}

impl Workspace {
    /// Pide leer el estado de git de esas carpetas (las que el antirrebote deja; el resto queda
    /// pendiente para una lectura del monitor).
    pub(super) fn git_request(&mut self, paths: impl IntoIterator<Item = String>, cx: &mut Context<Self>) {
        let now = Instant::now();
        let due: Vec<String> = paths.into_iter().filter(|p| self.git.cache.want(p, now)).collect();
        Self::git_spawn(due, cx);
    }

    /// Lee las carpetas en segundo plano, una tras otra, y redibuja solo si algo cambió.
    fn git_spawn(paths: Vec<String>, cx: &mut Context<Self>) {
        if paths.is_empty() {
            return;
        }
        cx.spawn(async move |this, cx| {
            let results = cx
                .background_executor()
                .spawn(async move {
                    paths
                        .into_iter()
                        .map(|p| {
                            let outcome = git_status::read(Path::new(&p), git_status::TIMEOUT);
                            (p, outcome)
                        })
                        .collect::<Vec<_>>()
                })
                .await;
            let _ = this.update(cx, |w, cx| {
                let mut changed = false;
                for (path, outcome) in results {
                    changed |= w.git.cache.store(&path, outcome);
                }
                if changed {
                    cx.notify();
                }
            });
        })
        .detach();
    }

    /// En cada lectura del monitor (barato: solo compara): las sesiones locales que cambiaron de
    /// carpeta o terminaron un comando, las carpetas nuevas de la barra lateral y las pendientes
    /// del antirrebote.
    pub(super) fn git_on_sample(&mut self, cx: &mut Context<Self>) {
        if self.git.cache.git_missing() {
            return;
        }
        let mut want = Vec::new();
        let mut alive = Vec::new();
        for e in self.sessions.iter().filter(|e| e.value.remote.is_none()) {
            let view = e.value.view.read(cx);
            let now = (view.cwd(), view.last_block_start());
            alive.push(e.id);
            if self.git.seen.get(&e.id) != Some(&now) {
                if let Some(cwd) = &now.0 {
                    want.push(cwd.to_string_lossy().into_owned());
                }
                self.git.seen.insert(e.id, now);
            }
        }
        self.git.seen.retain(|id, _| alive.contains(id));
        // Las carpetas de la barra lateral, solo si se ven (barra completa).
        let folders: Vec<String> = if self.settings.sidebar == SidebarMode::Full {
            folder_rows(
                &self.settings.favorite_folders,
                &self.settings.recent_folders,
                SHOWN_RECENT,
            )
            .into_iter()
            .map(|f| f.path)
            .collect()
        } else {
            Vec::new()
        };
        if folders != self.git.folders {
            want.extend(folders.iter().filter(|f| !self.git.folders.contains(f)).cloned());
            self.git.folders = folders;
        }
        let due = self.git.cache.take_due(Instant::now());
        self.git_request(want, cx);
        Self::git_spawn(due, cx);
    }

    /// Estado de git conocido de la carpeta (solo la caché: se puede llamar al dibujar).
    pub(super) fn git_of(&self, path: &str) -> Option<&GitStatus> {
        self.git.cache.status(path)
    }

    /// Texto para el tooltip de una carpeta: rama, cambios, ↑↓ y líneas.
    pub(super) fn git_tip(&self, path: &str) -> Option<String> {
        self.git_of(path).map(|s| s.summary(crate::i18n::current()))
    }

    /// Marcas compactas de una fila: ● (cambios sin confirmar), ↑N ↓M y, según `place`, +A −B o la
    /// rama. `None` si no hay nada que mostrar.
    pub(super) fn git_marks(&self, status: &GitStatus, place: MarksPlace) -> Option<Div> {
        let c = &self.colors;
        let (branch, lines, selected) = match place {
            MarksPlace::Welcome => (false, true, false),
            MarksPlace::Sidebar { branch, selected } => (branch, false, selected),
        };
        let tint = |color: Hsla| if selected { white() } else { color };
        let ahead_behind = status.ahead_behind();
        // Solo las partes distintas de cero ("+4", no "+4 −0").
        let plus = (lines && status.added > 0).then(|| format!("+{}", status.added));
        let minus = (lines && status.removed > 0).then(|| format!("−{}", status.removed));
        let branch = branch.then(|| status.branch.clone()).flatten();
        if !status.dirty() && ahead_behind.is_none() && plus.is_none() && minus.is_none() && branch.is_none() {
            return None;
        }
        // La rama es lo primero que se achica (con "…"): el resto no se corta.
        Some(
            h_flex()
                .min_w_0()
                .gap(px(5.))
                .items_center()
                .text_size(px(11.))
                .children(branch.map(|b| {
                    div()
                        .max_w(px(84.))
                        .min_w(px(24.))
                        .flex_shrink(1.)
                        .whitespace_nowrap()
                        .overflow_hidden()
                        .text_ellipsis()
                        .text_color(tint(c.muted))
                        .child(b)
                }))
                .children(plus.map(|p| div().flex_shrink_0().text_color(tint(c.ok)).child(p)))
                .children(minus.map(|m| div().flex_shrink_0().text_color(tint(c.error)).child(m)))
                .children(ahead_behind.map(|ab| div().flex_shrink_0().text_color(tint(c.muted)).child(ab)))
                .when(status.dirty(), |this| {
                    this.child(div().size(px(7.)).flex_shrink_0().rounded_full().bg(tint(c.warn)))
                }),
        )
    }

    /// Prueba de humo (`KUNTUR_SMOKE_GIT`, carpetas separadas por `;`, repositorios SINTÉTICOS que
    /// crea `smoke.ps1 -GitStatus` en %TEMP%): son las carpetas de la barra lateral (la primera,
    /// favorita) y, sin bienvenida, cada sesión entra a una. Nada se guarda.
    pub(super) fn smoke_git(&mut self, cx: &App) {
        let Ok(list) = std::env::var("KUNTUR_SMOKE_GIT") else {
            return;
        };
        let paths: Vec<String> = list
            .split(';')
            .filter(|p| !p.trim().is_empty())
            .map(str::to_string)
            .collect();
        self.config_path = None;
        self.record_folders = false;
        if std::env::var_os("KUNTUR_SMOKE_PANEL").is_some() {
            self.settings.favorite_folders = paths.iter().take(1).cloned().collect();
            self.settings.recent_folders = paths.iter().skip(1).cloned().collect();
        }
        if std::env::var_os("KUNTUR_SMOKE_WELCOME").is_some() {
            return;
        }
        for (e, path) in self.sessions.iter().zip(&paths) {
            let shell = kuntur_agents::ShellFlavor::from_program(e.value.shell.as_deref());
            // Antes de los comandos de -Commands (a los 2,5 s), con el shell ya listo.
            e.value
                .view
                .read(cx)
                .send_line(crate::welcome::cd_line(path, shell), Duration::from_millis(2_000));
        }
    }
}

//! Recarga automática: un contador de cambios que sube con cada archivo modificado en la carpeta, y
//! las páginas abiertas que esperan (por *Server-Sent Events*) a que suba.

use std::path::{Component, Path};
use std::sync::atomic::Ordering;
use std::sync::{Arc, Condvar, Mutex, PoisonError};
use std::time::{Duration, Instant};

use notify::{EventKind, RecommendedWatcher, RecursiveMode, Watcher};

use crate::Shared;

/// Ruta de los avisos de recarga (no choca con archivos: los ocultos no se sirven, y esta tampoco
/// existe en disco).
pub(crate) const RELOAD_PATH: &str = "/__kuntur/reload";

/// Guion que se agrega a cada página HTML.
pub(crate) const RELOAD_SCRIPT: &str = "<script>(()=>{const s=new EventSource('/__kuntur/reload');\
s.onmessage=()=>location.reload();})();</script>";

/// Tras un cambio, espera esto sin cambios nuevos antes de avisar: guardar varios archivos a la
/// vez (o un editor que escribe un temporal y lo renombra) da una sola recarga.
const QUIET: Duration = Duration::from_millis(150);

/// Cada cuánto se manda un latido a las páginas: así se nota cuando una se cerró.
const PING: Duration = Duration::from_secs(15);

#[derive(Debug, Default)]
pub(crate) struct Reload {
    generation: Mutex<u64>,
    changed: Condvar,
}

/// Qué pasó mientras se esperaba.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Wait {
    Changed,
    Timeout,
    Stopped,
}

impl Reload {
    pub(crate) fn current(&self) -> u64 {
        *self.generation.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub(crate) fn bump(&self) {
        *self.generation.lock().unwrap_or_else(PoisonError::into_inner) += 1;
        self.changed.notify_all();
    }

    /// Despierta a todos (al detener el servidor).
    pub(crate) fn wake_all(&self) {
        self.changed.notify_all();
    }

    /// Espera a que el contador pase de `seen` (y luego `QUIET` sin cambios), o `PING`.
    pub(crate) fn wait(&self, shared: &Shared, seen: u64) -> Wait {
        let deadline = Instant::now() + PING;
        let mut generation = self.generation.lock().unwrap_or_else(PoisonError::into_inner);
        while *generation == seen {
            if shared.stop.load(Ordering::SeqCst) {
                return Wait::Stopped;
            }
            let left = deadline.saturating_duration_since(Instant::now());
            if left.is_zero() {
                return Wait::Timeout;
            }
            generation = self
                .changed
                .wait_timeout(generation, left)
                .unwrap_or_else(PoisonError::into_inner)
                .0;
        }
        // Hubo un cambio: esperar a que se calme.
        loop {
            let last = *generation;
            generation = self
                .changed
                .wait_timeout(generation, QUIET)
                .unwrap_or_else(PoisonError::into_inner)
                .0;
            if *generation == last || shared.stop.load(Ordering::SeqCst) {
                return Wait::Changed;
            }
        }
    }
}

/// ¿Un cambio en esta ruta debe recargar? No los de carpetas de herramientas, que cambian todo el
/// tiempo sin que cambie la página.
fn relevant(path: &Path) -> bool {
    !path.components().any(|c| {
        matches!(c, Component::Normal(name)
            if matches!(name.to_str(), Some(".git" | "node_modules" | "target" | ".vs" | ".idea")))
    })
}

/// Vigila `root` (con subcarpetas) y sube el contador con cada cambio.
pub(crate) fn watch(root: &Path, shared: Arc<Shared>) -> notify::Result<RecommendedWatcher> {
    let mut watcher = notify::recommended_watcher(move |res: notify::Result<notify::Event>| {
        let Ok(ev) = res else {
            return;
        };
        if matches!(ev.kind, EventKind::Access(_)) {
            return;
        }
        if ev.paths.iter().any(|p| relevant(p)) {
            shared.reload.bump();
        }
    })?;
    watcher.watch(root, RecursiveMode::Recursive)?;
    Ok(watcher)
}

/// Agrega el guion de recarga antes del último `</body>` (o al final si no hay).
pub(crate) fn inject(html: &str) -> String {
    let lower = html.to_ascii_lowercase();
    match lower.rfind("</body") {
        Some(at) => format!("{}{RELOAD_SCRIPT}{}", &html[..at], &html[at..]),
        None => format!("{html}{RELOAD_SCRIPT}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn inyecta_antes_de_body() {
        assert_eq!(
            inject("<html><BODY>x</BODY></html>"),
            format!("<html><BODY>x{RELOAD_SCRIPT}</BODY></html>")
        );
        assert_eq!(inject("<p>x</p>"), format!("<p>x</p>{RELOAD_SCRIPT}"));
        // Con tildes antes (el índice de minúsculas ASCII coincide con el original).
        assert!(inject("<p>año</p></body>").starts_with("<p>año</p><script>"));
    }

    #[test]
    fn ignora_carpetas_de_herramientas() {
        assert!(relevant(Path::new(r"C:\web\css\a.css")));
        assert!(!relevant(Path::new(r"C:\web\.git\index")));
        assert!(!relevant(Path::new(r"C:\web\node_modules\x\y.js")));
    }
}

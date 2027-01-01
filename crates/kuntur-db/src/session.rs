//! Lo común a los servidores: correr en tokio con límites de tiempo y cancelación.

use std::time::{Duration, Instant};

use crate::{Cancel, DbError, QUERY_TIMEOUT};

/// Tiempo máximo para conectar y entrar.
pub(crate) const CONNECT_TIMEOUT: Duration = Duration::from_secs(10);
/// Cada cuánto se mira si se canceló.
pub(crate) const CANCEL_POLL: Duration = Duration::from_millis(50);

/// Corre `work` en este hilo, con su propio tokio.
pub(crate) fn block_on<T>(work: impl Future<Output = Result<T, DbError>>) -> Result<T, DbError> {
    tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()?
        .block_on(work)
}

/// Como [`block_on`], para las lecturas cortas del catálogo.
pub(crate) fn block_on_catalog<T>(work: impl Future<Output = Result<T, DbError>>) -> Result<T, DbError> {
    block_on(async {
        tokio::time::timeout(QUERY_TIMEOUT, work)
            .await
            .map_err(|_| DbError::Timeout(QUERY_TIMEOUT))?
    })
}

/// Espera a `attempt` como mucho [`CONNECT_TIMEOUT`], o hasta que se cancele.
pub(crate) async fn connecting<T>(
    server: String,
    cancel: &Cancel,
    attempt: impl Future<Output = Result<T, DbError>>,
) -> Result<T, DbError> {
    tokio::select! {
        result = attempt => result,
        stopped = interruption(cancel, CONNECT_TIMEOUT) => Err(match stopped {
            DbError::Timeout(_) => DbError::Connect { server, source: std::io::ErrorKind::TimedOut.into() },
            other => other,
        }),
    }
}

/// Termina cuando se cancela o pasa `limit`, y dice cuál de las dos.
pub(crate) async fn interruption(cancel: &Cancel, limit: Duration) -> DbError {
    let started = Instant::now();
    loop {
        if cancel.is_cancelled() {
            return DbError::Cancelled;
        }
        if started.elapsed() >= limit {
            return DbError::Timeout(limit);
        }
        tokio::time::sleep(CANCEL_POLL).await;
    }
}

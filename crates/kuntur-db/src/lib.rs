//! Bases de datos para el apartado "Bases de datos" de Kuntur: SQLite, SQL Server, PostgreSQL y
//! MySQL / MariaDB.
//!
//! Todas las funciones bloquean: la app las llama fuera del hilo de la interfaz. Cada operación abre
//! su conexión y la cierra al terminar: no queda nada abierto sin usarse, y lo propio de una sesión
//! (tablas temporales, `SET`, una transacción sin `COMMIT`) no pasa de una ejecución a la siguiente.
//!
//! Con [`Access::ReadOnly`] se impide escribir:
//! - SQLite: el archivo se abre en solo lectura y solo corren sentencias de lectura.
//! - PostgreSQL y MySQL: una sola sentencia de consulta en una transacción de solo lectura.
//! - SQL Server: no tiene un modo así por sesión. Se rechaza lo que no sea una consulta (ver
//!   [`guard`]) y lo demás corre en una transacción que siempre se deshace.
//!
//! Lo único que lo garantiza del todo es un usuario del servidor sin permiso de escritura.

pub mod address;
pub mod guard;
mod mysql;
mod postgres;
mod session;
mod sqlite;
mod sqlserver;

use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

pub use address::ServerAddress;

/// Filas que se leen como mucho de una consulta.
pub const MAX_ROWS: usize = 1_000;
/// Caracteres que se guardan de una celda.
const MAX_CELL_CHARS: usize = 20_000;
/// Bytes que se muestran de un valor binario.
const MAX_BLOB_BYTES: usize = 32;
/// Tiempo máximo de una consulta.
pub const QUERY_TIMEOUT: Duration = Duration::from_secs(30);
/// Tiempo máximo cuando puede escribir: crear un índice o cargar datos tarda más.
pub const WRITE_TIMEOUT: Duration = Duration::from_mins(10);

/// Aviso para detener una consulta en curso; las copias comparten el mismo aviso.
#[derive(Clone, Debug, Default)]
pub struct Cancel(Arc<AtomicBool>);

impl Cancel {
    pub fn cancel(&self) {
        // Solo es una señal: no protege otros datos.
        self.0.store(true, Ordering::Relaxed);
    }

    pub fn is_cancelled(&self) -> bool {
        self.0.load(Ordering::Relaxed)
    }
}

/// Por qué falló una operación (el texto se muestra tal cual).
#[derive(Debug, thiserror::Error)]
pub enum DbError {
    #[error("Solo lectura: «{0}» no está permitido")]
    NotReadOnly(String),
    #[error("Escribe una consulta")]
    Empty,
    #[error("Ejecuta una sola consulta a la vez")]
    Multiple,
    #[error("La consulta tardó más de {} s y se detuvo", .0.as_secs())]
    Timeout(Duration),
    #[error("Consulta cancelada")]
    Cancelled,
    #[error("La transacción quedó abierta y se deshizo: termina con COMMIT")]
    OpenTransaction,
    #[error("El servidor no ofrece cifrado")]
    NoEncryption,
    #[error("No se pudo conectar con {server}: {source}")]
    Connect { server: String, source: std::io::Error },
    #[error("{0}")]
    Sqlite(#[from] rusqlite::Error),
    #[error("{0}")]
    SqlServer(#[from] tiberius::error::Error),
    #[error("{}", postgres::error_text(.0))]
    Postgres(#[from] tokio_postgres::Error),
    #[error("{}", mysql::error_text(.0))]
    MySql(#[from] mysql_async::Error),
    #[error("{0}")]
    Io(#[from] std::io::Error),
}

impl DbError {
    /// El servidor rechazó el usuario o la contraseña.
    pub fn is_login_failed(&self) -> bool {
        match self {
            Self::SqlServer(tiberius::error::Error::Server(e)) => e.code() == 18456,
            Self::Postgres(e) => e.code().is_some_and(|c| matches!(c.code(), "28P01" | "28000")),
            Self::MySql(e) => mysql::is_login_failed(e),
            _ => false,
        }
    }
}

/// Qué se permite en una conexión.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Access {
    ReadOnly,
    ReadWrite,
}

impl Access {
    fn timeout(self) -> Duration {
        match self {
            Self::ReadOnly => QUERY_TIMEOUT,
            Self::ReadWrite => WRITE_TIMEOUT,
        }
    }
}

/// Motor de un servidor.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ServerEngine {
    SqlServer,
    Postgres,
    MySql,
}

/// Cómo se entra al servidor.
#[derive(Clone, PartialEq, Eq)]
pub enum Login {
    /// El usuario de Windows que abrió Kuntur (solo SQL Server).
    Windows,
    Password {
        user: String,
        password: String,
    },
}

/// Sin la contraseña: un `Debug` derivado la imprimiría en un log.
impl std::fmt::Debug for Login {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Windows => f.write_str("Windows"),
            Self::Password { user, .. } => f.debug_struct("Password").field("user", user).finish_non_exhaustive(),
        }
    }
}

/// Un servidor y su base.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ServerTarget {
    pub engine: ServerEngine,
    pub address: ServerAddress,
    /// `None` = la base predeterminada del usuario.
    pub database: Option<String>,
    pub login: Login,
    /// Aceptar el certificado del servidor sin comprobarlo (el de fábrica viene sin firmar).
    pub trust_certificate: bool,
    /// PostgreSQL y MySQL: conectar sin cifrar si el servidor no ofrece cifrado.
    pub allow_plaintext: bool,
}

/// A qué conectarse.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Target {
    Sqlite(PathBuf),
    Server(ServerTarget),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ObjectKind {
    Table,
    View,
}

/// Tabla o vista.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Object {
    /// Esquema (`dbo`, `public`) o, en MySQL sin base elegida, la base. SQLite no tiene.
    pub schema: Option<String>,
    pub name: String,
    pub kind: ObjectKind,
}

impl Object {
    /// "ventas" o "dbo.ventas".
    pub fn label(&self) -> String {
        match &self.schema {
            Some(s) => format!("{s}.{}", self.name),
            None => self.name.clone(),
        }
    }
}

/// Consulta con las primeras `limit` filas de una tabla.
pub fn preview_sql(target: &Target, object: &Object, limit: usize) -> String {
    let engine = match target {
        Target::Sqlite(_) => None,
        Target::Server(server) => Some(server.engine),
    };
    let quote = |name: &str| match engine {
        Some(ServerEngine::SqlServer) => format!("[{}]", name.replace(']', "]]")),
        Some(ServerEngine::MySql) => format!("`{}`", name.replace('`', "``")),
        Some(ServerEngine::Postgres) | None => format!("\"{}\"", name.replace('"', "\"\"")),
    };
    let table = match &object.schema {
        Some(schema) => format!("{}.{}", quote(schema), quote(&object.name)),
        None => quote(&object.name),
    };
    match engine {
        Some(ServerEngine::SqlServer) => format!("SELECT TOP ({limit}) * FROM {table}"),
        _ => format!("SELECT * FROM {table} LIMIT {limit}"),
    }
}

/// Columna de una tabla o vista.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Column {
    pub name: String,
    pub type_name: String,
    pub nullable: bool,
    pub primary_key: bool,
}

/// Resultado de una consulta.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Grid {
    pub columns: Vec<String>,
    /// `None` = NULL.
    pub rows: Vec<Vec<Option<String>>>,
    /// Filas insertadas, cambiadas o borradas; `None` si no hubo escrituras que contar.
    pub affected: Option<u64>,
    /// Había más filas que [`MAX_ROWS`].
    pub truncated: bool,
    pub elapsed: Duration,
}

impl Grid {
    /// Empieza otro resultado: se muestra el último.
    fn start(&mut self, columns: Vec<String>) {
        self.columns = columns;
        self.rows.clear();
        self.truncated = false;
    }

    /// Guarda la fila si cabe; `false` si ya se llegó a [`MAX_ROWS`].
    fn push(&mut self, row: impl FnOnce() -> Vec<Option<String>>) -> bool {
        self.truncated = self.rows.len() >= MAX_ROWS;
        if !self.truncated {
            self.rows.push(row());
        }
        !self.truncated
    }

    fn add_affected(&mut self, rows: u64) {
        *self.affected.get_or_insert(0) += rows;
    }
}

/// Tablas y vistas, por nombre.
pub fn objects(target: &Target) -> Result<Vec<Object>, DbError> {
    match target {
        Target::Sqlite(path) => sqlite::objects(path),
        Target::Server(server) => match server.engine {
            ServerEngine::SqlServer => sqlserver::objects(server),
            ServerEngine::Postgres => postgres::objects(server),
            ServerEngine::MySql => mysql::objects(server),
        },
    }
}

/// Columnas de una tabla o vista, en su orden.
pub fn columns(target: &Target, object: &Object) -> Result<Vec<Column>, DbError> {
    match target {
        Target::Sqlite(path) => sqlite::columns(path, object),
        Target::Server(server) => match server.engine {
            ServerEngine::SqlServer => sqlserver::columns(server, object),
            ServerEngine::Postgres => postgres::columns(server, object),
            ServerEngine::MySql => mysql::columns(server, object),
        },
    }
}

/// Ejecuta `sql`; `cancel` lo detiene. Con [`Access::ReadWrite`] pueden ser varias sentencias: se
/// devuelve el último resultado y el total de filas afectadas.
pub fn run(target: &Target, sql: &str, access: Access, cancel: &Cancel) -> Result<Grid, DbError> {
    if sql.trim().is_empty() {
        return Err(DbError::Empty);
    }
    match target {
        Target::Sqlite(path) => sqlite::run(path, sql, access, access.timeout(), cancel),
        Target::Server(server) => match server.engine {
            ServerEngine::SqlServer => sqlserver::run(server, sql, access, cancel),
            ServerEngine::Postgres => postgres::run(server, sql, access, cancel),
            ServerEngine::MySql => mysql::run(server, sql, access, cancel),
        },
    }
}

/// Texto de una celda, recortado si es enorme.
fn cell_text(text: &str) -> String {
    match text.char_indices().nth(MAX_CELL_CHARS) {
        Some((end, _)) => format!("{}…", &text[..end]),
        None => text.to_string(),
    }
}

/// "0x48656C…" con el tamaño si no cabe entero.
fn blob_text(bytes: &[u8]) -> String {
    use std::fmt::Write as _;
    let mut out = String::from("0x");
    for b in bytes.iter().take(MAX_BLOB_BYTES) {
        let _ = write!(out, "{b:02X}"); // escribir en un String no falla
    }
    if bytes.len() > MAX_BLOB_BYTES {
        let _ = write!(out, "… ({} bytes)", bytes.len());
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn object(schema: Option<&str>, name: &str) -> Object {
        Object {
            schema: schema.map(Into::into),
            name: name.into(),
            kind: ObjectKind::Table,
        }
    }

    fn server(engine: ServerEngine) -> Target {
        Target::Server(ServerTarget {
            engine,
            address: "srv".parse().unwrap(),
            database: None,
            login: Login::Windows,
            trust_certificate: false,
            allow_plaintext: false,
        })
    }

    #[test]
    fn la_consulta_previa_escapa_los_nombres() {
        let sqlite = Target::Sqlite("x.db".into());
        assert_eq!(
            preview_sql(&sqlite, &object(None, "mis \"ventas\""), 5),
            "SELECT * FROM \"mis \"\"ventas\"\"\" LIMIT 5"
        );
        assert_eq!(
            preview_sql(
                &server(ServerEngine::SqlServer),
                &object(Some("dbo"), "x]; DROP TABLE y--"),
                5
            ),
            "SELECT TOP (5) * FROM [dbo].[x]]; DROP TABLE y--]"
        );
        assert_eq!(
            preview_sql(&server(ServerEngine::MySql), &object(None, "a`b"), 5),
            "SELECT * FROM `a``b` LIMIT 5"
        );
        assert_eq!(
            preview_sql(&server(ServerEngine::Postgres), &object(Some("public"), "t"), 5),
            "SELECT * FROM \"public\".\"t\" LIMIT 5"
        );
    }

    #[test]
    fn la_contrasena_no_sale_en_debug() {
        let login = Login::Password {
            user: "sa".into(),
            password: "secreta".into(),
        };
        assert!(!format!("{login:?}").contains("secreta"));
    }

    #[test]
    fn celdas_enormes_y_binarias() {
        assert_eq!(cell_text("ñandú"), "ñandú");
        assert_eq!(
            cell_text(&"ñ".repeat(MAX_CELL_CHARS + 1)).chars().count(),
            MAX_CELL_CHARS + 1
        );
        assert_eq!(blob_text(&[0x0a, 0xff]), "0x0AFF");
        assert!(blob_text(&[0; 100]).ends_with("… (100 bytes)"));
    }

    /// Servidor de prueba de las variables `KUNTUR_TEST_PG*` o `KUNTUR_TEST_MYSQL*`.
    fn real(engine: ServerEngine, prefix: &str) -> ServerTarget {
        let var = |name: &str| std::env::var(format!("{prefix}{name}")).unwrap();
        ServerTarget {
            engine,
            address: var("").parse().unwrap(),
            database: Some(var("_BASE")),
            login: Login::Password {
                user: var("_USUARIO"),
                password: var("_CLAVE"),
            },
            trust_certificate: true,
            allow_plaintext: false,
        }
    }

    /// Casos que solo se ven con un servidor: `sleep` duerme 30 s y `sleeping` cuenta quién duerme.
    fn hard_cases(server: &ServerTarget, sleep: &str, sleeping: &str) {
        let target = Target::Server(server.clone());
        let read = |sql: &str| run(&target, sql, Access::ReadOnly, &Cancel::default());

        let Login::Password { user, .. } = &server.login else {
            panic!("la prueba entra con usuario y clave");
        };
        for user in ["nadie", user] {
            let wrong = ServerTarget {
                login: Login::Password {
                    user: user.into(),
                    password: "mala".into(),
                },
                ..server.clone()
            };
            let error = objects(&Target::Server(wrong)).unwrap_err();
            assert!(error.is_login_failed(), "{user}: {error}");
        }

        let strict = ServerTarget {
            trust_certificate: false,
            ..server.clone()
        };
        let error = objects(&Target::Server(strict)).unwrap_err();
        assert!(
            !error.is_login_failed(),
            "el certificado se rechaza antes de enviar la clave: {error}"
        );

        let many = "WITH RECURSIVE n(i) AS (SELECT 1 UNION ALL SELECT i + 1 FROM n WHERE i < 1001) SELECT i FROM n";
        for access in [Access::ReadOnly, Access::ReadWrite] {
            let grid = run(&target, many, access, &Cancel::default()).unwrap();
            assert_eq!((grid.rows.len(), grid.truncated), (MAX_ROWS, true));
        }

        let cancel = Cancel::default();
        let started = std::time::Instant::now();
        std::thread::scope(|scope| {
            let query = scope.spawn(|| run(&target, sleep, Access::ReadWrite, &cancel));
            std::thread::sleep(Duration::from_secs(1));
            assert_eq!(read(sleeping).unwrap().rows[0][0].as_deref(), Some("1"));
            cancel.cancel();
            assert!(matches!(query.join().unwrap(), Err(DbError::Cancelled)));
        });
        std::thread::sleep(Duration::from_millis(500));
        assert!(started.elapsed() < Duration::from_secs(10));
        assert_eq!(
            read(sleeping).unwrap().rows[0][0].as_deref(),
            Some("0"),
            "sigue en el servidor"
        );

        let error = run(
            &target,
            "SELECT * FROM no_existe",
            Access::ReadWrite,
            &Cancel::default(),
        )
        .unwrap_err();
        assert!(error.to_string().contains("no_existe"), "{error}");
    }

    #[test]
    #[ignore = "necesita un PostgreSQL con cifrado"]
    fn casos_dificiles_postgres() {
        hard_cases(
            &real(ServerEngine::Postgres, "KUNTUR_TEST_PG"),
            "SELECT pg_sleep(30)",
            "SELECT count(*) FROM pg_stat_activity WHERE state = 'active' AND query = 'SELECT pg_sleep(30)'",
        );
    }

    #[test]
    #[ignore = "necesita un MySQL o MariaDB con cifrado"]
    fn casos_dificiles_mysql() {
        hard_cases(
            &real(ServerEngine::MySql, "KUNTUR_TEST_MYSQL"),
            "SELECT SLEEP(30)",
            "SELECT count(*) FROM information_schema.processlist WHERE info = 'SELECT SLEEP(30)'",
        );
    }
}

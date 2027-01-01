//! MySQL y MariaDB, con `mysql_async`. Cada operación abre su conexión y la cierra.

use std::time::Instant;

use mysql_async::consts::StatusFlags;
use mysql_async::prelude::Queryable as _;
use mysql_async::{Conn, DriverError, Error, OptsBuilder, SslOpts, Value};

use crate::session::{CONNECT_TIMEOUT, block_on, block_on_catalog, connecting, interruption};
use crate::{
    Access, Cancel, Column, DbError, Grid, Login, Object, ObjectKind, ServerTarget, blob_text, cell_text, guard,
};

const PORT: u16 = 3306;
/// Con qué puede empezar una consulta de solo lectura.
const READS: [&str; 8] = [
    "SELECT", "WITH", "SHOW", "DESCRIBE", "DESC", "EXPLAIN", "TABLE", "VALUES",
];

/// Sin base elegida se ven las de todas las bases del usuario.
const OBJECTS: &str = "SELECT IF(DATABASE() IS NULL, table_schema, NULL), table_name, table_type = 'VIEW' \
     FROM information_schema.tables \
     WHERE table_schema = DATABASE() OR (DATABASE() IS NULL AND table_schema NOT IN \
     ('information_schema', 'mysql', 'performance_schema', 'sys')) ORDER BY table_schema, table_name";

const COLUMNS: &str = "SELECT column_name, column_type, is_nullable = 'YES', column_key = 'PRI' \
     FROM information_schema.columns \
     WHERE table_schema = COALESCE(?, DATABASE()) AND table_name = ? ORDER BY ordinal_position";

/// ¿Rechazó el servidor el usuario o la contraseña?
pub(crate) fn is_login_failed(error: &Error) -> bool {
    match error {
        Error::Server(e) => e.code == 1045,
        Error::Driver(e) => matches!(e, DriverError::UnknownAuthPlugin { .. }),
        _ => false,
    }
}

pub(crate) fn error_text(error: &Error) -> String {
    match error {
        Error::Server(e) => e.message.clone(),
        // MariaDB en Windows responde así a un usuario que no existe.
        Error::Driver(DriverError::UnknownAuthPlugin { name }) => {
            format!("No se pudo entrar: revisa el usuario (el servidor pidió «{name}», que Kuntur no admite)")
        }
        other => other.to_string(),
    }
}

fn options(target: &ServerTarget, encrypted: bool) -> OptsBuilder {
    let (user, password) = match &target.login {
        Login::Windows => (None, None),
        Login::Password { user, password } => (Some(user.as_str()), Some(password.as_str())),
    };
    let tls = SslOpts::default()
        .with_danger_accept_invalid_certs(target.trust_certificate)
        .with_danger_skip_domain_validation(target.trust_certificate);
    OptsBuilder::default()
        .ip_or_hostname(target.address.host.as_str())
        .tcp_port(target.address.port_or(PORT))
        .user(user)
        .pass(password)
        .db_name(target.database.as_deref())
        .prefer_socket(false)
        .stmt_cache_size(0)
        .ssl_opts(encrypted.then_some(tls))
}

async fn connect(target: &ServerTarget, cancel: &Cancel) -> Result<Conn, DbError> {
    let attempt = async {
        match Conn::new(options(target, true)).await {
            Err(Error::Driver(DriverError::NoClientSslFlagFromServer)) if target.allow_plaintext => {
                Ok(Conn::new(options(target, false)).await?)
            }
            Err(Error::Driver(DriverError::NoClientSslFlagFromServer)) => Err(DbError::NoEncryption),
            other => Ok(other?),
        }
    };
    connecting(target.address.to_string(), cancel, attempt).await
}

pub(crate) fn objects(target: &ServerTarget) -> Result<Vec<Object>, DbError> {
    block_on_catalog(async {
        let mut conn = connect(target, &Cancel::default()).await?;
        let rows: Vec<(Option<String>, String, bool)> = conn.query(OBJECTS).await?;
        Ok(rows
            .into_iter()
            .map(|(schema, name, view)| Object {
                schema,
                name,
                kind: if view { ObjectKind::View } else { ObjectKind::Table },
            })
            .collect())
    })
}

pub(crate) fn columns(target: &ServerTarget, object: &Object) -> Result<Vec<Column>, DbError> {
    block_on_catalog(async {
        let mut conn = connect(target, &Cancel::default()).await?;
        let rows: Vec<(String, String, bool, bool)> =
            conn.exec(COLUMNS, (object.schema.clone(), object.name.clone())).await?;
        Ok(rows
            .into_iter()
            .map(|(name, type_name, nullable, primary_key)| Column {
                name,
                type_name,
                nullable,
                primary_key,
            })
            .collect())
    })
}

/// Lo que MySQL deja escribir aun en una transacción de solo lectura: archivos del servidor y
/// opciones globales. `/*! … */` es un comentario que MySQL sí ejecuta.
fn check_read_only(sql: &str) -> Result<(), DbError> {
    let word = guard::first_word(sql).ok_or(DbError::Empty)?;
    if !READS.contains(&word.as_str()) {
        return Err(DbError::NotReadOnly(word));
    }
    let upper = sql.to_uppercase();
    match ["OUTFILE", "DUMPFILE", "/*!", "/*M!"]
        .into_iter()
        .find(|t| upper.contains(t))
    {
        Some(found) => Err(DbError::NotReadOnly(found.into())),
        None => Ok(()),
    }
}

pub(crate) fn run(target: &ServerTarget, sql: &str, access: Access, cancel: &Cancel) -> Result<Grid, DbError> {
    if access == Access::ReadOnly {
        check_read_only(sql)?;
    }
    block_on(async {
        let mut conn = connect(target, cancel).await?;
        let id = conn.id();
        let started = Instant::now();
        let result = tokio::select! {
            result = execute(&mut conn, sql, access) => result,
            stopped = interruption(cancel, access.timeout()) => Err(stopped),
        };
        if matches!(result, Err(DbError::Cancelled | DbError::Timeout(_))) {
            // Cerrar la conexión no detiene la sentencia en el servidor: se pide desde otra.
            let kill = async {
                let mut other = connect(target, &Cancel::default()).await?;
                Ok::<_, DbError>(other.query_drop(format!("KILL {id}")).await?)
            };
            let _ = tokio::time::timeout(CONNECT_TIMEOUT, kill).await;
        }
        let mut grid = result?;
        grid.elapsed = started.elapsed();
        Ok(grid)
    })
}

async fn execute(conn: &mut Conn, sql: &str, access: Access) -> Result<Grid, DbError> {
    if access == Access::ReadOnly {
        conn.query_drop("SET SESSION TRANSACTION READ ONLY").await?;
        // Preparar solo admite una sentencia: nada puede quitar el modo y escribir después.
        let statement = conn.prep(sql).await?;
        conn.close(statement).await?;
    }
    let may_stop = access == Access::ReadOnly || guard::is_single_query(sql);
    let mut grid = Grid::default();
    let mut result = conn.query_iter(sql).await?;
    loop {
        let columns: Vec<String> = result.columns_ref().iter().map(|c| c.name_str().into_owned()).collect();
        if columns.is_empty() {
            // Sin filas: el total está disponible antes de pasar a la sentencia siguiente.
            grid.add_affected(result.affected_rows());
        } else {
            grid.start(columns);
        }
        while let Some(row) = result.next().await? {
            if !grid.push(|| row.unwrap_raw().into_iter().map(|v| v.and_then(value_text)).collect()) && may_stop {
                return Ok(grid);
            }
        }
        if result.is_empty() {
            break;
        }
    }
    drop(result);
    let open = conn
        .last_ok_packet()
        .is_some_and(|ok| ok.status_flags().contains(StatusFlags::SERVER_STATUS_IN_TRANS));
    if access == Access::ReadWrite && open {
        return Err(DbError::OpenTransaction);
    }
    Ok(grid)
}

/// En el protocolo de texto todo llega como bytes; lo que no es texto se muestra en hexadecimal.
fn value_text(value: Value) -> Option<String> {
    match value {
        Value::NULL => None,
        Value::Bytes(bytes) => Some(match std::str::from_utf8(&bytes) {
            Ok(text) if !text.contains('\0') => cell_text(text),
            _ => blob_text(&bytes),
        }),
        other => Some(other.as_sql(true)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ServerEngine;

    fn target(address: &str) -> ServerTarget {
        ServerTarget {
            engine: ServerEngine::MySql,
            address: address.parse().unwrap(),
            database: std::env::var("KUNTUR_TEST_MYSQL_BASE").ok(),
            login: Login::Password {
                user: std::env::var("KUNTUR_TEST_MYSQL_USUARIO").unwrap_or_else(|_| "nadie".into()),
                password: std::env::var("KUNTUR_TEST_MYSQL_CLAVE").unwrap_or_default(),
            },
            trust_certificate: true,
            allow_plaintext: true,
        }
    }

    #[test]
    fn filtro_de_solo_lectura() {
        assert!(check_read_only("SELECT 1").is_ok());
        for sql in [
            "SET GLOBAL x = 1",
            "SELECT 1 INTO OUTFILE 'x'",
            "SELECT 1 /*!50000 INTO DUMPFILE 'x' */",
        ] {
            assert!(matches!(check_read_only(sql), Err(DbError::NotReadOnly(_))), "{sql}");
        }
    }

    #[test]
    fn texto_y_binario() {
        assert_eq!(value_text(Value::Bytes("ñ".into())).as_deref(), Some("ñ"));
        assert_eq!(value_text(Value::Bytes(vec![0xff, 1])).as_deref(), Some("0xFF01"));
        assert_eq!(value_text(Value::NULL), None);
    }

    #[test]
    fn un_servidor_apagado_da_error() {
        let port = std::net::TcpListener::bind("127.0.0.1:0")
            .and_then(|l| l.local_addr())
            .unwrap()
            .port();
        assert!(objects(&target(&format!("127.0.0.1,{port}"))).is_err());
    }

    /// Contra un servidor de prueba: `KUNTUR_TEST_MYSQL=servidor` y usuario, clave y base.
    #[test]
    #[ignore = "necesita un MySQL o MariaDB"]
    fn servidor_real() {
        let target = target(&std::env::var("KUNTUR_TEST_MYSQL").unwrap());
        let run = |sql: &str, access| run(&target, sql, access, &Cancel::default());
        let grid = run(
            "CREATE TABLE kuntur_prueba (id int PRIMARY KEY, t text); INSERT INTO kuntur_prueba VALUES (1, 'ñ'), (2, NULL); SELECT * FROM kuntur_prueba ORDER BY id",
            Access::ReadWrite,
        )
        .unwrap();
        assert_eq!(grid.affected, Some(2));
        assert_eq!(grid.rows[0], [Some("1".to_string()), Some("ñ".to_string())]);
        assert_eq!(grid.rows[1][1], None);
        assert!(run("SELECT 1; DROP TABLE kuntur_prueba", Access::ReadOnly).is_err());
        assert!(matches!(
            run("BEGIN; DELETE FROM kuntur_prueba", Access::ReadWrite),
            Err(DbError::OpenTransaction)
        ));
        let object = objects(&target)
            .unwrap()
            .into_iter()
            .find(|o| o.name == "kuntur_prueba")
            .unwrap();
        assert!(columns(&target, &object).unwrap()[0].primary_key);
        run("DROP TABLE kuntur_prueba", Access::ReadWrite).unwrap();
    }
}

//! PostgreSQL, con `tokio-postgres`. Cada operación abre su conexión y la cierra.

use std::pin::pin;
use std::time::Instant;

use futures_util::TryStreamExt as _;
use postgres_native_tls::MakeTlsConnector;
use tokio_postgres::config::SslMode;
use tokio_postgres::{Client, Config, Error, SimpleQueryMessage};

use crate::session::{block_on, block_on_catalog, connecting, interruption};
use crate::{Access, Cancel, Column, DbError, Grid, Login, Object, ObjectKind, ServerTarget, cell_text, guard};

const PORT: u16 = 5432;
/// Con qué puede empezar una consulta de solo lectura (`COPY … TO` escribe archivos en el servidor).
const READS: [&str; 6] = ["SELECT", "WITH", "SHOW", "EXPLAIN", "TABLE", "VALUES"];

const OBJECTS: &str = "SELECT n.nspname::text, c.relname::text, c.relkind IN ('v', 'm') \
     FROM pg_class c JOIN pg_namespace n ON n.oid = c.relnamespace \
     WHERE c.relkind IN ('r', 'p', 'f', 'v', 'm') AND NOT c.relispartition \
     AND n.nspname <> 'information_schema' AND n.nspname NOT LIKE 'pg\\_%' ORDER BY 1, 2";

const COLUMNS: &str = "SELECT a.attname::text, format_type(a.atttypid, a.atttypmod), NOT a.attnotnull, \
     EXISTS (SELECT 1 FROM pg_index i WHERE i.indrelid = c.oid AND i.indisprimary AND a.attnum = ANY(i.indkey)) \
     FROM pg_attribute a JOIN pg_class c ON c.oid = a.attrelid JOIN pg_namespace n ON n.oid = c.relnamespace \
     WHERE n.nspname = $1 AND c.relname = $2 AND a.attnum > 0 AND NOT a.attisdropped ORDER BY a.attnum";

/// Mensaje del servidor o, si no es suyo, el error con su causa.
pub(crate) fn error_text(error: &Error) -> String {
    use std::error::Error as _;
    if let Some(db) = error.as_db_error() {
        return match db.hint().or(db.detail()) {
            Some(more) => format!("{} ({more})", db.message()),
            None => db.message().to_string(),
        };
    }
    match error.source() {
        Some(source) => format!("{error}: {source}"),
        None => error.to_string(),
    }
}

/// La conexión y el cifrado, que también hace falta para cancelar.
struct Session {
    client: Client,
    tls: MakeTlsConnector,
}

async fn connect(target: &ServerTarget, cancel: &Cancel) -> Result<Session, DbError> {
    let tls = native_tls::TlsConnector::builder()
        .danger_accept_invalid_certs(target.trust_certificate)
        .danger_accept_invalid_hostnames(target.trust_certificate)
        .build()
        .map_err(std::io::Error::other)?;
    let tls = MakeTlsConnector::new(tls);
    let mut config = Config::new();
    config
        .host(&target.address.host)
        .port(target.address.port_or(PORT))
        .application_name("Kuntur")
        .ssl_mode(if target.allow_plaintext {
            SslMode::Prefer
        } else {
            SslMode::Require
        });
    if let Login::Password { user, password } = &target.login {
        config.user(user).password(password);
    }
    if let Some(database) = &target.database {
        config.dbname(database);
    }
    let attempt = async {
        let (client, connection) = config.connect(tls.clone()).await?;
        // Mueve los datos de la conexión; termina sola al soltar el cliente.
        tokio::spawn(connection);
        Ok(client)
    };
    let client = connecting(target.address.to_string(), cancel, attempt).await?;
    Ok(Session { client, tls })
}

pub(crate) fn objects(target: &ServerTarget) -> Result<Vec<Object>, DbError> {
    block_on_catalog(async {
        let session = connect(target, &Cancel::default()).await?;
        let rows = session.client.query(OBJECTS, &[]).await?;
        rows.iter()
            .map(|row| {
                Ok(Object {
                    schema: Some(row.try_get(0)?),
                    name: row.try_get(1)?,
                    kind: if row.try_get(2)? {
                        ObjectKind::View
                    } else {
                        ObjectKind::Table
                    },
                })
            })
            .collect()
    })
}

pub(crate) fn columns(target: &ServerTarget, object: &Object) -> Result<Vec<Column>, DbError> {
    block_on_catalog(async {
        let session = connect(target, &Cancel::default()).await?;
        let schema = object.schema.as_deref().unwrap_or("public");
        let rows = session.client.query(COLUMNS, &[&schema, &object.name.as_str()]).await?;
        rows.iter()
            .map(|row| {
                Ok(Column {
                    name: row.try_get(0)?,
                    type_name: row.try_get(1)?,
                    nullable: row.try_get(2)?,
                    primary_key: row.try_get(3)?,
                })
            })
            .collect()
    })
}

pub(crate) fn run(target: &ServerTarget, sql: &str, access: Access, cancel: &Cancel) -> Result<Grid, DbError> {
    if access == Access::ReadOnly {
        let word = guard::first_word(sql).ok_or(DbError::Empty)?;
        if !READS.contains(&word.as_str()) {
            return Err(DbError::NotReadOnly(word));
        }
    }
    block_on(async {
        let session = connect(target, cancel).await?;
        let started = Instant::now();
        let result = tokio::select! {
            result = execute(&session.client, sql, access) => result,
            stopped = interruption(cancel, access.timeout()) => Err(stopped),
        };
        if matches!(result, Err(DbError::Cancelled | DbError::Timeout(_))) {
            // Cerrar la conexión no detiene la sentencia en el servidor: hay que pedírselo.
            let stop = session.client.cancel_token();
            let _ = tokio::time::timeout(crate::session::CONNECT_TIMEOUT, stop.cancel_query(session.tls)).await;
        }
        let mut grid = result?;
        grid.elapsed = started.elapsed();
        Ok(grid)
    })
}

async fn execute(client: &Client, sql: &str, access: Access) -> Result<Grid, DbError> {
    if access == Access::ReadOnly {
        client.batch_execute("BEGIN READ ONLY").await?;
        // Preparar solo admite una sentencia: nada puede salir de la transacción y escribir después.
        client.prepare(sql).await?;
    }
    let may_stop = access == Access::ReadOnly || guard::is_single_query(sql);
    let mut grid = Grid::default();
    // En este protocolo los valores ya llegan como texto.
    let mut stream = pin!(client.simple_query_raw(sql).await?);
    let mut returns_rows = false;
    while let Some(message) = stream.try_next().await? {
        match message {
            SimpleQueryMessage::RowDescription(columns) => {
                returns_rows = true;
                grid.start(columns.iter().map(|c| c.name().to_string()).collect());
            }
            SimpleQueryMessage::Row(row) => {
                if !grid.push(|| (0..row.len()).map(|i| row.get(i).map(cell_text)).collect()) && may_stop {
                    return Ok(grid);
                }
            }
            // El total de una consulta son sus filas: no cuenta como escritura.
            SimpleQueryMessage::CommandComplete(_) if returns_rows => returns_rows = false,
            SimpleQueryMessage::CommandComplete(rows) => grid.add_affected(rows),
            _ => {}
        }
    }
    // `SAVEPOINT` solo funciona dentro de una transacción: si funciona, faltó el COMMIT.
    if access == Access::ReadWrite && client.batch_execute("SAVEPOINT kuntur").await.is_ok() {
        return Err(DbError::OpenTransaction);
    }
    Ok(grid)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ServerEngine;

    fn target(address: &str) -> ServerTarget {
        ServerTarget {
            engine: ServerEngine::Postgres,
            address: address.parse().unwrap(),
            database: std::env::var("KUNTUR_TEST_PG_BASE").ok(),
            login: Login::Password {
                user: std::env::var("KUNTUR_TEST_PG_USUARIO").unwrap_or_else(|_| "nadie".into()),
                password: std::env::var("KUNTUR_TEST_PG_CLAVE").unwrap_or_default(),
            },
            trust_certificate: true,
            allow_plaintext: true,
        }
    }

    #[test]
    fn solo_lectura_sin_llegar_a_conectarse() {
        for sql in ["DROP TABLE x", "COPY t TO PROGRAM 'x'", "/* a */ SET x = 1"] {
            let result = run(&target("127.0.0.1,1"), sql, Access::ReadOnly, &Cancel::default());
            assert!(matches!(result, Err(DbError::NotReadOnly(_))), "{sql}");
        }
    }

    #[test]
    fn un_servidor_apagado_da_un_error_con_su_causa() {
        let port = std::net::TcpListener::bind("127.0.0.1:0")
            .and_then(|l| l.local_addr())
            .unwrap()
            .port();
        let error = objects(&target(&format!("127.0.0.1,{port}"))).unwrap_err();
        assert!(error.to_string().contains(": "), "{error}");
    }

    /// Contra un servidor de prueba: `KUNTUR_TEST_PG=servidor` y usuario, clave y base.
    #[test]
    #[ignore = "necesita un PostgreSQL"]
    fn servidor_real() {
        let target = target(&std::env::var("KUNTUR_TEST_PG").unwrap());
        let run = |sql: &str, access| run(&target, sql, access, &Cancel::default());
        let grid = run(
            "CREATE TABLE kuntur_prueba (id int PRIMARY KEY, t text); INSERT INTO kuntur_prueba VALUES (1, 'ñ'), (2, NULL); SELECT * FROM kuntur_prueba ORDER BY id",
            Access::ReadWrite,
        )
        .unwrap();
        assert_eq!(grid.affected, Some(2));
        assert_eq!(grid.rows[0], [Some("1".to_string()), Some("ñ".to_string())]);
        assert_eq!(grid.rows[1][1], None);
        assert!(
            run(
                "WITH d AS (DELETE FROM kuntur_prueba RETURNING 1) SELECT * FROM d",
                Access::ReadOnly
            )
            .is_err()
        );
        assert!(run("SELECT 1; COMMIT; DROP TABLE kuntur_prueba", Access::ReadOnly).is_err());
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

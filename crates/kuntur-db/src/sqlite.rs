//! SQLite: sin permiso de escritura, el archivo se abre en solo lectura. Nunca se crea un archivo.

use std::path::Path;
use std::sync::mpsc::{self, RecvTimeoutError};
use std::time::{Duration, Instant};

use rusqlite::fallible_iterator::FallibleIterator as _;
use rusqlite::types::ValueRef;
use rusqlite::{Batch, Connection, ErrorCode, OpenFlags, Statement};

use crate::session::CANCEL_POLL;
use crate::{Access, Cancel, Column, DbError, Grid, Object, ObjectKind, blob_text, cell_text};

/// Cuánto se espera si otro programa tiene la base ocupada.
const BUSY: Duration = Duration::from_secs(3);

fn open(path: &Path, access: Access) -> Result<Connection, DbError> {
    let mode = match access {
        Access::ReadOnly => OpenFlags::SQLITE_OPEN_READ_ONLY,
        Access::ReadWrite => OpenFlags::SQLITE_OPEN_READ_WRITE,
    };
    let conn = Connection::open_with_flags(path, mode | OpenFlags::SQLITE_OPEN_NO_MUTEX)?;
    conn.busy_timeout(BUSY)?;
    Ok(conn)
}

pub(crate) fn objects(path: &Path) -> Result<Vec<Object>, DbError> {
    let conn = open(path, Access::ReadOnly)?;
    let mut stmt = conn.prepare(
        "SELECT name, type FROM sqlite_master \
         WHERE type IN ('table', 'view') AND name NOT LIKE 'sqlite\\_%' ESCAPE '\\' ORDER BY name COLLATE NOCASE",
    )?;
    let rows = stmt.query_map([], |row| {
        let kind: String = row.get(1)?;
        Ok(Object {
            schema: None,
            name: row.get(0)?,
            kind: if kind == "view" {
                ObjectKind::View
            } else {
                ObjectKind::Table
            },
        })
    })?;
    Ok(rows.collect::<Result<_, _>>()?)
}

pub(crate) fn columns(path: &Path, object: &Object) -> Result<Vec<Column>, DbError> {
    let conn = open(path, Access::ReadOnly)?;
    let mut stmt = conn.prepare("SELECT name, type, \"notnull\", pk FROM pragma_table_info(?1) ORDER BY cid")?;
    let rows = stmt.query_map([&object.name], |row| {
        Ok(Column {
            name: row.get(0)?,
            type_name: row.get(1)?,
            nullable: row.get::<_, i64>(2)? == 0,
            primary_key: row.get::<_, i64>(3)? > 0,
        })
    })?;
    Ok(rows.collect::<Result<_, _>>()?)
}

pub(crate) fn run(path: &Path, sql: &str, access: Access, timeout: Duration, cancel: &Cancel) -> Result<Grid, DbError> {
    let started = Instant::now();
    let conn = open(path, access)?;
    // Un vigilante interrumpe la consulta si se cancela o se pasa de tiempo; al soltar `done`, termina.
    let interrupt = conn.get_interrupt_handle();
    let (done, wait) = mpsc::channel::<()>();
    let stop = cancel.clone();
    let watchdog = std::thread::Builder::new()
        .name("kuntur-sqlite".into())
        .stack_size(64 * 1024)
        .spawn(move || {
            while wait.recv_timeout(CANCEL_POLL) == Err(RecvTimeoutError::Timeout) {
                // Se repite hasta que la consulta termine: una interrupción antes de empezar se pierde.
                if stop.is_cancelled() || started.elapsed() >= timeout {
                    interrupt.interrupt();
                }
            }
        })?;
    let result = match access {
        Access::ReadOnly => read(&conn, sql),
        Access::ReadWrite => script(&conn, sql),
    };
    drop(done);
    // Se espera al vigilante: así nunca interrumpe una conexión ya cerrada. Solo duerme, no falla.
    let _ = watchdog.join();
    match result {
        Ok(mut grid) => {
            grid.elapsed = started.elapsed();
            Ok(grid)
        }
        Err(DbError::Sqlite(e)) if e.sqlite_error_code() == Some(ErrorCode::OperationInterrupted) => {
            Err(if cancel.is_cancelled() {
                DbError::Cancelled
            } else {
                DbError::Timeout(timeout)
            })
        }
        Err(DbError::Sqlite(rusqlite::Error::MultipleStatement)) => Err(DbError::Multiple),
        Err(e) => Err(e),
    }
}

/// Una sola sentencia de lectura.
fn read(conn: &Connection, sql: &str) -> Result<Grid, DbError> {
    let mut stmt = conn.prepare(sql)?;
    if !stmt.readonly() {
        let word = sql.split_whitespace().next().unwrap_or_default();
        return Err(DbError::NotReadOnly(word.to_uppercase()));
    }
    let mut grid = Grid::default();
    collect(&mut stmt, &mut grid)?;
    Ok(grid)
}

/// Una o varias sentencias, en orden; se para en la primera que falle.
fn script(conn: &Connection, sql: &str) -> Result<Grid, DbError> {
    let mut grid = Grid::default();
    let mut batch = Batch::new(conn, sql);
    while let Some(mut stmt) = batch.next()? {
        let (writes, before) = (!stmt.readonly(), conn.total_changes());
        collect(&mut stmt, &mut grid)?;
        if writes {
            grid.add_affected(conn.total_changes().saturating_sub(before));
        }
    }
    if !conn.is_autocommit() {
        return Err(DbError::OpenTransaction);
    }
    Ok(grid)
}

/// Ejecuta la sentencia y guarda sus filas, si devuelve alguna.
fn collect(stmt: &mut Statement<'_>, grid: &mut Grid) -> Result<(), DbError> {
    let columns: Vec<String> = stmt.column_names().map(Into::into).collect();
    let (count, readonly) = (columns.len(), stmt.readonly());
    if count > 0 {
        grid.start(columns);
    }
    let mut rows = stmt.query([])?;
    while let Some(row) = rows.next()? {
        if count == 0 {
            continue;
        }
        let cells: Vec<_> = (0..count)
            .map(|i| row.get_ref(i).map(value_text))
            .collect::<Result<_, _>>()?;
        // Una escritura con `RETURNING` se lee hasta el final.
        if !grid.push(|| cells) && readonly {
            break;
        }
    }
    Ok(())
}

fn value_text(value: ValueRef<'_>) -> Option<String> {
    match value {
        ValueRef::Null => None,
        ValueRef::Integer(i) => Some(i.to_string()),
        ValueRef::Real(r) => Some(r.to_string()),
        ValueRef::Text(t) => Some(cell_text(&String::from_utf8_lossy(t))),
        ValueRef::Blob(b) => Some(blob_text(b)),
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::*;
    use crate::MAX_ROWS;

    /// Base temporal con datos inventados; se borra al terminar.
    struct Demo(PathBuf);

    impl Demo {
        fn new(name: &str) -> Self {
            let path = std::env::temp_dir().join(format!("kuntur-db-{name}-{}.db", std::process::id()));
            let _ = std::fs::remove_file(&path);
            let conn = Connection::open(&path).unwrap();
            conn.execute_batch(
                "CREATE TABLE clientes (id INTEGER PRIMARY KEY, nombre TEXT NOT NULL, saldo REAL, foto BLOB);
                 INSERT INTO clientes VALUES (1, 'Ana', 10.5, x'0AFF'), (2, 'Íñigo', NULL, NULL);
                 CREATE VIEW deudores AS SELECT nombre FROM clientes WHERE saldo > 0;",
            )
            .unwrap();
            Self(path)
        }
    }

    impl Drop for Demo {
        fn drop(&mut self) {
            let _ = std::fs::remove_file(&self.0);
        }
    }

    const LONG: Duration = Duration::from_secs(20);

    fn query(path: &Path, sql: &str, timeout: Duration) -> Result<Grid, DbError> {
        run(path, sql, Access::ReadOnly, timeout, &Cancel::default())
    }

    #[test]
    fn lista_tablas_vistas_y_columnas() {
        let demo = Demo::new("esquema");
        let found = objects(&demo.0).unwrap();
        let names: Vec<_> = found.iter().map(|o| (o.name.as_str(), o.kind)).collect();
        assert_eq!(names, [("clientes", ObjectKind::Table), ("deudores", ObjectKind::View)]);
        let cols = columns(&demo.0, &found[0]).unwrap();
        assert_eq!(cols.len(), 4);
        assert!(cols[0].primary_key);
        assert!(!cols[1].nullable);
        assert_eq!(cols[2].type_name, "REAL");
    }

    #[test]
    fn muestra_cada_clase_de_valor() {
        let demo = Demo::new("valores");
        let grid = query(&demo.0, "SELECT * FROM clientes ORDER BY id", LONG).unwrap();
        assert_eq!(grid.columns, ["id", "nombre", "saldo", "foto"]);
        let text = |s: &str| Some(s.to_string());
        assert_eq!(grid.rows[0], [text("1"), text("Ana"), text("10.5"), text("0x0AFF")]);
        assert_eq!(grid.rows[1], [text("2"), text("Íñigo"), None, None]);
        assert!(!grid.truncated);
    }

    #[test]
    fn no_escribe_ni_crea_archivos() {
        let demo = Demo::new("lectura");
        for sql in ["DELETE FROM clientes", "CREATE TABLE x (a)", "VACUUM"] {
            assert!(
                matches!(query(&demo.0, sql, LONG), Err(DbError::NotReadOnly(_))),
                "{sql}"
            );
        }
        let copy = demo.0.with_extension("copia");
        for sql in ["VACUUM INTO '{}'", "ATTACH '{}' AS otra"] {
            assert!(
                query(&demo.0, &sql.replace("{}", &copy.to_string_lossy()), LONG).is_err(),
                "{sql}"
            );
            assert!(!copy.exists(), "{sql}");
        }
        assert_eq!(
            query(&demo.0, "SELECT count(*) FROM clientes", LONG).unwrap().rows[0][0].as_deref(),
            Some("2")
        );
        let missing = demo.0.with_extension("no-existe");
        assert!(objects(&missing).is_err());
        assert!(!missing.exists());
    }

    #[test]
    fn corta_por_filas_y_por_tiempo() {
        let demo = Demo::new("limites");
        let endless = "WITH RECURSIVE n(i) AS (SELECT 1 UNION ALL SELECT i + 1 FROM n) SELECT";
        let grid = query(&demo.0, &format!("{endless} i FROM n"), LONG).unwrap();
        assert_eq!(grid.rows.len(), MAX_ROWS);
        assert!(grid.truncated);
        let slow = query(
            &demo.0,
            &format!("{endless} count(*) FROM n"),
            Duration::from_millis(200),
        );
        assert!(matches!(slow, Err(DbError::Timeout(_))), "{slow:?}");
    }

    fn write(path: &Path, sql: &str) -> Result<Grid, DbError> {
        run(path, sql, Access::ReadWrite, LONG, &Cancel::default())
    }

    #[test]
    fn crea_tablas_y_cambia_datos() {
        let demo = Demo::new("escritura");
        let grid = write(
            &demo.0,
            "CREATE TABLE notas (id INTEGER PRIMARY KEY, texto TEXT);
             INSERT INTO notas (texto) VALUES ('uno'), ('dos; tres');
             UPDATE notas SET texto = 'UNO' WHERE id = 1;
             -- fin
             SELECT texto FROM notas ORDER BY id;",
        )
        .unwrap();
        assert_eq!(grid.affected, Some(3));
        assert_eq!(grid.rows, [[Some("UNO".to_string())], [Some("dos; tres".to_string())]]);
        assert_eq!(objects(&demo.0).unwrap().len(), 3);
        let read = write(&demo.0, "SELECT 1").unwrap();
        assert_eq!(read.affected, None, "una consulta no cuenta escrituras");
    }

    #[test]
    fn una_transaccion_sin_commit_se_avisa_y_no_queda() {
        let demo = Demo::new("transaccion");
        let open = write(&demo.0, "BEGIN; DELETE FROM clientes");
        assert!(matches!(open, Err(DbError::OpenTransaction)));
        let count = |sql: &str| write(&demo.0, sql).unwrap().rows[0][0].clone();
        assert_eq!(count("SELECT count(*) FROM clientes").as_deref(), Some("2"));
        write(&demo.0, "BEGIN; DELETE FROM clientes; COMMIT").unwrap();
        assert_eq!(count("SELECT count(*) FROM clientes").as_deref(), Some("0"));
    }

    #[test]
    fn escribir_no_crea_un_archivo_que_no_existe() {
        let missing = std::env::temp_dir().join(format!("kuntur-db-falta-{}.db", std::process::id()));
        assert!(write(&missing, "CREATE TABLE a (b)").is_err());
        assert!(!missing.exists());
    }

    #[test]
    fn se_puede_cancelar() {
        let demo = Demo::new("cancelar");
        let cancel = Cancel::default();
        cancel.cancel();
        let endless = "WITH RECURSIVE n(i) AS (SELECT 1 UNION ALL SELECT i + 1 FROM n) SELECT count(*) FROM n";
        assert!(matches!(
            run(&demo.0, endless, Access::ReadOnly, LONG, &cancel),
            Err(DbError::Cancelled)
        ));
    }

    #[test]
    fn una_sola_consulta() {
        let demo = Demo::new("varias");
        assert!(matches!(
            query(&demo.0, "SELECT 1; SELECT 2", LONG),
            Err(DbError::Multiple)
        ));
        assert!(query(&demo.0, "SELECT 1;", LONG).is_ok());
    }
}

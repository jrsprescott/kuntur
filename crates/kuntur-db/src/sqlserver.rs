//! SQL Server, con `tiberius`. Cada operación abre su conexión y la cierra.

use std::time::Instant;

use futures_util::TryStreamExt as _;
use jiff::ToSpan as _;
use jiff::civil::{self, DateTime};
use tiberius::{AuthMethod, Client, ColumnData, Config, EncryptionLevel, QueryItem, SqlBrowser as _};
use tokio::net::TcpStream;
use tokio_util::compat::{Compat, TokioAsyncWriteCompatExt as _};

use crate::session::{block_on, block_on_catalog, connecting, interruption};
use crate::{
    Access, Cancel, Column, DbError, Grid, Login, Object, ObjectKind, ServerTarget, blob_text, cell_text, guard,
};

/// Puerto de la instancia predeterminada.
const PORT: u16 = 1433;

type Connection = Client<Compat<TcpStream>>;

const OBJECTS: &str = "SELECT s.name, o.name, o.type FROM sys.objects o JOIN sys.schemas s ON s.schema_id = o.schema_id \
     WHERE o.type IN ('U', 'V') AND o.is_ms_shipped = 0 ORDER BY s.name, o.name";

const COLUMNS: &str = "SELECT c.name, t.name, CAST(c.max_length AS int), CAST(c.precision AS int), CAST(c.scale AS int), \
     c.is_nullable, CAST(CASE WHEN k.column_id IS NULL THEN 0 ELSE 1 END AS bit) \
     FROM sys.columns c \
     JOIN sys.objects o ON o.object_id = c.object_id \
     JOIN sys.schemas s ON s.schema_id = o.schema_id \
     JOIN sys.types t ON t.user_type_id = c.user_type_id \
     LEFT JOIN sys.indexes i ON i.object_id = c.object_id AND i.is_primary_key = 1 \
     LEFT JOIN sys.index_columns k ON k.object_id = i.object_id AND k.index_id = i.index_id AND k.column_id = c.column_id \
     WHERE s.name = @P1 AND o.name = @P2 ORDER BY c.column_id";

fn config(target: &ServerTarget, access: Access) -> Config {
    let mut config = Config::new();
    config.host(&target.address.host);
    match (&target.address.instance, target.address.port) {
        // Con el puerto escrito no hace falta preguntarle a SQL Server Browser.
        (Some(instance), None) => config.instance_name(instance),
        _ => config.port(target.address.port_or(PORT)),
    }
    if let Some(database) = &target.database {
        config.database(database);
    }
    config.application_name("Kuntur");
    config.readonly(access == Access::ReadOnly);
    config.encryption(EncryptionLevel::Required);
    if target.trust_certificate {
        config.trust_cert();
    }
    config.authentication(match &target.login {
        #[cfg(windows)]
        Login::Windows => AuthMethod::Integrated,
        // Fuera de Windows no hay usuario de Windows: el servidor rechaza la entrada.
        #[cfg(not(windows))]
        Login::Windows => AuthMethod::None,
        Login::Password { user, password } => AuthMethod::sql_server(user, password),
    });
    config
}

async fn connect(target: &ServerTarget, access: Access, cancel: &Cancel) -> Result<Connection, DbError> {
    let attempt = async {
        let config = config(target, access);
        let tcp = if target.address.instance.is_some() && target.address.port.is_none() {
            TcpStream::connect_named(&config).await?
        } else {
            TcpStream::connect(config.get_addr())
                .await
                .map_err(|source| DbError::Connect {
                    server: target.address.to_string(),
                    source,
                })?
        };
        tcp.set_nodelay(true)?;
        // En el montón: es un futuro de 20 KB.
        Ok(Box::pin(Client::connect(config, tcp.compat_write())).await?)
    };
    connecting(target.address.to_string(), cancel, attempt).await
}

pub(crate) fn objects(target: &ServerTarget) -> Result<Vec<Object>, DbError> {
    block_on_catalog(async {
        let mut client = connect(target, Access::ReadOnly, &Cancel::default()).await?;
        let rows = client.simple_query(OBJECTS).await?.into_first_result().await?;
        rows.iter()
            .map(|row| {
                let kind: &str = row.try_get(2)?.unwrap_or_default();
                Ok(Object {
                    schema: row.try_get::<&str, _>(0)?.map(Into::into),
                    name: row.try_get::<&str, _>(1)?.unwrap_or_default().to_string(),
                    kind: if kind.trim() == "V" {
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
        let mut client = connect(target, Access::ReadOnly, &Cancel::default()).await?;
        let schema = object.schema.as_deref().unwrap_or("dbo");
        let rows = client
            .query(COLUMNS, &[&schema, &object.name.as_str()])
            .await?
            .into_first_result()
            .await?;
        rows.iter()
            .map(|row| {
                let int = |i: usize| row.try_get::<i32, _>(i).map(Option::unwrap_or_default);
                let base = row.try_get::<&str, _>(1)?.unwrap_or_default();
                Ok(Column {
                    name: row.try_get::<&str, _>(0)?.unwrap_or_default().to_string(),
                    type_name: type_text(base, int(2)?, int(3)?, int(4)?),
                    nullable: row.try_get(5)?.unwrap_or(true),
                    primary_key: row.try_get(6)?.unwrap_or(false),
                })
            })
            .collect()
    })
}

/// "nvarchar(50)", "varchar(max)", "decimal(10,2)" o el nombre solo.
fn type_text(base: &str, max_length: i32, precision: i32, scale: i32) -> String {
    match base {
        "char" | "varchar" | "binary" | "varbinary" | "nchar" | "nvarchar" if max_length < 0 => format!("{base}(max)"),
        "char" | "varchar" | "binary" | "varbinary" => format!("{base}({max_length})"),
        // Largo en bytes: dos por carácter.
        "nchar" | "nvarchar" => format!("{base}({})", max_length / 2),
        "decimal" | "numeric" => format!("{base}({precision},{scale})"),
        _ => base.to_string(),
    }
}

pub(crate) fn run(target: &ServerTarget, sql: &str, access: Access, cancel: &Cancel) -> Result<Grid, DbError> {
    let batches = match access {
        Access::ReadOnly => vec![guard::read_only(sql)?],
        Access::ReadWrite => guard::batches(sql),
    };
    block_on(async {
        let mut client = connect(target, access, cancel).await?;
        let started = Instant::now();
        // Al cancelar se suelta la conexión: el servidor detiene la sentencia en curso.
        let mut grid = tokio::select! {
            result = execute(&mut client, &batches, access) => result?,
            stopped = interruption(cancel, access.timeout()) => return Err(stopped),
        };
        grid.elapsed = started.elapsed();
        Ok(grid)
    })
}

async fn execute(client: &mut Connection, batches: &[String], access: Access) -> Result<Grid, DbError> {
    let mut grid = Grid::default();
    if access == Access::ReadOnly {
        // Todo corre en una transacción que nunca se confirma: al cerrar la conexión, el servidor la
        // deshace. Si otro programa tiene la tabla bloqueada, se espera poco.
        client
            .simple_query("SET LOCK_TIMEOUT 5000; BEGIN TRANSACTION")
            .await?
            .into_results()
            .await?;
    }
    for (i, batch) in batches.iter().enumerate() {
        let last = i + 1 == batches.len();
        let complete = read_batch(client, batch, last && guard::is_single_query(batch), &mut grid).await?;
        if !complete {
            return Ok(grid);
        }
        // El controlador no dice cuántas filas cambiaron: se le pregunta al servidor.
        let writes =
            guard::first_word(batch).is_some_and(|w| matches!(w.as_str(), "INSERT" | "UPDATE" | "DELETE" | "MERGE"));
        if writes && let Some(rows) = number(client, "SELECT CAST(@@ROWCOUNT AS bigint)").await? {
            grid.add_affected(rows);
        }
    }
    if access == Access::ReadWrite && number(client, "SELECT CAST(@@TRANCOUNT AS bigint)").await?.unwrap_or(0) > 0 {
        return Err(DbError::OpenTransaction);
    }
    Ok(grid)
}

async fn number(client: &mut Connection, sql: &str) -> Result<Option<u64>, DbError> {
    let row = client.simple_query(sql).await?.into_row().await?;
    let value: Option<i64> = row.as_ref().map(|r| r.try_get(0)).transpose()?.flatten();
    Ok(value.and_then(|v| v.try_into().ok()))
}

/// Lee los resultados de un lote. Con `may_stop`, deja de leer al llenar la tabla y devuelve `false`.
async fn read_batch(client: &mut Connection, sql: &str, may_stop: bool, grid: &mut Grid) -> Result<bool, DbError> {
    let mut stream = client.simple_query(sql).await?;
    while let Some(item) = stream.try_next().await? {
        match item {
            QueryItem::Metadata(meta) => {
                grid.start(meta.columns().iter().map(|c| c.name().to_string()).collect());
            }
            QueryItem::Row(row) => {
                let fits = grid.push(|| row.cells().map(|(_, data)| value_text(data)).collect());
                if !fits && may_stop {
                    return Ok(false);
                }
            }
        }
    }
    Ok(true)
}

fn value_text(data: &ColumnData<'_>) -> Option<String> {
    match data {
        ColumnData::U8(v) => v.map(|v| v.to_string()),
        ColumnData::I16(v) => v.map(|v| v.to_string()),
        ColumnData::I32(v) => v.map(|v| v.to_string()),
        ColumnData::I64(v) => v.map(|v| v.to_string()),
        ColumnData::F32(v) => v.map(|v| v.to_string()),
        ColumnData::F64(v) => v.map(|v| v.to_string()),
        ColumnData::Bit(v) => v.map(|v| u8::from(v).to_string()),
        ColumnData::String(v) => v.as_deref().map(cell_text),
        ColumnData::Guid(v) => v.map(|v| v.to_string().to_uppercase()),
        ColumnData::Binary(v) => v.as_deref().map(blob_text),
        ColumnData::Numeric(v) => v.map(|v| v.to_string()),
        ColumnData::Xml(v) => v.as_ref().map(|v| cell_text(&v.to_string())),
        ColumnData::DateTime(v) => v.map(|v| {
            // Fracciones de 1/300 de segundo desde 1900.
            let ms = (i64::from(v.seconds_fragments()) * 10 + 1) / 3;
            stamp(civil::date(1900, 1, 1), v.days().into(), ms * 1_000_000, 0, 3)
        }),
        ColumnData::SmallDateTime(v) => v.map(|v| {
            // Pese al nombre, son minutos.
            let ns = i64::from(v.seconds_fragments()) * 60 * NANOS;
            stamp(civil::date(1900, 1, 1), v.days().into(), ns, 0, 0)
        }),
        ColumnData::Time(v) => v.map(|v| {
            let text = stamp(FIRST_DAY, 0, time_nanos(v), 0, v.scale());
            text.split_once(' ')
                .map_or_else(String::new, |(_, time)| time.to_string())
        }),
        ColumnData::Date(v) => v.map(|v| {
            let text = stamp(FIRST_DAY, v.days().into(), 0, 0, 0);
            text.split_once(' ')
                .map_or_else(String::new, |(date, _)| date.to_string())
        }),
        ColumnData::DateTime2(v) => v.map(|v| {
            stamp(
                FIRST_DAY,
                v.date().days().into(),
                time_nanos(v.time()),
                0,
                v.time().scale(),
            )
        }),
        ColumnData::DateTimeOffset(v) => v.map(|v| {
            // Llega en UTC con la diferencia aparte, en minutos.
            let (at, offset) = (v.datetime2(), v.offset());
            let local = stamp(
                FIRST_DAY,
                at.date().days().into(),
                time_nanos(at.time()),
                offset.into(),
                at.time().scale(),
            );
            let (sign, abs) = (if offset < 0 { '-' } else { '+' }, offset.unsigned_abs());
            format!("{local} {sign}{:02}:{:02}", abs / 60, abs % 60)
        }),
    }
}

const NANOS: i64 = 1_000_000_000;
const FIRST_DAY: civil::Date = civil::date(1, 1, 1);

/// Hora en nanosegundos (viene en unidades de 10^-escala segundos).
fn time_nanos(t: tiberius::time::Time) -> i64 {
    let unit = 10_i64.pow(9 - u32::from(t.scale()).min(9));
    i64::try_from(t.increments()).unwrap_or(0).saturating_mul(unit)
}

/// "2026-12-31 14:05:09.123": `base` más días, nanosegundos y minutos, con `digits` decimales.
fn stamp(base: civil::Date, days: i64, nanos: i64, minutes: i64, digits: u8) -> String {
    let at = base
        .checked_add(days.days())
        .map(|d| d.to_datetime(civil::Time::midnight()))
        .and_then(|d: DateTime| d.checked_add(nanos.nanoseconds()))
        .and_then(|d| d.checked_add(minutes.minutes()));
    match at {
        Ok(at) if digits == 0 => at.strftime("%Y-%m-%d %H:%M:%S").to_string(),
        Ok(at) => {
            let fraction = format!("{:09}", at.subsec_nanosecond());
            let end = usize::from(digits).min(fraction.len());
            format!("{}.{}", at.strftime("%Y-%m-%d %H:%M:%S"), &fraction[..end])
        }
        Err(_) => "fecha fuera de rango".to_string(),
    }
}

#[cfg(test)]
mod tests {
    use tiberius::time as tds;

    use super::*;
    use crate::ServerEngine;

    #[test]
    fn tipos_con_su_largo() {
        assert_eq!(type_text("nvarchar", 100, 0, 0), "nvarchar(50)");
        assert_eq!(type_text("varbinary", -1, 0, 0), "varbinary(max)");
        assert_eq!(type_text("decimal", 9, 10, 2), "decimal(10,2)");
        assert_eq!(type_text("int", 4, 10, 0), "int");
    }

    #[test]
    fn fechas_como_las_muestra_sql_server() {
        let text = |d| value_text(&d).unwrap_or_default();
        // 1900-01-01 + 1 día, 12:00:00.
        let noon = 12 * 3_600 * 300;
        assert_eq!(
            text(ColumnData::DateTime(Some(tds::DateTime::new(1, noon)))),
            "1900-01-02 12:00:00.000"
        );
        assert_eq!(
            text(ColumnData::DateTime(Some(tds::DateTime::new(0, 299)))),
            "1900-01-01 00:00:00.997"
        );
        assert_eq!(
            text(ColumnData::SmallDateTime(Some(tds::SmallDateTime::new(0, 90)))),
            "1900-01-01 01:30:00"
        );
        // 2000-01-01 son 730119 días desde 0001-01-01.
        let day = tds::Date::new(730_119);
        assert_eq!(text(ColumnData::Date(Some(day))), "2000-01-01");
        let time = tds::Time::new(36_000_000_000, 7); // 1 h
        assert_eq!(text(ColumnData::Time(Some(time))), "01:00:00.0000000");
        let at = tds::DateTime2::new(day, time);
        assert_eq!(text(ColumnData::DateTime2(Some(at))), "2000-01-01 01:00:00.0000000");
        let lima = tds::DateTimeOffset::new(at, -300);
        assert_eq!(
            text(ColumnData::DateTimeOffset(Some(lima))),
            "1999-12-31 20:00:00.0000000 -05:00"
        );
        assert_eq!(value_text(&ColumnData::I32(None)), None);
    }

    #[test]
    fn un_servidor_que_no_responde_da_un_error_claro() {
        // Un puerto libre de esta PC: se reserva y se suelta.
        let port = std::net::TcpListener::bind("127.0.0.1:0")
            .and_then(|l| l.local_addr())
            .unwrap()
            .port();
        let target = ServerTarget {
            engine: ServerEngine::SqlServer,
            address: format!("127.0.0.1,{port}").parse().unwrap(),
            database: None,
            login: Login::Windows,
            trust_certificate: false,
            allow_plaintext: false,
        };
        let error = objects(&target).unwrap_err();
        assert!(matches!(error, DbError::Connect { .. }), "{error}");
        assert!(
            matches!(
                run(&target, "DROP TABLE x", Access::ReadOnly, &Cancel::default()),
                Err(DbError::NotReadOnly(_))
            ),
            "sin conectarse"
        );
    }

    /// Contra un servidor real: `KUNTUR_TEST_MSSQL=servidor` (usuario de Windows) y `cargo test -- --ignored`.
    #[test]
    #[ignore = "necesita un SQL Server"]
    fn servidor_real() {
        let target = ServerTarget {
            engine: ServerEngine::SqlServer,
            address: std::env::var("KUNTUR_TEST_MSSQL").unwrap().parse().unwrap(),
            database: None,
            login: Login::Windows,
            trust_certificate: true,
            allow_plaintext: false,
        };
        let grid = run(
            &target,
            "SELECT 1 AS uno, N'ñ' AS letra, CAST(NULL AS int) AS nada",
            Access::ReadOnly,
            &Cancel::default(),
        )
        .unwrap();
        assert_eq!(grid.columns, ["uno", "letra", "nada"]);
        assert_eq!(grid.rows, [[Some("1".to_string()), Some("ñ".to_string()), None]]);
        objects(&target).unwrap();
    }
}

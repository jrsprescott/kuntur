//! Lógica del apartado «Bases de datos» (sin GPUI): formulario, destino, árbol de tablas y medidas de
//! la tabla de resultados. La conexión y las consultas están en `kuntur-db`.

use kuntur_config::connections::MAX_CONNECTION_NAME;
use kuntur_config::{DatabaseConfig, DatabaseSource, ServerConfig};
use kuntur_db::address::AddressError;
use kuntur_db::{Grid, Login, ServerAddress, ServerEngine, ServerTarget, Target};

use crate::i18n::{T, t};

/// Nombre con el que aparecen las contraseñas en el Administrador de credenciales.
pub const SECRETS_SERVICE: &str = "Kuntur Bases de datos";
/// Ancho de una columna de resultados, en caracteres.
const COLUMN_CHARS: std::ops::RangeInclusive<usize> = 4..=40;
/// Filas que se miran para medir las columnas.
const SAMPLE_ROWS: usize = 200;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Engine {
    #[default]
    Sqlite,
    SqlServer,
    Postgres,
    MySql,
}

impl Engine {
    pub const ALL: [Self; 4] = [Self::SqlServer, Self::Postgres, Self::MySql, Self::Sqlite];

    pub fn label(self) -> &'static str {
        match self {
            Self::Sqlite => "SQLite",
            Self::SqlServer => "SQL Server",
            Self::Postgres => "PostgreSQL",
            Self::MySql => "MySQL / MariaDB",
        }
    }

    pub fn of(source: &DatabaseSource) -> Self {
        match source {
            DatabaseSource::Sqlite { .. } => Self::Sqlite,
            DatabaseSource::SqlServer(_) => Self::SqlServer,
            DatabaseSource::Postgres(_) => Self::Postgres,
            DatabaseSource::MySql(_) => Self::MySql,
        }
    }
}

/// Lo escrito en el formulario.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "son las casillas del formulario, independientes"
)]
pub struct Draft {
    pub engine: Engine,
    pub name: String,
    pub path: String,
    pub server: String,
    pub database: String,
    pub user: String,
    /// Entrar con el usuario de Windows (solo vale en SQL Server).
    pub windows_login: bool,
    pub trust_certificate: bool,
    pub allow_plaintext: bool,
    pub remember: bool,
    pub read_only: bool,
}

impl Draft {
    /// Formulario vacío: SQL Server con el usuario de Windows y la contraseña, si la hay, recordada.
    pub fn new() -> Self {
        Self {
            engine: Engine::SqlServer,
            remember: true,
            windows_login: true,
            ..Self::default()
        }
    }

    pub fn from_config(config: &DatabaseConfig) -> Self {
        let base = Self {
            engine: Engine::of(&config.source),
            name: config.name.clone(),
            read_only: config.read_only,
            ..Self::new()
        };
        match &config.source {
            DatabaseSource::Sqlite { path } => Self {
                path: path.clone(),
                ..base
            },
            DatabaseSource::SqlServer(s) | DatabaseSource::Postgres(s) | DatabaseSource::MySql(s) => Self {
                server: s.server.clone(),
                database: s.database.clone(),
                user: s.user.clone().unwrap_or_default(),
                windows_login: s.user.is_none(),
                trust_certificate: s.trust_certificate,
                allow_plaintext: s.allow_plaintext,
                remember: s.remember,
                ..base
            },
        }
    }

    /// ¿Entra con el usuario de Windows? Solo SQL Server lo permite.
    pub fn uses_windows(&self) -> bool {
        self.windows_login && self.engine == Engine::SqlServer
    }

    /// La conexión lista para guardar, o qué falta. `others` son los nombres ya usados.
    pub fn to_config<'a>(&self, others: impl IntoIterator<Item = &'a str>) -> Result<DatabaseConfig, String> {
        let name = self.name.trim();
        if name.is_empty() {
            return Err(t(T::DbNeedName).into());
        }
        if name.chars().count() > MAX_CONNECTION_NAME {
            return Err(t(T::DbNameTooLong).into());
        }
        let lower = name.to_lowercase();
        if others.into_iter().any(|o| o.to_lowercase() == lower) {
            return Err(t(T::DbNameTaken).into());
        }
        let source = match self.engine {
            Engine::Sqlite => {
                // «Copiar como ruta» del Explorador agrega comillas.
                let path = self.path.trim().trim_matches('"');
                if path.is_empty() {
                    return Err(t(T::DbNeedFile).into());
                }
                DatabaseSource::Sqlite { path: path.into() }
            }
            Engine::SqlServer => DatabaseSource::SqlServer(self.server_config()?),
            Engine::Postgres => DatabaseSource::Postgres(self.server_config()?),
            Engine::MySql => DatabaseSource::MySql(self.server_config()?),
        };
        Ok(DatabaseConfig {
            name: name.into(),
            read_only: self.read_only,
            source,
        })
    }

    fn server_config(&self) -> Result<ServerConfig, String> {
        let address: ServerAddress = self.server.parse().map_err(|e: AddressError| e.to_string())?;
        let sql_server = self.engine == Engine::SqlServer;
        if address.instance.is_some() && !sql_server {
            return Err(t(T::DbNoInstances).into());
        }
        let user = self.user.trim();
        let windows = self.uses_windows();
        if !windows && user.is_empty() {
            return Err(t(T::DbNeedUser).into());
        }
        Ok(ServerConfig {
            server: address.to_string(),
            database: self.database.trim().into(),
            user: (!windows).then(|| user.into()),
            trust_certificate: self.trust_certificate,
            allow_plaintext: self.allow_plaintext && !sql_server,
            remember: self.remember && !windows,
        })
    }
}

/// Cuenta de la contraseña: motor, usuario y servidor, no el nombre de la conexión. Así una contraseña
/// guardada nunca se envía a otro servidor si se edita la dirección. `None` = no usa contraseña.
pub fn password_account(source: &DatabaseSource) -> Option<String> {
    let server = source.server()?;
    let user = server.user.as_deref()?;
    Some(format!(
        "{}: {user}@{}",
        Engine::of(source).label(),
        server.server.to_lowercase()
    ))
}

/// Destino para `kuntur-db`. `password` solo se usa si la conexión tiene usuario.
pub fn target(source: &DatabaseSource, password: &str) -> Result<Target, AddressError> {
    let (engine, server) = match source {
        DatabaseSource::Sqlite { path } => return Ok(Target::Sqlite(path.into())),
        DatabaseSource::SqlServer(s) => (ServerEngine::SqlServer, s),
        DatabaseSource::Postgres(s) => (ServerEngine::Postgres, s),
        DatabaseSource::MySql(s) => (ServerEngine::MySql, s),
    };
    Ok(Target::Server(ServerTarget {
        engine,
        address: server.server.parse()?,
        database: Some(server.database.clone()).filter(|d| !d.is_empty()),
        login: match &server.user {
            Some(user) => Login::Password {
                user: user.clone(),
                password: password.into(),
            },
            None => Login::Windows,
        },
        trust_certificate: server.trust_certificate,
        allow_plaintext: server.allow_plaintext,
    }))
}

/// Segunda línea de una conexión: "SQLite · tienda.db", "SQL Server · srv · Ventas".
pub fn subtitle(source: &DatabaseSource) -> String {
    let engine = Engine::of(source).label();
    match source {
        DatabaseSource::Sqlite { path } => {
            let file = path.rsplit(['\\', '/']).next().unwrap_or(path);
            format!("{engine} · {file}")
        }
        DatabaseSource::SqlServer(s) | DatabaseSource::Postgres(s) | DatabaseSource::MySql(s) => {
            if s.database.is_empty() {
                format!("{engine} · {}", s.server)
            } else {
                format!("{engine} · {} · {}", s.server, s.database)
            }
        }
    }
}

/// Fila del árbol: una tabla o una columna de la tabla desplegada.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TreeRow {
    Object(usize),
    Column(usize),
}

/// Qué va en la fila `index` si la tabla en la posición `expanded` muestra `columns` columnas debajo.
pub fn tree_row(index: usize, expanded: Option<usize>, columns: usize) -> TreeRow {
    match expanded {
        Some(at) if index > at && index <= at + columns => TreeRow::Column(index - at - 1),
        Some(at) if index > at => TreeRow::Object(index - columns),
        _ => TreeRow::Object(index),
    }
}

/// Ancho de cada columna de resultados, en caracteres.
pub fn column_widths(grid: &Grid) -> Vec<usize> {
    grid.columns
        .iter()
        .enumerate()
        .map(|(i, name)| {
            grid.rows
                .iter()
                .take(SAMPLE_ROWS)
                .filter_map(|row| row.get(i)?.as_deref())
                .chain([name.as_str()])
                .map(|text| text.chars().take(*COLUMN_CHARS.end()).count())
                .max()
                .unwrap_or(0)
                .clamp(*COLUMN_CHARS.start(), *COLUMN_CHARS.end())
        })
        .collect()
}

/// Fila para pegar en una hoja de cálculo: celdas separadas por tabulaciones, NULL vacío.
pub fn row_as_tsv(row: &[Option<String>]) -> String {
    let cells: Vec<String> = row
        .iter()
        .map(|cell| cell.as_deref().unwrap_or_default().replace(['\t', '\r', '\n'], " "))
        .collect();
    cells.join("\t")
}

#[cfg(test)]
mod tests {
    use super::TreeRow::{Column, Object};
    use super::*;

    fn server_draft() -> Draft {
        Draft {
            engine: Engine::SqlServer,
            name: " ventas ".into(),
            server: r".\SQLEXPRESS".into(),
            user: "lector".into(),
            remember: true,
            ..Draft::default()
        }
    }

    #[test]
    fn el_formulario_arma_la_conexion_y_vuelve() {
        let config = server_draft().to_config(["otra"]).unwrap();
        assert_eq!(config.name, "ventas");
        assert_eq!(subtitle(&config.source), r"SQL Server · localhost\SQLEXPRESS");
        assert_eq!(Draft::from_config(&config).to_config([]), Ok(config));
        let file = Draft {
            engine: Engine::Sqlite,
            name: "local".into(),
            path: r#" "C:\datos\tienda.db" "#.into(),
            ..Draft::new()
        };
        let config = file.to_config([]).unwrap();
        assert_eq!(subtitle(&config.source), "SQLite · tienda.db");
    }

    #[test]
    fn el_formulario_dice_que_falta() {
        assert!(Draft::new().to_config([]).is_err(), "sin nombre");
        assert!(server_draft().to_config(["VENTAS"]).is_err(), "nombre repetido");
        let no_user = Draft {
            user: String::new(),
            ..server_draft()
        };
        assert!(no_user.to_config([]).is_err());
        let windows = Draft {
            windows_login: true,
            ..no_user
        };
        let config = windows.to_config([]).unwrap();
        assert_eq!(password_account(&config.source), None);
    }

    #[test]
    fn el_usuario_de_windows_solo_vale_en_sql_server() {
        let postgres = Draft {
            engine: Engine::Postgres,
            server: "srv,5433".into(),
            windows_login: true,
            allow_plaintext: true,
            ..server_draft()
        };
        let config = postgres.to_config([]).unwrap();
        let server = config.source.server().unwrap();
        assert_eq!(server.user.as_deref(), Some("lector"));
        assert!(server.allow_plaintext);
        let instance = Draft {
            server: r"srv\UNO".into(),
            ..postgres
        };
        assert!(instance.to_config([]).is_err(), "las instancias son de SQL Server");
    }

    #[test]
    fn la_contrasena_va_atada_al_servidor() {
        let here = server_draft().to_config([]).unwrap();
        let other = Draft {
            server: "otro".into(),
            ..server_draft()
        };
        assert_ne!(
            password_account(&here.source),
            password_account(&other.to_config([]).unwrap().source)
        );
    }

    #[test]
    fn columnas_bajo_su_tabla() {
        let rows: Vec<TreeRow> = (0..5).map(|i| tree_row(i, Some(1), 2)).collect();
        assert_eq!(rows, [Object(0), Object(1), Column(0), Column(1), Object(2)]);
        assert_eq!(tree_row(3, None, 0), Object(3));
    }

    #[test]
    fn anchos_y_copia_de_filas() {
        let grid = Grid {
            columns: vec!["id".into(), "nota".into()],
            rows: vec![vec![Some("1".into()), Some("x".repeat(90))], vec![None, None]],
            ..Grid::default()
        };
        assert_eq!(column_widths(&grid), [4, 40]);
        assert_eq!(
            row_as_tsv(&[Some("a\tb".into()), None, Some("c\nd".into())]),
            "a b\t\tc d"
        );
    }
}

//! Bases de datos guardadas: nombre y dónde están. **Nunca** contraseñas: esas van al Administrador de
//! credenciales de Windows, y solo si `remember` está marcado.

use serde::{Deserialize, Serialize};

/// Sin la clave, lo más prudente.
fn yes() -> bool {
    true
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DatabaseConfig {
    /// Nombre visible y clave de la conexión.
    #[serde(rename = "nombre")]
    pub name: String,
    /// Solo consultas; si no, también crear tablas y cambiar datos.
    #[serde(rename = "solo_lectura", default = "yes")]
    pub read_only: bool,
    #[serde(flatten)]
    pub source: DatabaseSource,
}

/// Motor y lo que necesita para conectarse.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "motor", rename_all = "lowercase")]
pub enum DatabaseSource {
    Sqlite {
        #[serde(rename = "ruta")]
        path: String,
    },
    SqlServer(ServerConfig),
    Postgres(ServerConfig),
    /// También MariaDB.
    MySql(ServerConfig),
}

impl DatabaseSource {
    /// Los datos del servidor; SQLite no tiene.
    pub fn server(&self) -> Option<&ServerConfig> {
        match self {
            Self::Sqlite { .. } => None,
            Self::SqlServer(s) | Self::Postgres(s) | Self::MySql(s) => Some(s),
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ServerConfig {
    /// `servidor`, `servidor\instancia` o `servidor,puerto`.
    #[serde(rename = "servidor")]
    pub server: String,
    /// Vacía = la predeterminada del usuario.
    #[serde(rename = "base", default, skip_serializing_if = "String::is_empty")]
    pub database: String,
    /// `None` = entrar con el usuario de Windows (solo SQL Server).
    #[serde(rename = "usuario", default, skip_serializing_if = "Option::is_none")]
    pub user: Option<String>,
    /// Aceptar el certificado del servidor sin comprobarlo.
    #[serde(rename = "confiar_certificado", default)]
    pub trust_certificate: bool,
    /// PostgreSQL y MySQL: conectar sin cifrar si el servidor no ofrece cifrado.
    #[serde(rename = "permitir_sin_cifrado", default)]
    pub allow_plaintext: bool,
    /// Recordar la contraseña en el Administrador de credenciales de Windows.
    #[serde(rename = "recordar", default)]
    pub remember: bool,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Settings;

    #[test]
    fn se_guardan_y_se_leen_sin_contrasenas() {
        let settings = Settings {
            databases: vec![
                DatabaseConfig {
                    name: "local".into(),
                    read_only: false,
                    source: DatabaseSource::Sqlite {
                        path: r"C:\datos\tienda.db".into(),
                    },
                },
                DatabaseConfig {
                    name: "ventas".into(),
                    read_only: true,
                    source: DatabaseSource::SqlServer(ServerConfig {
                        server: r"srv\SQLEXPRESS".into(),
                        database: "Ventas".into(),
                        user: Some("lector".into()),
                        trust_certificate: true,
                        allow_plaintext: false,
                        remember: true,
                    }),
                },
            ],
            ..Settings::default()
        };
        let text = toml::to_string_pretty(&settings).unwrap();
        assert!(text.contains("[[bases_de_datos]]"));
        assert!(text.contains("motor = \"sqlserver\""));
        assert_eq!(toml::from_str::<Settings>(&text).unwrap(), settings);
        let old = "[[bases_de_datos]]\nnombre = \"a\"\nmotor = \"mysql\"\nservidor = \"srv\"\n";
        let read: Settings = toml::from_str(old).unwrap();
        assert!(read.databases[0].read_only, "sin la clave, solo lectura");
    }
}

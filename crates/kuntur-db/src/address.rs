//! Dirección de un servidor tal como se escribe en las herramientas de SQL Server: `servidor`,
//! `servidor\instancia`, `servidor,puerto` (o `servidor:puerto`).

use std::fmt;
use std::str::FromStr;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ServerAddress {
    pub host: String,
    /// Instancia con nombre: su puerto lo dice el servicio SQL Server Browser.
    pub instance: Option<String>,
    pub port: Option<u16>,
}

impl ServerAddress {
    /// El puerto escrito o `default`, el habitual del motor.
    pub fn port_or(&self, default: u16) -> u16 {
        self.port.unwrap_or(default)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
pub enum AddressError {
    #[error("Falta el servidor")]
    Empty,
    #[error("El servidor no es válido")]
    Invalid,
    #[error("El puerto no es válido")]
    Port,
}

impl FromStr for ServerAddress {
    type Err = AddressError;

    fn from_str(text: &str) -> Result<Self, Self::Err> {
        let text = text.trim();
        let text = text.strip_prefix("tcp:").unwrap_or(text);
        // `::1` es una dirección IPv6, no un puerto.
        let separator = if text.matches(':').count() == 1 {
            [',', ':']
        } else {
            [',', ',']
        };
        let (server, port) = match text.split_once(separator) {
            Some((server, port)) => {
                let port: u16 = port.trim().parse().map_err(|_| AddressError::Port)?;
                (
                    server,
                    Some(port).filter(|p| *p != 0).ok_or(AddressError::Port).map(Some)?,
                )
            }
            None => (text, None),
        };
        let (host, instance) = match server.split_once('\\') {
            Some((host, instance)) => (host.trim(), Some(instance.trim())),
            None => (server.trim(), None),
        };
        // `.` y `(local)` son esta PC.
        let host = match host {
            "." | "(local)" => "localhost",
            other => other,
        };
        if host.is_empty() {
            return Err(AddressError::Empty);
        }
        let valid = |s: &str| !s.is_empty() && !s.contains(|c: char| c.is_whitespace() || c.is_control() || c == '\\');
        if !valid(host) || instance.is_some_and(|i| !valid(i)) {
            return Err(AddressError::Invalid);
        }
        Ok(Self {
            host: host.to_string(),
            instance: instance.map(Into::into),
            port,
        })
    }
}

impl fmt::Display for ServerAddress {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.host)?;
        if let Some(instance) = &self.instance {
            write!(f, "\\{instance}")?;
        }
        if let Some(port) = self.port {
            write!(f, ",{port}")?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(text: &str) -> Result<(String, Option<String>, Option<u16>), AddressError> {
        text.parse::<ServerAddress>().map(|a| (a.host, a.instance, a.port))
    }

    #[test]
    fn formas_de_escribir_el_servidor() {
        assert_eq!(parse("srv"), Ok(("srv".into(), None, None)));
        assert_eq!(
            parse(r" .\SQLEXPRESS "),
            Ok(("localhost".into(), Some("SQLEXPRESS".into()), None))
        );
        assert_eq!(parse("10.0.0.5,1444"), Ok(("10.0.0.5".into(), None, Some(1444))));
        assert_eq!(parse("tcp:srv:1444"), Ok(("srv".into(), None, Some(1444))));
        assert_eq!(parse("::1"), Ok(("::1".into(), None, None)));
    }

    #[test]
    fn lo_que_no_es_un_servidor() {
        assert_eq!(parse("  "), Err(AddressError::Empty));
        assert_eq!(parse(r"srv\"), Err(AddressError::Invalid));
        assert_eq!(parse("mi servidor"), Err(AddressError::Invalid));
        assert_eq!(parse("srv,x"), Err(AddressError::Port));
        assert_eq!(parse("srv,0"), Err(AddressError::Port));
    }

    #[test]
    fn se_muestra_como_se_escribe() {
        for text in ["srv", r"srv\UNO", "srv,1444"] {
            assert_eq!(
                text.parse::<ServerAddress>().map(|a| a.to_string()),
                Ok(text.to_string())
            );
        }
    }
}

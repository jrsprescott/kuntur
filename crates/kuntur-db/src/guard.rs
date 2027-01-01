//! Lo que se puede saber de un texto SQL sin ejecutarlo: el filtro de solo lectura de SQL Server, qué
//! conviene confirmar antes de ejecutar y los lotes separados por `GO`.
//!
//! Filtro de solo lectura: deja pasar consultas (`SELECT` / `WITH`) y rechaza
//! cualquier palabra reservada que escriba, ejecute o cambie la transacción.
//!
//! En T-SQL el `;` es opcional (`SELECT 1 DROP TABLE x` son dos sentencias), así que no basta con
//! mirar la primera palabra: se revisan todas, fuera de textos, comentarios y nombres entre corchetes
//! o comillas. Casi todas son palabras reservadas, que no pueden usarse como nombre sin corchetes.

use crate::DbError;

/// Palabras que no aparecen en una consulta de lectura, en orden alfabético.
const FORBIDDEN: [&str; 38] = [
    "ALTER",
    "BACKUP",
    "BEGIN",
    "BULK",
    "CHECKPOINT",
    "COMMIT",
    "CREATE",
    "DBCC",
    "DECLARE",
    "DELETE",
    "DENY",
    "DROP",
    "EXEC",
    "EXECUTE",
    "GRANT",
    "INSERT",
    "INTO",
    "KILL",
    "MERGE",
    "OPENDATASOURCE",
    "OPENQUERY",
    "OPENROWSET",
    "RECEIVE",
    "RECONFIGURE",
    "RESTORE",
    "REVERT",
    "REVOKE",
    "ROLLBACK",
    "SAVE",
    "SET",
    "SHUTDOWN",
    "TRIGGER",
    "TRUNCATE",
    "UPDATE",
    "UPDATETEXT",
    "USE",
    "WAITFOR",
    "WRITETEXT",
];

/// Pieza de una sentencia que importa al filtro.
#[derive(Debug, PartialEq, Eq)]
enum Token {
    Word(String),
    Semicolon,
}

/// Palabras y `;` del texto, sin comentarios, textos ni nombres entre corchetes o comillas.
fn tokens(sql: &str) -> Vec<Token> {
    let mut out = Vec::new();
    let mut chars = sql.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '-' if chars.peek() == Some(&'-') => {
                chars.by_ref().find(|&c| c == '\n');
            }
            '/' if chars.peek() == Some(&'*') => {
                chars.next();
                // En T-SQL los comentarios se anidan.
                let mut depth = 1_usize;
                while depth > 0 {
                    match chars.next() {
                        Some('*') if chars.peek() == Some(&'/') => {
                            chars.next();
                            depth -= 1;
                        }
                        Some('/') if chars.peek() == Some(&'*') => {
                            chars.next();
                            depth += 1;
                        }
                        Some(_) => {}
                        None => break,
                    }
                }
            }
            '\'' | '"' | '`' | '[' => {
                let close = if c == '[' { ']' } else { c };
                // El cierre doble (`''`, `]]`) es el propio carácter.
                while let Some(inner) = chars.next() {
                    if inner == close && chars.next_if_eq(&close).is_none() {
                        break;
                    }
                }
            }
            ';' => out.push(Token::Semicolon),
            c if c.is_alphanumeric() || matches!(c, '_' | '@' | '#' | '$') => {
                let mut word = String::from(c);
                while let Some(next) = chars.next_if(|c| c.is_alphanumeric() || matches!(c, '_' | '@' | '#' | '$')) {
                    word.push(next);
                }
                out.push(Token::Word(word.to_ascii_uppercase()));
            }
            _ => {}
        }
    }
    out
}

/// La consulta lista para enviar, o por qué no se permite.
///
/// Un retorno de carro suelto se cambia por un salto de línea: así el filtro y el servidor están de
/// acuerdo en dónde termina un comentario `--`.
pub fn read_only(sql: &str) -> Result<String, DbError> {
    let sql = sql.replace("\r\n", "\n").replace('\r', "\n");
    let mut starts = true;
    let mut any = false;
    let mut previous = String::new();
    for token in tokens(&sql) {
        let Token::Word(word) = token else {
            starts = true;
            continue;
        };
        let sequence = previous == "NEXT" && word == "VALUE"; // `NEXT VALUE FOR` gasta una secuencia
        if sequence || FORBIDDEN.contains(&word.as_str()) || (starts && !matches!(word.as_str(), "SELECT" | "WITH")) {
            return Err(DbError::NotReadOnly(word));
        }
        starts = false;
        any = true;
        previous = word;
    }
    if any { Ok(sql) } else { Err(DbError::Empty) }
}

/// Primera palabra, en mayúsculas.
pub(crate) fn first_word(sql: &str) -> Option<String> {
    tokens(sql).into_iter().find_map(|token| match token {
        Token::Word(word) => Some(word),
        Token::Semicolon => None,
    })
}

/// ¿Es con seguridad una sola consulta que no escribe? Ante la duda, no: quien pregunta es para dejar
/// de leer filas a la mitad sin perder lo que venga después. Los caracteres que otros motores leen
/// distinto (`\` en MySQL, `$$` en PostgreSQL, `#` de comentario) cuentan como duda.
pub fn is_single_query(sql: &str) -> bool {
    let body = sql.trim_end().trim_end_matches(';');
    !body.contains(['\\', '$', '#'])
        && read_only(body).is_ok()
        && !tokens(body).iter().any(|t| matches!(t, Token::Semicolon))
}

/// Lotes de SQL Server: el texto entre líneas que solo dicen `GO`.
pub(crate) fn batches(sql: &str) -> Vec<String> {
    let mut out = vec![String::new()];
    for line in sql.lines() {
        if line.trim().trim_end_matches(';').eq_ignore_ascii_case("go") {
            out.push(String::new());
        } else if let Some(batch) = out.last_mut() {
            batch.push_str(line);
            batch.push('\n');
        }
    }
    out.retain(|batch| !batch.trim().is_empty());
    out
}

/// Por qué conviene confirmar antes de ejecutar.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Danger {
    /// `DROP` o `TRUNCATE`.
    Drops,
    /// `DELETE` o `UPDATE` sin `WHERE`.
    WholeTable,
}

/// Lo más grave que hace el texto. Es una ayuda contra descuidos, no una barrera.
pub fn danger(sql: &str) -> Option<Danger> {
    let tokens = tokens(sql);
    let mut whole_table = false;
    for statement in tokens.split(|t| *t == Token::Semicolon) {
        let words: Vec<&str> = statement
            .iter()
            .filter_map(|t| match t {
                Token::Word(word) => Some(word.as_str()),
                Token::Semicolon => None,
            })
            .collect();
        if words.iter().any(|w| matches!(*w, "DROP" | "TRUNCATE")) {
            return Some(Danger::Drops);
        }
        let writes = words
            .iter()
            .enumerate()
            .filter(|(i, w)| match **w {
                // `DELETE` de una regla `ON DELETE …` no borra nada; lo mismo `FOR UPDATE`.
                "DELETE" | "UPDATE" => !matches!(i.checked_sub(1).map(|i| words[i]), Some("ON" | "FOR" | "KEY")),
                _ => false,
            })
            .count();
        whole_table |= writes > words.iter().filter(|w| **w == "WHERE").count();
    }
    whole_table.then_some(Danger::WholeTable)
}

/// ¿Crea, cambia o borra tablas u otros objetos? Entonces hay que volver a leer la lista.
pub fn changes_schema(sql: &str) -> bool {
    tokens(sql).iter().any(|token| {
        matches!(token, Token::Word(w) if matches!(w.as_str(), "CREATE" | "ALTER" | "DROP" | "RENAME" | "EXEC" | "EXECUTE" | "INTO"))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rejected(sql: &str) -> Option<String> {
        match read_only(sql) {
            Err(DbError::NotReadOnly(word)) => Some(word),
            _ => None,
        }
    }

    #[test]
    fn deja_pasar_consultas() {
        for sql in [
            "SELECT * FROM ventas",
            "with t as (select 1 a) select * from t;",
            "(SELECT 1) UNION (SELECT 2)",
            "SELECT a FROM t ORDER BY a OFFSET 0 ROWS FETCH NEXT 5 ROWS ONLY",
            "SELECT 'DROP TABLE x; ''DELETE''' AS texto",
            "SELECT [delete], \"update\" FROM t -- DROP TABLE t",
            "SELECT 1 /* uno /* DROP */ EXEC */ AS a",
            "SELECT update_date, @insert FROM t",
        ] {
            assert!(read_only(sql).is_ok(), "{sql}");
        }
    }

    #[test]
    fn rechaza_lo_que_escribe_o_ejecuta() {
        for (sql, word) in [
            ("DELETE FROM t", "DELETE"),
            ("SELECT 1 DROP TABLE t", "DROP"),
            ("SELECT 1; sp_who", "SP_WHO"),
            ("SELECT * INTO copia FROM t", "INTO"),
            ("WITH t AS (SELECT 1 a) DELETE FROM t", "DELETE"),
            ("SELECT 1 COMMIT", "COMMIT"),
            ("SELECT * FROM OPENROWSET('x','y','z')", "OPENROWSET"),
            ("SELECT NEXT VALUE FOR folios", "VALUE"),
            ("SELECT ']' + [a]]b] exec xp_cmdshell 'x'", "EXEC"),
            ("SELECT 1 /* */ eXeC p", "EXEC"),
        ] {
            assert_eq!(rejected(sql).as_deref(), Some(word), "{sql}");
        }
    }

    #[test]
    fn un_retorno_de_carro_suelto_no_esconde_nada() {
        assert_eq!(rejected("SELECT 1 -- x\rDROP TABLE t").as_deref(), Some("DROP"));
        assert_eq!(read_only("SELECT 1\r\nAS a").ok().as_deref(), Some("SELECT 1\nAS a"));
    }

    #[test]
    fn avisa_de_lo_que_borra() {
        for sql in [
            "DROP TABLE t",
            "SELECT 1; truncate table t",
            "ALTER TABLE t DROP COLUMN a",
        ] {
            assert_eq!(danger(sql), Some(Danger::Drops), "{sql}");
        }
        for sql in [
            "DELETE FROM t",
            "UPDATE t SET a = 1; SELECT 1 WHERE 1 = 1",
            "UPDATE t SET a = 1 DELETE FROM t WHERE a = 2",
        ] {
            assert_eq!(danger(sql), Some(Danger::WholeTable), "{sql}");
        }
        for sql in [
            "DELETE FROM t WHERE id = 1",
            "INSERT INTO t VALUES ('DROP')",
            "CREATE TABLE t (a int REFERENCES b ON DELETE CASCADE ON UPDATE CASCADE)",
            "SELECT * FROM t FOR UPDATE",
        ] {
            assert_eq!(danger(sql), None, "{sql}");
        }
    }

    #[test]
    fn una_sola_consulta_sin_dudas() {
        assert!(is_single_query("SELECT * FROM t WHERE a = ';';"));
        for sql in [
            "SELECT 1; SELECT 2",
            "DELETE FROM t",
            r"SELECT 'a\''; DELETE FROM t",
            "SELECT $$'$$; DROP TABLE t",
        ] {
            assert!(!is_single_query(sql), "{sql}");
        }
    }

    #[test]
    fn lotes_con_go() {
        assert_eq!(
            batches("CREATE VIEW v AS SELECT 1 a\r\nGO\r\n\r\ngo;\nSELECT 2"),
            ["CREATE VIEW v AS SELECT 1 a\n", "SELECT 2\n"]
        );
    }

    #[test]
    fn vacio() {
        assert!(matches!(read_only(" -- nada"), Err(DbError::Empty)));
    }
}

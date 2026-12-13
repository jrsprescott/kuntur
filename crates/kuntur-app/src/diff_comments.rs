//! Comentarios en línea en el diff (Fase 2, mejora 9): clic en una línea del diff de la vista
//! previa → comentario; "Enviar N comentarios al agente" pega en la sesión del agente un bloque
//! Markdown con `archivo:línea — comentario` y la línea citada, sin Enter (como "enviar la salida al
//! agente").
//!
//! Aquí está la lógica pura: a qué archivo y línea apunta cada fila del diff, la lista acotada de
//! comentarios (agregar, editar, borrar) y el texto que se le pasa al agente. La vista está en
//! `workspace/diff_notes_view.rs`. Los comentarios viven solo en memoria.

use std::fmt::Write as _;

use kuntur_complete::history::dir_key;
use kuntur_preview::{DiffLine, DiffLineKind};

use crate::i18n::{Lang, T, tr};

/// Comentarios que se recuerdan como mucho (de todas las pestañas de diff).
pub const MAX_COMMENTS: usize = 50;
/// Largo máximo de un comentario (caracteres).
pub const MAX_TEXT: usize = 2_000;
/// Largo máximo de la línea citada (caracteres).
const MAX_QUOTE: usize = 160;

/// De qué versión es el número de línea.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Side {
    /// La versión nueva (líneas agregadas y de contexto).
    New,
    /// La versión anterior (líneas quitadas).
    Old,
}

/// Lugar del diff al que apunta un comentario.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Anchor {
    pub file: String,
    pub line: u32,
    pub side: Side,
    /// La línea del diff, recortada.
    pub quote: String,
}

impl Anchor {
    /// `src/a.rs:12`.
    pub fn place(&self) -> String {
        format!("{}:{}", self.file, self.line)
    }
}

/// Un comentario sobre una fila del diff de una pestaña.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Comment {
    pub id: u64,
    /// Pestaña de la vista previa.
    pub tab: u64,
    /// Fila del diff (índice en sus líneas).
    pub row: usize,
    pub anchor: Anchor,
    pub text: String,
}

/// Ruta del archivo de una línea de encabezado (`+++ b/src/a.rs`, `--- a/src/a.rs`,
/// `diff --git a/x b/y`). `None` si no es un encabezado con ruta o es `/dev/null`.
fn meta_path(line: &str) -> Option<String> {
    let path = if let Some(rest) = line.strip_prefix("+++ ").or_else(|| line.strip_prefix("--- ")) {
        let rest = rest.split('\t').next().unwrap_or(rest).trim();
        rest.strip_prefix("b/")
            .or_else(|| rest.strip_prefix("a/"))
            .unwrap_or(rest)
    } else {
        // `diff --git a/x b/y`: la ruta nueva (sin espacios en el nombre, que es lo común).
        line.strip_prefix("diff --git ")?.rsplit_once(" b/").map(|(_, b)| b)?
    };
    let path = path.trim().trim_matches('"');
    (!path.is_empty() && path != "/dev/null").then(|| path.to_string())
}

/// Archivo y línea de la fila `row` del diff. El archivo sale del encabezado más cercano de
/// arriba (`+++ b/…`); si no hay (diff contra la versión anterior: "antes"/"ahora"), `fallback`.
/// `None` en encabezados, `@@` y "No newline".
pub fn anchor_at(lines: &[DiffLine], row: usize, fallback: &str) -> Option<Anchor> {
    let l = lines.get(row)?;
    let (line, side) = match l.kind {
        DiffLineKind::Added | DiffLineKind::Context => (l.new_no?, Side::New),
        DiffLineKind::Removed => (l.old_no?, Side::Old),
        _ => return None,
    };
    let mut file = None;
    for prev in lines[..row].iter().rev() {
        if prev.kind != DiffLineKind::Meta {
            continue;
        }
        // El `+++` es la ruta nueva; si es `/dev/null` (archivo borrado) vale el `---` de arriba.
        if let Some(p) = meta_path(&prev.text) {
            file = Some(p);
            break;
        }
        if prev.text.starts_with("diff --git ") {
            break;
        }
    }
    let file = file
        .filter(|f| f != "antes" && f != "ahora")
        .unwrap_or_else(|| fallback.to_string());
    let quote: String = l.text.trim().chars().take(MAX_QUOTE).collect();
    Some(Anchor {
        file,
        line,
        side,
        quote,
    })
}

/// Texto de un comentario listo para guardar: sin espacios de más y con el largo acotado.
pub fn clean_text(text: &str) -> String {
    text.trim().chars().take(MAX_TEXT).collect()
}

/// No se guardó: ya hay [`MAX_COMMENTS`] comentarios.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Full;

/// Comentarios de todas las pestañas de diff, en el orden en que se escribieron.
#[derive(Debug, Default)]
pub struct Comments {
    items: Vec<Comment>,
    next_id: u64,
}

impl Comments {
    /// Guarda un comentario en la fila (si ya había uno ahí, lo reemplaza). Texto vacío = borrar.
    pub fn put(&mut self, tab: u64, row: usize, anchor: Anchor, text: &str) -> Result<Option<u64>, Full> {
        let text = clean_text(text);
        if let Some(i) = self.items.iter().position(|c| c.tab == tab && c.row == row) {
            if text.is_empty() {
                self.items.remove(i);
                return Ok(None);
            }
            self.items[i].text = text;
            return Ok(Some(self.items[i].id));
        }
        if text.is_empty() {
            return Ok(None);
        }
        if self.items.len() >= MAX_COMMENTS {
            return Err(Full);
        }
        self.next_id += 1;
        self.items.push(Comment {
            id: self.next_id,
            tab,
            row,
            anchor,
            text,
        });
        Ok(Some(self.next_id))
    }

    pub fn remove(&mut self, id: u64) -> bool {
        let before = self.items.len();
        self.items.retain(|c| c.id != id);
        self.items.len() != before
    }

    pub fn get(&self, id: u64) -> Option<&Comment> {
        self.items.iter().find(|c| c.id == id)
    }

    /// El comentario de la fila, si tiene.
    pub fn at(&self, tab: u64, row: usize) -> Option<&Comment> {
        self.items.iter().find(|c| c.tab == tab && c.row == row)
    }

    /// Los de una pestaña, en orden.
    pub fn of_tab(&self, tab: u64) -> Vec<&Comment> {
        self.items.iter().filter(|c| c.tab == tab).collect()
    }

    /// Se cerró la pestaña (o su diff cambió): sus comentarios se van.
    pub fn forget_tab(&mut self, tab: u64) {
        self.items.retain(|c| c.tab != tab);
    }

    pub fn len(&self) -> usize {
        self.items.len()
    }

    /// El diff de la pestaña se volvió a calcular: cada comentario busca su línea (mismo archivo,
    /// número y lado) en las filas nuevas; si ya no está, se va.
    pub fn relocate(&mut self, tab: u64, find: impl Fn(&Anchor) -> Option<usize>) {
        self.items.retain_mut(|c| {
            if c.tab != tab {
                return true;
            }
            match find(&c.anchor) {
                Some(row) => {
                    c.row = row;
                    true
                }
                None => false,
            }
        });
    }
}

/// Fila de `lines` que apunta al mismo archivo, línea y lado que `anchor`.
pub fn find_row(lines: &[DiffLine], anchor: &Anchor, fallback: &str) -> Option<usize> {
    (0..lines.len()).find(|&row| {
        anchor_at(lines, row, fallback)
            .is_some_and(|a| a.file == anchor.file && a.line == anchor.line && a.side == anchor.side)
    })
}

/// Sesión a la que van los comentarios de `path` (archivo o carpeta): de las que tienen un agente
/// (`(id, carpeta)`), la de carpeta más profunda que contiene a `path`; a igualdad, la primera
/// (quien llama pone primero la activa).
pub fn best_session(path: &str, candidates: &[(u64, String)]) -> Option<u64> {
    let target = dir_key(path);
    candidates
        .iter()
        .filter_map(|(id, dir)| {
            let dir = dir_key(dir);
            let inside = target == dir
                || target
                    .strip_prefix(dir.as_str())
                    .is_some_and(|rest| rest.starts_with(['\\', '/']));
            inside.then_some((*id, dir.len()))
        })
        .fold(None, |best: Option<(u64, usize)>, (id, len)| match best {
            Some((_, b)) if b >= len => best,
            _ => Some((id, len)),
        })
        .map(|(id, _)| id)
}

/// Bloque Markdown para el agente: una línea por comentario (`archivo:línea — comentario`) con la
/// línea citada debajo.
pub fn to_markdown(comments: &[&Comment], lang: Lang) -> String {
    let mut out = String::from(tr(lang, T::NotesIntro));
    out.push_str("\n\n");
    for c in comments {
        let old = match c.anchor.side {
            Side::Old => format!(" ({})", tr(lang, T::NotesRemovedLine)),
            Side::New => String::new(),
        };
        let _ = writeln!(out, "- `{}`{old} — {}", c.anchor.place(), one_paragraph(&c.text));
        if !c.anchor.quote.is_empty() {
            let _ = writeln!(out, "  > {}", c.anchor.quote);
        }
    }
    out
}

/// Un comentario de varias líneas queda en un solo renglón de la lista (sin saltos que el agente
/// pueda tomar como Enter).
fn one_paragraph(text: &str) -> String {
    text.lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .collect::<Vec<_>>()
        .join(" ")
}

#[cfg(test)]
mod tests {
    use kuntur_preview::parse_unified;

    use super::*;

    const DIFF: &str = "diff --git a/src/a.rs b/src/a.rs
index 1111111..2222222 100644
--- a/src/a.rs
+++ b/src/a.rs
@@ -1,3 +1,3 @@
 uno
-dos
+DOS
 tres
diff --git a/viejo.txt b/viejo.txt
deleted file mode 100644
--- a/viejo.txt
+++ /dev/null
@@ -1 +0,0 @@
-adiós
";

    #[test]
    fn cada_fila_apunta_a_su_archivo_y_linea() {
        let lines = parse_unified(DIFF);
        // 0..=3 encabezados, 4 @@, 5 contexto, 6 quitada, 7 agregada, 8 contexto.
        assert_eq!(anchor_at(&lines, 0, "x"), None, "los encabezados no se comentan");
        assert_eq!(anchor_at(&lines, 4, "x"), None, "el @@ tampoco");
        let added = anchor_at(&lines, 7, "x").unwrap();
        assert_eq!(
            (added.file.as_str(), added.line, added.side, added.quote.as_str()),
            ("src/a.rs", 2, Side::New, "DOS")
        );
        let removed = anchor_at(&lines, 6, "x").unwrap();
        assert_eq!((removed.line, removed.side), (2, Side::Old));
        assert_eq!(anchor_at(&lines, 8, "x").unwrap().place(), "src/a.rs:3");
        // Archivo borrado: `+++ /dev/null`, vale el `---`.
        let last = lines.len() - 1;
        assert_eq!(anchor_at(&lines, last, "x").unwrap().place(), "viejo.txt:1");
    }

    #[test]
    fn sin_encabezado_de_git_usa_el_nombre_de_la_pestana() {
        let lines = kuntur_preview::diff_texts("a\nb\n", "a\nB\n", 3);
        let row = lines.iter().position(|l| l.kind == DiffLineKind::Added).unwrap();
        assert_eq!(anchor_at(&lines, row, "notas.txt").unwrap().place(), "notas.txt:2");
    }

    #[test]
    fn al_recalcular_el_diff_cada_comentario_busca_su_linea() {
        let lines = parse_unified(DIFF);
        let mut c = Comments::default();
        let a = anchor_at(&lines, 7, "x").unwrap();
        c.put(1, 7, a, "ok").unwrap();
        let gone = anchor_at(&lines, 6, "x").unwrap();
        c.put(1, 6, gone, "se va").unwrap();
        // En el diff nuevo la agregada está en otra fila y ya no está la quitada.
        let nuevo = "diff --git a/src/a.rs b/src/a.rs\nindex 1..2 100644\n--- a/src/a.rs\n+++ b/src/a.rs\n@@ -1,2 +1,2 @@\n uno\n+DOS\n";
        let lines2 = parse_unified(nuevo);
        c.relocate(1, |a| find_row(&lines2, a, "x"));
        assert_eq!(c.len(), 1);
        assert_eq!(c.of_tab(1)[0].row, 6);
    }

    #[test]
    fn los_comentarios_van_al_agente_de_esa_carpeta() {
        let s = vec![
            (1, r"C:\proy".to_string()),
            (2, r"C:\proy\web-claude-1".to_string()),
            (3, r"C:\otro".to_string()),
        ];
        assert_eq!(best_session(r"C:\proy\web-claude-1\src\a.rs", &s), Some(2));
        assert_eq!(best_session(r"c:\PROY\web\a.rs", &s), Some(1));
        assert_eq!(best_session(r"C:\proy\web-claude-1", &s), Some(2));
        assert_eq!(
            best_session(r"C:\proyecto\a.rs", &s),
            None,
            "no basta con el mismo comienzo"
        );
        assert_eq!(best_session(r"D:\x", &s), None);
    }

    fn anchor(line: u32) -> Anchor {
        Anchor {
            file: "src/a.rs".into(),
            line,
            side: Side::New,
            quote: format!("línea {line}"),
        }
    }

    #[test]
    fn agregar_editar_y_borrar() {
        let mut c = Comments::default();
        let id = c.put(1, 7, anchor(2), "  renombrar  ").unwrap().unwrap();
        assert_eq!(c.get(id).unwrap().text, "renombrar");
        // Otra vez en la misma fila: se edita, no se duplica.
        assert_eq!(c.put(1, 7, anchor(2), "mejor `dos`").unwrap(), Some(id));
        assert_eq!(c.len(), 1);
        assert_eq!(c.at(1, 7).unwrap().text, "mejor `dos`");
        // Vacío: se borra.
        assert_eq!(c.put(1, 7, anchor(2), "   ").unwrap(), None);
        assert_eq!(c.len(), 0);
        assert_eq!(c.put(1, 8, anchor(3), "").unwrap(), None, "vacío no se guarda");
        let a = c.put(1, 8, anchor(3), "a").unwrap().unwrap();
        c.put(2, 8, anchor(3), "b").unwrap();
        assert_eq!(c.of_tab(1).len(), 1);
        assert!(c.remove(a));
        assert!(!c.remove(a));
        c.forget_tab(2);
        assert_eq!(c.len(), 0);
    }

    #[test]
    fn la_lista_esta_acotada() {
        let mut c = Comments::default();
        for row in 0..MAX_COMMENTS {
            c.put(1, row, anchor(1), "x").unwrap();
        }
        assert_eq!(c.put(1, MAX_COMMENTS, anchor(1), "uno más"), Err(Full));
        // Editar uno que ya está sí se puede.
        assert!(c.put(1, 0, anchor(1), "editado").is_ok());
        let long = "x".repeat(MAX_TEXT + 50);
        c.put(1, 1, anchor(1), &long).unwrap();
        assert_eq!(c.at(1, 1).unwrap().text.chars().count(), MAX_TEXT);
    }

    #[test]
    fn bloque_markdown_para_el_agente() {
        let mut c = Comments::default();
        c.put(1, 7, anchor(12), "renombra esta variable\ny usa `u32`").unwrap();
        let mut old = anchor(4);
        old.side = Side::Old;
        old.quote = String::new();
        c.put(1, 3, old, "no la borres").unwrap();
        let list = c.of_tab(1);
        assert_eq!(
            to_markdown(&list, Lang::Es),
            "Comentarios de revisión sobre los cambios:\n\n\
             - `src/a.rs:12` — renombra esta variable y usa `u32`\n  > línea 12\n\
             - `src/a.rs:4` (línea quitada) — no la borres\n"
        );
        assert!(to_markdown(&list, Lang::En).starts_with("Review comments on the changes:"));
    }
}

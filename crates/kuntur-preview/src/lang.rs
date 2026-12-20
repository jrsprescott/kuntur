//! Lenguaje de un archivo para colorearlo: primero `syntect` con las gramáticas de `bat` (`two-face`,
//! unos 200 lenguajes: HTML, Vue, Dockerfile, SQL, Go, Kotlin, Svelte…), y si no lo conoce, el
//! tokenizador propio de [`crate::highlight`].
//!
//! Syntect nombra lo que reconoce con *scopes* de `TextMate` (`keyword.control.rust`,
//! `string.quoted.double`); aquí se traducen a las ocho clases de [`TokenKind`], así los colores
//! siguen al tema de Kuntur (sección `[syntax]`) y no a un tema de syntect.
//!
//! Las expresiones regulares van con Oniguruma (el motor de syntect por omisión): frente a
//! `fancy-regex` colorea Rust 2-3 veces más rápido y Markdown 4 veces, y gasta menos memoria; a
//! cambio, el estado del análisis no puede pasar de un hilo a otro (cada hilo crea el suyo).
//!
//! **Rendimiento** (medido en `tests/rendimiento.rs`): syntect colorea ~0,4-1,4 MB/s, así que
//! recolorear todo en cada tecla no cabe en un cuadro pasados ~16 KB. El editor usa [`Highlighter`], que
//! recuerda el estado del analizador al comienzo de cada línea y solo vuelve a analizar desde la
//! línea editada hasta que el estado coincide otra vez con el anterior (casi siempre 1 o 2 líneas).

use std::collections::HashMap;
use std::hash::{DefaultHasher, Hash as _, Hasher as _};
use std::ops::Range;
use std::path::Path;
use std::sync::LazyLock;
use std::time::{Duration, Instant};

use syntect::parsing::{ParseState, Scope, ScopeStack, SyntaxReference, SyntaxSet};

use crate::highlight::{Span, Syntax, TokenKind, highlight_lines};

/// Leer las gramáticas lleva decenas de milisegundos: una vez, la primera vez que hacen falta.
static SYNTAXES: LazyLock<SyntaxSet> = LazyLock::new(two_face::syntax::extra_newlines);

/// Más grande que esto (en bytes), colorear todo de una vez con syntect tardaría más de medio
/// segundo: se usa el tokenizador propio del lenguaje (si lo hay).
pub const MAX_SYNTECT_BYTES: usize = 160 * 1024;

/// Tiempo máximo para colorear de una vez con syntect (algunas gramáticas, como Markdown, son
/// mucho más lentas que otras): pasado, se usa el tokenizador propio.
const WHOLE_FILE_TIME: Duration = Duration::from_millis(400);

/// Con qué se colorea un archivo.
#[derive(Clone, Copy, Debug)]
pub enum Lang {
    /// Gramática de syntect y, para textos muy grandes, el tokenizador propio del mismo lenguaje.
    Syntect(&'static SyntaxReference, Option<Syntax>),
    Builtin(Syntax),
}

impl PartialEq for Lang {
    fn eq(&self, other: &Self) -> bool {
        match (self, other) {
            (Lang::Syntect(a, _), Lang::Syntect(b, _)) => a.name == b.name,
            (Lang::Builtin(a), Lang::Builtin(b)) => a == b,
            _ => false,
        }
    }
}

impl Lang {
    /// El lenguaje por el nombre o la extensión del archivo, o por su primera línea (`#!/bin/bash`,
    /// `<?xml`). `None`: texto sin colores.
    pub fn for_path(path: &Path, first_line: &str) -> Option<Self> {
        let builtin = Syntax::for_path(path);
        syntect_for(path, first_line)
            .map(|s| Lang::Syntect(s, builtin))
            .or_else(|| builtin.map(Lang::Builtin))
    }

    /// Nombre del lenguaje (para la barra del editor).
    pub fn name(self) -> &'static str {
        match self {
            Lang::Syntect(s, _) => &s.name,
            Lang::Builtin(s) => s.name(),
        }
    }

    /// Colorea todas las líneas (sin `\n`). Con syntect, un texto muy grande pasa al tokenizador
    /// propio del mismo lenguaje si lo hay, o queda sin colores.
    pub fn highlight_lines<S: AsRef<str>>(self, lines: &[S]) -> Vec<Vec<Span>> {
        match self {
            Lang::Builtin(syntax) => highlight_lines(syntax, lines),
            Lang::Syntect(syntax, builtin) => {
                let bytes: usize = lines.iter().map(|l| l.as_ref().len() + 1).sum();
                let syntect = (bytes <= MAX_SYNTECT_BYTES)
                    .then(|| syntect_lines_within(syntax, lines, WHOLE_FILE_TIME))
                    .flatten();
                match (syntect, builtin) {
                    (Some(spans), _) => spans,
                    (None, Some(builtin)) => highlight_lines(builtin, lines),
                    (None, None) => Vec::new(),
                }
            }
        }
    }

    /// Coloreador incremental para el editor.
    pub fn highlighter(self) -> Highlighter {
        Highlighter(match self {
            Lang::Syntect(syntax, _) => Inner::Syntect(SyntectCache::new(syntax)),
            Lang::Builtin(syntax) => Inner::Builtin {
                syntax,
                spans: Vec::new(),
            },
        })
    }
}

// ── Coloreado incremental ───────────────────────────────────────────────────

/// Estado de syntect al comienzo de una línea.
type LineState = (ParseState, ScopeStack);

/// Resultado de [`Highlighter::update`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Progress {
    /// Todas las líneas tienen sus colores al día.
    Done,
    /// Se acabó el presupuesto: llamar otra vez (más tarde, con el mismo texto) para terminar.
    /// Mientras tanto, las líneas sin analizar conservan los colores que tenían.
    Partial,
}

/// Colores de un texto que cambia de a poco (el editor): cada [`Highlighter::update`] vuelve a
/// analizar solo lo que cambió.
#[derive(Debug)]
pub struct Highlighter(Inner);

#[derive(Debug)]
enum Inner {
    Syntect(SyntectCache),
    /// El tokenizador propio es rápido: se recolorea todo.
    Builtin {
        syntax: Syntax,
        spans: Vec<Vec<Span>>,
    },
}

impl Highlighter {
    /// Pone al día los colores para `lines` (sin `\n`), analizando como mucho `budget` líneas.
    pub fn update<S: AsRef<str>>(&mut self, lines: &[S], budget: usize) -> Progress {
        self.update_with(lines, |parsed| parsed >= budget)
    }

    /// Como [`Highlighter::update`], pero el límite es de tiempo (el editor: lo que quepa en una
    /// tecla sin perder un cuadro).
    pub fn update_for<S: AsRef<str>>(&mut self, lines: &[S], budget: Duration) -> Progress {
        let start = Instant::now();
        self.update_with(lines, |_| start.elapsed() >= budget)
    }

    fn update_with<S: AsRef<str>>(&mut self, lines: &[S], stop: impl FnMut(usize) -> bool) -> Progress {
        match &mut self.0 {
            Inner::Syntect(cache) => cache.update(lines, stop),
            Inner::Builtin { syntax, spans } => {
                *spans = highlight_lines(*syntax, lines);
                Progress::Done
            }
        }
    }

    /// Fragmentos coloreados de cada línea del último [`Highlighter::update`].
    pub fn spans(&self) -> &[Vec<Span>] {
        match &self.0 {
            Inner::Syntect(cache) => &cache.spans,
            Inner::Builtin { spans, .. } => spans,
        }
    }
}

fn line_hash(line: &str) -> u64 {
    let mut h = DefaultHasher::new();
    line.hash(&mut h);
    h.finish()
}

/// Por línea: hash del texto (`None`: pendiente de analizar), colores y estado al comienzo
/// (`starts` tiene una entrada más: el estado al final del texto).
///
/// Las líneas pendientes son siempre el final, desde `stale_from`; de ellas solo vale el estado de
/// la primera (de las demás no se lee nada: su hash `None` impide usarlas para terminar antes).
#[derive(Debug)]
struct SyntectCache {
    syntax: &'static SyntaxReference,
    hashes: Vec<Option<u64>>,
    spans: Vec<Vec<Span>>,
    starts: Vec<Option<LineState>>,
    stale_from: usize,
    kinds: HashMap<Scope, Option<TokenKind>>,
}

impl SyntectCache {
    fn initial(syntax: &SyntaxReference) -> LineState {
        (ParseState::new(syntax), ScopeStack::new())
    }

    fn new(syntax: &'static SyntaxReference) -> Self {
        Self {
            syntax,
            hashes: Vec::new(),
            spans: Vec::new(),
            starts: vec![Some(Self::initial(syntax))],
            stale_from: 0,
            kinds: HashMap::new(),
        }
    }

    /// `stop(líneas analizadas)` dice cuándo dejar el resto pendiente.
    fn update<S: AsRef<str>>(&mut self, lines: &[S], mut stop: impl FnMut(usize) -> bool) -> Progress {
        let new: Vec<u64> = lines.iter().map(|l| line_hash(l.as_ref())).collect();
        let (old_n, new_n) = (self.hashes.len(), new.len());
        // Líneas iguales al comienzo: sus colores y estados siguen valiendo.
        let mut prefix = self
            .hashes
            .iter()
            .zip(&new)
            .take_while(|(o, n)| **o == Some(**n))
            .count();
        let mut state = if let Some(s) = self.starts.get(prefix).cloned().flatten() {
            s
        } else {
            prefix = 0;
            Self::initial(self.syntax)
        };
        // Líneas iguales al final: si se llega a una con el mismo estado que antes, se termina.
        let room = old_n.min(new_n) - prefix;
        let suffix = self.hashes[prefix..]
            .iter()
            .rev()
            .zip(new[prefix..].iter().rev())
            .take(room)
            .take_while(|(o, n)| **o == Some(**n))
            .count();

        let (mut p_hashes, mut p_spans, mut p_starts) = (Vec::new(), Vec::new(), Vec::new());
        let mut failed = false;
        let mut buf = String::new();
        let mut j = prefix;
        loop {
            // `k`: la misma línea antes del cambio (solo en la parte final que no cambió).
            let k = (j >= new_n - suffix && j < new_n).then(|| j + old_n - new_n);
            if !failed
                && let Some(k) = k
                && self.hashes[k].is_some()
                && self.starts[k].as_ref() == Some(&state)
            {
                // Desde aquí todo sigue igual que antes (las pendientes, pendientes: están después
                // de `k`, porque `k` no lo es).
                self.hashes.splice(prefix..k, p_hashes);
                self.spans.splice(prefix..k, p_spans);
                self.starts.splice(prefix..k, p_starts);
                self.stale_from = self.stale_from + j - k;
                return if self.stale_from < new_n {
                    Progress::Partial
                } else {
                    Progress::Done
                };
            }
            if j == new_n {
                p_starts.push((!failed).then_some(state));
                self.hashes.splice(prefix..old_n, p_hashes);
                self.spans.splice(prefix..old_n, p_spans);
                self.starts.splice(prefix..=old_n, p_starts);
                self.stale_from = new_n;
                return Progress::Done;
            }
            if j > prefix && stop(j - prefix) {
                // Lo que falta queda pendiente. La parte final que no cambió se queda en su lugar
                // con los colores que tenía (sin mover ni liberar miles de entradas en una tecla);
                // las líneas nuevas del medio, sin colores hasta que se analicen.
                let mid_end = j.max(new_n - suffix);
                let k_mid = mid_end + old_n - new_n;
                for h in &mut self.hashes[k_mid..old_n] {
                    *h = None;
                }
                let middle = mid_end - j;
                let start_j = (!failed).then_some(state);
                p_hashes.extend(std::iter::repeat_n(None, middle));
                p_spans.extend(std::iter::repeat_with(Vec::new).take(middle));
                if middle > 0 {
                    p_starts.push(start_j);
                    p_starts.extend(std::iter::repeat_n(None, middle - 1));
                } else {
                    self.starts[k_mid] = start_j;
                }
                self.hashes.splice(prefix..k_mid, p_hashes);
                self.spans.splice(prefix..k_mid, p_spans);
                self.starts.splice(prefix..k_mid, p_starts);
                self.stale_from = j;
                return Progress::Partial;
            }
            let start = (!failed).then(|| state.clone());
            let spans = if failed {
                Vec::new()
            } else if let Some(spans) = parse_line(&mut state, lines[j].as_ref(), &mut self.kinds, &mut buf) {
                spans
            } else {
                failed = true;
                Vec::new()
            };
            p_hashes.push(Some(new[j]));
            p_spans.push(spans);
            p_starts.push(start);
            j += 1;
        }
    }
}

fn syntect_for(path: &Path, first_line: &str) -> Option<&'static SyntaxReference> {
    let set = &*SYNTAXES;
    let name = path.file_name()?.to_str()?;
    let ext = path.extension().and_then(|e| e.to_str());
    // Nombre completo primero (`Dockerfile`, `Makefile`, `.gitignore`, `CMakeLists.txt`), luego la
    // extensión, luego el nombre sin el punto inicial (`.env` → `env`), y al final la primera línea.
    [Some(name), ext, name.strip_prefix('.')]
        .into_iter()
        .flatten()
        .find_map(|token| {
            set.find_syntax_by_extension(token)
                .or_else(|| set.find_syntax_by_extension(&token.to_ascii_lowercase()))
        })
        .or_else(|| set.find_syntax_by_first_line(first_line))
        .filter(|s| s.name != "Plain Text")
}

/// Clase de un *scope* de `TextMate`: el primero de la lista que sea prefijo (por segmentos).
fn kind_for_scope(scope: &str) -> Option<TokenKind> {
    const RULES: &[(&str, TokenKind)] = &[
        ("comment", TokenKind::Comment),
        ("punctuation.definition.comment", TokenKind::Comment),
        ("string.other.link", TokenKind::Function),
        ("markup.underline.link", TokenKind::Comment),
        ("string", TokenKind::String),
        ("markup.raw", TokenKind::String),
        ("markup.inline.raw", TokenKind::String),
        ("constant.character", TokenKind::String),
        ("constant.numeric", TokenKind::Number),
        ("keyword.other.unit", TokenKind::Number),
        ("constant.language", TokenKind::Keyword),
        ("constant.other", TokenKind::Number),
        ("support.constant", TokenKind::Number),
        ("keyword.operator", TokenKind::Operator),
        ("punctuation.definition.tag", TokenKind::Operator),
        ("punctuation.definition.list", TokenKind::Operator),
        ("markup.list", TokenKind::Operator),
        ("meta.separator", TokenKind::Operator),
        ("keyword", TokenKind::Keyword),
        ("storage", TokenKind::Keyword),
        ("variable.language", TokenKind::Keyword),
        ("markup.heading", TokenKind::Keyword),
        ("entity.name.section", TokenKind::Keyword),
        ("entity.name.tag", TokenKind::Keyword),
        ("entity.other.attribute-name", TokenKind::Function),
        ("entity.name.function", TokenKind::Function),
        ("support.function", TokenKind::Function),
        ("variable.function", TokenKind::Function),
        ("markup.bold", TokenKind::Function),
        ("markup.italic", TokenKind::Function),
        ("entity.name.type", TokenKind::Type),
        ("entity.name.class", TokenKind::Type),
        ("entity.name.struct", TokenKind::Type),
        ("entity.name.enum", TokenKind::Type),
        ("entity.name.namespace", TokenKind::Type),
        ("entity.other.inherited-class", TokenKind::Type),
        ("support.type", TokenKind::Type),
        ("support.class", TokenKind::Type),
        ("markup.quote", TokenKind::Comment),
        ("variable.parameter", TokenKind::Variable),
        ("variable.other.readwrite", TokenKind::Variable),
        ("punctuation.definition.variable", TokenKind::Variable),
        ("entity.name.label", TokenKind::Variable),
        ("entity.name.key", TokenKind::Variable),
        ("support.type.property-name", TokenKind::Variable),
    ];
    RULES.iter().find_map(|&(prefix, kind)| {
        let rest = scope.strip_prefix(prefix)?;
        (rest.is_empty() || rest.starts_with('.')).then_some(kind)
    })
}

/// Clase del fragmento según la pila de *scopes* (el más interno que tenga clase).
fn kind_for_stack(stack: &ScopeStack, cache: &mut HashMap<Scope, Option<TokenKind>>) -> Option<TokenKind> {
    stack
        .as_slice()
        .iter()
        .rev()
        .find_map(|s| *cache.entry(*s).or_insert_with(|| kind_for_scope(&s.build_string())))
}

fn push(out: &mut Vec<Span>, range: Range<usize>, kind: TokenKind) {
    if range.is_empty() {
        return;
    }
    if let Some(last) = out.last_mut()
        && last.kind == kind
        && last.range.end == range.start
    {
        last.range.end = range.end;
        return;
    }
    out.push(Span { range, kind });
}

/// Colores de una línea (sin `\n`) avanzando el estado; `None` si la gramática falla.
fn parse_line(
    (state, stack): &mut LineState,
    line: &str,
    kinds: &mut HashMap<Scope, Option<TokenKind>>,
    buf: &mut String,
) -> Option<Vec<Span>> {
    buf.clear();
    buf.push_str(line);
    buf.push('\n');
    let ops = state.parse_line(buf, &SYNTAXES).ok()?;
    let mut out = Vec::new();
    let mut pos = 0;
    for (at, op) in ops {
        let at = at.min(line.len());
        if at > pos {
            if let Some(kind) = kind_for_stack(stack, kinds) {
                push(&mut out, pos..at, kind);
            }
            pos = at;
        }
        stack.apply(&op).ok()?;
    }
    if pos < line.len()
        && let Some(kind) = kind_for_stack(stack, kinds)
    {
        push(&mut out, pos..line.len(), kind);
    }
    Some(out)
}

/// Colorea todas las líneas de una vez. Si la gramática falla, el resto queda sin colores (mejor
/// que a medias).
#[cfg(test)]
fn syntect_lines<S: AsRef<str>>(syntax: &'static SyntaxReference, lines: &[S]) -> Vec<Vec<Span>> {
    let mut cache = SyntectCache::new(syntax);
    cache.update(lines, |_| false);
    cache.spans
}

/// Como `syntect_lines`, pero `None` si tarda más de `limit`.
fn syntect_lines_within<S: AsRef<str>>(
    syntax: &'static SyntaxReference,
    lines: &[S],
    limit: Duration,
) -> Option<Vec<Vec<Span>>> {
    let start = Instant::now();
    let mut cache = SyntectCache::new(syntax);
    (cache.update(lines, |_| start.elapsed() >= limit) == Progress::Done).then_some(cache.spans)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lang(name: &str, first: &str) -> Option<&'static str> {
        Lang::for_path(Path::new(name), first).map(Lang::name)
    }

    fn tokens(name: &str, text: &str) -> Vec<(String, TokenKind)> {
        let lang = Lang::for_path(Path::new(name), "").unwrap();
        let lines: Vec<&str> = text.lines().collect();
        lang.highlight_lines(&lines)
            .iter()
            .zip(&lines)
            .flat_map(|(spans, line)| spans.iter().map(|s| (line[s.range.clone()].to_owned(), s.kind)))
            .collect()
    }

    #[test]
    fn reconoce_muchos_lenguajes() {
        assert_eq!(lang("main.rs", ""), Some("Rust"));
        assert_eq!(lang("App.vue", ""), Some("Vue Component"));
        assert_eq!(lang("Dockerfile", ""), Some("Dockerfile"));
        assert_eq!(lang("main.go", ""), Some("Go"));
        assert_eq!(lang("consulta.sql", ""), Some("SQL"));
        assert_eq!(lang("script.ps1", ""), Some("PowerShell"));
        assert_eq!(lang("index.html", ""), Some("HTML"));
        assert_eq!(lang("README.md", ""), Some("Markdown"));
        // Sin extensión: por la primera línea.
        assert_eq!(lang("instalar", "#!/bin/bash"), Some("Bourne Again Shell (bash)"));
        assert_eq!(lang("notas.txt", "hola"), None);
    }

    #[test]
    fn traduce_scopes_a_las_clases_del_tema() {
        assert_eq!(
            kind_for_scope("comment.line.double-slash.rust"),
            Some(TokenKind::Comment)
        );
        assert_eq!(kind_for_scope("keyword.operator.arithmetic"), Some(TokenKind::Operator));
        assert_eq!(kind_for_scope("keyword.control.rust"), Some(TokenKind::Keyword));
        assert_eq!(kind_for_scope("string.quoted.double"), Some(TokenKind::String));
        assert_eq!(kind_for_scope("entity.name.function.rust"), Some(TokenKind::Function));
        // Por segmentos: `stringify` no es `string`.
        assert_eq!(kind_for_scope("stringify.x"), None);
        assert_eq!(kind_for_scope("meta.block"), None);
    }

    #[test]
    fn colorea_con_syntect() {
        let t = tokens("a.rs", "fn main() { let x = \"hola\"; } // fin");
        assert!(t.contains(&("fn".into(), TokenKind::Keyword)), "{t:?}");
        assert!(t.contains(&("main".into(), TokenKind::Function)), "{t:?}");
        assert!(
            t.iter().any(|(s, k)| *k == TokenKind::String && s.contains("hola")),
            "{t:?}"
        );
        assert!(
            t.iter().any(|(s, k)| *k == TokenKind::Comment && s.contains("fin")),
            "{t:?}"
        );

        let t = tokens("a.html", "<a href=\"x\">hola</a>");
        assert!(t.contains(&("a".into(), TokenKind::Keyword)), "{t:?}");
        assert!(t.contains(&("href".into(), TokenKind::Function)), "{t:?}");
    }

    /// Aplica cada versión al coloreador incremental (con poco presupuesto, terminando como lo hace
    /// el editor) y compara con colorear todo desde cero.
    #[test]
    fn incremental_igual_que_desde_cero() {
        let base = include_str!("../tests/datos/ejemplo.rs");
        let lang = Lang::for_path(Path::new("a.rs"), "").unwrap();
        let Lang::Syntect(syntax, _) = lang else {
            panic!("Rust debe ir por syntect");
        };
        let mut versions: Vec<String> = vec![base.to_owned()];
        let lines: Vec<&str> = base.lines().collect();
        let mid = lines.len() / 2;
        let edit = |f: &dyn Fn(&mut Vec<String>)| {
            let mut l: Vec<String> = lines.iter().map(|s| (*s).to_owned()).collect();
            f(&mut l);
            l.join("\n")
        };
        versions.push(edit(&|l| l[mid].push_str(" let z = 1;")));
        versions.push(edit(&|l| l.insert(mid, "// nueva línea".into())));
        versions.push(edit(&|l| {
            l.remove(mid);
        }));
        // Abrir un comentario de bloque cambia el color de todo lo que sigue…
        versions.push(edit(&|l| l.insert(3, "/*".into())));
        // …y cerrarlo lo devuelve.
        versions.push(edit(&|l| l.insert(3, "/* */".into())));
        versions.push(String::new());
        versions.push(base.to_owned());

        let mut h = lang.highlighter();
        for budget in [usize::MAX, 7, 1] {
            for v in &versions {
                let ls: Vec<&str> = v.split('\n').collect();
                while h.update(&ls, budget) == Progress::Partial {}
                assert_eq!(h.spans(), syntect_lines(syntax, &ls).as_slice(), "presupuesto {budget}");
            }
        }

        // Una tecla arriba mientras el resto está pendiente: no da por terminado lo pendiente.
        let ls: Vec<&str> = versions[4].split('\n').collect();
        assert_eq!(h.update(&ls, 2), Progress::Partial);
        let mut edited: Vec<String> = ls.iter().map(|s| (*s).to_owned()).collect();
        edited[0].push_str(" // x");
        let ls: Vec<&str> = edited.iter().map(String::as_str).collect();
        assert_eq!(h.update(&ls, 2), Progress::Partial);
        while h.update(&ls, 5) == Progress::Partial {}
        assert_eq!(h.spans(), syntect_lines(syntax, &ls).as_slice());
    }

    #[test]
    fn una_tecla_reanaliza_pocas_lineas() {
        let base = include_str!("../tests/datos/ejemplo.rs").repeat(20);
        let mut ls: Vec<&str> = base.split('\n').collect();
        let mut h = Lang::for_path(Path::new("a.rs"), "").unwrap().highlighter();
        while h.update(&ls, usize::MAX) == Progress::Partial {}
        // Con presupuesto de 3 líneas, cambiar una línea en el medio termina de una.
        let changed = format!("{} x", ls[ls.len() / 2]);
        let mid = ls.len() / 2;
        ls[mid] = &changed;
        assert_eq!(h.update(&ls, 3), Progress::Done);
    }

    #[test]
    fn los_rangos_caen_en_limites_de_caracter() {
        let text = "// año ñandú 日本\nlet s = \"café\";";
        let lines: Vec<&str> = text.lines().collect();
        let spans = Lang::for_path(Path::new("x.rs"), "").unwrap().highlight_lines(&lines);
        for (line, spans) in lines.iter().zip(spans) {
            for s in spans {
                assert!(line.is_char_boundary(s.range.start) && line.is_char_boundary(s.range.end));
            }
        }
    }
}

//! Colores de sintaxis para la vista previa y el vistazo rápido: un tokenizador ligero, por líneas,
//! que reconoce palabras clave, cadenas, comentarios, números, tipos, funciones, variables y
//! operadores según la extensión del archivo. No es un analizador completo (no hace falta para
//! leer código de un vistazo) y no agrega dependencias pesadas.
//!
//! Los rangos son de bytes sobre cada línea y siempre caen en límites de carácter (empiezan y
//! terminan en un carácter ASCII o en el final de la línea), así que la UI puede usarlos tal cual.

use std::ops::Range;
use std::path::Path;

/// Clase de un fragmento coloreado (cada una es un color de la sección `[syntax]` del tema).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum TokenKind {
    Keyword,
    Function,
    String,
    Comment,
    Number,
    Type,
    Variable,
    Operator,
}

/// Un fragmento coloreado de una línea (lo que no está en ningún fragmento va con el color del texto).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Span {
    pub range: Range<usize>,
    pub kind: TokenKind,
}

/// Lenguajes que se colorean.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Syntax {
    Rust,
    Python,
    /// JavaScript y TypeScript (también JSX/TSX).
    JavaScript,
    Json,
    Toml,
    /// INI, CFG, CONF: como TOML, con `;` también de comentario.
    Ini,
    Yaml,
    Markdown,
    PowerShell,
    /// sh, bash, zsh.
    Shell,
    /// C, C++, C#, Java, Kotlin, Go.
    CLike,
    /// HTML, XML, SVG, Vue, Svelte, XAML: etiquetas, atributos, cadenas y comentarios.
    Markup,
    /// CSS, SCSS, Less.
    Css,
    Sql,
    /// Archivos por lotes de Windows (`.bat`, `.cmd`).
    Batch,
    Lua,
    /// Ruby, Perl, R, Dockerfile, Makefile: comentarios con `#` y palabras clave comunes.
    Script,
    /// PHP (como C, con variables `$x`).
    Php,
}

impl Syntax {
    /// El lenguaje de un archivo por su extensión (o su nombre, para los que no tienen).
    pub fn for_path(path: &Path) -> Option<Self> {
        let name = path.file_name()?.to_str()?.to_ascii_lowercase();
        if name == "cargo.lock" {
            return Some(Self::Toml);
        }
        // `.env`, `.env.local`, `.env.production`…: claves y valores, como INI.
        if name == ".env" || name.starts_with(".env.") {
            return Some(Self::Ini);
        }
        if name == "dockerfile" || name.starts_with("dockerfile.") || name == "makefile" || name == "gemfile" {
            return Some(Self::Script);
        }
        let ext = path.extension()?.to_str()?.to_ascii_lowercase();
        Some(match ext.as_str() {
            "rs" => Self::Rust,
            "py" | "pyw" | "pyi" => Self::Python,
            "js" | "mjs" | "cjs" | "jsx" | "ts" | "mts" | "cts" | "tsx" => Self::JavaScript,
            "json" | "jsonc" | "json5" => Self::Json,
            "toml" => Self::Toml,
            "ini" | "cfg" | "conf" | "env" | "properties" | "editorconfig" | "gitconfig" => Self::Ini,
            "yaml" | "yml" => Self::Yaml,
            "md" | "markdown" => Self::Markdown,
            "ps1" | "psm1" | "psd1" => Self::PowerShell,
            "sh" | "bash" | "zsh" => Self::Shell,
            "c" | "h" | "cpp" | "hpp" | "cc" | "cxx" | "cs" | "java" | "kt" | "kts" | "go" | "swift" | "dart"
            | "scala" => Self::CLike,
            "html" | "htm" | "xhtml" | "xml" | "svg" | "vue" | "svelte" | "xaml" | "csproj" | "vbproj" | "props"
            | "targets" | "plist" | "resx" | "config" | "wxs" | "manifest" => Self::Markup,
            "css" | "scss" | "sass" | "less" => Self::Css,
            "sql" => Self::Sql,
            "bat" | "cmd" => Self::Batch,
            "lua" => Self::Lua,
            "rb" | "pl" | "pm" | "r" | "dockerfile" | "mk" | "cmake" | "gitignore" | "gitattributes"
            | "dockerignore" => Self::Script,
            "php" => Self::Php,
            _ => return None,
        })
    }

    /// Nombre del lenguaje (para la barra del editor).
    pub fn name(self) -> &'static str {
        match self {
            Self::Rust => "Rust",
            Self::Python => "Python",
            Self::JavaScript => "JavaScript",
            Self::Json => "JSON",
            Self::Toml => "TOML",
            Self::Ini => "INI",
            Self::Yaml => "YAML",
            Self::Markdown => "Markdown",
            Self::PowerShell => "PowerShell",
            Self::Shell => "Shell",
            Self::CLike => "C",
            Self::Markup => "HTML/XML",
            Self::Css => "CSS",
            Self::Sql => "SQL",
            Self::Batch => "Batch",
            Self::Lua => "Lua",
            Self::Script => "Script",
            Self::Php => "PHP",
        }
    }

    fn spec(self) -> &'static Spec {
        match self {
            Self::Rust => &RUST,
            Self::Python => &PYTHON,
            Self::JavaScript => &JAVASCRIPT,
            Self::Json => &JSON,
            Self::Toml => &TOML,
            Self::Ini => &INI,
            Self::Yaml => &YAML,
            // Markdown y Markup tienen su propio recorrido (`markdown_line`, `markup_line`); esta
            // tabla no se usa.
            Self::Markdown | Self::Markup => &PLAIN,
            Self::PowerShell => &POWERSHELL,
            Self::Shell => &SHELL,
            Self::CLike => &CLIKE,
            Self::Css => &CSS,
            Self::Sql => &SQL,
            Self::Batch => &BATCH,
            Self::Lua => &LUA,
            Self::Script => &SCRIPT,
            Self::Php => &PHP,
        }
    }
}

/// Colorea todas las líneas de un archivo (los comentarios de bloque, las cadenas de varias líneas
/// y los bloques de código de Markdown siguen de una línea a la otra).
pub fn highlight_lines<S: AsRef<str>>(syntax: Syntax, lines: &[S]) -> Vec<Vec<Span>> {
    let mut carry = Carry::None;
    lines
        .iter()
        .map(|line| {
            let mut out = Vec::new();
            if syntax == Syntax::Markdown {
                markdown_line(line.as_ref(), &mut carry, &mut out);
            } else if syntax == Syntax::Markup {
                markup_line(line.as_ref(), &mut carry, &mut out);
            } else {
                code_line(syntax.spec(), line.as_ref(), &mut carry, &mut out);
            }
            out
        })
        .collect()
}

// ── Tablas por lenguaje ─────────────────────────────────────────────────────

/// Un tipo de cadena: cómo abre, cómo cierra, con qué se escapa y si puede seguir en otra línea.
struct Quote {
    open: &'static str,
    close: &'static str,
    escape: Option<u8>,
    multiline: bool,
}

const fn q(open: &'static str, close: &'static str, escape: Option<u8>, multiline: bool) -> Quote {
    Quote {
        open,
        close,
        escape,
        multiline,
    }
}

#[expect(
    clippy::struct_excessive_bools,
    reason = "tabla constante de rasgos de cada lenguaje"
)]
struct Spec {
    line_comments: &'static [&'static str],
    block_comment: Option<(&'static str, &'static str)>,
    quotes: &'static [Quote],
    keywords: &'static [&'static str],
    /// Tipos incorporados (`i32`, `str`…).
    types: &'static [&'static str],
    /// Las palabras clave no distinguen mayúsculas (`PowerShell`).
    ignore_case: bool,
    /// `$var`, `${var}`, `$env:PATH`.
    dollar_vars: bool,
    /// Una palabra que empieza con mayúscula es un tipo (`String`, `HashMap`).
    caps_are_types: bool,
    /// `nombre!` es una macro (Rust).
    macros: bool,
    /// `'a` es un tiempo de vida y `'x'` un carácter (Rust).
    lifetimes: bool,
    /// `@decorador` (Python).
    decorators: bool,
    /// El guion vale dentro de una palabra (`gpui-kit`, `Get-ChildItem`).
    dashed_words: bool,
    /// Una palabra con guion es un comando (`Get-ChildItem`) y `-Path` un parámetro (`PowerShell`).
    cmdlets: bool,
    /// Lo que va antes de este carácter es una clave (`clave = valor`, `"clave": valor`).
    key_suffix: Option<u8>,
    /// `[sección]` al comienzo de la línea es un encabezado (TOML, INI).
    section_headers: bool,
}

const PLAIN: Spec = Spec {
    line_comments: &[],
    block_comment: None,
    quotes: &[],
    keywords: &[],
    types: &[],
    ignore_case: false,
    dollar_vars: false,
    caps_are_types: false,
    macros: false,
    lifetimes: false,
    decorators: false,
    dashed_words: false,
    cmdlets: false,
    key_suffix: None,
    section_headers: false,
};

const RUST: Spec = Spec {
    line_comments: &["//"],
    block_comment: Some(("/*", "*/")),
    quotes: &[q("\"", "\"", Some(b'\\'), true)],
    keywords: &[
        "as", "async", "await", "break", "const", "continue", "crate", "dyn", "else", "enum", "extern", "false", "fn",
        "for", "if", "impl", "in", "let", "loop", "match", "mod", "move", "mut", "pub", "ref", "return", "self",
        "Self", "static", "struct", "super", "trait", "true", "type", "unsafe", "use", "where", "while",
    ],
    types: &[
        "bool", "char", "str", "u8", "u16", "u32", "u64", "u128", "usize", "i8", "i16", "i32", "i64", "i128", "isize",
        "f32", "f64",
    ],
    caps_are_types: true,
    macros: true,
    lifetimes: true,
    ..PLAIN
};

const PYTHON: Spec = Spec {
    line_comments: &["#"],
    quotes: &[
        q("\"\"\"", "\"\"\"", Some(b'\\'), true),
        q("'''", "'''", Some(b'\\'), true),
        q("\"", "\"", Some(b'\\'), false),
        q("'", "'", Some(b'\\'), false),
    ],
    keywords: &[
        "and", "as", "assert", "async", "await", "break", "class", "continue", "def", "del", "elif", "else", "except",
        "False", "finally", "for", "from", "global", "if", "import", "in", "is", "lambda", "None", "nonlocal", "not",
        "or", "pass", "raise", "return", "self", "True", "try", "while", "with", "yield",
    ],
    types: &[
        "int", "float", "str", "bool", "list", "dict", "set", "tuple", "bytes", "object",
    ],
    caps_are_types: true,
    decorators: true,
    ..PLAIN
};

const JAVASCRIPT: Spec = Spec {
    line_comments: &["//"],
    block_comment: Some(("/*", "*/")),
    quotes: &[
        q("`", "`", Some(b'\\'), true),
        q("\"", "\"", Some(b'\\'), false),
        q("'", "'", Some(b'\\'), false),
    ],
    keywords: &[
        "async",
        "await",
        "break",
        "case",
        "catch",
        "class",
        "const",
        "continue",
        "default",
        "delete",
        "do",
        "else",
        "enum",
        "export",
        "extends",
        "false",
        "finally",
        "for",
        "from",
        "function",
        "if",
        "implements",
        "import",
        "in",
        "instanceof",
        "interface",
        "let",
        "new",
        "null",
        "of",
        "return",
        "static",
        "super",
        "switch",
        "this",
        "throw",
        "true",
        "try",
        "type",
        "typeof",
        "undefined",
        "var",
        "void",
        "while",
        "yield",
    ],
    types: &["any", "boolean", "never", "number", "string", "unknown", "void"],
    caps_are_types: true,
    ..PLAIN
};

const JSON: Spec = Spec {
    line_comments: &["//"],
    block_comment: Some(("/*", "*/")),
    quotes: &[q("\"", "\"", Some(b'\\'), false)],
    keywords: &["true", "false", "null"],
    key_suffix: Some(b':'),
    ..PLAIN
};

const TOML: Spec = Spec {
    line_comments: &["#"],
    quotes: &[
        q("\"\"\"", "\"\"\"", Some(b'\\'), true),
        q("'''", "'''", None, true),
        q("\"", "\"", Some(b'\\'), false),
        q("'", "'", None, false),
    ],
    keywords: &["true", "false", "inf", "nan"],
    dashed_words: true,
    key_suffix: Some(b'='),
    section_headers: true,
    ..PLAIN
};

const INI: Spec = Spec {
    line_comments: &["#", ";"],
    ..TOML
};

const YAML: Spec = Spec {
    line_comments: &["#"],
    quotes: &[q("\"", "\"", Some(b'\\'), false), q("'", "'", None, false)],
    keywords: &["true", "false", "null", "yes", "no", "on", "off"],
    dashed_words: true,
    key_suffix: Some(b':'),
    ..PLAIN
};

const POWERSHELL: Spec = Spec {
    line_comments: &["#"],
    block_comment: Some(("<#", "#>")),
    quotes: &[q("\"", "\"", Some(b'`'), true), q("'", "'", None, true)],
    keywords: &[
        "begin", "break", "catch", "class", "continue", "do", "else", "elseif", "end", "enum", "exit", "filter",
        "finally", "for", "foreach", "function", "if", "in", "param", "process", "return", "switch", "throw", "trap",
        "try", "until", "using", "while",
    ],
    ignore_case: true,
    dollar_vars: true,
    dashed_words: true,
    cmdlets: true,
    ..PLAIN
};

const SHELL: Spec = Spec {
    line_comments: &["#"],
    quotes: &[q("\"", "\"", Some(b'\\'), true), q("'", "'", None, true)],
    keywords: &[
        "case", "do", "done", "elif", "else", "esac", "export", "fi", "for", "function", "if", "in", "local", "return",
        "select", "then", "until", "while",
    ],
    dollar_vars: true,
    dashed_words: true,
    ..PLAIN
};

const CSS: Spec = Spec {
    block_comment: Some(("/*", "*/")),
    quotes: &[q("\"", "\"", Some(b'\\'), false), q("'", "'", Some(b'\\'), false)],
    keywords: &[
        "important",
        "media",
        "import",
        "keyframes",
        "font-face",
        "supports",
        "layer",
        "container",
        "and",
        "not",
        "only",
        "from",
        "to",
        "inherit",
        "initial",
        "unset",
        "none",
        "auto",
        "use",
        "mixin",
        "include",
        "extend",
    ],
    dollar_vars: true,
    dashed_words: true,
    key_suffix: Some(b':'),
    ..PLAIN
};

const SQL: Spec = Spec {
    line_comments: &["--"],
    block_comment: Some(("/*", "*/")),
    quotes: &[q("'", "'", None, true), q("\"", "\"", None, false)],
    keywords: &[
        "select",
        "from",
        "where",
        "and",
        "or",
        "not",
        "insert",
        "into",
        "values",
        "update",
        "set",
        "delete",
        "create",
        "table",
        "view",
        "index",
        "drop",
        "alter",
        "add",
        "column",
        "primary",
        "key",
        "foreign",
        "references",
        "join",
        "inner",
        "left",
        "right",
        "outer",
        "full",
        "on",
        "as",
        "group",
        "by",
        "order",
        "having",
        "limit",
        "offset",
        "distinct",
        "union",
        "all",
        "case",
        "when",
        "then",
        "else",
        "end",
        "null",
        "is",
        "in",
        "like",
        "between",
        "exists",
        "begin",
        "commit",
        "rollback",
        "transaction",
        "default",
        "unique",
        "with",
        "returning",
        "if",
        "procedure",
        "function",
        "trigger",
        "declare",
        "asc",
        "desc",
        "true",
        "false",
    ],
    types: &[
        "int",
        "integer",
        "bigint",
        "smallint",
        "varchar",
        "nvarchar",
        "char",
        "text",
        "date",
        "datetime",
        "timestamp",
        "boolean",
        "bool",
        "decimal",
        "numeric",
        "float",
        "real",
        "blob",
        "uuid",
        "json",
        "jsonb",
        "serial",
    ],
    ignore_case: true,
    ..PLAIN
};

const BATCH: Spec = Spec {
    line_comments: &["::", "rem ", "REM ", "Rem ", "@rem ", "@REM "],
    quotes: &[q("\"", "\"", None, false)],
    keywords: &[
        "echo",
        "set",
        "if",
        "else",
        "goto",
        "call",
        "exit",
        "for",
        "in",
        "do",
        "not",
        "exist",
        "defined",
        "errorlevel",
        "setlocal",
        "endlocal",
        "pushd",
        "popd",
        "cd",
        "start",
        "shift",
        "pause",
        "off",
        "on",
        "equ",
        "neq",
        "lss",
        "leq",
        "gtr",
        "geq",
        "nul",
    ],
    ignore_case: true,
    dashed_words: true,
    ..PLAIN
};

const LUA: Spec = Spec {
    line_comments: &["--"],
    block_comment: Some(("--[[", "]]")),
    quotes: &[
        q("\"", "\"", Some(b'\\'), false),
        q("'", "'", Some(b'\\'), false),
        q("[[", "]]", None, true),
    ],
    keywords: &[
        "and", "break", "do", "else", "elseif", "end", "false", "for", "function", "goto", "if", "in", "local", "nil",
        "not", "or", "repeat", "return", "then", "true", "until", "while",
    ],
    ..PLAIN
};

const SCRIPT: Spec = Spec {
    line_comments: &["#"],
    quotes: &[q("\"", "\"", Some(b'\\'), true), q("'", "'", Some(b'\\'), true)],
    keywords: &[
        // Ruby / Perl / R
        "begin",
        "class",
        "def",
        "do",
        "else",
        "elsif",
        "end",
        "ensure",
        "false",
        "for",
        "function",
        "if",
        "in",
        "module",
        "my",
        "next",
        "nil",
        "NULL",
        "our",
        "require",
        "rescue",
        "return",
        "self",
        "sub",
        "then",
        "true",
        "TRUE",
        "FALSE",
        "unless",
        "until",
        "use",
        "while",
        "yield",
        // Dockerfile
        "FROM",
        "RUN",
        "CMD",
        "COPY",
        "ADD",
        "ENV",
        "ARG",
        "WORKDIR",
        "EXPOSE",
        "ENTRYPOINT",
        "VOLUME",
        "USER",
        "LABEL",
        "HEALTHCHECK",
        "SHELL",
        "AS",
    ],
    dollar_vars: true,
    caps_are_types: false,
    ..PLAIN
};

const PHP: Spec = Spec {
    line_comments: &["//", "#"],
    block_comment: Some(("/*", "*/")),
    quotes: &[q("\"", "\"", Some(b'\\'), true), q("'", "'", Some(b'\\'), true)],
    keywords: &[
        "abstract",
        "array",
        "as",
        "break",
        "case",
        "catch",
        "class",
        "const",
        "continue",
        "declare",
        "default",
        "do",
        "echo",
        "else",
        "elseif",
        "extends",
        "final",
        "finally",
        "fn",
        "for",
        "foreach",
        "function",
        "global",
        "if",
        "implements",
        "include",
        "include_once",
        "instanceof",
        "interface",
        "match",
        "namespace",
        "new",
        "null",
        "private",
        "protected",
        "public",
        "readonly",
        "require",
        "require_once",
        "return",
        "static",
        "switch",
        "throw",
        "trait",
        "try",
        "use",
        "while",
        "yield",
        "true",
        "false",
    ],
    dollar_vars: true,
    caps_are_types: true,
    ..PLAIN
};

const CLIKE: Spec = Spec {
    line_comments: &["//"],
    block_comment: Some(("/*", "*/")),
    quotes: &[q("\"", "\"", Some(b'\\'), true), q("'", "'", Some(b'\\'), false)],
    keywords: &[
        "abstract",
        "break",
        "case",
        "catch",
        "class",
        "const",
        "continue",
        "default",
        "defer",
        "delete",
        "do",
        "else",
        "enum",
        "extends",
        "false",
        "final",
        "finally",
        "for",
        "func",
        "fun",
        "go",
        "if",
        "implements",
        "import",
        "interface",
        "namespace",
        "new",
        "null",
        "nullptr",
        "override",
        "package",
        "private",
        "protected",
        "public",
        "return",
        "static",
        "struct",
        "switch",
        "this",
        "throw",
        "true",
        "try",
        "typedef",
        "using",
        "val",
        "var",
        "virtual",
        "void",
        "while",
        "#include",
        "#define",
    ],
    types: &[
        "bool", "byte", "char", "double", "float", "int", "long", "short", "string", "unsigned", "auto",
    ],
    caps_are_types: true,
    ..PLAIN
};

// ── Recorrido ───────────────────────────────────────────────────────────────

/// Lo que sigue abierto al terminar una línea.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Carry {
    None,
    /// Comentario de bloque; se cierra con esto.
    Comment(&'static str),
    /// Cadena de varias líneas: cierre y escape.
    Str(&'static str, Option<u8>),
    /// Bloque de código de Markdown (entre tres acentos graves).
    Fence,
}

fn push(out: &mut Vec<Span>, range: Range<usize>, kind: TokenKind) {
    if range.is_empty() {
        return;
    }
    // Se unen fragmentos contiguos del mismo tipo (menos trabajo para la UI).
    if let Some(last) = out.last_mut()
        && last.kind == kind
        && last.range.end == range.start
    {
        last.range.end = range.end;
        return;
    }
    out.push(Span { range, kind });
}

fn find(b: &[u8], from: usize, pat: &str) -> Option<usize> {
    let pat = pat.as_bytes();
    (from..b.len()).find(|&i| b[i..].starts_with(pat))
}

/// Busca el cierre de una cadena desde `from`: (fin, ¿cerró?).
fn scan_string(b: &[u8], from: usize, close: &str, escape: Option<u8>) -> (usize, bool) {
    let close = close.as_bytes();
    let mut i = from;
    while i < b.len() {
        if Some(b[i]) == escape {
            // Se salta el carácter escapado (si es multibyte, sus bytes de continuación nunca
            // coinciden con un cierre ASCII).
            i += 2;
            continue;
        }
        if b[i..].starts_with(close) {
            return (i + close.len(), true);
        }
        i += 1;
    }
    (b.len(), false)
}

/// Ancho en bytes del carácter UTF-8 que empieza con `lead`.
fn char_width(lead: u8) -> usize {
    match lead {
        0xF0.. => 4,
        0xE0.. => 3,
        0xC0.. => 2,
        _ => 1,
    }
}

/// Los bytes no ASCII cuentan como letras: así `ñandú` es una sola palabra (y no se colorea un
/// `and` en medio) y los rangos terminan siempre en un carácter ASCII o en el final.
fn is_ident_start(c: u8) -> bool {
    c.is_ascii_alphabetic() || c == b'_' || !c.is_ascii()
}

fn is_ident(c: u8) -> bool {
    c.is_ascii_alphanumeric() || c == b'_' || !c.is_ascii()
}

const OPERATORS: &[u8] = b"+-*/%=<>!&|^~?:";

fn next_non_space(b: &[u8], from: usize) -> Option<(usize, u8)> {
    (from..b.len())
        .find(|&i| b[i] != b' ' && b[i] != b'\t')
        .map(|i| (i, b[i]))
}

/// ¿Sigue `suffix` (después de espacios)? Con `:` se pide un espacio o el final después, para no
/// confundir `http://` con una clave.
fn followed_by_key_suffix(b: &[u8], from: usize, suffix: u8, quoted: bool) -> bool {
    match next_non_space(b, from) {
        Some((i, c)) if c == suffix => {
            suffix != b':' || quoted || b.get(i + 1).is_none_or(|&n| n == b' ' || n == b'\t')
        }
        _ => false,
    }
}

/// Continúa lo que quedó abierto en la línea anterior; devuelve dónde seguir.
fn resume(b: &[u8], carry: &mut Carry, out: &mut Vec<Span>) -> usize {
    match *carry {
        Carry::Comment(close) => {
            let end = find(b, 0, close).map_or(b.len(), |p| {
                *carry = Carry::None;
                p + close.len()
            });
            push(out, 0..end, TokenKind::Comment);
            end
        }
        Carry::Str(close, escape) => {
            let (end, closed) = scan_string(b, 0, close, escape);
            if closed {
                *carry = Carry::None;
            }
            push(out, 0..end, TokenKind::String);
            end
        }
        Carry::None | Carry::Fence => 0,
    }
}

fn code_line(spec: &Spec, text: &str, carry: &mut Carry, out: &mut Vec<Span>) {
    let b = text.as_bytes();
    let mut i = resume(b, carry, out);
    if spec.section_headers && i == 0 {
        let start = next_non_space(b, 0).map_or(b.len(), |(s, _)| s);
        if b.get(start) == Some(&b'[') {
            let end = b
                .iter()
                .rposition(|&c| c == b']')
                .map_or(b.len(), |e| e + 1)
                .max(start + 1);
            push(out, start..end, TokenKind::Type);
            i = end;
        }
    }
    while i < b.len() {
        let c = b[i];
        let rest = &b[i..];
        if c == b' ' || c == b'\t' {
            i += 1;
            continue;
        }
        // Comentario de línea (`#` solo al comienzo o después de un espacio: `$#`, `a#b` no lo son).
        if let Some(lc) = spec.line_comments.iter().find(|p| rest.starts_with(p.as_bytes()))
            && (*lc != "#" || i == 0 || matches!(b[i - 1], b' ' | b'\t'))
        {
            push(out, i..b.len(), TokenKind::Comment);
            return;
        }
        if let Some((open, close)) = spec.block_comment
            && rest.starts_with(open.as_bytes())
        {
            let end = find(b, i + open.len(), close).map_or_else(
                || {
                    *carry = Carry::Comment(close);
                    b.len()
                },
                |p| p + close.len(),
            );
            push(out, i..end, TokenKind::Comment);
            i = end;
            continue;
        }
        if spec.lifetimes && c == b'\'' {
            i = rust_quote(b, i, out);
            continue;
        }
        if let Some(quote) = spec.quotes.iter().find(|q| rest.starts_with(q.open.as_bytes())) {
            let (end, closed) = scan_string(b, i + quote.open.len(), quote.close, quote.escape);
            if !closed && quote.multiline {
                *carry = Carry::Str(quote.close, quote.escape);
            }
            let is_key = closed && spec.key_suffix.is_some_and(|s| followed_by_key_suffix(b, end, s, true));
            push(
                out,
                i..end,
                if is_key { TokenKind::Variable } else { TokenKind::String },
            );
            i = end;
            continue;
        }
        if c.is_ascii_digit() {
            let mut end = i + 1;
            while end < b.len()
                && (is_ident(b[end]) || (b[end] == b'.' && b.get(end + 1).is_some_and(u8::is_ascii_digit)))
            {
                end += 1;
            }
            push(out, i..end, TokenKind::Number);
            i = end;
            continue;
        }
        if spec.dollar_vars && c == b'$' {
            i = dollar_var(b, i, out);
            continue;
        }
        if spec.decorators && c == b'@' && b.get(i + 1).copied().is_some_and(is_ident_start) {
            let end = scan_word(b, i + 1, false);
            push(out, i..end, TokenKind::Function);
            i = end;
            continue;
        }
        if spec.cmdlets
            && c == b'-'
            && b.get(i + 1).is_some_and(u8::is_ascii_alphabetic)
            && (i == 0 || matches!(b[i - 1], b' ' | b'\t' | b'('))
        {
            let end = scan_word(b, i + 1, false);
            push(out, i..end, TokenKind::Operator);
            i = end;
            continue;
        }
        // `#include` y `#define` (C y C++) son palabras clave.
        let hash_word = c == b'#' && spec.keywords.iter().any(|k| k.starts_with('#'));
        if is_ident_start(c) || (hash_word && b.get(i + 1).copied().is_some_and(is_ident_start)) {
            let end = scan_word(b, i + 1, spec.dashed_words);
            if let Some(kind) = classify_word(spec, b, i, end) {
                push(out, i..end, kind);
            }
            i = end;
            continue;
        }
        if OPERATORS.contains(&c) {
            push(out, i..i + 1, TokenKind::Operator);
            i += 1;
            continue;
        }
        i += char_width(c);
    }
}

/// Fin de una palabra que empieza antes de `from` (con `dashed`, `a-b` es una sola palabra).
fn scan_word(b: &[u8], from: usize, dashed: bool) -> usize {
    let mut end = from;
    while end < b.len()
        && (is_ident(b[end]) || (dashed && b[end] == b'-' && b.get(end + 1).copied().is_some_and(is_ident)))
    {
        end += 1;
    }
    end
}

fn classify_word(spec: &Spec, b: &[u8], start: usize, end: usize) -> Option<TokenKind> {
    let word = std::str::from_utf8(&b[start..end]).ok()?;
    let is = |list: &[&str]| {
        list.iter().any(|k| {
            if spec.ignore_case {
                k.eq_ignore_ascii_case(word)
            } else {
                *k == word
            }
        })
    };
    if spec
        .key_suffix
        .is_some_and(|s| followed_by_key_suffix(b, end, s, false))
    {
        return Some(TokenKind::Variable);
    }
    if is(spec.keywords) {
        return Some(TokenKind::Keyword);
    }
    if is(spec.types) {
        return Some(TokenKind::Type);
    }
    if spec.cmdlets && word.contains('-') {
        return Some(TokenKind::Function);
    }
    match next_non_space(b, end) {
        Some((_, b'(')) => return Some(TokenKind::Function),
        Some((p, b'!')) if spec.macros && p == end => return Some(TokenKind::Function),
        _ => {}
    }
    if spec.caps_are_types && word.as_bytes()[0].is_ascii_uppercase() {
        return Some(TokenKind::Type);
    }
    None
}

/// `$nombre`, `${nombre}`, `$env:PATH`, `$1`, `$_`.
fn dollar_var(b: &[u8], i: usize, out: &mut Vec<Span>) -> usize {
    let end = match b.get(i + 1) {
        Some(b'{') => find(b, i + 2, "}").map_or(b.len(), |p| p + 1),
        Some(&c) if is_ident(c) => {
            let mut end = scan_word(b, i + 1, false);
            // `$env:PATH` (PowerShell): el ámbito es parte de la variable.
            if b.get(end) == Some(&b':') && b.get(end + 1).copied().is_some_and(is_ident_start) {
                end = scan_word(b, end + 1, false);
            }
            end
        }
        Some(b'@' | b'?' | b'#' | b'$' | b'*' | b'!') => i + 2,
        _ => {
            push(out, i..i + 1, TokenKind::Operator);
            return i + 1;
        }
    };
    push(out, i..end, TokenKind::Variable);
    end
}

/// Rust: `'x'`, `'\n'` y `'\u{1F600}'` son caracteres; `'a` es un tiempo de vida.
fn rust_quote(b: &[u8], i: usize, out: &mut Vec<Span>) -> usize {
    let char_end = match b.get(i + 1) {
        Some(b'\\') => find(b, i + 2, "'").map(|p| p + 1),
        Some(&c) => {
            let w = char_width(c);
            (b.get(i + 1 + w) == Some(&b'\'')).then_some(i + 2 + w)
        }
        None => None,
    };
    if let Some(end) = char_end {
        push(out, i..end, TokenKind::String);
        return end;
    }
    if b.get(i + 1).copied().is_some_and(is_ident_start) {
        let end = scan_word(b, i + 1, false);
        push(out, i..end, TokenKind::Keyword);
        return end;
    }
    push(out, i..i + 1, TokenKind::Operator);
    i + 1
}

/// Markdown: títulos, citas, viñetas, bloques de código (entre tres acentos graves), código en línea y enlaces.
/// HTML/XML: `<`, `</`, `>` como operadores, el nombre de la etiqueta como palabra clave, los
/// atributos como funciones, sus valores como cadenas, `&amp;` como número y `<!-- -->` como
/// comentario (que puede seguir en varias líneas).
fn markup_line(text: &str, carry: &mut Carry, out: &mut Vec<Span>) {
    let b = text.as_bytes();
    let mut i = 0;
    if let Carry::Comment(end) = *carry {
        let Some(p) = find(b, 0, end) else {
            push(out, 0..b.len(), TokenKind::Comment);
            return;
        };
        push(out, 0..p + end.len(), TokenKind::Comment);
        i = p + end.len();
        *carry = Carry::None;
    }
    let name_char = |c: u8| c.is_ascii_alphanumeric() || matches!(c, b'_' | b'-' | b':' | b'.' | b'@' | b'#');
    while i < b.len() {
        if b[i..].starts_with(b"<!--") {
            if let Some(p) = find(b, i + 4, "-->") {
                push(out, i..p + 3, TokenKind::Comment);
                i = p + 3;
            } else {
                push(out, i..b.len(), TokenKind::Comment);
                *carry = Carry::Comment("-->");
                return;
            }
            continue;
        }
        match b[i] {
            b'<' => {
                let mut j = i + 1;
                if matches!(b.get(j), Some(b'/' | b'!' | b'?')) {
                    j += 1;
                }
                push(out, i..j, TokenKind::Operator);
                let name_end = j + b[j..].iter().take_while(|&&c| name_char(c)).count();
                push(out, j..name_end, TokenKind::Keyword);
                i = name_end;
                // Atributos hasta el `>` (o el final de la línea).
                while i < b.len() && b[i] != b'>' && b[i] != b'<' {
                    let c = b[i];
                    if c == b'"' || c == b'\'' {
                        let end = b[i + 1..]
                            .iter()
                            .position(|&x| x == c)
                            .map_or(b.len(), |p| i + 1 + p + 1);
                        push(out, i..end, TokenKind::String);
                        i = end;
                    } else if name_char(c) {
                        let end = i + b[i..].iter().take_while(|&&x| name_char(x)).count();
                        push(out, i..end, TokenKind::Function);
                        i = end;
                    } else if c == b'=' || c == b'/' || c == b'?' {
                        push(out, i..i + 1, TokenKind::Operator);
                        i += 1;
                    } else {
                        i += 1;
                    }
                }
                if b.get(i) == Some(&b'>') {
                    push(out, i..i + 1, TokenKind::Operator);
                    i += 1;
                }
            }
            b'&' => {
                let end = b[i + 1..]
                    .iter()
                    .take(10)
                    .position(|&c| c == b';')
                    .filter(|&p| {
                        b[i + 1..i + 1 + p]
                            .iter()
                            .all(|c| c.is_ascii_alphanumeric() || *c == b'#')
                    })
                    .map(|p| i + 1 + p + 1);
                match end {
                    Some(end) => {
                        push(out, i..end, TokenKind::Number);
                        i = end;
                    }
                    None => i += 1,
                }
            }
            _ => i += 1,
        }
    }
}

fn markdown_line(text: &str, carry: &mut Carry, out: &mut Vec<Span>) {
    let b = text.as_bytes();
    let start = next_non_space(b, 0).map_or(b.len(), |(s, _)| s);
    let rest = &b[start..];
    let fence = rest.starts_with(b"```") || rest.starts_with(b"~~~");
    if *carry == Carry::Fence {
        if fence {
            *carry = Carry::None;
            push(out, start..b.len(), TokenKind::Comment);
        } else {
            push(out, 0..b.len(), TokenKind::String);
        }
        return;
    }
    if fence {
        *carry = Carry::Fence;
        push(out, start..b.len(), TokenKind::Comment);
        return;
    }
    if rest.starts_with(b"#") {
        let hashes = rest.iter().take_while(|&&c| c == b'#').count();
        if rest.get(hashes).is_none_or(|&c| c == b' ') {
            push(out, start..b.len(), TokenKind::Keyword);
            return;
        }
    }
    if rest.starts_with(b">") {
        push(out, start..b.len(), TokenKind::Comment);
        return;
    }
    let mut i = start;
    // Viñeta (`-`, `*`, `+`) o lista numerada (`1.`).
    let digits = rest.iter().take_while(|c| c.is_ascii_digit()).count();
    let marker = match rest.first() {
        Some(b'-' | b'*' | b'+') => 1,
        Some(c) if c.is_ascii_digit() && matches!(rest.get(digits), Some(b'.' | b')')) => digits + 1,
        _ => 0,
    };
    if marker > 0 && rest.get(marker).is_none_or(|&c| c == b' ') {
        push(out, start..start + marker, TokenKind::Operator);
        i = start + marker;
    }
    while i < b.len() {
        match b[i] {
            b'`' => {
                let end = find(b, i + 1, "`").map_or(b.len(), |p| p + 1);
                push(out, i..end, TokenKind::String);
                i = end;
            }
            b'[' => {
                // `[texto](url)`: el texto como función y la URL como comentario.
                if let Some(close) = find(b, i + 1, "]")
                    && b.get(close + 1) == Some(&b'(')
                    && let Some(paren) = find(b, close + 2, ")")
                {
                    push(out, i..close + 1, TokenKind::Function);
                    push(out, close + 1..paren + 1, TokenKind::Comment);
                    i = paren + 1;
                } else {
                    i += 1;
                }
            }
            c => i += char_width(c),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::TokenKind::*;
    use super::*;

    /// Los fragmentos de una línea como (texto, tipo), para comparar a simple vista.
    fn tokens(syntax: Syntax, text: &str) -> Vec<(std::string::String, TokenKind)> {
        let lines = highlight_lines(syntax, &[text]);
        lines[0]
            .iter()
            .map(|s| (text[s.range.clone()].to_owned(), s.kind))
            .collect()
    }

    fn t(text: &str, kind: TokenKind) -> (std::string::String, TokenKind) {
        (text.to_owned(), kind)
    }

    #[test]
    fn lenguaje_por_extension() {
        let s = |p: &str| Syntax::for_path(Path::new(p));
        assert_eq!(s("main.rs"), Some(Syntax::Rust));
        assert_eq!(s(r"C:\x\Script.PS1"), Some(Syntax::PowerShell));
        assert_eq!(s("a.tsx"), Some(Syntax::JavaScript));
        assert_eq!(s("Cargo.lock"), Some(Syntax::Toml));
        assert_eq!(s("README.md"), Some(Syntax::Markdown));
        assert_eq!(s("x.json"), Some(Syntax::Json));
        assert_eq!(s("x.sh"), Some(Syntax::Shell));
        assert_eq!(s("x.py"), Some(Syntax::Python));
        assert_eq!(s("notas.txt"), None);
        assert_eq!(s("Makefile"), Some(Syntax::Script));
        assert_eq!(s("index.html"), Some(Syntax::Markup));
        assert_eq!(s("App.vue"), Some(Syntax::Markup));
        assert_eq!(s("estilo.scss"), Some(Syntax::Css));
        assert_eq!(s("consulta.SQL"), Some(Syntax::Sql));
        assert_eq!(s("build.bat"), Some(Syntax::Batch));
        assert_eq!(s(".env"), Some(Syntax::Ini));
        assert_eq!(s(".env.local"), Some(Syntax::Ini));
        assert_eq!(s("Dockerfile"), Some(Syntax::Script));
        assert_eq!(s("x.php"), Some(Syntax::Php));
    }

    #[test]
    fn html_etiquetas_atributos_y_comentarios() {
        assert_eq!(
            tokens(Syntax::Markup, r#"<a href="x.html">Hola &amp; adiós</a>"#),
            vec![
                t("<", Operator),
                t("a", Keyword),
                t("href", Function),
                t("=", Operator),
                t("\"x.html\"", String),
                t(">", Operator),
                t("&amp;", Number),
                t("</", Operator),
                t("a", Keyword),
                t(">", Operator),
            ]
        );
        // Comentario de varias líneas.
        let lines = highlight_lines(Syntax::Markup, &["<!-- uno", "dos --> <b>"]);
        assert_eq!(
            lines[0],
            vec![Span {
                range: 0..8,
                kind: Comment
            }]
        );
        assert_eq!(
            lines[1][0],
            Span {
                range: 0..7,
                kind: Comment
            }
        );
        assert_eq!(
            lines[1][2],
            Span {
                range: 9..10,
                kind: Keyword
            }
        );
    }

    #[test]
    fn sql_css_y_bat() {
        let sql = tokens(Syntax::Sql, "SELECT nombre FROM t -- fin");
        assert!(sql.contains(&t("SELECT", Keyword)));
        assert!(sql.contains(&t("FROM", Keyword)));
        assert!(sql.contains(&t("-- fin", Comment)));
        let css = tokens(Syntax::Css, "/* c */ color: red;");
        assert!(css.contains(&t("/* c */", Comment)));
        let bat = tokens(Syntax::Batch, ":: comentario");
        assert_eq!(bat, vec![t(":: comentario", Comment)]);
        assert!(tokens(Syntax::Batch, "@ECHO off").contains(&t("ECHO", Keyword)));
    }

    #[test]
    fn rust_basico() {
        assert_eq!(
            tokens(Syntax::Rust, r#"pub fn main() -> i32 { let x = "hola"; // fin"#),
            vec![
                t("pub", Keyword),
                t("fn", Keyword),
                t("main", Function),
                t("->", Operator),
                t("i32", Type),
                t("let", Keyword),
                t("=", Operator),
                t("\"hola\"", String),
                t("// fin", Comment),
            ]
        );
    }

    #[test]
    fn rust_macros_tipos_numeros_y_tiempos_de_vida() {
        assert_eq!(
            tokens(Syntax::Rust, "println!(\"{}\", 0x1F); Vec<&'a str> = 'x' 1.5"),
            vec![
                t("println", Function),
                t("!", Operator),
                t("\"{}\"", String),
                t("0x1F", Number),
                t("Vec", Type),
                t("<&", Operator),
                t("'a", Keyword),
                t("str", Type),
                t(">", Operator),
                t("=", Operator),
                t("'x'", String),
                t("1.5", Number),
            ]
        );
    }

    #[test]
    fn rangos_entre_numeros_no_son_decimales() {
        assert_eq!(tokens(Syntax::Rust, "0..10"), vec![t("0", Number), t("10", Number)]);
    }

    #[test]
    fn comentario_de_bloque_en_varias_lineas() {
        let lines = ["let a = 1; /* abre", "sigue", "cierra */ let"];
        let out = highlight_lines(Syntax::Rust, &lines);
        assert_eq!(
            out[0].last().map(|s| (&lines[0][s.range.clone()], s.kind)),
            Some(("/* abre", Comment))
        );
        assert_eq!(
            out[1],
            vec![Span {
                range: 0..5,
                kind: Comment
            }]
        );
        assert_eq!(
            out[2][0],
            Span {
                range: 0..9,
                kind: Comment
            }
        );
        assert_eq!(out[2][1].kind, Keyword);
    }

    #[test]
    fn cadena_de_varias_lineas_en_python() {
        let lines = ["x = \"\"\"doc", "más # no es comentario", "fin\"\"\" # sí"];
        let out = highlight_lines(Syntax::Python, &lines);
        assert_eq!(
            out[1],
            vec![Span {
                range: 0..lines[1].len(),
                kind: String
            }]
        );
        assert_eq!(out[2][0].kind, String);
        assert_eq!(out[2].last().map(|s| s.kind), Some(Comment));
    }

    #[test]
    fn toml_como_la_maqueta() {
        assert_eq!(
            tokens(Syntax::Toml, "[workspace.package]"),
            vec![t("[workspace.package]", Type)]
        );
        assert_eq!(
            tokens(Syntax::Toml, r#"gpui-kit = "0.11""#),
            vec![t("gpui-kit", Variable), t("=", Operator), t("\"0.11\"", String)]
        );
        assert_eq!(
            tokens(Syntax::Toml, "publish = false  # nunca"),
            vec![
                t("publish", Variable),
                t("=", Operator),
                t("false", Keyword),
                t("# nunca", Comment),
            ]
        );
        assert_eq!(
            tokens(Syntax::Toml, r#"serde = { version = "1", features = ["derive"] }"#),
            vec![
                t("serde", Variable),
                t("=", Operator),
                t("version", Variable),
                t("=", Operator),
                t("\"1\"", String),
                t("features", Variable),
                t("=", Operator),
                t("\"derive\"", String),
            ]
        );
        assert_eq!(
            tokens(Syntax::Toml, "opt-level = 3"),
            vec![t("opt-level", Variable), t("=", Operator), t("3", Number)]
        );
    }

    #[test]
    fn json_claves_y_valores() {
        assert_eq!(
            tokens(Syntax::Json, r#"  "name": "kuntur", "n": 3, "ok": true"#),
            vec![
                t("\"name\"", Variable),
                t(":", Operator),
                t("\"kuntur\"", String),
                t("\"n\"", Variable),
                t(":", Operator),
                t("3", Number),
                t("\"ok\"", Variable),
                t(":", Operator),
                t("true", Keyword),
            ]
        );
    }

    #[test]
    fn yaml_no_confunde_urls_con_claves() {
        assert_eq!(
            tokens(Syntax::Yaml, "url: http://x # c"),
            vec![
                t("url", Variable),
                t(":", Operator),
                t("://", Operator),
                t("# c", Comment),
            ]
        );
    }

    #[test]
    fn powershell() {
        assert_eq!(
            tokens(
                Syntax::PowerShell,
                r#"IF ($env:PATH) { Get-ChildItem -Path "a`"b" } # c"#
            ),
            vec![
                t("IF", Keyword),
                t("$env:PATH", Variable),
                t("Get-ChildItem", Function),
                t("-Path", Operator),
                t("\"a`\"b\"", String),
                t("# c", Comment),
            ]
        );
        let out = highlight_lines(Syntax::PowerShell, &["<# ayuda", "#>"]);
        assert_eq!(
            out[1],
            vec![Span {
                range: 0..2,
                kind: Comment
            }]
        );
    }

    #[test]
    fn shell() {
        assert_eq!(
            tokens(Syntax::Shell, r#"if [ -n "$HOME" ]; then echo ${A} $# fi"#),
            vec![
                t("if", Keyword),
                t("-", Operator),
                t("\"$HOME\"", String),
                t("then", Keyword),
                t("${A}", Variable),
                t("$#", Variable),
                t("fi", Keyword),
            ]
        );
    }

    #[test]
    fn javascript_y_template_literal() {
        assert_eq!(
            tokens(Syntax::JavaScript, "const f = async (x) => `a${x}`;"),
            vec![
                t("const", Keyword),
                t("=", Operator),
                t("async", Keyword),
                t("=>", Operator),
                t("`a${x}`", String),
            ]
        );
    }

    #[test]
    fn python_decoradores_y_clases() {
        assert_eq!(tokens(Syntax::Python, "@dataclass"), vec![t("@dataclass", Function)]);
        assert_eq!(
            tokens(Syntax::Python, "def f(x: int) -> None:"),
            vec![
                t("def", Keyword),
                t("f", Function),
                t(":", Operator),
                t("int", Type),
                t("->", Operator),
                t("None", Keyword),
                t(":", Operator),
            ]
        );
    }

    #[test]
    fn markdown() {
        let lines = [
            "# Título",
            "- uno `código` y [enlace](https://x)",
            "```rust",
            "let x = 1;",
            "```",
            "> cita",
        ];
        let out = highlight_lines(Syntax::Markdown, &lines);
        assert_eq!(
            out[0],
            vec![Span {
                range: 0..lines[0].len(),
                kind: Keyword
            }]
        );
        let kinds: Vec<(&str, TokenKind)> = out[1].iter().map(|s| (&lines[1][s.range.clone()], s.kind)).collect();
        assert_eq!(
            kinds,
            vec![
                ("-", Operator),
                ("`código`", String),
                ("[enlace]", Function),
                ("(https://x)", Comment)
            ]
        );
        assert_eq!(out[2][0].kind, Comment);
        assert_eq!(
            out[3],
            vec![Span {
                range: 0..lines[3].len(),
                kind: String
            }]
        );
        assert_eq!(out[4][0].kind, Comment);
        assert_eq!(out[5][0].kind, Comment);
    }

    /// Los rangos caen siempre en límites de carácter, aun con texto no ASCII y cadenas sin cerrar.
    #[test]
    fn rangos_validos_con_texto_no_ascii() {
        let samples = [
            "let ñandú = \"año\\ñ\"; // café",
            "'é' 'ab \"sin cerrar ñ",
            "x = 'ñ' # ü",
            "$ñ ${á} —",
            "[ñ](ü) `é",
            "日本語 = \"値\"",
        ];
        for syntax in [
            Syntax::Rust,
            Syntax::Python,
            Syntax::JavaScript,
            Syntax::Json,
            Syntax::Toml,
            Syntax::Yaml,
            Syntax::Markdown,
            Syntax::PowerShell,
            Syntax::Shell,
            Syntax::CLike,
        ] {
            for line in highlight_lines(syntax, &samples).iter().zip(samples) {
                for span in line.0 {
                    assert!(
                        line.1.get(span.range.clone()).is_some(),
                        "{syntax:?}: {:?} en {:?}",
                        span.range,
                        line.1
                    );
                }
            }
        }
    }

    #[test]
    fn c_include() {
        assert_eq!(
            tokens(Syntax::CLike, "#include <stdio.h>"),
            vec![t("#include", Keyword), t("<", Operator), t(">", Operator)]
        );
    }
}

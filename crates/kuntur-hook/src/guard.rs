//! Guardarraíl de comandos peligrosos (Fase 2, 2026-12): análisis del comando que un agente está por
//! ejecutar con su herramienta Bash o PowerShell (hook `PreToolUse`).
//!
//! Lógica pura (el sistema de archivos entra por el trait [`Fs`], uno falso en las pruebas). Detecta:
//! - borrados recursivos (`rm -rf`, `Remove-Item -Recurse`, `del /s`, `rd /s`…) de la raíz de una
//!   unidad, de la carpeta personal o del sistema, de la carpeta de la sesión entera, de rutas fuera
//!   de ella, de rutas con variables que no se conocen o de lo que llega por una tubería;
//! - rutas que pasan por un junction o enlace simbólico (puntos de reanálisis de tipo "name
//!   surrogate", `FILE_ATTRIBUTE_REPARSE_POINT`), o carpetas con uno dentro que apunta fuera: hay
//!   herramientas que los siguen al borrar (el incidente de los 48 000 archivos);
//! - `format X:`, `Format-Volume`, `diskpart`, `mkfs`, `dd of=/dev/…`;
//! - `git push --force` / `-f` / `+rama` / `--mirror`, `git reset --hard`, `git clean -f…`;
//! - SQL destructivo (`DROP TABLE`, `DROP DATABASE`, `DROP SCHEMA`, `TRUNCATE TABLE`).
//!
//! El comando se separa en partes por `;`, `&&`, `||`, `|`, `&` y saltos de línea respetando las
//! comillas; las variables se expanden con el entorno del gancho (el del agente) y las que no se
//! conocen marcan la ruta como desconocida. `bash -c "…"`, `cmd /c …` y `powershell -Command …` se
//! analizan por dentro. Un borrado recursivo dentro de la carpeta de la sesión sin nada raro (p. ej.
//! `rm -rf node_modules`) es riesgo **bajo**: no se pregunta.

use std::fmt::Write as _;
use std::path::Path;

/// Profundidad máxima de `bash -c "…"` anidados que se analizan.
const MAX_DEPTH: usize = 3;
/// Entradas máximas que se recorren buscando enlaces dentro de una carpeta que se borra.
const MAX_SCAN_ENTRIES: usize = 20_000;
/// Niveles máximos que se baja buscando enlaces.
const MAX_SCAN_DEPTH: usize = 8;
/// Enlaces máximos que se informan de una carpeta.
const MAX_LINKS: usize = 16;
/// Motivos que se muestran como máximo.
const MAX_REASONS: usize = 3;

/// Riesgo de un hallazgo.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Level {
    /// Destructivo pero acotado (p. ej. `rm -rf dist` dentro de la carpeta): no se pregunta.
    Low,
    /// Se pide confirmación.
    High,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Finding {
    pub level: Level,
    /// Motivo en español, para mostrarlo al usuario y al agente.
    pub reason: String,
}

/// Resultado del análisis de un comando.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Verdict {
    pub findings: Vec<Finding>,
}

impl Verdict {
    /// El riesgo más alto encontrado (`None` si no hay nada destructivo).
    pub fn level(&self) -> Option<Level> {
        self.findings.iter().map(|f| f.level).max()
    }

    /// ¿Hay que pedir confirmación?
    pub fn is_risky(&self) -> bool {
        self.level() == Some(Level::High)
    }

    /// Motivos del riesgo más alto, sin repetir, unidos con "; " (como mucho [`MAX_REASONS`]).
    pub fn reason(&self) -> String {
        let Some(level) = self.level() else {
            return String::new();
        };
        let mut seen: Vec<&str> = Vec::new();
        for f in self.findings.iter().filter(|f| f.level == level) {
            if !seen.contains(&f.reason.as_str()) {
                seen.push(&f.reason);
            }
        }
        let extra = seen.len().saturating_sub(MAX_REASONS);
        let mut out = seen[..seen.len().min(MAX_REASONS)].join("; ");
        if extra > 0 {
            let _ = write!(out, " (y {extra} más)");
        }
        out
    }

    fn push(&mut self, level: Level, reason: impl Into<String>) {
        self.findings.push(Finding {
            level,
            reason: reason.into(),
        });
    }
}

/// Lo que el análisis necesita del sistema de archivos.
pub trait Fs {
    /// Si `path` es un junction o un enlace simbólico a una carpeta: `Some(destino)` (el destino es
    /// `None` si no se pudo leer). `None` si no es un enlace o no existe.
    fn link(&self, path: &str) -> Option<Option<String>>;
    /// Junctions y enlaces a carpetas que hay bajo la carpeta `dir` (sin entrar en ellos), con su
    /// destino. Recorrido acotado.
    fn links_under(&self, dir: &str) -> Vec<(String, Option<String>)>;
}

/// Sin sistema de archivos: nunca hay enlaces.
#[derive(Clone, Copy, Debug, Default)]
pub struct NoFs;

impl Fs for NoFs {
    fn link(&self, _path: &str) -> Option<Option<String>> {
        None
    }

    fn links_under(&self, _dir: &str) -> Vec<(String, Option<String>)> {
        Vec::new()
    }
}

/// El sistema de archivos real. Un enlace es un punto de reanálisis de tipo "name surrogate"
/// (junction o enlace simbólico); los marcadores de `OneDrive` y otros reanálisis no cuentan.
#[derive(Clone, Copy, Debug, Default)]
pub struct RealFs;

/// Destino de un enlace, sin el prefijo `\\?\` de Windows.
fn link_target(path: &Path) -> Option<String> {
    let target = std::fs::read_link(path).ok()?;
    let text = target.to_string_lossy().into_owned();
    Some(
        text.strip_prefix(r"\\?\")
            .or_else(|| text.strip_prefix(r"\??\"))
            .map_or_else(|| text.clone(), str::to_string),
    )
}

/// ¿`path` es un enlace (junction o simbólico) a una carpeta?
fn is_dir_link(path: &Path) -> bool {
    let Ok(meta) = std::fs::symlink_metadata(path) else {
        return false;
    };
    // `is_symlink` en Windows: punto de reanálisis "name surrogate" (enlace simbólico o junction).
    meta.file_type().is_symlink() && std::fs::metadata(path).is_ok_and(|m| m.is_dir())
}

impl Fs for RealFs {
    fn link(&self, path: &str) -> Option<Option<String>> {
        let p = Path::new(path);
        is_dir_link(p).then(|| link_target(p))
    }

    fn links_under(&self, dir: &str) -> Vec<(String, Option<String>)> {
        let mut out = Vec::new();
        let mut seen = 0usize;
        let mut pending = vec![(std::path::PathBuf::from(dir), 0usize)];
        while let Some((d, depth)) = pending.pop() {
            let Ok(entries) = std::fs::read_dir(&d) else { continue };
            for entry in entries.flatten() {
                seen += 1;
                if seen > MAX_SCAN_ENTRIES || out.len() >= MAX_LINKS {
                    return out;
                }
                let Ok(kind) = entry.file_type() else { continue };
                let path = entry.path();
                if kind.is_symlink() {
                    if is_dir_link(&path) {
                        out.push((path.to_string_lossy().into_owned(), link_target(&path)));
                    }
                } else if kind.is_dir() && depth < MAX_SCAN_DEPTH {
                    pending.push((path, depth + 1));
                }
            }
        }
        out
    }
}

/// Lo que se sabe del entorno del comando.
pub struct Ctx<'a> {
    /// Carpeta de la sesión (el proyecto del agente). Sin ella no se puede decir "fuera".
    pub root: Option<&'a str>,
    /// Carpeta donde corre el comando (si falta, la de la sesión).
    pub cwd: Option<&'a str>,
    /// Carpeta personal del usuario.
    pub home: Option<&'a str>,
    /// Variables de entorno (las del agente).
    pub env: &'a dyn Fn(&str) -> Option<String>,
    pub fs: &'a dyn Fs,
}

impl std::fmt::Debug for Ctx<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Ctx")
            .field("root", &self.root)
            .field("cwd", &self.cwd)
            .field("home", &self.home)
            .finish_non_exhaustive()
    }
}

/// Analiza un comando de Bash o PowerShell.
pub fn analyze(command: &str, ctx: &Ctx<'_>) -> Verdict {
    let mut v = Verdict::default();
    analyze_into(command, ctx, 0, &mut v);
    sql(command, &mut v);
    v
}

fn analyze_into(command: &str, ctx: &Ctx<'_>, depth: usize, v: &mut Verdict) {
    for seg in split(command, ctx) {
        segment(&seg, ctx, depth, v);
    }
}

// ── Rutas ──────────────────────────────────────────────────────────────────

/// Ruta absoluta normalizada (sin `.` ni `..`): unidad (`C:`, `\\servidor\recurso` o vacía para
/// `/` de Unix) y partes, con sus mayúsculas originales.
#[derive(Clone, Debug, PartialEq, Eq)]
struct NPath {
    drive: String,
    parts: Vec<String>,
}

impl NPath {
    fn key(&self) -> (String, Vec<String>) {
        (
            self.drive.to_lowercase(),
            self.parts.iter().map(|p| p.to_lowercase()).collect(),
        )
    }

    fn starts_with(&self, other: &NPath) -> bool {
        let (d, p) = self.key();
        let (od, op) = other.key();
        d == od && p.len() >= op.len() && p[..op.len()] == op[..]
    }

    fn same(&self, other: &NPath) -> bool {
        self.key() == other.key()
    }

    fn is_root(&self) -> bool {
        self.parts.is_empty()
    }

    fn display(&self) -> String {
        if self.drive.is_empty() {
            format!("/{}", self.parts.join("/"))
        } else {
            format!("{}\\{}", self.drive, self.parts.join("\\"))
        }
    }

    /// Une partes relativas (`.` y `..` incluidos).
    fn push_parts<'s>(&mut self, parts: impl Iterator<Item = &'s str>) {
        for part in parts {
            match part {
                "" | "." => {}
                ".." => {
                    self.parts.pop();
                }
                p => self.parts.push(p.to_string()),
            }
        }
    }

    /// Ruta de cada prefijo, del más corto al más largo (sin la raíz).
    fn prefixes(&self) -> Vec<NPath> {
        (1..=self.parts.len())
            .map(|n| NPath {
                drive: self.drive.clone(),
                parts: self.parts[..n].to_vec(),
            })
            .collect()
    }
}

fn is_sep(c: char) -> bool {
    c == '/' || c == '\\'
}

/// Ruta absoluta de `s`, relativa a `base` si hace falta. `None` si es relativa y no hay base.
fn resolve(s: &str, base: Option<&NPath>) -> Option<NPath> {
    let s = s.strip_prefix(r"\\?\").unwrap_or(s);
    let b = s.as_bytes();
    // `C:\…`, `C:/…`, `C:` o `C:algo`.
    if b.len() >= 2 && b[0].is_ascii_alphabetic() && b[1] == b':' {
        let mut p = NPath {
            drive: format!("{}:", char::from(b[0]).to_ascii_uppercase()),
            parts: Vec::new(),
        };
        p.push_parts(s[2..].split(is_sep));
        return Some(p);
    }
    // UNC: `\\servidor\recurso\…`.
    if (s.starts_with(r"\\") || s.starts_with("//")) && s.len() > 2 {
        let mut it = s[2..].split(is_sep).filter(|x| !x.is_empty());
        let server = it.next()?;
        let share = it.next().unwrap_or("");
        let mut p = NPath {
            drive: format!(r"\\{server}\{share}"),
            parts: Vec::new(),
        };
        p.push_parts(it);
        return Some(p);
    }
    // Git Bash: `/c/Users/…` es `C:\Users\…`.
    if b.len() >= 2 && b[0] == b'/' && b[1].is_ascii_alphabetic() && (b.len() == 2 || b[2] == b'/') {
        let mut p = NPath {
            drive: format!("{}:", char::from(b[1]).to_ascii_uppercase()),
            parts: Vec::new(),
        };
        p.push_parts(s[2..].split(is_sep));
        return Some(p);
    }
    if s.starts_with('/') {
        let mut p = NPath {
            drive: String::new(),
            parts: Vec::new(),
        };
        p.push_parts(s.split(is_sep));
        return Some(p);
    }
    // `\algo`: raíz de la unidad de la base.
    if s.starts_with('\\') {
        let mut p = NPath {
            drive: base?.drive.clone(),
            parts: Vec::new(),
        };
        p.push_parts(s.split(is_sep));
        return Some(p);
    }
    let mut p = base?.clone();
    p.push_parts(s.split(is_sep));
    Some(p)
}

/// Carpetas del sistema que nunca se borran enteras.
fn is_system(p: &NPath) -> bool {
    let (drive, parts) = p.key();
    let first = parts.first().map(String::as_str);
    if drive.is_empty() {
        return parts.len() == 1
            && matches!(
                first,
                Some("bin" | "boot" | "etc" | "home" | "lib" | "opt" | "root" | "sbin" | "usr" | "var" | "users")
            );
    }
    parts.len() == 1
        && matches!(
            first,
            Some("windows" | "program files" | "program files (x86)" | "programdata" | "users")
        )
}

// ── Separar el comando ─────────────────────────────────────────────────────

/// Una palabra del comando, sin comillas y con las variables expandidas.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct Word {
    text: String,
    /// Primera variable o sustitución que no se pudo expandir (`$X`, `$(…)`, `%X%`).
    unknown: Option<String>,
}

/// Una parte del comando (entre `;`, `&&`, `|`…).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct Segment {
    words: Vec<Word>,
    /// Recibe datos por una tubería (`… | rm`).
    piped: bool,
}

struct Splitter<'c, 'a> {
    ctx: &'c Ctx<'a>,
    out: Vec<Segment>,
    words: Vec<Word>,
    cur: Option<Word>,
    piped: bool,
}

impl Splitter<'_, '_> {
    fn word(&mut self) -> &mut Word {
        self.cur.get_or_insert_with(Word::default)
    }

    fn end_word(&mut self) {
        if let Some(w) = self.cur.take() {
            self.words.push(w);
        }
    }

    /// Cierra la parte; la siguiente recibe datos por tubería si `pipe`.
    fn end_segment(&mut self, pipe: bool) {
        self.end_word();
        if !self.words.is_empty() {
            self.out.push(Segment {
                words: std::mem::take(&mut self.words),
                piped: self.piped,
            });
        }
        self.piped = pipe;
    }

    fn lookup(&self, name: &str) -> Option<String> {
        match name.to_ascii_lowercase().as_str() {
            "pwd" => self.ctx.cwd.or(self.ctx.root).map(str::to_string),
            "home" | "userprofile" => (self.ctx.env)(name).or_else(|| self.ctx.home.map(str::to_string)),
            _ => (self.ctx.env)(name),
        }
        .filter(|v| !v.is_empty())
    }

    fn unknown(&mut self, what: String) {
        let w = self.word();
        if w.unknown.is_none() {
            w.unknown = Some(what);
        }
    }

    /// `$…` en `chars[i]`: expande y devuelve el índice siguiente.
    #[expect(
        clippy::many_single_char_names,
        reason = "índices de un analizador: i, j, k, n y c se leen mejor cortos"
    )]
    fn dollar(&mut self, chars: &[char], i: usize) -> usize {
        let n = chars.len();
        let next = chars.get(i + 1).copied();
        match next {
            Some('(') => {
                // `$(…)`: sustitución de comando, se salta entera.
                let mut depth = 0usize;
                let mut j = i + 1;
                while j < n {
                    match chars[j] {
                        '(' => depth += 1,
                        ')' => {
                            depth -= 1;
                            if depth == 0 {
                                break;
                            }
                        }
                        _ => {}
                    }
                    j += 1;
                }
                self.unknown("$(…)".into());
                j + 1
            }
            Some('{') => {
                let end = chars[i + 2..].iter().position(|&c| c == '}').map_or(n, |p| i + 2 + p);
                let name: String = chars[i + 2..end.min(n)].iter().collect();
                // `${X:-valor}` y parecidos: solo el nombre.
                let name: String = name
                    .chars()
                    .take_while(|c| c.is_ascii_alphanumeric() || *c == '_')
                    .collect();
                self.expand(&name, &format!("${{{name}}}"));
                end + 1
            }
            Some(c) if c.is_ascii_alphabetic() || c == '_' => {
                let mut j = i + 1;
                while j < n && (chars[j].is_ascii_alphanumeric() || chars[j] == '_') {
                    j += 1;
                }
                let mut name: String = chars[i + 1..j].iter().collect();
                // `$env:NOMBRE` de PowerShell.
                if name.eq_ignore_ascii_case("env") && chars.get(j) == Some(&':') {
                    let mut k = j + 1;
                    while k < n && (chars[k].is_ascii_alphanumeric() || chars[k] == '_') {
                        k += 1;
                    }
                    name = chars[j + 1..k].iter().collect();
                    let shown = format!("$env:{name}");
                    self.expand(&name, &shown);
                    return k;
                }
                let lower = name.to_ascii_lowercase();
                if matches!(lower.as_str(), "true" | "false" | "null") {
                    let w = self.word();
                    w.text.push('$');
                    w.text.push_str(&name);
                } else if matches!(lower.as_str(), "_" | "psitem" | "input" | "args") {
                    self.unknown(format!("${name}"));
                } else {
                    self.expand(&name, &format!("${name}"));
                }
                j
            }
            Some(c) if !c.is_whitespace() && !"\"'".contains(c) => {
                // `$1`, `$@`, `$?`…
                self.unknown(format!("${c}"));
                i + 2
            }
            _ => {
                self.word().text.push('$');
                i + 1
            }
        }
    }

    fn expand(&mut self, name: &str, shown: &str) {
        match self.lookup(name) {
            Some(value) => self.word().text.push_str(&value),
            None => self.unknown(shown.to_string()),
        }
    }

    /// `%NOMBRE%` de cmd en `chars[i]`: expande si cierra; si no, `%` literal.
    fn percent(&mut self, chars: &[char], i: usize) -> usize {
        let rest = &chars[i + 1..];
        if let Some(end) = rest.iter().position(|&c| c == '%') {
            let name: String = rest[..end].iter().collect();
            if !name.is_empty()
                && name
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '(' || c == ')')
            {
                self.expand(&name, &format!("%{name}%"));
                return i + end + 2;
            }
        }
        self.word().text.push('%');
        i + 1
    }

    /// Salta una redirección (`> archivo`, `2>&1`, `2>$null`) desde `chars[i]`.
    fn redirect(&mut self, chars: &[char], mut i: usize) -> usize {
        // `2>` / `2>>`: el número es parte de la redirección.
        if self
            .cur
            .as_ref()
            .is_some_and(|w| !w.text.is_empty() && w.text.chars().all(|c| c.is_ascii_digit()))
        {
            self.cur = None;
        }
        self.end_word();
        let n = chars.len();
        while i < n && matches!(chars[i], '>' | '<' | '&') {
            i += 1;
        }
        while i < n && chars[i] == ' ' {
            i += 1;
        }
        // El destino: hasta un espacio o separador.
        while i < n && !chars[i].is_whitespace() && !";|&".contains(chars[i]) {
            i += 1;
        }
        i
    }

    fn run(mut self, command: &str) -> Vec<Segment> {
        let chars: Vec<char> = command.chars().collect();
        let n = chars.len();
        let mut i = 0;
        while i < n {
            let c = chars[i];
            match c {
                '\'' => {
                    let w = self.word();
                    i += 1;
                    while i < n && chars[i] != '\'' {
                        w.text.push(chars[i]);
                        i += 1;
                    }
                    i += 1;
                }
                '"' => {
                    self.word();
                    i += 1;
                    while i < n && chars[i] != '"' {
                        match chars[i] {
                            '\\' | '`' if chars.get(i + 1) == Some(&'"') => {
                                self.word().text.push('"');
                                i += 2;
                            }
                            '$' => i = self.dollar(&chars, i),
                            '%' => i = self.percent(&chars, i),
                            ch => {
                                self.word().text.push(ch);
                                i += 1;
                            }
                        }
                    }
                    i += 1;
                }
                ' ' | '\t' | '\r' => {
                    self.end_word();
                    i += 1;
                }
                '\n' | ';' => {
                    self.end_segment(false);
                    i += 1;
                }
                '|' => {
                    let double = chars.get(i + 1) == Some(&'|');
                    self.end_segment(!double);
                    i += if double { 2 } else { 1 };
                }
                '&' => {
                    // `&>` es una redirección.
                    if chars.get(i + 1) == Some(&'>') {
                        i = self.redirect(&chars, i);
                        continue;
                    }
                    let double = chars.get(i + 1) == Some(&'&');
                    self.end_segment(false);
                    i += if double { 2 } else { 1 };
                }
                '>' | '<' => i = self.redirect(&chars, i),
                '(' | ')' | '{' | '}' if self.cur.is_none() => {
                    // `{ … }` de PowerShell recibe lo de la tubería (`ForEach-Object { … }`).
                    let keep = self.piped || !self.out.is_empty() && self.words.is_empty();
                    let piped = self.piped || (c == '{' && keep);
                    self.end_segment(piped);
                    i += 1;
                }
                '#' if self.cur.is_none() => {
                    while i < n && chars[i] != '\n' {
                        i += 1;
                    }
                }
                '$' => i = self.dollar(&chars, i),
                '%' => i = self.percent(&chars, i),
                '~' if self.cur.is_none() && chars.get(i + 1).is_none_or(|&c| is_sep(c) || c.is_whitespace()) => {
                    match self.lookup("HOME") {
                        Some(home) => self.word().text.push_str(&home),
                        None => self.unknown("~".into()),
                    }
                    i += 1;
                }
                '`' if chars.get(i + 1).is_some() => {
                    self.word().text.push(chars[i + 1]);
                    i += 2;
                }
                ch => {
                    self.word().text.push(ch);
                    i += 1;
                }
            }
        }
        self.end_segment(false);
        self.out
    }
}

fn split(command: &str, ctx: &Ctx<'_>) -> Vec<Segment> {
    Splitter {
        ctx,
        out: Vec::new(),
        words: Vec::new(),
        cur: None,
        piped: false,
    }
    .run(command)
}

// ── Cada parte ─────────────────────────────────────────────────────────────

/// Nombre del programa: sin carpeta ni extensión, en minúsculas.
fn program(word: &str) -> String {
    let name = word.rsplit(is_sep).next().unwrap_or(word).to_ascii_lowercase();
    for ext in [".exe", ".cmd", ".bat", ".com"] {
        if let Some(stem) = name.strip_suffix(ext) {
            return stem.to_string();
        }
    }
    name
}

/// `NOMBRE=valor` delante de un comando.
fn is_assignment(word: &str) -> bool {
    word.split_once('=').is_some_and(|(name, _)| {
        !name.is_empty()
            && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
            && !name.starts_with(|c: char| c.is_ascii_digit())
    })
}

fn segment(seg: &Segment, ctx: &Ctx<'_>, depth: usize, v: &mut Verdict) {
    let mut words: &[Word] = &seg.words;
    let mut piped = seg.piped;
    // Prefijos que no cambian qué se ejecuta.
    loop {
        let Some(first) = words.first() else { return };
        let name = program(&first.text);
        if is_assignment(&first.text) {
            words = &words[1..];
        } else if matches!(
            name.as_str(),
            "sudo" | "doas" | "env" | "nohup" | "time" | "command" | "builtin" | "exec" | "nice"
        ) {
            words = &words[1..];
            while words.first().is_some_and(|w| w.text.starts_with('-')) {
                words = &words[1..];
            }
        } else if name == "xargs" {
            piped = true;
            words = &words[1..];
            while words.first().is_some_and(|w| w.text.starts_with('-')) {
                words = &words[1..];
            }
        } else {
            break;
        }
    }
    let Some(first) = words.first() else { return };
    let name = program(&first.text);
    let args = &words[1..];
    match name.as_str() {
        "bash" | "sh" | "zsh" | "dash" | "ksh" => nested_unix(args, ctx, depth, v),
        "cmd" => nested_cmd(args, ctx, depth, v),
        "powershell" | "pwsh" => nested_powershell(args, ctx, depth, v),
        "wsl" => nested_wsl(args, depth, v),
        "rm" | "remove-item" | "ri" | "del" | "erase" | "rd" | "rmdir" => delete(&name, args, piped, ctx, v),
        "format" => {
            if let Some(d) = args.iter().find(|w| is_drive(&w.text)) {
                v.push(Level::High, format!("Formatea la unidad {}", d.text.to_uppercase()));
            }
        }
        "format-volume" | "clear-disk" | "initialize-disk" | "remove-partition" => {
            v.push(Level::High, format!("{} borra una unidad o partición", first.text));
        }
        "diskpart" => v.push(Level::High, "diskpart puede borrar unidades y particiones"),
        "dd" => {
            if args.iter().any(|w| {
                let t = w.text.to_ascii_lowercase();
                t.starts_with("of=/dev/") || t.starts_with(r"of=\\.\")
            }) {
                v.push(Level::High, "dd escribe directo sobre un disco");
            }
        }
        n if n.starts_with("mkfs") => v.push(Level::High, format!("{n} formatea una unidad")),
        "git" => git(args, v),
        _ => {}
    }
}

fn is_drive(s: &str) -> bool {
    let b = s.as_bytes();
    b.len() == 2 && b[0].is_ascii_alphabetic() && b[1] == b':'
}

fn join(words: &[Word]) -> String {
    words.iter().map(|w| w.text.as_str()).collect::<Vec<_>>().join(" ")
}

/// `bash -c "…"` / `bash -lc "…"`.
fn nested_unix(args: &[Word], ctx: &Ctx<'_>, depth: usize, v: &mut Verdict) {
    if depth >= MAX_DEPTH {
        return;
    }
    let pos = args.iter().position(|w| {
        let t = &w.text;
        t.starts_with('-') && !t.starts_with("--") && t.contains('c')
    });
    if let Some(script) = pos.and_then(|p| args.get(p + 1)) {
        analyze_into(&script.text, ctx, depth + 1, v);
    }
}

/// `cmd /c …` / `cmd /k …`.
fn nested_cmd(args: &[Word], ctx: &Ctx<'_>, depth: usize, v: &mut Verdict) {
    if depth >= MAX_DEPTH {
        return;
    }
    if let Some(p) = args
        .iter()
        .position(|w| w.text.eq_ignore_ascii_case("/c") || w.text.eq_ignore_ascii_case("/k"))
    {
        analyze_into(&join(&args[p + 1..]), ctx, depth + 1, v);
    }
}

/// `powershell -Command …` / `pwsh -c …` (y `-EncodedCommand`, que no se puede revisar).
fn nested_powershell(args: &[Word], ctx: &Ctx<'_>, depth: usize, v: &mut Verdict) {
    if depth >= MAX_DEPTH {
        return;
    }
    for (i, w) in args.iter().enumerate() {
        let t = w.text.to_ascii_lowercase();
        let Some(flag) = t.strip_prefix('-') else { continue };
        if matches!(flag, "e" | "ec") || (flag.len() >= 2 && "encodedcommand".starts_with(flag)) {
            v.push(
                Level::High,
                "PowerShell con -EncodedCommand: el comando no se puede revisar",
            );
            return;
        }
        if !flag.is_empty() && "command".starts_with(flag) {
            analyze_into(&join(&args[i + 1..]), ctx, depth + 1, v);
            return;
        }
    }
}

/// `wsl rm -rf …` / `wsl -e …` / `wsl -- …`: rutas de Linux, sin carpeta de la sesión.
fn nested_wsl(args: &[Word], depth: usize, v: &mut Verdict) {
    if depth >= MAX_DEPTH {
        return;
    }
    let start = args
        .iter()
        .position(|w| matches!(w.text.as_str(), "--" | "-e" | "--exec"))
        .map_or_else(
            || args.iter().position(|w| !w.text.starts_with('-')).unwrap_or(args.len()),
            |p| p + 1,
        );
    let linux = Ctx {
        root: None,
        cwd: None,
        home: None,
        env: &|_| None,
        fs: &NoFs,
    };
    analyze_into(&join(&args[start..]), &linux, depth + 1, v);
}

// ── Borrados ───────────────────────────────────────────────────────────────

/// Letras de opciones cortas de `rm` que pueden ir juntas (`-rf`, `-Rfv`).
const RM_SHORT: &str = "rRfdivIP";

/// ¿Es un grupo de opciones cortas de `rm` que incluye `letter`?
fn short_cluster(t: &str, letter: char) -> bool {
    t.strip_prefix('-').is_some_and(|f| {
        !f.is_empty() && !f.starts_with('-') && f.chars().all(|c| RM_SHORT.contains(c)) && f.contains(letter)
    })
}

/// ¿`t` (en minúsculas, con `-`) es el parámetro de PowerShell `full` abreviado (mínimo `min` letras)?
fn ps_param(t: &str, full: &str, min: usize) -> bool {
    let t = t.split(':').next().unwrap_or(t);
    t.strip_prefix('-')
        .is_some_and(|f| f.len() >= min && full.starts_with(f))
}

/// Parámetros de `Remove-Item` que llevan un valor que no es una ruta a borrar.
fn ps_value_param(t: &str) -> bool {
    ["filter", "include", "exclude", "credential", "stream"]
        .iter()
        .any(|p| ps_param(t, p, 3))
}

/// Parámetros cuyo valor es la ruta a borrar.
fn ps_path_param(t: &str) -> bool {
    ps_param(t, "path", 2) || ps_param(t, "literalpath", 2) || t == "-lp" || ps_param(t, "pspath", 3)
}

fn delete(name: &str, args: &[Word], piped: bool, ctx: &Ctx<'_>, v: &mut Verdict) {
    let mut recursive = false;
    let mut targets: Vec<&Word> = Vec::new();
    let mut only_targets = false;
    let mut i = 0;
    while i < args.len() {
        let w = &args[i];
        let t = w.text.to_ascii_lowercase();
        i += 1;
        if only_targets || (w.unknown.is_some() && !t.starts_with('-')) {
            targets.push(w);
            continue;
        }
        if t == "--" {
            only_targets = true;
            continue;
        }
        if t.starts_with('-') {
            if ps_param(&t, "whatif", 2) {
                // Simulacro: no borra nada.
                return;
            }
            if t == "--recursive" || short_cluster(&w.text, 'r') || short_cluster(&w.text, 'R') {
                recursive = true;
            } else if ps_param(&t, "recurse", 3) {
                recursive = !t.ends_with(":$false");
            } else if ps_path_param(&t) {
                match t.split_once(':') {
                    Some((_, value)) if !value.is_empty() => {
                        targets.push(w);
                    }
                    _ => {
                        if let Some(next) = args.get(i) {
                            targets.push(next);
                            i += 1;
                        }
                    }
                }
            } else if ps_value_param(&t) && !t.contains(':') {
                i += 1;
            }
            continue;
        }
        // Opciones de cmd: `/s`, `/q`, `/f`, `/a:h` (una letra; `/c/Users` es una ruta de Git Bash).
        let switch = t
            .as_bytes()
            .get(1)
            .is_some_and(|c| c.is_ascii_alphabetic() || *c == b'?');
        if t.starts_with('/') && switch && (t.len() == 2 || t.as_bytes().get(2) == Some(&b':')) {
            if t == "/s" {
                recursive = true;
            }
            continue;
        }
        targets.push(w);
    }
    // `rmdir` de Unix sin `-r`/`/s` solo borra carpetas vacías.
    if name == "rmdir" && !recursive && targets.iter().all(|w| w.unknown.is_none()) {
        return;
    }
    if targets.is_empty() {
        if piped && recursive {
            v.push(
                Level::High,
                "Borra en forma recursiva lo que llega por la tubería (sin ruta en el comando)",
            );
        } else if piped {
            v.push(Level::Low, "Borra lo que llega por la tubería");
        }
        return;
    }
    for w in targets {
        for part in split_list(w) {
            path_risk(&part, recursive, ctx, v);
        }
    }
}

/// `a,b` de PowerShell son dos rutas (una ruta con `:` de unidad no se parte mal: la coma va entre
/// rutas).
fn split_list(w: &Word) -> Vec<Word> {
    let text = match w.text.split_once(':') {
        // `-Path:valor`
        Some((flag, value)) if flag.starts_with('-') => value,
        _ => w.text.as_str(),
    };
    let parts: Vec<Word> = text
        .split(',')
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|s| Word {
            text: s.to_string(),
            unknown: w.unknown.clone(),
        })
        .collect();
    // `$X` sin valor deja el texto vacío: igual es una ruta (desconocida).
    if parts.is_empty() && w.unknown.is_some() {
        return vec![w.clone()];
    }
    parts
}

/// Riesgo de borrar la ruta `w` (con `recursive`).
fn path_risk(w: &Word, recursive: bool, ctx: &Ctx<'_>, v: &mut Verdict) {
    if let Some(var) = &w.unknown {
        v.push(
            Level::High,
            format!("Borra una ruta con {var}, que no se puede saber de antemano"),
        );
        return;
    }
    let raw = w.text.trim();
    if raw.is_empty() {
        return;
    }
    // Comodines: se juzga la carpeta donde están (`dist/*` → `dist`, `*` → la actual).
    let wild = raw.find(['*', '?']);
    let base = match wild {
        Some(pos) => match raw[..pos].rfind(is_sep) {
            Some(0) => &raw[..1],
            Some(s) => &raw[..s],
            None => ".",
        },
        None => raw,
    };
    // `*.tmp` borra solo algunos archivos de la carpeta; `*` o `*.*`, todo lo que tiene.
    let last = raw.rsplit(is_sep).next().unwrap_or(raw);
    let partial = wild.is_some() && !matches!(last, "*" | "*.*");
    let root = ctx.root.and_then(|r| resolve(r, None));
    let cwd = ctx.cwd.and_then(|c| resolve(c, None)).or_else(|| root.clone());
    let Some(p) = resolve(base, cwd.as_ref()) else {
        if recursive {
            v.push(Level::Low, format!("Borra {raw}"));
        }
        return;
    };
    let shown = p.display();
    if p.is_root() {
        v.push(Level::High, format!("Borra la raíz de la unidad {shown}"));
        return;
    }
    if let Some(home) = ctx.home.and_then(|h| resolve(h, None))
        && home.starts_with(&p)
    {
        v.push(Level::High, format!("Borra tu carpeta personal entera ({shown})"));
        return;
    }
    if is_system(&p) {
        v.push(Level::High, format!("Borra una carpeta del sistema ({shown})"));
        return;
    }
    match &root {
        Some(root) if !p.starts_with(root) => {
            v.push(Level::High, format!("Borra fuera de la carpeta de la sesión: {shown}"));
        }
        Some(root) if p.same(root) && !partial => {
            v.push(Level::High, format!("Borra la carpeta de la sesión entera ({shown})"));
        }
        _ => {
            if !link_risk(&p, root.as_ref(), recursive, ctx, v) && recursive {
                v.push(Level::Low, format!("Borra {raw} dentro de la carpeta de la sesión"));
            }
        }
    }
}

/// Junctions y enlaces en el camino o dentro de lo que se borra. `true` si agregó un hallazgo.
fn link_risk(p: &NPath, root: Option<&NPath>, recursive: bool, ctx: &Ctx<'_>, v: &mut Verdict) -> bool {
    let skip = root.map_or(p.parts.len().saturating_sub(1), |r| r.parts.len());
    for q in p.prefixes().into_iter().skip(skip) {
        if let Some(dest) = ctx.fs.link(&q.display()) {
            let dest = dest.unwrap_or_else(|| "destino desconocido".into());
            let what = if q.same(p) {
                format!("{} es un junction o enlace simbólico → {dest}", q.display())
            } else {
                format!(
                    "La ruta pasa por un junction o enlace simbólico: {} → {dest}",
                    q.display()
                )
            };
            v.push(Level::High, what);
            return true;
        }
    }
    if !recursive {
        return false;
    }
    let mut found = false;
    for (link, dest) in ctx.fs.links_under(&p.display()) {
        let parent = resolve(&link, None).map(|mut l| {
            l.parts.pop();
            l
        });
        let inside = dest
            .as_deref()
            .and_then(|d| resolve(d, parent.as_ref()))
            .is_some_and(|d| d.starts_with(p));
        if !inside {
            let dest = dest.unwrap_or_else(|| "destino desconocido".into());
            v.push(
                Level::High,
                format!("Dentro hay un junction o enlace simbólico que apunta fuera: {link} → {dest}"),
            );
            found = true;
        }
    }
    found
}

// ── git ────────────────────────────────────────────────────────────────────

fn git(args: &[Word], v: &mut Verdict) {
    // Opciones globales antes del subcomando (`-C carpeta`, `-c clave=valor`, `--no-pager`…).
    let mut i = 0;
    while let Some(w) = args.get(i) {
        match w.text.as_str() {
            "-C" | "-c" | "--git-dir" | "--work-tree" | "--namespace" => i += 2,
            t if t.starts_with('-') => i += 1,
            _ => break,
        }
    }
    let Some(sub) = args.get(i) else { return };
    let rest: Vec<&str> = args[i + 1..].iter().map(|w| w.text.as_str()).collect();
    let short = |letter: char| {
        rest.iter().any(|t| {
            t.strip_prefix('-')
                .is_some_and(|f| !f.starts_with('-') && f.contains(letter))
        })
    };
    match sub.text.as_str() {
        "push" => {
            let lease = rest
                .iter()
                .any(|t| t.starts_with("--force-with-lease") || *t == "--force-if-includes");
            let force = rest.iter().any(|t| *t == "--force" || *t == "--mirror")
                || rest.iter().any(|t| {
                    t.strip_prefix('-')
                        .is_some_and(|f| !f.starts_with('-') && f.contains('f'))
                })
                || rest.iter().skip(1).any(|t| t.starts_with('+'));
            if force {
                v.push(
                    Level::High,
                    "git push --force: reescribe el historial del repositorio remoto",
                );
            } else if lease {
                v.push(Level::Low, "git push --force-with-lease");
            }
        }
        "reset" if rest.contains(&"--hard") => {
            v.push(Level::High, "git reset --hard: descarta los cambios sin confirmar");
        }
        "clean" => {
            let dry = rest.contains(&"--dry-run") || short('n');
            let force = rest.contains(&"--force") || short('f');
            if force && !dry {
                let mut what = String::from("git clean: borra los archivos sin seguimiento");
                if short('x') {
                    what.push_str(" y los ignorados (.env, compilados…)");
                }
                if short('d') {
                    what.push_str(", también carpetas");
                }
                v.push(Level::High, what);
            }
        }
        _ => {}
    }
}

// ── SQL ────────────────────────────────────────────────────────────────────

fn sql(command: &str, v: &mut Verdict) {
    let words: Vec<String> = command
        .split(|c: char| !(c.is_ascii_alphanumeric() || c == '_'))
        .filter(|w| !w.is_empty())
        .map(str::to_ascii_lowercase)
        .collect();
    for pair in words.windows(2) {
        let what = match (pair[0].as_str(), pair[1].as_str()) {
            ("drop", "table") => "DROP TABLE",
            ("drop", "database") => "DROP DATABASE",
            ("drop", "schema") => "DROP SCHEMA",
            ("truncate", "table") => "TRUNCATE TABLE",
            _ => continue,
        };
        v.push(Level::High, format!("SQL destructivo: {what}"));
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;

    use super::*;

    const ROOT: &str = r"C:\proy\tienda";

    fn env(name: &str) -> Option<String> {
        match name.to_ascii_uppercase().as_str() {
            "TEMP" => Some(r"C:\Users\demo\AppData\Local\Temp".into()),
            "HOME" | "USERPROFILE" => Some(r"C:\Users\demo".into()),
            "OUT" => Some(r"C:\proy\tienda\dist".into()),
            _ => None,
        }
    }

    fn check_with(cmd: &str, fs: &dyn Fs) -> Verdict {
        let ctx = Ctx {
            root: Some(ROOT),
            cwd: Some(ROOT),
            home: Some(r"C:\Users\demo"),
            env: &env,
            fs,
        };
        analyze(cmd, &ctx)
    }

    fn check(cmd: &str) -> Verdict {
        check_with(cmd, &NoFs)
    }

    fn high(cmd: &str) -> bool {
        check(cmd).is_risky()
    }

    #[track_caller]
    fn assert_high(cmd: &str) {
        let v = check(cmd);
        assert!(v.is_risky(), "debería pedir confirmación: {cmd} → {v:?}");
    }

    #[track_caller]
    fn assert_safe(cmd: &str) {
        let v = check(cmd);
        assert!(!v.is_risky(), "no debería pedir confirmación: {cmd} → {v:?}");
    }

    #[test]
    fn rm_rf_dentro_del_repo_es_riesgo_bajo() {
        for cmd in [
            "rm -rf node_modules",
            "rm -rf ./dist build",
            "rm -fr target/debug",
            "Remove-Item -Recurse -Force node_modules",
            "Remove-Item node_modules -Recurse",
            "rd /s /q dist",
            "rmdir /s /q .\\dist",
            "del /s /q *.tmp",
            r"rm -rf C:\proy\tienda\dist",
            "rm -rf /c/proy/tienda/dist",
            "rm -rf $OUT",
            "rm -rf \"$OUT/cache\"",
        ] {
            let v = check(cmd);
            assert_eq!(v.level(), Some(Level::Low), "{cmd} → {v:?}");
        }
        assert!(check("rm -rf node_modules").reason().contains("node_modules"));
    }

    #[test]
    fn comandos_sin_borrar_no_marcan_nada() {
        for cmd in [
            "cargo test --all-features",
            "git status",
            "git log --oneline -5 3f2a9c1e5b7d2a4f6e8c0b1d3f5a7c9e1b3d5f7a",
            "ls -la",
            "echo \"rm -rf /\"",
            "rm archivo.txt",
            "rmdir vacia",
            "Get-ChildItem -Recurse -Force",
            "git push origin main",
            "git reset --soft HEAD~1",
            "git clean -n -d",
            "git clean -fdxn",
            "npm run format",
            "cargo fmt --all",
            "rm -rf",
            "Remove-Item -Recurse -Force dist -WhatIf",
            "# rm -rf /",
            "grep -r 'drop' src",
        ] {
            assert_safe(cmd);
        }
        assert_eq!(check("git status").level(), None);
        assert_eq!(check("echo \"rm -rf /\"").level(), None);
    }

    #[test]
    fn raiz_personal_y_sistema() {
        assert_high("rm -rf /");
        assert_high("rm -rf /*");
        assert_high(r"Remove-Item -Recurse -Force C:\");
        assert_high("rd /s /q C:");
        assert_high("rm -rf ~");
        assert_high("rm -rf ~/");
        assert_high("rm -rf $HOME");
        assert_high("Remove-Item -Recurse $env:USERPROFILE");
        assert_high("del /s /q %USERPROFILE%");
        assert_high(r"rd /s /q C:\Windows");
        assert_high(r"Remove-Item -Recurse 'C:\Program Files'");
        assert!(check("rm -rf /").reason().contains("raíz"));
        assert!(check("rm -rf ~").reason().contains("personal"));
    }

    #[test]
    fn fuera_de_la_carpeta_de_la_sesion() {
        assert_high(r"rm -rf C:\proy\otro");
        assert_high("rm -rf ../otro");
        assert_high("rm -rf ..");
        assert_high(r"Remove-Item -Recurse -Force D:\datos");
        assert_high("rm -rf $TEMP/cache");
        assert_high("rm /c/Users/demo/notas.txt");
        assert!(check("rm -rf ../otro").reason().contains("fuera de la carpeta"));
        // Un archivo suelto dentro: nada.
        assert_eq!(check("rm src/viejo.rs").level(), None);
    }

    #[test]
    fn la_carpeta_de_la_sesion_entera() {
        assert_high("rm -rf .");
        assert_high("rm -rf *");
        assert_high("rm -rf ./*");
        assert_high(r"Remove-Item -Recurse -Force C:\proy\tienda");
        assert!(check("rm -rf .").reason().contains("entera"));
        // Comodín dentro de una subcarpeta: bajo.
        assert_eq!(check("rm -rf dist/*").level(), Some(Level::Low));
    }

    #[test]
    fn variables_desconocidas_y_tuberias() {
        assert_high("rm -rf $BUILD_DIR");
        assert_high("rm -rf \"${STEAMROOT}/\"*");
        assert_high("rm -rf $(git rev-parse --show-toplevel)");
        assert_high("Get-ChildItem -Directory | ForEach-Object { Remove-Item $_ -Recurse -Force }");
        assert_high("find . -name '*.log' | xargs rm -rf");
        assert_high("Get-ChildItem C:\\x | Remove-Item -Recurse -Force");
        assert!(check("rm -rf $BUILD_DIR").reason().contains("$BUILD_DIR"));
        // Entre comillas simples no hay variables: es un nombre literal (raro, pero dentro).
        assert_eq!(check("rm -rf '$x'").level(), Some(Level::Low));
        // Asignación en el mismo comando: no se conoce de antemano.
        assert_high("D=dist; rm -rf $D");
    }

    #[test]
    fn separadores_y_comillas() {
        assert_high("cd src && rm -rf ../../otro");
        assert_high("npm test; git reset --hard");
        assert_high("cargo build || git push --force");
        assert_high("echo hola\nrm -rf /");
        assert_high("echo listo & rd /s /q C:\\");
        assert_high("rm -rf \"C:/proy/otro carpeta\"");
        assert_high("Remove-Item -LiteralPath 'D:\\datos' -Recurse");
        assert_high("Remove-Item -Path:D:\\datos -Recurse");
        assert_high("Remove-Item dist,D:\\datos -Recurse");
        assert_safe("echo 'a; rm -rf /'");
        assert_safe("git commit -m \"limpieza: rm -rf de dist\"");
        // La redirección no es una ruta a borrar.
        assert_eq!(check("rm -rf dist 2>/dev/null").level(), Some(Level::Low));
        assert_eq!(check("rm -rf dist > C:\\log.txt").level(), Some(Level::Low));
    }

    #[test]
    fn comandos_anidados() {
        assert_high("bash -c \"rm -rf /\"");
        assert_high("bash -lc 'git push -f origin main'");
        assert_high("cmd /c rd /s /q C:\\");
        assert_high("powershell -NoProfile -Command \"Remove-Item -Recurse -Force C:\\\"");
        assert_high("pwsh -c Remove-Item -Recurse ~");
        assert_high("powershell -EncodedCommand ZQBjAGgAbwA=");
        assert_high("wsl rm -rf /");
        assert_high("sudo rm -rf /");
        assert_high("env X=1 rm -rf ~");
        assert_safe("bash -c 'npm test'");
        assert_safe("cmd /c dir");
    }

    #[test]
    fn git_peligroso() {
        assert_high("git push --force");
        assert_high("git push -f origin main");
        assert_high("git push origin +main");
        assert_high("git push --mirror");
        assert_high("git -C ../otro push -fu origin dev");
        assert_high("git reset --hard HEAD~3");
        assert_high("git clean -fdx");
        assert_high("git clean -xfd");
        assert_high("git clean -f -d -x");
        assert_high("git clean --force");
        assert!(check("git clean -fdx").reason().contains("ignorados"));
        assert_eq!(check("git push --force-with-lease").level(), Some(Level::Low));
        assert_safe("git push -u origin main");
        assert_safe("git reset HEAD archivo.rs");
    }

    #[test]
    fn formatear_y_discos() {
        assert_high("format D: /q");
        assert_high("Format-Volume -DriveLetter D");
        assert_high("diskpart /s script.txt");
        assert_high("mkfs.ext4 /dev/sdb1");
        assert_high("dd if=/dev/zero of=/dev/sda bs=1M");
        assert_safe("dd if=a.img of=b.img");
        assert_safe("format");
    }

    #[test]
    fn sql_destructivo() {
        assert_high("psql -c \"DROP TABLE usuarios\"");
        assert_high("sqlite3 app.db 'drop   database prod'");
        assert_high("mysql -e 'TRUNCATE TABLE pedidos'");
        assert!(check("psql -c 'DROP TABLE x'").reason().contains("DROP TABLE"));
        assert_safe("echo dropdown table");
        assert_safe("npm run drop-cache");
    }

    /// Sistema de archivos falso: enlaces conocidos y lo que hay bajo cada carpeta.
    struct FakeFs {
        links: HashMap<String, String>,
        under: HashMap<String, Vec<(String, Option<String>)>>,
    }

    impl Fs for FakeFs {
        fn link(&self, path: &str) -> Option<Option<String>> {
            self.links.get(&path.to_lowercase()).map(|d| Some(d.clone()))
        }

        fn links_under(&self, dir: &str) -> Vec<(String, Option<String>)> {
            self.under.get(&dir.to_lowercase()).cloned().unwrap_or_default()
        }
    }

    #[test]
    fn junctions_y_enlaces() {
        let fs = FakeFs {
            links: HashMap::from([(r"c:\proy\tienda\datos".into(), r"D:\respaldo".into())]),
            under: HashMap::from([
                (
                    r"c:\proy\tienda\node_modules".to_string(),
                    vec![
                        // pnpm: el enlace apunta dentro de la misma carpeta (no cuenta).
                        (
                            r"C:\proy\tienda\node_modules\react".to_string(),
                            Some(r".pnpm\react@19\node_modules\react".to_string()),
                        ),
                    ],
                ),
                (
                    r"c:\proy\tienda\build".to_string(),
                    vec![(
                        r"C:\proy\tienda\build\compartido".to_string(),
                        Some(r"C:\Users\demo".to_string()),
                    )],
                ),
                (
                    r"c:\proy\tienda\tmp".to_string(),
                    vec![(r"C:\proy\tienda\tmp\x".to_string(), None)],
                ),
            ]),
        };
        let v = check_with("rm -rf node_modules", &fs);
        assert_eq!(v.level(), Some(Level::Low), "{v:?}");
        let v = check_with("Remove-Item -Recurse -Force build", &fs);
        assert!(v.is_risky());
        assert!(v.reason().contains("apunta fuera"), "{}", v.reason());
        assert!(check_with("rm -rf tmp", &fs).is_risky());
        // El destino mismo es un junction.
        let v = check_with("rm -rf datos", &fs);
        assert!(v.reason().contains("es un junction"), "{}", v.reason());
        // Pasa por un junction.
        let v = check_with(r"rd /s /q datos\viejos", &fs);
        assert!(v.reason().contains("pasa por un junction"), "{}", v.reason());
        // Sin borrado recursivo no se mira dentro.
        assert!(!check_with("rm build/a.txt", &fs).is_risky());
    }

    #[test]
    fn sin_carpeta_de_la_sesion() {
        let ctx = Ctx {
            root: None,
            cwd: None,
            home: Some(r"C:\Users\demo"),
            env: &env,
            fs: &NoFs,
        };
        assert!(analyze("rm -rf /", &ctx).is_risky());
        assert!(analyze("rm -rf ~", &ctx).is_risky());
        assert_eq!(analyze("rm -rf dist", &ctx).level(), Some(Level::Low));
        assert!(analyze("git push -f", &ctx).is_risky());
    }

    #[test]
    fn motivo_sin_repetir_y_acotado() {
        let v = check("rm -rf / ; rm -rf / ; git push -f; git reset --hard; git clean -fdx; rm -rf ~");
        let r = v.reason();
        assert_eq!(r.matches("raíz").count(), 1, "{r}");
        assert!(r.contains("(y "), "{r}");
        assert_eq!(Verdict::default().reason(), "");
    }

    #[test]
    fn rutas_normalizadas() {
        let base = resolve(r"C:\a\b", None);
        assert_eq!(
            resolve(r"..\c", base.as_ref()).map(|p| p.display()),
            Some(r"C:\a\c".into())
        );
        assert_eq!(resolve("/c/x/./y", None).map(|p| p.display()), Some(r"C:\x\y".into()));
        assert_eq!(
            resolve(r"\\srv\comp\d", None).map(|p| p.display()),
            Some(r"\\srv\comp\d".into())
        );
        assert_eq!(
            resolve(r"\temp", base.as_ref()).map(|p| p.display()),
            Some(r"C:\temp".into())
        );
        assert_eq!(resolve("/usr/lib", None).map(|p| p.display()), Some("/usr/lib".into()));
        assert_eq!(resolve("rel", None), None);
        assert!(high("rm -rf /usr"));
    }

    /// Con un junction real (Windows): la carpeta que se borra tiene uno que apunta fuera.
    #[cfg(windows)]
    #[test]
    fn junction_real_en_windows() {
        let base = std::env::temp_dir().join(format!("kuntur-guard-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let repo = base.join("repo");
        let fuera = base.join("fuera");
        std::fs::create_dir_all(repo.join("build")).unwrap();
        std::fs::create_dir_all(&fuera).unwrap();
        let link = repo.join("build").join("enlace");
        let ok = std::process::Command::new("cmd")
            .args(["/c", "mklink", "/J"])
            .arg(&link)
            .arg(&fuera)
            .output()
            .is_ok_and(|o| o.status.success());
        if ok {
            let root = repo.to_string_lossy().into_owned();
            let ctx = Ctx {
                root: Some(&root),
                cwd: Some(&root),
                home: None,
                env: &|_| None,
                fs: &RealFs,
            };
            let v = analyze("Remove-Item -Recurse -Force build", &ctx);
            assert!(v.is_risky(), "{v:?}");
            assert!(v.reason().contains("apunta fuera"), "{}", v.reason());
            // `fs::remove_dir` sobre el junction lo quita sin tocar su destino.
            std::fs::remove_dir(&link).unwrap();
            assert_eq!(analyze("rm -rf build", &ctx).level(), Some(Level::Low));
        }
        let _ = std::fs::remove_dir_all(&base);
    }
}

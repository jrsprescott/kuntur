//! Ícono y color de cada archivo del panel de Archivos según su extensión o su nombre, como VS Code
//! (tema Seti): Python azul, JavaScript amarillo, Excel verde, Word azul, PDF rojo, Rust naranja…
//! Las carpetas conocidas (`.git`, `src`, `docs`, `scripts`, `tests`…) tienen su ícono propio.
//!
//! Los colores están pensados para fondo oscuro; en un tema claro se oscurecen ([`for_theme`]) para
//! que se lean igual sobre blanco (contraste ≥ 3:1, el mínimo de WCAG para íconos).

use gpui_kit::assets::IconName;

/// Cómo se ve una entrada: el ícono y su color (`None` = el de siempre: acento en carpetas, gris en
/// archivos).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FileStyle {
    pub icon: IconName,
    pub color: Option<u32>,
}

/// Qué es la entrada del panel.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Entry {
    File,
    Dir,
    /// Carpeta desplegada.
    OpenDir,
}

/// `0xRRGGBB` a partir de sus tres canales.
const fn rgb(r: u8, g: u8, b: u8) -> u32 {
    ((r as u32) << 16) | ((g as u32) << 8) | (b as u32)
}

// Paleta (fondo oscuro): Seti (VS Code), Office y los colores de cada lenguaje.
pub const BLUE: u32 = rgb(0x51, 0x9a, 0xba);
pub const YELLOW: u32 = rgb(0xcb, 0xcb, 0x41);
pub const ORANGE: u32 = rgb(0xe3, 0x79, 0x33);
pub const RED: u32 = rgb(0xe0, 0x55, 0x5a);
pub const GREEN: u32 = rgb(0x8d, 0xc1, 0x49);
pub const PURPLE: u32 = rgb(0xa0, 0x74, 0xc4);
pub const PINK: u32 = rgb(0xf5, 0x53, 0x85);
pub const GREY: u32 = rgb(0x8a, 0x99, 0xa6);
pub const RUST: u32 = rgb(0xde, 0xa5, 0x84);
pub const PYTHON: u32 = rgb(0x4b, 0x8b, 0xbe);
pub const TYPESCRIPT: u32 = rgb(0x31, 0x78, 0xc6);
pub const EXCEL: u32 = rgb(0x33, 0xc4, 0x81);
pub const WORD: u32 = rgb(0x4a, 0x8f, 0xe7);
pub const POWERPOINT: u32 = rgb(0xe8, 0x69, 0x3f);
pub const GIT: u32 = rgb(0xf1, 0x4e, 0x32);
pub const DOCKER: u32 = rgb(0x24, 0x96, 0xed);
pub const POWERSHELL: u32 = rgb(0x53, 0x91, 0xfe);

/// Todos los colores de la paleta (para la prueba de contraste).
#[cfg(test)]
pub const PALETTE: [u32; 17] = [
    BLUE, YELLOW, ORANGE, RED, GREEN, PURPLE, PINK, GREY, RUST, PYTHON, TYPESCRIPT, EXCEL, WORD, POWERPOINT, GIT,
    DOCKER, POWERSHELL,
];

/// Ícono y color de una entrada del panel.
pub fn file_style(name: &str, entry: Entry) -> FileStyle {
    let lower = name.to_ascii_lowercase();
    let (icon, color) = match entry {
        Entry::File => by_name(&lower)
            .or_else(|| by_extension(&lower))
            .unwrap_or((IconName::File, None)),
        Entry::Dir => folder_style(&lower, false),
        Entry::OpenDir => folder_style(&lower, true),
    };
    FileStyle { icon, color }
}

fn folder_style(lower: &str, expanded: bool) -> (IconName, Option<u32>) {
    match lower {
        ".git" => (IconName::FolderGit2, Some(GIT)),
        ".github" | ".gitlab" => (IconName::FolderGit, Some(GREY)),
        "src" | "lib" | "crates" | "app" | "packages" => (IconName::FolderCode, Some(BLUE)),
        "scripts" | "bin" | "tools" => (IconName::FolderCog, Some(GREEN)),
        "test" | "tests" | "spec" | "__tests__" => (IconName::FolderCheck, Some(GREEN)),
        "docs" | "doc" => (IconName::FolderBookmark, Some(BLUE)),
        "target" | "dist" | "build" | "out" | "node_modules" | "__pycache__" | ".venv" | "venv" => {
            (IconName::FolderOutput, Some(GREY))
        }
        "assets" | "images" | "img" | "public" | "static" | "themes" => (IconName::FolderHeart, Some(PURPLE)),
        ".vscode" | ".idea" | ".claude" | ".cargo" | "config" | ".config" => (IconName::FolderCog, Some(GREY)),
        _ if expanded => (IconName::FolderOpen, None),
        _ => (IconName::Folder, None),
    }
}

/// Archivos conocidos por su nombre (tienen prioridad sobre la extensión).
fn by_name(lower: &str) -> Option<(IconName, Option<u32>)> {
    let style = match lower {
        "cargo.toml" | "cargo.lock" => (IconName::Package, Some(RUST)),
        "package.json" | "package-lock.json" | "pnpm-lock.yaml" | "yarn.lock" => (IconName::Package, Some(GREEN)),
        "pyproject.toml" | "requirements.txt" | "pipfile" => (IconName::Package, Some(PYTHON)),
        ".gitignore" | ".gitattributes" | ".gitmodules" => (IconName::GitBranch, Some(GIT)),
        "dockerfile" | ".dockerignore" | "compose.yaml" | "docker-compose.yml" => (IconName::Container, Some(DOCKER)),
        "makefile" | "justfile" => (IconName::FileTerminal, Some(ORANGE)),
        _ if lower.starts_with("license") || lower.starts_with("copying") => (IconName::Scale, Some(YELLOW)),
        _ if lower.starts_with("readme") => (IconName::BookOpen, Some(BLUE)),
        _ if lower.starts_with("changelog") => (IconName::FileClock, Some(BLUE)),
        _ if lower == ".env" || lower.starts_with(".env.") => (IconName::FileKey, Some(YELLOW)),
        _ => return None,
    };
    Some(style)
}

fn by_extension(lower: &str) -> Option<(IconName, Option<u32>)> {
    let ext = lower.rsplit_once('.').map(|(_, e)| e)?;
    let style = match ext {
        // Código.
        "rs" => (IconName::FileCode, Some(RUST)),
        "py" | "pyi" | "pyw" | "ipynb" => (IconName::FileCode, Some(PYTHON)),
        "js" | "mjs" | "cjs" | "jsx" => (IconName::FileCode, Some(YELLOW)),
        "ts" | "mts" | "cts" | "tsx" => (IconName::FileCode, Some(TYPESCRIPT)),
        "go" | "c" | "h" | "cs" | "dart" | "lua" | "zig" | "nim" | "css" => (IconName::FileCode, Some(BLUE)),
        "cpp" | "cc" | "hpp" | "kt" | "kts" | "php" | "swift" => (IconName::FileCode, Some(PURPLE)),
        "java" | "rb" | "scala" => (IconName::FileCode, Some(RED)),
        "html" | "htm" | "xml" | "svelte" => (IconName::FileCode, Some(ORANGE)),
        "vue" => (IconName::FileCode, Some(GREEN)),
        "scss" | "sass" | "less" => (IconName::FileCode, Some(PINK)),
        "sql" | "prisma" => (IconName::Database, Some(PINK)),
        "db" | "sqlite" | "sqlite3" | "mdb" | "accdb" => (IconName::Database, Some(GREY)),
        // Terminal.
        "ps1" | "psm1" | "psd1" => (IconName::FileTerminal, Some(POWERSHELL)),
        "sh" | "bash" | "zsh" | "fish" | "bat" | "cmd" => (IconName::FileTerminal, Some(GREEN)),
        // Datos y configuración.
        "json" | "jsonl" | "jsonc" => (IconName::FileBraces, Some(YELLOW)),
        // Configuración y binarios (ejecutables, bibliotecas).
        "toml" | "ini" | "cfg" | "conf" | "editorconfig" | "exe" | "msi" | "dll" | "so" | "dylib" | "wasm" => {
            (IconName::FileCog, Some(GREY))
        }
        "yaml" | "yml" => (IconName::FileCog, Some(PURPLE)),
        "lock" => (IconName::FileLock, Some(GREY)),
        "env" => (IconName::FileKey, Some(YELLOW)),
        "pem" | "key" | "crt" | "cer" | "pfx" => (IconName::FileKey, Some(ORANGE)),
        // Documentos.
        "md" | "mdx" | "markdown" => (IconName::FileText, Some(BLUE)),
        "txt" | "log" | "rtf" => (IconName::FileText, Some(GREY)),
        "pdf" => (IconName::FileText, Some(RED)),
        "doc" | "docx" | "odt" => (IconName::FileText, Some(WORD)),
        "xls" | "xlsx" | "xlsm" | "ods" | "csv" | "tsv" => (IconName::FileSpreadsheet, Some(EXCEL)),
        "ppt" | "pptx" | "odp" => (IconName::Presentation, Some(POWERPOINT)),
        // Medios.
        "png" | "jpg" | "jpeg" | "gif" | "webp" | "svg" | "bmp" | "ico" | "avif" | "tif" | "tiff" => {
            (IconName::FileImage, Some(PURPLE))
        }
        "mp3" | "wav" | "flac" | "ogg" | "m4a" => (IconName::FileMusic, Some(PINK)),
        "mp4" | "mkv" | "mov" | "avi" | "webm" => (IconName::FileVideoCamera, Some(PINK)),
        "ttf" | "otf" | "woff" | "woff2" => (IconName::FileType, Some(RED)),
        // Paquetes.
        "zip" | "tar" | "gz" | "tgz" | "7z" | "rar" | "xz" | "zst" | "bz2" => (IconName::FileArchive, Some(ORANGE)),
        _ => return None,
    };
    Some(style)
}

/// El color para el tema: en uno claro, oscurecido (de a 10 %) hasta leerse sobre el fondo claro
/// más oscuro de los temas (contraste ≥ 3:1).
pub fn for_theme(rgb: u32, light: bool) -> u32 {
    use kuntur_term::palette::Rgb8;
    if !light {
        return rgb;
    }
    let bg = Rgb8::hex(0xf3_f6_fa);
    let mut c = Rgb8::hex(rgb);
    for _ in 0..20 {
        if c.contrast(bg) >= 3.0 {
            break;
        }
        let dim = |v: u8| u8::try_from(u16::from(v) * 9 / 10).unwrap_or(v);
        c = Rgb8 {
            r: dim(c.r),
            g: dim(c.g),
            b: dim(c.b),
        };
    }
    (u32::from(c.r) << 16) | (u32::from(c.g) << 8) | u32::from(c.b)
}

#[cfg(test)]
mod tests {
    use super::*;
    use kuntur_term::palette::Rgb8;

    fn style(name: &str) -> (IconName, Option<u32>) {
        let s = file_style(name, Entry::File);
        (s.icon, s.color)
    }

    #[test]
    fn por_extension() {
        assert_eq!(style("main.py"), (IconName::FileCode, Some(PYTHON)));
        assert_eq!(style("Reporte.XLSX"), (IconName::FileSpreadsheet, Some(EXCEL)));
        assert_eq!(style("informe.docx"), (IconName::FileText, Some(WORD)));
        assert_eq!(style("app.min.js"), (IconName::FileCode, Some(YELLOW)));
        assert_eq!(style("lib.rs"), (IconName::FileCode, Some(RUST)));
        assert_eq!(style("notas.md"), (IconName::FileText, Some(BLUE)));
        assert_eq!(style("datos.json"), (IconName::FileBraces, Some(YELLOW)));
        assert_eq!(style("smoke.ps1"), (IconName::FileTerminal, Some(POWERSHELL)));
        assert_eq!(style("manual.pdf"), (IconName::FileText, Some(RED)));
        assert_eq!(style("logo.png"), (IconName::FileImage, Some(PURPLE)));
        assert_eq!(style("sin-extension"), (IconName::File, None));
        assert_eq!(style("raro.qqq"), (IconName::File, None));
    }

    #[test]
    fn por_nombre() {
        assert_eq!(style("Cargo.toml"), (IconName::Package, Some(RUST)));
        assert_eq!(style("package.json"), (IconName::Package, Some(GREEN)));
        assert_eq!(style(".gitignore"), (IconName::GitBranch, Some(GIT)));
        assert_eq!(style("Dockerfile"), (IconName::Container, Some(DOCKER)));
        assert_eq!(style("LICENSE-MIT"), (IconName::Scale, Some(YELLOW)));
        assert_eq!(style("README.es.md"), (IconName::BookOpen, Some(BLUE)));
        assert_eq!(style(".env.local"), (IconName::FileKey, Some(YELLOW)));
    }

    #[test]
    fn carpetas() {
        let dir = |n: &str, open: bool| {
            let s = file_style(n, if open { Entry::OpenDir } else { Entry::Dir });
            (s.icon, s.color)
        };
        assert_eq!(dir("proyecto", false), (IconName::Folder, None));
        assert_eq!(dir("proyecto", true), (IconName::FolderOpen, None));
        assert_eq!(dir(".git", false), (IconName::FolderGit2, Some(GIT)));
        assert_eq!(dir(".github", false), (IconName::FolderGit, Some(GREY)));
        assert_eq!(dir("src", true), (IconName::FolderCode, Some(BLUE)));
        assert_eq!(dir("scripts", false), (IconName::FolderCog, Some(GREEN)));
        assert_eq!(dir("tests", false), (IconName::FolderCheck, Some(GREEN)));
        assert_eq!(dir("target", false), (IconName::FolderOutput, Some(GREY)));
    }

    /// Cada ícono que puede salir tiene su SVG en los recursos de la app (si no, se ve en blanco):
    /// un nombre de ejemplo por cada rama de `file_style`.
    #[test]
    fn todos_los_iconos_estan_en_los_recursos() {
        use gpui_kit::AssetSource as _;
        let files = [
            "a.rs",
            "a.py",
            "a.js",
            "a.ts",
            "a.go",
            "a.cpp",
            "a.java",
            "a.lua",
            "a.html",
            "a.vue",
            "a.css",
            "a.scss",
            "a.sql",
            "a.db",
            "a.ps1",
            "a.sh",
            "a.json",
            "a.toml",
            "a.yml",
            "a.lock",
            "a.env",
            "a.pem",
            "a.md",
            "a.txt",
            "a.pdf",
            "a.docx",
            "a.xlsx",
            "a.pptx",
            "a.png",
            "a.mp3",
            "a.mp4",
            "a.ttf",
            "a.zip",
            "a.exe",
            "a.qqq",
            "Cargo.toml",
            "package.json",
            "pyproject.toml",
            ".gitignore",
            "Dockerfile",
            "Makefile",
            "LICENSE",
            "README.md",
            "CHANGELOG.md",
            ".env.local",
        ];
        let dirs = [
            "x", ".git", ".github", "src", "scripts", "tests", "docs", "target", "assets", ".vscode",
        ];
        let icons = files.iter().map(|n| file_style(n, Entry::File).icon).chain(
            dirs.iter()
                .flat_map(|n| [file_style(n, Entry::Dir).icon, file_style(n, Entry::OpenDir).icon]),
        );
        for icon in icons {
            let path = icon.path();
            let loaded = crate::KunturAssets.load(&path).ok().flatten();
            assert!(loaded.is_some(), "falta {icon:?} ({path}) en ExtraIcons de main.rs");
        }
    }

    /// Cada color se lee (≥ 3:1) sobre el panel de los tres temas.
    #[test]
    fn contraste_en_los_tres_temas() {
        let oscuros = [Rgb8::hex(0x0f_15_22), Rgb8::hex(0x08_14_44)];
        let claros = [Rgb8::hex(0xff_ff_ff), Rgb8::hex(0xf3_f6_fa)];
        for color in PALETTE {
            for bg in oscuros {
                let c = Rgb8::hex(for_theme(color, false));
                assert!(c.contrast(bg) >= 3.0, "{color:06x} sobre oscuro: {:.2}", c.contrast(bg));
            }
            for bg in claros {
                let c = Rgb8::hex(for_theme(color, true));
                assert!(c.contrast(bg) >= 3.0, "{color:06x} sobre claro: {:.2}", c.contrast(bg));
            }
        }
    }
}

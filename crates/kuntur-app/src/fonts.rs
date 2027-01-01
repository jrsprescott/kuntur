//! Fuentes incluidas con Kuntur (ajustes v0.2.5).
//!
//! Antes, si la fuente del tema no estaba instalada (Windows Server, Windows 10 sin Windows
//! Terminal), la terminal caía en una fuente proporcional (Segoe UI) y las letras quedaban
//! separadas en la cuadrícula. Ahora Kuntur trae sus propias fuentes, como `WezTerm`, Ghostty, Zed
//! o Warp: el MSI las copia a `Program Files\Kuntur\fonts\<Familia>\` y Kuntur las carga **solo
//! para sí mismo** (sin registrarlas en Windows) la primera vez que hacen falta. Así se ven igual en
//! cualquier equipo, aunque no haya permisos ni fuentes de desarrollador instaladas.
//!
//! - Solo se carga la familia elegida (no las 8): menos memoria.
//! - Si la familia ya está instalada en el sistema, se usa la del sistema y no se carga nada.
//! - Opcional (Configuración → "Instalar en Windows"): copia las que falten a las fuentes del
//!   usuario actual (`%LOCALAPPDATA%\Microsoft\Windows\Fonts`), sin tocar las del equipo ni
//!   reemplazar ninguna que ya exista.
//!
//! Las fuentes de Apple (SF Mono, Menlo, Monaco) no se pueden redistribuir por su licencia; Hack
//! (derivada de la misma base que Menlo) y Geist Mono son sus equivalentes libres.

use std::borrow::Cow;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use gpui_kit::{App, SharedString};

/// Para qué sirve una familia.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// Ancho fijo: terminal, código y rutas.
    Mono,
    /// Interfaz: menús, paneles y pestañas.
    Ui,
}

/// Una familia incluida: su nombre (el que ve DirectWrite), su carpeta dentro de `fonts\` y sus
/// archivos (las variantes que usa Kuntur).
#[derive(Debug, PartialEq, Eq)]
pub struct Family {
    pub name: &'static str,
    pub dir: &'static str,
    pub kind: Kind,
    pub files: &'static [&'static str],
}

/// Las fuentes que trae Kuntur (todas OFL 1.1, salvo Hack: MIT + Bitstream Vera). En orden de
/// recomendación: la primera es la de respaldo.
pub const BUNDLED: &[Family] = &[
    // Por defecto en WezTerm y Ghostty; letras altas y bien diferenciadas (0/O, 1/l/I).
    Family {
        name: "JetBrains Mono",
        dir: "JetBrainsMono",
        kind: Kind::Mono,
        files: &[
            "JetBrainsMono-Regular.ttf",
            "JetBrainsMono-Bold.ttf",
            "JetBrainsMono-Italic.ttf",
            "JetBrainsMono-BoldItalic.ttf",
        ],
    },
    // La de Windows Terminal (sin ligaduras); muy buena cobertura de símbolos y recuadros.
    Family {
        name: "Cascadia Mono",
        dir: "CascadiaMono",
        kind: Kind::Mono,
        files: &[
            "CascadiaMono-Regular.ttf",
            "CascadiaMono-Bold.ttf",
            "CascadiaMono-Italic.ttf",
            "CascadiaMono-BoldItalic.ttf",
        ],
    },
    // Con ligaduras (=> != ->); sin cursiva.
    Family {
        name: "Fira Code",
        dir: "FiraCode",
        kind: Kind::Mono,
        files: &["FiraCode-Regular.ttf", "FiraCode-Bold.ttf"],
    },
    // La de Warp; misma base que Menlo (macOS).
    Family {
        name: "Hack",
        dir: "Hack",
        kind: Kind::Mono,
        files: &[
            "Hack-Regular.ttf",
            "Hack-Bold.ttf",
            "Hack-Italic.ttf",
            "Hack-BoldItalic.ttf",
        ],
    },
    // Base de Lilex (Zed); la del tema claro.
    Family {
        name: "IBM Plex Mono",
        dir: "IBMPlexMono",
        kind: Kind::Mono,
        files: &[
            "IBMPlexMono-Regular.ttf",
            "IBMPlexMono-Bold.ttf",
            "IBMPlexMono-Italic.ttf",
            "IBMPlexMono-BoldItalic.ttf",
        ],
    },
    // De Vercel; estilo parecido a SF Mono.
    Family {
        name: "Geist Mono",
        dir: "GeistMono",
        kind: Kind::Mono,
        files: &[
            "GeistMono-Regular.ttf",
            "GeistMono-Bold.ttf",
            "GeistMono-Italic.ttf",
            "GeistMono-BoldItalic.ttf",
        ],
    },
    Family {
        name: "Inter",
        dir: "Inter",
        kind: Kind::Ui,
        files: &[
            "Inter-Regular.ttf",
            "Inter-Medium.ttf",
            "Inter-SemiBold.ttf",
            "Inter-Bold.ttf",
        ],
    },
    // De Vercel, pareja de Geist Mono (0.9.0).
    Family {
        name: "Geist",
        dir: "Geist",
        kind: Kind::Ui,
        files: &[
            "Geist-Regular.ttf",
            "Geist-Medium.ttf",
            "Geist-SemiBold.ttf",
            "Geist-Bold.ttf",
        ],
    },
    Family {
        name: "IBM Plex Sans",
        dir: "IBMPlexSans",
        kind: Kind::Ui,
        files: &[
            "IBMPlexSans-Regular.ttf",
            "IBMPlexSans-Medium.ttf",
            "IBMPlexSans-SemiBold.ttf",
            "IBMPlexSans-Bold.ttf",
        ],
    },
];

/// De ancho fijo que se ofrecen también si el sistema ya las tiene (Windows, macOS, Linux).
const SYSTEM_MONO: &[&str] = &[
    "Cascadia Code",
    "Consolas",
    "SF Mono",
    "Menlo",
    "Monaco",
    "DejaVu Sans Mono",
    "Ubuntu Mono",
    "Liberation Mono",
    "Courier New",
];
/// De interfaz que se ofrecen si el sistema las tiene.
const SYSTEM_UI: &[&str] = &[
    "Segoe UI",
    "Segoe UI Variable Text",
    "SF Pro Text",
    "Ubuntu",
    "Noto Sans",
    "Arial",
];

/// Si la fuente pedida (la del usuario o la del tema) no está: primero las incluidas y después
/// las que trae cada sistema. Nunca termina en una proporcional.
const MONO_FALLBACKS: &[&str] = &[
    "JetBrains Mono",
    "Cascadia Mono",
    "Consolas",
    "Menlo",
    "DejaVu Sans Mono",
    "Courier New",
];
const UI_FALLBACKS: &[&str] = &["Segoe UI", "Inter", "SF Pro Text", "Ubuntu", "Noto Sans", "Arial"];

/// Familias incluidas ya cargadas en el sistema de texto de GPUI (no se cargan dos veces).
static LOADED: Mutex<Vec<&'static str>> = Mutex::new(Vec::new());

/// Parejas de letra que ofrece Configuración (0.9.0): interfaz y terminal.
pub const PAIRS: [(&str, &str); 4] = [
    ("Inter", "JetBrains Mono"),
    ("Geist", "Geist Mono"),
    ("IBM Plex Sans", "IBM Plex Mono"),
    ("Segoe UI", "Cascadia Mono"),
];

pub fn bundled(name: &str) -> Option<&'static Family> {
    BUNDLED.iter().find(|f| f.name.eq_ignore_ascii_case(name))
}

/// Carpetas donde buscar `fonts\`: junto a kuntur.exe (instalado con el MSI) y, al ejecutar desde
/// `target\debug` o `target\release`, la del repositorio (`assets\fonts`). Rutas relativas al
/// ejecutable: no se guarda ninguna ruta de esta PC dentro del .exe.
fn font_dirs() -> Vec<PathBuf> {
    let Some(exe_dir) = std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(Path::to_path_buf))
    else {
        return Vec::new();
    };
    let mut dirs = vec![exe_dir.join("fonts")];
    if let Some(repo) = repo_root(&exe_dir) {
        dirs.push(repo.join("assets").join("fonts"));
    }
    dirs
}

/// La raíz del repositorio, solo si el ejecutable está en `<repo>\target\<perfil>\`. Instalado
/// (`Program Files\Kuntur\`) no hay: así nunca se cargan fuentes de una carpeta que cualquier
/// usuario podría crear (como `C:\assets\fonts`).
fn repo_root(exe_dir: &Path) -> Option<&Path> {
    let target = exe_dir.parent()?;
    let is_target = target.file_name().is_some_and(|n| n.eq_ignore_ascii_case("target"));
    let repo = target.parent()?;
    (is_target && repo.join("Cargo.toml").is_file()).then_some(repo)
}

/// Carpeta de una familia incluida, si sus archivos están en el disco.
pub fn family_dir(family: &Family) -> Option<PathBuf> {
    font_dirs()
        .into_iter()
        .map(|d| d.join(family.dir))
        .find(|d| d.join(family.files[0]).is_file())
}

/// ¿Está la familia incluida en el disco (y por lo tanto se puede cargar)?
pub fn available(family: &Family) -> bool {
    family_dir(family).is_some()
}

/// Carga una familia incluida en el sistema de texto (solo para Kuntur). `Ok(false)` si sus
/// archivos no están en el disco.
fn load(family: &'static Family, cx: &App) -> Result<bool, String> {
    let mut loaded = LOADED.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    if loaded.contains(&family.name) {
        return Ok(true);
    }
    let Some(dir) = family_dir(family) else {
        return Ok(false);
    };
    let mut data = Vec::with_capacity(family.files.len());
    for file in family.files {
        data.push(Cow::Owned(std::fs::read(dir.join(file)).map_err(|e| e.to_string())?));
    }
    cx.text_system().add_fonts(data).map_err(|e| e.to_string())?;
    loaded.push(family.name);
    Ok(true)
}

/// Qué hacer con la lista de candidatas, en orden.
#[derive(Debug, PartialEq, Eq)]
enum Choice {
    /// Ya está (en el sistema o cargada antes): su nombre como lo informa el sistema.
    Installed(String),
    /// Hay que cargar esta incluida.
    Bundled(&'static Family),
}

fn choose(installed: &[String], candidates: &[&str], can_load: impl Fn(&Family) -> bool) -> Option<Choice> {
    candidates.iter().find_map(|wanted| {
        if let Some(name) = installed.iter().find(|f| f.eq_ignore_ascii_case(wanted)) {
            return Some(Choice::Installed(name.clone()));
        }
        bundled(wanted).filter(|f| can_load(f)).map(Choice::Bundled)
    })
}

/// La primera candidata que se pueda usar; si es una incluida, la carga. Sin ninguna, la última
/// candidata (GPUI elegirá su respaldo).
fn resolve(candidates: &[&str], cx: &App) -> SharedString {
    let installed = cx.text_system().all_font_names();
    let mut rest = candidates;
    while let Some(choice) = choose(&installed, rest, available) {
        match choice {
            Choice::Installed(name) => return name.into(),
            Choice::Bundled(family) => {
                if let Ok(true) = load(family, cx) {
                    return family.name.into();
                }
                let pos = rest
                    .iter()
                    .position(|c| c.eq_ignore_ascii_case(family.name))
                    .unwrap_or(0);
                rest = &rest[pos + 1..];
            }
        }
    }
    SharedString::from(candidates.last().copied().unwrap_or("").to_string())
}

fn with_fallbacks<'a>(user: Option<&'a str>, theme: &'a str, fallbacks: &[&'a str]) -> Vec<&'a str> {
    user.into_iter()
        .chain([theme])
        .chain(fallbacks.iter().copied())
        .collect()
}

/// Fuente de la terminal: la elegida por el usuario, la del tema o una de ancho fijo de respaldo.
pub fn resolve_mono(user: Option<&str>, theme: &str, cx: &App) -> SharedString {
    resolve(&with_fallbacks(user, theme, MONO_FALLBACKS), cx)
}

/// Fuente de la interfaz: la elegida por el usuario, la del tema o una de respaldo.
pub fn resolve_ui(user: Option<&str>, theme: &str, cx: &App) -> SharedString {
    resolve(&with_fallbacks(user, theme, UI_FALLBACKS), cx)
}

/// Opciones del panel Configuración para un tipo: las incluidas (si están en el disco o en el
/// sistema) y después las del sistema que estén instaladas, sin repetir.
pub fn options(kind: Kind, cx: &App) -> Vec<SharedString> {
    let installed = cx.text_system().all_font_names();
    let has = |name: &str| installed.iter().any(|f| f.eq_ignore_ascii_case(name));
    let system = if kind == Kind::Mono { SYSTEM_MONO } else { SYSTEM_UI };
    let mut out: Vec<SharedString> = BUNDLED
        .iter()
        .filter(|f| f.kind == kind && (has(f.name) || available(f)))
        .map(|f| f.name.into())
        .collect();
    for name in system {
        if has(name) && !out.iter().any(|o| o.eq_ignore_ascii_case(name)) {
            out.push((*name).into());
        }
    }
    out
}

// ── Instalar en Windows (solo para el usuario actual) ──────────────────────────────────────────

/// Resultado de "Instalar en Windows".
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct InstallReport {
    /// Archivos copiados y registrados.
    pub installed: usize,
    /// Familias que ya estaban en el equipo (no se tocaron).
    pub skipped: usize,
}

/// Nombre que Windows muestra en el registro: "`JetBrains` Mono Bold Italic (TrueType)".
pub fn registry_name(family: &Family, file: &str) -> String {
    let stem = file.trim_end_matches(".ttf");
    let style = stem.rsplit('-').next().unwrap_or("Regular");
    let style = match style {
        "BoldItalic" => "Bold Italic",
        "SemiBold" => "SemiBold",
        other => other,
    };
    format!("{} {style} (TrueType)", family.name)
}

/// ¿Alguno de estos nombres del registro de fuentes es de la familia? ("Inter Bold (TrueType)" sí;
/// "Interstate (TrueType)" no).
pub fn family_registered(family: &Family, names: &[String]) -> bool {
    names.iter().any(|n| {
        n.len() > family.name.len()
            && n[..family.name.len()].eq_ignore_ascii_case(family.name)
            && matches!(n.as_bytes()[family.name.len()], b' ' | b'(')
    })
}

#[cfg(windows)]
mod windows_install {
    use super::*;
    use windows_sys::Win32::Foundation::{ERROR_SUCCESS, LPARAM, WPARAM};
    use windows_sys::Win32::Graphics::Gdi::AddFontResourceW;
    use windows_sys::Win32::System::Registry::{
        HKEY, HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, KEY_READ, KEY_SET_VALUE, REG_SZ, RegCloseKey, RegCreateKeyExW,
        RegEnumValueW, RegOpenKeyExW, RegSetValueExW,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        HWND_BROADCAST, SMTO_ABORTIFHUNG, SendMessageTimeoutW, WM_FONTCHANGE,
    };

    const FONTS_KEY: &str = r"SOFTWARE\Microsoft\Windows NT\CurrentVersion\Fonts";

    fn wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain([0]).collect()
    }

    /// Nombres de los valores de la clave de fuentes (de la máquina o del usuario).
    fn registered(root: HKEY) -> Vec<String> {
        let mut out = Vec::new();
        let mut key: HKEY = std::ptr::null_mut();
        let path = wide(FONTS_KEY);
        // SAFETY: `path` es UTF-16 terminado en 0 y vive durante la llamada; `key` es un HKEY válido
        // para la salida; `root` es una de las raíces predefinidas.
        if unsafe { RegOpenKeyExW(root, path.as_ptr(), 0, KEY_READ, &raw mut key) } != ERROR_SUCCESS {
            return out;
        }
        let mut name = vec![0u16; 1024];
        for index in 0.. {
            let mut len = u32::try_from(name.len()).expect("1024 caracteres caben en u32");
            // SAFETY: `key` quedó abierta arriba; `name` tiene `len` caracteres escribibles y `len`
            // vuelve con los escritos (sin el 0 final, así que el slice de abajo está en rango); los
            // demás punteros nulos son opcionales según la API.
            let r = unsafe {
                RegEnumValueW(
                    key,
                    index,
                    name.as_mut_ptr(),
                    &raw mut len,
                    std::ptr::null(),
                    std::ptr::null_mut(),
                    std::ptr::null_mut(),
                    std::ptr::null_mut(),
                )
            };
            if r != ERROR_SUCCESS {
                break;
            }
            out.push(String::from_utf16_lossy(&name[..len as usize]));
        }
        // SAFETY: `key` se abrió con éxito arriba y se cierra una sola vez.
        unsafe { RegCloseKey(key) };
        out
    }

    pub fn install_for_user() -> Result<InstallReport, String> {
        let local = std::env::var_os("LOCALAPPDATA").ok_or("LOCALAPPDATA no está definida")?;
        let dest_dir = PathBuf::from(local).join(r"Microsoft\Windows\Fonts");
        std::fs::create_dir_all(&dest_dir).map_err(|e| e.to_string())?;
        let mut names = registered(HKEY_LOCAL_MACHINE);
        names.extend(registered(HKEY_CURRENT_USER));

        let mut key: HKEY = std::ptr::null_mut();
        let path = wide(FONTS_KEY);
        // SAFETY: `path` es UTF-16 terminado en 0 y vive durante la llamada; `key` es un HKEY válido
        // para la salida; clase, seguridad y disposición nulas son opcionales según la API.
        let r = unsafe {
            RegCreateKeyExW(
                HKEY_CURRENT_USER,
                path.as_ptr(),
                0,
                std::ptr::null(),
                0,
                KEY_SET_VALUE,
                std::ptr::null(),
                &raw mut key,
                std::ptr::null_mut(),
            )
        };
        if r != ERROR_SUCCESS {
            return Err(format!("no se pudo abrir el registro de fuentes del usuario ({r})"));
        }
        let mut report = InstallReport::default();
        let result = (|| -> Result<(), String> {
            for family in BUNDLED {
                let Some(src_dir) = family_dir(family) else { continue };
                if family_registered(family, &names) {
                    report.skipped += 1;
                    continue;
                }
                for file in family.files {
                    let dest = dest_dir.join(file);
                    // Nunca se reemplaza un archivo que ya está.
                    if !dest.exists() {
                        std::fs::copy(src_dir.join(file), &dest).map_err(|e| format!("{file}: {e}"))?;
                    }
                    let value = wide(&registry_name(family, file));
                    let data = wide(&dest.to_string_lossy());
                    let bytes = u32::try_from(data.len() * 2).map_err(|_| format!("{file}: ruta demasiado larga"))?;
                    // SAFETY: `key` está abierta con KEY_SET_VALUE; `value` y `data` son UTF-16
                    // terminados en 0 y viven durante la llamada; el tamaño en bytes incluye el 0
                    // final, como pide REG_SZ.
                    let r = unsafe { RegSetValueExW(key, value.as_ptr(), 0, REG_SZ, data.as_ptr().cast(), bytes) };
                    if r != ERROR_SUCCESS {
                        return Err(format!("no se pudo registrar {file} ({r})"));
                    }
                    // Disponible ya en esta sesión, sin cerrar sesión.
                    // SAFETY: `data` es la ruta en UTF-16 terminada en 0 y vive durante la llamada.
                    unsafe { AddFontResourceW(data.as_ptr()) };
                    report.installed += 1;
                }
            }
            Ok(())
        })();
        // SAFETY: `key` se creó con éxito arriba y se cierra una sola vez, después de usarla.
        unsafe { RegCloseKey(key) };
        result?;
        if report.installed > 0 {
            // Avisa a los demás programas abiertos (sin esperar a los que no responden).
            // SAFETY: difusión estándar de WM_FONTCHANGE sin parámetros; el resultado es opcional
            // (puntero nulo) y SMTO_ABORTIFHUNG evita quedar esperando.
            unsafe {
                SendMessageTimeoutW(
                    HWND_BROADCAST,
                    WM_FONTCHANGE,
                    0 as WPARAM,
                    0 as LPARAM,
                    SMTO_ABORTIFHUNG,
                    1000,
                    std::ptr::null_mut(),
                )
            };
        }
        Ok(report)
    }
}

/// Copia las fuentes incluidas que falten a las fuentes del usuario actual de Windows y las
/// registra (sin permisos de administrador). No reemplaza ni quita ninguna que ya exista. Bloquea:
/// llamarla en segundo plano.
pub fn install_for_user() -> Result<InstallReport, String> {
    #[cfg(windows)]
    {
        windows_install::install_for_user()
    }
    #[cfg(not(windows))]
    {
        Err("solo en Windows".into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names(v: &[&str]) -> Vec<String> {
        v.iter().map(std::string::ToString::to_string).collect()
    }

    #[test]
    fn prefiere_la_instalada_y_si_no_la_incluida() {
        let installed = names(&["Consolas", "Fira Code"]);
        assert_eq!(
            choose(&installed, &["fira code", "Consolas"], |_| true),
            Some(Choice::Installed("Fira Code".into()))
        );
        assert_eq!(
            choose(&installed, &["JetBrains Mono", "Consolas"], |_| true),
            Some(Choice::Bundled(bundled("JetBrains Mono").unwrap()))
        );
        // Sin los archivos de la incluida, sigue con la siguiente candidata.
        assert_eq!(
            choose(&installed, &["JetBrains Mono", "Consolas"], |_| false),
            Some(Choice::Installed("Consolas".into()))
        );
        assert_eq!(choose(&installed, &["Nada"], |_| false), None);
    }

    #[test]
    fn el_usuario_va_antes_que_el_tema_y_los_respaldos() {
        assert_eq!(
            with_fallbacks(Some("Hack"), "Fira Code", MONO_FALLBACKS)[..3],
            ["Hack", "Fira Code", "JetBrains Mono"]
        );
        assert_eq!(with_fallbacks(None, "Inter", UI_FALLBACKS)[0], "Inter");
    }

    #[test]
    fn los_respaldos_de_la_terminal_son_de_ancho_fijo() {
        for name in MONO_FALLBACKS {
            assert!(
                bundled(name).is_some_and(|f| f.kind == Kind::Mono) || SYSTEM_MONO.contains(name),
                "{name}"
            );
        }
    }

    #[test]
    fn la_carpeta_del_repo_solo_desde_target() {
        let repo = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let repo = repo.canonicalize().unwrap();
        assert_eq!(repo_root(&repo.join("target").join("release")), Some(repo.as_path()));
        // Instalado: Program Files\Kuntur no está dentro de un target\ de un repositorio.
        assert_eq!(repo_root(Path::new(r"C:\Program Files\Kuntur")), None);
        assert_eq!(repo_root(&repo.join("otra").join("release")), None);
    }

    #[test]
    fn nombres_del_registro_de_windows() {
        let jb = bundled("JetBrains Mono").unwrap();
        assert_eq!(
            registry_name(jb, "JetBrainsMono-BoldItalic.ttf"),
            "JetBrains Mono Bold Italic (TrueType)"
        );
        assert_eq!(
            registry_name(jb, "JetBrainsMono-Regular.ttf"),
            "JetBrains Mono Regular (TrueType)"
        );
        let inter = bundled("Inter").unwrap();
        assert!(family_registered(inter, &names(&["Inter Bold (TrueType)"])));
        assert!(family_registered(inter, &names(&["Inter (TrueType)"])));
        assert!(!family_registered(inter, &names(&["Interstate Regular (TrueType)"])));
        assert!(!family_registered(inter, &names(&["Inter"])));
    }

    /// Las parejas son de fuentes incluidas (Segoe UI viene con Windows).
    #[test]
    fn las_parejas_se_pueden_cargar() {
        for (ui, mono) in PAIRS {
            assert!(ui == "Segoe UI" || bundled(ui).is_some(), "{ui}");
            assert!(bundled(mono).is_some(), "{mono}");
        }
    }

    /// Los archivos de cada familia están en `assets/fonts` y el MSI los instala todos (con sus
    /// licencias).
    #[test]
    fn las_fuentes_estan_en_el_repo_y_en_el_msi() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/fonts");
        let wxs = std::fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("wix/main.wxs")).unwrap();
        for family in BUNDLED {
            let dir = root.join(family.dir);
            for file in family.files {
                assert!(dir.join(file).is_file(), "falta {}/{file}", family.dir);
                assert!(
                    wxs.contains(&format!(r"fonts\{}\{file}", family.dir)),
                    "el MSI no instala {file}"
                );
            }
            let license = ["OFL.txt", "LICENSE.txt"].into_iter().find(|l| dir.join(l).is_file());
            let license = license.unwrap_or_else(|| panic!("falta la licencia de {}", family.name));
            assert!(
                wxs.contains(&format!(r"fonts\{}\{license}", family.dir)),
                "el MSI no instala la licencia de {}",
                family.name
            );
        }
    }
}

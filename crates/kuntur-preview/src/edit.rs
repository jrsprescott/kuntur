//! Edición de archivos de texto desde la vista previa: leer recordando el formato del archivo
//! (codificación, BOM y fin de línea) y guardarlo respetándolo, para que editar una línea no
//! convierta todo el archivo a otra codificación ni cambie sus `\r\n`.
//!
//! A diferencia de [`crate::load`] (que muestra lo que puede, con reemplazo), aquí la lectura es
//! estricta: un archivo con BOM que no es UTF-8/UTF-16 válido, o con bytes NUL sin BOM (binario),
//! no se edita, porque guardarlo lo dañaría. Sin BOM y sin ser UTF-8 válido se lee como
//! Windows-1252 (Latin-1 de Windows), lo habitual en archivos viejos en español.
//!
//! **Conflictos al guardar**: se recuerda la fecha y el tamaño del archivo al leerlo
//! ([`FileStamp`]); si al guardar ya no coinciden (un agente lo cambió en ese instante, antes del
//! aviso del vigilante), no se escribe y se avisa ([`SaveError::ChangedOnDisk`]).

use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use crate::load::MAX_TEXT_BYTES;

/// Codificación del archivo en disco.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Encoding {
    Utf8,
    /// UTF-8 con BOM (`EF BB BF`), como lo guarda el Bloc de notas antiguo o PowerShell 5.
    Utf8Bom,
    /// UTF-16 little endian con BOM (`Out-File` de Windows PowerShell 5).
    Utf16Le,
    /// UTF-16 big endian con BOM.
    Utf16Be,
    /// Windows-1252 (Latin-1 de Windows): `á` es un solo byte `E1`.
    Windows1252,
}

impl Encoding {
    /// Nombre corto para la barra del editor.
    pub fn label(self) -> &'static str {
        match self {
            Encoding::Utf8 => "UTF-8",
            Encoding::Utf8Bom => "UTF-8 BOM",
            Encoding::Utf16Le => "UTF-16 LE",
            Encoding::Utf16Be => "UTF-16 BE",
            Encoding::Windows1252 => "Windows-1252",
        }
    }
}

/// Fin de línea del archivo.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LineEnding {
    Lf,
    Crlf,
}

impl LineEnding {
    pub fn label(self) -> &'static str {
        match self {
            LineEnding::Lf => "LF",
            LineEnding::Crlf => "CRLF",
        }
    }
}

/// Cómo estaba escrito el archivo (para guardarlo igual).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TextFormat {
    pub encoding: Encoding,
    pub line_ending: LineEnding,
}

/// Fecha de modificación y tamaño del archivo (como el `etag` de VS Code): si cambian, alguien
/// más lo escribió.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FileStamp {
    pub modified: Option<SystemTime>,
    pub len: u64,
}

impl FileStamp {
    pub fn of(meta: &std::fs::Metadata) -> Self {
        Self {
            modified: meta.modified().ok(),
            len: meta.len(),
        }
    }

    /// La del archivo ahora.
    pub fn read(path: &Path) -> std::io::Result<Self> {
        std::fs::metadata(path).map(|m| Self::of(&m))
    }
}

/// Texto listo para el editor: siempre con `\n`, sin BOM.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EditDoc {
    pub text: String,
    pub format: TextFormat,
    /// Fecha y tamaño del archivo al leerlo (`None` si se armó desde bytes).
    pub stamp: Option<FileStamp>,
}

#[derive(Debug, thiserror::Error)]
pub enum EditError {
    #[error("{0}")]
    Io(#[from] std::io::Error),
    #[error("el archivo es demasiado grande para editarlo aquí ({mb} MB; el límite es 2 MB)")]
    TooLarge { mb: u64 },
    #[error("el archivo parece binario: editarlo aquí podría dañarlo")]
    NotText,
}

#[derive(Debug, thiserror::Error)]
pub enum SaveError {
    #[error("{0}")]
    Io(#[from] std::io::Error),
    #[error("el archivo cambió en el disco desde que se abrió (¿un agente?); no se sobrescribió")]
    ChangedOnDisk,
    #[error("el texto tiene caracteres que no existen en {encoding} (p. ej. emojis): quítalos para guardar")]
    Unmappable { encoding: &'static str },
}

/// Fin de línea que domina en el texto (empate o sin saltos → LF).
fn detect_line_ending(text: &str) -> LineEnding {
    let crlf = text.matches("\r\n").count();
    let lf = text.matches('\n').count() - crlf;
    if crlf > lf { LineEnding::Crlf } else { LineEnding::Lf }
}

/// Decodifica sin reemplazos: `None` si algún byte no es válido en la codificación detectada.
fn decode_strict(bytes: &[u8]) -> Option<(String, Encoding)> {
    let utf16 = |rest: &[u8], le: bool| -> Option<String> {
        let (chunks, tail) = rest.as_chunks::<2>();
        if !tail.is_empty() {
            return None;
        }
        let units: Vec<u16> = chunks
            .iter()
            .map(|&c| {
                if le {
                    u16::from_le_bytes(c)
                } else {
                    u16::from_be_bytes(c)
                }
            })
            .collect();
        String::from_utf16(&units).ok()
    };
    if let Some(rest) = bytes.strip_prefix(&[0xEF, 0xBB, 0xBF]) {
        return Some((String::from_utf8(rest.to_vec()).ok()?, Encoding::Utf8Bom));
    }
    if let Some(rest) = bytes.strip_prefix(&[0xFF, 0xFE]) {
        return Some((utf16(rest, true)?, Encoding::Utf16Le));
    }
    if let Some(rest) = bytes.strip_prefix(&[0xFE, 0xFF]) {
        return Some((utf16(rest, false)?, Encoding::Utf16Be));
    }
    // Un NUL sin BOM casi siempre es un binario (o UTF-16 sin BOM): no tocarlo.
    if bytes.contains(&0) {
        return None;
    }
    match String::from_utf8(bytes.to_vec()) {
        Ok(text) => Some((text, Encoding::Utf8)),
        // Windows-1252 asigna un carácter a cada byte, así que siempre decodifica y vuelve igual.
        Err(_) => Some((
            encoding_rs::WINDOWS_1252
                .decode_without_bom_handling(bytes)
                .0
                .into_owned(),
            Encoding::Windows1252,
        )),
    }
}

/// Interpreta los bytes de un archivo para editarlo.
pub fn parse_for_edit(bytes: &[u8]) -> Result<EditDoc, EditError> {
    let (text, encoding) = decode_strict(bytes).ok_or(EditError::NotText)?;
    let line_ending = detect_line_ending(&text);
    let text = if text.contains("\r\n") {
        text.replace("\r\n", "\n")
    } else {
        text
    };
    Ok(EditDoc {
        text,
        format: TextFormat { encoding, line_ending },
        stamp: None,
    })
}

/// Lee un archivo para editarlo (hasta 2 MB, como la vista previa).
pub fn read_for_edit(path: &Path) -> Result<EditDoc, EditError> {
    let size = std::fs::metadata(path)?.len();
    if size > MAX_TEXT_BYTES {
        return Err(EditError::TooLarge {
            mb: size.div_ceil(1024 * 1024),
        });
    }
    let stamp = FileStamp::read(path)?;
    let mut doc = parse_for_edit(&std::fs::read(path)?)?;
    doc.stamp = Some(stamp);
    Ok(doc)
}

/// Bytes a escribir: el texto del editor con el fin de línea y la codificación del archivo.
/// Los `\r\n` que trae el texto (p. ej. pegados) se normalizan primero, para no dejar `\r\r\n`.
pub fn encode(text: &str, format: TextFormat) -> Result<Vec<u8>, SaveError> {
    let normalized = if text.contains("\r\n") {
        text.replace("\r\n", "\n")
    } else {
        text.to_owned()
    };
    let text = match format.line_ending {
        LineEnding::Lf => normalized,
        LineEnding::Crlf => normalized.replace('\n', "\r\n"),
    };
    Ok(match format.encoding {
        Encoding::Utf8 => text.into_bytes(),
        Encoding::Windows1252 => {
            let (bytes, _, unmappable) = encoding_rs::WINDOWS_1252.encode(&text);
            if unmappable {
                return Err(SaveError::Unmappable {
                    encoding: Encoding::Windows1252.label(),
                });
            }
            bytes.into_owned()
        }
        Encoding::Utf8Bom => [&[0xEF, 0xBB, 0xBF][..], text.as_bytes()].concat(),
        Encoding::Utf16Le => [0xFF, 0xFE]
            .into_iter()
            .chain(text.encode_utf16().flat_map(u16::to_le_bytes))
            .collect(),
        Encoding::Utf16Be => [0xFE, 0xFF]
            .into_iter()
            .chain(text.encode_utf16().flat_map(u16::to_be_bytes))
            .collect(),
    })
}

/// Temporal junto al archivo (misma carpeta = mismo disco, así el renombrado es atómico).
fn temp_path(path: &Path) -> PathBuf {
    let name = path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    path.with_file_name(format!(".{name}.kuntur-{}.tmp", std::process::id()))
}

/// Guarda el texto con el formato original y devuelve la nueva [`FileStamp`]. Con `expected`, si
/// el archivo ya no tiene esa fecha y tamaño, no escribe ([`SaveError::ChangedOnDisk`]). Primero
/// escribe un temporal en la misma carpeta y lo renombra encima (un corte de luz no deja el archivo
/// a medias); si el renombrado no se puede (otro programa lo tiene abierto sin permitirlo), escribe
/// directo sobre el archivo.
pub fn save(path: &Path, text: &str, format: TextFormat, expected: Option<FileStamp>) -> Result<FileStamp, SaveError> {
    let bytes = encode(text, format)?;
    let meta = std::fs::metadata(path)?;
    if meta.permissions().readonly() {
        return Err(std::io::Error::new(std::io::ErrorKind::PermissionDenied, "el archivo es de solo lectura").into());
    }
    if expected.is_some_and(|e| e != FileStamp::of(&meta)) {
        return Err(SaveError::ChangedOnDisk);
    }
    write_atomic(path, &bytes)?;
    Ok(FileStamp::read(path)?)
}

/// Escribe por temporal + reemplazo (o directo, si el reemplazo no se puede). En Windows el
/// reemplazo es `ReplaceFileW`, que conserva los permisos, atributos y la fecha de creación del
/// archivo original (un `rename` dejaría los de la carpeta).
pub(crate) fn write_atomic(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    let tmp = temp_path(path);
    let atomic = (|| {
        let mut f = std::fs::File::create(&tmp)?;
        f.write_all(bytes)?;
        f.sync_all()?;
        drop(f);
        replace(&tmp, path)
    })();
    if atomic.is_ok() {
        return Ok(());
    }
    let _ = std::fs::remove_file(&tmp);
    std::fs::write(path, bytes)
}

/// Pone `tmp` en lugar de `path`.
#[cfg(windows)]
fn replace(tmp: &Path, path: &Path) -> std::io::Result<()> {
    use std::os::windows::ffi::OsStrExt as _;
    use windows_sys::Win32::Storage::FileSystem::{REPLACEFILE_IGNORE_MERGE_ERRORS, ReplaceFileW};
    if !path.exists() {
        return std::fs::rename(tmp, path);
    }
    let wide = |p: &Path| -> Vec<u16> { p.as_os_str().encode_wide().chain(Some(0)).collect() };
    let (target, source) = (wide(path), wide(tmp));
    // Un antivirus o el indexador pueden tener el archivo abierto un instante: se reintenta.
    let mut last = std::io::Error::other("ReplaceFileW");
    for attempt in 0..4 {
        // SAFETY: las dos rutas son cadenas UTF-16 terminadas en 0 que viven durante la llamada; la
        // copia de respaldo y los punteros reservados van nulos, como pide la documentación.
        let ok = unsafe {
            ReplaceFileW(
                target.as_ptr(),
                source.as_ptr(),
                std::ptr::null(),
                REPLACEFILE_IGNORE_MERGE_ERRORS,
                std::ptr::null(),
                std::ptr::null(),
            )
        };
        if ok != 0 {
            return Ok(());
        }
        last = std::io::Error::last_os_error();
        // 5 = acceso denegado, 32 = en uso por otro proceso: vale la pena esperar.
        if !matches!(last.raw_os_error(), Some(5 | 32)) {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(40 * (attempt + 1)));
    }
    // Último intento con un renombrado común.
    std::fs::rename(tmp, path).map_err(|_| last)
}

#[cfg(not(windows))]
fn replace(tmp: &Path, path: &Path) -> std::io::Result<()> {
    std::fs::rename(tmp, path)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fmt(encoding: Encoding, line_ending: LineEnding) -> TextFormat {
        TextFormat { encoding, line_ending }
    }

    #[test]
    fn detecta_codificacion_y_fin_de_linea() {
        let d = parse_for_edit(b"a\r\nb\r\n").unwrap();
        assert_eq!(d.text, "a\nb\n");
        assert_eq!(d.format, fmt(Encoding::Utf8, LineEnding::Crlf));

        let d = parse_for_edit(b"\xEF\xBB\xBFhola\n").unwrap();
        assert_eq!(d.text, "hola\n");
        assert_eq!(d.format, fmt(Encoding::Utf8Bom, LineEnding::Lf));

        let d = parse_for_edit(b"\xFF\xFEh\x00\r\x00\n\x00").unwrap();
        assert_eq!(d.text, "h\n");
        assert_eq!(d.format, fmt(Encoding::Utf16Le, LineEnding::Crlf));

        let d = parse_for_edit(b"\xFE\xFF\x00h").unwrap();
        assert_eq!(d.format.encoding, Encoding::Utf16Be);
    }

    #[test]
    fn mezcla_de_fines_de_linea_gana_la_mayoria() {
        assert_eq!(detect_line_ending("a\r\nb\r\nc\n"), LineEnding::Crlf);
        assert_eq!(detect_line_ending("a\nb\nc\r\n"), LineEnding::Lf);
        assert_eq!(detect_line_ending("sin saltos"), LineEnding::Lf);
    }

    #[test]
    fn rechaza_lo_que_no_es_texto() {
        assert!(matches!(parse_for_edit(b"PK\x03\x04\x00\x00"), Err(EditError::NotText)));
        // UTF-16 con un byte suelto al final.
        assert!(matches!(parse_for_edit(b"\xFF\xFEh\x00x"), Err(EditError::NotText)));
        // UTF-8 con BOM pero bytes inválidos: no se adivina.
        assert!(matches!(
            parse_for_edit(b"\xEF\xBB\xBF\xC3\x28"),
            Err(EditError::NotText)
        ));
    }

    #[test]
    fn codificar_respeta_el_formato_original() {
        for original in [
            &b"uno\r\ndos\r\n"[..],
            b"uno\ndos",
            b"\xEF\xBB\xBFa\r\nb",
            b"\xFF\xFEa\x00\r\x00\n\x00",
            b"\xFE\xFF\x00a\x00\n",
            "ñandú\n".as_bytes(),
        ] {
            let d = parse_for_edit(original).unwrap();
            assert_eq!(encode(&d.text, d.format).unwrap(), original, "{original:?}");
        }
        // Lo pegado con \r\n no termina en \r\r\n.
        assert_eq!(
            encode("a\r\nb\n", fmt(Encoding::Utf8, LineEnding::Crlf)).unwrap(),
            b"a\r\nb\r\n"
        );
    }

    #[test]
    fn guardar_y_volver_a_leer() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join(".env");
        std::fs::write(&path, b"\xEF\xBB\xBFCLAVE=1\r\n# comentario\r\n").unwrap();
        let mut d = read_for_edit(&path).unwrap();
        d.text = d.text.replace("# comentario\n", "TOKEN=abc\n");
        save(&path, &d.text, d.format, d.stamp).unwrap();
        assert_eq!(std::fs::read(&path).unwrap(), b"\xEF\xBB\xBFCLAVE=1\r\nTOKEN=abc\r\n");
        // No quedan temporales.
        assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 1);
    }

    #[test]
    fn no_guarda_sobre_un_archivo_de_solo_lectura() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("a.txt");
        std::fs::write(&path, "x").unwrap();
        let mut perms = std::fs::metadata(&path).unwrap().permissions();
        perms.set_readonly(true);
        std::fs::set_permissions(&path, perms.clone()).unwrap();
        let err = save(&path, "y", fmt(Encoding::Utf8, LineEnding::Lf), None).unwrap_err();
        assert!(
            matches!(&err, SaveError::Io(e) if e.kind() == std::io::ErrorKind::PermissionDenied),
            "{err}"
        );
        assert_eq!(std::fs::read(&path).unwrap(), b"x");
        #[expect(clippy::permissions_set_readonly_false, reason = "para que tempdir pueda borrarlo")]
        perms.set_readonly(false);
        std::fs::set_permissions(&path, perms).unwrap();
    }

    #[test]
    fn latin1_se_lee_y_se_guarda_igual() {
        // "año, café" en Windows-1252.
        let original = b"a\xF1o, caf\xE9\r\n";
        let d = parse_for_edit(original).unwrap();
        assert_eq!(d.text, "año, café\n");
        assert_eq!(d.format, fmt(Encoding::Windows1252, LineEnding::Crlf));
        assert_eq!(encode(&d.text, d.format).unwrap(), original);
        // Todos los bytes de 0x80 a 0xFF vuelven tal cual.
        let all: Vec<u8> = (0x80..=0xFF).collect();
        let d = parse_for_edit(&all).unwrap();
        assert_eq!(encode(&d.text, d.format).unwrap(), all);
        // Un emoji no existe en Windows-1252: no se guarda a medias.
        assert!(matches!(encode("hola 😀", d.format), Err(SaveError::Unmappable { .. })));
    }

    #[test]
    fn no_pisa_un_archivo_que_cambio_en_el_disco() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("a.txt");
        std::fs::write(&path, "uno").unwrap();
        let d = read_for_edit(&path).unwrap();
        // Un agente lo cambia (otro tamaño) después de abrirlo.
        std::fs::write(&path, "uno y dos").unwrap();
        let err = save(&path, "mío", d.format, d.stamp).unwrap_err();
        assert!(matches!(err, SaveError::ChangedOnDisk));
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "uno y dos");
        // Sin fecha esperada (el usuario eligió "mantener la mía"), sí se guarda.
        let stamp = save(&path, "mío", d.format, None).unwrap();
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "mío");
        assert_eq!(Some(stamp), FileStamp::read(&path).ok());
    }

    /// Guardar conserva los atributos del archivo (aquí, «oculto» en Windows).
    #[cfg(windows)]
    #[test]
    fn guardar_conserva_atributos() {
        use std::os::windows::fs::MetadataExt as _;
        const HIDDEN: u32 = 0x2;
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("oculto.txt");
        std::fs::write(&path, "uno").unwrap();
        let st = std::process::Command::new("attrib")
            .arg("+h")
            .arg(&path)
            .status()
            .unwrap();
        assert!(st.success());
        assert_ne!(std::fs::metadata(&path).unwrap().file_attributes() & HIDDEN, 0);
        let d = read_for_edit(&path).unwrap();
        save(&path, "dos", d.format, d.stamp).unwrap();
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "dos");
        assert_ne!(std::fs::metadata(&path).unwrap().file_attributes() & HIDDEN, 0);
        // No quedan temporales.
        assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 1);
    }

    #[test]
    fn rechaza_archivos_grandes() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("grande.log");
        let f = std::fs::File::create(&path).unwrap();
        f.set_len(MAX_TEXT_BYTES + 1).unwrap();
        assert!(matches!(read_for_edit(&path), Err(EditError::TooLarge { mb: 3 })));
    }
}

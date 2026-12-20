//! Editar archivos remotos por SFTP (0.7.0). Un clic en un archivo de una conexión SSH del panel
//! Archivos lo baja (hasta 10 MB) a una copia en la carpeta temporal de Kuntur y la abre en la
//! vista previa: se ve y se edita con todo lo del editor local (colores, secretos tapados,
//! historial…). Al guardar, la copia se sube al servidor, salvo que el archivo de allá haya
//! cambiado desde que se bajó (fecha o tamaño): nunca se pisa un cambio hecho en el servidor.
//!
//! Se escribe sobre el mismo archivo del servidor (no en un temporal que luego se renombra): así
//! conserva sus permisos (un `.env` en 600), su dueño y los enlaces simbólicos. Si la conexión se
//! corta a la mitad, se avisa y el próximo guardado reintenta sin la comprobación de cambios (el
//! tamaño ya no coincide); la copia local queda intacta.

use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use kuntur_files::{FileEntry, FileSystem};

use super::*;
use crate::i18n::{T, t};
use crate::workspace::toast_view::Toast;

/// Tamaño máximo de un archivo remoto que se abre.
const MAX_REMOTE: u64 = 10 * 1024 * 1024;

/// Un archivo remoto abierto: dónde está y cómo estaba al bajarlo (o al subirlo por última vez).
#[expect(
    clippy::struct_excessive_bools,
    reason = "estados independientes de la subida: en curso, otra pendiente, cortada y pestaña cerrada"
)]
pub(super) struct RemoteFile {
    fs: Arc<dyn FileSystem>,
    /// Ruta en el servidor.
    path: String,
    /// `usuario@host`.
    label: String,
    size: u64,
    modified: Option<i64>,
    uploading: bool,
    /// Se guardó otra vez mientras se subía: al terminar se sube de nuevo.
    pending: bool,
    /// La última subida se cortó a la mitad: el archivo del servidor puede estar incompleto y el
    /// próximo guardado reintenta sin comprobar cambios.
    partial: bool,
    /// La pestaña se cerró durante la subida: al terminar se borra la copia local.
    closed: bool,
}

impl RemoteFile {
    /// Lo que se muestra como ruta: `usuario@host:/ruta`.
    pub(super) fn shown(&self) -> String {
        format!("{}:{}", self.label, self.path)
    }
}

/// Carpeta de las copias locales.
fn mirror_root() -> PathBuf {
    std::env::temp_dir().join("kuntur").join("remoto")
}

/// Copia local de `remote` (de la conexión `label`): una carpeta por conexión y por ruta, con el
/// nombre original del archivo (los colores dependen de la extensión).
fn mirror_path(label: &str, remote: &str) -> PathBuf {
    let safe = |s: &str| -> String {
        s.chars()
            .map(|c| {
                if c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.') {
                    c
                } else {
                    '_'
                }
            })
            .collect()
    };
    let name = remote
        .rsplit(['/', '\\'])
        .next()
        .filter(|n| !n.is_empty())
        .unwrap_or("archivo");
    // FNV-1a de la ruta: dos archivos con el mismo nombre en carpetas distintas no chocan.
    let hash = remote.bytes().fold(0xcbf2_9ce4_8422_2325_u64, |h, b| {
        (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3)
    });
    mirror_root()
        .join(safe(label))
        .join(format!("{hash:016x}"))
        .join(safe(name))
}

/// Una subida que falló.
#[derive(Debug)]
struct UploadError {
    message: String,
    /// Ya se había empezado a escribir en el servidor.
    partial: bool,
}

impl UploadError {
    fn before(e: &impl ToString) -> Self {
        Self {
            message: e.to_string(),
            partial: false,
        }
    }

    fn during(e: &std::io::Error) -> Self {
        Self {
            message: format!("{e}. {PARTIAL}"),
            partial: true,
        }
    }
}

/// Aviso de una subida cortada a la mitad.
const PARTIAL: &str =
    "El archivo del servidor puede haber quedado incompleto; tu copia está intacta: guarda otra vez para reintentar";

/// Por qué no se sube: el archivo cambió en el servidor.
const CHANGED_ON_SERVER: &str =
    "cambió en el servidor desde que se abrió: no se subió (ábrelo de nuevo desde el panel Archivos)";

/// Baja `path` a `mirror`. Devuelve tamaño y fecha del servidor.
fn download(fs: &dyn FileSystem, path: &str, mirror: &Path) -> std::io::Result<(u64, Option<i64>)> {
    let entry = fs
        .stat(path)?
        .ok_or_else(|| std::io::Error::new(std::io::ErrorKind::NotFound, "ya no existe en el servidor"))?;
    if entry.size > MAX_REMOTE {
        return Err(std::io::Error::other(format!(
            "pesa {}: se abren archivos de hasta {}",
            kuntur_files::format_size(entry.size),
            kuntur_files::format_size(MAX_REMOTE)
        )));
    }
    let mut bytes = Vec::new();
    fs.open_read(path)?.take(MAX_REMOTE + 1).read_to_end(&mut bytes)?;
    if let Some(dir) = mirror.parent() {
        std::fs::create_dir_all(dir)?;
    }
    std::fs::write(mirror, &bytes)?;
    Ok((entry.size, entry.modified))
}

/// Sube `mirror` a `path`. Con `check`, solo si el archivo del servidor sigue como se bajó.
fn upload(
    fs: &dyn FileSystem,
    path: &str,
    mirror: &Path,
    expected: (u64, Option<i64>),
    check: bool,
) -> Result<(u64, Option<i64>), UploadError> {
    if check
        && let Some(now) = fs.stat(path).map_err(|e| UploadError::before(&e))?
        && (now.size, now.modified) != expected
    {
        return Err(UploadError::before(&CHANGED_ON_SERVER));
    }
    let bytes = std::fs::read(mirror).map_err(|e| UploadError::before(&e))?;
    // Desde aquí el archivo del servidor ya se vació: un error lo deja a medias.
    let mut out = fs.create(path).map_err(|e| UploadError::during(&e))?;
    out.write_all(&bytes).map_err(|e| UploadError::during(&e))?;
    out.flush().map_err(|e| UploadError::during(&e))?;
    drop(out);
    let after = fs.stat(path).map_err(|e| UploadError::before(&e))?;
    Ok(after.map_or((bytes.len() as u64, None), |e| (e.size, e.modified)))
}

/// Borra las copias locales de archivos remotos, salvo las de `keep` (las que tienen un respaldo
/// de cambios sin guardar). Se llama al arrancar.
pub(super) fn clean_mirrors(keep: &[PathBuf]) {
    clean_mirrors_in(&mirror_root(), keep);
}

fn clean_mirrors_in(root: &Path, keep: &[PathBuf]) {
    let mut pending = vec![root.to_path_buf()];
    while let Some(dir) = pending.pop() {
        let Ok(entries) = std::fs::read_dir(&dir) else { continue };
        for entry in entries.flatten() {
            let path = entry.path();
            if entry.file_type().is_ok_and(|t| t.is_dir()) {
                pending.push(path);
            } else if !keep.iter().any(|k| same_file(k, &path)) {
                let _ = std::fs::remove_file(&path);
            }
        }
        // Las carpetas que quedaron vacías (falla si no lo está: se deja).
        let _ = std::fs::remove_dir(&dir);
    }
}

impl Workspace {
    /// Clic en un archivo remoto del panel Archivos: lo baja y lo abre. Si ya está abierto sin
    /// cambios, lo vuelve a bajar (trae la versión del servidor); con cambios, solo lo muestra.
    pub(in crate::workspace) fn open_remote_file(
        &mut self,
        fs: Arc<dyn FileSystem>,
        entry: &FileEntry,
        pin: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let label = fs.remote_label().unwrap_or_else(|| "remoto".into());
        let mirror = mirror_path(&label, &entry.path);
        let open_tab = self
            .preview
            .tabs
            .iter()
            .position(|t| t.file().is_some_and(|p| same_file(p, &mirror)));
        if let Some(i) = open_tab
            && self.preview.tabs[i].dirty()
        {
            self.open_from_files(mirror, pin, window, cx);
            return;
        }
        let path = entry.path.clone();
        cx.spawn_in(window, async move |this, cx| {
            let target = mirror.clone();
            let remote = path.clone();
            let bg_fs = Arc::clone(&fs);
            let result = cx
                .background_executor()
                .spawn(async move { download(bg_fs.as_ref(), &remote, &target) })
                .await;
            let _ = this.update_in(cx, |w, window, cx| match result {
                Ok((size, modified)) => {
                    w.preview.remote.insert(
                        mirror.clone(),
                        RemoteFile {
                            fs,
                            path,
                            label,
                            size,
                            modified,
                            uploading: false,
                            pending: false,
                            partial: false,
                            closed: false,
                        },
                    );
                    w.open_from_files(mirror, pin, window, cx);
                }
                Err(e) => w.show_toast(Toast::confirm(format!("{}: {e}", t(T::RemoteOpenFailed))), cx),
            });
        })
        .detach();
    }

    /// Después de guardar la copia local: si es de un archivo remoto, la sube.
    pub(super) fn upload_if_remote(&mut self, local: &Path, cx: &mut Context<Self>) {
        let key = local.to_path_buf();
        let Some(rf) = self.preview.remote.get_mut(&key) else {
            return;
        };
        if rf.uploading {
            // Se sube otra vez al terminar la subida en curso (con lo último guardado).
            rf.pending = true;
            return;
        }
        rf.uploading = true;
        let (fs, path, expected, check, label) = (
            Arc::clone(&rf.fs),
            rf.path.clone(),
            (rf.size, rf.modified),
            !rf.partial,
            rf.label.clone(),
        );
        cx.spawn(async move |this, cx| {
            let mirror = key.clone();
            let result = cx
                .background_executor()
                .spawn(async move { upload(fs.as_ref(), &path, &mirror, expected, check) })
                .await;
            let _ = this.update(cx, |w, cx| w.upload_finished(&key, result, &label, cx));
        })
        .detach();
    }

    /// Fin de una subida: anota cómo quedó el servidor, avisa y sube otra vez si se guardó
    /// mientras tanto (o borra la copia si la pestaña ya se cerró).
    fn upload_finished(
        &mut self,
        key: &Path,
        result: Result<(u64, Option<i64>), UploadError>,
        label: &str,
        cx: &mut Context<Self>,
    ) {
        let mut again = false;
        if let Some(rf) = self.preview.remote.get_mut(key) {
            rf.uploading = false;
            match &result {
                Ok((size, modified)) => {
                    rf.size = *size;
                    rf.modified = *modified;
                    rf.partial = false;
                }
                Err(e) => rf.partial |= e.partial,
            }
            again = std::mem::take(&mut rf.pending);
            if !again && rf.closed && !rf.partial {
                self.preview.remote.remove(key);
                let _ = std::fs::remove_file(key);
            }
        }
        let text = match result {
            Ok(_) => format!("{} {label}", t(T::RemoteUploaded)),
            Err(e) => format!("{}: {}", t(T::RemoteUploadFailed), e.message),
        };
        self.show_toast(Toast::confirm(text), cx);
        if again {
            self.upload_if_remote(key, cx);
        }
    }

    /// Se cerró la pestaña de `local`: si es la copia de un archivo remoto, se olvida y se borra
    /// (tiene el contenido del servidor, quizá secretos). Si se está subiendo, al terminar. Si la
    /// última subida quedó a medias, la copia se conserva hasta el próximo arranque.
    pub(super) fn forget_remote(&mut self, local: &Path) {
        let Some(rf) = self.preview.remote.get_mut(local) else {
            return;
        };
        if rf.uploading || rf.pending || rf.partial {
            rf.closed = true;
            return;
        }
        self.preview.remote.remove(local);
        let _ = std::fs::remove_file(local);
    }

    /// `usuario@host:/ruta` si la pestaña es la copia de un archivo remoto.
    pub(super) fn remote_shown(&self, local: &Path) -> Option<String> {
        self.preview.remote.get(local).map(RemoteFile::shown)
    }
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use kuntur_files::{FileSystem, MemoryFs};

    use crate::workspace::preview_view::remote::{clean_mirrors_in, download, mirror_path, upload};

    #[test]
    fn limpia_las_copias_salvo_las_que_tienen_respaldo() {
        let root = std::env::temp_dir().join(format!("kuntur-espejos-{}", std::process::id()));
        let keep = root.join("ana_web").join("1").join(".env");
        let gone = root.join("ana_web").join("2").join("app.js");
        for f in [&keep, &gone] {
            std::fs::create_dir_all(f.parent().unwrap()).unwrap();
            std::fs::write(f, "x").unwrap();
        }
        clean_mirrors_in(&root, std::slice::from_ref(&keep));
        assert!(keep.is_file());
        assert!(!gone.exists());
        assert!(!gone.parent().unwrap().exists(), "carpeta vacía borrada");
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn copia_local_por_conexion_y_ruta() {
        let a = mirror_path("ana@web", "/srv/app/.env");
        let b = mirror_path("ana@web", "/srv/otra/.env");
        assert_ne!(a, b);
        assert_eq!(a.file_name().unwrap(), ".env");
        assert!(a.to_string_lossy().contains("ana_web"));
    }

    #[test]
    fn baja_sube_y_no_pisa_un_cambio_del_servidor() {
        let fs = MemoryFs::new(Some("ana@web"), "/home/ana");
        fs.add_file("/srv/a.txt", b"hola", 1_000);
        let mirror = std::env::temp_dir()
            .join(format!("kuntur-remoto-{}", std::process::id()))
            .join("a.txt");
        let (size, modified) = download(&fs, "/srv/a.txt", &mirror).unwrap();
        assert_eq!((size, std::fs::read_to_string(&mirror).unwrap().as_str()), (4, "hola"));
        std::fs::write(&mirror, "hola mundo").unwrap();
        let (size2, modified2) = upload(&fs, "/srv/a.txt", &mirror, (size, modified), true).unwrap();
        assert_eq!(size2, 10);
        let mut text = String::new();
        std::io::Read::read_to_string(&mut fs.open_read("/srv/a.txt").unwrap(), &mut text).unwrap();
        assert_eq!(text, "hola mundo");
        // Otro lo cambia en el servidor: no se sube.
        fs.add_file("/srv/a.txt", b"de otro, mas largo", 9_000);
        let e = upload(&fs, "/srv/a.txt", &mirror, (size2, modified2), true).unwrap_err();
        assert!(!e.partial, "no se llegó a escribir");
        // Reintento tras una subida cortada: sin comprobar, se sube igual.
        assert!(upload(&fs, "/srv/a.txt", &mirror, (size2, modified2), false).is_ok());
        let _ = std::fs::remove_dir_all(Path::new(&mirror).parent().unwrap());
    }
}

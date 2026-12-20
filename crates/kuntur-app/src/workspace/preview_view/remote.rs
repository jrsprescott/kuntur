//! Editar archivos remotos por SFTP (0.7.0). Un clic en un archivo de una conexión SSH del panel
//! Archivos lo baja (hasta 10 MB) a una copia en la carpeta temporal de Kuntur y la abre en la
//! vista previa: se ve y se edita con todo lo del editor local (colores, secretos tapados,
//! historial…). Al guardar, la copia se sube al servidor, salvo que el archivo de allá haya
//! cambiado desde que se bajó (fecha o tamaño): nunca se pisa un cambio hecho en el servidor.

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
pub(super) struct RemoteFile {
    fs: Arc<dyn FileSystem>,
    /// Ruta en el servidor.
    path: String,
    /// `usuario@host`.
    label: String,
    size: u64,
    modified: Option<i64>,
    uploading: bool,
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

/// Sube `mirror` a `path` si el archivo del servidor sigue como se bajó.
fn upload(
    fs: &dyn FileSystem,
    path: &str,
    mirror: &Path,
    size: u64,
    modified: Option<i64>,
) -> Result<(u64, Option<i64>), String> {
    let io = |e: std::io::Error| e.to_string();
    if let Some(now) = fs.stat(path).map_err(io)?
        && (now.size != size || now.modified != modified)
    {
        return Err(CHANGED_ON_SERVER.into());
    }
    let bytes = std::fs::read(mirror).map_err(io)?;
    let mut out = fs.create(path).map_err(io)?;
    out.write_all(&bytes).map_err(io)?;
    out.flush().map_err(io)?;
    drop(out);
    let after = fs.stat(path).map_err(io)?;
    Ok(after.map_or((bytes.len() as u64, None), |e| (e.size, e.modified)))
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
            return;
        }
        rf.uploading = true;
        let (fs, path, size, modified, label) = (
            Arc::clone(&rf.fs),
            rf.path.clone(),
            rf.size,
            rf.modified,
            rf.label.clone(),
        );
        cx.spawn(async move |this, cx| {
            let mirror = key.clone();
            let result = cx
                .background_executor()
                .spawn(async move { upload(fs.as_ref(), &path, &mirror, size, modified) })
                .await;
            let _ = this.update(cx, |w, cx| {
                if let Some(rf) = w.preview.remote.get_mut(&key) {
                    rf.uploading = false;
                    if let Ok((size, modified)) = &result {
                        rf.size = *size;
                        rf.modified = *modified;
                    }
                }
                let text = match result {
                    Ok(_) => format!("{} {label}", t(T::RemoteUploaded)),
                    Err(e) => format!("{}: {e}", t(T::RemoteUploadFailed)),
                };
                w.show_toast(Toast::confirm(text), cx);
            });
        })
        .detach();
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

    use crate::workspace::preview_view::remote::{download, mirror_path, upload};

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
        let (size2, modified2) = upload(&fs, "/srv/a.txt", &mirror, size, modified).unwrap();
        assert_eq!(size2, 10);
        let mut text = String::new();
        std::io::Read::read_to_string(&mut fs.open_read("/srv/a.txt").unwrap(), &mut text).unwrap();
        assert_eq!(text, "hola mundo");
        // Otro lo cambia en el servidor: no se sube.
        fs.add_file("/srv/a.txt", b"de otro, mas largo", 9_000);
        assert!(upload(&fs, "/srv/a.txt", &mirror, size2, modified2).is_err());
        let _ = std::fs::remove_dir_all(Path::new(&mirror).parent().unwrap());
    }
}

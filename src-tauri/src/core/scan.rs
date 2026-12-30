use serde::{Deserialize, Serialize};
use std::fs;
use std::path::Path;

#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug)]
#[serde(rename_all = "lowercase")]
pub enum ItemKind {
    File,
    Directory,
}

#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug)]
#[serde(rename_all = "camelCase")]
pub struct ScannedItem {
    pub path: String,
    pub kind: ItemKind,
    pub size_bytes: u64,
    /// M4/disco: bloqueado pela blocklist — nunca apagável.
    #[serde(default)]
    pub protected: bool,
    /// M0.3/disco: excluído nas definições do utilizador.
    #[serde(default)]
    pub excluded: bool,
}

#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug)]
#[serde(tag = "code", rename_all = "camelCase")]
pub enum ScanError {
    InvalidPath,
    NotFound,
    NotADirectory,
    AccessDenied,
    Io,
    /// O varrimento foi interrompido explicitamente pelo utilizador ou
    /// substituído por uma análise mais recente — não é um erro de leitura.
    Cancelled,
}

pub fn is_link(meta: &fs::Metadata) -> bool {
    use std::os::windows::fs::MetadataExt;
    meta.file_attributes() & 0x400 != 0 // FILE_ATTRIBUTE_REPARSE_POINT (includes junctions)
}

pub fn plain_metadata(path: &Path) -> std::io::Result<fs::Metadata> {
    let mut current = std::path::PathBuf::new();
    let mut last = None;
    for component in path.components() {
        if matches!(component, std::path::Component::ParentDir) {
            return Err(std::io::ErrorKind::PermissionDenied.into());
        }
        current.push(component);
        if current.is_absolute() {
            let metadata = fs::symlink_metadata(&current)?;
            if is_link(&metadata) {
                return Err(std::io::ErrorKind::PermissionDenied.into());
            }
            last = Some(metadata);
        }
    }
    last.map_or_else(|| fs::symlink_metadata(path), Ok)
}

/// Lista os itens imediatos de `path` com metadados úteis, sem apagar nada.
/// Entradas ilegíveis são ignoradas — a varredura não falha por um item.
pub fn scan_directory(path: &Path) -> Result<Vec<ScannedItem>, ScanError> {
    scan_directory_counted(path).map(|(items, _)| items)
}

/// Soma bytes e número de ficheiros durante a mesma enumeração.
pub(crate) fn scan_directory_counted(path: &Path) -> Result<(Vec<ScannedItem>, u64), ScanError> {
    let mut files = 0;
    let meta = plain_metadata(path).map_err(map_scan_error)?;
    if !meta.is_dir() {
        return Err(ScanError::NotADirectory);
    }

    let mut items = Vec::new();
    for entry in fs::read_dir(path).map_err(map_scan_error)? {
        let Ok(entry) = entry else { continue };
        let child = entry.path();
        let Ok(meta) = entry.metadata() else { continue };
        if is_link(&meta) || child.to_str().is_none() { continue; }
        let is_dir = meta.is_dir();
        let kind = if is_dir { ItemKind::Directory } else { ItemKind::File };
        let size_bytes = if is_dir {
            let (size, _, count) = dir_stats(&child);
            files += count;
            size
        } else {
            files += 1;
            meta.len()
        };
        items.push(ScannedItem {
            path: child.to_string_lossy().into_owned(),
            kind,
            size_bytes,
            protected: false,
            excluded: false,
        });
    }
    Ok((items, files))
}

/// Tamanho de um caminho: ficheiro = tamanho; diretório = soma recursiva.
/// Não segue links simbólicos, evitando ciclos.
pub fn entry_size(path: &Path, is_dir: bool) -> u64 {
    tree_stats(path, is_dir).0
}

/// (tamanho total em bytes, última modificação em ms desde epoch) de um
/// caminho. Para diretórios percorre recursivamente (sem seguir links) e
/// devolve a modificação mais recente entre os ficheiros — base da idade do
/// projeto (M3.3).
pub fn tree_stats(path: &Path, is_dir: bool) -> (u64, Option<u64>) {
    if is_dir {
        let (size, modified, _) = dir_stats(path);
        (size, modified)
    } else {
        match fs::metadata(path) {
            Ok(meta) => (meta.len(), meta.modified().ok().and_then(to_epoch_ms)),
            Err(_) => (0, None),
        }
    }
}

fn to_epoch_ms(time: std::time::SystemTime) -> Option<u64> {
    time.duration_since(std::time::UNIX_EPOCH)
        .ok()
        .map(|d| d.as_millis() as u64)
}

fn dir_stats(path: &Path) -> (u64, Option<u64>, u64) {
    let mut files = 0;
    let mut total = 0u64;
    let mut latest: Option<u64> = None;
    if let Ok(entries) = fs::read_dir(path) {
        for entry in entries.flatten() {
            let Ok(meta) = entry.metadata() else { continue };
            if is_link(&meta) { continue; }
            if meta.is_dir() {
                let (size, modified, count) = dir_stats(&entry.path());
                files += count;
                total += size;
                latest = latest.max(modified);
            } else {
                files += 1;
                total += meta.len();
                latest = latest.max(meta.modified().ok().and_then(to_epoch_ms));
            }
        }
    }
    (total, latest, files)
}

pub(crate) fn map_scan_error(err: std::io::Error) -> ScanError {
    match err.kind() {
        std::io::ErrorKind::NotFound => ScanError::NotFound,
        std::io::ErrorKind::PermissionDenied => ScanError::AccessDenied,
        _ => match err.raw_os_error() {
            Some(5) => ScanError::AccessDenied, // ERROR_ACCESS_DENIED
            _ => ScanError::Io,
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;
    use std::fs;
    use std::path::PathBuf;

    fn tmp(name: &str) -> PathBuf {
        static N: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        let n = N.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let dir =
            std::env::temp_dir().join(format!("cleanarator-scan-{name}-{}-{n}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn by_name(items: &[ScannedItem]) -> HashMap<String, ScannedItem> {
        items
            .iter()
            .map(|i| {
                let name = Path::new(&i.path)
                    .file_name()
                    .unwrap()
                    .to_string_lossy()
                    .into_owned();
                (name, i.clone())
            })
            .collect()
    }

    #[test]
    fn scans_entries_with_type_and_size_without_deleting() {
        let dir = tmp("entries");
        fs::write(dir.join("note.txt"), b"hello").unwrap(); // 5 bytes
        fs::create_dir_all(dir.join("sub")).unwrap();
        fs::write(dir.join("sub").join("inner.bin"), b"1234567890").unwrap(); // 10 bytes

        let items = scan_directory(&dir).unwrap();
        assert_eq!(items.len(), 2);
        let map = by_name(&items);

        let note = &map["note.txt"];
        assert_eq!(note.kind, ItemKind::File);
        assert_eq!(note.size_bytes, 5);

        let sub = &map["sub"];
        assert_eq!(sub.kind, ItemKind::Directory);
        assert_eq!(sub.size_bytes, 10);

        // varrer nunca apaga
        assert!(dir.join("note.txt").exists());
        assert!(dir.join("sub").join("inner.bin").exists());
        fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn missing_path_reports_not_found() {
        let dir = tmp("missing").join("nope");
        assert_eq!(scan_directory(&dir).unwrap_err(), ScanError::NotFound);
    }

    #[test]
    fn file_target_reports_not_a_directory() {
        let dir = tmp("file");
        let file = dir.join("a.txt");
        fs::write(&file, b"x").unwrap();
        assert_eq!(scan_directory(&file).unwrap_err(), ScanError::NotADirectory);
        fs::remove_dir_all(&dir).ok();
    }
}
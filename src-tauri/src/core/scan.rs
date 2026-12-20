use serde::Serialize;
use std::fs;
use std::path::Path;

#[derive(Serialize, Clone, Copy, PartialEq, Eq, Debug)]
#[serde(rename_all = "lowercase")]
pub enum ItemKind {
    File,
    Directory,
}

#[derive(Serialize, Clone, PartialEq, Eq, Debug)]
#[serde(rename_all = "camelCase")]
pub struct ScannedItem {
    pub path: String,
    pub kind: ItemKind,
    pub size_bytes: u64,
}

#[derive(Serialize, Clone, Copy, PartialEq, Eq, Debug)]
#[serde(tag = "code", rename_all = "camelCase")]
pub enum ScanError {
    InvalidPath,
    NotFound,
    NotADirectory,
    AccessDenied,
    Io,
}

/// Lista os itens imediatos de `path` com metadados úteis, sem apagar nada.
/// Entradas ilegíveis são ignoradas — a varredura não falha por um item.
pub fn scan_directory(path: &Path) -> Result<Vec<ScannedItem>, ScanError> {
    let meta = fs::metadata(path).map_err(map_scan_error)?;
    if !meta.is_dir() {
        return Err(ScanError::NotADirectory);
    }

    let mut items = Vec::new();
    for entry in fs::read_dir(path).map_err(map_scan_error)? {
        let Ok(entry) = entry else { continue };
        let child = entry.path();
        let is_dir = entry.file_type().map(|ft| ft.is_dir()).unwrap_or(false);
        let kind = if is_dir { ItemKind::Directory } else { ItemKind::File };
        items.push(ScannedItem {
            path: child.to_string_lossy().into_owned(),
            kind,
            size_bytes: entry_size(&child, is_dir),
        });
    }
    Ok(items)
}

/// Tamanho de um caminho: ficheiro = tamanho; diretório = soma recursiva.
/// Não segue links simbólicos, evitando ciclos.
pub fn entry_size(path: &Path, is_dir: bool) -> u64 {
    if is_dir {
        dir_size(path)
    } else {
        fs::metadata(path).map(|m| m.len()).unwrap_or(0)
    }
}

fn dir_size(path: &Path) -> u64 {
    let mut total = 0u64;
    if let Ok(entries) = fs::read_dir(path) {
        for entry in entries.flatten() {
            if entry.file_type().map(|ft| ft.is_dir()).unwrap_or(false) {
                total += dir_size(&entry.path());
            } else {
                total += fs::metadata(entry.path()).map(|m| m.len()).unwrap_or(0);
            }
        }
    }
    total
}

fn map_scan_error(err: std::io::Error) -> ScanError {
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
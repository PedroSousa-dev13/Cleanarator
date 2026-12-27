pub mod blocklist;

use self::blocklist::Blocklist;
use crate::core::scan::entry_size;
use serde::Serialize;
use std::fs;
use std::io;
use std::path::Path;

#[derive(Serialize, Clone, Copy, PartialEq, Eq, Debug)]
#[serde(rename_all = "camelCase")]
pub enum DeleteStatus {
    Deleted,
    Protected,
    PermissionDenied,
    InUse,
    NotFound,
    Failed,
}

#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct DeleteItemResult {
    pub path: String,
    pub freed_bytes: u64,
    pub status: DeleteStatus,
    /// Motivo adicional do executor (ex.: stderr da CLI Docker), quando existir.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub detail: Option<String>,
}

#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct DeleteProgress {
    pub done: usize,
    pub total: usize,
    pub path: String,
}

/// Apaga APENAS os caminhos da lista recebida, revalidando cada um contra a
/// blocklist antes de executar (D-04). Nada fora da lista é tocado; cada item
/// devolve sempre um estado, nunca é silenciado.
pub fn delete_items<F>(
    paths: &[String],
    blocklist: &Blocklist,
    mut on_progress: F,
) -> Vec<DeleteItemResult>
where
    F: FnMut(DeleteProgress),
{
    let total = paths.len();
    let mut results = Vec::with_capacity(total);
    for (index, path) in paths.iter().enumerate() {
        let result = delete_one(path, blocklist);
        on_progress(DeleteProgress {
            done: index + 1,
            total,
            path: path.clone(),
        });
        results.push(result);
    }
    results
}

fn delete_one(path: &str, blocklist: &Blocklist) -> DeleteItemResult {
    if blocklist.is_blocked(path) {
        return outcome(path, 0, DeleteStatus::Protected);
    }

    let target = Path::new(path);
    if !target.is_absolute() { return outcome(path, 0, DeleteStatus::Protected); }
    let meta = match crate::core::scan::plain_metadata(target) {
        Ok(meta) => meta,
        Err(err) => return outcome(path, 0, classify_delete_error(err)),
    };

    let is_dir = meta.is_dir();
    let freed = entry_size(target, is_dir);
    let result = if is_dir {
        fs::remove_dir_all(target)
    } else {
        fs::remove_file(target)
    };

    match result {
        Ok(()) => outcome(path, freed, DeleteStatus::Deleted),
        Err(err) => outcome(path, 0, classify_delete_error(err)),
    }
}

fn outcome(path: &str, freed_bytes: u64, status: DeleteStatus) -> DeleteItemResult {
    DeleteItemResult {
        path: path.to_string(),
        freed_bytes,
        status,
        detail: None,
    }
}

fn classify_delete_error(err: io::Error) -> DeleteStatus {
    match err.raw_os_error() {
        Some(32) => DeleteStatus::InUse, // ERROR_SHARING_VIOLATION
        _ => match err.kind() {
            io::ErrorKind::PermissionDenied => DeleteStatus::PermissionDenied,
            io::ErrorKind::NotFound => DeleteStatus::NotFound,
            _ => DeleteStatus::Failed,
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use self::blocklist::Blocklist;
    use std::fs;
    use std::path::PathBuf;

    fn tmp(name: &str) -> PathBuf {
        static N: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        let n = N.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let dir = std::env::temp_dir()
            .join(format!("cleanarator-del-{name}-{}-{n}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn as_path(p: &PathBuf) -> String {
        p.to_string_lossy().into_owned()
    }

    #[test]
    fn deletes_only_confirmed_items() {
        let dir = tmp("only-confirmed");
        let a = dir.join("a.txt");
        let b = dir.join("b.txt");
        let c = dir.join("c.txt");
        fs::write(&a, b"a").unwrap();
        fs::write(&b, b"b").unwrap();
        fs::write(&c, b"c").unwrap();

        let mut progress = Vec::new();
        let results = delete_items(
            &[as_path(&a), as_path(&c)],
            &Blocklist::windows_default(),
            |p| progress.push(p.clone()),
        );

        assert_eq!(results.len(), 2);
        assert!(results.iter().all(|r| r.status == DeleteStatus::Deleted));
        assert_eq!(progress.len(), 2);
        assert_eq!(progress.last().unwrap().done, 2);

        assert!(!a.exists());
        assert!(!c.exists());
        assert!(b.exists()); // fora da lista confirmada — fica intacto
        fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn refuses_blocklisted_path() {
        let dir = tmp("blocked");
        let victim = dir.join("keep.txt");
        fs::write(&victim, b"x").unwrap();

        let list = Blocklist::from_entries(&[&as_path(&dir)]); // protege a raiz temporária
        let results = delete_items(&[as_path(&victim)], &list, |_| {});

        assert_eq!(results.len(), 1);
        assert_eq!(results[0].status, DeleteStatus::Protected);
        assert_eq!(results[0].freed_bytes, 0);
        assert!(victim.exists()); // nunca apagado
        fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn deletes_directory_and_reports_freed_bytes() {
        let dir = tmp("tree");
        let target = dir.join("tree");
        fs::create_dir_all(target.join("nested")).unwrap();
        fs::write(target.join("x"), b"12345").unwrap(); // 5
        fs::write(target.join("nested").join("y"), b"1234567890").unwrap(); // 10

        let results = delete_items(&[as_path(&target)], &Blocklist::windows_default(), |_| {});
        assert_eq!(results[0].status, DeleteStatus::Deleted);
        assert_eq!(results[0].freed_bytes, 15);
        assert!(!target.exists());
        fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn missing_item_reports_reason_not_silent() {
        let dir = tmp("notfound");
        let ghost = as_path(&dir.join("ghost.txt"));
        let results = delete_items(&[ghost.clone()], &Blocklist::windows_default(), |_| {});
        assert_eq!(results.len(), 1);
        assert_eq!(results[0].path, ghost);
        assert_eq!(results[0].status, DeleteStatus::NotFound);
        fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn classifies_permission_and_sharing_errors() {
        assert_eq!(
            classify_delete_error(io::Error::from_raw_os_error(5)),
            DeleteStatus::PermissionDenied
        );
        assert_eq!(
            classify_delete_error(io::Error::from_raw_os_error(32)),
            DeleteStatus::InUse
        );
        assert_eq!(
            classify_delete_error(io::Error::from(io::ErrorKind::PermissionDenied)),
            DeleteStatus::PermissionDenied
        );
        assert_eq!(
            classify_delete_error(io::Error::from(io::ErrorKind::NotFound)),
            DeleteStatus::NotFound
        );
    }

    #[cfg(windows)]
    #[test]
    fn open_file_is_reported_with_reason() {
        use std::os::windows::fs::OpenOptionsExt;
        let dir = tmp("inuse");
        let file = dir.join("locked.txt");
        fs::write(&file, b"locked").unwrap();

        // Abre sem FILE_SHARE_DELETE (4): o ficheiro fica "em uso" e não pode ser apagado.
        let handle = fs::OpenOptions::new()
            .read(true)
            .write(true)
            .share_mode(1) // FILE_SHARE_READ
            .open(&file)
            .unwrap();

        let results = delete_items(&[as_path(&file)], &Blocklist::windows_default(), |_| {});
        drop(handle);

        assert_eq!(results.len(), 1);
        assert!(matches!(
            results[0].status,
            DeleteStatus::PermissionDenied | DeleteStatus::InUse
        ));
        assert!(file.exists()); // continua lá — não silenciado
        fs::remove_dir_all(&dir).ok();
    }
}
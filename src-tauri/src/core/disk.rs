use super::scan::{is_link, map_scan_error, plain_metadata, ItemKind, ScanError, ScannedItem};
use serde::Serialize;
use std::{cmp::Reverse, collections::BinaryHeap, fs, path::Path};
use windows_sys::Win32::Storage::FileSystem::GetDiskFreeSpaceExW;

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Capacity {
    root: String,
    total_bytes: u64,
    free_bytes: u64,
}

pub fn system_capacity() -> Result<Capacity, ScanError> {
    let root = format!("{}\\", std::env::var("SystemDrive").unwrap_or_else(|_| "C:".into()));
    let name: Vec<u16> = root.encode_utf16().chain([0]).collect();
    let (mut total_bytes, mut free_bytes) = (0, 0);
    // SAFETY: name is null terminated; both output pointers live through the call.
    let ok = unsafe {
        GetDiskFreeSpaceExW(name.as_ptr(), &mut free_bytes, &mut total_bytes, std::ptr::null_mut())
    };
    if ok == 0 || total_bytes == 0 { return Err(ScanError::Io); }
    Ok(Capacity { root, total_bytes, free_bytes })
}

#[derive(Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DiskReport {
    items: Vec<ScannedItem>,
    largest: Vec<ScannedItem>,
    total_bytes: u64,
    file_count: u64,
    skipped: u64,
    omitted: usize,
}

pub fn analyze(root: &Path, cancelled: impl Fn() -> bool) -> Result<DiskReport, ScanError> {
    if !root.is_absolute() || !plain_metadata(root).map_err(map_scan_error)?.is_dir() {
        return Err(ScanError::InvalidPath);
    }
    let mut report = DiskReport::default();
    let mut largest = BinaryHeap::<Reverse<(u64, String)>>::new();
    // Keep just one frame per depth, rolling up into the top-level entry.
    let mut stack = vec![(fs::read_dir(root).map_err(map_scan_error)?, None::<usize>)];
    while let Some((entries, parent)) = stack.last_mut() {
        if cancelled() { return Err(ScanError::Io); }
        let Some(next) = entries.next() else { stack.pop(); continue };
        let Ok(entry) = next else { report.skipped += 1; continue };
        let Ok(meta) = entry.metadata() else { report.skipped += 1; continue };
        if is_link(&meta) { report.skipped += 1; continue; }
        let index = parent.unwrap_or_else(|| {
            report.items.push(ScannedItem {
                path: entry.path().to_string_lossy().into_owned(),
                kind: if meta.is_dir() { ItemKind::Directory } else { ItemKind::File },
                size_bytes: 0,
            });
            report.items.len() - 1
        });
        if meta.is_dir() {
            match fs::read_dir(entry.path()) {
                Ok(children) => stack.push((children, Some(index))),
                Err(_) => report.skipped += 1,
            }
        } else {
            let size = meta.len();
            report.items[index].size_bytes += size;
            report.total_bytes += size;
            report.file_count += 1;
            if largest.len() < 100 || largest.peek().is_some_and(|Reverse((min, _))| size > *min) {
                largest.push(Reverse((size, entry.path().to_string_lossy().into_owned())));
                if largest.len() > 100 { largest.pop(); }
            }
        }
    }
    report.largest = largest.into_sorted_vec().into_iter().map(|Reverse((size_bytes, path))| {
        ScannedItem { path, size_bytes, kind: ItemKind::File }
    }).collect();
    report.items.sort_unstable_by_key(|item| Reverse(item.size_bytes));
    report.omitted = report.items.len().saturating_sub(500);
    report.items.truncate(500);
    Ok(report)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn totals_nested_files_and_limits_results_without_modifying_files() {
        let root = std::env::temp_dir().join(format!("cleanarator-map-{}", std::process::id()));
        fs::create_dir(&root).unwrap();
        let sub = root.join("sub");
        fs::create_dir(&sub).unwrap();
        for i in 1..=101 { fs::write(sub.join(i.to_string()), vec![0; i]).unwrap(); }
        fs::write(root.join("file"), [0; 4]).unwrap();
        assert!(analyze(&root, || true).is_err());
        let report = analyze(&root, || false).unwrap();
        assert_eq!(report.items.len(), 2);
        assert_eq!(report.items[0].size_bytes, 5151);
        assert_eq!(report.total_bytes, 5155);
        assert_eq!(report.largest.len(), 100);
        assert_eq!(report.largest[0].size_bytes, 101);
        assert_eq!(fs::read_dir(sub).unwrap().count(), 101);
        fs::remove_dir_all(root).unwrap();
    }
}

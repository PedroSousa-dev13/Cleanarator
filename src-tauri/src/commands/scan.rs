use crate::core::scan::{scan_directory, ScannedItem, ScanError};
use std::path::Path;
use crate::core::disk::{self, Capacity, DiskReport};
use std::sync::atomic::{AtomicU64, Ordering};

#[tauri::command]
pub fn scan_items(path: String) -> Result<Vec<ScannedItem>, ScanError> {
    let trimmed = path.trim();
    if trimmed.is_empty() {
        return Err(ScanError::InvalidPath);
    }
    scan_directory(Path::new(trimmed))
}

static SCAN_ID: AtomicU64 = AtomicU64::new(0);

#[tauri::command]
pub fn disk_capacity() -> Result<Capacity, ScanError> {
    disk::system_capacity()
}

#[tauri::command]
pub fn cancel_disk_scan() {
    SCAN_ID.fetch_add(1, Ordering::Relaxed);
}

#[tauri::command]
pub async fn analyze_disk(path: String) -> Result<DiskReport, ScanError> {
    let id = SCAN_ID.fetch_add(1, Ordering::Relaxed) + 1;
    tauri::async_runtime::spawn_blocking(move || {
        disk::analyze(Path::new(&path), || SCAN_ID.load(Ordering::Relaxed) != id)
    }).await.map_err(|_| ScanError::Io)?
}

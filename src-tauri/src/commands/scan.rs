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

/// Analisa o disco/pasta (M4.1: paralelo + cache + MFT quando aplicável;
/// M4.3: agregação por tipo de ficheiro) e guarda um resumo para comparação
/// (M4.2) — best-effort, nunca falha a análise por não conseguir gravar.
#[tauri::command]
pub async fn analyze_disk(path: String) -> Result<DiskReport, ScanError> {
    let id = SCAN_ID.fetch_add(1, Ordering::Relaxed) + 1;
    let root = std::path::PathBuf::from(&path);
    let cache_dir = crate::core::scans::default_cache_dir().ok();
    tauri::async_runtime::spawn_blocking(move || {
        let report = disk::analyze_with(
            &root,
            || SCAN_ID.load(Ordering::Relaxed) != id,
            cache_dir.as_deref(),
        )?;
        let _ = crate::core::scans::record_scan(&root.to_string_lossy(), &report);
        Ok(report)
    })
    .await
    .map_err(|_| ScanError::Io)?
}

/// M4.2: resumos de varrimentos anteriores (mais recente primeiro).
#[tauri::command]
pub async fn list_disk_scans() -> Vec<crate::core::scans::DiskScanMeta> {
    tauri::async_runtime::spawn_blocking(|| {
        crate::core::scans::default_scans_dir()
            .map(|dir| crate::core::scans::list_summaries(&dir))
            .unwrap_or_default()
    })
    .await
    .unwrap_or_default()
}

/// M4.2: compara dois resumos de varrimento (o que cresceu/diminuiu).
#[tauri::command]
pub async fn compare_disk_scans(
    from_id: String,
    to_id: String,
) -> Result<crate::core::scans::DiskComparison, crate::core::scans::ScanCompareError> {
    tauri::async_runtime::spawn_blocking(move || {
        let dir = crate::core::scans::default_scans_dir()
            .map_err(|_| crate::core::scans::ScanCompareError::Io)?;
        crate::core::scans::compare_scans(&dir, &from_id, &to_id)
    })
    .await
    .map_err(|_| crate::core::scans::ScanCompareError::Io)?
}

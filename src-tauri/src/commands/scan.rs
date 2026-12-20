use crate::core::scan::{scan_directory, ScannedItem, ScanError};
use std::path::Path;

#[tauri::command]
pub fn scan_items(path: String) -> Result<Vec<ScannedItem>, ScanError> {
    let trimmed = path.trim();
    if trimmed.is_empty() {
        return Err(ScanError::InvalidPath);
    }
    scan_directory(Path::new(trimmed))
}
use crate::core::scan::{scan_directory, ScannedItem, ScanError};
use std::path::Path;
use crate::core::disk::{self, Capacity, DiskReport, ScanOrigin};
use std::sync::Mutex;
use crate::core::delete::DeleteItemResult;
use std::sync::atomic::{AtomicU64, Ordering};

#[tauri::command]
pub fn scan_items(path: String) -> Result<Vec<ScannedItem>, ScanError> {
    let trimmed = path.trim();
    if trimmed.is_empty() {
        return Err(ScanError::InvalidPath);
    }
    scan_directory(Path::new(trimmed))
}

/// Token da análise de disco atualmente ativa (0 = nenhuma). Cada análise
/// recebe do frontend um `scan_id` estritamente crescente; um «Cancelar»
/// atrasado só pode interromper a análise com o seu próprio token, nunca uma
/// análise mais recente iniciada depois.
static ACTIVE_SCAN_ID: AtomicU64 = AtomicU64::new(0);

// Só se substitui a última fotografia concluída depois de terminar o novo pedido.
static DISK_INDEX: Mutex<Option<(u64, disk::DiskIndex)>> = Mutex::new(None);

pub fn update_disk_index(results: &[DeleteItemResult]) {
    if let Ok(mut guard) = DISK_INDEX.lock()
        && let Some((_, index)) = guard.as_mut()
    {
        index.apply_results(results);
    }
}

#[tauri::command]
pub async fn open_disk_folder(path: String, scan_id: u64) -> Result<DiskReport, ScanError> {
    tauri::async_runtime::spawn_blocking(move || {
        let session = DISK_INDEX.lock().map_err(|_| ScanError::Io)?;
        let (id, index) = session.as_ref().ok_or(ScanError::NotFound)?;
        if *id != scan_id { return Err(ScanError::Cancelled); }
        index.open(Path::new(&path))
    }).await.map_err(|_| ScanError::Io)?
}

fn claim_scan(scan_id: u64) {
    // `fetch_max` garante que uma análise mais recente (token maior) prevalece
    // mesmo que dois IPC cheguem fora de ordem.
    ACTIVE_SCAN_ID.fetch_max(scan_id, Ordering::AcqRel);
}

fn cancel_scan(scan_id: u64) {
    // CAS: cancela apenas se o token ainda for o ativo.
    let _ = ACTIVE_SCAN_ID.compare_exchange(scan_id, 0, Ordering::AcqRel, Ordering::Acquire);
}

fn is_scan_cancelled(scan_id: u64) -> bool {
    ACTIVE_SCAN_ID.load(Ordering::Acquire) != scan_id
}

#[tauri::command]
pub fn disk_capacity() -> Result<Capacity, ScanError> {
    disk::system_capacity()
}

#[tauri::command]
pub fn cancel_disk_scan(scan_id: u64) {
    cancel_scan(scan_id);
}

/// Analisa o disco/pasta (M4.1: paralelo + cache + MFT quando aplicável;
/// M4.3: agregação por tipo de ficheiro) e guarda um resumo para comparação
/// (M4.2) — best-effort, nunca falha a análise por não conseguir gravar.
#[tauri::command]
pub async fn analyze_disk(path: String, scan_id: u64, indexed: Option<bool>) -> Result<DiskReport, ScanError> {
    claim_scan(scan_id);
    let root = std::path::PathBuf::from(&path);
    let cache_dir = crate::core::scans::default_cache_dir().ok();
    tauri::async_runtime::spawn_blocking(move || {
        if indexed.unwrap_or(false) {
            let (report, index) = disk::analyze_indexed(&root, || is_scan_cancelled(scan_id))?;
            {
                let mut session = DISK_INDEX.lock().map_err(|_| ScanError::Io)?;
                if is_scan_cancelled(scan_id) { return Err(ScanError::Cancelled); }
                *session = Some((scan_id, index));
            }
            let _ = crate::core::scans::record_scan(&root.to_string_lossy(), &report);
            return Ok(report);
        }
        let (report, origin) = disk::analyze_with_origin(
            &root,
            || is_scan_cancelled(scan_id),
            cache_dir.as_deref(),
        )?;
        // Drill-down 100% servido pela cache ancestral não cria um novo
        // resumo histórico de comparação (evita poluir `list_disk_scans`).
        if origin == ScanOrigin::Primary {
            let _ = crate::core::scans::record_scan(&root.to_string_lossy(), &report);
        }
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

#[cfg(test)]
mod tests {
    use super::{cancel_scan, claim_scan, is_scan_cancelled};

    #[test]
    fn stale_cancel_never_aborts_a_newer_disk_scan() {
        // Tokens altos e exclusivos deste teste (estado global da process).
        claim_scan(900_001);
        assert!(!is_scan_cancelled(900_001));

        // Cancelamento de uma análise já terminada não afeta a atual.
        cancel_scan(900_000);
        assert!(!is_scan_cancelled(900_001));

        // Nova análise substitui a anterior.
        claim_scan(900_002);
        assert!(is_scan_cancelled(900_001));
        assert!(!is_scan_cancelled(900_002));

        // O «Cancelar» atrasado da análise antiga chega depois da nova começar.
        cancel_scan(900_001);
        assert!(!is_scan_cancelled(900_002), "cancel atrasado abortou análise nova");

        // IPC da análise antiga chega fora de ordem depois da nova.
        claim_scan(900_001);
        assert!(!is_scan_cancelled(900_002));

        // Cancelamento legítimo da análise ativa.
        cancel_scan(900_002);
        assert!(is_scan_cancelled(900_002));

        // Nova análise depois de um cancelamento volta a correr.
        claim_scan(900_003);
        assert!(!is_scan_cancelled(900_003));
    }
}

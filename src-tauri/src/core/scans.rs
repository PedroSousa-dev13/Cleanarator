// M4.2 — Resumos de varrimento e comparação entre scans.
//
// Cada `analyze_disk` bem-sucedido grava um resumo em
// `%LOCALAPPDATA%\Cleanarator\Scans\<id>.json` (retenção 20 / 90 dias) com os
// totais por pasta de topo e os maiores ficheiros. `compare_scans` mostra o
// que cresceu (ou diminuiu) entre dois resumos do mesmo volume/pasta.
// A cache incremental do M4.1a vive na subpasta `Scans\Cache\` (nunca é
// apagada pela retenção dos resumos).

use crate::core::disk::{DiskReport, ScanBackend};
use crate::core::scan::ScannedItem;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

pub const SCAN_SUMMARY_VERSION: u32 = 1;
pub const SCAN_RETENTION_COUNT: usize = 20;
pub const SCAN_RETENTION_DAYS: u64 = 90;

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct ScanSummary {
    pub version: u32,
    pub id: String,
    pub root: String,
    pub scanned_at_ms: u64,
    pub backend: ScanBackend,
    pub total_bytes: u64,
    pub file_count: u64,
    /// Itens de topo (pastas/ficheiros diretos) com totais recursivos.
    pub folders: Vec<ScannedItem>,
    /// Maiores ficheiros (até 100) para comparar crescimentos.
    pub largest: Vec<ScannedItem>,
}

#[derive(Serialize, Clone, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct DiskScanMeta {
    pub id: String,
    pub root: String,
    pub scanned_at_ms: u64,
    pub total_bytes: u64,
    pub file_count: u64,
    pub backend: ScanBackend,
}

#[derive(Serialize, Clone, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct FolderDelta {
    pub path: String,
    pub from_bytes: u64,
    pub to_bytes: u64,
    pub delta_bytes: i64,
}

#[derive(Serialize, Clone, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct FileDelta {
    pub path: String,
    pub from_bytes: u64,
    pub to_bytes: u64,
    pub delta_bytes: i64,
}

#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct DiskComparison {
    pub root: String,
    pub from: DiskScanMeta,
    pub to: DiskScanMeta,
    pub total_delta_bytes: i64,
    pub file_count_delta: i64,
    /// Pastas/itens de topo que mudaram, ordenadas pelo valor absoluto da diferença.
    pub folders: Vec<FolderDelta>,
    /// Ficheiros que cresceram (ou apareceram), do maior crescimento para baixo.
    pub grown_files: Vec<FileDelta>,
}

#[derive(Serialize, Clone, Copy, PartialEq, Eq, Debug)]
#[serde(tag = "code", rename_all = "camelCase")]
pub enum ScanCompareError {
    ScanNotFound,
    Io,
}

pub fn default_scans_dir() -> io::Result<PathBuf> {
    let local = std::env::var_os("LOCALAPPDATA")
        .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "LOCALAPPDATA missing"))?;
    Ok(PathBuf::from(local).join(r"Cleanarator\Scans"))
}

/// Subpasta da cache incremental (M4.1a) — nunca apagada pela retenção.
pub fn default_cache_dir() -> io::Result<PathBuf> {
    Ok(default_scans_dir()?.join("Cache"))
}

pub fn new_scan_id() -> String {
    static COUNTER: AtomicU64 = AtomicU64::new(0);
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let count = COUNTER.fetch_add(1, Ordering::Relaxed) as u128;
    let pid = std::process::id() as u128;
    format!("{:032x}", (nanos << 32) ^ (pid << 16) ^ count)
}

pub fn is_valid_scan_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 64
        && id.bytes().all(|b| b.is_ascii_hexdigit() || b == b'-')
}

pub fn summary_from_report(root: &str, report: &DiskReport, scanned_at_ms: u64) -> ScanSummary {
    ScanSummary {
        version: SCAN_SUMMARY_VERSION,
        id: new_scan_id(),
        root: root.to_string(),
        scanned_at_ms,
        backend: report.backend(),
        total_bytes: report.total_bytes(),
        file_count: report.file_count(),
        folders: report.items().to_vec(),
        largest: report.largest().to_vec(),
    }
}

pub fn save_summary(dir: &Path, summary: &ScanSummary) -> io::Result<PathBuf> {
    if !is_valid_scan_id(&summary.id) {
        return Err(io::Error::new(io::ErrorKind::InvalidInput, "invalid scan id"));
    }
    fs::create_dir_all(dir)?;
    let target = dir.join(format!("{}.json", summary.id));
    let bytes = serde_json::to_vec(summary).map_err(io::Error::other)?;
    crate::core::atomic_write::write_atomic(&target, &bytes)?;
    Ok(target)
}

pub fn load_summary(path: &Path) -> io::Result<ScanSummary> {
    crate::core::scan::plain_metadata(path)?;
    let bytes = fs::read(path)?;
    let summary: ScanSummary = serde_json::from_slice(&bytes)
        .map_err(|_| io::Error::new(io::ErrorKind::InvalidData, "invalid scan summary"))?;
    if summary.version != SCAN_SUMMARY_VERSION {
        return Err(io::Error::new(io::ErrorKind::InvalidData, "unsupported scan summary"));
    }
    Ok(summary)
}

pub fn load_summary_by_id(dir: &Path, id: &str) -> io::Result<ScanSummary> {
    if !is_valid_scan_id(id) {
        return Err(io::Error::new(io::ErrorKind::InvalidInput, "invalid scan id"));
    }
    load_summary(&dir.join(format!("{id}.json")))
}

/// Remove resumos fora da retenção (20 mais recentes / 90 dias). Só toca em
/// `*.json` diretamente na pasta (a subpasta `Cache` não é afetada).
pub fn prune_summaries(dir: &Path, now_ms: u64) -> usize {
    crate::core::snapshot::prune_json_files(
        dir,
        SCAN_RETENTION_COUNT,
        SCAN_RETENTION_DAYS,
        now_ms,
    )
}

/// Grava o resumo de um varrimento bem-sucedido (best-effort no chamador).
pub fn record_scan(root: &str, report: &DiskReport) -> io::Result<ScanSummary> {
    let dir = default_scans_dir()?;
    let summary = summary_from_report(root, report, now_ms());
    save_summary(&dir, &summary)?;
    let _ = prune_summaries(&dir, now_ms());
    Ok(summary)
}

#[cfg(test)]
pub fn record_scan_in(
    dir: &Path,
    root: &str,
    report: &DiskReport,
    scanned_at_ms: u64,
) -> io::Result<ScanSummary> {
    let summary = summary_from_report(root, report, scanned_at_ms);
    save_summary(dir, &summary)?;
    let _ = prune_summaries(dir, scanned_at_ms);
    Ok(summary)
}

fn meta(summary: &ScanSummary) -> DiskScanMeta {
    DiskScanMeta {
        id: summary.id.clone(),
        root: summary.root.clone(),
        scanned_at_ms: summary.scanned_at_ms,
        total_bytes: summary.total_bytes,
        file_count: summary.file_count,
        backend: summary.backend,
    }
}

/// Lista os resumos guardados, do mais recente para o mais antigo.
pub fn list_summaries(dir: &Path) -> Vec<DiskScanMeta> {
    let Ok(entries) = fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut metas: Vec<DiskScanMeta> = entries
        .flatten()
        .filter_map(|entry| {
            let name = entry.file_name().to_string_lossy().into_owned();
            if !name.ends_with(".json") || name.starts_with('.') {
                return None;
            }
            load_summary(&entry.path()).ok().map(|summary| meta(&summary))
        })
        .collect();
    metas.sort_by(|a, b| {
        b.scanned_at_ms
            .cmp(&a.scanned_at_ms)
            .then_with(|| b.id.cmp(&a.id))
    });
    metas
}

fn delta(from: u64, to: u64) -> i64 {
    (to as i128 - from as i128) as i64
}

/// Compara dois resumos (puro, testável): o que cresceu/diminuiu.
pub fn compare_summaries(from: &ScanSummary, to: &ScanSummary) -> DiskComparison {
    let mut folder_map: HashMap<String, (String, u64, u64)> = HashMap::new();
    for item in &from.folders {
        let key = item.path.to_ascii_lowercase();
        let entry = folder_map.entry(key).or_insert((item.path.clone(), 0, 0));
        entry.1 = item.size_bytes;
    }
    for item in &to.folders {
        let key = item.path.to_ascii_lowercase();
        let entry = folder_map.entry(key).or_insert((item.path.clone(), 0, 0));
        entry.2 = item.size_bytes;
    }
    let mut folders: Vec<FolderDelta> = folder_map
        .into_values()
        .filter_map(|(path, from_bytes, to_bytes)| {
            let delta_bytes = delta(from_bytes, to_bytes);
            (delta_bytes != 0).then_some(FolderDelta {
                path,
                from_bytes,
                to_bytes,
                delta_bytes,
            })
        })
        .collect();
    folders.sort_by(|a, b| {
        b.delta_bytes
            .abs()
            .cmp(&a.delta_bytes.abs())
            .then_with(|| a.path.cmp(&b.path))
    });
    folders.truncate(200);

    let mut file_map: HashMap<String, (String, u64, u64)> = HashMap::new();
    for item in &from.largest {
        let key = item.path.to_ascii_lowercase();
        let entry = file_map.entry(key).or_insert((item.path.clone(), 0, 0));
        entry.1 = item.size_bytes;
    }
    for item in &to.largest {
        let key = item.path.to_ascii_lowercase();
        let entry = file_map.entry(key).or_insert((item.path.clone(), 0, 0));
        entry.2 = item.size_bytes;
    }
    let mut grown_files: Vec<FileDelta> = file_map
        .into_values()
        .filter_map(|(path, from_bytes, to_bytes)| {
            let delta_bytes = delta(from_bytes, to_bytes);
            (delta_bytes > 0).then_some(FileDelta {
                path,
                from_bytes,
                to_bytes,
                delta_bytes,
            })
        })
        .collect();
    grown_files.sort_by(|a, b| {
        b.delta_bytes
            .cmp(&a.delta_bytes)
            .then_with(|| a.path.cmp(&b.path))
    });
    grown_files.truncate(50);

    DiskComparison {
        root: to.root.clone(),
        from: meta(from),
        to: meta(to),
        total_delta_bytes: delta(from.total_bytes, to.total_bytes),
        file_count_delta: delta(from.file_count, to.file_count),
        folders,
        grown_files,
    }
}

pub fn compare_scans(
    dir: &Path,
    from_id: &str,
    to_id: &str,
) -> Result<DiskComparison, ScanCompareError> {
    let load = |id: &str| {
        load_summary_by_id(dir, id).map_err(|err| {
            if err.kind() == io::ErrorKind::NotFound || err.kind() == io::ErrorKind::InvalidInput {
                ScanCompareError::ScanNotFound
            } else {
                ScanCompareError::Io
            }
        })
    };
    let from = load(from_id)?;
    let to = load(to_id)?;
    Ok(compare_summaries(&from, &to))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    fn tmp(name: &str) -> PathBuf {
        static N: AtomicU64 = AtomicU64::new(0);
        let n = N.fetch_add(1, Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!(
            "cleanarator-scans-{name}-{}-{n}",
            std::process::id()
        ));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn write(path: &Path, bytes: usize) {
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, vec![0u8; bytes]).unwrap();
    }

    #[test]
    fn records_scans_and_compares_growth_between_two_runs() {
        let root = tmp("root");
        let scans_dir = tmp("scans");
        write(&root.join("docs").join("a.pdf"), 100);
        write(&root.join("media").join("clip.mp4"), 200);
        let first_report = crate::core::disk::analyze(&root, || false).unwrap();
        let first = record_scan_in(&scans_dir, &root.to_string_lossy(), &first_report, 1_000).unwrap();
        assert_eq!(first.total_bytes, 300);
        assert_eq!(first.folders.len(), 2);

        // Segundo varrimento: docs cresce, media diminui, aparece novo ficheiro.
        write(&root.join("docs").join("a.pdf"), 400);
        fs::remove_file(root.join("media").join("clip.mp4")).unwrap();
        write(&root.join("media").join("small.mp4"), 50);
        write(&root.join("docs").join("new.docx"), 70);
        let second_report = crate::core::disk::analyze(&root, || false).unwrap();
        let second =
            record_scan_in(&scans_dir, &root.to_string_lossy(), &second_report, 2_000).unwrap();

        let metas = list_summaries(&scans_dir);
        assert_eq!(metas.len(), 2);
        assert_eq!(metas[0].id, second.id, "mais recente primeiro");

        let comparison = compare_scans(&scans_dir, &first.id, &second.id).unwrap();
        assert_eq!(comparison.total_delta_bytes, (400 + 50 + 70) as i64 - 300);
        assert_eq!(comparison.root, root.to_string_lossy());
        let folder = |name: &str| {
            comparison
                .folders
                .iter()
                .find(|f| f.path.ends_with(name))
                .cloned()
                .unwrap()
        };
        assert_eq!(folder("docs").from_bytes, 100);
        assert_eq!(folder("docs").to_bytes, 470);
        assert_eq!(folder("docs").delta_bytes, 370);
        assert_eq!(folder("media").delta_bytes, -150);
        // Ficheiros que cresceram: a.pdf (+300) e os novos.
        assert!(comparison
            .grown_files
            .iter()
            .any(|f| f.path.ends_with("a.pdf") && f.delta_bytes == 300 && f.from_bytes == 100));
        assert!(comparison
            .grown_files
            .iter()
            .all(|f| f.delta_bytes > 0));
        assert!(comparison
            .grown_files
            .iter()
            .any(|f| f.path.ends_with("new.docx") && f.from_bytes == 0));

        // Comparação inversa: deltas invertidos (o ficheiro removido aparece
        // como "cresceu" de 0 para o tamanho que tinha antes).
        let reverse = compare_scans(&scans_dir, &second.id, &first.id).unwrap();
        assert_eq!(reverse.total_delta_bytes, -comparison.total_delta_bytes);
        assert!(reverse
            .grown_files
            .iter()
            .any(|f| f.path.ends_with("clip.mp4") && f.from_bytes == 0 && f.to_bytes == 200));
        assert!(!reverse.grown_files.iter().any(|f| f.path.ends_with("a.pdf")));

        // IDs inexistentes → erro tipado.
        assert_eq!(
            compare_scans(&scans_dir, "deadbeef", &second.id).unwrap_err(),
            ScanCompareError::ScanNotFound
        );
        assert_eq!(
            compare_scans(&scans_dir, "../fora", &second.id).unwrap_err(),
            ScanCompareError::ScanNotFound
        );

        fs::remove_dir_all(&root).ok();
        fs::remove_dir_all(&scans_dir).ok();
    }

    #[test]
    fn retention_keeps_newest_twenty_and_ignores_cache_subdir() {
        let dir = tmp("retention");
        let cache = dir.join("Cache");
        fs::create_dir_all(&cache).unwrap();
        let mut ids = Vec::new();
        for i in 0..22u32 {
            let summary = ScanSummary {
                version: SCAN_SUMMARY_VERSION,
                id: format!("{i:032x}"),
                root: r"C:/".into(),
                scanned_at_ms: 1_000 + u64::from(i) * 1_000,
                backend: ScanBackend::Walk,
                total_bytes: u64::from(i),
                file_count: 0,
                folders: vec![],
                largest: vec![],
            };
            let saved = save_summary(&dir, &summary).unwrap();
            let file = fs::File::options().write(true).open(&saved).unwrap();
            let age = Duration::from_secs(60 * 60 * (u64::from(i) + 1));
            file.set_times(fs::FileTimes::new().set_modified(SystemTime::now() - age))
                .unwrap();
            ids.push(saved);
        }
        // Ficheiro na subpasta Cache nunca é apagado pela retenção.
        fs::write(cache.join("cache-abc.json"), b"{}").unwrap();
        let removed = prune_summaries(&dir, now_ms());
        assert_eq!(removed, 2);
        assert!(cache.join("cache-abc.json").exists());
        assert!(ids[0].exists() && ids[19].exists());
        assert!(!ids[20].exists() && !ids[21].exists());
        fs::remove_dir_all(&dir).ok();
    }
}

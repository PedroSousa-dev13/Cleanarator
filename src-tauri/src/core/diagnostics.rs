// M0.5 — Diagnóstico exportável e log append-only de operações.
//
// - Log em `%LOCALAPPDATA%\Cleanarator\logs\<ano-mês>.jsonl` (`YYYY-MM.jsonl`),
//   append-only, rotação a 30 dias. Cada linha regista contagens, bytes e mapa
//   de `DeleteReason` tipado — SEM caminhos pessoais nem conteúdos de ficheiros
//   (privacidade por omissão; falhas nunca são silenciadas mas não vazam dados).
// - Falha ao escrever log NUNCA faz falhar a operação principal de limpeza.
// - Exportação: ZIP (método STORE, sem compressão, CRC-32 IEEE em Rust puro —
//   zero crates novas) com `diagnostico.json` (versão da app, build do Windows
//   lido só-leitura do registo) e os ficheiros `.jsonl` válidos de `logs/`.

use crate::core::atomic_write::write_atomic;
use crate::core::delete::{DeleteItemResult, DeleteMode, DeleteStatus};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fs::{self, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

pub const LOG_RETENTION_DAYS: u64 = 30;
const SECONDS_PER_DAY: u64 = 86_400;
const MANIFEST_FILENAME: &str = "diagnostico.json";

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct LogEntry {
    pub timestamp: String,
    pub event: String,
    pub mode: String,
    pub total: usize,
    pub deleted: usize,
    pub recycled: usize,
    pub simulated: usize,
    pub failed: usize,
    pub freed_bytes: u64,
    pub recycled_bytes: u64,
    pub simulated_bytes: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub warning: Option<String>,
    pub reason_counts: BTreeMap<String, usize>,
    #[serde(default)]
    pub failure_counts: BTreeMap<String, usize>,
}

#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct WindowsBuildInfo {
    pub product_name: String,
    pub current_build: String,
    pub display_version: String,
}

#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct DiagnosticManifest {
    pub app_name: String,
    pub version: String,
    pub exported_at: String,
    pub windows: WindowsBuildInfo,
    pub log_files: Vec<String>,
}

#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct DiagnosticExportInfo {
    pub path: String,
    pub file_count: usize,
    pub total_bytes: u64,
}

#[derive(Serialize, Clone, Copy, PartialEq, Eq, Debug)]
#[serde(tag = "code", rename_all = "camelCase")]
pub enum DiagnosticsError {
    InvalidPath,
    Io,
}

pub fn logs_dir() -> Option<PathBuf> {
    std::env::var_os("LOCALAPPDATA")
        .filter(|v| !v.is_empty())
        .map(|base| PathBuf::from(base).join(r"Cleanarator\logs"))
}

pub fn epoch_ms_now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

// Algoritmo civil (Howard Hinnant) a partir de dias desde 1970-01-01 UTC.
fn civil_from_days(days_since_epoch: i64) -> (i64, u32, u32) {
    let z = days_since_epoch + 719_468;
    let era = (if z >= 0 { z } else { z - 146_096 }) / 146_097;
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    (if m <= 2 { y + 1 } else { y }, m as u32, d as u32)
}

fn ymd_hms(ms: u64) -> (i64, u32, u32, u32, u32, u32) {
    let secs = ms / 1000;
    let days = (secs / SECONDS_PER_DAY) as i64;
    let day_secs = secs % SECONDS_PER_DAY;
    let (y, m, d) = civil_from_days(days);
    (
        y,
        m,
        d,
        (day_secs / 3600) as u32,
        ((day_secs % 3600) / 60) as u32,
        (day_secs % 60) as u32,
    )
}

pub fn iso_utc_from_ms(ms: u64) -> String {
    let (y, m, d, hh, mm, ss) = ymd_hms(ms);
    format!("{y:04}-{m:02}-{d:02}T{hh:02}:{mm:02}:{ss:02}Z")
}

pub fn monthly_log_filename(ms: u64) -> String {
    let (y, m, _, _, _, _) = ymd_hms(ms);
    format!("{y:04}-{m:02}.jsonl")
}

fn is_monthly_log_filename(name: &str) -> bool {
    let bytes = name.as_bytes();
    if bytes.len() != 13 || !name.ends_with(".jsonl") {
        return false;
    }
    let digits_ok = bytes[0..4].iter().all(|b| b.is_ascii_digit())
        && bytes[5..7].iter().all(|b| b.is_ascii_digit());
    let month = name[5..7].parse::<u32>().unwrap_or(0);
    digits_ok && bytes[4] == b'-' && (1..=12).contains(&month)
}

fn mode_label(mode: DeleteMode) -> &'static str {
    match mode {
        DeleteMode::Recycle => "recycle",
        DeleteMode::Permanent => "permanent",
        DeleteMode::Simulate => "simulate",
    }
}

pub fn summarize_for_log(
    event: &str,
    mode: DeleteMode,
    results: &[DeleteItemResult],
    warning: Option<String>,
    now_ms: u64,
) -> LogEntry {
    let mut entry = LogEntry {
        timestamp: iso_utc_from_ms(now_ms),
        event: event.to_string(),
        mode: mode_label(mode).to_string(),
        total: results.len(),
        deleted: 0,
        recycled: 0,
        simulated: 0,
        failed: 0,
        freed_bytes: 0,
        recycled_bytes: 0,
        simulated_bytes: 0,
        warning,
        reason_counts: BTreeMap::new(),
        failure_counts: BTreeMap::new(),
    };
    for r in results {
        match r.status {
            DeleteStatus::Deleted => {
                entry.deleted += 1;
                entry.freed_bytes += r.freed_bytes;
            }
            DeleteStatus::Recycled => {
                entry.recycled += 1;
                entry.recycled_bytes += r.size_bytes;
            }
            DeleteStatus::Simulated => {
                entry.simulated += 1;
                entry.simulated_bytes += r.size_bytes;
            }
            status => {
                entry.failed += 1;
                if let Ok(serde_json::Value::String(key)) = serde_json::to_value(status) {
                    *entry.failure_counts.entry(key).or_insert(0) += 1;
                }
            }
        }
        if let Some(reason) = r.reason {
            if let Ok(serde_json::Value::String(key)) = serde_json::to_value(reason) {
                *entry.reason_counts.entry(key).or_insert(0) += 1;
            }
        }
    }
    entry
}

pub fn append_log_to(logs_dir: &Path, entry: &LogEntry, now_ms: u64) -> io::Result<PathBuf> {
    if !logs_dir.is_absolute() {
        return Err(io::Error::new(io::ErrorKind::InvalidInput, "logs dir must be absolute"));
    }
    fs::create_dir_all(logs_dir)?;
    rotate_logs_to(logs_dir, now_ms);
    let path = logs_dir.join(monthly_log_filename(now_ms));
    let mut line = serde_json::to_vec(entry).map_err(io::Error::other)?;
    line.push(b'\n');
    let mut file = OpenOptions::new().create(true).append(true).open(&path)?;
    file.write_all(&line)?;
    Ok(path)
}

/// Rotação a 30 dias: só remove `*.jsonl` com `modified` mais antigo que 30
/// dias. Ignora outros ficheiros, datas futuras e erros de leitura/remoção.
pub fn rotate_logs_to(logs_dir: &Path, now_ms: u64) {
    let now_sys = UNIX_EPOCH + Duration::from_millis(now_ms);
    let max_age = Duration::from_secs(LOG_RETENTION_DAYS * SECONDS_PER_DAY);
    let Ok(entries) = fs::read_dir(logs_dir) else { return };
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        if !name.ends_with(".jsonl") {
            continue;
        }
        let age = entry
            .metadata()
            .and_then(|m| m.modified())
            .ok()
            .and_then(|m| now_sys.duration_since(m).ok());
        if age.is_some_and(|a| a > max_age) {
            let _ = fs::remove_file(entry.path());
        }
    }
}

/// Log best-effort para operações reais: nunca devolve erro nem faz panic.
pub fn log_operation_best_effort(
    event: &str,
    mode: DeleteMode,
    results: &[DeleteItemResult],
    warning: Option<String>,
) {
    if let Some(dir) = logs_dir() {
        let now = epoch_ms_now();
        let entry = summarize_for_log(event, mode, results, warning, now);
        let _ = append_log_to(&dir, &entry, now);
    }
}

pub fn windows_build_info() -> WindowsBuildInfo {
    use winreg::RegKey;
    use winreg::enums::HKEY_LOCAL_MACHINE;

    let read_values = || -> Option<(String, String, String)> {
        let key = RegKey::predef(HKEY_LOCAL_MACHINE)
            .open_subkey(r"SOFTWARE\Microsoft\Windows NT\CurrentVersion")
            .ok()?;
        let product: String = key.get_value("ProductName").unwrap_or_default();
        let build: String = key.get_value("CurrentBuild").or_else(|_| key.get_value("CurrentBuildNumber")).unwrap_or_default();
        let ubr: u32 = key.get_value("UBR").unwrap_or(0);
        let current_build = if ubr > 0 { format!("{build}.{ubr}") } else { build };
        let display: String = key.get_value("DisplayVersion").unwrap_or_default();
        Some((product, current_build, display))
    };

    let (product_name, current_build, display_version) =
        read_values().unwrap_or_else(|| (String::new(), String::new(), String::new()));
    WindowsBuildInfo { product_name, current_build, display_version }
}

pub fn export_diagnostics(
    path: &str,
) -> Result<DiagnosticExportInfo, DiagnosticsError> {
    let trimmed = path.trim();
    if trimmed.is_empty() || !Path::new(trimmed).is_absolute() {
        return Err(DiagnosticsError::InvalidPath);
    }
    let dir = logs_dir().ok_or(DiagnosticsError::Io)?;
    export_diagnostics_to(&dir, Path::new(trimmed), epoch_ms_now(), &windows_build_info())
        .map_err(|_| DiagnosticsError::Io)
}

pub fn export_diagnostics_to(
    logs_dir: &Path,
    zip_path: &Path,
    now_ms: u64,
    windows: &WindowsBuildInfo,
) -> io::Result<DiagnosticExportInfo> {
    if !zip_path.is_absolute() || zip_path.file_name().is_none() {
        return Err(io::Error::new(io::ErrorKind::InvalidInput, "invalid zip destination"));
    }

    let mut log_files: Vec<(String, Vec<u8>)> = Vec::new();
    if let Ok(entries) = fs::read_dir(logs_dir) {
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().into_owned();
            if !is_monthly_log_filename(&name) {
                continue;
            }
            if let Ok(data) = fs::read(entry.path()) {
                log_files.push((name, data));
            }
        }
    }
    log_files.sort_by(|a, b| a.0.cmp(&b.0));

    let log_names: Vec<String> = log_files.iter().map(|(name, _)| name.clone()).collect();
    let manifest = DiagnosticManifest {
        app_name: "Cleanarator".to_string(),
        version: env!("CARGO_PKG_VERSION").to_string(),
        exported_at: iso_utc_from_ms(now_ms),
        windows: windows.clone(),
        log_files: log_names,
    };
    let manifest_bytes = serde_json::to_vec_pretty(&manifest).map_err(io::Error::other)?;

    let mut entries: Vec<(String, Vec<u8>)> = Vec::with_capacity(log_files.len() + 1);
    entries.push((MANIFEST_FILENAME.to_string(), manifest_bytes));
    for (name, data) in log_files {
        entries.push((format!("logs/{name}"), data));
    }

    let zip_bytes = build_store_zip(&entries)?;
    write_atomic(zip_path, &zip_bytes)?;
    Ok(DiagnosticExportInfo {
        path: zip_path.to_string_lossy().into_owned(),
        file_count: entries.len(),
        total_bytes: zip_bytes.len() as u64,
    })
}

// ---------- ZIP STORE (método 0, sem compressão, sem crates externas) ----------

fn crc32(data: &[u8]) -> u32 {
    let mut crc: u32 = 0xFFFF_FFFF;
    for &byte in data {
        crc ^= byte as u32;
        for _ in 0..8 {
            let mask = (crc & 1).wrapping_neg();
            crc = (crc >> 1) ^ (0xEDB8_8320 & mask);
        }
    }
    !crc
}

fn push_u16(buf: &mut Vec<u8>, value: u16) {
    buf.extend_from_slice(&value.to_le_bytes());
}

fn push_u32(buf: &mut Vec<u8>, value: u32) {
    buf.extend_from_slice(&value.to_le_bytes());
}

fn build_store_zip(files: &[(String, Vec<u8>)]) -> io::Result<Vec<u8>> {
    if files.len() > u16::MAX as usize {
        return Err(io::Error::new(io::ErrorKind::InvalidInput, "too many zip entries"));
    }
    struct Written {
        name: Vec<u8>,
        crc: u32,
        size: u32,
        offset: u32,
    }
    const DOS_TIME: u16 = 0;
    const DOS_DATE: u16 = 0x21; // 1980-01-01 (determinístico e válido)
    const UTF8_FLAG: u16 = 0x0800;

    let mut out: Vec<u8> = Vec::new();
    let mut written: Vec<Written> = Vec::with_capacity(files.len());

    for (name, data) in files {
        let name_bytes = name.as_bytes();
        if name_bytes.is_empty() || name_bytes.len() > u16::MAX as usize || data.len() > (u32::MAX / 2) as usize {
            return Err(io::Error::new(io::ErrorKind::InvalidInput, "entry too large or bad name"));
        }
        let offset = u32::try_from(out.len()).map_err(io::Error::other)?;
        let crc = crc32(data);
        let size = data.len() as u32;

        push_u32(&mut out, 0x0403_4b50); // local file header
        push_u16(&mut out, 20); // version needed
        push_u16(&mut out, UTF8_FLAG);
        push_u16(&mut out, 0); // STORE
        push_u16(&mut out, DOS_TIME);
        push_u16(&mut out, DOS_DATE);
        push_u32(&mut out, crc);
        push_u32(&mut out, size);
        push_u32(&mut out, size);
        push_u16(&mut out, name_bytes.len() as u16);
        push_u16(&mut out, 0); // extra len
        out.extend_from_slice(name_bytes);
        out.extend_from_slice(data);

        written.push(Written { name: name_bytes.to_vec(), crc, size, offset });
    }

    let cd_offset = u32::try_from(out.len()).map_err(io::Error::other)?;
    for w in &written {
        push_u32(&mut out, 0x0201_4b50); // central directory header
        push_u16(&mut out, 20); // version made by
        push_u16(&mut out, 20); // version needed
        push_u16(&mut out, UTF8_FLAG);
        push_u16(&mut out, 0); // STORE
        push_u16(&mut out, DOS_TIME);
        push_u16(&mut out, DOS_DATE);
        push_u32(&mut out, w.crc);
        push_u32(&mut out, w.size);
        push_u32(&mut out, w.size);
        push_u16(&mut out, w.name.len() as u16);
        push_u16(&mut out, 0); // extra
        push_u16(&mut out, 0); // comment
        push_u16(&mut out, 0); // disk start
        push_u16(&mut out, 0); // internal attrs
        push_u32(&mut out, 0); // external attrs
        push_u32(&mut out, w.offset);
        out.extend_from_slice(&w.name);
    }
    let cd_size = u32::try_from(out.len())
        .ok()
        .and_then(|end| end.checked_sub(cd_offset))
        .ok_or_else(|| io::Error::other("zip too large"))?;

    push_u32(&mut out, 0x0605_4b50); // EOCD
    push_u16(&mut out, 0);
    push_u16(&mut out, 0);
    push_u16(&mut out, written.len() as u16);
    push_u16(&mut out, written.len() as u16);
    push_u32(&mut out, cd_size);
    push_u32(&mut out, cd_offset);
    push_u16(&mut out, 0);

    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::delete::{DeleteReason, make_result};

    fn tmp(name: &str) -> PathBuf {
        static N: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        let n = N.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!("cleanarator-diag-{name}-{}-{n}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    // epoch calculado externamente (date -u -d "2026-12-27 10:05:30" +%s = 1798365930).
    const T_DEC: u64 = 1_798_365_930_000;
    // date -u -d "2026-11-20 08:00:00" +%s = 1795161600
    const T_NOV: u64 = 1_795_161_600_000;

    #[test]
    fn utc_date_and_month_filenames_match_calendar() {
        assert_eq!(monthly_log_filename(T_DEC), "2026-12.jsonl");
        assert_eq!(iso_utc_from_ms(T_DEC), "2026-12-27T10:05:30Z");
        assert_eq!(monthly_log_filename(T_NOV), "2026-11.jsonl");
        assert_eq!(iso_utc_from_ms(T_NOV), "2026-11-20T08:00:00Z");
        // Epoch zero = 1970-01-01T00:00:00Z.
        assert_eq!(iso_utc_from_ms(0), "1970-01-01T00:00:00Z");
        assert!(is_monthly_log_filename("2026-12.jsonl"));
        assert!(!is_monthly_log_filename("2026-13.jsonl"), "mês 13 inválido");
        assert!(!is_monthly_log_filename("2026-12.jsonl.tmp"));
        assert!(!is_monthly_log_filename("secrets.reg"));
    }

    #[test]
    fn log_append_is_append_only_and_summarizes_typed_reasons_without_paths() {
        let dir = tmp("append");
        let results = vec![
            make_result(r"C:\Privado\Apagado.txt", DeleteStatus::Deleted, 100, 100, None, None),
            make_result(r"C:\Privado\Movido.txt", DeleteStatus::Recycled, 0, 200, None, None),
            make_result(
                r"C:\Privado\Fallback.txt",
                DeleteStatus::Deleted,
                50,
                50,
                Some(DeleteReason::RecycleFallbackUnavailable),
                None,
            ),
            make_result(r"C:\Privado\Excluido.txt", DeleteStatus::Protected, 0, 300, Some(DeleteReason::ExcludedByUser), None),
            make_result(r"C:\Privado\Sim.txt", DeleteStatus::Simulated, 0, 70, None, None),
        ];
        let e1 = summarize_for_log("cleanup", DeleteMode::Recycle, &results, None, T_DEC);
        let p1 = append_log_to(&dir, &e1, T_DEC).unwrap();
        assert_eq!(p1.file_name().unwrap(), "2026-12.jsonl");
        let e2 = summarize_for_log("elevatedCleanup", DeleteMode::Recycle, &results, Some("uacDeclined".into()), T_DEC + 1000);
        append_log_to(&dir, &e2, T_DEC + 1000).unwrap();

        let content = fs::read_to_string(&p1).unwrap();
        let lines: Vec<&str> = content.lines().collect();
        assert_eq!(lines.len(), 2, "append-only acumula linhas no mesmo mês");
        let first: serde_json::Value = serde_json::from_str(lines[0]).unwrap();
        assert_eq!(first["deleted"], 2);
        assert_eq!(first["recycled"], 1);
        assert_eq!(first["simulated"], 1);
        assert_eq!(first["failed"], 1);
        assert_eq!(first["failureCounts"]["protected"], 1);
        assert_eq!(first["freedBytes"], 150, "reciclado não soma a libertado");
        assert_eq!(first["recycledBytes"], 200);
        assert_eq!(first["simulatedBytes"], 70);
        assert_eq!(first["reasonCounts"]["recycleFallbackUnavailable"], 1);
        assert_eq!(first["reasonCounts"]["excludedByUser"], 1);
        assert!(!content.contains("Privado"), "log não contém caminhos pessoais");

        // Pasta inexistente/impossível não rebenta (log best-effort devolve Err).
        let bad = tmp("bad-dir").join("file-as-dir");
        fs::write(&bad, b"file").unwrap();
        assert!(append_log_to(&bad, &e1, T_DEC).is_err());
        fs::remove_dir_all(&dir).ok();
        fs::remove_dir_all(bad.parent().unwrap()).ok();
    }

    #[test]
    fn rotation_removes_only_jsonl_older_than_30_days() {
        let dir = tmp("rotation");
        let old_log = dir.join("2026-11.jsonl");
        let recent_log = dir.join("2026-12.jsonl");
        let keep_txt = dir.join("notas.txt");
        fs::write(&old_log, b"{}\n").unwrap();
        fs::write(&recent_log, b"{}\n").unwrap();
        fs::write(&keep_txt, b"keep").unwrap();

        let now_sys = UNIX_EPOCH + Duration::from_millis(T_DEC);
        let old_time = now_sys - Duration::from_secs(40 * SECONDS_PER_DAY);
        OpenOptions::new().write(true).open(&old_log).unwrap()
            .set_times(fs::FileTimes::new().set_modified(old_time)).unwrap();
        // Um ficheiro .reg antigo na pasta NUNCA é tocado pela rotação.
        let reg_file = dir.join("old.reg");
        fs::write(&reg_file, b"reg").unwrap();
        OpenOptions::new().write(true).open(&reg_file).unwrap()
            .set_times(fs::FileTimes::new().set_modified(old_time)).unwrap();

        rotate_logs_to(&dir, T_DEC);
        assert!(!old_log.exists(), ".jsonl >30 dias removido na rotação");
        assert!(recent_log.exists(), ".jsonl recente mantido");
        assert!(keep_txt.exists() && reg_file.exists(), "ficheiros não .jsonl preservados");
        fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn zip_export_contains_manifest_and_only_valid_monthly_logs_with_valid_crc() {
        let logs = tmp("zip-logs");
        let out_dir = tmp("zip-out");
        fs::write(logs.join("2026-12.jsonl"), b"{\"ok\":1}\r\n").unwrap();
        fs::write(logs.join("2026-11.jsonl"), b"{\"ok\":0}\r\n").unwrap();
        fs::write(logs.join("nao-incluir.txt"), b"secret").unwrap();
        fs::write(logs.join("2026-13.jsonl"), b"bad month").unwrap();

        let zip_path = out_dir.join("diagnostico.zip");
        let win = WindowsBuildInfo {
            product_name: "Windows 11 Pro (sintético)".into(),
            current_build: "22631.100".into(),
            display_version: "23H2".into(),
        };
        let info = export_diagnostics_to(&logs, &zip_path, T_DEC, &win).unwrap();
        assert_eq!(info.file_count, 3, "manifesto + 2 logs mensais válidos");
        let bytes = fs::read(&zip_path).unwrap();
        assert_eq!(&bytes[0..4], b"PK\x03\x04", "assinatura ZIP local header");

        // Leitor ZIP mínimo de verificação para STORE: local headers + CRC + EOCD.
        let entries = parse_store_zip(&bytes);
        assert_eq!(entries.len(), 3);
        assert_eq!(entries[0].0, "diagnostico.json");
        assert_eq!(entries[1].0, "logs/2026-11.jsonl");
        assert_eq!(entries[2].0, "logs/2026-12.jsonl");
        for (_, data, expected_crc) in &entries {
            assert_eq!(&crc32(data), expected_crc, "CRC-32 deve bater certo");
        }
        let manifest_json: serde_json::Value =
            serde_json::from_slice(&entries[0].1).unwrap();
        assert_eq!(manifest_json["version"], env!("CARGO_PKG_VERSION"));
        assert_eq!(manifest_json["windows"]["currentBuild"], "22631.100");
        assert_eq!(manifest_json["logFiles"][0], "2026-11.jsonl");

        // Validação de destino inválido.
        assert_eq!(
            export_diagnostics("relativo.zip").unwrap_err(),
            DiagnosticsError::InvalidPath
        );
        assert_eq!(
            export_diagnostics("   ").unwrap_err(),
            DiagnosticsError::InvalidPath
        );

        // Cópia opcional para verificação externa independente (Python zipfile).
        if let Ok(keep_dir) = std::env::var("CLEANARATOR_ZIP_KEEP") {
            let dest = PathBuf::from(keep_dir).join("cleanarator-test-diagnostico.zip");
            fs::copy(&zip_path, dest).unwrap();
        }

        fs::remove_dir_all(&logs).ok();
        fs::remove_dir_all(&out_dir).ok();
    }

    fn parse_store_zip(bytes: &[u8]) -> Vec<(String, Vec<u8>, u32)> {
        let mut pos = 0usize;
        let mut out = Vec::new();
        while pos + 30 <= bytes.len() && bytes[pos..pos + 4] == [b'P', b'K', 0x03, 0x04] {
            let u16_at = |off: usize| u16::from_le_bytes([bytes[pos + off], bytes[pos + off + 1]]);
            let u32_at = |off: usize| u32::from_le_bytes([
                bytes[pos + off], bytes[pos + off + 1], bytes[pos + off + 2], bytes[pos + off + 3],
            ]);
            let method = u16_at(8);
            assert_eq!(method, 0, "STORE method");
            let crc = u32_at(14);
            let size = u32_at(18) as usize;
            let name_len = u16_at(26) as usize;
            let extra_len = u16_at(28) as usize;
            let name_start = pos + 30;
            let data_start = name_start + name_len + extra_len;
            let name = String::from_utf8(bytes[name_start..name_start + name_len].to_vec()).unwrap();
            let data = bytes[data_start..data_start + size].to_vec();
            out.push((name, data, crc));
            pos = data_start + size;
        }
        assert_eq!(&bytes[bytes.len() - 22..bytes.len() - 18], b"PK\x05\x06", "EOCD no fim do zip");
        out
    }
}

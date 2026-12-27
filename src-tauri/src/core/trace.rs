// M2.3 — Traced install.
//
// Fluxo: fotografia antes → corre o instalador escolhido pelo utilizador →
// fotografia depois → a diferença é guardada como perfil em
// `%LOCALAPPDATA%\Cleanarator\Traces\<id>.json`. Mais tarde, a desinstalação
// usa esse perfil em vez de adivinhar (âncora/filtros). Retenção 10/30 dias.

use crate::core::residuals::{ProgramIdentity, normalize_key};
use crate::core::snapshot::{
    DiffFilter, Snapshot, SnapshotCandidate, SnapshotEntry, SnapshotScope, build_candidates,
    default_snapshots_dir, diff_snapshots, new_snapshot_id, now_ms, prune_json_files,
    prune_snapshots, save_snapshot, take_snapshot,
};
use serde::{Deserialize, Serialize};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

pub const TRACE_VERSION: u32 = 1;
pub const TRACE_RETENTION_COUNT: usize = 10;
pub const TRACE_RETENTION_DAYS: u64 = 30;
pub const TRACE_TIMEOUT_SECS: u64 = 600;
const POLL: Duration = Duration::from_millis(200);

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct TraceProfile {
    pub version: u32,
    pub id: String,
    pub program_name: String,
    pub installer_path: String,
    pub created_at_ms: u64,
    pub window_start_ms: u64,
    pub window_end_ms: u64,
    /// Entradas criadas durante a instalação (diff antes/depois, sem filtros).
    pub entries: Vec<SnapshotEntry>,
}

#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct TracedInstallResult {
    pub profile_id: String,
    pub program_name: String,
    pub entry_count: usize,
    pub saved_path: String,
}

#[derive(Serialize, Clone, Copy, PartialEq, Eq, Debug)]
#[serde(tag = "code", rename_all = "camelCase")]
pub enum TraceInstallError {
    InvalidPath,
    SpawnFailed,
    NonZeroExit,
    Timeout,
    Io,
}

pub fn default_traces_dir() -> io::Result<PathBuf> {
    let local = std::env::var_os("LOCALAPPDATA")
        .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "LOCALAPPDATA missing"))?;
    Ok(PathBuf::from(local).join(r"Cleanarator\Traces"))
}

pub fn new_trace_id() -> String {
    static COUNTER: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let count = COUNTER.fetch_add(1, std::sync::atomic::Ordering::Relaxed) as u128;
    let pid = std::process::id() as u128;
    format!("{:032x}", (nanos << 32) ^ (pid << 16) ^ count)
}

pub fn is_valid_trace_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 64
        && id.bytes().all(|b| b.is_ascii_hexdigit() || b == b'-')
}

pub fn save_trace(dir: &Path, profile: &TraceProfile) -> io::Result<PathBuf> {
    if !is_valid_trace_id(&profile.id) {
        return Err(io::Error::new(io::ErrorKind::InvalidInput, "invalid trace id"));
    }
    fs::create_dir_all(dir)?;
    let target = dir.join(format!("{}.json", profile.id));
    let bytes = serde_json::to_vec(profile).map_err(io::Error::other)?;
    crate::core::atomic_write::write_atomic(&target, &bytes)?;
    Ok(target)
}

pub fn load_trace(path: &Path) -> io::Result<TraceProfile> {
    crate::core::scan::plain_metadata(path)?;
    let bytes = fs::read(path)?;
    let profile: TraceProfile = serde_json::from_slice(&bytes)
        .map_err(|_| io::Error::new(io::ErrorKind::InvalidData, "invalid trace json"))?;
    if profile.version != TRACE_VERSION {
        return Err(io::Error::new(io::ErrorKind::InvalidData, "unsupported trace version"));
    }
    Ok(profile)
}

pub fn prune_traces(dir: &Path, now_ms: u64) -> usize {
    prune_json_files(dir, TRACE_RETENTION_COUNT, TRACE_RETENTION_DAYS, now_ms)
}

/// Procura o perfil rastreado mais recente cujo nome normalizado coincide
/// com o programa. Leitura apenas.
pub fn find_trace_for(dir: &Path, program_name: &str) -> Option<TraceProfile> {
    let target = normalize_key(program_name);
    if target.is_empty() {
        return None;
    }
    let entries = fs::read_dir(dir).ok()?;
    let mut best: Option<TraceProfile> = None;
    for entry in entries.flatten() {
        let path = entry.path();
        let name = entry.file_name().to_string_lossy().into_owned();
        if !name.ends_with(".json") || name.starts_with('.') {
            continue;
        }
        let Ok(profile) = load_trace(&path) else { continue };
        if normalize_key(&profile.program_name) != target {
            continue;
        }
        if best
            .as_ref()
            .is_none_or(|current| profile.created_at_ms > current.created_at_ms)
        {
            best = Some(profile);
        }
    }
    best
}

/// Constrói o perfil a partir de duas fotografias (pura, testável).
pub fn build_trace_profile(
    before: &Snapshot,
    after: &Snapshot,
    installer_path: &str,
    program_name: &str,
) -> TraceProfile {
    let diff = diff_snapshots(before, after);
    TraceProfile {
        version: TRACE_VERSION,
        id: new_trace_id(),
        program_name: program_name.trim().to_string(),
        installer_path: installer_path.trim().to_string(),
        created_at_ms: now_ms(),
        window_start_ms: before.taken_at_ms,
        window_end_ms: after.taken_at_ms,
        entries: diff.added,
    }
}

/// Candidatos a partir de um perfil rastreado: a diferença é exata da
/// instalação, por isso não exige âncora (mas mantém ruído e janela temporal).
pub fn candidates_from_trace(
    profile: &TraceProfile,
    identity: &ProgramIdentity,
) -> (Vec<SnapshotCandidate>, usize) {
    let filter = DiffFilter {
        window_start_ms: profile.window_start_ms.saturating_sub(1000),
        window_end_ms: profile.window_end_ms.saturating_add(1000),
    };
    build_candidates(&profile.entries, identity, &filter, false)
}

pub fn program_name_from_installer(path: &Path) -> String {
    path.file_stem()
        .map(|s| s.to_string_lossy().trim().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "Aplicação rastreada".to_string())
}

pub fn run_traced_install(
    installer_path: &str,
    display_name: Option<&str>,
) -> Result<TracedInstallResult, TraceInstallError> {
    let snapshots_dir = default_snapshots_dir().map_err(|_| TraceInstallError::Io)?;
    let traces_dir = default_traces_dir().map_err(|_| TraceInstallError::Io)?;
    run_traced_install_with(
        installer_path,
        display_name,
        &SnapshotScope::windows_default(),
        &snapshots_dir,
        &traces_dir,
        TRACE_TIMEOUT_SECS,
    )
}

/// Variante injetável (âmbito e diretórios) para testes herméticos.
pub fn run_traced_install_with(
    installer_path: &str,
    display_name: Option<&str>,
    scope: &SnapshotScope,
    snapshots_dir: &Path,
    traces_dir: &Path,
    timeout_secs: u64,
) -> Result<TracedInstallResult, TraceInstallError> {
    let path = Path::new(installer_path.trim());
    if !path.is_absolute() || !path.is_file() {
        return Err(TraceInstallError::InvalidPath);
    }
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    if !matches!(ext.as_str(), "exe" | "msi" | "bat" | "cmd") {
        return Err(TraceInstallError::InvalidPath);
    }

    let before = take_snapshot(scope, &new_snapshot_id());
    let _ = save_snapshot(snapshots_dir, &before);
    run_installer(path, &ext, timeout_secs)?;
    let after = take_snapshot(scope, &new_snapshot_id());
    let _ = save_snapshot(snapshots_dir, &after);
    let _ = prune_snapshots(snapshots_dir, now_ms());

    let name = display_name
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .unwrap_or_else(|| program_name_from_installer(path));
    let profile = build_trace_profile(&before, &after, installer_path.trim(), &name);
    let saved = save_trace(traces_dir, &profile).map_err(|_| TraceInstallError::Io)?;
    let _ = prune_traces(traces_dir, now_ms());
    Ok(TracedInstallResult {
        profile_id: profile.id,
        program_name: profile.program_name,
        entry_count: profile.entries.len(),
        saved_path: saved.to_string_lossy().into_owned(),
    })
}

fn run_installer(path: &Path, ext: &str, timeout_secs: u64) -> Result<(), TraceInstallError> {
    let mut command = match ext {
        "msi" => {
            let mut cmd = Command::new("msiexec.exe");
            cmd.arg("/i").arg(path);
            cmd
        }
        "bat" | "cmd" => {
            let mut cmd = Command::new("cmd.exe");
            cmd.arg("/C").arg(path);
            cmd
        }
        _ => Command::new(path),
    };
    let mut child = command.spawn().map_err(|_| TraceInstallError::SpawnFailed)?;
    let started = Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(status)) => {
                return match status.code() {
                    Some(0) => Ok(()),
                    _ => Err(TraceInstallError::NonZeroExit),
                };
            }
            Ok(None) => {
                if started.elapsed().as_secs() >= timeout_secs {
                    let _ = child.kill();
                    let _ = child.wait();
                    return Err(TraceInstallError::Timeout);
                }
                thread::sleep(POLL);
            }
            Err(_) => return Err(TraceInstallError::NonZeroExit),
        }
    }
}

/// Usado nos testes para confirmar que a janela temporal do perfil é coerente.
#[allow(dead_code)]
fn trace_window_allows(profile: &TraceProfile, observed_at_ms: u64) -> bool {
    observed_at_ms >= profile.window_start_ms.saturating_sub(1000)
        && observed_at_ms <= profile.window_end_ms.saturating_add(1000)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::snapshot::{
        AnchorGroup, FolderRoot, RegistryHive, SnapshotEntryKind, SnapshotScope, is_noise_entry,
    };
    use std::time::Duration;

    fn tmp(name: &str) -> PathBuf {
        static N: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        let n = N.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!(
            "cleanarator-trace-{name}-{}-{n}",
            std::process::id()
        ));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn snap(id: &str, taken_at_ms: u64, entries: Vec<SnapshotEntry>) -> Snapshot {
        Snapshot {
            version: crate::core::snapshot::SNAPSHOT_VERSION,
            id: id.into(),
            taken_at_ms,
            entries,
            truncated: false,
        }
    }

    fn folder(path: &str, at: u64) -> SnapshotEntry {
        SnapshotEntry {
            kind: SnapshotEntryKind::Folder,
            path: path.into(),
            value_name: None,
            value_data: None,
            observed_at_ms: at,
        }
    }

    #[test]
    fn trace_profile_is_built_saved_found_and_filters_noise() {
        let dir = tmp("profile");
        let traces = dir.join("traces");
        let before = snap("a", 10_000, vec![]);
        let after = snap(
            "b",
            20_000,
            vec![
                folder(r"C:\ProgramData\TracedApp", 20_000),
                folder(r"C:\ProgramData\TracedApp\Cache", 20_000),
                folder(r"C:\ProgramData\OtherVendor\Thing", 20_000),
            ],
        );
        let profile = build_trace_profile(&before, &after, r"C:\Setup\TracedAppSetup.exe", "TracedApp");
        assert_eq!(profile.entries.len(), 3);
        assert_eq!(profile.window_start_ms, 10_000);
        assert_eq!(profile.window_end_ms, 20_000);
        assert!(trace_window_allows(&profile, 20_000));

        let saved = save_trace(&traces, &profile).unwrap();
        assert!(saved.exists());
        let reloaded = load_trace(&saved).unwrap();
        assert_eq!(reloaded.id, profile.id);

        let found = find_trace_for(&traces, "traced app").unwrap();
        assert_eq!(found.id, profile.id);
        assert!(find_trace_for(&traces, "OtherApp").is_none());

        let ident = ProgramIdentity {
            name: "TracedApp".into(),
            publisher: None,
            install_location: None,
        };
        let (candidates, filtered) = candidates_from_trace(&reloaded, &ident);
        // Cache é ruído; as outras duas entram (perfil rastreado não exige âncora).
        assert_eq!(filtered, 1);
        assert_eq!(candidates.len(), 2);
        assert!(candidates.iter().all(|c| c.group == AnchorGroup::Probably));
        assert!(candidates.iter().any(|c| c.path.ends_with("TracedApp")));
        assert!(candidates.iter().any(|c| c.path.contains("OtherVendor")));

        fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn prune_traces_keeps_newest_ten() {
        let dir = tmp("prune");
        let traces = dir.join("traces");
        let now = now_ms();
        let mut paths = Vec::new();
        for i in 0..12u32 {
            let mut profile = TraceProfile {
                version: TRACE_VERSION,
                id: format!("{i:032x}"),
                program_name: format!("App {i}"),
                installer_path: r"C:\setup.exe".into(),
                created_at_ms: now - u64::from(i) * 1000,
                window_start_ms: 0,
                window_end_ms: 1,
                entries: vec![],
            };
            profile.id = format!("{i:032x}");
            let saved = save_trace(&traces, &profile).unwrap();
            let file = fs::File::options().write(true).open(&saved).unwrap();
            let mtime = SystemTime::now() - Duration::from_secs(60 * 60 * (u64::from(i) + 1));
            file.set_times(fs::FileTimes::new().set_modified(mtime)).unwrap();
            paths.push(saved);
        }
        let removed = prune_traces(&traces, now);
        assert_eq!(removed, 2);
        for p in paths.iter().take(10) {
            assert!(p.exists());
        }
        assert!(!paths[10].exists() && !paths[11].exists());
        fs::remove_dir_all(&dir).ok();
    }

    #[cfg(windows)]
    #[test]
    fn run_traced_install_with_synthetic_bat_records_folder_creation() {
        let dir = tmp("run");
        let scope_root = dir.join("scoped");
        fs::create_dir_all(&scope_root).unwrap();
        let install_target = scope_root.join("TracedApp");
        let installer = dir.join("TracedAppSetup.bat");
        fs::write(
            &installer,
            format!(
                "@echo off\r\nmkdir \"{}\"\r\necho data > \"{}\\file.txt\"\r\n",
                install_target.display(),
                install_target.display()
            ),
        )
        .unwrap();

        let scope = SnapshotScope {
            registry_roots: vec![],
            excluded_registry_children: vec![],
            folder_roots: vec![FolderRoot {
                path: scope_root.clone(),
                max_depth: 3,
            }],
            registry_max_depth: 0,
            folder_max_depth: 3,
            max_entries: 1000,
        };
        let snapshots_dir = dir.join("snapshots");
        let traces_dir = dir.join("traces");
        let result = run_traced_install_with(
            installer.to_string_lossy().as_ref(),
            None,
            &scope,
            &snapshots_dir,
            &traces_dir,
            30,
        )
        .expect("instalador sintético corre");
        assert_eq!(result.program_name, "TracedAppSetup");
        assert!(result.entry_count >= 1, "diferença vazia: {result:?}");
        assert!(Path::new(&result.saved_path).exists());
        let profile = find_trace_for(&traces_dir, "TracedAppSetup").unwrap();
        assert!(profile
            .entries
            .iter()
            .any(|e| e.kind == SnapshotEntryKind::Folder && e.path.ends_with("TracedApp")));
        // Instalador inválido/relativo → erro tipado, sem correr nada.
        assert_eq!(
            run_traced_install_with("relativo.exe", None, &scope, &snapshots_dir, &traces_dir, 5)
                .unwrap_err(),
            TraceInstallError::InvalidPath
        );
        let not_installer = dir.join("notes.txt");
        fs::write(&not_installer, b"x").unwrap();
        assert_eq!(
            run_traced_install_with(
                not_installer.to_string_lossy().as_ref(),
                None,
                &scope,
                &snapshots_dir,
                &traces_dir,
                5
            )
            .unwrap_err(),
            TraceInstallError::InvalidPath
        );
        fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn unused_registry_hive_import_guard() {
        // Mantém o import usado em builds sem a feature de testes de registo.
        let _ = RegistryHive::Hkcu;
        let _ = is_noise_entry(&folder(r"C:\App\Temp", 0));
    }
}

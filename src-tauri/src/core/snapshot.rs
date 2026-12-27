// M2.1 — Fotografia e comparação (o núcleo do Revo-like).
//
// Uma fotografia é uma lista de entradas (chaves/valores de registo, pastas e
// atalhos `.lnk`) com o momento em que foram observadas. A comparação entre
// duas fotografias (antes/depois) produz o que foi criado/removido; só o que
// foi criado passa pelos três filtros em série:
//   1. blocklist de ruído (`is_noise_entry`);
//   2. janela temporal da operação (`DiffFilter`);
//   3. âncora obrigatória (`anchor_level`): nome, editora ou `InstallLocation`.
// Sem âncora, o item não entra. Com âncora forte → «Provavelmente desta
// aplicação»; só com editora → «Relacionado — verifica antes de apagar».
//
// O âmbito é injetável (`SnapshotScope`) para os testes correrem em `temp_dir`
// e chaves sintéticas HKCU, sem tocar em pastas reais nem `reg.exe`.

use crate::core::install_guard;
use crate::core::residuals::{ProgramIdentity, publisher_match_keys};
use crate::core::scan::{entry_size, is_link, plain_metadata};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};
use winreg::RegKey;
use winreg::enums::{HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, KEY_READ};

pub const SNAPSHOT_VERSION: u32 = 1;
pub const SNAPSHOT_RETENTION_COUNT: usize = 10;
pub const SNAPSHOT_RETENTION_DAYS: u64 = 30;
pub const FOLDER_MAX_DEPTH: usize = 3;
pub const REGISTRY_MAX_DEPTH: usize = 8;
pub const MAX_SNAPSHOT_ENTRIES: usize = 80_000;
const VALUE_DATA_LIMIT: usize = 512;
const DAY_MS: u64 = 24 * 60 * 60 * 1000;

pub fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

// ---------- Modelo ----------

#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Debug)]
#[serde(rename_all = "camelCase")]
pub enum SnapshotEntryKind {
    RegistryKey,
    RegistryValue,
    Folder,
    Shortcut,
}

#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug)]
#[serde(rename_all = "camelCase")]
pub struct SnapshotEntry {
    pub kind: SnapshotEntryKind,
    /// Registo: `HIVE\subchave`; valor: a chave que o contém; pasta/atalho: caminho completo.
    pub path: String,
    /// Apenas para valores de registo.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub value_name: Option<String>,
    /// Dados do valor quando é texto (ex.: linha de comando em `Run`), truncados.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub value_data: Option<String>,
    /// Momento em que a entrada foi observada (ms desde epoch).
    pub observed_at_ms: u64,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct Snapshot {
    pub version: u32,
    pub id: String,
    pub taken_at_ms: u64,
    pub entries: Vec<SnapshotEntry>,
    pub truncated: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RegistryHive {
    Hkcu,
    Hklm,
}

impl RegistryHive {
    pub fn label(self) -> &'static str {
        match self {
            RegistryHive::Hkcu => "HKCU",
            RegistryHive::Hklm => "HKLM",
        }
    }

    fn predef(self) -> RegKey {
        match self {
            RegistryHive::Hkcu => RegKey::predef(HKEY_CURRENT_USER),
            RegistryHive::Hklm => RegKey::predef(HKEY_LOCAL_MACHINE),
        }
    }
}

#[derive(Clone, Debug)]
pub struct RegistryRoot {
    pub hive: RegistryHive,
    pub path: String,
}

#[derive(Clone, Debug)]
pub struct FolderRoot {
    pub path: PathBuf,
    pub max_depth: usize,
}

/// Âmbito da fotografia — injetável nos testes.
#[derive(Clone, Debug)]
pub struct SnapshotScope {
    pub registry_roots: Vec<RegistryRoot>,
    /// Filhos diretos destes nomes (sem distinguir maiúsculas) não são percorridos.
    pub excluded_registry_children: Vec<String>,
    pub folder_roots: Vec<FolderRoot>,
    pub registry_max_depth: usize,
    pub folder_max_depth: usize,
    pub max_entries: usize,
}

fn env_path(key: &str) -> PathBuf {
    PathBuf::from(std::env::var(key).unwrap_or_default())
}

fn join_if(base: &Path, rel: &str) -> PathBuf {
    if base.as_os_str().is_empty() {
        PathBuf::new()
    } else {
        base.join(rel)
    }
}

impl SnapshotScope {
    /// Âmbito v1 em Windows real:
    /// - Registo: `HKCU\Software`, `HKLM\SOFTWARE`, `HKLM\SOFTWARE\WOW6432Node`,
    ///   excluindo filhos `Classes`, `Microsoft`, `Policies`,
    ///   `RegisteredApplications` (ruído enorme), mais as raízes explícitas
    ///   `Run`/`RunOnce` (HKCU/HKLM/WOW6432Node) onde vivem valores de arranque.
    /// - Pastas: raízes de M1.2 até 3 níveis (pastas e atalhos `.lnk`).
    pub fn windows_default() -> Self {
        let hkcu = |path: &str| RegistryRoot {
            hive: RegistryHive::Hkcu,
            path: path.to_string(),
        };
        let hklm = |path: &str| RegistryRoot {
            hive: RegistryHive::Hklm,
            path: path.to_string(),
        };
        let registry_roots = vec![
            hkcu(r"Software"),
            hklm(r"SOFTWARE"),
            hklm(r"SOFTWARE\WOW6432Node"),
            hkcu(r"Software\Microsoft\Windows\CurrentVersion\Run"),
            hkcu(r"Software\Microsoft\Windows\CurrentVersion\RunOnce"),
            hklm(r"SOFTWARE\Microsoft\Windows\CurrentVersion\Run"),
            hklm(r"SOFTWARE\Microsoft\Windows\CurrentVersion\RunOnce"),
            hklm(r"SOFTWARE\WOW6432Node\Microsoft\Windows\CurrentVersion\Run"),
            hklm(r"SOFTWARE\WOW6432Node\Microsoft\Windows\CurrentVersion\RunOnce"),
        ];

        let program_files = env_path("ProgramFiles");
        let program_files_x86 = env_path("ProgramFiles(x86)");
        let local = env_path("LOCALAPPDATA");
        let roaming = env_path("APPDATA");
        let program_data = env_path("ProgramData");
        let profile = env_path("USERPROFILE");
        let candidates = [
            program_files.clone(),
            program_files_x86.clone(),
            local.clone(),
            roaming.clone(),
            join_if(&local, "Programs"),
            program_data.clone(),
            join_if(&profile, r"AppData\LocalLow"),
            join_if(&program_files, "Common Files"),
            join_if(&program_files_x86, "Common Files"),
            join_if(&roaming, r"Microsoft\Windows\Start Menu\Programs"),
            join_if(&program_data, r"Microsoft\Windows\Start Menu\Programs"),
            join_if(&profile, "Desktop"),
        ];
        let folder_roots = candidates
            .into_iter()
            .filter(|p| !p.as_os_str().is_empty())
            .map(|path| FolderRoot {
                path,
                max_depth: FOLDER_MAX_DEPTH,
            })
            .collect();

        Self {
            registry_roots,
            excluded_registry_children: vec![
                "classes".into(),
                "microsoft".into(),
                "policies".into(),
                "registeredapplications".into(),
                "wow6432node".into(),
            ],
            folder_roots,
            registry_max_depth: REGISTRY_MAX_DEPTH,
            folder_max_depth: FOLDER_MAX_DEPTH,
            max_entries: MAX_SNAPSHOT_ENTRIES,
        }
    }
}

// ---------- Tirar fotografia ----------

pub fn take_snapshot(scope: &SnapshotScope, id: &str) -> Snapshot {
    let taken_at_ms = now_ms();
    let mut entries: Vec<SnapshotEntry> = Vec::new();
    let mut truncated = false;

    for root in &scope.registry_roots {
        let Ok(key) = root.hive.predef().open_subkey_with_flags(&root.path, KEY_READ) else {
            continue;
        };
        walk_registry_key(
            &key,
            root.hive.label(),
            &root.path,
            0,
            true,
            scope,
            taken_at_ms,
            &mut entries,
            &mut truncated,
        );
        if truncated {
            break;
        }
    }
    for root in &scope.folder_roots {
        if root.path.as_os_str().is_empty() {
            continue;
        }
        walk_folder(
            &root.path,
            1,
            root.max_depth.min(scope.folder_max_depth),
            scope.max_entries,
            taken_at_ms,
            &mut entries,
            &mut truncated,
        );
        if truncated {
            break;
        }
    }
    dedup_entries(&mut entries);
    Snapshot {
        version: SNAPSHOT_VERSION,
        id: id.to_string(),
        taken_at_ms,
        entries,
        truncated,
    }
}

#[allow(clippy::too_many_arguments)]
fn walk_registry_key(
    key: &RegKey,
    hive_label: &str,
    rel_path: &str,
    depth: usize,
    is_top: bool,
    scope: &SnapshotScope,
    observed_at_ms: u64,
    out: &mut Vec<SnapshotEntry>,
    truncated: &mut bool,
) {
    if out.len() >= scope.max_entries {
        *truncated = true;
        return;
    }
    let key_path = format!("{hive_label}\\{rel_path}");
    out.push(SnapshotEntry {
        kind: SnapshotEntryKind::RegistryKey,
        path: key_path.clone(),
        value_name: None,
        value_data: None,
        observed_at_ms,
    });
    for (name, _) in key.enum_values().flatten() {
        if name.is_empty() {
            continue;
        }
        if out.len() >= scope.max_entries {
            *truncated = true;
            return;
        }
        let value_data = key
            .get_value::<String, _>(&name)
            .ok()
            .map(|s| truncate_chars(&s, VALUE_DATA_LIMIT));
        out.push(SnapshotEntry {
            kind: SnapshotEntryKind::RegistryValue,
            path: key_path.clone(),
            value_name: Some(name),
            value_data,
            observed_at_ms,
        });
    }
    if depth >= scope.registry_max_depth {
        return;
    }
    for name in key.enum_keys().flatten() {
        if is_top
            && scope
                .excluded_registry_children
                .iter()
                .any(|excluded| name.eq_ignore_ascii_case(excluded))
        {
            continue;
        }
        if out.len() >= scope.max_entries {
            *truncated = true;
            return;
        }
        if let Ok(child) = key.open_subkey_with_flags(&name, KEY_READ) {
            let child_path = format!("{rel_path}\\{name}");
            walk_registry_key(
                &child,
                hive_label,
                &child_path,
                depth + 1,
                false,
                scope,
                observed_at_ms,
                out,
                truncated,
            );
        }
    }
}

fn walk_folder(
    dir: &Path,
    depth: usize,
    max_depth: usize,
    max_entries: usize,
    observed_at_ms: u64,
    out: &mut Vec<SnapshotEntry>,
    truncated: &mut bool,
) {
    if depth > max_depth || out.len() >= max_entries {
        if out.len() >= max_entries {
            *truncated = true;
        }
        return;
    }
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        if out.len() >= max_entries {
            *truncated = true;
            return;
        }
        let Ok(meta) = entry.metadata() else { continue };
        if is_link(&meta) {
            continue;
        }
        let path = entry.path();
        let Some(path_str) = path.to_str() else { continue };
        if meta.is_dir() {
            out.push(SnapshotEntry {
                kind: SnapshotEntryKind::Folder,
                path: path_str.to_string(),
                value_name: None,
                value_data: None,
                observed_at_ms,
            });
            walk_folder(
                &path,
                depth + 1,
                max_depth,
                max_entries,
                observed_at_ms,
                out,
                truncated,
            );
        } else if meta.is_file()
            && path
                .extension()
                .is_some_and(|ext| ext.eq_ignore_ascii_case("lnk"))
        {
            out.push(SnapshotEntry {
                kind: SnapshotEntryKind::Shortcut,
                path: path_str.to_string(),
                value_name: None,
                value_data: None,
                observed_at_ms,
            });
        }
    }
}

fn truncate_chars(value: &str, limit: usize) -> String {
    value.chars().take(limit).collect()
}

fn dedup_entries(entries: &mut Vec<SnapshotEntry>) {
    let mut seen: HashSet<(SnapshotEntryKind, String, String)> = HashSet::new();
    entries.retain(|entry| {
        seen.insert((
            entry.kind,
            entry.path.to_ascii_lowercase(),
            entry
                .value_name
                .as_deref()
                .unwrap_or("")
                .to_ascii_lowercase(),
        ))
    });
}

// ---------- Persistência e retenção ----------

pub fn default_snapshots_dir() -> io::Result<PathBuf> {
    let local = std::env::var_os("LOCALAPPDATA")
        .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "LOCALAPPDATA missing"))?;
    Ok(PathBuf::from(local).join(r"Cleanarator\Snapshots"))
}

pub fn new_snapshot_id() -> String {
    static COUNTER: AtomicU64 = AtomicU64::new(0);
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let count = COUNTER.fetch_add(1, Ordering::Relaxed) as u128;
    let pid = std::process::id() as u128;
    format!("{:032x}", (nanos << 32) ^ (pid << 16) ^ count)
}

pub fn is_valid_snapshot_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 64
        && id
            .bytes()
            .all(|b| b.is_ascii_hexdigit() || b == b'-')
}

pub fn save_snapshot(dir: &Path, snapshot: &Snapshot) -> io::Result<PathBuf> {
    if !is_valid_snapshot_id(&snapshot.id) {
        return Err(io::Error::new(io::ErrorKind::InvalidInput, "invalid snapshot id"));
    }
    fs::create_dir_all(dir)?;
    let target = dir.join(format!("{}.json", snapshot.id));
    let bytes = serde_json::to_vec(snapshot).map_err(io::Error::other)?;
    crate::core::atomic_write::write_atomic(&target, &bytes)?;
    Ok(target)
}

pub fn load_snapshot(path: &Path) -> io::Result<Snapshot> {
    plain_metadata(path)?;
    let bytes = fs::read(path)?;
    let snapshot: Snapshot = serde_json::from_slice(&bytes)
        .map_err(|_| io::Error::new(io::ErrorKind::InvalidData, "invalid snapshot json"))?;
    if snapshot.version != SNAPSHOT_VERSION {
        return Err(io::Error::new(io::ErrorKind::InvalidData, "unsupported snapshot version"));
    }
    Ok(snapshot)
}

pub fn load_snapshot_by_id(dir: &Path, id: &str) -> io::Result<Snapshot> {
    if !is_valid_snapshot_id(id) {
        return Err(io::Error::new(io::ErrorKind::InvalidInput, "invalid snapshot id"));
    }
    load_snapshot(&dir.join(format!("{id}.json")))
}

/// Remove fotografias fora da retenção: mantém as `retention_count` mais
/// recentes e apaga as com mais de `retention_days` dias. Só toca em `*.json`.
pub fn prune_snapshots(dir: &Path, now_ms: u64) -> usize {
    prune_json_files(dir, SNAPSHOT_RETENTION_COUNT, SNAPSHOT_RETENTION_DAYS, now_ms)
}

pub(crate) fn prune_json_files(
    dir: &Path,
    retention_count: usize,
    retention_days: u64,
    now_ms: u64,
) -> usize {
    let Ok(entries) = fs::read_dir(dir) else {
        return 0;
    };
    let mut files: Vec<(PathBuf, u64)> = entries
        .flatten()
        .filter_map(|entry| {
            let path = entry.path();
            let name = entry.file_name().to_string_lossy().into_owned();
            if !name.ends_with(".json") || name.starts_with('.') {
                return None;
            }
            let modified = entry
                .metadata()
                .ok()
                .and_then(|m| m.modified().ok())
                .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
                .map(|d| d.as_millis() as u64)
                .unwrap_or(0);
            Some((path, modified))
        })
        .collect();
    files.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| b.0.cmp(&a.0)));
    let max_age = retention_days.saturating_mul(DAY_MS);
    let mut removed = 0usize;
    for (index, (path, modified)) in files.into_iter().enumerate() {
        let too_old = now_ms.saturating_sub(modified) > max_age;
        if index >= retention_count || too_old {
            if fs::remove_file(&path).is_ok() {
                removed += 1;
            }
        }
    }
    removed
}

// ---------- Diff e filtros ----------

#[derive(Default, Debug)]
pub struct SnapshotDiff {
    pub added: Vec<SnapshotEntry>,
    #[allow(dead_code)]
    pub removed: Vec<SnapshotEntry>,
}

fn entry_key(entry: &SnapshotEntry) -> (SnapshotEntryKind, String, String) {
    (
        entry.kind,
        entry.path.to_ascii_lowercase(),
        entry
            .value_name
            .as_deref()
            .unwrap_or("")
            .to_ascii_lowercase(),
    )
}

pub fn diff_snapshots(before: &Snapshot, after: &Snapshot) -> SnapshotDiff {
    let before_keys: HashSet<_> = before.entries.iter().map(entry_key).collect();
    let after_keys: HashSet<_> = after.entries.iter().map(entry_key).collect();
    let added = after
        .entries
        .iter()
        .filter(|e| !before_keys.contains(&entry_key(e)))
        .cloned()
        .collect();
    let removed = before
        .entries
        .iter()
        .filter(|e| !after_keys.contains(&entry_key(e)))
        .cloned()
        .collect();
    SnapshotDiff { added, removed }
}

#[derive(Clone, Copy, Debug)]
pub struct DiffFilter {
    pub window_start_ms: u64,
    pub window_end_ms: u64,
}

impl DiffFilter {
    /// Janela da operação com 1 s de folga para cada lado.
    pub fn for_snapshots(before: &Snapshot, after: &Snapshot) -> Self {
        Self {
            window_start_ms: before.taken_at_ms.saturating_sub(1000),
            window_end_ms: after.taken_at_ms.saturating_add(1000),
        }
    }

    pub fn allows(&self, observed_at_ms: u64) -> bool {
        observed_at_ms >= self.window_start_ms && observed_at_ms <= self.window_end_ms
    }
}

fn updater_noise(value_name: &str) -> bool {
    ["googleupdate", "edgeupdate", "mozilla", "brave", "update", "updater"]
        .iter()
        .any(|pattern| value_name.contains(pattern))
}

/// Filtro 1: blocklist de ruído. `Run`/`RunOnce` são exceção explícita a
/// `Microsoft\Windows\*` (é onde vivem entradas de arranque de aplicações).
pub fn is_noise_entry(entry: &SnapshotEntry) -> bool {
    let path = entry.path.replace('/', "\\").to_ascii_lowercase();
    let value_name = entry
        .value_name
        .as_deref()
        .unwrap_or("")
        .to_ascii_lowercase();
    if path.contains("\\currentversion\\run") {
        return updater_noise(&value_name);
    }
    if path.contains("\\microsoft\\windows\\") {
        return true;
    }
    if path.contains("\\temp\\") || path.ends_with("\\temp") {
        return true;
    }
    if path.contains("\\cache\\")
        || path.ends_with("\\cache")
        || path.contains("\\code cache")
    {
        return true;
    }
    if path.contains("\\crashpad") {
        return true;
    }
    if path.contains("\\logs\\") || path.ends_with("\\logs") {
        return true;
    }
    if path.contains("\\packages\\") {
        return true;
    }
    if path.contains("google\\update")
        || path.contains("edgeupdate")
        || path.contains("mozilla\\maintenance")
        || path.contains("squirrel")
    {
        return true;
    }
    if path.contains("\\updater\\") || path.ends_with("\\updater") {
        return true;
    }
    updater_noise(&value_name)
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum AnchorLevel {
    Strong,
    Weak,
}

#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug)]
#[serde(rename_all = "camelCase")]
pub enum AnchorGroup {
    Probably,
    Related,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct SnapshotCandidate {
    pub kind: SnapshotEntryKind,
    /// Caminho de apresentação: pasta/atalho, chave, ou `CHAVE\Valor`.
    pub path: String,
    /// Para registo: chave (própria ou do valor).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub key_path: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub value_name: Option<String>,
    pub group: AnchorGroup,
    pub requires_admin: bool,
    /// `HKLM\SYSTEM\CurrentControlSet\Services\<token>` — só remoção manual.
    pub manual_only: bool,
    pub size_bytes: u64,
    pub first_seen_ms: u64,
}

fn under_location(path: &str, location: &str) -> bool {
    let path = path.replace('/', "\\").to_ascii_lowercase();
    let loc = location
        .replace('/', "\\")
        .to_ascii_lowercase()
        .trim_end_matches('\\')
        .to_string();
    if loc.is_empty() {
        return false;
    }
    path == loc || path.starts_with(&format!("{loc}\\"))
}

fn normalized_segments(path: &str) -> Vec<String> {
    path.split(['\\', '/'])
        .filter(|s| !s.is_empty())
        .map(crate::core::residuals::normalize_key)
        .filter(|s| !s.is_empty())
        .collect()
}

/// Filtro 3: âncora obrigatória. `Strong` = sob `InstallLocation`, nome em
/// segmento/valor, ou dados do valor sob `InstallLocation`. `Weak` = editora.
fn anchor_level(entry: &SnapshotEntry, identity: &ProgramIdentity) -> Option<AnchorLevel> {
    let name_norm = crate::core::residuals::normalize_key(&identity.name);
    let location = identity
        .install_location
        .as_deref()
        .map(|s| s.trim())
        .filter(|s| !s.is_empty());

    // Strong: caminho ou dados do valor sob a pasta de instalação.
    if let Some(loc) = location {
        if under_location(&entry.path, loc) {
            return Some(AnchorLevel::Strong);
        }
        if let Some(data) = entry.value_data.as_deref() {
            let data_norm = data.replace('/', "\\").to_ascii_lowercase();
            if data_norm.contains(&loc.replace('/', "\\").to_ascii_lowercase()) {
                return Some(AnchorLevel::Strong);
            }
        }
    }

    // Strong: nome do programa num segmento do caminho, nome do valor ou dados.
    if name_norm.len() >= 3 {
        for segment in normalized_segments(&entry.path) {
            if segment == name_norm || (name_norm.len() >= 4 && segment.contains(&name_norm)) {
                return Some(AnchorLevel::Strong);
            }
        }
        if let Some(value_name) = entry.value_name.as_deref() {
            let norm = crate::core::residuals::normalize_key(value_name);
            if norm == name_norm || (name_norm.len() >= 4 && norm.contains(&name_norm)) {
                return Some(AnchorLevel::Strong);
            }
        }
        if name_norm.len() >= 4 {
            if let Some(data) = entry.value_data.as_deref() {
                if crate::core::residuals::normalize_key(data).contains(&name_norm) {
                    return Some(AnchorLevel::Strong);
                }
            }
        }
    }

    // Weak: editora (tokens não genéricos).
    if let Some(publisher) = identity.publisher.as_deref() {
        let keys = publisher_match_keys(publisher);
        if !keys.is_empty() {
            let segments = normalized_segments(&entry.path);
            let value_norm = entry
                .value_name
                .as_deref()
                .map(crate::core::residuals::normalize_key)
                .unwrap_or_default();
            let data_norm = entry
                .value_data
                .as_deref()
                .map(crate::core::residuals::normalize_key)
                .unwrap_or_default();
            for key in keys {
                if segments.iter().any(|s| s == &key || (key.len() >= 4 && s.contains(&key)))
                    || value_norm.contains(&key)
                    || data_norm.contains(&key)
                {
                    return Some(AnchorLevel::Weak);
                }
            }
        }
    }
    None
}

fn admin_roots() -> Vec<String> {
    let pf = std::env::var("ProgramFiles").unwrap_or_default();
    let pf86 = std::env::var("ProgramFiles(x86)").unwrap_or_default();
    let pd = std::env::var("ProgramData").unwrap_or_default();
    let mut roots = vec![
        pf.clone(),
        pf86.clone(),
        pd.clone(),
        join_if(Path::new(&pf), "Common Files").to_string_lossy().into_owned(),
        join_if(Path::new(&pf86), "Common Files").to_string_lossy().into_owned(),
        join_if(Path::new(&pd), r"Microsoft\Windows\Start Menu\Programs")
            .to_string_lossy()
            .into_owned(),
    ];
    roots.retain(|r| !r.is_empty());
    roots
}

fn entry_requires_admin(entry: &SnapshotEntry) -> bool {
    match entry.kind {
        SnapshotEntryKind::RegistryKey | SnapshotEntryKind::RegistryValue => entry
            .path
            .get(..5)
            .is_some_and(|prefix| prefix.eq_ignore_ascii_case("HKLM\\")),
        SnapshotEntryKind::Folder | SnapshotEntryKind::Shortcut => {
            admin_roots()
                .iter()
                .any(|root| install_guard::is_same_or_ancestor(root, &entry.path))
        }
    }
}

fn entry_is_manual_service(entry: &SnapshotEntry) -> bool {
    if entry.kind != SnapshotEntryKind::RegistryKey {
        return false;
    }
    let lower = entry.path.to_ascii_lowercase();
    const PREFIX: &str = r"hklm\system\currentcontrolset\services\";
    match lower.strip_prefix(PREFIX) {
        Some(tail) => !tail.is_empty() && !tail.contains('\\'),
        None => false,
    }
}

fn entry_size_bytes(entry: &SnapshotEntry) -> u64 {
    match entry.kind {
        SnapshotEntryKind::Folder => entry_size(Path::new(&entry.path), true),
        SnapshotEntryKind::Shortcut => plain_metadata(Path::new(&entry.path))
            .map(|m| m.len())
            .unwrap_or(0),
        SnapshotEntryKind::RegistryKey | SnapshotEntryKind::RegistryValue => 0,
    }
}

fn candidate_from_entry(
    entry: &SnapshotEntry,
    group: AnchorGroup,
) -> SnapshotCandidate {
    let (path, key_path, value_name) = match entry.kind {
        SnapshotEntryKind::RegistryKey => (entry.path.clone(), Some(entry.path.clone()), None),
        SnapshotEntryKind::RegistryValue => {
            let value_name = entry.value_name.clone().unwrap_or_default();
            (
                format!("{}\\{}", entry.path, value_name),
                Some(entry.path.clone()),
                Some(value_name),
            )
        }
        SnapshotEntryKind::Folder | SnapshotEntryKind::Shortcut => {
            (entry.path.clone(), None, None)
        }
    };
    SnapshotCandidate {
        kind: entry.kind,
        path,
        key_path,
        value_name,
        group,
        requires_admin: entry_requires_admin(entry),
        manual_only: entry_is_manual_service(entry),
        size_bytes: entry_size_bytes(entry),
        first_seen_ms: entry.observed_at_ms,
    }
}

/// Aplica os três filtros em série a uma lista de entradas adicionadas.
/// Devolve os candidatos (ordenados: prováveis primeiro) e quantas entradas
/// foram descartadas pelos filtros.
pub fn build_candidates(
    added: &[SnapshotEntry],
    identity: &ProgramIdentity,
    filter: &DiffFilter,
    require_anchor: bool,
) -> (Vec<SnapshotCandidate>, usize) {
    let mut candidates = Vec::new();
    let mut filtered = 0usize;
    for entry in added {
        if is_noise_entry(entry) {
            filtered += 1;
            continue;
        }
        if !filter.allows(entry.observed_at_ms) {
            filtered += 1;
            continue;
        }
        let group = if require_anchor {
            match anchor_level(entry, identity) {
                Some(AnchorLevel::Strong) => AnchorGroup::Probably,
                Some(AnchorLevel::Weak) => AnchorGroup::Related,
                None => {
                    filtered += 1;
                    continue;
                }
            }
        } else {
            AnchorGroup::Probably
        };
        candidates.push(candidate_from_entry(entry, group));
    }
    candidates.sort_by(|a, b| {
        let rank = |g: AnchorGroup| match g {
            AnchorGroup::Probably => 0,
            AnchorGroup::Related => 1,
        };
        rank(a.group)
            .cmp(&rank(b.group))
            .then(a.kind.cmp(&b.kind))
            .then(a.path.to_ascii_lowercase().cmp(&b.path.to_ascii_lowercase()))
    });
    (candidates, filtered)
}

// ---------- Orquestração do fluxo de desinstalação ----------

#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct BeginSnapshotResult {
    pub snapshot_id: String,
}

#[derive(Serialize, Clone, Copy, PartialEq, Eq, Debug)]
#[serde(tag = "code", rename_all = "camelCase")]
pub enum SnapshotError {
    Io,
}

#[derive(Serialize, Clone, Copy, PartialEq, Eq, Debug)]
#[serde(tag = "code", rename_all = "camelCase")]
pub enum UninstallAnalysisError {
    SnapshotNotFound,
    Io,
}

#[derive(Serialize, Clone, Copy, PartialEq, Eq, Debug)]
#[serde(rename_all = "camelCase")]
pub enum AnalysisSource {
    Snapshot,
    Traced,
}

#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct UninstallAnalysis {
    pub snapshot_id: String,
    pub source: AnalysisSource,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub trace_id: Option<String>,
    pub candidates: Vec<SnapshotCandidate>,
    pub filtered_count: usize,
}

/// Tira a primeira fotografia e persiste-a em `Snapshots\<id>.json`.
pub fn begin_uninstall_snapshot() -> Result<BeginSnapshotResult, SnapshotError> {
    let dir = default_snapshots_dir().map_err(|_| SnapshotError::Io)?;
    begin_uninstall_snapshot_in(&dir, &SnapshotScope::windows_default()).map_err(|_| SnapshotError::Io)
}

pub fn begin_uninstall_snapshot_in(
    snapshots_dir: &Path,
    scope: &SnapshotScope,
) -> io::Result<BeginSnapshotResult> {
    let snapshot = take_snapshot(scope, &new_snapshot_id());
    save_snapshot(snapshots_dir, &snapshot)?;
    let _ = prune_snapshots(snapshots_dir, now_ms());
    Ok(BeginSnapshotResult {
        snapshot_id: snapshot.id,
    })
}

/// Segunda fotografia + diff + filtros. Se existir um perfil de instalação
/// rastreada (M2.3) para o programa, usa esse perfil em vez de adivinhar.
pub fn complete_uninstall_analysis(
    snapshot_id: &str,
    identity: &ProgramIdentity,
) -> Result<UninstallAnalysis, UninstallAnalysisError> {
    let snapshots_dir = default_snapshots_dir().map_err(|_| UninstallAnalysisError::Io)?;
    let traces_dir = crate::core::trace::default_traces_dir().map_err(|_| UninstallAnalysisError::Io)?;
    complete_uninstall_analysis_in(
        &snapshots_dir,
        &traces_dir,
        snapshot_id,
        identity,
        &SnapshotScope::windows_default(),
    )
}

pub fn complete_uninstall_analysis_in(
    snapshots_dir: &Path,
    traces_dir: &Path,
    snapshot_id: &str,
    identity: &ProgramIdentity,
    scope: &SnapshotScope,
) -> Result<UninstallAnalysis, UninstallAnalysisError> {
    let before = load_snapshot_by_id(snapshots_dir, snapshot_id).map_err(|err| {
        if err.kind() == io::ErrorKind::NotFound {
            UninstallAnalysisError::SnapshotNotFound
        } else {
            UninstallAnalysisError::Io
        }
    })?;

    if let Some(profile) = crate::core::trace::find_trace_for(traces_dir, &identity.name) {
        let (candidates, filtered_count) =
            crate::core::trace::candidates_from_trace(&profile, identity);
        return Ok(UninstallAnalysis {
            snapshot_id: snapshot_id.to_string(),
            source: AnalysisSource::Traced,
            trace_id: Some(profile.id),
            candidates,
            filtered_count,
        });
    }

    let after = take_snapshot(scope, &new_snapshot_id());
    let _ = save_snapshot(snapshots_dir, &after);
    let _ = prune_snapshots(snapshots_dir, now_ms());
    let diff = diff_snapshots(&before, &after);
    let filter = DiffFilter::for_snapshots(&before, &after);
    let (candidates, filtered_count) = build_candidates(&diff.added, identity, &filter, true);
    Ok(UninstallAnalysis {
        snapshot_id: snapshot_id.to_string(),
        source: AnalysisSource::Snapshot,
        trace_id: None,
        candidates,
        filtered_count,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::delete::blocklist::Blocklist;
    use crate::core::residuals::detect_residuals_for;
    use crate::core::residuals::{ProgramIdentity, ResidualRoots};
    use std::time::Duration;
    use winreg::enums::{KEY_READ, KEY_WRITE};

    fn tmp(name: &str) -> PathBuf {
        static N: AtomicU64 = AtomicU64::new(0);
        let n = N.fetch_add(1, Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!(
            "cleanarator-snap-{name}-{}-{n}",
            std::process::id()
        ));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn entry(kind: SnapshotEntryKind, path: &str, at: u64) -> SnapshotEntry {
        SnapshotEntry {
            kind,
            path: path.to_string(),
            value_name: None,
            value_data: None,
            observed_at_ms: at,
        }
    }

    fn identity() -> ProgramIdentity {
        ProgramIdentity {
            name: "TestApp".into(),
            publisher: Some("Acme Software, Inc.".into()),
            install_location: Some(r"C:\Program Files\TestApp".into()),
        }
    }

    #[test]
    fn noise_temporal_and_anchor_filters_apply_in_series() {
        let t = 1_000_000u64;
        let filter = DiffFilter {
            window_start_ms: t - 500,
            window_end_ms: t + 500,
        };
        let added = vec![
            // Strong por InstallLocation
            entry(SnapshotEntryKind::Folder, r"C:\Program Files\TestApp\data", t),
            // Strong por nome no segmento (pasta em AppData)
            entry(SnapshotEntryKind::Folder, r"C:\Users\Alex\AppData\Local\TestApp", t),
            // Weak por editora (Related)
            entry(SnapshotEntryKind::Folder, r"C:\ProgramData\Acme\Shared", t),
            // Ruído: Temp, Cache, Crashpad, logs, Packages, Microsoft\Windows
            entry(SnapshotEntryKind::Folder, r"C:\Users\Alex\AppData\Local\TestApp\Temp", t),
            entry(SnapshotEntryKind::Folder, r"C:\Users\Alex\AppData\Local\TestApp\Cache", t),
            entry(SnapshotEntryKind::Folder, r"C:\Users\Alex\AppData\Local\TestApp\Crashpad", t),
            entry(SnapshotEntryKind::Folder, r"C:\Users\Alex\AppData\Local\TestApp\logs", t),
            entry(SnapshotEntryKind::Folder, r"C:\Users\Alex\AppData\Local\Packages\TestApp", t),
            entry(SnapshotEntryKind::RegistryKey, r"HKCU\Software\Microsoft\Windows\CurrentVersion\TestApp", t),
            // Fora da janela temporal
            entry(SnapshotEntryKind::Folder, r"C:\Program Files\TestApp\old", t - 10_000),
            // Sem âncora (nem nome, nem editora, nem InstallLocation)
            entry(SnapshotEntryKind::Folder, r"C:\ProgramData\OtherVendor\OtherApp", t),
        ];
        let (candidates, filtered) = build_candidates(&added, &identity(), &filter, true);
        let paths: Vec<&str> = candidates.iter().map(|c| c.path.as_str()).collect();
        assert!(paths.contains(&r"C:\Program Files\TestApp\data"));
        assert!(paths.contains(&r"C:\Users\Alex\AppData\Local\TestApp"));
        assert!(paths.contains(&r"C:\ProgramData\Acme\Shared"));
        assert!(!paths.iter().any(|p| p.contains("\\Temp")));
        assert!(!paths.iter().any(|p| p.contains("\\Cache")));
        assert!(!paths.iter().any(|p| p.contains("Crashpad")));
        assert!(!paths.iter().any(|p| p.ends_with("\\logs")));
        assert!(!paths.iter().any(|p| p.contains("\\Packages\\")));
        assert!(!paths.iter().any(|p| p.contains("Microsoft\\Windows")));
        assert!(!paths.iter().any(|p| p.ends_with("\\old")));
        assert!(!paths.iter().any(|p| p.contains("OtherVendor")));

        let group = |path: &str| {
            candidates
                .iter()
                .find(|c| c.path == path)
                .map(|c| c.group)
                .unwrap()
        };
        assert_eq!(group(r"C:\Program Files\TestApp\data"), AnchorGroup::Probably);
        assert_eq!(group(r"C:\ProgramData\Acme\Shared"), AnchorGroup::Related);
        // 6 ruído (Temp, Cache, Crashpad, logs, Packages, Microsoft\Windows)
        // + 1 temporal + 1 sem âncora
        assert_eq!(filtered, 8, "descartados: {filtered}");
    }

    #[test]
    fn run_values_and_services_are_candidates_with_admin_and_manual_flags() {
        let t = 2_000_000u64;
        let filter = DiffFilter {
            window_start_ms: t - 10,
            window_end_ms: t + 10,
        };
        let run_value = SnapshotEntry {
            kind: SnapshotEntryKind::RegistryValue,
            path: r"HKCU\Software\Microsoft\Windows\CurrentVersion\Run".into(),
            value_name: Some("TestApp".into()),
            value_data: Some(r#""C:\Program Files\TestApp\app.exe" --tray"#.into()),
            observed_at_ms: t,
        };
        let hklm_run = SnapshotEntry {
            kind: SnapshotEntryKind::RegistryValue,
            path: r"HKLM\SOFTWARE\Microsoft\Windows\CurrentVersion\Run".into(),
            value_name: Some("TestApp".into()),
            value_data: Some(r"C:\Program Files\TestApp\app.exe".into()),
            observed_at_ms: t,
        };
        let service = entry(
            SnapshotEntryKind::RegistryKey,
            r"HKLM\SYSTEM\CurrentControlSet\Services\TestAppSvc",
            t,
        );
        let (candidates, filtered) =
            build_candidates(&[run_value, hklm_run, service], &identity(), &filter, true);
        assert_eq!(filtered, 0);
        let run = candidates
            .iter()
            .find(|c| c.kind == SnapshotEntryKind::RegistryValue && c.path.starts_with("HKCU\\"))
            .unwrap();
        assert_eq!(
            run.path,
            r"HKCU\Software\Microsoft\Windows\CurrentVersion\Run\TestApp"
        );
        assert_eq!(run.key_path.as_deref(), Some(r"HKCU\Software\Microsoft\Windows\CurrentVersion\Run"));
        assert_eq!(run.value_name.as_deref(), Some("TestApp"));
        assert!(!run.requires_admin);
        assert!(!run.manual_only);

        let hklm = candidates
            .iter()
            .find(|c| c.path.starts_with("HKLM\\SOFTWARE"))
            .unwrap();
        assert!(hklm.requires_admin);

        let svc = candidates
            .iter()
            .find(|c| c.kind == SnapshotEntryKind::RegistryKey)
            .unwrap();
        assert!(svc.requires_admin);
        assert!(svc.manual_only, "Services\\<token> é remoção manual");
    }

    #[test]
    fn snapshot_roundtrip_diff_and_scope_exclusions() {
        // Chave sintética HKCU (sem reg.exe): raiz própria.
        let unique = format!("CleanaratorSnapshotTest{}", std::process::id());
        let root_rel = format!(r"Software\{unique}");
        let hive = RegKey::predef(HKEY_CURRENT_USER);
        let (root_key, _) = hive
            .create_subkey_with_flags(&root_rel, KEY_READ | KEY_WRITE)
            .unwrap();
        // Filho excluído pelo âmbito (ex.: Microsoft) não deve aparecer.
        let (excluded_child, _) = root_key
            .create_subkey_with_flags(r"Microsoft\Hidden", KEY_READ | KEY_WRITE)
            .unwrap();
        excluded_child.set_value("X", &"1").unwrap();
        drop(excluded_child);

        let dir = tmp("scope");
        let folder_root = dir.join("root");
        fs::create_dir_all(folder_root.join("TestApp")).unwrap();
        fs::write(folder_root.join("TestApp.lnk"), b"lnk").unwrap();
        fs::write(folder_root.join("ignore.txt"), b"x").unwrap();
        let deep = folder_root.join("a").join("b").join("c").join("d");
        fs::create_dir_all(&deep).unwrap();

        let scope = SnapshotScope {
            registry_roots: vec![RegistryRoot {
                hive: RegistryHive::Hkcu,
                path: root_rel.clone(),
            }],
            excluded_registry_children: vec!["microsoft".into()],
            folder_roots: vec![FolderRoot {
                path: folder_root.clone(),
                max_depth: 3,
            }],
            registry_max_depth: 8,
            folder_max_depth: 3,
            max_entries: 10_000,
        };

        let before = take_snapshot(&scope, &new_snapshot_id());
        assert!(before.entries.iter().any(|e| e.kind == SnapshotEntryKind::Folder && e.path.ends_with("TestApp")));
        assert!(before.entries.iter().any(|e| e.kind == SnapshotEntryKind::Shortcut && e.path.ends_with("TestApp.lnk")));
        assert!(!before.entries.iter().any(|e| e.path.ends_with("ignore.txt")));
        assert!(!before.entries.iter().any(|e| e.path.contains("Microsoft\\Hidden")));
        // Profundidade 4 (d) não entra.
        assert!(!before.entries.iter().any(|e| e.path.ends_with("\\d")));

        // Novas entradas depois: subchave+valor e pasta.
        let (new_key, _) = root_key
            .create_subkey_with_flags(r"Vendor\TestApp", KEY_READ | KEY_WRITE)
            .unwrap();
        new_key.set_value("Setting", &"value").unwrap();
        drop(new_key);
        fs::create_dir_all(folder_root.join("Acme")).unwrap();

        let after = take_snapshot(&scope, &new_snapshot_id());
        let diff = diff_snapshots(&before, &after);
        assert!(diff.added.iter().any(|e| e.kind == SnapshotEntryKind::RegistryKey && e.path.ends_with(r"Vendor\TestApp")));
        assert!(diff.added.iter().any(|e| e.kind == SnapshotEntryKind::RegistryValue && e.value_name.as_deref() == Some("Setting")));
        assert!(diff.added.iter().any(|e| e.kind == SnapshotEntryKind::Folder && e.path.ends_with("Acme")));
        assert!(diff.removed.is_empty());

        // Persistência: gravar, reler do disco numa "instância nova" e diff.
        let snap_dir = tmp("persist");
        let saved = save_snapshot(&snap_dir, &after).unwrap();
        let reloaded = load_snapshot(&saved).unwrap();
        assert_eq!(reloaded.id, after.id);
        assert_eq!(reloaded.entries, after.entries);
        let diff2 = diff_snapshots(&before, &reloaded);
        assert_eq!(diff2.added.len(), diff.added.len());

        // Remoção → diff.removed.
        fs::remove_dir_all(folder_root.join("Acme")).unwrap();
        let third = take_snapshot(&scope, &new_snapshot_id());
        let diff3 = diff_snapshots(&after, &third);
        assert!(diff3.removed.iter().any(|e| e.path.ends_with("Acme")));

        // Limpeza total.
        drop(root_key);
        hive.delete_subkey_all(&root_rel).ok();
        fs::remove_dir_all(&dir).ok();
        fs::remove_dir_all(&snap_dir).ok();
    }

    #[test]
    fn prune_keeps_newest_ten_and_drops_older_than_thirty_days() {
        let dir = tmp("prune");
        let now = now_ms();
        let mut paths = Vec::new();
        for i in 0..12u32 {
            let p = dir.join(format!("{i:032x}.json"));
            fs::write(&p, b"{}").unwrap();
            let age = Duration::from_secs(60 * 60 * 24 * (i as u64 + 1));
            let file = fs::File::options().write(true).open(&p).unwrap();
            let mtime = SystemTime::now() - age;
            file.set_times(fs::FileTimes::new().set_modified(mtime)).unwrap();
            paths.push(p);
        }
        // Um ficheiro antigo (>30 dias) e um não-json que nunca é tocado.
        let old = dir.join("ffffffffffffffffffffffffffffffff.json");
        fs::write(&old, b"{}").unwrap();
        let file = fs::File::options().write(true).open(&old).unwrap();
        file.set_times(fs::FileTimes::new().set_modified(SystemTime::now() - Duration::from_secs(60 * 60 * 24 * 40)))
            .unwrap();
        let keep_other = dir.join("notes.txt");
        fs::write(&keep_other, b"keep").unwrap();

        let removed = prune_snapshots(&dir, now);
        assert!(removed >= 3, "removeu {removed}");
        assert!(!old.exists(), "mais antigo que 30 dias é removido");
        assert!(keep_other.exists(), "só *.json é tocado");
        // Mantém as 10 mais recentes (i=0..9 são as mais recentes).
        for (i, p) in paths.iter().enumerate().take(10) {
            assert!(p.exists(), "snapshot recente {i} apagado");
        }
        assert!(!paths[10].exists() && !paths[11].exists());
        fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn complete_analysis_uses_trace_profile_when_present() {
        let snap_dir = tmp("complete-snap");
        let traces_dir = tmp("complete-traces");
        let scope = SnapshotScope {
            registry_roots: vec![],
            excluded_registry_children: vec![],
            folder_roots: vec![],
            registry_max_depth: 0,
            folder_max_depth: 0,
            max_entries: 10,
        };
        let begin = begin_uninstall_snapshot_in(&snap_dir, &scope).unwrap();
        let ident = ProgramIdentity {
            name: "TracedApp".into(),
            publisher: None,
            install_location: None,
        };
        let t = now_ms();
        let profile = crate::core::trace::TraceProfile {
            version: crate::core::trace::TRACE_VERSION,
            id: crate::core::trace::new_trace_id(),
            program_name: "TracedApp".into(),
            installer_path: r"C:\Installers\TracedAppSetup.exe".into(),
            created_at_ms: t,
            window_start_ms: t - 1000,
            window_end_ms: t + 1000,
            entries: vec![
                entry(SnapshotEntryKind::Folder, r"C:\ProgramData\TracedApp", t),
                entry(SnapshotEntryKind::Folder, r"C:\ProgramData\TracedApp\Cache", t),
            ],
        };
        crate::core::trace::save_trace(&traces_dir, &profile).unwrap();

        let analysis =
            complete_uninstall_analysis_in(&snap_dir, &traces_dir, &begin.snapshot_id, &ident, &scope)
                .unwrap();
        assert_eq!(analysis.source, AnalysisSource::Traced);
        assert_eq!(analysis.trace_id.as_deref(), Some(profile.id.as_str()));
        assert_eq!(analysis.candidates.len(), 1, "Cache é ruído mesmo no trace");
        assert_eq!(analysis.candidates[0].path, r"C:\ProgramData\TracedApp");
        assert_eq!(analysis.candidates[0].group, AnchorGroup::Probably);

        // Snapshot inexistente → erro tipado.
        let err = complete_uninstall_analysis_in(&snap_dir, &traces_dir, "deadbeef", &ident, &scope)
            .unwrap_err();
        assert_eq!(err, UninstallAnalysisError::SnapshotNotFound);

        fs::remove_dir_all(&snap_dir).ok();
        fs::remove_dir_all(&traces_dir).ok();
    }

    #[test]
    fn blocklist_module_is_untouched_by_snapshot_logic() {
        // Sanidade: caminhos protegidos continuam bloqueados (a fotografia só lê).
        let list = Blocklist::windows_default();
        assert!(list.is_blocked(r"C:\Windows"));
        let roots = ResidualRoots::from_environment();
        assert!(detect_residuals_for(&identity(), &roots, &[], false).iter().all(|r| !r.path.is_empty()));
    }
}

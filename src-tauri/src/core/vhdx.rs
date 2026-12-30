// M3.1 — WSL2 e Docker Desktop: localizar e COMPACTAR discos virtuais
// (`ext4.vhdx` / `docker_data.vhdx`).
//
// Regra de segurança absoluta: **nunca apagar o vhdx** — são dados do
// utilizador. Só compactar (recuperar espaço livre interno), sempre com
// administrador e confirmação na UI, mostrando tamanho antes/depois.
//
// Fluxo: o processo principal escreve um job JSON em
// `%LOCALAPPDATA%\Cleanarator\Jobs\vhdx-<id>.json`, relança o próprio
// executável com `runas` (`--compact-vhdx <ficheiro>`), o worker headless
// corre `wsl --shutdown` (quando aplicável) e depois `diskpart` (attach
// readonly → compact vdisk → detach) ou `Optimize-VHD -Mode Full` quando o
// módulo Hyper-V existe. O resultado é escrito atomicamente ao lado do job.
// Timeout do pai nunca mata o worker.

use crate::core::atomic_write::write_atomic;
use crate::core::elevation::{self, LaunchError, ProcessHandle};
use crate::core::scan::plain_metadata;
use serde::{Deserialize, Serialize};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use windows_sys::Win32::System::Registry::{
    HKEY_CURRENT_USER, KEY_READ, REG_DWORD, REG_SZ, RegCloseKey, RegEnumKeyExW, RegOpenKeyExW,
    RegQueryValueExW,
};

pub const COMPACT_VERSION: u32 = 1;
pub const COMPACT_ARG: &str = "--compact-vhdx";
pub const COMPACT_TIMEOUT_SECS: u64 = 1800;
pub const DEFAULT_TIMEOUT_SECS: u64 = 1800;
const POLL: Duration = Duration::from_millis(200);
const ORPHAN_RETENTION_SECS: u64 = 24 * 60 * 60;

#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug)]
#[serde(rename_all = "camelCase")]
pub enum VhdxKind {
    Wsl,
    DockerDesktop,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct VhdxDisk {
    pub id: String,
    pub label: String,
    pub path: String,
    pub size_bytes: u64,
    pub kind: VhdxKind,
    /// WP4: nome real da distro WSL (via registo `Lxss`), quando conhecido.
    #[serde(default)]
    pub distro_name: Option<String>,
    /// WP4: estado reportado por `wsl -l -q` (Running / Stopped).
    #[serde(default)]
    pub distro_state: Option<String>,
    /// WP4: `wsl --manage <distro> --set-sparse true` disponível (WSL 2.4+).
    #[serde(default)]
    pub sparse_supported: bool,
}

#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug)]
#[serde(rename_all = "camelCase")]
pub enum CompactStrategy {
    Diskpart,
    OptimizeVhd,
}

#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug)]
#[serde(rename_all = "camelCase")]
pub enum CompactStep {
    /// `wsl -d <distro> -- fstrim -a` antes de desligar (liberta blocos no ext4).
    WslFstrim,
    WslShutdown,
    DiskpartCompact,
    OptimizeVhd,
    /// `wsl --manage <distro> --set-sparse true` (WSL 2.4+, sem UAC).
    WslSetSparse,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct CompactPlan {
    pub disk_id: String,
    pub path: String,
    pub strategy: CompactStrategy,
    pub requires_admin: bool,
    pub steps: Vec<CompactStep>,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct CompactJob {
    pub version: u32,
    pub id: String,
    pub disk: VhdxDisk,
    pub plan: CompactPlan,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct StepOutcome {
    pub step: CompactStep,
    pub ok: bool,
    pub exit_code: Option<i32>,
}

#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug)]
#[serde(rename_all = "camelCase")]
pub enum CompactStatus {
    Completed,
    UacDeclined,
    TimedOut,
    LaunchFailed,
    WorkerFailed,
    InvalidDisk,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct CompactJobResult {
    pub id: String,
    pub status: CompactStatus,
    pub before_bytes: u64,
    pub after_bytes: u64,
    pub steps: Vec<StepOutcome>,
}

#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct CompactRunResult {
    pub status: CompactStatus,
    pub disk_id: String,
    pub path: String,
    pub strategy: CompactStrategy,
    pub before_bytes: u64,
    pub after_bytes: u64,
    pub saved_bytes: u64,
    pub steps: Vec<StepOutcome>,
}

// ---------- Descoberta ----------

fn disk_id(path: &str) -> String {
    let lower = path.replace('/', "\\").to_ascii_lowercase();
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for byte in lower.as_bytes() {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    format!("{hash:016x}")
}

/// "CanonicalGroupLimited.Ubuntu22.04LTS_79rhkp1fndgsc" → "Ubuntu22.04LTS"
fn clean_wsl_label(package: &str) -> String {
    let base = package.split('_').next().unwrap_or(package);
    // Remove o prefixo do editor (`Publisher.Name`), preservando pontos no nome
    // (ex.: `Ubuntu22.04LTS`).
    let short = base.split_once('.').map(|(_, rest)| rest).unwrap_or(base);
    if short.trim().is_empty() {
        package.to_string()
    } else {
        short.to_string()
    }
}

/// Descobre os vhdx conhecidos em `%LOCALAPPDATA%`: distribuições WSL
/// (`Packages\*\LocalState\ext4.vhdx`) e discos do Docker Desktop.
pub fn discover_vhdx_in(local_appdata: &Path) -> Vec<VhdxDisk> {
    let mut disks: Vec<VhdxDisk> = Vec::new();
    let packages = local_appdata.join("Packages");
    if let Ok(entries) = fs::read_dir(&packages) {
        for entry in entries.flatten() {
            let Some(name) = entry.file_name().to_str().map(str::to_owned) else {
                continue;
            };
            let candidate = entry.path().join("LocalState").join("ext4.vhdx");
            if let Ok(meta) = plain_metadata(&candidate) {
                if meta.is_file() {
                    let path = candidate.to_string_lossy().into_owned();
                    disks.push(VhdxDisk {
                        id: disk_id(&path),
                        label: clean_wsl_label(&name),
                        path,
                        size_bytes: meta.len(),
                        kind: VhdxKind::Wsl,
                        distro_name: None,
                        distro_state: None,
                        sparse_supported: false,
                    });
                }
            }
        }
    }
    for rel in [
        r"Docker\wsl\disk\docker_data.vhdx",
        r"Docker\wsl\data\ext4.vhdx",
        r"Docker\wsl\main\ext4.vhdx",
        r"Docker\wsl\docker-desktop-data\ext4.vhdx",
        r"Docker\wsl\docker-desktop\ext4.vhdx",
    ] {
        let candidate = local_appdata.join(rel);
        if let Ok(meta) = plain_metadata(&candidate) {
            if meta.is_file() {
                let path = candidate.to_string_lossy().into_owned();
                disks.push(VhdxDisk {
                    id: disk_id(&path),
                    label: "Docker Desktop".into(),
                    path,
                    size_bytes: meta.len(),
                        kind: VhdxKind::DockerDesktop,
                        distro_name: None,
                        distro_state: None,
                        sparse_supported: false,
                    });
            }
        }
    }
    disks.sort_by(|a, b| {
        b.size_bytes
            .cmp(&a.size_bytes)
            .then_with(|| a.path.cmp(&b.path))
    });
    disks.dedup_by(|a, b| a.path.eq_ignore_ascii_case(&b.path));
    disks
}

/// WP4: descoberta fiável de distribuições WSL pelo registo do utilizador
/// (`HKCU\Software\Microsoft\Windows\CurrentVersion\Lxss\<GUID>`), que também
/// encontra distros instaladas fora de `%LOCALAPPDATA%\Packages`.
#[derive(Clone, Debug)]
pub struct LxssEntry {
    pub distro_name: Option<String>,
    pub base_path: String,
    pub state: Option<u32>,
}

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain([0]).collect()
}

fn reg_string(key: windows_sys::Win32::System::Registry::HKEY, name: &str) -> Option<String> {
    let name = wide(name);
    let mut kind = 0u32;
    let mut size = 0u32;
    // SAFETY: `name` é null-terminated; `kind`/`size` vivem até ao regresso.
    let result = unsafe {
        RegQueryValueExW(
            key,
            name.as_ptr(),
            std::ptr::null(),
            &mut kind,
            std::ptr::null_mut(),
            &mut size,
        )
    };
    if result != 0 || size == 0 || size > 64 * 1024 {
        return None;
    }
    let mut buffer = vec![0u8; size as usize];
    // SAFETY: `buffer` tem `size` bytes e é mutável apenas nesta chamada.
    let result = unsafe {
        RegQueryValueExW(
            key,
            name.as_ptr(),
            std::ptr::null(),
            &mut kind,
            buffer.as_mut_ptr(),
            &mut size,
        )
    };
    if result != 0 || kind != REG_SZ {
        return None;
    }
    let units: Vec<u16> = buffer
        .chunks_exact(2)
        .map(|c| u16::from_le_bytes([c[0], c[1]]))
        .collect();
    let text = String::from_utf16_lossy(&units);
    let text = text.trim_end_matches('\0').trim();
    (!text.is_empty()).then(|| text.to_string())
}

fn reg_dword(key: windows_sys::Win32::System::Registry::HKEY, name: &str) -> Option<u32> {
    let name = wide(name);
    let mut kind = 0u32;
    let mut value = 0u32;
    let mut size = std::mem::size_of::<u32>() as u32;
    // SAFETY: `value`/`size` são válidos para um REG_DWORD.
    let result = unsafe {
        RegQueryValueExW(
            key,
            name.as_ptr(),
            std::ptr::null(),
            &mut kind,
            (&mut value as *mut u32).cast::<u8>(),
            &mut size,
        )
    };
    (result == 0 && kind == REG_DWORD).then_some(value)
}

pub fn read_lxss_entries() -> Vec<LxssEntry> {
    let root_key = wide(r"Software\Microsoft\Windows\CurrentVersion\Lxss");
    let mut root: windows_sys::Win32::System::Registry::HKEY = std::ptr::null_mut();
    // SAFETY: `root_key` é null-terminated; `root` é preenchido em caso de sucesso.
    if unsafe { RegOpenKeyExW(HKEY_CURRENT_USER, root_key.as_ptr(), 0, KEY_READ, &mut root) } != 0 {
        return Vec::new();
    }
    let mut entries = Vec::new();
    let mut index = 0u32;
    loop {
        let mut name = [0u16; 256];
        let mut len = name.len() as u32;
        // SAFETY: `name` tem 256 u16 e `len` é atualizado pelo sistema.
        let result = unsafe {
            RegEnumKeyExW(
                root,
                index,
                name.as_mut_ptr(),
                &mut len,
                std::ptr::null(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
            )
        };
        if result != 0 {
            break;
        }
        index += 1;
        let subkey_name = String::from_utf16_lossy(&name[..len as usize]);
        let subkey_wide = wide(&subkey_name);
        let mut subkey: windows_sys::Win32::System::Registry::HKEY = std::ptr::null_mut();
        // SAFETY: `subkey_wide` é null-terminated.
        if unsafe { RegOpenKeyExW(root, subkey_wide.as_ptr(), 0, KEY_READ, &mut subkey) } != 0 {
            continue;
        }
        if let Some(base_path) = reg_string(subkey, "BasePath") {
            entries.push(LxssEntry {
                distro_name: reg_string(subkey, "DistributionName"),
                base_path,
                state: reg_dword(subkey, "State"),
            });
        }
        // SAFETY: `subkey` foi aberto com sucesso acima.
        unsafe { RegCloseKey(subkey) };
    }
    // SAFETY: `root` foi aberto com sucesso acima.
    unsafe { RegCloseKey(root) };
    entries
}

/// Interpreta a saída de `wsl -l -v` (NAME / STATE / VERSION) ou `-l -q`.
pub fn parse_wsl_list(stdout: &str) -> std::collections::HashMap<String, String> {
    let mut map = std::collections::HashMap::new();
    for line in stdout.lines() {
        let trimmed = line.trim().trim_start_matches('*').trim();
        if trimmed.is_empty()
            || trimmed.starts_with("NAME")
            || trimmed.to_ascii_lowercase().contains("windows subsystem")
            || trimmed.to_ascii_lowercase().contains("press any key")
        {
            continue;
        }
        let mut cols = trimmed.split_whitespace();
        let Some(name) = cols.next() else { continue };
        if let Some(state) = cols.next() {
            if matches!(
                state.to_ascii_lowercase().as_str(),
                "running" | "stopped" | "installing" | "uninstalling" | "converting"
            ) {
                map.insert(name.to_string(), state.to_string());
                continue;
            }
        }
        map.insert(name.to_string(), "Stopped".to_string());
    }
    map
}

fn wsl_states_and_sparse() -> (
    std::collections::HashMap<String, String>,
    bool,
) {
    let mut runner = SystemRunner;
    let list = runner.capture("wsl.exe", &["-l".into(), "-v".into()], 30);
    let states = parse_wsl_list(&list);
    let version = runner.capture("wsl.exe", &["--version".into()], 30);
    (states, wsl_version_supports_sparse(&version))
}

fn normalize_dir(path: &Path) -> String {
    let raw = path.to_string_lossy().replace('/', "\\");
    let trimmed = raw.trim_end_matches('\\');
    format!("{trimmed}\\").to_ascii_lowercase()
}

fn enrich_with_lxss(
    disks: Vec<VhdxDisk>,
    entries: &[LxssEntry],
    states: &std::collections::HashMap<String, String>,
    sparse_supported: bool,
) -> Vec<VhdxDisk> {
    let mut out = disks;
    for entry in entries {
        let candidate = Path::new(&entry.base_path).join("ext4.vhdx");
        let Ok(meta) = plain_metadata(&candidate) else {
            continue;
        };
        if !meta.is_file() {
            continue;
        }
        let path = candidate.to_string_lossy().into_owned();
        let parent = normalize_dir(Path::new(&entry.base_path));
        let distro_name = entry.distro_name.clone().filter(|name| is_safe_distro_name(name));
        let distro_state = distro_name
            .as_deref()
            .and_then(|name| states.get(name).cloned())
            .or_else(|| {
                entry.state.map(|code| {
                    if code == 2 {
                        "Running".to_string()
                    } else {
                        "Stopped".to_string()
                    }
                })
            });
        if let Some(existing) = out
            .iter_mut()
            .find(|disk| normalize_dir(Path::new(&disk.path).parent().unwrap_or(Path::new(""))) == parent)
        {
            if let Some(name) = distro_name.clone() {
                existing.label = name;
            }
            existing.distro_name = distro_name;
            existing.distro_state = distro_state;
            existing.sparse_supported = sparse_supported;
        } else {
            out.push(VhdxDisk {
                id: disk_id(&path),
                label: distro_name.clone().unwrap_or_else(|| "WSL".into()),
                path,
                size_bytes: meta.len(),
                kind: VhdxKind::Wsl,
                distro_name,
                distro_state,
                sparse_supported,
            });
        }
    }
    out.sort_by(|a, b| {
        b.size_bytes
            .cmp(&a.size_bytes)
            .then_with(|| a.path.cmp(&b.path))
    });
    out.dedup_by(|a, b| a.path.eq_ignore_ascii_case(&b.path));
    out
}

pub fn discover_vhdx() -> Vec<VhdxDisk> {
    let disks = match std::env::var_os("LOCALAPPDATA") {
        Some(local) => discover_vhdx_in(Path::new(&local)),
        None => Vec::new(),
    };
    let entries = read_lxss_entries();
    let (states, sparse) = wsl_states_and_sparse();
    enrich_with_lxss(disks, &entries, &states, sparse)
}

/// `Optimize-VHD` (módulo Hyper-V) existe neste sistema?
pub fn detect_hyper_v(system_root: &Path) -> bool {
    system_root
        .join(r"System32\WindowsPowerShell\v1.0\Modules\Hyper-V\Hyper-V.psm1")
        .is_file()
}

fn default_hyper_v() -> bool {
    let root = std::env::var_os("SystemRoot")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(r"C:\Windows"));
    detect_hyper_v(&root)
}

// ---------- Plano ----------

pub fn is_valid_vhdx_path(path: &str) -> bool {
    let trimmed = path.trim();
    if trimmed.is_empty() || trimmed.contains(['"', '\0', '\n', '\r']) {
        return false;
    }
    let p = Path::new(trimmed);
    p.is_absolute()
        && p.extension()
            .and_then(|ext| ext.to_str())
            .is_some_and(|ext| ext.eq_ignore_ascii_case("vhdx"))
}

pub fn build_compact_plan(disk: &VhdxDisk, hyper_v_available: bool) -> CompactPlan {
    let strategy = if hyper_v_available {
        CompactStrategy::OptimizeVhd
    } else {
        CompactStrategy::Diskpart
    };
    let mut steps = Vec::new();
    if disk.kind == VhdxKind::Wsl {
        let distro = disk
            .distro_name
            .as_deref()
            .filter(|name| is_safe_distro_name(name));
        if distro.is_some() {
            steps.push(CompactStep::WslFstrim);
        }
        steps.push(CompactStep::WslShutdown);
    }
    steps.push(match strategy {
        CompactStrategy::Diskpart => CompactStep::DiskpartCompact,
        CompactStrategy::OptimizeVhd => CompactStep::OptimizeVhd,
    });
    if disk.kind == VhdxKind::Wsl
        && disk.sparse_supported
        && disk.distro_name.as_deref().is_some_and(is_safe_distro_name)
    {
        steps.push(CompactStep::WslSetSparse);
    }
    CompactPlan {
        disk_id: disk.id.clone(),
        path: disk.path.clone(),
        strategy,
        requires_admin: true,
        steps,
    }
}

/// WP4: ativa o ficheiro esparso de uma distro sem UAC (`wsl --manage
/// <distro> --set-sparse true`, WSL 2.4+). Nunca apaga nem modifica o .vhdx.
pub fn enable_sparse_for(
    disk: &VhdxDisk,
    runner: &mut dyn CompactRunner,
) -> (bool, Option<i32>) {
    if disk.kind != VhdxKind::Wsl || !disk.sparse_supported {
        return (false, None);
    }
    let Some(name) = disk.distro_name.as_deref().filter(|n| is_safe_distro_name(n)) else {
        return (false, None);
    };
    runner.run(
        "wsl.exe",
        &[
            "--manage".to_string(),
            name.to_string(),
            "--set-sparse".to_string(),
            "true".to_string(),
        ],
        120,
    )
}

/// Script do `diskpart`: apenas anexa em leitura, compacta e destaca.
/// Nunca contém operações de remoção/formatação.
pub fn diskpart_script(path: &str) -> String {
    format!(
        "select vdisk file=\"{path}\"\r\nattach vdisk readonly\r\ncompact vdisk\r\ndetach vdisk\r\nexit\r\n"
    )
}

pub fn optimize_vhd_command(path: &str) -> String {
    format!("Optimize-VHD -Path '{}' -Mode Full", path.replace('\'', "''"))
}

fn new_job_id() -> String {
    static COUNTER: AtomicU64 = AtomicU64::new(0);
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let count = COUNTER.fetch_add(1, Ordering::Relaxed) as u128;
    let pid = std::process::id() as u128;
    format!("{:032x}", (nanos << 32) ^ (pid << 16) ^ count)
}

fn is_valid_job_id(id: &str) -> bool {
    !id.is_empty() && id.len() <= 64 && id.bytes().all(|b| b.is_ascii_hexdigit())
}

pub fn new_compact_job(disk: VhdxDisk, hyper_v_available: bool) -> CompactJob {
    let plan = build_compact_plan(&disk, hyper_v_available);
    CompactJob {
        version: COMPACT_VERSION,
        id: new_job_id(),
        disk,
        plan,
    }
}

pub fn validate_job(job: &CompactJob) -> bool {
    if job.version != COMPACT_VERSION || !is_valid_job_id(&job.id) {
        return false;
    }
    if !is_valid_vhdx_path(&job.disk.path) || job.disk.id.trim().is_empty() {
        return false;
    }
    if job.plan.disk_id != job.disk.id || !job.plan.path.eq_ignore_ascii_case(&job.disk.path) {
        return false;
    }
    if !job.plan.requires_admin || job.plan.steps.is_empty() {
        return false;
    }
    let steps = &job.plan.steps;
    let distro_ok = job
        .disk
        .distro_name
        .as_deref()
        .is_some_and(is_safe_distro_name);
    let mut index = 0usize;
    if job.disk.kind == VhdxKind::Wsl {
        if steps.get(index) == Some(&CompactStep::WslFstrim) {
            if !distro_ok {
                return false;
            }
            index += 1;
        }
        if steps.get(index) != Some(&CompactStep::WslShutdown) {
            return false;
        }
        index += 1;
    } else if steps.contains(&CompactStep::WslShutdown)
        || steps.contains(&CompactStep::WslFstrim)
        || steps.contains(&CompactStep::WslSetSparse)
    {
        return false;
    }
    let compact_step = match job.plan.strategy {
        CompactStrategy::Diskpart => CompactStep::DiskpartCompact,
        CompactStrategy::OptimizeVhd => CompactStep::OptimizeVhd,
    };
    if steps.get(index) != Some(&compact_step) {
        return false;
    }
    index += 1;
    if steps.get(index) == Some(&CompactStep::WslSetSparse) {
        if job.disk.kind != VhdxKind::Wsl || !job.disk.sparse_supported || !distro_ok {
            return false;
        }
        index += 1;
    }
    index == steps.len()
}

// ---------- Worker (processo elevado) ----------

/// Execução de comandos externos, injetável nos testes.
pub trait CompactRunner {
    fn run(&mut self, program: &str, args: &[String], timeout_secs: u64) -> (bool, Option<i32>);
    fn file_size(&self, path: &Path) -> u64;
    fn write_script(&mut self, dir: &Path, content: &str) -> io::Result<PathBuf>;
    /// Captura stdout para consultas (`wsl -l -q`, `wsl --version`). Os runners
    /// de teste podem usar a implementação por omissão (sem stdout).
    fn capture(&mut self, _program: &str, _args: &[String], _timeout_secs: u64) -> String {
        String::new()
    }
}

/// `wsl.exe` escreve UTF-16LE no Windows; aceita também UTF-8.
pub fn decode_wsl_output(bytes: &[u8]) -> String {
    if bytes.len() >= 2 && bytes[0] == 0xFF && bytes[1] == 0xFE {
        let units: Vec<u16> = bytes[2..]
            .chunks_exact(2)
            .map(|c| u16::from_le_bytes([c[0], c[1]]))
            .collect();
        return String::from_utf16_lossy(&units);
    }
    // UTF-16LE de texto ASCII/CJK tem NUL em metade das posições (as ímpares
    // para caracteres BMP); exigir essa assinatura evita misinterpretar UTF-8.
    if bytes.len() >= 4 && bytes.len() % 2 == 0 {
        let odd_bytes = bytes.len() / 2;
        let zeros = bytes[1..].iter().step_by(2).filter(|&&b| b == 0).count();
        if zeros * 2 >= odd_bytes {
            let units: Vec<u16> = bytes
                .chunks_exact(2)
                .map(|c| u16::from_le_bytes([c[0], c[1]]))
                .collect();
            return String::from_utf16_lossy(&units);
        }
    }
    String::from_utf8_lossy(bytes).into_owned()
}

/// WSL 2.4+ suporta `wsl --manage <distro> --set-sparse true`.
pub fn wsl_version_supports_sparse(version_text: &str) -> bool {
    let mut numbers = version_text.split_whitespace().filter_map(|word| {
        let digits: String = word.chars().take_while(|c| c.is_ascii_digit() || *c == '.').collect();
        let mut parts = digits.split('.');
        let major = parts.next()?.parse::<u32>().ok()?;
        let minor = parts.next()?.parse::<u32>().ok()?;
        Some((major, minor))
    });
    numbers.any(|(major, minor)| major > 2 || (major == 2 && minor >= 4))
}

/// Nome de distro seguro para passar a `wsl.exe --manage` / `-d`.
pub fn is_safe_distro_name(name: &str) -> bool {
    !name.trim().is_empty()
        && name.len() <= 128
        && !name.starts_with('-')
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, ' ' | '.' | '_' | '-'))
}

pub struct SystemRunner;

impl CompactRunner for SystemRunner {
    fn run(&mut self, program: &str, args: &[String], timeout_secs: u64) -> (bool, Option<i32>) {
        let mut child = match Command::new(program)
            .args(args)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
        {
            Ok(child) => child,
            Err(_) => return (false, None),
        };
        let started = Instant::now();
        loop {
            match child.try_wait() {
                Ok(Some(status)) => return (status.success(), status.code()),
                Ok(None) => {
                    if started.elapsed().as_secs() >= timeout_secs {
                        // Nunca matamos a compactação a meio (pode estar a
                        // escrever no vhdx): apenas deixamos de esperar.
                        return (false, None);
                    }
                    thread::sleep(POLL);
                }
                Err(_) => return (false, None),
            }
        }
    }

    fn file_size(&self, path: &Path) -> u64 {
        plain_metadata(path).map(|m| m.len()).unwrap_or(0)
    }

    fn write_script(&mut self, dir: &Path, content: &str) -> io::Result<PathBuf> {
        fs::create_dir_all(dir)?;
        let file = dir.join(format!("diskpart-{}.txt", std::process::id()));
        write_atomic(&file, content.as_bytes())?;
        Ok(file)
    }

    fn capture(&mut self, program: &str, args: &[String], timeout_secs: u64) -> String {
        let child = Command::new(program)
            .args(args)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn();
        let mut child = match child {
            Ok(child) => child,
            Err(_) => return String::new(),
        };
        let started = Instant::now();
        loop {
            match child.try_wait() {
                Ok(Some(_)) => break,
                Ok(None) => {
                    if started.elapsed().as_secs() >= timeout_secs {
                        return String::new();
                    }
                    thread::sleep(POLL);
                }
                Err(_) => return String::new(),
            }
        }
        match child.wait_with_output() {
            Ok(output) => decode_wsl_output(&output.stdout),
            Err(_) => String::new(),
        }
    }
}

pub fn execute_compact_job_with(
    job: &CompactJob,
    runner: &mut dyn CompactRunner,
    work_dir: &Path,
) -> Result<CompactJobResult, ()> {
    if !validate_job(job) {
        return Err(());
    }
    let path = Path::new(&job.disk.path);
    let before_bytes = runner.file_size(path);
    let mut steps = Vec::new();
    for step in &job.plan.steps {
        let (ok, exit_code) = match step {
            CompactStep::WslFstrim => {
                let distro = job.disk.distro_name.as_deref().unwrap_or_default();
                runner.run(
                    "wsl.exe",
                    &[
                        "-d".to_string(),
                        distro.to_string(),
                        "--".to_string(),
                        "fstrim".to_string(),
                        "-a".to_string(),
                    ],
                    300,
                )
            }
            CompactStep::WslShutdown => {
                runner.run("wsl.exe", &["--shutdown".to_string()], 120)
            }
            CompactStep::WslSetSparse => {
                let distro = job.disk.distro_name.as_deref().unwrap_or_default();
                runner.run(
                    "wsl.exe",
                    &[
                        "--manage".to_string(),
                        distro.to_string(),
                        "--set-sparse".to_string(),
                        "true".to_string(),
                    ],
                    300,
                )
            }
            CompactStep::DiskpartCompact => {
                let script = diskpart_script(&job.disk.path);
                let script_path = runner.write_script(work_dir, &script).map_err(|_| ())?;
                let args = vec![
                    "/s".to_string(),
                    script_path.to_string_lossy().into_owned(),
                ];
                let outcome = runner.run("diskpart.exe", &args, COMPACT_TIMEOUT_SECS);
                let _ = fs::remove_file(&script_path);
                outcome
            }
            CompactStep::OptimizeVhd => runner.run(
                "powershell.exe",
                &[
                    "-NoProfile".to_string(),
                    "-NonInteractive".to_string(),
                    "-Command".to_string(),
                    optimize_vhd_command(&job.disk.path),
                ],
                COMPACT_TIMEOUT_SECS,
            ),
        };
        steps.push(StepOutcome {
            step: *step,
            ok,
            exit_code,
        });
    }
    let after_bytes = runner.file_size(path);
    // `fstrim` e `--set-sparse` são melhor-esforço: se a distro não suportar,
    // a compactação (o passo essencial) continua a valer.
    let all_ok = steps
        .iter()
        .filter(|step| {
            !matches!(
                step.step,
                CompactStep::WslFstrim | CompactStep::WslSetSparse
            )
        })
        .all(|step| step.ok);
    Ok(CompactJobResult {
        id: job.id.clone(),
        status: if all_ok {
            CompactStatus::Completed
        } else {
            CompactStatus::WorkerFailed
        },
        before_bytes,
        after_bytes,
        steps,
    })
}

pub fn result_file_for(job_file: &Path) -> PathBuf {
    let parent = job_file.parent().unwrap_or_else(|| Path::new(""));
    let stem = job_file
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_else(|| "vhdx".into());
    parent.join(format!("{stem}.result.json"))
}

pub fn run_job_file_with_runner(job_file: &Path, runner: &mut dyn CompactRunner) -> io::Result<()> {
    if !job_file.is_absolute() {
        return Err(io::Error::new(io::ErrorKind::InvalidInput, "job path must be absolute"));
    }
    let bytes = fs::read(job_file)?;
    let job: CompactJob =
        serde_json::from_slice(&bytes).map_err(|_| io::Error::new(io::ErrorKind::InvalidData, "invalid job"))?;
    if !validate_job(&job) {
        return Err(io::Error::new(io::ErrorKind::InvalidInput, "invalid job"));
    }
    let work_dir = job_file.parent().unwrap_or_else(|| Path::new("."));
    let result = execute_compact_job_with(&job, runner, work_dir).map_err(|_| io::Error::other("compact failed"))?;
    let bytes = serde_json::to_vec(&result).map_err(io::Error::other)?;
    write_atomic(&result_file_for(job_file), &bytes)
}

pub fn run_job_file_and_write_result(job_file: &Path) -> io::Result<()> {
    run_job_file_with_runner(job_file, &mut SystemRunner)
}

/// Ponto de entrada headless do worker de compactação (antes do Tauri).
pub fn parse_compact_worker_cli(args: &[String]) -> Option<i32> {
    let pos = args.iter().position(|arg| arg == COMPACT_ARG)?;
    let Some(job_path) = args.get(pos + 1) else {
        return Some(2);
    };
    let path = PathBuf::from(job_path);
    if !path.is_absolute() {
        return Some(2);
    }
    Some(if run_job_file_and_write_result(&path).is_ok() {
        0
    } else {
        1
    })
}

// ---------- Processo principal (lança elevado e espera resultado) ----------

pub trait CompactLauncher {
    fn launch(&self, exe: &Path, job_file: &Path) -> Result<Box<dyn ProcessHandle>, LaunchError>;
}

pub struct SystemCompactLauncher;

impl CompactLauncher for SystemCompactLauncher {
    fn launch(&self, exe: &Path, job_file: &Path) -> Result<Box<dyn ProcessHandle>, LaunchError> {
        let params = format!(
            "{COMPACT_ARG} \"{}\"",
            job_file.to_string_lossy().replace('"', "\\\"")
        );
        elevation::launch_elevated_args(exe, &params)
    }
}

pub struct CompactRunOptions {
    pub jobs_dir: PathBuf,
    pub executable: PathBuf,
    pub timeout: Duration,
    pub poll_interval: Duration,
}

impl Default for CompactRunOptions {
    fn default() -> Self {
        Self {
            jobs_dir: elevation::default_jobs_dir()
                .unwrap_or_else(|_| std::env::temp_dir().join("CleanaratorJobs")),
            executable: std::env::current_exe().unwrap_or_default(),
            timeout: Duration::from_secs(DEFAULT_TIMEOUT_SECS),
            poll_interval: Duration::from_millis(150),
        }
    }
}

fn cleanup_stale_jobs(jobs_dir: &Path) {
    let Ok(entries) = fs::read_dir(jobs_dir) else {
        return;
    };
    let cutoff = Duration::from_secs(ORPHAN_RETENTION_SECS);
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        if !(name.starts_with("vhdx-") && name.ends_with(".json")) {
            continue;
        }
        let age = entry
            .metadata()
            .and_then(|m| m.modified())
            .ok()
            .and_then(|m| SystemTime::now().duration_since(m).ok());
        if age.is_some_and(|a| a > cutoff) {
            let _ = fs::remove_file(entry.path());
        }
    }
}

fn failed_result(status: CompactStatus, disk: &VhdxDisk, job: &CompactJob) -> CompactRunResult {
    CompactRunResult {
        status,
        disk_id: disk.id.clone(),
        path: disk.path.clone(),
        strategy: job.plan.strategy,
        before_bytes: disk.size_bytes,
        after_bytes: disk.size_bytes,
        saved_bytes: 0,
        steps: Vec::new(),
    }
}

pub fn run_compact(disk: VhdxDisk) -> CompactRunResult {
    run_compact_with(
        disk,
        &CompactRunOptions::default(),
        &SystemCompactLauncher,
        default_hyper_v(),
    )
}

pub fn run_compact_with<L: CompactLauncher>(
    disk: VhdxDisk,
    opts: &CompactRunOptions,
    launcher: &L,
    hyper_v_available: bool,
) -> CompactRunResult {
    let job = new_compact_job(disk.clone(), hyper_v_available);
    if !validate_job(&job) {
        return failed_result(CompactStatus::InvalidDisk, &disk, &job);
    }
    if fs::create_dir_all(&opts.jobs_dir).is_err() {
        return failed_result(CompactStatus::LaunchFailed, &disk, &job);
    }
    cleanup_stale_jobs(&opts.jobs_dir);
    let job_file = opts.jobs_dir.join(format!("vhdx-{}.json", job.id));
    let Ok(bytes) = serde_json::to_vec(&job) else {
        return failed_result(CompactStatus::LaunchFailed, &disk, &job);
    };
    if write_atomic(&job_file, &bytes).is_err() {
        let _ = fs::remove_file(&job_file);
        return failed_result(CompactStatus::LaunchFailed, &disk, &job);
    }
    let handle = match launcher.launch(&opts.executable, &job_file) {
        Ok(handle) => handle,
        Err(err) => {
            let _ = fs::remove_file(&job_file);
            let status = match err {
                LaunchError::UacDeclined => CompactStatus::UacDeclined,
                LaunchError::LaunchFailed => CompactStatus::LaunchFailed,
            };
            return failed_result(status, &disk, &job);
        }
    };
    let _handle = handle;
    let result_file = result_file_for(&job_file);
    let started = Instant::now();
    loop {
        if let Some(result) = read_valid_result(&result_file, &job.id) {
            let _ = fs::remove_file(&job_file);
            let _ = fs::remove_file(&result_file);
            return CompactRunResult {
                status: result.status,
                disk_id: disk.id,
                path: disk.path,
                strategy: job.plan.strategy,
                before_bytes: result.before_bytes,
                after_bytes: result.after_bytes,
                saved_bytes: result.before_bytes.saturating_sub(result.after_bytes),
                steps: result.steps,
            };
        }
        if _handle.has_exited() {
            thread::sleep(Duration::from_millis(50).min(opts.poll_interval));
            if let Some(result) = read_valid_result(&result_file, &job.id) {
                let _ = fs::remove_file(&job_file);
                let _ = fs::remove_file(&result_file);
                return CompactRunResult {
                    status: result.status,
                    disk_id: disk.id,
                    path: disk.path,
                    strategy: job.plan.strategy,
                    before_bytes: result.before_bytes,
                    after_bytes: result.after_bytes,
                    saved_bytes: result.before_bytes.saturating_sub(result.after_bytes),
                    steps: result.steps,
                };
            }
            let _ = fs::remove_file(&job_file);
            return failed_result(CompactStatus::WorkerFailed, &disk, &job);
        }
        if started.elapsed() >= opts.timeout {
            // Não matamos o worker nem o diskpart.
            let _ = fs::remove_file(&job_file);
            return failed_result(CompactStatus::TimedOut, &disk, &job);
        }
        thread::sleep(opts.poll_interval);
    }
}

fn read_valid_result(result_file: &Path, expected_id: &str) -> Option<CompactJobResult> {
    if plain_metadata(result_file).is_err() {
        return None;
    }
    let bytes = fs::read(result_file).ok()?;
    let parsed: CompactJobResult = serde_json::from_slice(&bytes).ok()?;
    (parsed.id == expected_id).then_some(parsed)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;

    fn tmp(name: &str) -> PathBuf {
        static N: AtomicU64 = AtomicU64::new(0);
        let n = N.fetch_add(1, Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!(
            "cleanarator-vhdx-{name}-{}-{n}",
            std::process::id()
        ));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn disk_at(path: &Path, kind: VhdxKind, size: u64) -> VhdxDisk {
        VhdxDisk {
            id: disk_id(&path.to_string_lossy()),
            label: "Teste".into(),
            path: path.to_string_lossy().into_owned(),
            size_bytes: size,
            kind,
            distro_name: None,
            distro_state: None,
            sparse_supported: false,
        }
    }

    #[test]
    fn discovers_wsl_packages_and_docker_disks() {
        let local = tmp("discover");
        let ubuntu = local
            .join(r"Packages\CanonicalGroupLimited.Ubuntu22.04LTS_79rhkp1fndgsc\LocalState\ext4.vhdx");
        let debian = local.join(r"Packages\TheDebianProject.DebianGNULinux_abc\LocalState\ext4.vhdx");
        let docker = local.join(r"Docker\wsl\disk\docker_data.vhdx");
        let decoy = local.join(r"Packages\SemVhdx\LocalState\other.txt");
        for (path, size) in [(&ubuntu, 100u64), (&debian, 50), (&docker, 200), (&decoy, 10)] {
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, vec![0u8; size as usize]).unwrap();
        }
        let disks = discover_vhdx_in(&local);
        assert_eq!(disks.len(), 3, "só vhdx reais: {disks:?}");
        assert_eq!(disks[0].kind, VhdxKind::DockerDesktop);
        assert_eq!(disks[0].label, "Docker Desktop");
        assert_eq!(disks[0].size_bytes, 200);
        assert_eq!(disks[1].label, "Ubuntu22.04LTS");
        assert_eq!(disks[1].kind, VhdxKind::Wsl);
        assert_eq!(disks[2].label, "DebianGNULinux");
        assert!(disks.iter().all(|d| d.id.len() == 16));
        // Ordenado por tamanho desc.
        assert!(disks[0].size_bytes >= disks[1].size_bytes);
        fs::remove_dir_all(&local).ok();
    }

    #[test]
    fn compact_plan_uses_diskpart_or_optimize_vhd_and_never_deletes() {
        let base = tmp("plan");
        let wsl = disk_at(&base.join("ext4.vhdx"), VhdxKind::Wsl, 10);
        let docker = disk_at(&base.join("docker_data.vhdx"), VhdxKind::DockerDesktop, 10);

        let plan = build_compact_plan(&wsl, false);
        assert_eq!(plan.strategy, CompactStrategy::Diskpart);
        assert!(plan.requires_admin);
        assert_eq!(plan.steps, vec![CompactStep::WslShutdown, CompactStep::DiskpartCompact]);

        let plan = build_compact_plan(&wsl, true);
        assert_eq!(plan.strategy, CompactStrategy::OptimizeVhd);
        assert_eq!(plan.steps, vec![CompactStep::WslShutdown, CompactStep::OptimizeVhd]);

        let plan = build_compact_plan(&docker, false);
        assert_eq!(plan.steps, vec![CompactStep::DiskpartCompact], "Docker não precisa de wsl --shutdown");

        let script = diskpart_script(&wsl.path);
        assert!(script.contains(&format!("select vdisk file=\"{}\"", wsl.path)));
        assert!(script.contains("attach vdisk readonly"));
        assert!(script.contains("compact vdisk"));
        assert!(script.contains("detach vdisk"));
        // Só comandos de leitura/compactação: nenhum verbo destrutivo.
        let allowed = ["select ", "attach ", "compact ", "detach ", "exit"];
        for line in script.lines().filter(|l| !l.trim().is_empty()) {
            let lower = line.trim_start().to_ascii_lowercase();
            assert!(
                allowed.iter().any(|prefix| lower.starts_with(prefix)),
                "comando inesperado no script diskpart: {line}"
            );
        }
        assert_eq!(
            optimize_vhd_command(r"C:\a'b.vhdx"),
            "Optimize-VHD -Path 'C:\\a''b.vhdx' -Mode Full"
        );

        // Deteção Hyper-V por presença do módulo.
        let root = tmp("hyperv");
        assert!(!detect_hyper_v(&root));
        let module = root.join(r"System32\WindowsPowerShell\v1.0\Modules\Hyper-V\Hyper-V.psm1");
        fs::create_dir_all(module.parent().unwrap()).unwrap();
        fs::write(&module, b"#").unwrap();
        assert!(detect_hyper_v(&root));
        fs::remove_dir_all(&base).ok();
        fs::remove_dir_all(&root).ok();
    }

    #[test]
    fn worker_runs_diskpart_script_and_reports_before_after() {
        let base = tmp("worker");
        let vhdx = base.join("ext4.vhdx");
        fs::write(&vhdx, vec![0u8; 16]).unwrap();
        let disk = disk_at(&vhdx, VhdxKind::Wsl, 16);
        let job = new_compact_job(disk.clone(), false);
        struct SeqRunner {
            calls: Vec<(String, Vec<String>)>,
            script: String,
            size: u64,
        }
        impl CompactRunner for SeqRunner {
            fn run(&mut self, program: &str, args: &[String], _: u64) -> (bool, Option<i32>) {
                self.calls.push((program.to_string(), args.to_vec()));
                if program == "diskpart.exe" {
                    self.size = 400;
                }
                (true, Some(0))
            }
            fn file_size(&self, _: &Path) -> u64 {
                self.size
            }
            fn write_script(&mut self, dir: &Path, content: &str) -> io::Result<PathBuf> {
                self.script = content.to_string();
                let file = dir.join("script.txt");
                fs::write(&file, content)?;
                Ok(file)
            }
        }
        let mut seq = SeqRunner {
            calls: Vec::new(),
            script: String::new(),
            size: 1000,
        };
        let result = execute_compact_job_with(&job, &mut seq, &base).unwrap();
        assert_eq!(result.status, CompactStatus::Completed);
        assert_eq!(result.before_bytes, 1000);
        assert_eq!(result.after_bytes, 400);
        assert_eq!(result.steps.len(), 2);
        assert_eq!(seq.calls[0].0, "wsl.exe");
        assert_eq!(seq.calls[0].1, vec!["--shutdown".to_string()]);
        assert_eq!(seq.calls[1].0, "diskpart.exe");
        assert_eq!(seq.calls[1].1[0], "/s");
        assert!(seq.script.contains("attach vdisk readonly"));
        assert!(seq.script.contains("compact vdisk"));
        assert!(seq.script.contains("detach vdisk"));
        assert!(!seq.script.contains("delete"));

        // Optimize-VHD quando Hyper-V existe.
        let job_hv = new_compact_job(disk.clone(), true);
        struct HvRunner {
            calls: Vec<(String, Vec<String>)>,
        }
        impl CompactRunner for HvRunner {
            fn run(&mut self, program: &str, args: &[String], _: u64) -> (bool, Option<i32>) {
                self.calls.push((program.to_string(), args.to_vec()));
                (true, Some(0))
            }
            fn file_size(&self, _: &Path) -> u64 {
                16
            }
            fn write_script(&mut self, dir: &Path, content: &str) -> io::Result<PathBuf> {
                let file = dir.join("s.txt");
                fs::write(&file, content)?;
                Ok(file)
            }
        }
        let mut hv = HvRunner { calls: Vec::new() };
        let out = execute_compact_job_with(&job_hv, &mut hv, &base).unwrap();
        assert_eq!(out.status, CompactStatus::Completed);
        assert_eq!(hv.calls[1].0, "powershell.exe");
        assert!(hv.calls[1].1.iter().any(|a| a.contains("Optimize-VHD -Path") && a.contains("-Mode Full")));

        // Falha num passo → WorkerFailed e tamanhos reais mantidos.
        let job_fail = new_compact_job(disk_at(&vhdx, VhdxKind::DockerDesktop, 16), false);
        struct FailRunner;
        impl CompactRunner for FailRunner {
            fn run(&mut self, _: &str, _: &[String], _: u64) -> (bool, Option<i32>) {
                (false, Some(1))
            }
            fn file_size(&self, _: &Path) -> u64 {
                16
            }
            fn write_script(&mut self, dir: &Path, content: &str) -> io::Result<PathBuf> {
                let file = dir.join("f.txt");
                fs::write(&file, content)?;
                Ok(file)
            }
        }
        let failed = execute_compact_job_with(&job_fail, &mut FailRunner, &base).unwrap();
        assert_eq!(failed.status, CompactStatus::WorkerFailed);
        assert_eq!(failed.steps[0].ok, false);
        fs::remove_dir_all(&base).ok();
    }

    #[test]
    fn end_to_end_compact_launcher_roundtrip_with_fake_worker() {
        let base = tmp("e2e");
        let vhdx = base.join("docker_data.vhdx");
        fs::write(&vhdx, vec![0u8; 32]).unwrap();
        let disk = disk_at(&vhdx, VhdxKind::DockerDesktop, 32);
        let opts = CompactRunOptions {
            jobs_dir: base.join("jobs"),
            executable: std::env::current_exe().unwrap(),
            timeout: Duration::from_secs(5),
            poll_interval: Duration::from_millis(10),
        };
        struct DeadHandle;
        impl ProcessHandle for DeadHandle {
            fn has_exited(&self) -> bool {
                true
            }
        }
        struct SharedState {
            calls: Mutex<Vec<(String, Vec<String>)>>,
            script: Mutex<String>,
            size: Mutex<u64>,
        }
        struct SharedRunner<'a>(&'a SharedState);
        impl CompactRunner for SharedRunner<'_> {
            fn run(&mut self, program: &str, args: &[String], _: u64) -> (bool, Option<i32>) {
                self.0.calls.lock().unwrap().push((program.to_string(), args.to_vec()));
                if program == "diskpart.exe" {
                    *self.0.size.lock().unwrap() = 10;
                }
                (true, Some(0))
            }
            fn file_size(&self, _: &Path) -> u64 {
                *self.0.size.lock().unwrap()
            }
            fn write_script(&mut self, dir: &Path, content: &str) -> io::Result<PathBuf> {
                *self.0.script.lock().unwrap() = content.to_string();
                fs::create_dir_all(dir)?;
                let file = dir.join("dp.txt");
                fs::write(&file, content)?;
                Ok(file)
            }
        }
        struct FakeLauncher<'a>(&'a SharedState);
        impl CompactLauncher for FakeLauncher<'_> {
            fn launch(&self, _exe: &Path, job_file: &Path) -> Result<Box<dyn ProcessHandle>, LaunchError> {
                run_job_file_with_runner(job_file, &mut SharedRunner(self.0))
                    .map_err(|_| LaunchError::LaunchFailed)?;
                Ok(Box::new(DeadHandle))
            }
        }
        let state = SharedState {
            calls: Mutex::new(Vec::new()),
            script: Mutex::new(String::new()),
            size: Mutex::new(100),
        };
        let out = run_compact_with(disk, &opts, &FakeLauncher(&state), false);
        assert_eq!(out.status, CompactStatus::Completed, "{out:?}");
        assert_eq!(out.before_bytes, 100);
        assert_eq!(out.after_bytes, 10);
        assert_eq!(out.saved_bytes, 90);
        assert_eq!(out.strategy, CompactStrategy::Diskpart);
        let calls = state.calls.lock().unwrap();
        assert_eq!(calls.len(), 1);
        assert_eq!(calls[0].0, "diskpart.exe");
        assert!(state.script.lock().unwrap().contains("compact vdisk"));
        let leftover: Vec<_> = fs::read_dir(&opts.jobs_dir).unwrap().flatten().collect();
        assert!(leftover.is_empty(), "job/resultado limpos: {leftover:?}");
        fs::remove_dir_all(&base).ok();
    }

    #[test]
    fn uac_declined_timeout_and_invalid_disk_are_typed() {
        let base = tmp("errors");
        let vhdx = base.join("ext4.vhdx");
        fs::write(&vhdx, b"x").unwrap();
        let disk = disk_at(&vhdx, VhdxKind::Wsl, 1);
        let opts = CompactRunOptions {
            jobs_dir: base.join("jobs"),
            executable: std::env::current_exe().unwrap(),
            timeout: Duration::from_millis(60),
            poll_interval: Duration::from_millis(10),
        };
        struct Decline;
        impl CompactLauncher for Decline {
            fn launch(&self, _: &Path, _: &Path) -> Result<Box<dyn ProcessHandle>, LaunchError> {
                Err(LaunchError::UacDeclined)
            }
        }
        let out = run_compact_with(disk.clone(), &opts, &Decline, false);
        assert_eq!(out.status, CompactStatus::UacDeclined);
        assert_eq!(out.saved_bytes, 0);
        assert!(fs::read_dir(&opts.jobs_dir).unwrap().next().is_none(), "job removido");

        struct Never;
        impl ProcessHandle for Never {
            fn has_exited(&self) -> bool {
                false
            }
        }
        struct Hang;
        impl CompactLauncher for Hang {
            fn launch(&self, _: &Path, _: &Path) -> Result<Box<dyn ProcessHandle>, LaunchError> {
                Ok(Box::new(Never))
            }
        }
        let started = Instant::now();
        let out = run_compact_with(disk.clone(), &opts, &Hang, false);
        assert_eq!(out.status, CompactStatus::TimedOut);
        assert!(started.elapsed() < Duration::from_secs(3));
        assert!(fs::read_dir(&opts.jobs_dir).unwrap().next().is_none());

        // Disco inválido (não .vhdx) → InvalidDisk sem lançar.
        let bad = VhdxDisk {
            id: "x".into(),
            label: "x".into(),
            path: r"C:\nao\e\vhdx.txt".into(),
            size_bytes: 1,
            kind: VhdxKind::Wsl,
            distro_name: None,
            distro_state: None,
            sparse_supported: false,
        };
        struct CountLauncher(std::sync::atomic::AtomicUsize);
        impl CompactLauncher for CountLauncher {
            fn launch(&self, _: &Path, _: &Path) -> Result<Box<dyn ProcessHandle>, LaunchError> {
                self.0.fetch_add(1, Ordering::SeqCst);
                Err(LaunchError::LaunchFailed)
            }
        }
        let counter = CountLauncher(std::sync::atomic::AtomicUsize::new(0));
        let out = run_compact_with(bad, &opts, &counter, false);
        assert_eq!(out.status, CompactStatus::InvalidDisk);
        assert_eq!(counter.0.load(Ordering::SeqCst), 0);

        // Job com aspas no caminho ou extensão errada é rejeitado.
        let mut job = new_compact_job(disk, false);
        assert!(validate_job(&job));
        job.disk.path = format!("C:\\a{}b.vhdx", '"');
        assert!(!validate_job(&job));
        let mut job2 = new_compact_job(disk_at(&vhdx, VhdxKind::Wsl, 1), false);
        job2.plan.steps = vec![CompactStep::WslShutdown, CompactStep::OptimizeVhd];
        assert!(!validate_job(&job2), "estratégia diskpart com passo Optimize-VHD inválido");
        fs::remove_dir_all(&base).ok();
    }

    #[test]
    fn cli_parser_handles_missing_or_relative_paths() {
        assert_eq!(parse_compact_worker_cli(&["app.exe".into()]), None);
        assert_eq!(parse_compact_worker_cli(&["app.exe".into(), COMPACT_ARG.into()]), Some(2));
        assert_eq!(
            parse_compact_worker_cli(&["app.exe".into(), COMPACT_ARG.into(), "rel.json".into()]),
            Some(2)
        );
        let missing = tmp("cli").join("missing.json");
        assert_eq!(
            parse_compact_worker_cli(&[
                "app.exe".into(),
                COMPACT_ARG.into(),
                missing.to_string_lossy().into_owned(),
            ]),
            Some(1)
        );
    }

    #[test]
    fn parses_wsl_list_version_and_utf16_output() {
        let list = parse_wsl_list(
            "  NAME            STATE           VERSION\r\n* Ubuntu-22.04    Running         2\r\n  Debian          Stopped         2\r\n",
        );
        assert_eq!(list.get("Ubuntu-22.04").map(String::as_str), Some("Running"));
        assert_eq!(list.get("Debian").map(String::as_str), Some("Stopped"));
        let quiet = parse_wsl_list("Ubuntu-22.04\nDebian\n");
        assert_eq!(quiet.len(), 2);
        assert!(quiet.values().all(|state| state == "Stopped"));

        assert!(wsl_version_supports_sparse("WSL version: 2.5.7.0"));
        assert!(wsl_version_supports_sparse("2.4.0.0"));
        assert!(!wsl_version_supports_sparse("WSL version: 2.3.26.0"));
        assert!(!wsl_version_supports_sparse(""));
        assert!(is_safe_distro_name("Ubuntu-22.04"));
        assert!(!is_safe_distro_name("--shutdown"));
        assert!(!is_safe_distro_name("Ubuntu\" && calc"));

        let mut utf16 = vec![0xFF, 0xFE];
        for unit in "Ubuntu-22.04\r\n".encode_utf16() {
            utf16.extend_from_slice(&unit.to_le_bytes());
        }
        assert_eq!(decode_wsl_output(&utf16), "Ubuntu-22.04\r\n");
        assert_eq!(decode_wsl_output(b"Ubuntu-22.04\n"), "Ubuntu-22.04\n");
    }

    #[test]
    fn lxss_enrichment_and_sparse_plan_stay_within_safe_steps() {
        let local = tmp("lxss");
        let base = local.join(r"Packages\UbuntuPkg\LocalState");
        fs::create_dir_all(&base).unwrap();
        fs::write(base.join("ext4.vhdx"), vec![0u8; 64]).unwrap();
        let disks = discover_vhdx_in(&local);
        let entries = vec![LxssEntry {
            distro_name: Some("Ubuntu-22.04".into()),
            base_path: base.to_string_lossy().into_owned(),
            state: Some(2),
        }];
        let mut states = std::collections::HashMap::new();
        states.insert("Ubuntu-22.04".into(), "Running".into());
        let enriched = enrich_with_lxss(disks, &entries, &states, true);
        assert_eq!(enriched.len(), 1);
        assert_eq!(enriched[0].label, "Ubuntu-22.04");
        assert_eq!(enriched[0].distro_state.as_deref(), Some("Running"));
        assert!(enriched[0].sparse_supported);

        let plan = build_compact_plan(&enriched[0], false);
        assert_eq!(
            plan.steps,
            vec![
                CompactStep::WslFstrim,
                CompactStep::WslShutdown,
                CompactStep::DiskpartCompact,
                CompactStep::WslSetSparse,
            ]
        );
        let job = new_compact_job(enriched[0].clone(), false);
        assert!(validate_job(&job));

        struct SparseRunner(Vec<String>);
        impl CompactRunner for SparseRunner {
            fn run(&mut self, program: &str, args: &[String], _: u64) -> (bool, Option<i32>) {
                self.0.push(format!("{program} {}", args.join(" ")));
                (true, Some(0))
            }
            fn file_size(&self, _: &Path) -> u64 {
                0
            }
            fn write_script(&mut self, _: &Path, _: &str) -> io::Result<PathBuf> {
                Ok(PathBuf::new())
            }
        }
        let mut runner = SparseRunner(Vec::new());
        assert!(enable_sparse_for(&enriched[0], &mut runner).0);
        assert_eq!(
            runner.0,
            vec!["wsl.exe --manage Ubuntu-22.04 --set-sparse true"]
        );
        fs::remove_dir_all(&local).ok();
    }
}

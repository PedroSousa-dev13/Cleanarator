// M0.1 — Elevação por ação.
//
// A app arranca e corre como utilizador normal (sem manifest
// `requireAdministrator`). Apenas lotes confirmados de itens marcados como
// "requer administrador" são executados por um relançamento elevado do próprio
// executável com `runas` e um job JSON em ficheiro.
//
// Regras de segurança:
// - O worker headless (`--elevated-job <ficheiro>`) corre ANTES do Tauri (sem
//   WebView/janela) e só executa ações tipadas de remoção (ficheiros + chaves
//   de desinstalação do registo) — nunca comandos arbitrários.
// - A blocklist e o `reg export` obrigatório voltam a ser verificados dentro
//   do processo elevado, mesmo que o ficheiro do job seja adulterado.
// - O timeout do pai NUNCA mata o processo elevado (invariante 5): apenas
//   deixa de esperar e devolve estado `TimedOut` próprio.
// - Resultado escrito por escrita atómica (`.tmp` → rename), com verificação
//   do `id` do job.
// - Modo `Simulate` nunca passa por elevação (corre local, sem escrita em disco).

use crate::core::delete::{
    DeleteItemResult, DeleteMode, DeleteReason, DeleteStatus, delete_items, make_result,
};
use crate::core::delete::blocklist::Blocklist;
use crate::core::install_guard;
use crate::core::residuals::{RegistryTarget, delete_registry_residuals};
use crate::core::restore_point::{
    self, ProtectionProbe, ProtectionState, RestorePointRequest, RestorePointRunner,
    RestorePointStatus,
};
use crate::core::settings::{self, ExclusionList};
use serde::{Deserialize, Serialize};
use std::fs;
use std::io;
use std::path::{Component, Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

pub const JOB_VERSION: u32 = 1;
pub const JOB_ARG: &str = "--elevated-job";
pub const DEFAULT_TIMEOUT_SECS: u64 = 300;
const MAX_ITEMS_PER_JOB: usize = 10_000;
const ORPHAN_RETENTION_SECS: u64 = 24 * 60 * 60;

#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug)]
#[serde(rename_all = "camelCase")]
pub enum ActionId {
    UserTemp,
    SystemTemp,
    WindowsUpdateTemp,
    BrowserCache,
    RecycleBin,
    DeveloperCache,
    ProgramFilesResidual,
    RegistryHkcuResidual,
    RegistryHklmResidual,
}

#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug)]
#[serde(rename_all = "camelCase")]
pub struct ActionCapability {
    pub action: ActionId,
    pub requires_admin: bool,
}

pub fn needs_admin(action: ActionId) -> bool {
    matches!(
        action,
        ActionId::SystemTemp
            | ActionId::WindowsUpdateTemp
            | ActionId::ProgramFilesResidual
            | ActionId::RegistryHklmResidual
    )
}

/// Tabela de capacidades por ação para a UI marcar "Requer administrador"
/// antes de o utilizador clicar (M0.1).
pub fn action_capabilities() -> Vec<ActionCapability> {
    use ActionId::*;
    [
        UserTemp,
        SystemTemp,
        WindowsUpdateTemp,
        BrowserCache,
        RecycleBin,
        DeveloperCache,
        ProgramFilesResidual,
        RegistryHkcuResidual,
        RegistryHklmResidual,
    ]
    .into_iter()
    .map(|action| ActionCapability {
        action,
        requires_admin: needs_admin(action),
    })
    .collect()
}

/// True quando o caminho está sob `Windows\Temp` ou `Windows\SoftwareDistribution\Download`.
pub fn path_requires_admin(path: &str, system_root: &Path) -> bool {
    let target = normalize_components(Path::new(path));
    let root = normalize_components(system_root);
    let rel = &target[common_prefix_len(&root, &target)..];
    if root.len() > target.len() || rel.is_empty() {
        return false;
    }
    if rel.len() < 2 {
        return false;
    }
    let first = rel[0].as_str();
    let second = rel[1].as_str();
    (first == "temp") || (rel.len() >= 3 && first == "softwaredistribution" && second == "download")
}

fn normalize_components(path: &Path) -> Vec<String> {
    let mut out = Vec::new();
    for comp in path.components() {
        match comp {
            Component::Prefix(p) => out.push(p.as_os_str().to_string_lossy().to_ascii_lowercase()),
            Component::RootDir => out.push("\\".into()),
            Component::Normal(s) => out.push(s.to_string_lossy().to_ascii_lowercase()),
            _ => {}
        }
    }
    out
}

fn common_prefix_len(a: &[String], b: &[String]) -> usize {
    let mut i = 0;
    while i < a.len() && i < b.len() && a[i] == b[i] {
        i += 1;
    }
    i
}

// ---------- Job e resultado ----------

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct ElevatedJob {
    pub version: u32,
    pub id: String,
    pub paths: Vec<String>,
    pub registry_targets: Vec<RegistryTarget>,
    pub mode: DeleteMode,
    /// Snapshot das exclusões no momento do lote (o worker faz união com as
    /// definições em disco — nunca basta omitir este campo para contornar).
    #[serde(default)]
    pub exclusions: Vec<String>,
    /// M6.1: ponto de restauro a criar ANTES das remoções (mesmo job elevado →
    /// um único UAC). O worker revalida a descrição e a proteção do Sistema.
    #[serde(default)]
    pub restore_point: Option<RestorePointRequest>,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct ElevatedJobResult {
    pub id: String,
    pub results: Vec<DeleteItemResult>,
    /// M6.1: desfecho tipado do ponto de restauro (só quando pedido no job).
    /// `serde(default)` mantém compatibilidade com resultados antigos.
    #[serde(default)]
    pub restore_point: Option<RestorePointStatus>,
}

#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug)]
#[serde(rename_all = "camelCase")]
pub enum ElevationStatus {
    Completed,
    UacDeclined,
    TimedOut,
    LaunchFailed,
    WorkerFailed,
    InvalidJob,
}

#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct ElevatedRunResult {
    pub status: ElevationStatus,
    pub results: Vec<DeleteItemResult>,
    /// M6.1: desfecho tipado do ponto de restauro (só quando pedido no job).
    pub restore_point: Option<RestorePointStatus>,
}

pub fn new_job(
    paths: Vec<String>,
    registry_targets: Vec<RegistryTarget>,
    mode: DeleteMode,
    restore_point: Option<RestorePointRequest>,
) -> ElevatedJob {
    ElevatedJob {
        version: JOB_VERSION,
        id: new_job_id(),
        paths,
        registry_targets,
        mode,
        exclusions: Vec::new(),
        // A descrição é sanitizada no núcleo — o Rust é a fonte de verdade do
        // que corre no worker (texto PT-PT vem da UI via messages.ts).
        restore_point: restore_point.map(|request| RestorePointRequest {
            description: crate::core::restore_point::sanitize_description(&request.description),
        }),
    }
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

pub fn validate_job(job: &ElevatedJob) -> bool {
    if job.version != JOB_VERSION || !is_valid_job_id(&job.id) {
        return false;
    }
    if job.mode == DeleteMode::Simulate {
        return false;
    }
    let total = job.paths.len() + job.registry_targets.len();
    if total == 0 || total > MAX_ITEMS_PER_JOB {
        return false;
    }
    // M6.1: o worker revalida a descrição do ponto de restauro (job adulterado
    // ou antigo não consegue injetar comandos via descrição).
    if let Some(request) = &job.restore_point {
        if !restore_point::is_valid_description(&request.description) {
            return false;
        }
    }
    job.paths.iter().all(|p| {
        let trimmed = p.trim();
        !trimmed.is_empty() && !trimmed.contains('\0') && Path::new(trimmed).is_absolute()
    }) && job.registry_targets.iter().all(|t| match t {
        RegistryTarget::Key { path } => {
            let trimmed = path.trim();
            !trimmed.is_empty() && trimmed.len() <= 1024 && !trimmed.contains('\0')
        }
        RegistryTarget::Value { key, name } => {
            let key = key.trim();
            let name = name.trim();
            !key.is_empty()
                && key.len() <= 1024
                && !key.contains('\0')
                && !name.is_empty()
                && name.len() <= 512
                && !name.contains(['\\', '\0'])
        }
    })
}

pub fn default_jobs_dir() -> io::Result<PathBuf> {
    let local = std::env::var_os("LOCALAPPDATA")
        .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "LOCALAPPDATA missing"))?;
    Ok(PathBuf::from(local).join(r"Cleanarator\Jobs"))
}

pub fn job_file_path(jobs_dir: &Path, id: &str) -> PathBuf {
    jobs_dir.join(format!("{id}.json"))
}

pub fn result_file_for(job_file: &Path) -> PathBuf {
    let parent = job_file.parent().unwrap_or_else(|| Path::new(""));
    let stem = job_file
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_else(|| "job".into());
    parent.join(format!("{stem}.result.json"))
}

/// Escrita atómica: `.tmp` exclusivo deste processo seguido de rename.
/// O ficheiro final nunca é pré-existente (IDs únicos por job).
fn write_json_atomic<T: Serialize>(target: &Path, value: &T) -> io::Result<()> {
    let parent = target.parent().ok_or_else(|| {
        io::Error::new(io::ErrorKind::InvalidInput, "target without parent")
    })?;
    fs::create_dir_all(parent)?;
    let name = target.file_name().unwrap().to_string_lossy().into_owned();
    let tmp = parent.join(format!(".{name}.{}.tmp", std::process::id()));
    let bytes = serde_json::to_vec(value).map_err(io::Error::other)?;
    let write_result = (|| {
        fs::write(&tmp, &bytes)?;
        fs::rename(&tmp, target)?;
        Ok(())
    })();
    if write_result.is_err() {
        let _ = fs::remove_file(&tmp);
    }
    write_result
}

fn cleanup_stale_files(jobs_dir: &Path) {
    let Ok(entries) = fs::read_dir(jobs_dir) else {
        return;
    };
    let cutoff = Duration::from_secs(ORPHAN_RETENTION_SECS);
    for entry in entries.flatten() {
        let path = entry.path();
        let name = entry.file_name().to_string_lossy().into_owned();
        if !(name.ends_with(".json") || name.ends_with(".tmp")) {
            continue;
        }
        let age = entry
            .metadata()
            .and_then(|m| m.modified())
            .ok()
            .and_then(|m| SystemTime::now().duration_since(m).ok());
        if age.is_some_and(|a| a > cutoff) {
            let _ = fs::remove_file(path);
        }
    }
}

// ---------- Lançador injetável (testável sem UAC real) ----------

pub trait ProcessHandle {
    fn has_exited(&self) -> bool;
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum LaunchError {
    UacDeclined,
    LaunchFailed,
}

pub trait ElevatedLauncher {
    fn launch(&self, exe: &Path, job_file: &Path) -> Result<Box<dyn ProcessHandle>, LaunchError>;
}

pub struct ElevatedRunOptions {
    pub jobs_dir: PathBuf,
    pub executable: PathBuf,
    pub timeout: Duration,
    pub poll_interval: Duration,
}

impl Default for ElevatedRunOptions {
    fn default() -> Self {
        Self {
            jobs_dir: default_jobs_dir().unwrap_or_else(|_| std::env::temp_dir().join("CleanaratorJobs")),
            executable: std::env::current_exe().unwrap_or_default(),
            timeout: Duration::from_secs(DEFAULT_TIMEOUT_SECS),
            poll_interval: Duration::from_millis(150),
        }
    }
}

pub fn run_elevated(job: ElevatedJob, mode: DeleteMode) -> ElevatedRunResult {
    let mut job = job;
    job.mode = mode;
    run_elevated_with(job, &ElevatedRunOptions::default(), &SystemLauncher)
}

pub fn run_elevated_with<L: ElevatedLauncher>(
    mut job: ElevatedJob,
    opts: &ElevatedRunOptions,
    launcher: &L,
) -> ElevatedRunResult {
    // Simulate nunca sobe privilégios nem escreve ficheiros de job.
    job.id = new_job_id();
    let parent_exclusions = settings::load_current().settings.exclusions;
    job.exclusions = settings::sanitize_list(
        job.exclusions.into_iter().chain(parent_exclusions).collect(),
        settings::MAX_LIST_ITEMS,
    );
    let expected_count = job.paths.len() + job.registry_targets.len();
    if !validate_job(&job) {
        return failed_run(ElevationStatus::InvalidJob, &job);
    }

    if let Err(_) = fs::create_dir_all(&opts.jobs_dir) {
        return failed_run(ElevationStatus::LaunchFailed, &job);
    }
    cleanup_stale_files(&opts.jobs_dir);

    let job_file = job_file_path(&opts.jobs_dir, &job.id);
    if write_json_atomic(&job_file, &job).is_err() {
        let _ = fs::remove_file(&job_file);
        return failed_run(ElevationStatus::LaunchFailed, &job);
    }

    let handle = match launcher.launch(&opts.executable, &job_file) {
        Ok(handle) => handle,
        Err(err) => {
            let _ = fs::remove_file(&job_file);
            let status = match err {
                LaunchError::UacDeclined => ElevationStatus::UacDeclined,
                LaunchError::LaunchFailed => ElevationStatus::LaunchFailed,
            };
            return failed_run(status, &job);
        }
    };
    // Mantém `_handle` vivo até sair da função para fechar o handle do Windows
    // via Drop — sem nunca terminar o processo.
    let _handle = handle;

    let result_file = result_file_for(&job_file);
    let started = Instant::now();
    loop {
        if let Some(out) = read_valid_result(&result_file, &job.id, expected_count) {
            let _ = fs::remove_file(&job_file);
            let _ = fs::remove_file(&result_file);
            return ElevatedRunResult {
                status: ElevationStatus::Completed,
                results: out.results,
                restore_point: out.restore_point,
            };
        }
        if _handle.has_exited() {
            // Pequena tolerância para leitura imediata pós-terminação (ex.: AV).
            thread::sleep(Duration::from_millis(50).min(opts.poll_interval));
            if let Some(out) = read_valid_result(&result_file, &job.id, expected_count) {
                let _ = fs::remove_file(&job_file);
                let _ = fs::remove_file(&result_file);
                return ElevatedRunResult {
                    status: ElevationStatus::Completed,
                    results: out.results,
                    restore_point: out.restore_point,
                };
            }
            let _ = fs::remove_file(&job_file);
            return failed_run(ElevationStatus::WorkerFailed, &job);
        }
        if started.elapsed() >= opts.timeout {
            // Invariante 5: NÃO matamos o processo elevado — apenas deixamos de esperar.
            let _ = fs::remove_file(&job_file);
            return failed_run(ElevationStatus::TimedOut, &job);
        }
        thread::sleep(opts.poll_interval);
    }
}

fn read_valid_result(
    result_file: &Path,
    expected_id: &str,
    expected_count: usize,
) -> Option<ElevatedJobResult> {
    if crate::core::scan::plain_metadata(result_file).is_err() {
        return None;
    }
    let bytes = fs::read(result_file).ok()?;
    let parsed: ElevatedJobResult = serde_json::from_slice(&bytes).ok()?;
    if parsed.id != expected_id || parsed.results.len() != expected_count {
        return None;
    }
    Some(parsed)
}

fn failed_run(status: ElevationStatus, job: &ElevatedJob) -> ElevatedRunResult {
    let reason = match status {
        ElevationStatus::UacDeclined => DeleteReason::ElevationUacDeclined,
        ElevationStatus::TimedOut => DeleteReason::ElevationTimedOut,
        ElevationStatus::LaunchFailed | ElevationStatus::InvalidJob => {
            DeleteReason::ElevationLaunchFailed
        }
        ElevationStatus::WorkerFailed | ElevationStatus::Completed => {
            DeleteReason::ElevationWorkerFailed
        }
    };
    let registry_paths: Vec<String> = job
        .registry_targets
        .iter()
        .map(|t| t.display_path())
        .collect();
    let results = job
        .paths
        .iter()
        .chain(registry_paths.iter())
        .map(|item| make_result(item, DeleteStatus::Failed, 0, 0, Some(reason), None))
        .collect();
    // Sem worker → o ponto de restauro nunca foi tentado (`None`, não falha
    // silenciada: os itens já carries o motivo tipado da elevação).
    ElevatedRunResult {
        status,
        results,
        restore_point: None,
    }
}

// ---------- Execução do job (no processo elevado) ----------

/// Caminho do worker elevado (M6.1): revalida o job, cria o ponto de restauro
/// pedido ANTES das remoções e executa as remoções com revalidação completa do
/// núcleo (blocklist, allowlist do registo e `reg export`). Nunca executa
/// comandos livres. `runner` e `probe` são injetáveis — os testes nunca correm
/// PowerShell real nem dependem do registo real para o restauro.
///
/// A falha do ponto de restauro NUNCA bloqueia as remoções confirmadas: o
/// desfecho tipado vai no resultado e a UI mostra-o (a rede de segurança não
/// é um bloqueio opaco — o aviso já foi dado antes do clique).
pub fn execute_worker_job(
    job: &ElevatedJob,
    runner: &mut dyn RestorePointRunner,
    probe: &dyn ProtectionProbe,
) -> Result<(Vec<DeleteItemResult>, Option<RestorePointStatus>), ()> {
    // Revalidação antes de qualquer efeito (mesmo com job adulterado).
    if !validate_job(job) {
        return Err(());
    }
    let restore_outcome = match &job.restore_point {
        Some(request) => {
            let state = probe.state();
            let status = match state {
                // Proteção desativada entre a UI e o worker: estado tipado;
                // as remoções procedem (o aviso já foi dado na UI).
                ProtectionState::Disabled => RestorePointStatus::ProtectionDisabled,
                // `Unknown` também tenta: o Checkpoint-Computer é o sinal
                // definitivo e devolve estado tipado se o Windows recusar.
                ProtectionState::Enabled | ProtectionState::Unknown => {
                    restore_point::run_checkpoint(runner, &request.description)
                }
            };
            Some(status)
        }
        None => None,
    };
    let disk = settings::load_current().settings;
    let results = execute_job_with_exclusions(job, &ExclusionList::from_settings(&disk))?;
    Ok((results, restore_outcome))
}

/// Executa o job aplicando a união das exclusões embutidas no job com as
/// exclusões do disco — injectável nos testes para ser hermético.
pub fn execute_job_with_exclusions(
    job: &ElevatedJob,
    disk_exclusions: &ExclusionList,
) -> Result<Vec<DeleteItemResult>, ()> {
    if !validate_job(job) {
        return Err(());
    }
    let combined = ExclusionList::union(&ExclusionList::new(&job.exclusions), disk_exclusions);
    // M1.2: guarda de ascendência — nunca apagar pasta igual/ascendente da
    // InstallLocation de outro programa instalado, mesmo dentro do worker.
    let installed = install_guard::installed_program_locations();
    let guarded: std::collections::HashSet<String> = job
        .paths
        .iter()
        .filter(|p| install_guard::find_protecting_program(p, &installed).is_some())
        .cloned()
        .collect();
    let allowed: Vec<String> = job
        .paths
        .iter()
        .filter(|p| !guarded.contains(*p))
        .cloned()
        .collect();
    let allowed_results = delete_items(
        &allowed,
        job.mode,
        &Blocklist::windows_default(),
        &combined,
        |_| {},
    );
    // Correspondência 1:1 por posição: `allowed` preserva ordem e repetições
    // de `job.paths`. Agrupar por caminho num HashMap colapsaria duplicados.
    let mut allowed_iter = allowed_results.into_iter();
    let mut results: Vec<DeleteItemResult> = job
        .paths
        .iter()
        .map(|p| {
            if guarded.contains(p) {
                make_result(
                    p,
                    DeleteStatus::Protected,
                    0,
                    0,
                    Some(DeleteReason::AncestorOfInstalledProgram),
                    None,
                )
            } else {
                allowed_iter.next().unwrap_or_else(|| {
                    make_result(
                        p,
                        DeleteStatus::Failed,
                        0,
                        0,
                        Some(DeleteReason::ElevationWorkerFailed),
                        None,
                    )
                })
            }
        })
        .collect();
    results.extend(delete_registry_residuals(
        &job.registry_targets,
        job.mode,
        &combined,
    ));
    Ok(results)
}

/// Lê o job em `job_file`, executa e grava o resultado ao lado (`<id>.result.json`)
/// por rename atómico — derivado do caminho do job (funciona mesmo quando o
/// administrador elevado é outra conta e tem `%LOCALAPPDATA%` diferente).
pub fn run_job_file_and_write_result(job_file: &Path) -> io::Result<()> {
    if !job_file.is_absolute() {
        return Err(io::Error::new(io::ErrorKind::InvalidInput, "job path must be absolute"));
    }
    let bytes = fs::read(job_file)?;
    let job: ElevatedJob = serde_json::from_slice(&bytes).map_err(io::Error::other)?;
    let (results, restore_point) = execute_worker_job(
        &job,
        &mut restore_point::SystemRunner,
        &restore_point::SystemProbe,
    )
    .map_err(|_| io::Error::other("invalid job"))?;
    let out = ElevatedJobResult {
        id: job.id,
        results,
        restore_point,
    };
    write_json_atomic(&result_file_for(job_file), &out)
}

/// Ponto de entrada headless antes do Tauri. Devolve `Some(exit_code)` quando
/// a linha de comando é de worker elevado, `None` para arranque normal da GUI.
pub fn parse_worker_cli(args: &[String]) -> Option<i32> {
    let pos = args.iter().position(|arg| arg == JOB_ARG)?;
    let Some(job_path) = args.get(pos + 1) else {
        return Some(2);
    };
    let path = PathBuf::from(job_path);
    if !path.is_absolute() {
        return Some(2);
    }
    Some(if run_job_file_and_write_result(&path).is_ok() { 0 } else { 1 })
}

pub struct SystemLauncher;

/// Lança o próprio executável elevado (`runas`) com argumentos arbitrários
/// controlados pelo chamador (M0.1 usa `--elevated-job`; M3.1 usa
/// `--compact-vhdx`). Devolve um handle que NUNCA termina o processo — só o
/// fecha no Drop. Recusa de UAC → `UacDeclined`.
#[cfg(windows)]
pub fn launch_elevated_args(
    exe: &Path,
    params: &str,
) -> Result<Box<dyn ProcessHandle>, LaunchError> {
    use std::mem::size_of;
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::Foundation::{
        CloseHandle, ERROR_ACCESS_DENIED, ERROR_CANCELLED, GetLastError,
    };
    use windows_sys::Win32::System::Threading::WaitForSingleObject;
    use windows_sys::Win32::UI::Shell::{
        SEE_MASK_NOCLOSEPROCESS, SHELLEXECUTEINFOW, ShellExecuteExW,
    };

    if exe.as_os_str().is_empty() || !exe.is_absolute() {
        return Err(LaunchError::LaunchFailed);
    }

    struct WinHandle(*mut core::ffi::c_void);
    impl ProcessHandle for WinHandle {
        fn has_exited(&self) -> bool {
            if self.0.is_null() {
                return false;
            }
            // SAFETY: handle válido obtido por ShellExecuteExW com SEE_MASK_NOCLOSEPROCESS.
            unsafe { WaitForSingleObject(self.0, 0) == 0 } // WAIT_OBJECT_0
        }
    }
    impl Drop for WinHandle {
        fn drop(&mut self) {
            if !self.0.is_null() {
                // SAFETY: fecha apenas o handle, nunca termina o processo.
                unsafe { CloseHandle(self.0) };
            }
        }
    }

    let verb: Vec<u16> = "runas\0".encode_utf16().collect();
    let file_w: Vec<u16> = exe.as_os_str().encode_wide().chain(Some(0)).collect();
    let params_w: Vec<u16> = params.encode_utf16().chain(Some(0)).collect();

    let mut info = SHELLEXECUTEINFOW {
        cbSize: size_of::<SHELLEXECUTEINFOW>() as u32,
        fMask: SEE_MASK_NOCLOSEPROCESS,
        lpVerb: verb.as_ptr(),
        lpFile: file_w.as_ptr(),
        lpParameters: params_w.as_ptr(),
        nShow: 0, // SW_HIDE
        ..Default::default()
    };

    // SAFETY: todos os ponteiros UTF-16 estão vivos durante a chamada e
    // `info` tem cbSize e fMask corretos.
    let ok = unsafe { ShellExecuteExW(&mut info) };
    if ok == 0 {
        // SAFETY: leitura do último erro Win32 imediatamente após falha.
        let err = unsafe { GetLastError() };
        if err == ERROR_CANCELLED || err == ERROR_ACCESS_DENIED {
            return Err(LaunchError::UacDeclined);
        }
        if !info.hProcess.is_null() {
            unsafe { CloseHandle(info.hProcess) };
        }
        return Err(LaunchError::LaunchFailed);
    }
    if (info.hInstApp as usize) <= 32 {
        if !info.hProcess.is_null() {
            unsafe { CloseHandle(info.hProcess) };
        }
        return Err(LaunchError::LaunchFailed);
    }
    Ok(Box::new(WinHandle(info.hProcess)))
}

#[cfg(not(windows))]
pub fn launch_elevated_args(
    _exe: &Path,
    _params: &str,
) -> Result<Box<dyn ProcessHandle>, LaunchError> {
    Err(LaunchError::LaunchFailed)
}

#[cfg(windows)]
impl ElevatedLauncher for SystemLauncher {
    fn launch(&self, exe: &Path, job_file: &Path) -> Result<Box<dyn ProcessHandle>, LaunchError> {
        let params = format!("{JOB_ARG} \"{}\"", job_file.to_string_lossy().replace('"', "\\\""));
        launch_elevated_args(exe, &params)
    }
}

#[cfg(not(windows))]
impl ElevatedLauncher for SystemLauncher {
    fn launch(&self, _exe: &Path, _job_file: &Path) -> Result<Box<dyn ProcessHandle>, LaunchError> {
        Err(LaunchError::LaunchFailed)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, AtomicUsize};

    fn tmp(name: &str) -> PathBuf {
        static N: AtomicU64 = AtomicU64::new(0);
        let n = N.fetch_add(1, Ordering::Relaxed);
        let dir = std::env::temp_dir()
            .join(format!("cleanarator-elev-{name}-{}-{n}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn opts(dir: &Path, timeout_ms: u64) -> ElevatedRunOptions {
        ElevatedRunOptions {
            jobs_dir: dir.join("jobs"),
            executable: std::env::current_exe().unwrap(),
            timeout: Duration::from_millis(timeout_ms),
            poll_interval: Duration::from_millis(10),
        }
    }

    struct DeadHandle;
    impl ProcessHandle for DeadHandle {
        fn has_exited(&self) -> bool { true }
    }

    #[test]
    fn capability_table_marks_admin_actions_before_click() {
        assert!(needs_admin(ActionId::SystemTemp));
        assert!(needs_admin(ActionId::WindowsUpdateTemp));
        assert!(needs_admin(ActionId::ProgramFilesResidual));
        assert!(needs_admin(ActionId::RegistryHklmResidual));
        assert!(!needs_admin(ActionId::UserTemp));
        assert!(!needs_admin(ActionId::BrowserCache));
        assert!(!needs_admin(ActionId::RecycleBin));
        assert!(!needs_admin(ActionId::DeveloperCache));
        assert!(!needs_admin(ActionId::RegistryHkcuResidual));

        let caps = action_capabilities();
        assert_eq!(caps.len(), 9);
        for cap in &caps {
            assert_eq!(cap.requires_admin, needs_admin(cap.action));
        }
        assert_eq!(
            serde_json::to_value(caps[1]).unwrap()["requiresAdmin"],
            serde_json::json!(true)
        );
    }

    #[test]
    fn path_requires_admin_only_under_windows_temp_and_wu_download() {
        let root = Path::new(r"C:\Windows");
        assert!(path_requires_admin(r"C:\Windows\Temp\a.tmp", root));
        assert!(path_requires_admin(r"c:\windows\TEMP\sub\a.tmp", root));
        assert!(path_requires_admin(
            r"C:\Windows\SoftwareDistribution\Download\abc\x.cab",
            root
        ));
        assert!(!path_requires_admin(r"C:\Windows\Temp", root), "só filhos de Temp");
        assert!(!path_requires_admin(r"C:\Windows\TempBackup\a", root));
        assert!(!path_requires_admin(r"C:\Windows\SoftwareDistribution\ReportingEvents.log", root));
        assert!(!path_requires_admin(r"C:\Windows\System32\cmd.exe", root));
    }

    #[test]
    fn simulate_job_is_rejected_without_files_or_launch() {
        let dir = tmp("no-sim");
        let o = opts(&dir, 200);
        let launches = Arc::new(AtomicUsize::new(0));
        let counter = launches.clone();
        struct CountingLauncher(Arc<AtomicUsize>);
        impl ElevatedLauncher for CountingLauncher {
            fn launch(&self, _: &Path, _: &Path) -> Result<Box<dyn ProcessHandle>, LaunchError> {
                self.0.fetch_add(1, Ordering::SeqCst);
                Err(LaunchError::LaunchFailed)
            }
        }
        let job = new_job(vec![r"C:\Temp\a.txt".into()], vec![], DeleteMode::Simulate, None);
        let out = run_elevated_with(job, &o, &CountingLauncher(counter));
        assert_eq!(out.status, ElevationStatus::InvalidJob);
        assert_eq!(launches.load(Ordering::SeqCst), 0, "Simulate nunca lança elevado");
        assert!(!o.jobs_dir.exists(), "Simulate não cria pasta de jobs");
        assert_eq!(out.results[0].reason, Some(DeleteReason::ElevationLaunchFailed));
        fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn end_to_end_job_serialization_and_atomic_result_reading() {
        let dir = tmp("roundtrip");
        let victim = dir.join("admin-needed.txt");
        fs::write(&victim, b"123456").unwrap();
        let o = opts(&dir, 2000);

        struct SyncWorkerLauncher;
        impl ElevatedLauncher for SyncWorkerLauncher {
            fn launch(&self, _exe: &Path, job_file: &Path) -> Result<Box<dyn ProcessHandle>, LaunchError> {
                // O worker headless corre exatamente este caminho de código.
                run_job_file_and_write_result(job_file).map_err(|_| LaunchError::LaunchFailed)?;
                Ok(Box::new(DeadHandle))
            }
        }

        let job = new_job(
            vec![victim.to_string_lossy().into_owned()],
            vec![],
            DeleteMode::Permanent,
            None,
        );
        let out = run_elevated_with(job, &o, &SyncWorkerLauncher);
        assert_eq!(out.status, ElevationStatus::Completed, "{out:?}");
        assert_eq!(out.results.len(), 1);
        assert_eq!(out.results[0].status, DeleteStatus::Deleted);
        assert_eq!(out.results[0].freed_bytes, 6);
        assert!(!victim.exists());
        let leftover: Vec<_> = fs::read_dir(&o.jobs_dir).unwrap().flatten().collect();
        assert!(leftover.is_empty(), "ficheiros de job e resultado limpos no fim: {leftover:?}");
        fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn uac_decline_is_its_own_status_not_generic_error() {
        let dir = tmp("uac-decline");
        let o = opts(&dir, 1000);
        struct DecliningLauncher;
        impl ElevatedLauncher for DecliningLauncher {
            fn launch(&self, _: &Path, _: &Path) -> Result<Box<dyn ProcessHandle>, LaunchError> {
                Err(LaunchError::UacDeclined)
            }
        }
        let target = r"C:\Windows\Temp\synthetic-never-touched.tmp".to_string();
        let job = new_job(vec![target.clone()], vec![], DeleteMode::Permanent, None);
        let out = run_elevated_with(job, &o, &DecliningLauncher);
        assert_eq!(out.status, ElevationStatus::UacDeclined);
        assert_eq!(out.results.len(), 1);
        assert_eq!(out.results[0].status, DeleteStatus::Failed);
        assert_eq!(out.results[0].reason, Some(DeleteReason::ElevationUacDeclined));
        assert!(fs::read_dir(&o.jobs_dir).unwrap().next().is_none(), "job limpo após recusa UAC");
        fs::remove_dir_all(&dir).ok();
    }

    struct NeverExitHandle(Arc<AtomicBool>);
    impl ProcessHandle for NeverExitHandle {
        fn has_exited(&self) -> bool { false }
    }
    impl Drop for NeverExitHandle {
        fn drop(&mut self) {
            // Sinaliza que apenas o handle foi solto (nunca morto).
            self.0.store(true, Ordering::SeqCst);
        }
    }

    #[test]
    fn timeout_reports_timed_out_without_killing_worker_process() {
        let dir = tmp("timeout");
        let o = opts(&dir, 80);
        let handle_dropped = Arc::new(AtomicBool::new(false));
        struct HangingLauncher(Arc<AtomicBool>);
        impl ElevatedLauncher for HangingLauncher {
            fn launch(&self, _: &Path, _: &Path) -> Result<Box<dyn ProcessHandle>, LaunchError> {
                Ok(Box::new(NeverExitHandle(self.0.clone())))
            }
        }
        let start = Instant::now();
        let job = new_job(vec![r"C:\Windows\Temp\synthetic-never.tmp".into()], vec![], DeleteMode::Permanent, None);
        let out = run_elevated_with(job, &o, &HangingLauncher(handle_dropped.clone()));
        assert_eq!(out.status, ElevationStatus::TimedOut);
        assert!(start.elapsed() < Duration::from_secs(5), "não fica pendurado");
        assert!(handle_dropped.load(Ordering::SeqCst), "apenas handle libertado");
        assert_eq!(out.results[0].reason, Some(DeleteReason::ElevationTimedOut));
        fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn worker_exiting_without_result_is_worker_failed_fast() {
        let dir = tmp("worker-crash");
        let o = opts(&dir, 60_000);
        struct CrashLauncher;
        impl ElevatedLauncher for CrashLauncher {
            fn launch(&self, _: &Path, _: &Path) -> Result<Box<dyn ProcessHandle>, LaunchError> {
                Ok(Box::new(DeadHandle))
            }
        }
        let start = Instant::now();
        let job = new_job(vec![r"C:\Windows\Temp\synthetic-never.tmp".into()], vec![], DeleteMode::Permanent, None);
        let out = run_elevated_with(job, &o, &CrashLauncher);
        assert_eq!(out.status, ElevationStatus::WorkerFailed);
        assert!(start.elapsed() < Duration::from_secs(2));
        assert_eq!(out.results[0].reason, Some(DeleteReason::ElevationWorkerFailed));
        fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn tampered_job_cannot_escape_blocklist_or_absolute_rule() {
        let protected_key = RegistryTarget::Key {
            path: r"HKCU\Software\Microsoft\Windows\CurrentVersion\Uninstall".to_string(),
        };
        let job = new_job(
            vec![r"C:\Windows".to_string(), r"relativo\file.txt".to_string()],
            vec![protected_key],
            DeleteMode::Permanent,
            None,
        );
        // Caminho relativo falha validate_job (nem chega a executar).
        assert!(execute_job_with_exclusions(&job, &ExclusionList::default()).is_err());

        // Job adulterado válido na forma, mas com alvos protegidos pelo núcleo.
        let job2 = new_job(
            vec![r"C:\Windows".to_string()],
            vec![RegistryTarget::Key {
                path: r"HKCU\Software\OutraChave".to_string(),
            }],
            DeleteMode::Permanent,
            None,
        );
        let results = execute_job_with_exclusions(&job2, &ExclusionList::default()).unwrap();
        assert_eq!(results[0].status, DeleteStatus::Protected);
        assert_eq!(results[1].status, DeleteStatus::Protected);
        assert!(Path::new(r"C:\Windows").exists());

        // Job de versão desconhecida é recusado.
        let mut bad_version = new_job(vec![r"C:\Temp\a".into()], vec![], DeleteMode::Permanent, None);
        bad_version.version = 999;
        assert!(execute_job_with_exclusions(&bad_version, &ExclusionList::default()).is_err());
        fs::remove_dir_all(&tmp("noop")).ok();
    }

    #[test]
    fn elevated_job_honors_union_of_embedded_and_disk_exclusions() {
        let dir = tmp("job-exclusions");
        let f1 = dir.join("excl-no-job.txt");
        let f2 = dir.join("excl-em-disco.txt");
        fs::write(&f1, b"1234").unwrap();
        fs::write(&f2, b"12345").unwrap();

        let mut job = new_job(
            vec![
                f1.to_string_lossy().into_owned(),
                f2.to_string_lossy().into_owned(),
            ],
            vec![],
            DeleteMode::Permanent,
            None,
        );
        job.exclusions = vec![f1.to_string_lossy().into_owned()];
        let disk = ExclusionList::new(&[f2.to_string_lossy().into_owned()]);

        let results = execute_job_with_exclusions(&job, &disk).unwrap();
        assert_eq!(results.len(), 2);
        for r in &results {
            assert_eq!(r.status, DeleteStatus::Protected);
            assert_eq!(r.reason, Some(DeleteReason::ExcludedByUser));
        }
        assert!(f1.exists() && f2.exists(), "excluído nunca apagado mesmo no processo elevado");
        fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn elevated_job_keeps_one_result_per_duplicate_path() {
        let dir = tmp("job-duplicates");
        let file = dir.join("dup.txt");
        fs::write(&file, b"1234").unwrap();
        let p = file.to_string_lossy().into_owned();
        let job = new_job(vec![p.clone(), p.clone(), p.clone()], vec![], DeleteMode::Permanent, None);

        let results = execute_job_with_exclusions(&job, &ExclusionList::new(&[])).unwrap();
        assert_eq!(results.len(), 3, "cada entrada do job tem de produzir um resultado");
        assert!(results.iter().all(|r| r.path == p));
        // Caminhos duplicados são processados em paralelo: apenas um worker
        // apaga o ficheiro; os restantes podem reportar NotFound ou erro de
        // partilha transitório, nunca uma falha genérica do worker.
        assert_eq!(results.iter().filter(|r| r.status == DeleteStatus::Deleted).count(), 1);
        assert!(
            results.iter().all(|r| r.reason != Some(DeleteReason::ElevationWorkerFailed)),
            "duplicado não pode ser reportado como falha do worker"
        );
        assert!(!file.exists());
        fs::remove_dir_all(&dir).ok();
    }

    /// Runner falso que garante a ORDEM: corre só se a vítima ainda existir
    /// (prova que o checkpoint é criado antes das remoções). Nunca corre
    /// PowerShell real.
    struct OrderRunner {
        victim: PathBuf,
        programs: Vec<String>,
        outcome: (bool, Option<i32>),
    }

    impl RestorePointRunner for OrderRunner {
        fn run(&mut self, program: &str, args: &[String], _: u64) -> (bool, Option<i32>) {
            self.programs.push(program.to_string());
            assert!(
                self.victim.exists(),
                "o ponto de restauro tem de ser criado ANTES das remoções"
            );
            assert!(args.iter().any(|a| a.contains("Checkpoint-Computer")));
            self.outcome
        }
    }

    struct NoCheckpointRunner;

    impl RestorePointRunner for NoCheckpointRunner {
        fn run(&mut self, _: &str, _: &[String], _: u64) -> (bool, Option<i32>) {
            panic!("neste caminho o runner nunca pode correr");
        }
    }

    #[test]
    fn worker_creates_restore_point_before_deletes() {
        let dir = tmp("restore-order");
        let victim = dir.join("lote-grande.txt");
        fs::write(&victim, b"123456").unwrap();
        let job = new_job(
            vec![victim.to_string_lossy().into_owned()],
            vec![],
            DeleteMode::Permanent,
            Some(RestorePointRequest {
                description: "Cleanarator: limpeza antes de 60 itens".into(),
            }),
        );
        let mut runner = OrderRunner {
            victim: victim.clone(),
            programs: Vec::new(),
            outcome: (true, Some(0)),
        };
        let (results, outcome) = execute_worker_job(
            &job,
            &mut runner,
            &restore_point::FixedProbe(ProtectionState::Enabled),
        )
        .unwrap();
        assert_eq!(outcome, Some(RestorePointStatus::Created));
        assert_eq!(runner.programs, vec!["powershell.exe".to_string()]);
        assert_eq!(results[0].status, DeleteStatus::Deleted);
        assert!(!victim.exists());
        fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn checkpoint_failure_does_not_block_confirmed_deletes() {
        // A rede de segurança nunca é um bloqueio opaco: falha tipada + o
        // lote confirmado procede.
        let dir = tmp("restore-fail");
        let victim = dir.join("procede.txt");
        fs::write(&victim, b"1234").unwrap();
        let job = new_job(
            vec![victim.to_string_lossy().into_owned()],
            vec![],
            DeleteMode::Permanent,
            Some(RestorePointRequest { description: "Cleanarator: teste".into() }),
        );
        let mut runner = OrderRunner {
            victim: victim.clone(),
            programs: Vec::new(),
            outcome: (false, Some(1)),
        };
        let (results, outcome) = execute_worker_job(
            &job,
            &mut runner,
            &restore_point::FixedProbe(ProtectionState::Enabled),
        )
        .unwrap();
        assert_eq!(
            outcome,
            Some(RestorePointStatus::Failed(restore_point::RestorePointFailure::CheckpointFailed))
        );
        assert_eq!(results[0].status, DeleteStatus::Deleted);
        assert!(!victim.exists());
        fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn disabled_protection_reports_typed_state_and_deletes_proceed() {
        let dir = tmp("restore-disabled");
        let victim = dir.join("vitima.txt");
        fs::write(&victim, b"1234").unwrap();
        let job = new_job(
            vec![victim.to_string_lossy().into_owned()],
            vec![],
            DeleteMode::Permanent,
            Some(RestorePointRequest { description: "Cleanarator: teste".into() }),
        );
        let mut never = NoCheckpointRunner;
        let (results, outcome) = execute_worker_job(
            &job,
            &mut never,
            &restore_point::FixedProbe(ProtectionState::Disabled),
        )
        .unwrap();
        assert_eq!(outcome, Some(RestorePointStatus::ProtectionDisabled));
        assert_eq!(results[0].status, DeleteStatus::Deleted);
        assert!(!victim.exists());
        fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn invalid_restore_description_rejects_the_whole_job() {
        let mut job = new_job(
            vec![r"C:\Temp\a.txt".to_string()],
            vec![],
            DeleteMode::Permanent,
            None,
        );
        job.restore_point = Some(RestorePointRequest { description: "   ".into() });
        assert!(!validate_job(&job), "descrição vazia recusa o job inteiro");
        let mut never = NoCheckpointRunner;
        assert!(
            execute_worker_job(
                &job,
                &mut never,
                &restore_point::FixedProbe(ProtectionState::Enabled)
            )
            .is_err()
        );
    }

    #[test]
    fn restore_point_request_is_camel_case_and_old_results_still_parse() {
        let job = new_job(
            vec![r"C:\Temp\a.txt".to_string()],
            vec![],
            DeleteMode::Permanent,
            Some(RestorePointRequest {
                description: "Cleanarator: teste 'com aspas'".into(),
            }),
        );
        // A descrição é sanitizada no núcleo (aspas removidas) e viaja em
        // camelCase — o contrato que a UI/enviam.
        let value = serde_json::to_value(&job).unwrap();
        assert_eq!(
            value["restorePoint"]["description"],
            serde_json::json!("Cleanarator: teste com aspas")
        );
        // Resultado ANTIGO (sem restorePoint) continua a desserializar.
        let old: ElevatedJobResult = serde_json::from_value(serde_json::json!({
            "id": job.id, "results": []
        }))
        .unwrap();
        assert_eq!(old.restore_point, None);
        // Resultado novo com estado tipado externally tagged.
        let new: ElevatedJobResult = serde_json::from_value(serde_json::json!({
            "id": job.id, "results": [], "restorePoint": { "failed": "checkpointFailed" }
        }))
        .unwrap();
        assert_eq!(
            new.restore_point,
            Some(RestorePointStatus::Failed(restore_point::RestorePointFailure::CheckpointFailed))
        );
    }

    #[test]
    fn failed_elevation_reports_no_restore_point_attempt() {
        let dir = tmp("restore-uac");
        let o = opts(&dir, 1000);
        struct DecliningLauncher;
        impl ElevatedLauncher for DecliningLauncher {
            fn launch(&self, _: &Path, _: &Path) -> Result<Box<dyn ProcessHandle>, LaunchError> {
                Err(LaunchError::UacDeclined)
            }
        }
        let job = new_job(
            vec![r"C:\Windows\Temp\synthetic-never.tmp".to_string()],
            vec![],
            DeleteMode::Permanent,
            Some(RestorePointRequest { description: "Cleanarator: teste".into() }),
        );
        let out = run_elevated_with(job, &o, &DecliningLauncher);
        assert_eq!(out.status, ElevationStatus::UacDeclined);
        // Sem worker → restauro nunca tentado: `None`, não falha silenciada
        // (os itens já trazem o motivo tipado da elevação).
        assert_eq!(out.restore_point, None);
        fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn worker_cli_parser_handles_missing_or_relative_paths() {
        assert_eq!(parse_worker_cli(&["app.exe".into()]), None);
        assert_eq!(parse_worker_cli(&["app.exe".into(), JOB_ARG.into()]), Some(2));
        assert_eq!(
            parse_worker_cli(&["app.exe".into(), JOB_ARG.into(), "relativo.json".into()]),
            Some(2)
        );
        // Caminho absoluto que não existe → exit 1, nunca panic.
        let missing = tmp("cli-missing").join("does-not-exist.json");
        assert_eq!(
            parse_worker_cli(&[
                "app.exe".into(),
                JOB_ARG.into(),
                missing.to_string_lossy().into_owned(),
            ]),
            Some(1)
        );
    }
}

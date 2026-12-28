// M6.1 — Ponto de restauro antes de operações grandes.
//
// `Checkpoint-Computer` antes de operações grandes (desinstalação em lote e
// lotes de remoção acima do limiar). Requer administrador e Proteção do
// Sistema ativa; quando estiver desativada (comum no Windows moderno), a app
// dizê-lo com um estado tipado em vez de falhar em silêncio.
//
// Regras de segurança:
// - O runner (`RestorePointRunner`) e a sonda de proteção (`ProtectionProbe`)
//   são INJETÁVEIS: os testes nunca correm PowerShell real nem criam pontos
//   de restauro reais — só `SystemRunner`/`SystemProbe` o fazem em produção.
// - O timeout do pai NUNCA mata o worker nem o `Checkpoint-Computer`
//   (invariante 5): apenas deixa de esperar e devolve estado tipado próprio.
// - O ponto de restauro é um extra de segurança: a sua falha nunca bloqueia
//   em silêncio uma operação confirmada — devolve sempre um estado tipado
//   (`RestorePointStatus`) que a UI mostra.
// - Job/resultado em `%LOCALAPPDATA%\Cleanarator\Jobs\restore-<id>.json`
//   por rename atómico (padrão `vhdx.rs`); o worker headless corre
//   `--restore-point <ficheiro>` antes do Tauri/WebView.
// - A descrição viaja da UI (texto PT-PT vive em `messages.ts`); o Rust só a
//   sanitiza/valida — nunca devolve texto PT-PT.

use crate::core::atomic_write::write_atomic;
use crate::core::elevation::{self, LaunchError, ProcessHandle};
use crate::core::scan::plain_metadata;
use crate::core::settings;
use serde::{Deserialize, Serialize};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

pub const RESTORE_POINT_VERSION: u32 = 1;
pub const RESTORE_POINT_ARG: &str = "--restore-point";
/// Tempo que o worker dá ao `Checkpoint-Computer`: pode demorar vários
/// minutos num sistema ocupado. O timeout nunca mata o processo.
pub const RESTORE_POINT_TIMEOUT_SECS: u64 = 900;
/// Tempo que o pai espera pelo worker (um pouco mais que o timeout interno).
pub const DEFAULT_TIMEOUT_SECS: u64 = 960;
/// Descrição sanitizada no máximo (caracteres); crua até 512 para validação.
pub const MAX_DESCRIPTION_LEN: usize = 128;
const MAX_RAW_DESCRIPTION_LEN: usize = 512;
const POLL: Duration = Duration::from_millis(200);
const ORPHAN_RETENTION_SECS: u64 = 24 * 60 * 60;

/// Chave de leitura tipada da Proteção do Sistema (só leitura via `winreg`).
/// A ativação POR UNIDADE não é derivável destas chaves — o resultado real do
/// `Checkpoint-Computer` é o sinal definitivo (`Failed(CheckpointFailed)`).
const SYSTEM_RESTORE_KEY: &str = r"SOFTWARE\Microsoft\Windows NT\CurrentVersion\SystemRestore";
const POLICY_RESTORE_KEY: &str = r"SOFTWARE\Policies\Microsoft\Windows NT\SystemRestore";

// ---------- Estado tipado ----------

#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug)]
#[serde(rename_all = "camelCase")]
pub enum ProtectionState {
    Enabled,
    Disabled,
    /// Não foi possível verificar (chaves ilegíveis/inexistentes): a UI não
    /// afirma nada e o `Checkpoint-Computer` decide.
    Unknown,
}

#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug)]
#[serde(rename_all = "camelCase")]
pub enum RestorePointFailure {
    UacDeclined,
    TimedOut,
    LaunchFailed,
    WorkerFailed,
    CheckpointFailed,
}

/// Estado tipado do ponto de restauro — falhas nunca são silenciadas
/// (invariante 4). `Skipped` cobre o opt-in desligado; `AdminRequired` é o
/// estado com que a UI avisa ANTES do clique quando o lote não corre elevado.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum RestorePointStatus {
    Created,
    ProtectionDisabled,
    AdminRequired,
    Failed(RestorePointFailure),
    Skipped,
}

/// Pedido de ponto de restauro (usado pelo job elevado — M6.1).
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct RestorePointRequest {
    pub description: String,
}

#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct RestorePointStatusReport {
    pub protection: ProtectionState,
    /// Opt-in das definições (por defeito desligado).
    pub feature_enabled: bool,
    /// A criação exige sempre administrador — a UI avisa antes do clique.
    pub requires_admin: bool,
    /// Limiar de itens: lote grande quando `itens > min_items`.
    pub min_items: u32,
    /// Limiar de bytes: lote grande quando `bytes > min_bytes`.
    pub min_bytes: u64,
    /// `RPSessionInterval` (minutos), quando legível — informativo.
    pub session_interval_minutes: Option<u32>,
}

// ---------- Deteção da Proteção do Sistema ----------

pub trait ProtectionProbe {
    fn state(&self) -> ProtectionState;
}

/// Lógica pura (testável sem registo): desativação explícita ganha à ausência;
/// sem chave legível não se afirma nada (`Unknown`).
pub fn protection_from_values(
    disable_restore: Option<u32>,
    disable_sr: Option<u32>,
    system_restore_readable: bool,
) -> ProtectionState {
    if disable_restore == Some(1) || disable_sr == Some(1) {
        return ProtectionState::Disabled;
    }
    if system_restore_readable {
        // Chave legível e sem desativação explícita: a proteção não está
        // globalmente desativada (a ativação por unidade é decidida pelo
        // próprio Windows no momento do checkpoint).
        return ProtectionState::Enabled;
    }
    ProtectionState::Unknown
}

pub struct SystemProbe;

impl SystemProbe {
    fn read_dword(key_path: &str, value_name: &str) -> Option<u32> {
        use winreg::enums::HKEY_LOCAL_MACHINE;
        use winreg::RegKey;
        let key = RegKey::predef(HKEY_LOCAL_MACHINE)
            .open_subkey(key_path)
            .ok()?;
        key.get_value::<u32, _>(value_name).ok()
    }

    fn system_restore_readable() -> bool {
        use winreg::enums::HKEY_LOCAL_MACHINE;
        use winreg::RegKey;
        RegKey::predef(HKEY_LOCAL_MACHINE)
            .open_subkey(SYSTEM_RESTORE_KEY)
            .is_ok()
    }
}

impl ProtectionProbe for SystemProbe {
    fn state(&self) -> ProtectionState {
        let disable_restore = Self::read_dword(SYSTEM_RESTORE_KEY, "DisableRestore");
        let disable_sr = Self::read_dword(POLICY_RESTORE_KEY, "DisableSR");
        protection_from_values(
            disable_restore,
            disable_sr,
            disable_restore.is_some() || Self::system_restore_readable(),
        )
    }
}

/// Sonda fixa para testes deterministas (nunca lê o registo real).
#[cfg(test)]
pub struct FixedProbe(pub ProtectionState);

#[cfg(test)]
impl ProtectionProbe for FixedProbe {
    fn state(&self) -> ProtectionState {
        self.0
    }
}

pub fn read_session_interval_minutes() -> Option<u32> {
    SystemProbe::read_dword(SYSTEM_RESTORE_KEY, "RPSessionInterval")
}

/// Relatório para a UI: proteção detetada + definições + limiares.
pub fn status_report() -> RestorePointStatusReport {
    let current = settings::load_current().settings;
    let (protection, session_interval_minutes) = {
        let disable_restore = SystemProbe::read_dword(SYSTEM_RESTORE_KEY, "DisableRestore");
        let disable_sr = SystemProbe::read_dword(POLICY_RESTORE_KEY, "DisableSR");
        (
            protection_from_values(
                disable_restore,
                disable_sr,
                disable_restore.is_some() || SystemProbe::system_restore_readable(),
            ),
            read_session_interval_minutes(),
        )
    };
    RestorePointStatusReport {
        protection,
        feature_enabled: current.restore_points,
        requires_admin: true,
        min_items: current.restore_min_items,
        min_bytes: current.restore_min_bytes,
        session_interval_minutes,
    }
}

// ---------- Descrição (sanitização conservadora) ----------

/// Remove o que poderia partir o comando PowerShell (aspas, backtick, `$`, `;`,
/// `|`, `&`, controles/newline), colapsa espaços e limita o tamanho. Os
/// acentos PT-PT sobrevivem. Vazio → fallback neutro `"Cleanarator"`.
pub fn sanitize_description(raw: &str) -> String {
    let mut filtered = String::new();
    for ch in raw.chars() {
        if ch.is_control() {
            filtered.push(' ');
        } else if matches!(ch, '\'' | '"' | '`' | '$' | ';' | '|' | '&') {
            continue;
        } else {
            filtered.push(ch);
        }
    }
    let mut collapsed = String::new();
    let mut in_space = false;
    for ch in filtered.chars() {
        if ch.is_whitespace() {
            if !in_space && !collapsed.is_empty() {
                collapsed.push(' ');
            }
            in_space = true;
        } else {
            collapsed.push(ch);
            in_space = false;
        }
    }
    let trimmed = collapsed.trim();
    if trimmed.is_empty() {
        return "Cleanarator".to_string();
    }
    trimmed.chars().take(MAX_DESCRIPTION_LEN).collect()
}

/// Validação do que chega no job (o worker revalida sempre — mesmo com job
/// adulterado). A descrição sanitizada construída por `new_job` passa sempre.
pub fn is_valid_description(raw: &str) -> bool {
    let trimmed = raw.trim();
    !trimmed.is_empty()
        && trimmed.len() <= MAX_RAW_DESCRIPTION_LEN
        && !trimmed.chars().any(char::is_control)
}

/// Comando PowerShell do checkpoint. Defesa extra: apostrofos sobreviventes
/// são duplicados (`''`) mesmo que a sanitização já os tenha removido.
pub fn checkpoint_command(description: &str) -> String {
    let escaped = description.replace('\'', "''");
    format!(
        "Checkpoint-Computer -Description '{escaped}' -RestorePointType MODIFY_SETTINGS"
    )
}

// ---------- Job e resultado (atómico, padrão vhdx.rs) ----------

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct RestorePointJob {
    pub version: u32,
    pub id: String,
    pub description: String,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct RestorePointJobResult {
    pub id: String,
    pub status: RestorePointStatus,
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

/// Constrói o job com a descrição já sanitizada (o Rust é a fonte de verdade
/// do que corre no worker).
pub fn new_job(description: &str) -> RestorePointJob {
    RestorePointJob {
        version: RESTORE_POINT_VERSION,
        id: new_job_id(),
        description: sanitize_description(description),
    }
}

pub fn validate_job(job: &RestorePointJob) -> bool {
    job.version == RESTORE_POINT_VERSION
        && is_valid_job_id(&job.id)
        && is_valid_description(&job.description)
}

// ---------- Runner injetável (testes nunca correm PowerShell real) ----------

pub trait RestorePointRunner {
    fn run(&mut self, program: &str, args: &[String], timeout_secs: u64) -> (bool, Option<i32>);
}

pub struct SystemRunner;

impl RestorePointRunner for SystemRunner {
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
                        // Nunca matamos o Checkpoint-Computer a meio (pode
                        // estar a escrever no store): apenas deixamos de esperar.
                        return (false, None);
                    }
                    thread::sleep(POLL);
                }
                Err(_) => return (false, None),
            }
        }
    }
}

/// Corre o `Checkpoint-Computer` com o runner injetável e mapeia o resultado
/// para um estado tipado — nunca silencioso.
pub fn run_checkpoint(runner: &mut dyn RestorePointRunner, description: &str) -> RestorePointStatus {
    if !is_valid_description(description) {
        return RestorePointStatus::Failed(RestorePointFailure::WorkerFailed);
    }
    let args = vec![
        "-NoProfile".to_string(),
        "-NonInteractive".to_string(),
        "-Command".to_string(),
        checkpoint_command(description),
    ];
    match runner.run("powershell.exe", &args, RESTORE_POINT_TIMEOUT_SECS) {
        (true, Some(0)) => RestorePointStatus::Created,
        // (false, None) = timeout interno do runner (ou spawn impossível).
        (false, None) => RestorePointStatus::Failed(RestorePointFailure::TimedOut),
        _ => RestorePointStatus::Failed(RestorePointFailure::CheckpointFailed),
    }
}

pub fn result_file_for(job_file: &Path) -> PathBuf {
    let parent = job_file.parent().unwrap_or_else(|| Path::new(""));
    let stem = job_file
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_else(|| "restore".into());
    parent.join(format!("{stem}.result.json"))
}

/// Executa o job validado com o runner injetável (caminho do worker).
pub fn execute_restore_job_with(
    job: &RestorePointJob,
    runner: &mut dyn RestorePointRunner,
) -> RestorePointStatus {
    if !validate_job(job) {
        return RestorePointStatus::Failed(RestorePointFailure::WorkerFailed);
    }
    run_checkpoint(runner, &job.description)
}

/// Lê o job em `job_file`, corre o checkpoint e grava o resultado ao lado por
/// rename atómico (derivado do caminho do job — funciona mesmo quando o
/// administrador elevado é outra conta e tem `%LOCALAPPDATA%` diferente).
pub fn run_job_file_with_runner(job_file: &Path, runner: &mut dyn RestorePointRunner) -> io::Result<()> {
    if !job_file.is_absolute() {
        return Err(io::Error::new(io::ErrorKind::InvalidInput, "job path must be absolute"));
    }
    let bytes = fs::read(job_file)?;
    let job: RestorePointJob =
        serde_json::from_slice(&bytes).map_err(|_| io::Error::new(io::ErrorKind::InvalidData, "invalid job"))?;
    if !validate_job(&job) {
        return Err(io::Error::new(io::ErrorKind::InvalidInput, "invalid job"));
    }
    let status = execute_restore_job_with(&job, runner);
    let result = RestorePointJobResult { id: job.id, status };
    let bytes = serde_json::to_vec(&result).map_err(io::Error::other)?;
    write_atomic(&result_file_for(job_file), &bytes)
}

pub fn run_job_file_and_write_result(job_file: &Path) -> io::Result<()> {
    run_job_file_with_runner(job_file, &mut SystemRunner)
}

/// Ponto de entrada headless do worker de ponto de restauro (antes do Tauri).
pub fn parse_restore_point_worker_cli(args: &[String]) -> Option<i32> {
    let pos = args.iter().position(|arg| arg == RESTORE_POINT_ARG)?;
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

pub trait RestorePointLauncher {
    fn launch(&self, exe: &Path, job_file: &Path) -> Result<Box<dyn ProcessHandle>, LaunchError>;
}

pub struct SystemRestorePointLauncher;

impl RestorePointLauncher for SystemRestorePointLauncher {
    fn launch(&self, exe: &Path, job_file: &Path) -> Result<Box<dyn ProcessHandle>, LaunchError> {
        let params = format!(
            "{RESTORE_POINT_ARG} \"{}\"",
            job_file.to_string_lossy().replace('"', "\\\"")
        );
        elevation::launch_elevated_args(exe, &params)
    }
}

pub struct RestorePointRunOptions {
    pub jobs_dir: PathBuf,
    pub executable: PathBuf,
    pub timeout: Duration,
    pub poll_interval: Duration,
}

impl Default for RestorePointRunOptions {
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
        if !(name.starts_with("restore-") && name.ends_with(".json")) {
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

fn read_valid_result(result_file: &Path, expected_id: &str) -> Option<RestorePointStatus> {
    if plain_metadata(result_file).is_err() {
        return None;
    }
    let bytes = fs::read(result_file).ok()?;
    let parsed: RestorePointJobResult = serde_json::from_slice(&bytes).ok()?;
    (parsed.id == expected_id).then_some(parsed.status)
}

/// Cria o ponto de restauro em produção: verificação de proteção (sem queimar
/// UAC se estiver desativada) → job atómico → relançamento elevado → espera
/// com timeout que nunca mata o worker.
pub fn create_restore_point(description: &str) -> RestorePointStatus {
    create_restore_point_with(
        description,
        &RestorePointRunOptions::default(),
        &SystemRestorePointLauncher,
        &SystemProbe,
    )
}

pub fn create_restore_point_with<L: RestorePointLauncher>(
    description: &str,
    opts: &RestorePointRunOptions,
    launcher: &L,
    probe: &dyn ProtectionProbe,
) -> RestorePointStatus {
    // 1. Proteção do Sistema: desativada → dizê-lo sem queimar um UAC.
    //    `Unknown` não impede a tentativa: o Checkpoint-Computer é o sinal
    //    definitivo e devolve estado tipado se o Windows recusar.
    if probe.state() == ProtectionState::Disabled {
        return RestorePointStatus::ProtectionDisabled;
    }
    // 2. Job + ficheiro atómico.
    let job = new_job(description);
    if !validate_job(&job) {
        return RestorePointStatus::Failed(RestorePointFailure::WorkerFailed);
    }
    if fs::create_dir_all(&opts.jobs_dir).is_err() {
        return RestorePointStatus::Failed(RestorePointFailure::LaunchFailed);
    }
    cleanup_stale_jobs(&opts.jobs_dir);
    let job_file = opts.jobs_dir.join(format!("restore-{}.json", job.id));
    let Ok(bytes) = serde_json::to_vec(&job) else {
        return RestorePointStatus::Failed(RestorePointFailure::LaunchFailed);
    };
    if write_atomic(&job_file, &bytes).is_err() {
        let _ = fs::remove_file(&job_file);
        return RestorePointStatus::Failed(RestorePointFailure::LaunchFailed);
    }
    // 3. Lançamento elevado (um único UAC).
    let handle = match launcher.launch(&opts.executable, &job_file) {
        Ok(handle) => handle,
        Err(err) => {
            let _ = fs::remove_file(&job_file);
            return match err {
                LaunchError::UacDeclined => RestorePointStatus::Failed(RestorePointFailure::UacDeclined),
                LaunchError::LaunchFailed => RestorePointStatus::Failed(RestorePointFailure::LaunchFailed),
            };
        }
    };
    // Mantém `_handle` vivo até sair da função (fecha o handle no Drop —
    // nunca termina o processo).
    let _handle = handle;
    // 4. Espera com timeout que NUNCA mata o worker (invariante 5).
    let result_file = result_file_for(&job_file);
    let started = Instant::now();
    loop {
        if let Some(status) = read_valid_result(&result_file, &job.id) {
            let _ = fs::remove_file(&job_file);
            let _ = fs::remove_file(&result_file);
            return status;
        }
        if _handle.has_exited() {
            // Pequena tolerância para leitura imediata pós-terminação (ex.: AV).
            thread::sleep(Duration::from_millis(50).min(opts.poll_interval));
            if let Some(status) = read_valid_result(&result_file, &job.id) {
                let _ = fs::remove_file(&job_file);
                let _ = fs::remove_file(&result_file);
                return status;
            }
            let _ = fs::remove_file(&job_file);
            return RestorePointStatus::Failed(RestorePointFailure::WorkerFailed);
        }
        if started.elapsed() >= opts.timeout {
            let _ = fs::remove_file(&job_file);
            return RestorePointStatus::Failed(RestorePointFailure::TimedOut);
        }
        thread::sleep(opts.poll_interval);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;

    fn tmp(name: &str) -> PathBuf {
        static N: AtomicU64 = AtomicU64::new(0);
        let n = N.fetch_add(1, Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!(
            "cleanarator-restore-{name}-{}-{n}",
            std::process::id()
        ));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    /// Runner falso: nunca corre PowerShell real. Regista as chamadas e
    /// devolve o desfecho configurado.
    struct SeqRunner {
        calls: Vec<(String, Vec<String>, u64)>,
        outcome: (bool, Option<i32>),
    }

    impl SeqRunner {
        fn new(outcome: (bool, Option<i32>)) -> Self {
            Self { calls: Vec::new(), outcome }
        }
    }

    impl RestorePointRunner for SeqRunner {
        fn run(&mut self, program: &str, args: &[String], timeout_secs: u64) -> (bool, Option<i32>) {
            self.calls.push((program.to_string(), args.to_vec(), timeout_secs));
            self.outcome
        }
    }

    #[test]
    fn sanitize_description_strips_dangerous_chars_and_caps_length() {
        // Injeção PowerShell: aspas, backtick, $, ;, |, & e newline saem.
        let dirty = "Teste'; rm -rf C:\r\n`$(calc) ; dir | findstr x & whoami";
        let clean = sanitize_description(dirty);
        assert!(!clean.contains('\''));
        assert!(!clean.contains('"'));
        assert!(!clean.contains('`'));
        assert!(!clean.contains('$'));
        assert!(!clean.contains(';'));
        assert!(!clean.contains('|'));
        assert!(!clean.contains('&'));
        assert!(!clean.contains('\n') && !clean.contains('\r'));
        assert!(clean.contains("Teste"), "texto normal sobrevive: {clean}");

        // Acentos PT-PT sobrevivem (a descrição é visível no próprio Windows).
        assert_eq!(sanitize_description("Cleanarator: ação é ótica ü ç"), "Cleanarator: ação é ótica ü ç");
        // Vazio/só-lixo → fallback neutro (nunca descrição vazia).
        assert_eq!(sanitize_description("   "), "Cleanarator");
        assert_eq!(sanitize_description("''``$$;;||&&"), "Cleanarator");
        // Limite de tamanho.
        let long = sanitize_description(&"x".repeat(500));
        assert_eq!(long.len(), MAX_DESCRIPTION_LEN);
        // Espaços colapsados.
        assert_eq!(sanitize_description("a    b\t\tc"), "a b c");
    }

    #[test]
    fn checkpoint_command_shape_and_quote_escaping() {
        assert_eq!(
            checkpoint_command("Cleanarator: teste"),
            "Checkpoint-Computer -Description 'Cleanarator: teste' -RestorePointType MODIFY_SETTINGS"
        );
        // Defesa extra: apostrofo sobrevivente é duplicado (nunca quebra a citação).
        assert!(checkpoint_command("a'b").contains("-Description 'a''b'"));
        // A descrição sanitizada nunca contém aspas: invariante combinada.
        let clean = sanitize_description("x'y\"z`w$v;u|t&r");
        assert!(!clean.contains('\''));
    }

    #[test]
    fn protection_detection_is_pure_and_typed() {
        // Desativação explícita ganha sempre.
        assert_eq!(
            protection_from_values(Some(1), None, true),
            ProtectionState::Disabled
        );
        assert_eq!(
            protection_from_values(None, Some(1), false),
            ProtectionState::Disabled
        );
        assert_eq!(
            protection_from_values(Some(1), Some(1), true),
            ProtectionState::Disabled
        );
        // Chave legível sem flag → Enabled (a ativação por unidade é do Windows).
        assert_eq!(protection_from_values(Some(0), None, true), ProtectionState::Enabled);
        assert_eq!(protection_from_values(None, Some(0), true), ProtectionState::Enabled);
        // Nada legível → Unknown (a UI não afirma nada).
        assert_eq!(protection_from_values(None, None, false), ProtectionState::Unknown);
    }

    #[test]
    fn worker_maps_runner_outcomes_to_typed_status() {
        let job = new_job("Cleanarator: teste de worker");
        assert!(validate_job(&job));

        let mut ok = SeqRunner::new((true, Some(0)));
        assert_eq!(execute_restore_job_with(&job, &mut ok), RestorePointStatus::Created);
        assert_eq!(ok.calls.len(), 1);
        assert_eq!(ok.calls[0].0, "powershell.exe");
        assert_eq!(
            ok.calls[0].1,
            vec![
                "-NoProfile".to_string(),
                "-NonInteractive".to_string(),
                "-Command".to_string(),
                checkpoint_command(&job.description),
            ]
        );
        assert_eq!(ok.calls[0].2, RESTORE_POINT_TIMEOUT_SECS);

        // Exit não-zero → CheckpointFailed tipado (nunca silencioso).
        let mut fail = SeqRunner::new((false, Some(1)));
        assert_eq!(
            execute_restore_job_with(&job, &mut fail),
            RestorePointStatus::Failed(RestorePointFailure::CheckpointFailed)
        );
        // Timeout interno do runner (false, None) → TimedOut próprio.
        let mut timeout = SeqRunner::new((false, None));
        assert_eq!(
            execute_restore_job_with(&job, &mut timeout),
            RestorePointStatus::Failed(RestorePointFailure::TimedOut)
        );

        // Job inválido (versão/descrição) nunca corre o runner.
        let mut bad_version = new_job("x");
        bad_version.version = 999;
        let mut runner = SeqRunner::new((true, Some(0)));
        assert_eq!(
            execute_restore_job_with(&bad_version, &mut runner),
            RestorePointStatus::Failed(RestorePointFailure::WorkerFailed)
        );
        assert!(runner.calls.is_empty());
    }

    #[test]
    fn job_validation_rejects_bad_versions_ids_and_descriptions() {
        let mut job = new_job("Cleanarator: válido");
        assert!(validate_job(&job));

        job.version = 0;
        assert!(!validate_job(&job));
        job.version = RESTORE_POINT_VERSION;

        job.id = String::new();
        assert!(!validate_job(&job));
        job.id = "não-hex-@!".into();
        assert!(!validate_job(&job));

        job.id = new_job_id();
        job.description = "   ".into();
        assert!(!validate_job(&job), "descrição vazia é recusada");
        job.description = "com\u{0}controlo".into();
        assert!(!validate_job(&job));
        job.description = "x".repeat(MAX_RAW_DESCRIPTION_LEN + 1);
        assert!(!validate_job(&job));
    }

    #[test]
    fn end_to_end_create_with_fake_launcher_writes_and_cleans() {
        let base = tmp("e2e");
        let opts = RestorePointRunOptions {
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
        }
        struct SharedRunner<'a>(&'a SharedState);
        impl RestorePointRunner for SharedRunner<'_> {
            fn run(&mut self, program: &str, args: &[String], _: u64) -> (bool, Option<i32>) {
                self.0.calls.lock().unwrap().push((program.to_string(), args.to_vec()));
                (true, Some(0))
            }
        }
        struct FakeLauncher<'a>(&'a SharedState);
        impl RestorePointLauncher for FakeLauncher<'_> {
            fn launch(&self, _exe: &Path, job_file: &Path) -> Result<Box<dyn ProcessHandle>, LaunchError> {
                // O worker headless corre exatamente este caminho de código.
                run_job_file_with_runner(job_file, &mut SharedRunner(self.0))
                    .map_err(|_| LaunchError::LaunchFailed)?;
                Ok(Box::new(DeadHandle))
            }
        }
        let state = SharedState { calls: Mutex::new(Vec::new()) };
        let out = create_restore_point_with(
            "Cleanarator: desinstalação em lote (3 programas)",
            &opts,
            &FakeLauncher(&state),
            &FixedProbe(ProtectionState::Enabled),
        );
        assert_eq!(out, RestorePointStatus::Created);
        let calls = state.calls.lock().unwrap();
        assert_eq!(calls.len(), 1);
        assert_eq!(calls[0].0, "powershell.exe");
        assert!(calls[0].1.iter().any(|a| a.contains("Checkpoint-Computer -Description 'Cleanarator: desinstalação em lote (3 programas)'")));
        let leftover: Vec<_> = fs::read_dir(&opts.jobs_dir).unwrap().flatten().collect();
        assert!(leftover.is_empty(), "job/resultado limpos: {leftover:?}");
        fs::remove_dir_all(&base).ok();
    }

    #[test]
    fn uac_declined_timeout_and_disabled_protection_are_typed() {
        let base = tmp("errors");
        let opts = RestorePointRunOptions {
            jobs_dir: base.join("jobs"),
            executable: std::env::current_exe().unwrap(),
            timeout: Duration::from_millis(80),
            poll_interval: Duration::from_millis(10),
        };

        // Recusa de UAC → estado próprio (não erro genérico).
        struct Decline;
        impl RestorePointLauncher for Decline {
            fn launch(&self, _: &Path, _: &Path) -> Result<Box<dyn ProcessHandle>, LaunchError> {
                Err(LaunchError::UacDeclined)
            }
        }
        let out = create_restore_point_with(
            "teste",
            &opts,
            &Decline,
            &FixedProbe(ProtectionState::Enabled),
        );
        assert_eq!(out, RestorePointStatus::Failed(RestorePointFailure::UacDeclined));
        assert!(fs::read_dir(&opts.jobs_dir).unwrap().next().is_none(), "job removido após recusa");

        // Timeout do pai: nunca mata o worker — apenas deixa de esperar.
        struct Never;
        impl ProcessHandle for Never {
            fn has_exited(&self) -> bool {
                false
            }
        }
        struct Hang;
        impl RestorePointLauncher for Hang {
            fn launch(&self, _: &Path, _: &Path) -> Result<Box<dyn ProcessHandle>, LaunchError> {
                Ok(Box::new(Never))
            }
        }
        let started = Instant::now();
        let out = create_restore_point_with("teste", &opts, &Hang, &FixedProbe(ProtectionState::Enabled));
        assert_eq!(out, RestorePointStatus::Failed(RestorePointFailure::TimedOut));
        assert!(started.elapsed() < Duration::from_secs(3));
        assert!(fs::read_dir(&opts.jobs_dir).unwrap().next().is_none());

        // Worker que sai sem resultado → WorkerFailed rápido.
        struct Crash;
        impl RestorePointLauncher for Crash {
            fn launch(&self, _: &Path, _: &Path) -> Result<Box<dyn ProcessHandle>, LaunchError> {
                Ok(Box::new(DeadHandle2))
            }
        }
        struct DeadHandle2;
        impl ProcessHandle for DeadHandle2 {
            fn has_exited(&self) -> bool {
                true
            }
        }
        let out = create_restore_point_with("teste", &opts, &Crash, &FixedProbe(ProtectionState::Enabled));
        assert_eq!(out, RestorePointStatus::Failed(RestorePointFailure::WorkerFailed));

        // Proteção desativada → ProtectionDisabled SEM queimar UAC.
        struct CountingLauncher(std::sync::atomic::AtomicUsize);
        impl RestorePointLauncher for CountingLauncher {
            fn launch(&self, _: &Path, _: &Path) -> Result<Box<dyn ProcessHandle>, LaunchError> {
                self.0.fetch_add(1, Ordering::SeqCst);
                Err(LaunchError::LaunchFailed)
            }
        }
        let counter = CountingLauncher(std::sync::atomic::AtomicUsize::new(0));
        let out = create_restore_point_with(
            "teste",
            &opts,
            &counter,
            &FixedProbe(ProtectionState::Disabled),
        );
        assert_eq!(out, RestorePointStatus::ProtectionDisabled);
        assert_eq!(counter.0.load(Ordering::SeqCst), 0, "sem UAC com proteção desativada");

        fs::remove_dir_all(&base).ok();
    }

    #[test]
    fn cli_parser_handles_missing_or_relative_paths() {
        assert_eq!(parse_restore_point_worker_cli(&["app.exe".into()]), None);
        assert_eq!(
            parse_restore_point_worker_cli(&["app.exe".into(), RESTORE_POINT_ARG.into()]),
            Some(2)
        );
        assert_eq!(
            parse_restore_point_worker_cli(&[
                "app.exe".into(),
                RESTORE_POINT_ARG.into(),
                "rel.json".into(),
            ]),
            Some(2)
        );
        let missing = tmp("cli").join("missing.json");
        assert_eq!(
            parse_restore_point_worker_cli(&[
                "app.exe".into(),
                RESTORE_POINT_ARG.into(),
                missing.to_string_lossy().into_owned(),
            ]),
            Some(1)
        );
    }

    #[test]
    fn status_report_shape_is_serializable_camel_case() {
        // A forma JSON que a UI consome (camelCase) — sem tocar no sistema.
        let report = RestorePointStatusReport {
            protection: ProtectionState::Disabled,
            feature_enabled: false,
            requires_admin: true,
            min_items: 50,
            min_bytes: 1024 * 1024 * 1024,
            session_interval_minutes: Some(1440),
        };
        let value = serde_json::to_value(&report).unwrap();
        assert_eq!(value["protection"], serde_json::json!("disabled"));
        assert_eq!(value["featureEnabled"], serde_json::json!(false));
        assert_eq!(value["requiresAdmin"], serde_json::json!(true));
        assert_eq!(value["minItems"], serde_json::json!(50));
        assert_eq!(value["minBytes"], serde_json::json!(1024 * 1024 * 1024));
        assert_eq!(value["sessionIntervalMinutes"], serde_json::json!(1440));

        // Estado Failed é externally tagged: {"failed": "..."} — contrato TS.
        let status = RestorePointStatus::Failed(RestorePointFailure::CheckpointFailed);
        assert_eq!(
            serde_json::to_value(status).unwrap(),
            serde_json::json!({ "failed": "checkpointFailed" })
        );
        assert_eq!(
            serde_json::to_value(RestorePointStatus::ProtectionDisabled).unwrap(),
            serde_json::json!("protectionDisabled")
        );
        // Roundtrip de desserialização.
        let back: RestorePointStatus =
            serde_json::from_value(serde_json::json!({ "failed": "uacDeclined" })).unwrap();
        assert_eq!(back, RestorePointStatus::Failed(RestorePointFailure::UacDeclined));
    }
}
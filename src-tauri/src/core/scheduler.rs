// M5.2 — Agendamento: tarefa no Programador de Tarefas do Windows + worker
// headless `--auto`.
//
// Regras de segurança (D-04 + invariantes):
// - Opt-in explícito: a tarefa só existe quando o utilizador ativa o perfil
//   (`enabled`); desligar remove a tarefa antes de persistir o desligamento.
// - A tarefa corre como o utilizador normal (sem `/RU`, `/RP` nem
//   `/RL HIGHEST`): sem elevação, sem UAC automático, sem password gravada.
//   As categorias que exigem administrador ficam fora do perfil de propósito.
// - Cada execução passa TODOS os itens analisados por `delete_items`, que
//   revalida blocklist + exclusões por item: o relatório tem sempre um
//   resultado com motivo por item (falhas nunca silenciadas).
// - O worker nunca mata processos nem eleva; o «Executar agora» espera com
//   timeout sem matar o processo (mesmo padrão de `elevation.rs`/`vhdx.rs`).
// - Testes 100% com runner/launcher falsos e árvores sintéticas em
//   `temp_dir`: nunca criam tarefas reais nem tocam em dados reais.

use crate::core::atomic_write::write_atomic;
use crate::core::delete::{self, DeleteItemResult, DeleteMode, DeleteReason, DeleteStatus};
use crate::core::delete::blocklist::Blocklist;
use crate::core::elevation::{LaunchError, ProcessHandle};
use crate::core::scan::ScanError;
use crate::core::settings::{
    self, ExclusionList, ScheduleCategory, ScheduleDeleteMode, ScheduleFrequency,
    ScheduleProfile, ScheduleWeekday,
};
use crate::core::system_clean::{self, CleanCategoryId, SystemCleanRoots};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::fs;
use std::io::{self, Read};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Mutex;
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

pub const TASK_NAME: &str = "CleanaratorAutoCleanup";
pub const AUTO_ARG: &str = "--auto";
pub const PROFILE_ARG: &str = "--profile";
pub const DEFAULT_PROFILE_ID: &str = "default";
pub const REPORT_VERSION: u32 = 1;
pub const REPORT_RETENTION_COUNT: usize = 20;
pub const REPORT_RETENTION_DAYS: u64 = 90;
/// Tempo máximo de espera do «Executar agora» (30 min, como a compactação
/// vhdx). O timeout NUNCA mata o worker.
pub const AUTO_TIMEOUT_SECS: u64 = 1800;
const SCHEDTASKS_TIMEOUT_SECS: u64 = 60;
const MAX_DETAIL_CHARS: usize = 500;
const FAILURES_CAP: usize = 50;
const POLL: Duration = Duration::from_millis(50);

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

// ---------- Erros tipados ----------

/// Códigos estáveis mapeados para PT-PT em `src/i18n/messages.ts`.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug)]
#[serde(rename_all = "camelCase")]
pub enum ScheduleErrorCode {
    /// Falha de IO nas definições/relatórios.
    Io,
    /// O `schtasks.exe` falhou (criar/consultar/remover a tarefa).
    SchtasksFailed,
    /// Perfil inválido (hora, categorias ou dia da semana).
    InvalidProfile,
    /// Executável atual não localizável/válido para o argumento `/TR`.
    ExeNotFound,
}

// ---------- Runner injetável (padrão `CompactRunner` de vhdx.rs) ----------

pub struct ScheduleCommandOutcome {
    pub ok: bool,
    pub _exit_code: Option<i32>,
    /// Trecho de stdout+stderr para `detail` (só stderr técnico de CLI é
    /// aceite como detalhe; texto de UI vive em messages.ts).
    pub output: String,
}

pub trait ScheduleTaskRunner {
    fn run(&mut self, program: &str, args: &[String], timeout_secs: u64) -> ScheduleCommandOutcome;
}

pub struct SystemTaskRunner;

impl ScheduleTaskRunner for SystemTaskRunner {
    fn run(&mut self, program: &str, args: &[String], timeout_secs: u64) -> ScheduleCommandOutcome {
        let mut child = match Command::new(program)
            .args(args)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
        {
            Ok(child) => child,
            Err(_) => {
                return ScheduleCommandOutcome {
                    ok: false,
                    _exit_code: None,
                    output: String::new(),
                }
            }
        };
        let started = Instant::now();
        loop {
            match child.try_wait() {
                Ok(Some(status)) => {
                    // O processo já terminou: drenar os pipes é seguro (a
                    // saída do schtasks são poucas linhas; se um dia exceder
                    // o buffer, o timeout abaixo degrada para falha tipada).
                    let mut output = String::new();
                    if let Some(mut stdout) = child.stdout.take() {
                        let _ = stdout.read_to_string(&mut output);
                    }
                    let mut stderr = String::new();
                    if let Some(mut stderr_pipe) = child.stderr.take() {
                        let _ = stderr_pipe.read_to_string(&mut stderr);
                    }
                    if !stderr.trim().is_empty() {
                        if !output.is_empty() {
                            output.push(' ');
                        }
                        output.push_str(&stderr);
                    }
                    return ScheduleCommandOutcome {
                        ok: status.success(),
                        _exit_code: status.code(),
                        output: truncate_detail(&output),
                    };
                }
                Ok(None) => {
                    if started.elapsed().as_secs() >= timeout_secs {
                        // Nunca matamos o schtasks a meio: apenas deixamos de
                        // esperar (padrão do repo para processos filhos).
                        return ScheduleCommandOutcome {
                            ok: false,
                            _exit_code: None,
                            output: String::new(),
                        };
                    }
                    thread::sleep(POLL);
                }
                Err(_) => {
                    return ScheduleCommandOutcome {
                        ok: false,
                        _exit_code: None,
                        output: String::new(),
                    }
                }
            }
        }
    }
}

fn truncate_detail(raw: &str) -> String {
    let collapsed: String = raw
        .chars()
        .map(|c| if c == '\r' || c == '\n' { ' ' } else { c })
        .collect();
    let trimmed = collapsed.trim();
    if trimmed.chars().count() <= MAX_DETAIL_CHARS {
        trimmed.to_string()
    } else {
        trimmed.chars().take(MAX_DETAIL_CHARS).collect()
    }
}

// ---------- Builders puros (argv exato, testável) ----------

/// Caminho de executável aceitável para o `/TR` da tarefa: absoluto, sem
/// aspas nem quebras de linha (senão a citação do schtasks parte).
pub fn valid_exe_path(path: &str) -> bool {
    let trimmed = path.trim();
    !trimmed.is_empty()
        && !trimmed.contains(['"', '\0', '\n', '\r'])
        && Path::new(trimmed).is_absolute()
}

/// Valor `/TR`: `"<exe>" --auto --profile default` (exe entre aspas porque o
/// caminho costuma ter espaços; o Rust encarrega-se de citar o argumento).
pub fn build_tr_value(exe_path: &str) -> Option<String> {
    if !valid_exe_path(exe_path) {
        return None;
    }
    Some(format!(
        "\"{}\" {AUTO_ARG} {PROFILE_ARG} {DEFAULT_PROFILE_ID}",
        exe_path.trim()
    ))
}


/// Interpreta `"HH:MM"` 24h (hora 00-23, minuto 00-59). Aceita H:MM e normaliza.
pub fn parse_hh_mm(value: &str) -> Option<(u32, u32)> {
    let (hour, minute) = value.trim().split_once(':')?;
    if hour.is_empty() || hour.len() > 2 || minute.len() != 2 {
        return None;
    }
    if !hour.bytes().all(|b| b.is_ascii_digit()) || !minute.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let hour: u32 = hour.parse().ok()?;
    let minute: u32 = minute.parse().ok()?;
    if hour > 23 || minute > 59 {
        return None;
    }
    Some((hour, minute))
}
fn weekday_arg(weekday: ScheduleWeekday) -> &'static str {
    match weekday {
        ScheduleWeekday::Mon => "MON",
        ScheduleWeekday::Tue => "TUE",
        ScheduleWeekday::Wed => "WED",
        ScheduleWeekday::Thu => "THU",
        ScheduleWeekday::Fri => "FRI",
        ScheduleWeekday::Sat => "SAT",
        ScheduleWeekday::Sun => "SUN",
    }
}

fn incompatible_bin_mode(profile: &ScheduleProfile) -> bool {
    profile.delete_mode == ScheduleDeleteMode::Recycle
        && profile.categories.contains(&ScheduleCategory::RecycleBin)
}

/// argv de criação/atualização (`/F` substitui uma tarefa anterior — o
/// mesmo comando cria e atualiza). Sem `/RU`/`/RP`/`/RL`: a tarefa corre como
/// o utilizador atual, só quandoLoggedIn, com o token standard.
pub fn build_create_args(profile: &ScheduleProfile, exe_path: &str) -> Option<Vec<String>> {
    if incompatible_bin_mode(profile) { return None; }
    let tr = build_tr_value(exe_path)?;
    let (hour, minute) = parse_hh_mm(&profile.time)?;
    let time = format!("{hour:02}:{minute:02}");
    let mut args: Vec<String> = vec![
        "/Create".into(),
        "/F".into(),
        "/TN".into(),
        TASK_NAME.into(),
        "/TR".into(),
        tr,
        "/SC".into(),
        match profile.frequency {
            ScheduleFrequency::Daily => "DAILY".into(),
            ScheduleFrequency::Weekly => "WEEKLY".into(),
        },
    ];
    if profile.frequency == ScheduleFrequency::Weekly {
        args.push("/D".into());
        args.push(weekday_arg(profile.weekday.unwrap_or(ScheduleWeekday::Mon)).into());
    }
    args.push("/ST".into());
    args.push(time);
    Some(args)
}

pub fn build_query_args() -> Vec<String> {
    vec![
        "/Query".into(),
        "/TN".into(),
        TASK_NAME.into(),
        "/NH".into(),
        "/FO".into(),
        "CSV".into(),
    ]
}

pub fn build_delete_args() -> Vec<String> {
    vec![
        "/Delete".into(),
        "/F".into(),
        "/TN".into(),
        TASK_NAME.into(),
    ]
}

// ---------- Operações de tarefa (runner injetável) ----------

pub fn task_is_registered(runner: &mut dyn ScheduleTaskRunner) -> bool {
    runner
        .run("schtasks.exe", &build_query_args(), SCHEDTASKS_TIMEOUT_SECS)
        .ok
}

/// Cria ou atualiza a tarefa (`/F`). Erro tipado + trecho de saída técnica.
pub fn register_task(
    runner: &mut dyn ScheduleTaskRunner,
    profile: &ScheduleProfile,
    exe_path: &str,
) -> Result<(), (ScheduleErrorCode, Option<String>)> {
    if !valid_exe_path(exe_path) {
        return Err((ScheduleErrorCode::ExeNotFound, None));
    }
    let Some(args) = build_create_args(profile, exe_path) else {
        return Err((ScheduleErrorCode::InvalidProfile, None));
    };
    let outcome = runner.run("schtasks.exe", &args, SCHEDTASKS_TIMEOUT_SECS);
    if outcome.ok {
        Ok(())
    } else {
        let detail = (!outcome.output.is_empty()).then_some(outcome.output);
        Err((ScheduleErrorCode::SchtasksFailed, detail))
    }
}

/// Remove a tarefa. `Ok(false)` quando não existia (nunca é erro); erro
/// tipado quando o `schtasks /Delete` falha — nesse caso as definições NÃO
/// devem ser marcadas como desligadas (a tarefa continua a existir).
pub fn delete_task(
    runner: &mut dyn ScheduleTaskRunner,
) -> Result<bool, (ScheduleErrorCode, Option<String>)> {
    if !task_is_registered(runner) {
        return Ok(false);
    }
    let outcome = runner.run("schtasks.exe", &build_delete_args(), SCHEDTASKS_TIMEOUT_SECS);
    if outcome.ok {
        Ok(true)
    } else {
        let detail = (!outcome.output.is_empty()).then_some(outcome.output);
        Err((ScheduleErrorCode::SchtasksFailed, detail))
    }
}

// ---------- Datas civis (algoritmo de Howard Hinnant, puro) ----------

/// Dias desde 1970-01-01 para uma data civil (proleptário correto).
fn days_from_civil(year: i64, month: i64, day: i64) -> i64 {
    let year = if month <= 2 { year - 1 } else { year };
    let era = if year >= 0 { year } else { year - 399 } / 400;
    let year_of_era = year - era * 400;
    let day_of_year = (153 * (if month > 2 { month - 3 } else { month + 9 }) + 2) / 5 + day - 1;
    let day_of_era = year_of_era * 365 + year_of_era / 4 - year_of_era / 100 + day_of_year;
    era * 146097 + day_of_era - 719468
}

fn civil_from_days(days: i64) -> (i64, u32, u32) {
    let shifted = days + 719468;
    let era = if shifted >= 0 { shifted } else { shifted - 146096 } / 146097;
    let day_of_era = shifted - era * 146097;
    let year_of_era =
        (day_of_era - day_of_era / 1460 + day_of_era / 36524 - day_of_era / 146096) / 365;
    let year = year_of_era + era * 400;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let month_index = (5 * day_of_year + 2) / 153;
    let day = (day_of_year - (153 * month_index + 2) / 5 + 1) as u32;
    let month = if month_index < 10 {
        month_index + 3
    } else {
        month_index - 9
    } as u32;
    (
        if month <= 2 { year + 1 } else { year },
        month,
        day,
    )
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CivilDateTime {
    pub year: i32,
    pub month: u32,
    pub day: u32,
    pub hour: u32,
    pub minute: u32,
}

fn civil_from_epoch_ms(epoch_ms: u64) -> CivilDateTime {
    let total_secs = (epoch_ms / 1000) as i64;
    let days = total_secs.div_euclid(86_400);
    let secs_of_day = total_secs.rem_euclid(86_400);
    let (year, month, day) = civil_from_days(days);
    CivilDateTime {
        year: year as i32,
        month,
        day,
        hour: (secs_of_day / 3600) as u32,
        minute: ((secs_of_day % 3600) / 60) as u32,
    }
}

/// Índice do dia da semana com 0 = domingo (1970-01-01 era quinta-feira).
fn weekday_index(weekday: ScheduleWeekday) -> i64 {
    match weekday {
        ScheduleWeekday::Sun => 0,
        ScheduleWeekday::Mon => 1,
        ScheduleWeekday::Tue => 2,
        ScheduleWeekday::Wed => 3,
        ScheduleWeekday::Thu => 4,
        ScheduleWeekday::Fri => 5,
        ScheduleWeekday::Sat => 6,
    }
}

fn civil_weekday_index(civil: &CivilDateTime) -> i64 {
    let days = days_from_civil(i64::from(civil.year), i64::from(civil.month), i64::from(civil.day));
    (days + 4).rem_euclid(7)
}

fn advance_days(civil: CivilDateTime, days: i64) -> CivilDateTime {
    let base = days_from_civil(i64::from(civil.year), i64::from(civil.month), i64::from(civil.day));
    let (year, month, day) = civil_from_days(base + days);
    CivilDateTime {
        year: year as i32,
        month,
        day,
        hour: civil.hour,
        minute: civil.minute,
    }
}

/// Próxima ocorrência local do perfil (puro — testável com tempos fixos).
/// `None` quando a hora é inválida ou o perfil semanal não tem dia.
pub fn next_run_civil(profile: &ScheduleProfile, now: CivilDateTime) -> Option<CivilDateTime> {
    let (hour, minute) = parse_hh_mm(&profile.time)?;
    if profile.frequency == ScheduleFrequency::Weekly && profile.weekday.is_none() {
        return None;
    }
    let target = hour * 60 + minute;
    let now_minutes = now.hour * 60 + now.minute;
    match profile.frequency {
        ScheduleFrequency::Daily => {
            if now_minutes < target {
                Some(CivilDateTime { hour, minute, ..now })
            } else {
                Some(CivilDateTime { hour, minute, ..advance_days(now, 1) })
            }
        }
        ScheduleFrequency::Weekly => {
            let wanted = weekday_index(profile.weekday?);
            let current = civil_weekday_index(&now);
            let mut delta = (wanted + 7 - current).rem_euclid(7);
            if delta == 0 && now_minutes >= target {
                delta = 7;
            }
            Some(CivilDateTime { hour, minute, ..advance_days(now, delta) })
        }
    }
}

// ---------- Próxima execução (relógio local via Win32) ----------

/// Próxima execução em epoch ms, calculada no fuso local da máquina.
/// Núcleo puro em `next_run_civil`; aqui só a conversão UTC↔local do Windows
/// (DST incluído, sem crates novas: `Win32_System_Time` do windows-sys que já
/// é dependência — apenas um gate de módulo adicional).
#[cfg(windows)]
pub fn next_run_epoch_ms(profile: &ScheduleProfile, now_utc_ms: u64) -> Option<u64> {
    use windows_sys::Win32::Foundation::{FILETIME, SYSTEMTIME};
    use windows_sys::Win32::System::Time::{
        SystemTimeToFileTime, SystemTimeToTzSpecificLocalTime, TzSpecificLocalTimeToSystemTime,
    };

    fn system_time(year: i32, month: u32, day: u32, hour: u32, minute: u32) -> SYSTEMTIME {
        SYSTEMTIME {
            wYear: year as u16,
            wMonth: month as u16,
            wDay: day as u16,
            wHour: hour as u16,
            wMinute: minute as u16,
            ..unsafe { std::mem::zeroed() }
        }
    }

    let utc = civil_from_epoch_ms(now_utc_ms);
    let utc_st = system_time(utc.year, utc.month, utc.day, utc.hour, utc.minute);
    let mut local_st: SYSTEMTIME = unsafe { std::mem::zeroed() };
    // SAFETY: ponteiros válidos durante a chamada; NULL = fuso atual do sistema.
    if unsafe { SystemTimeToTzSpecificLocalTime(std::ptr::null(), &utc_st, &mut local_st) } == 0 {
        return None;
    }
    let local_now = CivilDateTime {
        year: local_st.wYear as i32,
        month: local_st.wMonth as u32,
        day: local_st.wDay as u32,
        hour: local_st.wHour as u32,
        minute: local_st.wMinute as u32,
    };
    let next = next_run_civil(profile, local_now)?;
    let next_local_st = system_time(next.year, next.month, next.day, next.hour, next.minute);
    let mut next_utc_st: SYSTEMTIME = unsafe { std::mem::zeroed() };
    // SAFETY: ponteiros válidos durante a chamada; NULL = fuso atual do sistema.
    if unsafe { TzSpecificLocalTimeToSystemTime(std::ptr::null(), &next_local_st, &mut next_utc_st) }
        == 0
    {
        return None;
    }
    let mut filetime: FILETIME = unsafe { std::mem::zeroed() };
    // SAFETY: ponteiros válidos durante a chamada.
    if unsafe { SystemTimeToFileTime(&next_utc_st, &mut filetime) } == 0 {
        return None;
    }
    let ticks = (u64::from(filetime.dwHighDateTime) << 32) | u64::from(filetime.dwLowDateTime);
    // FILETIME: intervalos de 100 ns desde 1601-01-01; epoch Unix = 116444736000000000.
    const FILETIME_TO_UNIX: u64 = 116_444_736_000_000_000;
    Some(ticks.saturating_sub(FILETIME_TO_UNIX) / 10_000)
}

#[cfg(not(windows))]
pub fn next_run_epoch_ms(_profile: &ScheduleProfile, _now_utc_ms: u64) -> Option<u64> {
    // Sem API de fuso portátil no std: a UI mostra «—» fora do Windows.
    None
}

// ---------- Relatório JSON ----------

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct AutoCategoryError {
    pub category: ScheduleCategory,
    pub error: ScanError,
}

/// Relatório de uma execução `--auto`: um resultado por item analisado
/// (invariante 4 — falhas nunca silenciadas) + erros de categoria legíveis.
#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct AutoCleanupReport {
    pub version: u32,
    pub id: String,
    pub profile_id: String,
    pub started_at_ms: u64,
    pub finished_at_ms: u64,
    pub delete_mode: ScheduleDeleteMode,
    pub categories: Vec<ScheduleCategory>,
    pub item_count: usize,
    pub freed_bytes: u64,
    pub failed_count: usize,
    pub category_errors: Vec<AutoCategoryError>,
    pub results: Vec<DeleteItemResult>,
}

#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct AutoReportFailure {
    pub path: String,
    pub status: DeleteStatus,
    pub reason: Option<DeleteReason>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub detail: Option<String>,
}

/// Resumo para a UI («mostrar sempre o que foi apagado»): contagens, bytes
/// e falhas com motivo (até 50). O ficheiro JSON tem a lista completa.
#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct AutoReportSummary {
    pub report_id: String,
    pub report_path: String,
    pub started_at_ms: u64,
    pub finished_at_ms: u64,
    pub delete_mode: ScheduleDeleteMode,
    pub categories: Vec<ScheduleCategory>,
    pub item_count: usize,
    pub deleted_count: usize,
    pub recycled_count: usize,
    pub protected_count: usize,
    pub failed_count: usize,
    pub freed_bytes: u64,
    /// Bytes movidos para a Reciclagem (o espaço só é libertado ao esvaziar).
    pub moved_bytes: u64,
    pub failures: Vec<AutoReportFailure>,
}

pub fn new_report_id() -> String {
    static COUNTER: AtomicU64 = AtomicU64::new(0);
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let count = COUNTER.fetch_add(1, Ordering::Relaxed) as u128;
    let pid = std::process::id() as u128;
    format!("{:032x}", (nanos << 32) ^ (pid << 16) ^ count)
}

pub fn is_valid_report_id(id: &str) -> bool {
    !id.is_empty() && id.len() <= 64 && id.bytes().all(|b| b.is_ascii_hexdigit())
}

pub fn default_reports_dir() -> io::Result<PathBuf> {
    let local = std::env::var_os("LOCALAPPDATA")
        .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "LOCALAPPDATA missing"))?;
    Ok(PathBuf::from(local).join(r"Cleanarator\Reports"))
}

/// Nome de ficheiro com timestamp UTC (`auto-AAAA-MM-DD_HH-MM-SSZ.json`);
/// colisão no mesmo segundo ganha sufixo `-2`, `-3`… (nunca sobrescreve).
fn report_file_stem(started_at_ms: u64) -> String {
    let total_secs = (started_at_ms / 1000) as i64;
    let days = total_secs.div_euclid(86_400);
    let secs_of_day = total_secs.rem_euclid(86_400);
    let (year, month, day) = civil_from_days(days);
    format!(
        "auto-{:04}-{:02}-{:02}_{:02}-{:02}-{:02}Z",
        year,
        month,
        day,
        secs_of_day / 3600,
        (secs_of_day % 3600) / 60,
        secs_of_day % 60
    )
}

pub fn save_report(dir: &Path, report: &AutoCleanupReport) -> io::Result<PathBuf> {
    if report.version != REPORT_VERSION || !is_valid_report_id(&report.id) {
        return Err(io::Error::new(io::ErrorKind::InvalidInput, "invalid report"));
    }
    fs::create_dir_all(dir)?;
    let stem = report_file_stem(report.started_at_ms);
    let mut target = dir.join(format!("{stem}.json"));
    for suffix in 2u32..1000 {
        if fs::symlink_metadata(&target).is_err() {
            break;
        }
        target = dir.join(format!("{stem}-{suffix}.json"));
    }
    let bytes = serde_json::to_vec(report).map_err(io::Error::other)?;
    write_atomic(&target, &bytes)?;
    let _ = crate::core::snapshot::prune_json_files(
        dir,
        REPORT_RETENTION_COUNT,
        REPORT_RETENTION_DAYS,
        now_ms(),
    );
    Ok(target)
}

/// Último relatório válido da pasta (maior `startedAtMs`); ficheiros
/// corrompidos ou de versão futura são ignorados, nunca rebentam.
pub fn latest_report(dir: &Path) -> Option<(PathBuf, AutoCleanupReport)> {
    let mut best: Option<(PathBuf, AutoCleanupReport)> = None;
    let Ok(entries) = fs::read_dir(dir) else {
        return None;
    };
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        if !name.ends_with(".json") || name.starts_with('.') {
            continue;
        }
        let path = entry.path();
        let Ok(bytes) = fs::read(&path) else { continue };
        let Ok(report) = serde_json::from_slice::<AutoCleanupReport>(&bytes) else {
            continue;
        };
        if report.version != REPORT_VERSION || !is_valid_report_id(&report.id) {
            continue;
        }
        let keep = match &best {
            Some((_, current)) => current.started_at_ms < report.started_at_ms,
            None => true,
        };
        if keep {
            best = Some((path, report));
        }
    }
    best
}

pub fn latest_report_summary(dir: &Path) -> Option<AutoReportSummary> {
    let (path, report) = latest_report(dir)?;
    Some(summarize_report(&report, &path.to_string_lossy()))
}

/// Falhas reais (as que merecem destaque no exit code e na UI). `Protected`
/// (blocklist/exclusões) e `NotFound` (já desapareceu) não são falhas.
fn is_real_failure(status: &DeleteStatus) -> bool {
    matches!(
        status,
        DeleteStatus::Failed | DeleteStatus::PermissionDenied | DeleteStatus::InUse
    )
}

pub fn summarize_report(report: &AutoCleanupReport, report_path: &str) -> AutoReportSummary {
    let mut deleted_count = 0usize;
    let mut recycled_count = 0usize;
    let mut protected_count = 0usize;
    let mut failed_count = 0usize;
    let mut freed_bytes = 0u64;
    let mut moved_bytes = 0u64;
    let mut failures: Vec<AutoReportFailure> = Vec::new();
    for result in &report.results {
        match result.status {
            DeleteStatus::Deleted => {
                deleted_count += 1;
                freed_bytes += result.freed_bytes;
            }
            DeleteStatus::Recycled => {
                recycled_count += 1;
                moved_bytes += result.size_bytes;
            }
            DeleteStatus::Protected => protected_count += 1,
            DeleteStatus::NotFound | DeleteStatus::Simulated => {}
            _ => {
                failed_count += 1;
                if failures.len() < FAILURES_CAP {
                    failures.push(AutoReportFailure {
                        path: result.path.clone(),
                        status: result.status,
                        reason: result.reason,
                        detail: result.detail.clone(),
                    });
                }
            }
        }
    }
    AutoReportSummary {
        report_id: report.id.clone(),
        report_path: report_path.to_string(),
        started_at_ms: report.started_at_ms,
        finished_at_ms: report.finished_at_ms,
        delete_mode: report.delete_mode,
        categories: report.categories.clone(),
        item_count: report.item_count,
        deleted_count,
        recycled_count,
        protected_count,
        failed_count,
        freed_bytes,
        moved_bytes,
        failures,
    }
}

// ---------- Worker `--auto` (análise → remoção → relatório) ----------

fn clean_category_for(category: ScheduleCategory) -> CleanCategoryId {
    match category {
        ScheduleCategory::UserTemp => CleanCategoryId::UserTemp,
        ScheduleCategory::BrowserCache => CleanCategoryId::BrowserCache,
        ScheduleCategory::RecycleBin => CleanCategoryId::RecycleBin,
    }
}

/// Entradas injetáveis do worker — os testes usam árvores sintéticas em
/// `temp_dir`; produção usa `from_environment()` + definições reais.
pub struct AutoRunInputs<'a> {
    pub profile: &'a ScheduleProfile,
    pub roots: &'a SystemCleanRoots,
    pub exclusions: &'a ExclusionList,
    pub reports_dir: &'a Path,
}

/// Corre a limpeza do perfil e grava o relatório. Todos os itens analisados
/// (incluindo protegidos/excluídos) passam por `delete_items`, que revalida
/// blocklist + exclusões por item — o relatório é sempre completo e honesto.
pub fn run_auto_cleanup(inputs: AutoRunInputs) -> io::Result<AutoCleanupReport> {
    let started_at_ms = now_ms();
    let blocklist = Blocklist::windows_default();
    let reports = system_clean::analyze_system_clean(inputs.roots, &blocklist);
    let mode = match inputs.profile.delete_mode {
        ScheduleDeleteMode::Recycle => DeleteMode::Recycle,
        ScheduleDeleteMode::Permanent => DeleteMode::Permanent,
    };
    let mut paths: Vec<String> = Vec::new();
    let mut category_errors: Vec<AutoCategoryError> = Vec::new();
    for category in &inputs.profile.categories {
        let Some(report) = reports
            .iter()
            .find(|report| report.id == clean_category_for(*category))
        else {
            continue;
        };
        if let Some(error) = &report.error {
            category_errors.push(AutoCategoryError {
                category: *category,
                error: *error,
            });
        }
        paths.extend(report.items.iter().map(|item| item.path.clone()));
    }
    let results = delete::delete_items(&paths, mode, &blocklist, inputs.exclusions, |_| {});
    let freed_bytes: u64 = results.iter().map(|result| result.freed_bytes).sum();
    let failed_count = results
        .iter()
        .filter(|result| is_real_failure(&result.status))
        .count();
    let report = AutoCleanupReport {
        version: REPORT_VERSION,
        id: new_report_id(),
        profile_id: DEFAULT_PROFILE_ID.to_string(),
        started_at_ms,
        finished_at_ms: now_ms(),
        delete_mode: inputs.profile.delete_mode,
        categories: inputs.profile.categories.clone(),
        item_count: results.len(),
        freed_bytes,
        failed_count,
        category_errors,
        results,
    };
    crate::core::scheduler::save_report(inputs.reports_dir, &report)?;
    Ok(report)
}

/// Caminho de produção do worker: raízes do ambiente, exclusões das definições
/// e relatório em `%LOCALAPPDATA%\Cleanarator\Reports`. O log de diagnóstico
/// vive aqui (e não no núcleo injetável) para os testes nunca escreverem nos
/// logs reais.
fn run_auto_cleanup_from_settings() -> io::Result<AutoCleanupReport> {
    let disk = settings::load_current().settings;
    let roots = SystemCleanRoots::from_environment();
    let exclusions = ExclusionList::from_settings(&disk);
    let reports_dir = default_reports_dir()?;
    let mode = match disk.schedule.delete_mode {
        ScheduleDeleteMode::Recycle => DeleteMode::Recycle,
        ScheduleDeleteMode::Permanent => DeleteMode::Permanent,
    };
    let report = run_auto_cleanup(AutoRunInputs {
        profile: &disk.schedule,
        roots: &roots,
        exclusions: &exclusions,
        reports_dir: &reports_dir,
    })?;
    // Diagnóstico best-effort (contagens/motivos tipados, sem caminhos pessoais).
    crate::core::diagnostics::log_operation_best_effort("autoCleanup", mode, &report.results, None);
    Ok(report)
}

/// Ponto de entrada headless antes do Tauri (mesmo padrão que
/// `--elevated-job` e `--compact-vhdx`). `None` sem `--auto` = arranque GUI.
///
/// Códigos de saída: 0 concluído sem falhas reais; 1 concluído com falhas
/// (o relatório detalha); 2 uso inválido (perfil desconhecido/valor em
/// falta); 3 falha fatal (relatório não foi escrito).
pub fn parse_auto_worker_cli(args: &[String]) -> Option<i32> {
    if !args.iter().any(|arg| arg == AUTO_ARG) {
        return None;
    }
    // `--profile <id>` é opcional; só `default` é conhecido — um id
    // desconhecido nunca corre outro perfil (recusa em vez de adivinhar).
    if let Some(pos) = args.iter().position(|arg| arg == PROFILE_ARG) {
        match args.get(pos + 1) {
            Some(value) if value == DEFAULT_PROFILE_ID => {}
            _ => return Some(2),
        }
    }
    Some(match run_auto_cleanup_from_settings() {
        Ok(report) => {
            if report.failed_count == 0 {
                0
            } else {
                1
            }
        }
        Err(_) => {
            // stderr é técnico (caminhos/erros de IO); o canal do utilizador
            // é o relatório JSON.
            eprintln!("cleanarator: automatic cleanup failed (no report written)");
            3
        }
    })
}

// ---------- «Executar agora» (lado pai, sem elevação) ----------

#[derive(Serialize, Clone, Copy, PartialEq, Eq, Debug)]
#[serde(rename_all = "camelCase")]
pub enum ScheduleRunStatus {
    Completed,
    TimedOut,
    LaunchFailed,
    WorkerFailed,
    InvalidProfile,
}

#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct ScheduleRunResult {
    pub status: ScheduleRunStatus,
    /// Presente quando o worker gravou o relatório (mesmo com falhas parciais).
    pub report: Option<AutoCleanupReport>,
}

pub fn auto_worker_args() -> Vec<String> {
    vec![
        AUTO_ARG.into(),
        PROFILE_ARG.into(),
        DEFAULT_PROFILE_ID.into(),
    ]
}

pub struct ScheduleRunOptions {
    pub reports_dir: PathBuf,
    pub executable: PathBuf,
    pub timeout: Duration,
    pub poll_interval: Duration,
}

impl Default for ScheduleRunOptions {
    fn default() -> Self {
        Self {
            reports_dir: default_reports_dir()
                .unwrap_or_else(|_| std::env::temp_dir().join("CleanaratorReports")),
            executable: std::env::current_exe().unwrap_or_default(),
            timeout: Duration::from_secs(AUTO_TIMEOUT_SECS),
            poll_interval: Duration::from_millis(150),
        }
    }
}

pub trait AutoWorkerLauncher {
    fn launch(&self, exe: &Path, args: &[String]) -> Result<Box<dyn ProcessHandle>, LaunchError>;
}

struct ChildHandle(Mutex<Child>);

impl ProcessHandle for ChildHandle {
    fn has_exited(&self) -> bool {
        let Ok(mut child) = self.0.lock() else {
            return true;
        };
        match child.try_wait() {
            Ok(Some(_)) => true,
            Ok(None) => false,
            Err(_) => true,
        }
    }
}

/// Lança o próprio executável SEM elevação (`std::process::Command`): a
/// limpeza agendada corre com os privilégios normais do utilizador.
pub struct SystemAutoLauncher;

impl AutoWorkerLauncher for SystemAutoLauncher {
    fn launch(&self, exe: &Path, args: &[String]) -> Result<Box<dyn ProcessHandle>, LaunchError> {
        if exe.as_os_str().is_empty() || !exe.is_absolute() {
            return Err(LaunchError::LaunchFailed);
        }
        let child = Command::new(exe)
            .args(args)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|_| LaunchError::LaunchFailed)?;
        Ok(Box::new(ChildHandle(Mutex::new(child))))
    }
}

fn list_report_file_names(dir: &Path) -> HashSet<String> {
    let Ok(entries) = fs::read_dir(dir) else {
        return HashSet::new();
    };
    entries
        .flatten()
        .map(|entry| entry.file_name().to_string_lossy().into_owned())
        .collect()
}

/// Procure o relatório mais recente que NÃO existia antes do lançamento
/// (snapshot de nomes — imune a resolução de relógio). Versão/id validados.
fn read_new_report(dir: &Path, before: &HashSet<String>) -> Option<AutoCleanupReport> {
    let Ok(entries) = fs::read_dir(dir) else {
        return None;
    };
    let mut best: Option<AutoCleanupReport> = None;
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        if !name.ends_with(".json") || name.starts_with('.') || before.contains(&name) {
            continue;
        }
        let Ok(bytes) = fs::read(entry.path()) else {
            continue;
        };
        let Ok(report) = serde_json::from_slice::<AutoCleanupReport>(&bytes) else {
            continue;
        };
        if report.version != REPORT_VERSION || !is_valid_report_id(&report.id) {
            continue;
        }
        let better = match &best {
            Some(current) => current.started_at_ms < report.started_at_ms,
            None => true,
        };
        if better {
            best = Some(report);
        }
    }
    best
}

/// Lança o worker `--auto` e espera o relatório. O timeout NUNCA mata o
/// processo (invariante do repo); worker que sai sem relatório → `WorkerFailed`.
pub fn run_schedule_now_with<L: AutoWorkerLauncher>(
    profile: &ScheduleProfile,
    opts: &ScheduleRunOptions,
    launcher: &L,
) -> ScheduleRunResult {
    // Valida o perfil sem mutar as definições: hora inválida, perfil semanal
    // sem dia ou sem categorias → nada é lançado.
    let invalid = incompatible_bin_mode(profile)
        || parse_hh_mm(&profile.time).is_none()
        || (profile.frequency == ScheduleFrequency::Weekly && profile.weekday.is_none())
        || profile.categories.is_empty();
    if invalid {
        return ScheduleRunResult {
            status: ScheduleRunStatus::InvalidProfile,
            report: None,
        };
    }
    let before = list_report_file_names(&opts.reports_dir);
    let handle = match launcher.launch(&opts.executable, &auto_worker_args()) {
        Ok(handle) => handle,
        Err(_) => {
            return ScheduleRunResult {
                status: ScheduleRunStatus::LaunchFailed,
                report: None,
            }
        }
    };
    // Mantém `_handle` vivo até sair da função (fecha no Drop, nunca mata).
    let _handle = handle;
    let started = Instant::now();
    loop {
        if let Some(report) = read_new_report(&opts.reports_dir, &before) {
            return ScheduleRunResult {
                status: ScheduleRunStatus::Completed,
                report: Some(report),
            };
        }
        if _handle.has_exited() {
            // Pequena tolerância para leitura imediata pós-terminação (AV).
            thread::sleep(Duration::from_millis(50).min(opts.poll_interval));
            if let Some(report) = read_new_report(&opts.reports_dir, &before) {
                return ScheduleRunResult {
                    status: ScheduleRunStatus::Completed,
                    report: Some(report),
                };
            }
            return ScheduleRunResult {
                status: ScheduleRunStatus::WorkerFailed,
                report: None,
            };
        }
        if started.elapsed() >= opts.timeout {
            // Nunca matamos o worker — apenas deixamos de esperar.
            return ScheduleRunResult {
                status: ScheduleRunStatus::TimedOut,
                report: None,
            };
        }
        thread::sleep(opts.poll_interval);
    }
}

pub fn run_schedule_now(expected: &ScheduleProfile) -> ScheduleRunResult {
    let disk = settings::load_current().settings;
    // O worker usa o perfil guardado. Recusar se o ecrã apresentou outro modo ou categorias.
    if &disk.schedule != expected {
        return ScheduleRunResult { status: ScheduleRunStatus::InvalidProfile, report: None };
    }
    run_schedule_now_with(&disk.schedule, &ScheduleRunOptions::default(), &SystemAutoLauncher)
}

// ---------- Comandos de alto nível (produção) ----------

#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct ScheduleInfo {
    pub profile: ScheduleProfile,
    pub task_name: String,
    pub task_registered: bool,
    /// Só quando `enabled`; calculado no fuso local (None fora do Windows).
    pub next_run_at_ms: Option<u64>,
    pub last_report: Option<AutoReportSummary>,
}

#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct ScheduleSaveResult {
    /// Perfil já sanitizado e (normalmente) persistido.
    pub profile: ScheduleProfile,
    pub task_registered: bool,
    pub error: Option<ScheduleErrorCode>,
    /// Trecho técnico da CLI (stderr do schtasks) — nunca texto de UI.
    pub detail: Option<String>,
}

#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct ScheduleRemoveResult {
    pub task_removed: bool,
    pub profile: ScheduleProfile,
    pub error: Option<ScheduleErrorCode>,
    pub detail: Option<String>,
}

pub fn get_schedule_info() -> ScheduleInfo {
    let disk = settings::load_current().settings;
    let profile = disk.schedule;
    let task_registered = task_is_registered(&mut SystemTaskRunner);
    let next_run_at_ms = if profile.enabled {
        next_run_epoch_ms(&profile, now_ms())
    } else {
        None
    };
    let last_report = default_reports_dir().ok().and_then(|dir| latest_report_summary(&dir));
    ScheduleInfo {
        profile,
        task_name: TASK_NAME.to_string(),
        task_registered,
        next_run_at_ms,
        last_report,
    }
}

/// Guarda o perfil e sincroniza a tarefa:
/// - `enabled = true`: persiste primeiro (o perfil fica guardado mesmo que o
///   registo da tarefa falhe — a UI pode repetir) e depois cria/atualiza.
/// - `enabled = false`: remove a tarefa PRIMEIRO; só persiste o desligamento
///   quando a tarefa já não existe (as definições nunca mentem sobre uma
///   tarefa que continua a correr).
pub fn save_schedule(profile: ScheduleProfile) -> ScheduleSaveResult {
    let clean = settings::sanitize_schedule(profile);
    let current = settings::load_current().settings;
    if clean.enabled && incompatible_bin_mode(&clean) {
        return ScheduleSaveResult {
            profile: current.schedule,
            task_registered: false,
            error: Some(ScheduleErrorCode::InvalidProfile),
            detail: None,
        };
    }
    if clean.enabled {
        let mut next = current;
        next.schedule = clean.clone();
        let saved = match settings::save_current(&next) {
            Ok(saved) => saved,
            Err(_) => {
                return ScheduleSaveResult {
                    profile: clean,
                    task_registered: false,
                    error: Some(ScheduleErrorCode::Io),
                    detail: None,
                }
            }
        };
        let exe = std::env::current_exe()
            .map(|path| path.to_string_lossy().into_owned())
            .unwrap_or_default();
        let mut runner = SystemTaskRunner;
        match register_task(&mut runner, &clean, &exe) {
            Ok(()) => ScheduleSaveResult {
                profile: saved.schedule,
                task_registered: true,
                error: None,
                detail: None,
            },
            Err((code, detail)) => ScheduleSaveResult {
                profile: saved.schedule,
                task_registered: false,
                error: Some(code),
                detail,
            },
        }
    } else {
        let mut runner = SystemTaskRunner;
        if let Err((code, detail)) = delete_task(&mut runner) {
            // A tarefa continua a existir: não persistimos o desligamento.
            return ScheduleSaveResult {
                profile: current.schedule,
                task_registered: true,
                error: Some(code),
                detail,
            };
        }
        let mut next = current;
        next.schedule = clean;
        match settings::save_current(&next) {
            Ok(saved) => ScheduleSaveResult {
                profile: saved.schedule,
                task_registered: false,
                error: None,
                detail: None,
            },
            Err(_) => ScheduleSaveResult {
                profile: next.schedule,
                task_registered: false,
                error: Some(ScheduleErrorCode::Io),
                detail: None,
            },
        }
    }
}

/// Remove a tarefa e desliga o opt-in. Se a remoção falhar, as definições
/// NÃO mudam (a tarefa continua a existir — não podemos mentir sobre ela).
pub fn remove_schedule() -> ScheduleRemoveResult {
    let current = settings::load_current().settings;
    let mut runner = SystemTaskRunner;
    match delete_task(&mut runner) {
        Err((code, detail)) => ScheduleRemoveResult {
            task_removed: false,
            profile: current.schedule,
            error: Some(code),
            detail,
        },
        Ok(_) => {
            let mut next = current;
            next.schedule.enabled = false;
            match settings::save_current(&next) {
                Ok(saved) => ScheduleRemoveResult {
                    task_removed: true,
                    profile: saved.schedule,
                    error: None,
                    detail: None,
                },
                Err(_) => ScheduleRemoveResult {
                    task_removed: true,
                    profile: next.schedule,
                    error: Some(ScheduleErrorCode::Io),
                    detail: None,
                },
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp(name: &str) -> PathBuf {
        static N: AtomicU64 = AtomicU64::new(0);
        let n = N.fetch_add(1, Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!(
            "cleanarator-sched-{name}-{}-{n}",
            std::process::id()
        ));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn profile_with(time: &str, categories: Vec<ScheduleCategory>) -> ScheduleProfile {
        ScheduleProfile {
            enabled: true,
            frequency: ScheduleFrequency::Daily,
            weekday: None,
            time: time.into(),
            categories,
            delete_mode: ScheduleDeleteMode::Permanent,
        }
    }

    // ---------- Builders e operações de tarefa (runner falso) ----------

    #[test]
    fn create_args_have_exact_schtasks_shape_for_daily_and_weekly() {
        let exe = r"C:\Program Files\Cleanarator\cleanarator.exe";
        let daily = profile_with("09:05", vec![ScheduleCategory::UserTemp]);
        let args = build_create_args(&daily, exe).unwrap();
        let expected: Vec<String> = vec![
            "/Create".into(),
            "/F".into(),
            "/TN".into(),
            TASK_NAME.into(),
            "/TR".into(),
            format!("\"{exe}\" --auto --profile default"),
            "/SC".into(),
            "DAILY".into(),
            "/ST".into(),
            "09:05".into(),
        ];
        assert_eq!(args, expected);
        assert!(
            !args.iter().any(|a| a == "/RU" || a == "/RP" || a == "/RL"),
            "a tarefa nunca eleva nem grava password"
        );

        let mut weekly = profile_with("7:30", vec![ScheduleCategory::BrowserCache]);
        weekly.frequency = ScheduleFrequency::Weekly;
        weekly.weekday = Some(ScheduleWeekday::Sun);
        let args = build_create_args(&weekly, exe).unwrap();
        assert!(args.windows(4).any(|w| w == ["/SC", "WEEKLY", "/D", "SUN"]));
        assert!(args.windows(2).any(|w| w == ["/ST", "07:30"]));

        // Executável inválido (aspas/relativo) ou hora inválida → None.
        assert!(build_create_args(&daily, r#"C:\a"b.exe"#).is_none());
        assert!(build_create_args(&daily, "relativo.exe").is_none());
        assert!(build_create_args(&profile_with("25:00", daily.categories.clone()), exe).is_none());
    }

    #[test]
    fn task_operations_use_injected_runner_and_type_their_errors() {
        #[derive(Default)]
        struct FakeRunner {
            calls: Vec<(String, Vec<String>)>,
            query_ok: bool,
            delete_ok: bool,
            output: String,
        }
        impl ScheduleTaskRunner for FakeRunner {
            fn run(&mut self, program: &str, args: &[String], _: u64) -> ScheduleCommandOutcome {
                self.calls.push((program.to_string(), args.to_vec()));
                let ok = if args.iter().any(|a| a == "/Query") {
                    self.query_ok
                } else if args.iter().any(|a| a == "/Delete") {
                    self.delete_ok
                } else {
                    true
                };
                ScheduleCommandOutcome {
                    ok,
                    _exit_code: Some(i32::from(ok)),
                    output: self.output.clone(),
                }
            }
        }

        let exe = r"C:\Apps\cleanarator.exe";
        let profile = profile_with("09:00", vec![ScheduleCategory::UserTemp]);

        // Registo: /Create /F com o argv exato.
        let mut runner = FakeRunner {
            output: "OK".into(),
            ..Default::default()
        };
        register_task(&mut runner, &profile, exe).unwrap();
        assert_eq!(runner.calls.len(), 1);
        assert_eq!(runner.calls[0].0, "schtasks.exe");
        assert_eq!(runner.calls[0].1[0], "/Create");
        assert!(runner.calls[0].1.contains(&"/F".to_string()));

        // Executável inválido → ExeNotFound sem lançar processo.
        let mut runner = FakeRunner::default();
        let err = register_task(&mut runner, &profile, "").unwrap_err();
        assert_eq!(err.0, ScheduleErrorCode::ExeNotFound);
        assert!(runner.calls.is_empty());

        // Consulta: exit code decide registo.
        let mut runner = FakeRunner::default();
        assert!(!task_is_registered(&mut runner));
        let mut runner = FakeRunner {
            query_ok: true,
            ..Default::default()
        };
        assert!(task_is_registered(&mut runner));

        // Remoção inexistente → Ok(false) sem /Delete.
        let mut runner = FakeRunner::default();
        assert_eq!(delete_task(&mut runner).unwrap(), false);
        assert!(!runner.calls.iter().any(|(_, a)| a[0] == "/Delete"));

        // Remoção existente → /Delete; falha → erro tipado com detail.
        let mut runner = FakeRunner {
            query_ok: true,
            output: "ERROR: access denied".into(),
            ..Default::default()
        };
        let err = delete_task(&mut runner).unwrap_err();
        assert_eq!(err.0, ScheduleErrorCode::SchtasksFailed);
        assert_eq!(err.1.as_deref(), Some("ERROR: access denied"));
        let mut runner = FakeRunner {
            query_ok: true,
            delete_ok: true,
            ..Default::default()
        };
        assert_eq!(delete_task(&mut runner).unwrap(), true);
    }

    // ---------- Datas civis e próxima execução ----------

    #[test]
    fn civil_helpers_roundtrip_known_dates() {
        // 1970-01-01 (epoch) e datas conhecidas, inclusivamente bissextas.
        assert_eq!(civil_from_days(0), (1970, 1, 1));
        assert_eq!(days_from_civil(1970, 1, 1), 0);
        assert_eq!(civil_from_days(days_from_civil(2000, 2, 29)), (2000, 2, 29));
        assert_eq!(civil_from_days(days_from_civil(2024, 2, 29)), (2024, 2, 29));
        assert_eq!(civil_from_days(days_from_civil(2026, 12, 28)), (2026, 12, 28));
        assert_eq!(civil_from_days(days_from_civil(1969, 12, 31)), (1969, 12, 31));
        // Epoch UTC em componentes: 1970-01-01T00:00:00Z e +1 dia e 1h.
        assert_eq!(
            civil_from_epoch_ms(0),
            CivilDateTime { year: 1970, month: 1, day: 1, hour: 0, minute: 0 }
        );
        assert_eq!(
            civil_from_epoch_ms(90_061_000),
            CivilDateTime { year: 1970, month: 1, day: 2, hour: 1, minute: 1 }
        );
        // Índice de dia da semana: 1970-01-01 era quinta (4 com 0=domingo).
        assert_eq!(
            civil_weekday_index(&CivilDateTime { year: 1970, month: 1, day: 1, hour: 0, minute: 0 }),
            4
        );
        assert_eq!(
            civil_weekday_index(&CivilDateTime { year: 2026, month: 12, day: 28, hour: 0, minute: 0 }),
            1,
            "28/12/2026 é segunda-feira"
        );
    }

    #[test]
    fn next_run_civil_handles_daily_weekly_and_rollovers() {
        let monday_08 = CivilDateTime { year: 2026, month: 12, day: 28, hour: 8, minute: 0 };

        // Diário antes/depois da hora e exatamente à hora.
        let daily = profile_with("09:00", vec![ScheduleCategory::UserTemp]);
        assert_eq!(
            next_run_civil(&daily, monday_08),
            Some(CivilDateTime { year: 2026, month: 12, day: 28, hour: 9, minute: 0 })
        );
        let at_09 = CivilDateTime { year: 2026, month: 12, day: 28, hour: 9, minute: 0 };
        assert_eq!(
            next_run_civil(&daily, at_09),
            Some(CivilDateTime { year: 2026, month: 12, day: 29, hour: 9, minute: 0 }),
            "à hora exata a execução atual já ocorreu"
        );
        let late = CivilDateTime { year: 2026, month: 12, day: 31, hour: 23, minute: 30 };
        assert_eq!(
            next_run_civil(&daily, late),
            Some(CivilDateTime { year: 2027, month: 1, day: 1, hour: 9, minute: 0 }),
            "rotação de ano"
        );

        // Semanal: mesmo dia (slot já passou) → próxima semana.
        let mut weekly = profile_with("09:00", vec![ScheduleCategory::UserTemp]);
        weekly.frequency = ScheduleFrequency::Weekly;
        weekly.weekday = Some(ScheduleWeekday::Mon);
        assert_eq!(
            next_run_civil(&weekly, at_09),
            Some(CivilDateTime { year: 2027, month: 1, day: 4, hour: 9, minute: 0 }),
            "segunda seguinte (28/12 → 04/01)"
        );
        // Semana com viragem de mês.
        let fri = CivilDateTime { year: 2026, month: 12, day: 25, hour: 23, minute: 0 };
        weekly.weekday = Some(ScheduleWeekday::Wed);
        assert_eq!(
            next_run_civil(&weekly, fri),
            Some(CivilDateTime { year: 2026, month: 12, day: 30, hour: 9, minute: 0 })
        );

        // Perfil inválido → None (nunca adivinhar).
        weekly.weekday = None;
        assert_eq!(next_run_civil(&weekly, monday_08), None);
        assert_eq!(next_run_civil(&profile_with("99:99", daily.categories), monday_08), None);
    }

    #[cfg(windows)]
    #[test]
    fn next_run_epoch_ms_is_sane_for_current_machine() {
        let now = now_ms();
        let daily = profile_with("09:00", vec![ScheduleCategory::UserTemp]);
        let next = next_run_epoch_ms(&daily, now).expect("fuso local disponível no Windows");
        assert!(next >= now, "a próxima execução nunca fica no passado");
        // Diferença máxima < 8 dias (semanal) para qualquer perfil.
        let mut weekly = profile_with("23:59", vec![ScheduleCategory::UserTemp]);
        weekly.frequency = ScheduleFrequency::Weekly;
        weekly.weekday = Some(ScheduleWeekday::Tue);
        let next = next_run_epoch_ms(&weekly, now).unwrap();
        assert!(next - now < 8 * 86_400_000);
    }

    // ---------- Relatório: gravação, retenção, resumo ----------

    fn sample_report(started_at_ms: u64, results: Vec<DeleteItemResult>) -> AutoCleanupReport {
        AutoCleanupReport {
            version: REPORT_VERSION,
            id: new_report_id(),
            profile_id: DEFAULT_PROFILE_ID.into(),
            started_at_ms,
            finished_at_ms: started_at_ms + 1000,
            delete_mode: ScheduleDeleteMode::Recycle,
            categories: vec![ScheduleCategory::UserTemp],
            item_count: results.len(),
            freed_bytes: results.iter().map(|r| r.freed_bytes).sum(),
            failed_count: results
                .iter()
                .filter(|r| is_real_failure(&r.status))
                .count(),
            category_errors: Vec::new(),
            results,
        }
    }

    #[test]
    fn report_files_use_utc_stem_never_overwrite_and_prune_to_20() {
        let dir = tmp("reports");
        let base_ms = 1_766_900_000_000u64;
        // Dois relatórios no mesmo segundo: o segundo ganha sufixo -2.
        let first = sample_report(base_ms, Vec::new());
        let path1 = save_report(&dir, &first).unwrap();
        let second = sample_report(base_ms, Vec::new());
        let path2 = save_report(&dir, &second).unwrap();
        assert_ne!(path1, path2, "colisão no mesmo segundo nunca sobrescreve");
        let stem1 = path1.file_stem().unwrap().to_string_lossy().into_owned();
        assert!(stem1.starts_with("auto-") && stem1.ends_with('Z'), "{stem1}");
        let stem2 = path2.file_stem().unwrap().to_string_lossy().into_owned();
        assert!(stem2.starts_with("auto-") && stem2.ends_with("-2"), "{stem2}");
        // Conteúdo faz round-trip e o mais recente (por startedAtMs) é encontrado.
        let loaded: AutoCleanupReport =
            serde_json::from_slice(&fs::read(&path1).unwrap()).unwrap();
        assert_eq!(loaded.id, first.id);
        let third = sample_report(base_ms + 60_000, Vec::new());
        save_report(&dir, &third).unwrap();
        let (path, report) = latest_report(&dir).unwrap();
        assert!(path.exists());
        assert_eq!(report.id, third.id, "mais recente por startedAtMs");
        // Ficheiro corrompido é ignorado, nunca rebenta.
        fs::write(dir.join("auto-broken.json"), b"{ not json").unwrap();
        assert!(latest_report(&dir).is_some());

        // Retenção: com mais relatórios, ficam os 20 mais recentes.
        for i in 0..25u64 {
            let report = sample_report(base_ms + 120_000 + i * 1000, Vec::new());
            save_report(&dir, &report).unwrap();
        }
        let remaining = fs::read_dir(&dir).unwrap().flatten().count();
        assert_eq!(remaining, REPORT_RETENTION_COUNT, "retenção 20 ficheiros");
        fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn summarize_counts_statuses_and_caps_failures() {
        let results = vec![
            delete::make_result(r"C:\a", DeleteStatus::Deleted, 100, 100, None, None),
            delete::make_result(r"C:\b", DeleteStatus::Recycled, 0, 50, None, None),
            delete::make_result(r"C:\c", DeleteStatus::Protected, 0, 0, Some(DeleteReason::ExcludedByUser), None),
            delete::make_result(r"C:\d", DeleteStatus::Failed, 0, 10, Some(DeleteReason::RecycleAborted), None),
            delete::make_result(r"C:\e", DeleteStatus::NotFound, 0, 0, None, None),
        ];
        let report = sample_report(1000, results);
        let summary = summarize_report(&report, r"C:\Reports\auto-x.json");
        assert_eq!(summary.deleted_count, 1);
        assert_eq!(summary.recycled_count, 1);
        assert_eq!(summary.protected_count, 1);
        // NotFound não é falha real; Failed é.
        assert_eq!(summary.failed_count, 1);
        assert_eq!(summary.freed_bytes, 100);
        assert_eq!(summary.moved_bytes, 50);
        assert_eq!(summary.failures.len(), 1);
        assert_eq!(summary.failures[0].path, r"C:\d");
        assert_eq!(summary.failures[0].reason, Some(DeleteReason::RecycleAborted));
        assert_eq!(report.failed_count, 1, "exit code conta só falhas reais");

        // Teto de 50 falhas no resumo (o ficheiro continua completo).
        let many: Vec<DeleteItemResult> = (0..80)
            .map(|i| {
                delete::make_result(
                    &format!(r"C:\f{i}"),
                    DeleteStatus::Failed,
                    0,
                    1,
                    None,
                    None,
                )
            })
            .collect();
        let big = sample_report(2000, many);
        let summary = summarize_report(&big, "");
        assert_eq!(summary.failures.len(), FAILURES_CAP);
        assert_eq!(summary.failed_count, 80);
        assert_eq!(big.results.len(), 80);
    }

    // ---------- Worker com árvores sintéticas (nunca dados reais) ----------

    #[test]
    fn auto_cleanup_deletes_selected_categories_and_reports_every_item() {
        let base = tmp("worker");
        let user_temp = base.join("user-temp");
        fs::create_dir_all(user_temp.join("sub")).unwrap();
        fs::write(user_temp.join("loose.tmp"), b"abc").unwrap(); // 3
        fs::write(user_temp.join("sub").join("a.bin"), b"12345").unwrap(); // 5 (pasta sub)
        let keep = user_temp.join("keep.tmp");
        fs::write(&keep, b"xx").unwrap(); // 2 — excluído nas definições

        let recycle = base.join(r"$Recycle.Bin");
        let sid = recycle.join("S-1-5-21-000");
        fs::create_dir_all(&sid).unwrap();
        fs::write(sid.join("$RABC123.tmp"), b"123").unwrap(); // 3

        // Raiz de BrowserCache que não é diretoria → erro de categoria legível
        // no relatório (falhas de leitura nunca são silenciadas).
        let broken_cache_root = base.join("not-a-dir.tmp");
        fs::write(&broken_cache_root, b"x").unwrap();

        let profile = ScheduleProfile {
            categories: vec![
                ScheduleCategory::UserTemp,
                ScheduleCategory::BrowserCache,
                ScheduleCategory::RecycleBin,
            ],
            delete_mode: ScheduleDeleteMode::Permanent,
            ..profile_with("09:00", Vec::new())
        };
        let roots = SystemCleanRoots {
            user_temp: Some(user_temp.clone()),
            system_temp: None,
            windows_update_temp: None,
            browser_caches: vec![broken_cache_root],
            recycle_bins: vec![recycle],
        };
        let exclusions = ExclusionList::new(&[keep.to_string_lossy().into_owned()]);
        let reports_dir = base.join("reports");

        let report = run_auto_cleanup(AutoRunInputs {
            profile: &profile,
            roots: &roots,
            exclusions: &exclusions,
            reports_dir: &reports_dir,
        })
        .unwrap();

        // Itens: loose.tmp + sub/ + keep.tmp(excluído) + $RABC123.tmp = 4.
        assert_eq!(report.item_count, 4);
        assert_eq!(report.failed_count, 0);
        // 3 + 5 + 3 = 11 libertados (keep.tmp intacto).
        assert_eq!(report.freed_bytes, 11);

        let keep_path = keep.to_string_lossy().into_owned();
        let keep_result = report
            .results
            .iter()
            .find(|r| r.path.eq_ignore_ascii_case(&keep_path))
            .unwrap();
        assert_eq!(keep_result.status, DeleteStatus::Protected);
        assert_eq!(keep_result.reason, Some(DeleteReason::ExcludedByUser));
        let bin_result = report
            .results
            .iter()
            .find(|r| r.path.ends_with("$RABC123.tmp"))
            .unwrap();
        assert_eq!(bin_result.status, DeleteStatus::Deleted);

        // Erro de categoria legível aparece no relatório (nunca silencioso).
        assert_eq!(report.category_errors.len(), 1);
        assert_eq!(report.category_errors[0].category, ScheduleCategory::BrowserCache);

        // Ficheiros: removidos menos o excluído.
        assert!(!user_temp.join("loose.tmp").exists());
        assert!(!user_temp.join("sub").exists());
        assert!(keep.exists(), "exclusão do Rust é respeitada");
        assert!(!sid.join("$RABC123.tmp").exists());

        // Relatório gravado em disco (escrita atómica) e faz round-trip.
        let written: Vec<_> = fs::read_dir(&reports_dir).unwrap().flatten().collect();
        assert_eq!(written.len(), 1);
        let on_disk: AutoCleanupReport =
            serde_json::from_slice(&fs::read(written[0].path()).unwrap()).unwrap();
        assert_eq!(on_disk.id, report.id);
        assert_eq!(on_disk.item_count, 4);
        fs::remove_dir_all(&base).ok();
    }

    #[test]
    fn auto_cleanup_recycle_mode_moves_items_without_permanent_delete() {
        let base = tmp("recycle-mode");
        let user_temp = base.join("user-temp");
        fs::create_dir_all(&user_temp).unwrap();
        fs::write(user_temp.join("a.tmp"), b"12345").unwrap();
        let roots = SystemCleanRoots {
            user_temp: Some(user_temp.clone()),
            system_temp: None,
            windows_update_temp: None,
            browser_caches: Vec::new(),
            recycle_bins: Vec::new(),
        };
        let reports_dir = base.join("reports");
        let profile = ScheduleProfile {
            categories: vec![ScheduleCategory::UserTemp],
            delete_mode: ScheduleDeleteMode::Recycle,
            ..profile_with("09:00", Vec::new())
        };
        let report = run_auto_cleanup(AutoRunInputs {
            profile: &profile,
            roots: &roots,
            exclusions: &ExclusionList::default(),
            reports_dir: &reports_dir,
        })
        .unwrap();
        assert_eq!(report.item_count, 1);
        let result = &report.results[0];
        assert_eq!(result.freed_bytes, 0);
        match result.status {
            DeleteStatus::Recycled => assert!(!user_temp.join("a.tmp").exists()),
            DeleteStatus::Failed if result.reason == Some(crate::core::delete::DeleteReason::RecycleWouldDelete) => {
                assert_eq!(fs::read(user_temp.join("a.tmp")).unwrap(), b"12345");
            }
            _ => panic!("a tarefa não pode forçar uma remoção permanente: {result:?}"),
        }
        fs::remove_dir_all(&base).ok();
    }

    // ---------- «Executar agora» (launcher falso) ----------

    struct DeadHandle;
    impl ProcessHandle for DeadHandle {
        fn has_exited(&self) -> bool {
            true
        }
    }
    struct LiveHandle;
    impl ProcessHandle for LiveHandle {
        fn has_exited(&self) -> bool {
            false
        }
    }

    fn run_options(reports_dir: PathBuf, timeout: Duration) -> ScheduleRunOptions {
        ScheduleRunOptions {
            reports_dir,
            executable: std::env::current_exe().unwrap(),
            timeout,
            poll_interval: Duration::from_millis(10),
        }
    }

    #[test]
    fn run_now_statuses_are_typed_and_timeout_never_kills() {
        let base = tmp("run-now");
        let reports_dir = base.join("reports");
        fs::create_dir_all(&reports_dir).unwrap();
        let profile = profile_with("09:00", vec![ScheduleCategory::UserTemp]);

        // Completed: o launcher writes o relatório e sai.
        struct WritingLauncher(PathBuf);
        impl AutoWorkerLauncher for WritingLauncher {
            fn launch(&self, _: &Path, _: &[String]) -> Result<Box<dyn ProcessHandle>, LaunchError> {
                let report = sample_report(now_ms(), Vec::new());
                save_report(&self.0, &report).unwrap();
                Ok(Box::new(DeadHandle))
            }
        }
        let out = run_schedule_now_with(
            &profile,
            &run_options(reports_dir.clone(), Duration::from_secs(2)),
            &WritingLauncher(reports_dir.clone()),
        );
        assert_eq!(out.status, ScheduleRunStatus::Completed);
        assert!(out.report.is_some());

        // Worker que sai sem relatório → WorkerFailed.
        struct SilentLauncher;
        impl AutoWorkerLauncher for SilentLauncher {
            fn launch(&self, _: &Path, _: &[String]) -> Result<Box<dyn ProcessHandle>, LaunchError> {
                Ok(Box::new(DeadHandle))
            }
        }
        let out = run_schedule_now_with(
            &profile,
            &run_options(reports_dir.clone(), Duration::from_secs(2)),
            &SilentLauncher,
        );
        assert_eq!(out.status, ScheduleRunStatus::WorkerFailed);

        // Launcher que falha → LaunchFailed.
        struct FailingLauncher;
        impl AutoWorkerLauncher for FailingLauncher {
            fn launch(&self, _: &Path, _: &[String]) -> Result<Box<dyn ProcessHandle>, LaunchError> {
                Err(LaunchError::LaunchFailed)
            }
        }
        let out = run_schedule_now_with(
            &profile,
            &run_options(reports_dir.clone(), Duration::from_secs(2)),
            &FailingLauncher,
        );
        assert_eq!(out.status, ScheduleRunStatus::LaunchFailed);

        // Timeout com processo vivo → TimedOut e devolve rápido (não mata).
        struct HangingLauncher;
        impl AutoWorkerLauncher for HangingLauncher {
            fn launch(&self, _: &Path, _: &[String]) -> Result<Box<dyn ProcessHandle>, LaunchError> {
                Ok(Box::new(LiveHandle))
            }
        }
        let started = Instant::now();
        let out = run_schedule_now_with(
            &profile,
            &run_options(reports_dir, Duration::from_millis(80)),
            &HangingLauncher,
        );
        assert_eq!(out.status, ScheduleRunStatus::TimedOut);
        assert!(started.elapsed() < Duration::from_secs(3));

        // Perfil inválido → InvalidProfile sem lançar nada.
        struct CountingLauncher(AtomicU64);
        impl AutoWorkerLauncher for CountingLauncher {
            fn launch(&self, _: &Path, _: &[String]) -> Result<Box<dyn ProcessHandle>, LaunchError> {
                self.0.fetch_add(1, Ordering::SeqCst);
                Err(LaunchError::LaunchFailed)
            }
        }
        let counter = CountingLauncher(AtomicU64::new(0));
        let out = run_schedule_now_with(
            &profile_with("bad-time", vec![ScheduleCategory::UserTemp]),
            &run_options(base.join("x"), Duration::from_secs(1)),
            &counter,
        );
        assert_eq!(out.status, ScheduleRunStatus::InvalidProfile);
        let mut bin = profile_with("09:00", vec![ScheduleCategory::RecycleBin]);
        bin.delete_mode = ScheduleDeleteMode::Recycle;
        assert!(build_create_args(&bin, r"C:\Cleanarator\cleanarator.exe").is_none());
        let out = run_schedule_now_with(&bin, &run_options(base.join("x"), Duration::from_secs(1)), &counter);
        assert_eq!(out.status, ScheduleRunStatus::InvalidProfile);
        assert_eq!(counter.0.load(Ordering::SeqCst), 0);
        fs::remove_dir_all(&base).ok();
    }

    // ---------- CLI `--auto` (só ramos que não correm limpeza real) ----------

    #[test]
    fn cli_parser_requires_auto_flag_and_rejects_unknown_profiles() {
        // Sem --auto: arranque GUI normal (None).
        assert_eq!(parse_auto_worker_cli(&["app.exe".into()]), None);
        assert_eq!(
            parse_auto_worker_cli(&["app.exe".into(), "--elevated-job".into(), "j.json".into()]),
            None
        );
        // --profile sem valor ou com id desconhecido: uso inválido (exit 2),
        // sem correr qualquer limpeza.
        assert_eq!(
            parse_auto_worker_cli(&["app.exe".into(), AUTO_ARG.into(), PROFILE_ARG.into()]),
            Some(2)
        );
        assert_eq!(
            parse_auto_worker_cli(&[
                "app.exe".into(),
                AUTO_ARG.into(),
                PROFILE_ARG.into(),
                "outro-perfil".into(),
            ]),
            Some(2)
        );
        // argv do «Executar agora» é estável.
        assert_eq!(
            auto_worker_args(),
            vec!["--auto".to_string(), "--profile".to_string(), "default".to_string()]
        );
    }
}
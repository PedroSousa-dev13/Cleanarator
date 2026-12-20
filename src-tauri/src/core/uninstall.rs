// Desinstalação oficial (FR-02). Executa a linha `UninstallString`/
// `QuietUninstallString` do registo — nunca apaga nada "por cima" da
// desinstalação. Aguarda o fim do processo (com timeout) e reporta o código
// de saída ou o erro, sempre com motivo.

use serde::Serialize;
use std::path::Path;
use std::process::Command;
use std::thread;
use std::time::{Duration, Instant};

#[derive(Serialize, Clone, Copy, PartialEq, Eq, Debug)]
#[serde(rename_all = "camelCase")]
pub enum UninstallStatus {
    Success,
    Failed,
    NoUninstallString,
}

/// Motivo da falha, mapeado para texto PT-PT na interface (i18n por chave).
#[derive(Serialize, Clone, Copy, PartialEq, Eq, Debug)]
#[serde(rename_all = "camelCase")]
pub enum UninstallFailure {
    InvalidCommand,
    SpawnFailed,
    NonZeroExit,
    TerminatedWithoutCode,
    Timeout,
}

#[derive(Serialize, Clone, PartialEq, Eq, Debug)]
#[serde(rename_all = "camelCase")]
pub struct UninstallResult {
    pub status: UninstallStatus,
    /// Código de saída do desinstalador, quando este chegou a terminar.
    pub exit_code: Option<i32>,
    /// Motivo quando o estado é `Failed`.
    pub failure: Option<UninstallFailure>,
}

/// Timeout por omissão do desinstalador (10 minutos — instaladores grandes
/// podem demorar; o estado "em execução" na linha cobre a espera do utilizador).
pub const DEFAULT_TIMEOUT_SECS: u64 = 600;

/// Poll do processo: barato e suficiente para um desinstalador interativo.
const POLL: Duration = Duration::from_millis(200);

/// Executa o desinstalador oficial e aguarda o término.
/// `uninstall_string` é o valor cru do registo (exe com/sem argumentos,
/// msiexec, .bat/.cmd). Só devolve `Failed`/`Success` depois de o processo
/// acabar (ou do timeout o matar).
pub fn run_official_uninstaller(
    uninstall_string: &str,
    timeout_secs: u64,
) -> UninstallResult {
    let line = uninstall_string.trim();
    if line.is_empty() {
        return result(UninstallStatus::NoUninstallString, None, None);
    }

    let (program, args) = parse_command_line(line);
    if program.is_empty() {
        return result(
            UninstallStatus::Failed,
            None,
            Some(UninstallFailure::InvalidCommand),
        );
    }

    let mut child = match spawn_batch_aware(&program, &args) {
        Ok(child) => child,
        Err(_) => {
            return result(
                UninstallStatus::Failed,
                None,
                Some(UninstallFailure::SpawnFailed),
            )
        }
    };

    let started = Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(status)) => {
                let code = status.code();
                return match code {
                    Some(0) => result(UninstallStatus::Success, Some(0), None),
                    Some(other) => result(
                        UninstallStatus::Failed,
                        Some(other),
                        Some(UninstallFailure::NonZeroExit),
                    ),
                    // Terminado sem código (ex.: morto): falha com motivo.
                    None => result(
                        UninstallStatus::Failed,
                        None,
                        Some(UninstallFailure::TerminatedWithoutCode),
                    ),
                };
            }
            Ok(None) => {
                if started.elapsed().as_secs() >= timeout_secs {
                    let _ = child.kill();
                    let _ = child.wait();
                    return result(
                        UninstallStatus::Failed,
                        None,
                        Some(UninstallFailure::Timeout),
                    );
                }
                thread::sleep(POLL);
            }
            Err(_) => {
                return result(
                    UninstallStatus::Failed,
                    None,
                    Some(UninstallFailure::TerminatedWithoutCode),
                );
            }
        }
    }
}

/// .bat/.cmd só arrancam via interprete de comandos no Windows.
fn spawn_batch_aware(program: &str, args: &[String]) -> std::io::Result<std::process::Child> {
    if is_batch(program) {
        let mut cmd = Command::new("cmd.exe");
        cmd.arg("/C").arg(program).args(args);
        cmd.spawn()
    } else {
        Command::new(program).args(args).spawn()
    }
}

fn is_batch(program: &str) -> bool {
    Path::new(program)
        .extension()
        .and_then(|ext| ext.to_str())
        .map(|ext| ext.eq_ignore_ascii_case("bat") || ext.eq_ignore_ascii_case("cmd"))
        .unwrap_or(false)
}

fn result(
    status: UninstallStatus,
    exit_code: Option<i32>,
    failure: Option<UninstallFailure>,
) -> UninstallResult {
    UninstallResult {
        status,
        exit_code,
        failure,
    }
}

/// Divide uma linha de comando do Windows em programa + argumentos,
/// respeitando segmentos entre aspas duplas (`"C:\Program Files\X\u.exe" /S`).
/// Cobre os formatos reais das chaves de desinstalação: exe citado sem
/// argumentos, exe citado com argumentos, exe sem aspas, e msiexec.
pub fn parse_command_line(line: &str) -> (String, Vec<String>) {
    let mut parts: Vec<String> = Vec::new();
    let mut current = String::new();
    let mut in_quotes = false;
    let mut token_had_content = false;

    for ch in line.chars() {
        match ch {
            '"' => {
                in_quotes = !in_quotes;
                token_had_content = true;
            }
            c if c.is_whitespace() && !in_quotes => {
                if token_had_content || !current.is_empty() {
                    parts.push(std::mem::take(&mut current));
                    token_had_content = false;
                }
            }
            c => {
                current.push(c);
                token_had_content = true;
            }
        }
    }
    if token_had_content || !current.is_empty() {
        parts.push(current);
    }

    let mut parts = parts.into_iter();
    match parts.next() {
        Some(program) => (program, parts.collect()),
        None => (String::new(), Vec::new()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn parses_quoted_executable_with_arguments() {
        let (program, args) = parse_command_line(r#""C:\Program Files\App\unins000.exe" /S"#);
        assert_eq!(program, r"C:\Program Files\App\unins000.exe");
        assert_eq!(args, ["/S"]);
    }

    #[test]
    fn parses_quoted_executable_without_arguments() {
        let (program, args) = parse_command_line(r#""C:\Apps\My App\uninstall.exe""#);
        assert_eq!(program, r"C:\Apps\My App\uninstall.exe");
        assert!(args.is_empty());
    }

    #[test]
    fn parses_bare_msiexec_line() {
        let (program, args) = parse_command_line(r"MsiExec.exe /X{GUID-1234} /qb");
        assert_eq!(program, "MsiExec.exe");
        assert_eq!(args, ["/X{GUID-1234}", "/qb"]);
    }

    #[test]
    fn parses_unquoted_path_with_spaces_by_whitespace() {
        // Formato inválido na prática, mas o parser não pode rebentar.
        let (program, args) = parse_command_line("C:\\unins000.exe /S");
        assert_eq!(program, "C:\\unins000.exe");
        assert_eq!(args, ["/S"]);
    }

    #[test]
    fn empty_string_yields_no_uninstall_string_status() {
        let result = run_official_uninstaller("   ", 5);
        assert_eq!(result.status, UninstallStatus::NoUninstallString);
        assert!(result.failure.is_none());
    }

    #[test]
    fn missing_executable_reports_failure_with_reason() {
        let result = run_official_uninstaller(r"C:\nao\existe\unins000.exe", 5);
        assert_eq!(result.status, UninstallStatus::Failed);
        assert_eq!(result.failure, Some(UninstallFailure::SpawnFailed));
        assert!(result.exit_code.is_none());
    }

    /// Teste de aceitação (FR-02) sem riscos: entrada sintética no HKCU a
    /// apontar para um .bat inofensivo que escreve um log; confirma que o
    /// comando o executa, espera o fim e reporta sucesso/falha. Apaga a chave
    /// e os ficheiros no fim — nunca toca em software real.
    #[cfg(windows)]
    #[test]
    fn synthetic_hkcu_entry_runs_and_reports_success_and_failure() {
        use winreg::enums::{HKEY_CURRENT_USER, KEY_READ, KEY_WRITE};
        use winreg::RegKey;

        const KEY_NAME: &str = "CleanaratorSyntheticUninstallTest";

        let dir = std::env::temp_dir().join(format!(
            "cleanarator-uninstall-test-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_millis())
                .unwrap_or(0)
        ));
        fs::create_dir_all(&dir).unwrap();

        let ok_log = dir.join("ok.log");
        let bad_log = dir.join("bad.log");
        let ok_bat = dir.join("synthetic_ok.bat");
        let bad_bat = dir.join("synthetic_fail.bat");
        fs::write(
            &ok_bat,
            format!("@echo off\r\necho uninstallado > \"{}\"\r\n", ok_log.display()),
        )
        .unwrap();
        fs::write(
            &bad_bat,
            format!("@echo off\r\necho falha > \"{}\"\r\nexit /b 3\r\n", bad_log.display()),
        )
        .unwrap();

        let hive = RegKey::predef(HKEY_CURRENT_USER);
        let (key, _) = hive
            .create_subkey_with_flags(
                format!(r"SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall\{KEY_NAME}"),
                KEY_READ | KEY_WRITE,
            )
            .expect("criar chave sintética no HKCU");
        key.set_value("DisplayName", &"Cleanarator Synthetic Test").unwrap();
        key.set_value(
            "UninstallString",
            &format!("\"{}\"", ok_bat.display()),
        )
        .unwrap();

        // Lê a linha de volta do registo (como a app faz na prática).
        let line: String = key.get_value("UninstallString").unwrap();
        let success = run_official_uninstaller(&line, 30);
        assert_eq!(success.status, UninstallStatus::Success, "{:?}", success.failure);
        assert_eq!(success.exit_code, Some(0));
        assert!(ok_log.exists(), "o .bat sintético não escreveu o log");

        // Mesmo mecanismo, agora com saída != 0 → falha reportada com código.
        let failure = run_official_uninstaller(&format!("\"{}\"", bad_bat.display()), 30);
        assert_eq!(failure.status, UninstallStatus::Failed);
        assert_eq!(failure.exit_code, Some(3));
        assert!(bad_log.exists());

        // Limpeza total — nada fica no registo nem no disco.
        drop(key);
        hive.delete_subkey_all(format!(
            r"SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall\{KEY_NAME}"
        ))
        .ok();
        fs::remove_dir_all(&dir).ok();
    }
}
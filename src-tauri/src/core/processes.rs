// M2.2 — Processos em execução sob a pasta de instalação.
//
// A app NUNCA mata processos: apenas lista os executáveis que estão a correr
// dentro da `InstallLocation` para o utilizador os fechar antes de continuar.
// A enumeração usa ToolHelp (`CreateToolhelp32Snapshot`) + `QueryFullProcessImageNameW`;
// a lógica de correspondência (`running_under`) é pura e testável.

use crate::core::install_guard;
use serde::Serialize;

#[derive(Serialize, Clone, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct RunningProcess {
    pub pid: u32,
    pub name: String,
    pub path: Option<String>,
}

/// Filtra os processos cujo executável está igual ou dentro de
/// `install_location` (por componentes, sem distinguir maiúsculas).
pub fn running_under(processes: &[RunningProcess], install_location: &str) -> Vec<RunningProcess> {
    let location = install_location.trim();
    if location.is_empty() {
        return Vec::new();
    }
    processes
        .iter()
        .filter(|process| {
            process
                .path
                .as_deref()
                .is_some_and(|path| install_guard::is_same_or_ancestor(location, path))
        })
        .cloned()
        .collect()
}

/// Lista os processos em execução sob a `InstallLocation` dada.
pub fn running_under_install_location(install_location: &str) -> Vec<RunningProcess> {
    if install_location.trim().is_empty() {
        return Vec::new();
    }
    running_under(&list_running_processes(), install_location)
}

/// M5.1: lista os processos cujo nome de executável corresponde a qualquer um
/// de `names` (sem maiúsculas). Só listagem — nunca termina nada (invariante 5).
pub fn running_by_name(processes: &[RunningProcess], names: &[&str]) -> Vec<RunningProcess> {
    if names.is_empty() {
        return Vec::new();
    }
    processes
        .iter()
        .filter(|process| names.iter().any(|name| name.eq_ignore_ascii_case(&process.name)))
        .cloned()
        .collect()
}

#[cfg(windows)]
fn utf16_to_string(buf: &[u16]) -> String {
    let len = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
    String::from_utf16_lossy(&buf[..len])
}

#[cfg(windows)]
fn process_path(pid: u32) -> Option<String> {
    use windows_sys::Win32::Foundation::CloseHandle;
    use windows_sys::Win32::System::Threading::{
        OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION, QueryFullProcessImageNameW,
    };
    // SAFETY: handle obtido por OpenProcess e fechado com CloseHandle.
    unsafe {
        let handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if handle.is_null() {
            return None;
        }
        let mut buffer = [0u16; 1024];
        let mut size = buffer.len() as u32;
        let ok = QueryFullProcessImageNameW(handle, 0, buffer.as_mut_ptr(), &mut size);
        CloseHandle(handle);
        if ok == 0 || size == 0 {
            return None;
        }
        Some(String::from_utf16_lossy(&buffer[..size as usize]))
    }
}

/// Enumeração de processos via ToolHelp. Leitura apenas — nunca termina nada.
#[cfg(windows)]
pub fn list_running_processes() -> Vec<RunningProcess> {
    use windows_sys::Win32::Foundation::{CloseHandle, INVALID_HANDLE_VALUE};
    use windows_sys::Win32::System::Diagnostics::ToolHelp::{
        CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW,
        TH32CS_SNAPPROCESS,
    };

    // SAFETY: snapshot ToolHelp fechado no fim; `entry` tem dwSize correto.
    unsafe {
        let snapshot = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        if snapshot.is_null() || snapshot == INVALID_HANDLE_VALUE {
            return Vec::new();
        }
        let mut out = Vec::new();
        let mut entry = PROCESSENTRY32W {
            dwSize: std::mem::size_of::<PROCESSENTRY32W>() as u32,
            ..Default::default()
        };
        let mut ok = Process32FirstW(snapshot, &mut entry) != 0;
        while ok {
            let pid = entry.th32ProcessID;
            if pid != 0 {
                out.push(RunningProcess {
                    pid,
                    name: utf16_to_string(&entry.szExeFile),
                    path: process_path(pid),
                });
            }
            ok = Process32NextW(snapshot, &mut entry) != 0;
        }
        CloseHandle(snapshot);
        out
    }
}

#[cfg(not(windows))]
pub fn list_running_processes() -> Vec<RunningProcess> {
    Vec::new()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn proc(pid: u32, path: Option<&str>) -> RunningProcess {
        RunningProcess {
            pid,
            name: format!("p{pid}.exe"),
            path: path.map(str::to_string),
        }
    }

    #[test]
    fn running_by_name_matches_case_insensitively_and_never_kills() {
        let list = vec![
            RunningProcess {
                pid: 1,
                name: "Discord.exe".into(),
                path: Some(r"C:\Users\x\AppData\Local\Discord\Discord.exe".into()),
            },
            RunningProcess {
                pid: 2,
                name: "discord.exe".into(),
                path: None,
            },
            RunningProcess {
                pid: 3,
                name: "notepad.exe".into(),
                path: None,
            },
        ];
        let pids = |found: Vec<RunningProcess>| found.iter().map(|p| p.pid).collect::<Vec<_>>();
        assert_eq!(pids(running_by_name(&list, &["Discord.exe"])), vec![1, 2]);
        assert_eq!(
            pids(running_by_name(&list, &["notepad.exe", "steam.exe"])),
            vec![3]
        );
        assert!(running_by_name(&list, &[]).is_empty());
        // Listar não termina nada: os processos do fixture continuam lá.
        assert_eq!(list.len(), 3);
    }

    #[test]
    fn running_under_matches_only_executables_inside_install_location() {
        let list = vec![
            proc(1, Some(r"C:\Program Files\TestApp\app.exe")),
            proc(2, Some(r"C:\Program Files\TestApp\bin\helper.exe")),
            proc(3, Some(r"C:\Program Files\TestApp")),
            proc(4, Some(r"C:\Program Files\TestApp2\other.exe")),
            proc(5, Some(r"C:\Windows\System32\notepad.exe")),
            proc(6, None),
            proc(7, Some(r"c:\program files\testapp\APP.EXE")),
        ];
        let found = running_under(&list, r"C:\Program Files\TestApp");
        let pids: Vec<u32> = found.iter().map(|p| p.pid).collect();
        assert_eq!(pids, vec![1, 2, 3, 7]);
        assert!(running_under(&list, "   ").is_empty());
        assert!(running_under(&list, r"C:\Program Files\TestApp\Nested").is_empty());
    }

    #[cfg(windows)]
    #[test]
    fn lists_current_process_and_never_kills() {
        let list = list_running_processes();
        assert!(!list.is_empty(), "ToolHelp deve listar processos");
        let me = list
            .iter()
            .find(|p| p.pid == std::process::id())
            .expect("processo atual listado");
        assert!(!me.name.is_empty());
        // O próprio processo continua vivo depois de listar.
        let current = std::env::current_exe().unwrap();
        let exe = current.to_string_lossy().to_string();
        let under = running_under(&list, current.parent().unwrap().to_string_lossy().as_ref());
        assert!(under.iter().any(|p| p.pid == std::process::id()), "exe={exe}");
    }
}

// Envio para a Reciclagem (M0.2) via COM `IFileOperation` com `FOF_ALLOWUNDO`.
//
// Porque `IFileOperation` numa thread STA dedicada em vez de `SHFileOperationW`:
// - `SHFileOperationW` testado em Windows real bloqueia num processo headless
//   sem STA/loop de mensagens e na presença de lixeiras grandes (neste PC a
//   leitura síncrona de `SHQueryRecycleBinW` na unidade C: com ~16,7k itens
//   levou ~35 s por chamada — também retirámos `SHQueryRecycleBinW` daqui).
// - `IFileOperation` com `FOF_ALLOWUNDO` (a flag exata de Reciclagem do plano)
//   + `FOF_NOCONFIRMATION | FOF_NOERRORUI | FOF_SILENT` + `FOFX_EARLYFAILURE`
//   é a API moderna para operações de Shell sem UI: corre em thread STA
//   dedicada, não abre diálogos modais e devolve `HRESULT` quando falha.
// - Com `FOFX_EARLYFAILURE`, um item que não cabe na Reciclagem falha antes de
//   ser apagado (`Unavailable` → fallback explícito com motivo no núcleo), em
//   vez de ser apagado permanentemente em silêncio pelo shell.

use std::path::{Path, PathBuf};

/// Tamanho de cada lote de `IFileOperation` (uma thread STA + um objeto COM
/// por lote, em vez de um por ficheiro — gargalo identificado com 61k itens).
pub const RECYCLE_BATCH_SIZE: usize = 256;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum RecycleOutcome {
    Recycled,
    Aborted,
    ShellPermanent,
    NetworkVolume,
    Unavailable,
}

pub trait Recycler {
    fn recycle(&mut self, target: &Path) -> RecycleOutcome;

    /// Recicla vários alvos numa única operação de Shell. A implementação
    /// predefinida processa um a um (usada pelos testes com `Recycler`
    /// injetável); `SystemRecycler` usa um único `IFileOperation` por lote.
    fn recycle_batch(&mut self, targets: &[PathBuf]) -> Vec<RecycleOutcome> {
        targets.iter().map(|t| self.recycle(t)).collect()
    }
}

pub struct SystemRecycler;

impl Recycler for SystemRecycler {
    fn recycle(&mut self, target: &Path) -> RecycleOutcome {
        recycle_with_windows_shell(target)
    }

    fn recycle_batch(&mut self, targets: &[PathBuf]) -> Vec<RecycleOutcome> {
        recycle_batch_with_windows_shell(targets)
    }
}

/// True quando o caminho já está dentro de uma pasta `$Recycle.Bin`.
pub fn is_in_recycle_bin(path: &str) -> bool {
    let normalized = path.replace('/', "\\").to_ascii_lowercase();
    normalized
        .split('\\')
        .any(|part| part == "$recycle.bin")
}

/// UNC (`\\servidor\share\...`) ou unidade de rede mapeada (`DRIVE_REMOTE`).
pub fn is_network_path(path: &Path) -> bool {
    let s = path.as_os_str().to_string_lossy().replace('/', "\\");
    if s.starts_with(r"\\") || s.starts_with(r"\\?\UNC\") {
        return true;
    }
    is_network_drive(path)
}

#[cfg(windows)]
fn is_network_drive(path: &Path) -> bool {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::Storage::FileSystem::GetDriveTypeW;

    let mut wide: Vec<u16> = path.as_os_str().encode_wide().collect();
    wide.push(0);
    const DRIVE_REMOTE: u32 = 4;
    unsafe { GetDriveTypeW(wide.as_ptr()) == DRIVE_REMOTE }
}

#[cfg(not(windows))]
fn is_network_drive(_path: &Path) -> bool {
    false
}

#[cfg(windows)]
struct ComGuard;

#[cfg(windows)]
impl Drop for ComGuard {
    fn drop(&mut self) {
        unsafe { windows::Win32::System::Com::CoUninitialize() };
    }
}

#[cfg(windows)]
fn recycle_flags() -> windows::Win32::UI::Shell::FILEOPERATION_FLAGS {
    use windows::Win32::UI::Shell::{
        FOFX_EARLYFAILURE, FOF_ALLOWUNDO, FOF_NOCONFIRMATION, FOF_NOCONFIRMMKDIR, FOF_NOERRORUI, FOF_SILENT,
    };
    FOF_ALLOWUNDO | FOF_NOCONFIRMATION | FOF_NOERRORUI | FOF_SILENT | FOF_NOCONFIRMMKDIR | FOFX_EARLYFAILURE
}

#[cfg(windows)]
fn recycle_with_windows_shell(target: &Path) -> RecycleOutcome {
    if is_network_path(target) {
        return RecycleOutcome::NetworkVolume;
    }
    let clean = strip_extended_prefix(target);
    std::thread::Builder::new()
        .name("cleanarator-recycle-sta".into())
        .spawn(move || recycle_on_sta_thread(&clean))
        .ok()
        .and_then(|handle| handle.join().ok())
        .unwrap_or(RecycleOutcome::Unavailable)
}

/// Uma única thread STA + um único `IFileOperation` por lote de até
/// `RECYCLE_BATCH_SIZE` alvos. Evita ~61k threads / inicializações COM em
/// limpezas grandes, preservando `FOFX_EARLYFAILURE` e o resultado por item.
#[cfg(windows)]
fn recycle_batch_with_windows_shell(targets: &[PathBuf]) -> Vec<RecycleOutcome> {
    if targets.len() <= 1 {
        return targets.iter().map(|t| recycle_with_windows_shell(t)).collect();
    }
    let cleaned: Vec<PathBuf> = targets.iter().map(|t| strip_extended_prefix(t)).collect();
    std::thread::Builder::new()
        .name("cleanarator-recycle-sta".into())
        .spawn(move || recycle_batch_on_sta_thread(&cleaned))
        .ok()
        .and_then(|handle| handle.join().ok())
        .unwrap_or_else(|| vec![RecycleOutcome::Unavailable; targets.len()])
}

#[cfg(windows)]
fn recycle_on_sta_thread(target: &Path) -> RecycleOutcome {
    use windows::Win32::System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx};

    // SAFETY: thread STA recém-criada e dedicada a esta operação.
    let hr = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
    if hr.0 < 0 {
        return RecycleOutcome::Unavailable;
    }
    let _guard = ComGuard;
    recycle_item_with_active_com(target)
}

/// Recicla um item assumindo que a thread atual já está num apartment STA
/// inicializado (usado também no fallback de um lote que falhou).
#[cfg(windows)]
fn recycle_item_with_active_com(target: &Path) -> RecycleOutcome {
    use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, CoCreateInstance, IBindCtx};
    use windows::Win32::UI::Shell::{
        IFileOperation, IFileOperationProgressSink, IShellItem, SHCreateItemFromParsingName,
        FileOperation,
    };

    let mut wide: Vec<u16> = target.as_os_str().to_string_lossy().encode_utf16().collect();
    wide.push(0);

    // SAFETY: objetos COM criados e libertados dentro deste apartment STA;
    // ponteiro UTF-16 vivo durante toda a chamada; sinks de progresso nulos.
    unsafe {
        let op: IFileOperation = match CoCreateInstance(&FileOperation, None, CLSCTX_INPROC_SERVER) {
            Ok(op) => op,
            Err(_) => return RecycleOutcome::Unavailable,
        };
        if op.SetOperationFlags(recycle_flags()).is_err() {
            return RecycleOutcome::Unavailable;
        }
        let item: IShellItem =
            match SHCreateItemFromParsingName(windows::core::PCWSTR(wide.as_ptr()), None::<&IBindCtx>) {
                Ok(item) => item,
                Err(_) => return RecycleOutcome::Unavailable,
            };
        if op.DeleteItem(&item, None::<&IFileOperationProgressSink>).is_err() {
            return RecycleOutcome::Unavailable;
        }
        if op.PerformOperations().is_err() {
            // `FOFX_EARLYFAILURE` transforma pedidos problemáticos (ex.: não
            // cabe na lixeira) em erro antes de apagar. Se mesmo assim o alvo
            // desapareceu, reportamos permanente — nunca `Recycled`.
            return if !target.exists() {
                RecycleOutcome::ShellPermanent
            } else {
                RecycleOutcome::Unavailable
            };
        }
        let aborted = op.GetAnyOperationsAborted().unwrap_or_default();
        if aborted.0 != 0 {
            return RecycleOutcome::Aborted;
        }
        if !target.exists() {
            RecycleOutcome::Recycled
        } else {
            RecycleOutcome::Unavailable
        }
    }
}

#[cfg(windows)]
fn recycle_batch_on_sta_thread(targets: &[PathBuf]) -> Vec<RecycleOutcome> {
    use windows::Win32::System::Com::{
        CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx, IBindCtx,
    };
    use windows::Win32::UI::Shell::{
        IFileOperation, IFileOperationProgressSink, IShellItem, SHCreateItemFromParsingName,
        FileOperation,
    };

    let mut outcomes = vec![RecycleOutcome::Unavailable; targets.len()];
    // SAFETY: thread STA recém-criada e dedicada a este lote.
    let hr = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
    if hr.0 < 0 {
        return outcomes;
    }
    let _guard = ComGuard;

    // SAFETY: objetos COM criados e libertados neste apartment; ponteiros
    // UTF-16 vivos durante o enfileiramento; sinks de progresso nulos.
    unsafe {
        let op: IFileOperation = match CoCreateInstance(&FileOperation, None, CLSCTX_INPROC_SERVER) {
            Ok(op) => op,
            Err(_) => return outcomes,
        };
        if op.SetOperationFlags(recycle_flags()).is_err() {
            return outcomes;
        }
        let mut queued: Vec<usize> = Vec::with_capacity(targets.len());
        for (index, target) in targets.iter().enumerate() {
            if is_network_path(target) {
                outcomes[index] = RecycleOutcome::NetworkVolume;
                continue;
            }
            let mut wide: Vec<u16> = target.as_os_str().to_string_lossy().encode_utf16().collect();
            wide.push(0);
            let item: IShellItem = match SHCreateItemFromParsingName(
                windows::core::PCWSTR(wide.as_ptr()),
                None::<&IBindCtx>,
            ) {
                Ok(item) => item,
                Err(_) => continue,
            };
            if op.DeleteItem(&item, None::<&IFileOperationProgressSink>).is_ok() {
                queued.push(index);
            }
        }
        if queued.is_empty() {
            return outcomes;
        }
        match op.PerformOperations() {
            Ok(()) => {
                let aborted = op.GetAnyOperationsAborted().unwrap_or_default().0 != 0;
                for index in queued {
                    outcomes[index] = if aborted {
                        RecycleOutcome::Aborted
                    } else if !targets[index].exists() {
                        RecycleOutcome::Recycled
                    } else {
                        RecycleOutcome::Unavailable
                    };
                }
            }
            Err(_) => {
                // `FOFX_EARLYFAILURE` abortou o lote (ex.: item grande demais
                // para a lixeira): classificar cada item na MESMA STA, sem
                // criar nova thread nem re-inicializar COM.
                for index in queued {
                    outcomes[index] = recycle_item_with_active_com(&targets[index]);
                }
            }
        }
    }
    outcomes
}

#[cfg(windows)]
fn strip_extended_prefix(path: &Path) -> std::path::PathBuf {
    let s = path.as_os_str().to_string_lossy();
    if let Some(rest) = s.strip_prefix(r"\\?\UNC\") {
        return std::path::PathBuf::from(format!(r"\\{rest}"));
    }
    if let Some(rest) = s.strip_prefix(r"\\?\") {
        return std::path::PathBuf::from(rest);
    }
    path.to_path_buf()
}

#[cfg(not(windows))]
fn recycle_with_windows_shell(_target: &Path) -> RecycleOutcome {
    RecycleOutcome::Unavailable
}

#[cfg(not(windows))]
fn recycle_batch_with_windows_shell(targets: &[PathBuf]) -> Vec<RecycleOutcome> {
    vec![RecycleOutcome::Unavailable; targets.len()]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_recycle_bin_paths_case_insensitively() {
        assert!(is_in_recycle_bin(r"C:\$Recycle.Bin\S-1-5-21\file.tmp"));
        assert!(is_in_recycle_bin(r"c:/$recycle.bin/S-1/x"));
        assert!(!is_in_recycle_bin(r"C:\Users\me\Recycle.Bin\note.txt"));
        assert!(!is_in_recycle_bin(r"C:\Temp\a.txt"));
    }

    #[cfg(windows)]
    #[test]
    fn unc_paths_are_network_paths() {
        assert!(is_network_path(Path::new(r"\\nas\share\cache.tmp")));
        assert!(!is_network_path(Path::new(r"C:\Temp\cache.tmp")));
    }

    /// Integração nativa Windows real: envia UM ficheiro sintético de temp_dir
    /// para a Reciclagem (fica recuperável na lixeira, não é destruído).
    #[cfg(windows)]
    #[test]
    fn shell_recycles_real_temp_file_into_recycle_bin() {
        let dir = std::env::temp_dir().join(format!(
            "cleanarator-recycle-real-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("synthetic-recycle.txt");
        std::fs::write(&file, b"cleanarator recycle test").unwrap();

        let mut recycler = SystemRecycler;
        let outcome = recycler.recycle(&file);
        assert_eq!(outcome, RecycleOutcome::Recycled, "resultado inesperado: {outcome:?}");
        assert!(!file.exists(), "ficheiro devia ter saído da pasta original");
        // O ficheiro sintético de 24 B fica na Reciclagem (recuperável); a
        // limpeza normal da lixeira do utilizador cobre-o.
        std::fs::remove_dir_all(&dir).ok();
    }

    /// Integração nativa Windows real: valida que um lote inteiro usa UM
    /// `IFileOperation` e recicla todos os ficheiros sintéticos (recuperáveis).
    #[cfg(windows)]
    #[test]
    fn shell_recycles_batch_of_real_temp_files_into_recycle_bin() {
        let dir = std::env::temp_dir().join(format!(
            "cleanarator-recycle-batch-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let targets: Vec<PathBuf> = (0..12)
            .map(|i| {
                let file = dir.join(format!("synthetic-batch-{i}.txt"));
                std::fs::write(&file, b"cleanarator batch recycle test").unwrap();
                file
            })
            .collect();

        let mut recycler = SystemRecycler;
        let outcomes = recycler.recycle_batch(&targets);
        assert_eq!(outcomes.len(), targets.len());
        assert!(
            outcomes.iter().all(|o| *o == RecycleOutcome::Recycled),
            "resultado inesperado do lote: {outcomes:?}"
        );
        assert!(targets.iter().all(|t| !t.exists()));
        std::fs::remove_dir_all(&dir).ok();
    }
}

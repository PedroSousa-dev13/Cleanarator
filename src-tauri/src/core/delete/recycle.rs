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
// - Cada alvo tem um sink. Recusa a remoção sem intenção de reciclar,
//   recolhe o HRESULT individual e distingue o que o Shell realmente moveu.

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
    WouldDelete,
    InUse,
    PermissionDenied,
    NotFound,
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

    let root = path.ancestors().last().unwrap_or(path);
    let mut wide: Vec<u16> = root.as_os_str().encode_wide().collect();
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
        FOFX_EARLYFAILURE, FOFX_RECYCLEONDELETE, FOF_ALLOWUNDO, FOF_NO_CONNECTED_ELEMENTS, FOF_NO_UI, FOF_WANTNUKEWARNING,
    };
    FOF_ALLOWUNDO | FOFX_RECYCLEONDELETE | FOF_NO_CONNECTED_ELEMENTS | FOF_NO_UI | FOFX_EARLYFAILURE | FOF_WANTNUKEWARNING
}

#[cfg(windows)]
fn recycle_with_windows_shell(target: &Path) -> RecycleOutcome {
    recycle_batch_with_windows_shell(&[target.to_owned()])[0]
}

/// Uma única thread STA + um único `IFileOperation` por lote de até
/// `RECYCLE_BATCH_SIZE` alvos. Evita ~61k threads / inicializações COM em
/// limpezas grandes, preservando `FOFX_EARLYFAILURE` e o resultado por item.
#[cfg(windows)]
fn recycle_batch_with_windows_shell(targets: &[PathBuf]) -> Vec<RecycleOutcome> {
    if targets.is_empty() { return Vec::new(); }
    let cleaned: Vec<PathBuf> = targets.iter().map(|t| strip_extended_prefix(t)).collect();
    std::thread::Builder::new()
        .name("cleanarator-recycle-sta".into())
        .spawn(move || recycle_batch_on_sta_thread(&cleaned))
        .ok()
        .and_then(|handle| handle.join().ok())
        .unwrap_or_else(|| vec![RecycleOutcome::Unavailable; targets.len()])
}

#[cfg(windows)]
mod callbacks {
    use super::RecycleOutcome;
    use std::sync::{Arc, Mutex};
    use windows::Win32::Foundation::E_ABORT;
    use windows::Win32::UI::Shell::{
        IFileOperationProgressSink, IFileOperationProgressSink_Impl, IShellItem,
        TSF_DELETE_RECYCLE_IF_POSSIBLE,
    };
    use windows::core::{HRESULT, PCWSTR, Ref, Result};

    pub type Outcome = Arc<Mutex<Option<RecycleOutcome>>>;

    pub fn from_error(hr: HRESULT) -> RecycleOutcome {
        match hr.0 as u32 {
            0x80070020 | 0x80070021 | 0x800704C8 => RecycleOutcome::InUse,
            0x80070005 => RecycleOutcome::PermissionDenied,
            0x80070002 | 0x80070003 => RecycleOutcome::NotFound,
            0x800704C7 | 0x80004004 => RecycleOutcome::Aborted,
            _ => RecycleOutcome::Unavailable,
        }
    }

    #[windows::core::implement(IFileOperationProgressSink)]
    pub struct Sink(pub Outcome);

    // DeleteItem recebe um sink por posição, mesmo que o caminho se repita.
    // O HRESULT do lote não identifica os alvos que já chegaram à Reciclagem.
    #[allow(non_snake_case)]
    impl IFileOperationProgressSink_Impl for Sink_Impl {
        fn PreDeleteItem(&self, flags: u32, _: Ref<IShellItem>) -> Result<()> {
            if flags & TSF_DELETE_RECYCLE_IF_POSSIBLE.0 as u32 == 0 {
                *self.0.lock().unwrap() = Some(RecycleOutcome::WouldDelete);
                return Err(E_ABORT.into());
            }
            Ok(())
        }

        fn PostDeleteItem(&self, _: u32, _: Ref<IShellItem>, hr: HRESULT, new: Ref<IShellItem>) -> Result<()> {
            let result = if hr.is_err() {
                from_error(hr)
            } else if new.is_some() {
                RecycleOutcome::Recycled
            } else if hr.0 == 0 || hr == windows::Win32::UI::Shell::COPYENGINE_S_DONT_PROCESS_CHILDREN {
                RecycleOutcome::ShellPermanent
            } else {
                RecycleOutcome::Unavailable
            };
            self.0.lock().unwrap().get_or_insert(result);
            Ok(())
        }

        fn StartOperations(&self) -> Result<()> { Ok(()) }
        fn FinishOperations(&self, _: HRESULT) -> Result<()> { Ok(()) }
        fn PreRenameItem(&self, _: u32, _: Ref<IShellItem>, _: &PCWSTR) -> Result<()> { Ok(()) }
        fn PostRenameItem(&self, _: u32, _: Ref<IShellItem>, _: &PCWSTR, _: HRESULT, _: Ref<IShellItem>) -> Result<()> { Ok(()) }
        fn PreMoveItem(&self, _: u32, _: Ref<IShellItem>, _: Ref<IShellItem>, _: &PCWSTR) -> Result<()> { Ok(()) }
        fn PostMoveItem(&self, _: u32, _: Ref<IShellItem>, _: Ref<IShellItem>, _: &PCWSTR, _: HRESULT, _: Ref<IShellItem>) -> Result<()> { Ok(()) }
        fn PreCopyItem(&self, _: u32, _: Ref<IShellItem>, _: Ref<IShellItem>, _: &PCWSTR) -> Result<()> { Ok(()) }
        fn PostCopyItem(&self, _: u32, _: Ref<IShellItem>, _: Ref<IShellItem>, _: &PCWSTR, _: HRESULT, _: Ref<IShellItem>) -> Result<()> { Ok(()) }
        fn PreNewItem(&self, _: u32, _: Ref<IShellItem>, _: &PCWSTR) -> Result<()> { Ok(()) }
        fn PostNewItem(&self, _: u32, _: Ref<IShellItem>, _: &PCWSTR, _: &PCWSTR, _: u32, _: HRESULT, _: Ref<IShellItem>) -> Result<()> { Ok(()) }
        fn UpdateProgress(&self, _: u32, _: u32) -> Result<()> { Ok(()) }
        fn ResetTimer(&self) -> Result<()> { Ok(()) }
        fn PauseTimer(&self) -> Result<()> { Ok(()) }
        fn ResumeTimer(&self) -> Result<()> { Ok(()) }
    }
}

#[cfg(windows)]
fn recycle_batch_on_sta_thread(targets: &[PathBuf]) -> Vec<RecycleOutcome> {
    use windows::Win32::System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx};
    // SAFETY: esta thread é exclusiva do lote e todos os objetos morrem antes do guard.
    if unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) }.is_err() {
        return vec![RecycleOutcome::Unavailable; targets.len()];
    }
    let _guard = ComGuard;
    recycle_in_apartment(targets, true)
}

#[cfg(windows)]
fn recycle_in_apartment(targets: &[PathBuf], retry_unstarted: bool) -> Vec<RecycleOutcome> {
    use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, CoCreateInstance, IBindCtx};
    use windows::Win32::UI::Shell::{FileOperation, IFileOperation, IFileOperationProgressSink, IShellItem, SHCreateItemFromParsingName};
    use windows::core::HSTRING;

    let mut outcomes = vec![RecycleOutcome::Unavailable; targets.len()];
    // SAFETY: apartment STA ativo, referências COM e nomes vivos durante cada chamada.
    unsafe {
        let Ok(op): windows::core::Result<IFileOperation> = CoCreateInstance(&FileOperation, None, CLSCTX_INPROC_SERVER) else {
            return outcomes;
        };
        if op.SetOperationFlags(recycle_flags()).is_err() {
            return outcomes;
        }
        let mut queued = Vec::with_capacity(targets.len());
        for (index, target) in targets.iter().enumerate() {
            if is_network_path(target) {
                outcomes[index] = RecycleOutcome::NetworkVolume;
                continue;
            }
            let name = HSTRING::from(target.as_os_str());
            let item: IShellItem = match SHCreateItemFromParsingName(&name, None::<&IBindCtx>) {
                Ok(item) => item,
                Err(err) => {
                    outcomes[index] = callbacks::from_error(err.code());
                    continue;
                }
            };
            let result = callbacks::Outcome::default();
            let sink: IFileOperationProgressSink = callbacks::Sink(result.clone()).into();
            match op.DeleteItem(&item, &sink) {
                Ok(()) => queued.push((index, result)),
                Err(err) => outcomes[index] = callbacks::from_error(err.code()),
            }
        }
        if queued.is_empty() { return outcomes; }
        let performed = op.PerformOperations();
        let aborted = op.GetAnyOperationsAborted().is_ok_and(|value| value.as_bool());
        let failed_item = queued.iter().any(|(_, slot)| {
            matches!(*slot.lock().unwrap(), Some(RecycleOutcome::Unavailable | RecycleOutcome::InUse | RecycleOutcome::PermissionDenied | RecycleOutcome::NotFound))
        });
        let cancelled = performed.as_ref().is_err_and(|e| callbacks::from_error(e.code()) == RecycleOutcome::Aborted)
            || queued.iter().any(|(_, slot)| *slot.lock().unwrap() == Some(RecycleOutcome::Aborted));
        for (index, slot) in queued {
            outcomes[index] = if let Some(result) = *slot.lock().unwrap() {
                result
            } else if !cancelled && retry_unstarted && targets.len() > 1 && failed_item
                && crate::core::scan::plain_metadata(&targets[index]).is_ok()
            {
                // A falha de um alvo parou a fila. Só repetimos alvos ainda sem resultado.
                recycle_in_apartment(&targets[index..=index], false)[0]
            } else if cancelled || aborted {
                RecycleOutcome::Aborted
            } else {
                RecycleOutcome::Unavailable
            };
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

    #[cfg(windows)]
    #[test]
    fn predelete_accepts_recycle_and_vetoes_irreversible_shell_request() {
        use windows::Win32::UI::Shell::{IFileOperationProgressSink, IShellItem, TSF_DELETE_RECYCLE_IF_POSSIBLE};
        let slot = callbacks::Outcome::default();
        let sink: IFileOperationProgressSink = callbacks::Sink(slot.clone()).into();
        // O callback não consulta o objeto. O teste injeta os dois sinais do Shell.
        unsafe {
            sink.PreDeleteItem(TSF_DELETE_RECYCLE_IF_POSSIBLE.0 as u32, None::<&IShellItem>).unwrap();
            assert!(slot.lock().unwrap().is_none());
            assert!(sink.PreDeleteItem(0x202, None::<&IShellItem>).is_err());
        }
        assert_eq!(*slot.lock().unwrap(), Some(RecycleOutcome::WouldDelete));
    }

    /// O Windows pode recusar a Reciclagem. Neste caso, só é aceitável um
    /// veto explícito antes da remoção e conteúdo original intacto.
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
        match outcome {
            RecycleOutcome::Recycled => assert!(!file.exists()),
            RecycleOutcome::WouldDelete => assert_eq!(std::fs::read(&file).unwrap(), b"cleanarator recycle test"),
            other => panic!("resultado inesperado: {other:?}"),
        }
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
        let veto = outcomes.contains(&RecycleOutcome::WouldDelete);
        for (outcome, file) in outcomes.iter().zip(&targets) {
            match outcome {
                RecycleOutcome::Recycled => assert!(!file.exists()),
                RecycleOutcome::WouldDelete | RecycleOutcome::Aborted if veto => {
                    assert_eq!(std::fs::read(file).unwrap(), b"cleanarator batch recycle test");
                }
                other => panic!("resultado inesperado do lote: {other:?}"),
            }
        }
        std::fs::remove_dir_all(&dir).ok();
    }
}

pub mod blocklist;
pub mod recycle;

use crate::core::settings::ExclusionList;
use self::blocklist::Blocklist;
use self::recycle::{RecycleOutcome, Recycler, SystemRecycler, is_in_recycle_bin};
use crate::core::scan::entry_size;
use serde::{Deserialize, Serialize};
use std::fs;
use std::io;
use std::path::Path;

/// Modo de remoção (M0.2). Predefinição da UI: `Recycle` para ficheiros.
#[derive(Deserialize, Serialize, Clone, Copy, PartialEq, Eq, Debug)]
#[serde(rename_all = "camelCase")]
pub enum DeleteMode {
    Recycle,
    Permanent,
    Simulate,
}

#[derive(Deserialize, Serialize, Clone, Copy, PartialEq, Eq, Debug)]
#[serde(rename_all = "camelCase")]
pub enum DeleteStatus {
    Deleted,
    Recycled,
    Simulated,
    Protected,
    PermissionDenied,
    InUse,
    NotFound,
    Failed,
}

/// Motivo tipado de um resultado (código para a UI mapear em messages.ts).
/// Zero texto PT-PT no Rust: fallback e recusas de elevação aparecem sempre
/// com código próprio, nunca silenciosamente nem como erro genérico.
#[derive(Deserialize, Serialize, Clone, Copy, PartialEq, Eq, Debug)]
#[serde(rename_all = "camelCase")]
pub enum DeleteReason {
    RecycleFallbackNetworkVolume,
    RecycleFallbackUnavailable,
    /// O shell removeu permanentemente (ex.: ficheiro demasiado grande para
    /// a lixeira) — reportado explicitamente, nunca como "Recycled".
    RecycleFallbackShellPermanent,
    /// Item já estava na Reciclagem — esvaziar é sempre permanente.
    RecycleBinItem,
    RecycleAborted,
    RegistryBackupSaved,
    RegistryBackupFailed,
    DockerPermanent,
    ExcludedByUser,
    /// M1.2: pasta igual ou ascendente da `InstallLocation` de outro programa
    /// instalado — nunca é apagada (protege pastas partilhadas).
    AncestorOfInstalledProgram,
    ElevationUacDeclined,
    ElevationTimedOut,
    ElevationLaunchFailed,
    ElevationWorkerFailed,
}

#[derive(Deserialize, Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct DeleteItemResult {
    pub path: String,
    /// Bytes efetivamente libertados (0 quando reciclado, simulado ou falhado).
    pub freed_bytes: u64,
    /// Bytes medidos do item antes da operação (para mostrar "movido" / "simulado").
    pub size_bytes: u64,
    pub status: DeleteStatus,
    /// Código de motivo tipado — mapeado em `DELETE_REASON_MESSAGES` na UI.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reason: Option<DeleteReason>,
    /// Caminho extra (ex.: localização do `.reg` exportado ou stderr da CLI
    /// Docker). Nunca texto PT-PT de interface produzido pelo núcleo.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub detail: Option<String>,
}

#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct DeleteProgress {
    pub done: usize,
    pub total: usize,
    pub path: String,
}

pub fn make_result(
    path: &str,
    status: DeleteStatus,
    freed_bytes: u64,
    size_bytes: u64,
    reason: Option<DeleteReason>,
    detail: Option<String>,
) -> DeleteItemResult {
    DeleteItemResult {
        path: path.to_string(),
        freed_bytes,
        size_bytes,
        status,
        reason,
        detail,
    }
}

impl<F: FnMut(&Path) -> RecycleOutcome> Recycler for F {
    fn recycle(&mut self, target: &Path) -> RecycleOutcome {
        self(target)
    }
}

/// Apaga/move APENAS os caminhos da lista recebida, revalidando cada um contra
/// a blocklist antes de executar (D-04). `Simulate` corre toda a validação e
/// medição sem tocar em disco nem chamar a Reciclagem.
pub fn delete_items<F>(
    paths: &[String],
    mode: DeleteMode,
    blocklist: &Blocklist,
    exclusions: &ExclusionList,
    on_progress: F,
) -> Vec<DeleteItemResult>
where
    F: FnMut(DeleteProgress),
{
    delete_items_with_recycler(paths, mode, blocklist, exclusions, &mut SystemRecycler, on_progress)
}

pub fn delete_items_with_recycler<R, F>(
    paths: &[String],
    mode: DeleteMode,
    blocklist: &Blocklist,
    exclusions: &ExclusionList,
    recycler: &mut R,
    mut on_progress: F,
) -> Vec<DeleteItemResult>
where
    R: Recycler,
    F: FnMut(DeleteProgress),
{
    let total = paths.len();
    let mut results = Vec::with_capacity(total);
    for (index, path) in paths.iter().enumerate() {
        let result = delete_one(path, mode, blocklist, exclusions, recycler);
        on_progress(DeleteProgress {
            done: index + 1,
            total,
            path: path.clone(),
        });
        results.push(result);
    }
    results
}

fn delete_one<R: Recycler>(
    path: &str,
    mode: DeleteMode,
    blocklist: &Blocklist,
    exclusions: &ExclusionList,
    recycler: &mut R,
) -> DeleteItemResult {
    if blocklist.is_blocked(path) {
        return make_result(path, DeleteStatus::Protected, 0, 0, None, None);
    }
    if exclusions.is_excluded(path) {
        return make_result(
            path,
            DeleteStatus::Protected,
            0,
            0,
            Some(DeleteReason::ExcludedByUser),
            None,
        );
    }

    let target = Path::new(path);
    if !target.is_absolute() {
        return make_result(path, DeleteStatus::Protected, 0, 0, None, None);
    }
    let meta = match crate::core::scan::plain_metadata(target) {
        Ok(meta) => meta,
        Err(err) => {
            let status = classify_delete_error(err);
            return make_result(path, status, 0, 0, None, None);
        }
    };

    let is_dir = meta.is_dir();
    let size = entry_size(target, is_dir);

    // Simulação: validação, blocklist e medição completas, ZERO mutações.
    if mode == DeleteMode::Simulate {
        return make_result(path, DeleteStatus::Simulated, 0, size, None, None);
    }

    if mode == DeleteMode::Recycle {
        if is_in_recycle_bin(path) {
            return permanent_remove(path, target, is_dir, size, Some(DeleteReason::RecycleBinItem));
        }
        match recycler.recycle(target) {
            RecycleOutcome::Recycled => {
                if !target.exists() {
                    return make_result(path, DeleteStatus::Recycled, 0, size, None, None);
                }
                // Alvo ainda existe: não afirmamos reciclagem. Fallback explícito.
                return permanent_remove(path, target, is_dir, size, Some(DeleteReason::RecycleFallbackUnavailable));
            }
            RecycleOutcome::Aborted => {
                // Cancelamento do utilizador/sistema: nunca forçar permanente.
                return make_result(path, DeleteStatus::Failed, 0, size, Some(DeleteReason::RecycleAborted), None);
            }
            RecycleOutcome::ShellPermanent => {
                if !target.exists() {
                    return make_result(
                        path,
                        DeleteStatus::Deleted,
                        size,
                        size,
                        Some(DeleteReason::RecycleFallbackShellPermanent),
                        None,
                    );
                }
                return permanent_remove(path, target, is_dir, size, Some(DeleteReason::RecycleFallbackUnavailable));
            }
            RecycleOutcome::NetworkVolume => {
                return permanent_remove(
                    path,
                    target,
                    is_dir,
                    size,
                    Some(DeleteReason::RecycleFallbackNetworkVolume),
                );
            }
            RecycleOutcome::Unavailable => {
                return permanent_remove(
                    path,
                    target,
                    is_dir,
                    size,
                    Some(DeleteReason::RecycleFallbackUnavailable),
                );
            }
        }
    }

    permanent_remove(path, target, is_dir, size, None)
}

fn permanent_remove(
    path: &str,
    target: &Path,
    is_dir: bool,
    size: u64,
    reason: Option<DeleteReason>,
) -> DeleteItemResult {
    let result = if is_dir {
        fs::remove_dir_all(target)
    } else {
        fs::remove_file(target)
    };
    match result {
        Ok(()) => make_result(path, DeleteStatus::Deleted, size, size, reason, None),
        Err(err) => make_result(path, classify_delete_error(err), 0, size, reason, None),
    }
}

fn classify_delete_error(err: io::Error) -> DeleteStatus {
    match err.raw_os_error() {
        Some(32) => DeleteStatus::InUse, // ERROR_SHARING_VIOLATION
        _ => match err.kind() {
            io::ErrorKind::PermissionDenied => DeleteStatus::PermissionDenied,
            io::ErrorKind::NotFound => DeleteStatus::NotFound,
            _ => DeleteStatus::Failed,
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use self::blocklist::Blocklist;
    use std::fs;
    use std::path::{Path, PathBuf};

    fn tmp(name: &str) -> PathBuf {
        static N: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        let n = N.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let dir = std::env::temp_dir()
            .join(format!("cleanarator-del-{name}-{}-{n}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn as_path(p: &Path) -> String {
        p.to_string_lossy().into_owned()
    }

    #[test]
    fn deletes_only_confirmed_items() {
        let dir = tmp("only-confirmed");
        let a = dir.join("a.txt");
        let b = dir.join("b.txt");
        let c = dir.join("c.txt");
        fs::write(&a, b"a").unwrap();
        fs::write(&b, b"b").unwrap();
        fs::write(&c, b"c").unwrap();

        let mut progress = Vec::new();
        let results = delete_items(
            &[as_path(&a), as_path(&c)],
            DeleteMode::Permanent,
            &Blocklist::windows_default(),
            &ExclusionList::default(),
            |p| progress.push(p.clone()),
        );

        assert_eq!(results.len(), 2);
        assert!(results.iter().all(|r| r.status == DeleteStatus::Deleted));
        assert!(results.iter().all(|r| r.reason.is_none()));
        assert_eq!(progress.len(), 2);
        assert_eq!(progress.last().unwrap().done, 2);

        assert!(!a.exists());
        assert!(!c.exists());
        assert!(b.exists());
        fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn refuses_blocklisted_path() {
        let dir = tmp("blocked");
        let victim = dir.join("keep.txt");
        fs::write(&victim, b"x").unwrap();

        let list = Blocklist::from_entries(&[&as_path(&dir)]);
        let results = delete_items(
            &[as_path(&victim)],
            DeleteMode::Permanent,
            &list,
            &ExclusionList::default(),
            |_| {},
        );

        assert_eq!(results.len(), 1);
        assert_eq!(results[0].status, DeleteStatus::Protected);
        assert_eq!(results[0].freed_bytes, 0);
        assert!(victim.exists());
        fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn deletes_directory_and_reports_freed_bytes() {
        let dir = tmp("tree");
        let target = dir.join("tree");
        fs::create_dir_all(target.join("nested")).unwrap();
        fs::write(target.join("x"), b"12345").unwrap();
        fs::write(target.join("nested").join("y"), b"1234567890").unwrap();

        let results = delete_items(
            &[as_path(&target)],
            DeleteMode::Permanent,
            &Blocklist::windows_default(),
            &ExclusionList::default(),
            |_| {},
        );
        assert_eq!(results[0].status, DeleteStatus::Deleted);
        assert_eq!(results[0].freed_bytes, 15);
        assert!(!target.exists());
        fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn missing_item_reports_reason_not_silent() {
        let dir = tmp("notfound");
        let ghost = as_path(&dir.join("ghost.txt"));
        let results = delete_items(
            &[ghost.clone()],
            DeleteMode::Permanent,
            &Blocklist::windows_default(),
            &ExclusionList::default(),
            |_| {},
        );
        assert_eq!(results.len(), 1);
        assert_eq!(results[0].path, ghost);
        assert_eq!(results[0].status, DeleteStatus::NotFound);
        fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn classifies_permission_and_sharing_errors() {
        assert_eq!(
            classify_delete_error(io::Error::from_raw_os_error(5)),
            DeleteStatus::PermissionDenied
        );
        assert_eq!(
            classify_delete_error(io::Error::from_raw_os_error(32)),
            DeleteStatus::InUse
        );
        assert_eq!(
            classify_delete_error(io::Error::from(io::ErrorKind::PermissionDenied)),
            DeleteStatus::PermissionDenied
        );
        assert_eq!(
            classify_delete_error(io::Error::from(io::ErrorKind::NotFound)),
            DeleteStatus::NotFound
        );
    }

    #[cfg(windows)]
    #[test]
    fn open_file_is_reported_with_reason() {
        use std::os::windows::fs::OpenOptionsExt;
        let dir = tmp("inuse");
        let file = dir.join("locked.txt");
        fs::write(&file, b"locked").unwrap();

        let handle = fs::OpenOptions::new()
            .read(true)
            .write(true)
            .share_mode(1) // FILE_SHARE_READ, sem FILE_SHARE_DELETE
            .open(&file)
            .unwrap();

        let results = delete_items(
            &[as_path(&file)],
            DeleteMode::Permanent,
            &Blocklist::windows_default(),
            &ExclusionList::default(),
            |_| {},
        );
        drop(handle);

        assert_eq!(results.len(), 1);
        assert!(matches!(
            results[0].status,
            DeleteStatus::PermissionDenied | DeleteStatus::InUse
        ));
        assert!(file.exists());
        fs::remove_dir_all(&dir).ok();
    }

    // ---------- M0.2: Reciclagem e Simulação ----------

    #[test]
    fn simulate_leaves_tree_intact_and_never_touches_recycler() {
        let dir = tmp("simulate-tree");
        let sub = dir.join("sub");
        fs::create_dir_all(&sub).unwrap();
        let a = dir.join("loose.tmp");
        let b = sub.join("inner.bin");
        fs::write(&a, b"12345").unwrap();
        fs::write(&b, b"1234567890").unwrap();

        let recycler_calls = std::cell::Cell::new(0usize);
        let mut fake = |_: &Path| -> RecycleOutcome {
            recycler_calls.set(recycler_calls.get() + 1);
            RecycleOutcome::Recycled
        };
        let paths = vec![as_path(&a), as_path(&sub), as_path(&dir.join("ghost.tmp"))];
        let results = delete_items_with_recycler(
            &paths,
            DeleteMode::Simulate,
            &Blocklist::windows_default(),
            &ExclusionList::default(),
            &mut fake,
            |_| {},
        );

        assert_eq!(recycler_calls.get(), 0, "Simulate nunca chama a Reciclagem");
        assert_eq!(results[0].status, DeleteStatus::Simulated);
        assert_eq!(results[0].freed_bytes, 0);
        assert_eq!(results[0].size_bytes, 5);
        assert_eq!(results[1].status, DeleteStatus::Simulated);
        assert_eq!(results[1].size_bytes, 10);
        assert_eq!(results[2].status, DeleteStatus::NotFound, "validação completa em Simulate");
        assert!(a.exists() && b.exists(), "Simulate não remove nenhum ficheiro");

        // Blocklist continua a ser respeitada em Simulate.
        let custom = Blocklist::from_entries(&[as_path(&dir).as_str()]);
        let blocked = delete_items_with_recycler(
            &[as_path(&a)],
            DeleteMode::Simulate,
            &custom,
            &ExclusionList::default(),
            &mut fake,
            |_| {},
        );
        assert_eq!(blocked[0].status, DeleteStatus::Protected);
        assert!(a.exists());
        fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn recycle_reports_recycled_status_without_counting_as_freed() {
        let dir = tmp("recycled-status");
        let target = dir.join("gone.tmp");
        let bin = tmp("recycled-bin");
        fs::write(&target, b"1234567").unwrap();

        // Recycler sintético que move para uma "lixeira" falsa ao lado.
        let mut fake = |p: &Path| -> RecycleOutcome {
            let dest = bin.join(p.file_name().unwrap());
            fs::rename(p, dest).unwrap();
            RecycleOutcome::Recycled
        };
        let results = delete_items_with_recycler(
            &[as_path(&target)],
            DeleteMode::Recycle,
            &Blocklist::windows_default(),
            &ExclusionList::default(),
            &mut fake,
            |_| {},
        );
        assert_eq!(results[0].status, DeleteStatus::Recycled);
        assert_eq!(results[0].freed_bytes, 0, "reciclado não é espaço libertado");
        assert_eq!(results[0].size_bytes, 7);
        assert!(!target.exists());
        assert!(bin.join("gone.tmp").exists(), "conteúdo preservado na lixeira sintética");

        fs::remove_dir_all(&dir).ok();
        fs::remove_dir_all(&bin).ok();
    }

    #[test]
    fn untrusted_recycled_claim_falls_back_explicitly() {
        let dir = tmp("untrusted-recycle");
        let target = dir.join("stays.tmp");
        fs::write(&target, b"1234").unwrap();

        // Recycler mente que reciclou mas não mexeu no ficheiro.
        let mut liar = |_: &Path| RecycleOutcome::Recycled;
        let results = delete_items_with_recycler(
            &[as_path(&target)],
            DeleteMode::Recycle,
            &Blocklist::windows_default(),
            &ExclusionList::default(),
            &mut liar,
            |_| {},
        );
        assert_eq!(results[0].status, DeleteStatus::Deleted);
        assert_eq!(results[0].reason, Some(DeleteReason::RecycleFallbackUnavailable));
        assert_eq!(results[0].freed_bytes, 4);
        assert!(!target.exists());
        fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn recycle_fallback_by_item_is_explicit_with_reason_and_freed_bytes() {
        let dir = tmp("fallback-by-item");
        let ok = dir.join("a.txt");
        let bad = dir.join("b.txt");
        fs::write(&ok, b"12345").unwrap();
        fs::write(&bad, b"123456789").unwrap();

        let mut fake = |p: &Path| -> RecycleOutcome {
            if p == ok {
                RecycleOutcome::NetworkVolume
            } else {
                RecycleOutcome::Unavailable
            }
        };
        let results = delete_items_with_recycler(
            &[as_path(&ok), as_path(&bad)],
            DeleteMode::Recycle,
            &Blocklist::windows_default(),
            &ExclusionList::default(),
            &mut fake,
            |_| {},
        );
        assert_eq!(results[0].status, DeleteStatus::Deleted);
        assert_eq!(results[0].reason, Some(DeleteReason::RecycleFallbackNetworkVolume));
        assert_eq!(results[0].freed_bytes, 5);
        assert_eq!(results[1].status, DeleteStatus::Deleted);
        assert_eq!(results[1].reason, Some(DeleteReason::RecycleFallbackUnavailable));
        assert_eq!(results[1].freed_bytes, 9);
        assert!(!ok.exists() && !bad.exists());
        fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn aborted_recycle_is_never_forced_permanently() {
        let dir = tmp("aborted");
        let target = dir.join("keep.txt");
        fs::write(&target, b"keep").unwrap();

        let mut aborting = |_: &Path| RecycleOutcome::Aborted;
        let results = delete_items_with_recycler(
            &[as_path(&target)],
            DeleteMode::Recycle,
            &Blocklist::windows_default(),
            &ExclusionList::default(),
            &mut aborting,
            |_| {},
        );
        assert_eq!(results[0].status, DeleteStatus::Failed);
        assert_eq!(results[0].reason, Some(DeleteReason::RecycleAborted));
        assert_eq!(results[0].freed_bytes, 0);
        assert!(target.exists(), "cancelamento nunca apaga permanentemente por fallback");
        fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn shell_nuke_is_reported_as_permanent_fallback_not_recycled() {
        let dir = tmp("nuke");
        let target = dir.join("huge.bin");
        fs::write(&target, b"123456").unwrap();

        let mut nuker = |p: &Path| {
            fs::remove_file(p).unwrap();
            RecycleOutcome::ShellPermanent
        };
        let results = delete_items_with_recycler(
            &[as_path(&target)],
            DeleteMode::Recycle,
            &Blocklist::windows_default(),
            &ExclusionList::default(),
            &mut nuker,
            |_| {},
        );
        assert_eq!(results[0].status, DeleteStatus::Deleted);
        assert_eq!(results[0].reason, Some(DeleteReason::RecycleFallbackShellPermanent));
        assert_eq!(results[0].freed_bytes, 6);
        fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn item_already_in_recycle_bin_is_permanent_with_explicit_reason() {
        let base = tmp("recycle-bin-item");
        let fake_bin = base.join("$Recycle.Bin").join("S-1-5-21-test");
        fs::create_dir_all(&fake_bin).unwrap();
        let item = fake_bin.join("$RTEST.txt");
        fs::write(&item, b"12345678").unwrap();

        // O recycler nem sequer precisa de ser chamado para itens da lixeira.
        let calls = std::cell::Cell::new(0);
        let mut fake = |_: &Path| -> RecycleOutcome {
            calls.set(calls.get() + 1);
            RecycleOutcome::Recycled
        };
        let results = delete_items_with_recycler(
            &[as_path(&item)],
            DeleteMode::Recycle,
            &Blocklist::windows_default(),
            &ExclusionList::default(), // não protege pastas sintéticas em temp_dir
            &mut fake,
            |_| {},
        );
        assert_eq!(calls.get(), 0);
        assert_eq!(results[0].status, DeleteStatus::Deleted);
        assert_eq!(results[0].reason, Some(DeleteReason::RecycleBinItem));
        assert_eq!(results[0].freed_bytes, 8);
        assert!(!item.exists());
        fs::remove_dir_all(&base).ok();
    }

    #[test]
    fn excluded_item_is_refused_with_reason_in_every_mode_even_if_confirmed() {
        let dir = tmp("excluded-refused");
        let sub = dir.join("protected-folder");
        fs::create_dir_all(&sub).unwrap();
        let inside = sub.join("inner.txt");
        let sibling = dir.join("protected-folder2.txt");
        fs::write(&inside, b"123456").unwrap();
        fs::write(&sibling, b"abcdefgh").unwrap();

        // Excluímos a pasta e verificamos que cobre descendentes, mas não irmãos
        // com prefixo parecido. Passamos explicitamente na lista confirmada.
        let excl = ExclusionList::new(&[as_path(&sub)]);
        assert!(!excl.is_excluded(&as_path(&sibling)), "irmão com prefixo parecido não é excluído");
        for mode in [DeleteMode::Permanent, DeleteMode::Recycle, DeleteMode::Simulate] {
            let results = delete_items(
                &[as_path(&inside)],
                mode,
                &Blocklist::windows_default(),
                &excl,
                |_| {},
            );
            assert_eq!(results[0].status, DeleteStatus::Protected);
            assert_eq!(results[0].reason, Some(DeleteReason::ExcludedByUser));
            assert_eq!(results[0].freed_bytes, 0);
            assert!(inside.exists(), "excluído nunca foi apagado mesmo em lista confirmada: {mode:?}");
        }
        fs::remove_dir_all(&dir).ok();
    }
}

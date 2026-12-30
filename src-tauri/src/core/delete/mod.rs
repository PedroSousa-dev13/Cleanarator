pub mod blocklist;
pub mod recycle;

use crate::core::settings::ExclusionList;
use self::blocklist::Blocklist;
use self::recycle::{RecycleOutcome, Recycler, SystemRecycler, is_in_recycle_bin};
use crate::core::scan::entry_size;
use serde::{Deserialize, Serialize};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Mutex;
use std::thread;
use std::time::{Duration, Instant};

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
    RecycleUnavailable,
    RecycleWouldDelete,
    RecycleNetwork,
    RequiresPermanent,
    DuplicateTarget,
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

/// Intervalo mínimo entre eventos `delete:progress` (evita 61k eventos Tauri
/// e 61k renders React em limpezas grandes).
const PROGRESS_INTERVAL: Duration = Duration::from_millis(100);

struct ProgressThrottle {
    last: Instant,
    last_done: usize,
}

impl ProgressThrottle {
    fn new() -> Self {
        Self { last: Instant::now(), last_done: 0 }
    }

    fn emit<F: FnMut(DeleteProgress)>(
        &mut self,
        done: usize,
        total: usize,
        path: &str,
        on_progress: &mut F,
    ) {
        if done == total || (done > self.last_done && self.last.elapsed() >= PROGRESS_INTERVAL) {
            on_progress(DeleteProgress {
                done,
                total,
                path: path.to_string(),
            });
            self.last = Instant::now();
            self.last_done = done;
        }
    }
}

fn worker_count() -> usize {
    std::thread::available_parallelism()
        .map(|n| n.get())
        .unwrap_or(4)
        .clamp(2, 16)
}

/// Executa `count` tarefas num pool limitado, mantendo a ordem exata dos
/// resultados. `progress` é `Some((total, base_done))` quando a fase reporta
/// progresso sobre o total global da operação.
fn parallel_map<T, R, W, F>(
    count: usize,
    shared: &T,
    work: W,
    progress: Option<(usize, usize)>,
    on_progress: &mut F,
) -> Vec<R>
where
    T: Sync,
    R: Send,
    W: Fn(usize, &T) -> R + Sync + Send,
    F: FnMut(DeleteProgress) + Send,
{
    if count == 0 {
        return Vec::new();
    }
    let slots: Vec<Mutex<Option<R>>> = (0..count).map(|_| Mutex::new(None)).collect();
    let slots_ref = &slots;
    let work = &work;
    let next = &AtomicUsize::new(0);
    let done = &AtomicUsize::new(0);
    thread::scope(|scope| {
        if let Some((total, base_done)) = progress {
            scope.spawn(move || {
                let mut throttle = ProgressThrottle::new();
                loop {
                    let d = done.load(Ordering::Relaxed);
                    throttle.emit(base_done + d, total, "", on_progress);
                    if d >= count {
                        break;
                    }
                    thread::sleep(Duration::from_millis(25));
                }
            });
        }
        for _ in 0..worker_count().min(count) {
            scope.spawn(move || loop {
                let index = next.fetch_add(1, Ordering::Relaxed);
                if index >= count {
                    break;
                }
                let result = work(index, shared);
                *slots_ref[index].lock().unwrap() = Some(result);
                done.fetch_add(1, Ordering::Relaxed);
            });
        }
    });
    slots.into_iter().map(|slot| slot.into_inner().unwrap().unwrap()).collect()
}

enum Prepared {
    /// Decisão tomada antes de qualquer mutação (protegido, excluído,
    /// ausente, ou resultado de Simulação).
    Settled(DeleteItemResult),
    /// Validado e pronto para remoção/reciclagem. `size == 0` com `is_dir`
    /// em `Permanent` significa «medir durante a remoção».
    Ready { path: String, is_dir: bool, size: u64 },
}

struct PrepareCtx<'a> {
    paths: &'a [String],
    mode: DeleteMode,
    duplicates: Vec<bool>,
    blocklist: &'a Blocklist,
    exclusions: &'a ExclusionList,
}

fn prepare_one(index: usize, ctx: &PrepareCtx<'_>) -> Prepared {
    let path = &ctx.paths[index];
    if ctx.blocklist.is_blocked(path) {
        return Prepared::Settled(make_result(path, DeleteStatus::Protected, 0, 0, None, None));
    }
    if ctx.exclusions.protects_path(path) {
        return Prepared::Settled(make_result(
            path,
            DeleteStatus::Protected,
            0,
            0,
            Some(DeleteReason::ExcludedByUser),
            None,
        ));
    }
    if ctx.duplicates.get(index) == Some(&true) {
        return Prepared::Settled(make_result(path, DeleteStatus::Protected, 0, 0, Some(DeleteReason::DuplicateTarget), None));
    }
    let target = Path::new(path);
    if !target.is_absolute() {
        return Prepared::Settled(make_result(path, DeleteStatus::Protected, 0, 0, None, None));
    }
    let meta = match crate::core::scan::plain_metadata(target) {
        Ok(meta) => meta,
        Err(err) => {
            let status = classify_delete_error(err);
            return Prepared::Settled(make_result(path, status, 0, 0, None, None));
        }
    };
    let is_dir = meta.is_dir();
    let size = if !is_dir {
        meta.len()
    } else if ctx.mode == DeleteMode::Permanent {
        0
    } else {
        entry_size(target, true)
    };
    // Simulação: validação, blocklist e medição completas, ZERO mutações.
    if ctx.mode == DeleteMode::Simulate {
        return Prepared::Settled(make_result(path, DeleteStatus::Simulated, 0, size, None, None));
    }
    Prepared::Ready { path: path.clone(), is_dir, size }
}

fn recycle_outcome_to_result(path: &str, size: u64, outcome: RecycleOutcome) -> DeleteItemResult {
    // Reciclagem nunca autoriza uma segunda tentativa de remoção permanente.
    let reason = match outcome {
        RecycleOutcome::Recycled | RecycleOutcome::ShellPermanent => {
            match Path::new(path).try_exists() {
                Ok(false) if outcome == RecycleOutcome::Recycled => {
                    return make_result(path, DeleteStatus::Recycled, 0, size, None, None);
                }
                Ok(false) => {
                    return make_result(path, DeleteStatus::Deleted, size, size, Some(DeleteReason::RecycleFallbackShellPermanent), None);
                }
                Err(err) => return make_result(path, classify_delete_error(err), 0, size, None, None),
                Ok(true) => DeleteReason::RecycleUnavailable,
            }
        }
        RecycleOutcome::InUse => return make_result(path, DeleteStatus::InUse, 0, size, None, None),
        RecycleOutcome::PermissionDenied => return make_result(path, DeleteStatus::PermissionDenied, 0, size, None, None),
        RecycleOutcome::NotFound => return make_result(path, DeleteStatus::NotFound, 0, size, None, None),
        RecycleOutcome::NetworkVolume => DeleteReason::RecycleNetwork,
        RecycleOutcome::Unavailable => DeleteReason::RecycleUnavailable,
        RecycleOutcome::WouldDelete => DeleteReason::RecycleWouldDelete,
        RecycleOutcome::Aborted => DeleteReason::RecycleAborted,
    };
    make_result(path, DeleteStatus::Failed, 0, size, Some(reason), None)
}

/// Apaga/move APENAS os caminhos da lista recebida, revalidando cada um contra
/// a blocklist antes de executar (D-04). `Simulate` corre toda a validação e
/// medição sem tocar em disco nem chamar a Reciclagem.
///
/// `Simulate` e `Permanent` usam um pool limitado de threads (ordem dos
/// resultados preservada); `Recycle` processa lotes de `RECYCLE_BATCH_SIZE`
/// com preparação paralela e um único `IFileOperation` por lote.
pub fn delete_items<F>(
    paths: &[String],
    mode: DeleteMode,
    blocklist: &Blocklist,
    exclusions: &ExclusionList,
    on_progress: F,
) -> Vec<DeleteItemResult>
where
    F: FnMut(DeleteProgress) + Send,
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
    F: FnMut(DeleteProgress) + Send,
{
    let total = paths.len();
    if total == 0 {
        on_progress(DeleteProgress { done: 0, total: 0, path: String::new() });
        return Vec::new();
    }
    let duplicates = if mode == DeleteMode::Simulate || paths.len() < 2 {
        Vec::new()
    } else {
        // Duas threads podem concluir a mesma remoção no NTFS antes de o
        // primeiro handle fechar. Só a primeira ocorrência pode alterar o disco.
        let mut seen = std::collections::HashSet::new();
        paths.iter().map(|path| !seen.insert(path.replace('/', "\\").trim_end_matches('\\').to_lowercase())).collect()
    };
    let ctx = PrepareCtx { paths, mode, duplicates, blocklist, exclusions };

    match mode {
        DeleteMode::Simulate => {
            let results = parallel_map(total, &ctx, prepare_one, Some((total, 0)), &mut on_progress);
            results.into_iter().map(|p| match p {
                Prepared::Settled(result) => result,
                Prepared::Ready { .. } => unreachable!("Simulate nunca devolve Ready"),
            }).collect()
        }
        DeleteMode::Permanent => {
            parallel_map(
                total,
                &ctx,
                |index, ctx| match prepare_one(index, ctx) {
                    Prepared::Settled(result) => result,
                    Prepared::Ready { path, is_dir, size } => {
                        permanent_remove(&path, Path::new(&path), is_dir, size, None)
                    }
                },
                Some((total, 0)),
                &mut on_progress,
            )
        }
        DeleteMode::Recycle => {
            let mut results: Vec<Option<DeleteItemResult>> = vec![None; total];
            let mut sizes = vec![0; total];
            let mut throttle = ProgressThrottle::new();
            for chunk_start in (0..total).step_by(self::recycle::RECYCLE_BATCH_SIZE) {
                let chunk_end = (chunk_start + self::recycle::RECYCLE_BATCH_SIZE).min(total);
                let prepared: Vec<Prepared> = parallel_map(
                    chunk_end - chunk_start,
                    &ctx,
                    |offset, ctx| prepare_one(chunk_start + offset, ctx),
                    None,
                    &mut on_progress,
                );
                let mut batch_paths: Vec<PathBuf> = Vec::new();
                let mut batch_indices: Vec<usize> = Vec::new();
                for (offset, item) in prepared.into_iter().enumerate() {
                    let global = chunk_start + offset;
                    match item {
                        Prepared::Settled(result) => results[global] = Some(result),
                        Prepared::Ready { path, size, .. } => {
                            if is_in_recycle_bin(&path) {
                                results[global] = Some(make_result(&path, DeleteStatus::Failed, 0, size, Some(DeleteReason::RequiresPermanent), None));
                            } else {
                                sizes[global] = size;
                                batch_indices.push(global);
                                batch_paths.push(PathBuf::from(path));
                            }
                        }
                    }
                }
                if !batch_paths.is_empty() {
                    let outcomes = recycler.recycle_batch(&batch_paths);
                    for (pos, global) in batch_indices.into_iter().enumerate() {
                        let outcome = outcomes.get(pos).copied().unwrap_or(RecycleOutcome::Unavailable);
                        results[global] = Some(recycle_outcome_to_result(&paths[global], sizes[global], outcome));
                    }
                }
                throttle.emit(chunk_end, total, "", &mut on_progress);
            }
            results.into_iter().map(|result| result.unwrap()).collect()
        }
    }
}

fn permanent_remove(
    path: &str,
    target: &Path,
    is_dir: bool,
    size: u64,
    reason: Option<DeleteReason>,
) -> DeleteItemResult {
    // Em `Permanent`, pastas não são pré-varridas: o tamanho é medido aqui,
    // no mesmo worker que as remove (evita duplicar a travessia do diretório).
    let size = if is_dir && size == 0 {
        entry_size(target, true)
    } else {
        size
    };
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
        Some(32 | 33 | 1224) => DeleteStatus::InUse, // partilha, bloqueio ou ficheiro mapeado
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
        // Progresso com throttle: entre 1 e 2 eventos, terminando em `total`.
        assert!((1..=2).contains(&progress.len()));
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
    fn untrusted_recycled_claim_keeps_file() {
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
        assert_eq!(results[0].status, DeleteStatus::Failed);
        assert_eq!(results[0].reason, Some(DeleteReason::RecycleUnavailable));
        assert_eq!(results[0].freed_bytes, 0);
        assert!(target.exists());
        fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn unavailable_recycling_never_deletes_the_original() {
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
        assert!(results.iter().all(|item| item.status == DeleteStatus::Failed && item.freed_bytes == 0));
        assert_eq!(results[0].reason, Some(DeleteReason::RecycleNetwork));
        assert_eq!(results[1].reason, Some(DeleteReason::RecycleUnavailable));
        assert!(ok.exists() && bad.exists());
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
    fn item_already_in_recycle_bin_requires_permanent_mode() {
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
        assert_eq!(results[0].status, DeleteStatus::Failed);
        assert_eq!(results[0].reason, Some(DeleteReason::RequiresPermanent));
        assert_eq!(results[0].freed_bytes, 0);
        assert!(item.exists());
        fs::remove_dir_all(&base).ok();
    }

    #[test]
    fn protected_descendant_blocks_removing_its_parent() {
        let root = tmp("excluded-parent");
        let file = root.join("keep.txt");
        fs::write(&file, b"keep").unwrap();
        let exclusions = ExclusionList::new(&[as_path(&file)]);
        for mode in [DeleteMode::Recycle, DeleteMode::Permanent, DeleteMode::Simulate] {
            let results = delete_items(&[as_path(&root)], mode, &Blocklist::windows_default(), &exclusions, |_| {});
            assert_eq!(results[0].reason, Some(DeleteReason::ExcludedByUser));
            assert_eq!(fs::read(&file).unwrap(), b"keep");
        }
        fs::remove_dir_all(root).unwrap();
    }

    #[cfg(windows)]
    #[test]
    fn locked_file_does_not_prevent_other_confirmed_deletions() {
        use std::os::windows::fs::OpenOptionsExt;
        let root = tmp("locked");
        let locked = root.join("locked.txt");
        let other = root.join("other.txt");
        fs::write(&locked, b"busy").unwrap();
        fs::write(&other, b"ok").unwrap();
        let handle = fs::OpenOptions::new().read(true).share_mode(1).open(&locked).unwrap();
        let results = delete_items(&[as_path(&locked), as_path(&other)], DeleteMode::Permanent, &Blocklist::windows_default(), &ExclusionList::default(), |_| {});
        assert_eq!(results[0].status, DeleteStatus::InUse);
        assert_eq!(results[1].status, DeleteStatus::Deleted);
        assert!(locked.exists());
        drop(handle);
        fs::remove_dir_all(root).unwrap();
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

    #[test]
    fn parallel_permanent_preserves_order_and_throttles_progress() {
        let dir = tmp("parallel-order");
        let count = 300usize;
        let mut paths = Vec::with_capacity(count);
        for i in 0..count {
            let p = dir.join(format!("file-{i:03}.txt"));
            fs::write(&p, vec![b'x'; i + 1]).unwrap();
            paths.push(as_path(&p));
        }
        let mut progress = Vec::new();
        let results = delete_items(
            &paths,
            DeleteMode::Permanent,
            &Blocklist::windows_default(),
            &ExclusionList::default(),
            |p| progress.push(p.clone()),
        );
        assert_eq!(results.len(), count);
        assert_eq!(results.iter().map(|r| r.path.as_str()).collect::<Vec<_>>(), paths);
        assert!(results.iter().all(|r| r.status == DeleteStatus::Deleted && r.reason.is_none()));
        for (i, r) in results.iter().enumerate() {
            assert_eq!(r.freed_bytes, (i + 1) as u64);
        }
        // 300 itens não geram 300 eventos; o último fecha no total.
        assert!(progress.len() < count, "progresso não foi limitado: {}", progress.len());
        assert_eq!(progress.last().unwrap().done, count);
        assert_eq!(progress.last().unwrap().total, count);
        assert!(dir.join("file-000.txt").exists() == false);
        assert!(dir.join(format!("file-{:03}.txt", count - 1)).exists() == false);
        fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn recycle_uses_batched_trait_and_maps_outcomes_in_order() {
        struct BatchRecycler {
            batch_sizes: Vec<usize>,
        }
        impl Recycler for BatchRecycler {
            fn recycle(&mut self, _target: &Path) -> RecycleOutcome {
                panic!("o caminho otimizado deve usar recycle_batch, não recycle por item")
            }
            fn recycle_batch(&mut self, targets: &[PathBuf]) -> Vec<RecycleOutcome> {
                self.batch_sizes.push(targets.len());
                targets.iter().map(|t| {
                    fs::remove_file(t).unwrap();
                    RecycleOutcome::Recycled
                }).collect()
            }
        }
        let dir = tmp("recycle-batches");
        let count = self::recycle::RECYCLE_BATCH_SIZE + 44;
        let mut paths = Vec::with_capacity(count);
        for i in 0..count {
            let p = dir.join(format!("batch-{i:03}.tmp"));
            fs::write(&p, b"data").unwrap();
            paths.push(as_path(&p));
        }
        let mut recycler = BatchRecycler { batch_sizes: Vec::new() };
        let mut progress = Vec::new();
        let results = delete_items_with_recycler(
            &paths,
            DeleteMode::Recycle,
            &Blocklist::windows_default(),
            &ExclusionList::default(),
            &mut recycler,
            |p| progress.push(p.clone()),
        );
        assert_eq!(recycler.batch_sizes, vec![self::recycle::RECYCLE_BATCH_SIZE, 44]);
        assert_eq!(results.len(), count);
        assert_eq!(results.iter().map(|r| r.path.as_str()).collect::<Vec<_>>(), paths);
        assert!(results.iter().all(|r| r.status == DeleteStatus::Recycled && r.size_bytes == 4));
        assert!(progress.len() < count);
        assert_eq!(progress.last().unwrap().done, count);
        fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn duplicate_paths_produce_one_result_per_input_in_order() {
        let dir = tmp("duplicate-paths");
        let p = dir.join("dup.txt");
        fs::write(&p, b"1234").unwrap();
        let path = as_path(&p);
        let paths = vec![path.clone(), path.clone(), path.clone()];
        let mut progress = Vec::new();
        let results = delete_items(
            &paths,
            DeleteMode::Simulate,
            &Blocklist::windows_default(),
            &ExclusionList::default(),
            |p| progress.push(p.clone()),
        );
        assert_eq!(results.len(), 3, "cada entrada produz exatamente um resultado");
        assert!(results.iter().all(|r| r.path == path && r.status == DeleteStatus::Simulated));
        assert!(p.exists(), "simulação nunca apaga");
        let permanent = delete_items(&paths, DeleteMode::Permanent, &Blocklist::windows_default(), &ExclusionList::default(), |_| {});
        assert_eq!(permanent.len(), 3);
        assert_eq!(permanent[0].status, DeleteStatus::Deleted);
        assert!(permanent[1..].iter().all(|r| r.reason == Some(DeleteReason::DuplicateTarget)));
        assert_eq!(permanent.iter().map(|r| r.freed_bytes).sum::<u64>(), 4);
        fs::remove_dir_all(&dir).ok();
    }
}

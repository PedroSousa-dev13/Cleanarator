// Análise de disco (WizTree-like, M4.1/M4.3).
//
// - M4.1a: varrimento paralelo por threads das subárvores de topo + cache
//   incremental persistente (`Scans\cache-<hash>.json`) por pasta de topo:
//   reutiliza o resumo anterior quando a pasta e as suas entradas diretas não
//   mudaram (assinatura = mtime da pasta + nome/tipo/mtime/tamanho das
//   entradas diretas). Qualquer alteração direta invalida a pasta.
// - M4.1b: backend MFT NTFS (`core::mft`) quando a raiz é uma raiz de volume e
//   o volume é acessível com privilégios (admin); caso contrário (sem admin,
//   não-NTFS, subpastas) cai automaticamente para o varrimento por pastas.
// - M4.3: agregação por tipo de ficheiro (vídeo, imagens, ISOs, arquivos,
//   dumps de memória, áudio, documentos, código, executáveis, outros).

use super::scan::{is_link, map_scan_error, plain_metadata, ItemKind, ScanError, ScannedItem};
use serde::{Deserialize, Serialize};
use std::cmp::Reverse;
use std::collections::{BTreeMap, BinaryHeap, HashMap, VecDeque};
use std::fs;
use std::path::{Component, Path, PathBuf};
use std::sync::Mutex;
use std::time::{SystemTime, UNIX_EPOCH};
use windows_sys::Win32::Storage::FileSystem::GetDiskFreeSpaceExW;

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Capacity {
    root: String,
    total_bytes: u64,
    free_bytes: u64,
}

pub fn system_capacity() -> Result<Capacity, ScanError> {
    let root = format!("{}\\", std::env::var("SystemDrive").unwrap_or_else(|_| "C:".into()));
    let name: Vec<u16> = root.encode_utf16().chain([0]).collect();
    let (mut total_bytes, mut free_bytes) = (0, 0);
    // SAFETY: name is null terminated; both output pointers live through the call.
    let ok = unsafe {
        GetDiskFreeSpaceExW(name.as_ptr(), &mut free_bytes, &mut total_bytes, std::ptr::null_mut())
    };
    if ok == 0 || total_bytes == 0 { return Err(ScanError::Io); }
    Ok(Capacity { root, total_bytes, free_bytes })
}

/// Backend usado no varrimento (indicado na UI).
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug, Default)]
#[serde(rename_all = "camelCase")]
pub enum ScanBackend {
    #[default]
    Walk,
    Mft,
}

/// Categoria de tipo de ficheiro (M4.3).
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
#[serde(rename_all = "camelCase")]
pub enum FileTypeCategory {
    Video,
    Image,
    Iso,
    Archive,
    MemoryDump,
    Audio,
    Document,
    Code,
    Executable,
    Other,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct TypeUsage {
    pub category: FileTypeCategory,
    pub bytes: u64,
    pub file_count: u64,
}

#[derive(Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DiskReport {
    items: Vec<ScannedItem>,
    largest: Vec<ScannedItem>,
    total_bytes: u64,
    file_count: u64,
    skipped: u64,
    omitted: usize,
    backend: ScanBackend,
    cache_hits: usize,
    cache_misses: usize,
    by_type: Vec<TypeUsage>,
}

impl DiskReport {
    pub fn items(&self) -> &[ScannedItem] {
        &self.items
    }
    pub fn largest(&self) -> &[ScannedItem] {
        &self.largest
    }
    pub fn total_bytes(&self) -> u64 {
        self.total_bytes
    }
    pub fn file_count(&self) -> u64 {
        self.file_count
    }
    pub fn backend(&self) -> ScanBackend {
        self.backend
    }
}

/// Dados comuns devolvidos pelos backends (walk/MFT).
pub(crate) struct ScanData {
    pub items: Vec<ScannedItem>,
    pub largest: Vec<ScannedItem>,
    pub total_bytes: u64,
    pub file_count: u64,
    pub skipped: u64,
    pub by_type: Vec<TypeUsage>,
}

fn report_from_data(
    data: ScanData,
    backend: ScanBackend,
    cache_hits: usize,
    cache_misses: usize,
) -> DiskReport {
    let mut items = data.items;
    items.sort_unstable_by_key(|item| Reverse(item.size_bytes));
    let omitted = items.len().saturating_sub(500);
    items.truncate(500);
    // Marca protegidos (blocklist) e excluídos (definições) já no núcleo — a UI
    // não precisa de adivinhar e nunca deixa selecionar o que não pode ser limpo.
    let blocklist = crate::core::delete::blocklist::Blocklist::windows_default();
    let current_settings = crate::core::settings::load_current().settings;
    let exclusions = crate::core::settings::ExclusionList::from_settings(&current_settings);
    let mark = |item: &mut ScannedItem| {
        item.protected = blocklist.is_blocked(&item.path);
        item.excluded = exclusions.is_excluded(&item.path);
    };
    for item in items.iter_mut() {
        mark(item);
    }
    let mut largest = data.largest;
    largest.sort_unstable_by_key(|item| Reverse(item.size_bytes));
    largest.truncate(100);
    for item in largest.iter_mut() {
        mark(item);
    }
    DiskReport {
        items,
        largest,
        total_bytes: data.total_bytes,
        file_count: data.file_count,
        skipped: data.skipped,
        omitted,
        backend,
        cache_hits,
        cache_misses,
        by_type: data.by_type,
    }
}

// ---------- M4.3: tipos de ficheiro ----------

pub fn classify_extension(path: &str) -> FileTypeCategory {
    let ext = Path::new(path)
        .extension()
        .and_then(|e| e.to_str())
        .map(|e| e.to_ascii_lowercase())
        .unwrap_or_default();
    match ext.as_str() {
        "mp4" | "mkv" | "avi" | "mov" | "wmv" | "webm" | "m4v" | "flv" | "mpg" | "mpeg" | "3gp" => {
            FileTypeCategory::Video
        }
        "jpg" | "jpeg" | "png" | "gif" | "bmp" | "webp" | "tif" | "tiff" | "svg" | "heic"
        | "raw" | "cr2" | "nef" | "psd" => FileTypeCategory::Image,
        "iso" | "img" | "vhd" | "vhdx" | "wim" | "dmg" | "toast" | "vmdk" => {
            FileTypeCategory::Iso
        }
        "zip" | "rar" | "7z" | "tar" | "gz" | "tgz" | "bz2" | "xz" | "cab" | "zst" | "msi" => {
            FileTypeCategory::Archive
        }
        "dmp" | "mdmp" | "hdmp" | "core" => FileTypeCategory::MemoryDump,
        "mp3" | "wav" | "flac" | "aac" | "ogg" | "m4a" | "wma" | "opus" => {
            FileTypeCategory::Audio
        }
        "pdf" | "doc" | "docx" | "xls" | "xlsx" | "ppt" | "pptx" | "txt" | "md" | "rtf"
        | "odt" | "ods" | "csv" => FileTypeCategory::Document,
        "rs" | "ts" | "tsx" | "js" | "jsx" | "mjs" | "cjs" | "py" | "java" | "c" | "cpp"
        | "cc" | "h" | "hpp" | "cs" | "go" | "rb" | "php" | "html" | "css" | "json" | "xml"
        | "yml" | "yaml" | "toml" | "sql" | "sh" | "bat" | "ps1" | "lock" => {
            FileTypeCategory::Code
        }
        "exe" | "dll" | "sys" | "com" | "scr" | "so" | "node" => {
            FileTypeCategory::Executable
        }
        _ => FileTypeCategory::Other,
    }
}

type TypeMap = BTreeMap<FileTypeCategory, (u64, u64)>;

fn add_file_type(map: &mut TypeMap, path: &str, size: u64) {
    let entry = map.entry(classify_extension(path)).or_insert((0, 0));
    entry.0 += size;
    entry.1 += 1;
}

fn type_usage(map: &TypeMap) -> Vec<TypeUsage> {
    let mut usage: Vec<TypeUsage> = map
        .iter()
        .map(|(category, (bytes, file_count))| TypeUsage {
            category: *category,
            bytes: *bytes,
            file_count: *file_count,
        })
        .collect();
    usage.sort_by(|a, b| {
        b.bytes
            .cmp(&a.bytes)
            .then_with(|| a.category.cmp(&b.category))
    });
    usage
}

// ---------- Varrimento por pastas (M4.1a) ----------

fn to_ms(time: SystemTime) -> u64 {
    time.duration_since(UNIX_EPOCH)
        .ok()
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

fn now_ms() -> u64 {
    to_ms(SystemTime::now())
}

#[derive(Clone)]
struct EntryInfo {
    path: PathBuf,
    path_str: String,
    name: String,
    is_dir: bool,
    size: u64,
    mtime_ms: u64,
}

fn list_dir(dir: &Path) -> (Vec<EntryInfo>, u64) {
    let mut entries = Vec::new();
    let mut skipped = 0u64;
    match fs::read_dir(dir) {
        Ok(iter) => {
            for entry in iter {
                let Ok(entry) = entry else {
                    skipped += 1;
                    continue;
                };
                let path = entry.path();
                // `DirEntry::metadata()` no Windows usa metadados em cache do
                // FindNextFile (mtime de pastas pode vir desatualizado);
                // `plain_metadata` faz um stat fresco e rejeita links.
                let Ok(meta) = plain_metadata(&path) else {
                    skipped += 1;
                    continue;
                };
                if is_link(&meta) {
                    skipped += 1;
                    continue;
                }
                let Some(path_str) = path.to_str().map(str::to_owned) else {
                    skipped += 1;
                    continue;
                };
                entries.push(EntryInfo {
                    path,
                    path_str,
                    name: entry.file_name().to_string_lossy().into_owned(),
                    is_dir: meta.is_dir(),
                    size: if meta.is_dir() { 0 } else { meta.len() },
                    mtime_ms: meta.modified().ok().map(to_ms).unwrap_or(0),
                });
            }
        }
        Err(_) => skipped += 1,
    }
    (entries, skipped)
}

fn push_largest(heap: &mut BinaryHeap<Reverse<(u64, String)>>, size: u64, path: &str) {
    if heap.len() < 100 || heap.peek().is_some_and(|Reverse((min, _))| size > *min) {
        heap.push(Reverse((size, path.to_string())));
        if heap.len() > 100 {
            heap.pop();
        }
    }
}

struct SubtreeScan {
    top: ScannedItem,
    largest: Vec<(u64, String)>,
    by_type: Vec<TypeUsage>,
    skipped: u64,
    file_count: u64,
}

fn scan_folder_from_entries(
    top_path: &str,
    entries: &[EntryInfo],
    cancelled: &(dyn Fn() -> bool + Sync),
) -> Option<SubtreeScan> {
    let mut total = 0u64;
    let mut files = 0u64;
    let mut skipped = 0u64;
    let mut largest = BinaryHeap::<Reverse<(u64, String)>>::new();
    let mut by_type: TypeMap = BTreeMap::new();
    let mut stack: Vec<PathBuf> = Vec::new();
    for entry in entries {
        if cancelled() {
            return None;
        }
        if entry.is_dir {
            stack.push(entry.path.clone());
        } else {
            total += entry.size;
            files += 1;
            push_largest(&mut largest, entry.size, &entry.path_str);
            add_file_type(&mut by_type, &entry.path_str, entry.size);
        }
    }
    while let Some(dir) = stack.pop() {
        if cancelled() {
            return None;
        }
        let (children, extra_skipped) = list_dir(&dir);
        skipped += extra_skipped;
        for entry in children {
            if entry.is_dir {
                stack.push(entry.path);
            } else {
                total += entry.size;
                files += 1;
                push_largest(&mut largest, entry.size, &entry.path_str);
                add_file_type(&mut by_type, &entry.path_str, entry.size);
            }
        }
    }
    Some(SubtreeScan {
        top: ScannedItem {
            path: top_path.to_string(),
            kind: ItemKind::Directory,
            size_bytes: total,
            protected: false,
            excluded: false,
        },
        largest: largest
            .into_sorted_vec()
            .into_iter()
            .map(|Reverse((size, path))| (size, path))
            .collect(),
        by_type: type_usage(&by_type),
        skipped,
        file_count: files,
    })
}

// ---------- Cache incremental ----------

const CACHE_VERSION: u32 = 1;

#[derive(Serialize, Deserialize, Clone, Debug)]
struct CachedFolder {
    path: String,
    dir_mtime_ms: u64,
    signature: String,
    size_bytes: u64,
    file_count: u64,
    skipped: u64,
    largest: Vec<(u64, String)>,
    by_type: Vec<TypeUsage>,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
struct CacheFile {
    version: u32,
    root: String,
    saved_at_ms: u64,
    folders: Vec<CachedFolder>,
}

fn fnv_hex(text: &str) -> String {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for byte in text.as_bytes() {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    format!("{hash:016x}")
}

pub fn cache_file_path(cache_dir: &Path, root: &Path) -> PathBuf {
    let key = fnv_hex(&root.to_string_lossy().replace('/', "\\").to_ascii_lowercase());
    cache_dir.join(format!("cache-{key}.json"))
}

fn load_cache(cache_dir: &Path, root: &Path) -> Option<HashMap<String, CachedFolder>> {
    let path = cache_file_path(cache_dir, root);
    let bytes = fs::read(path).ok()?;
    let parsed: CacheFile = serde_json::from_slice(&bytes).ok()?;
    if parsed.version != CACHE_VERSION {
        return None;
    }
    if !parsed
        .root
        .eq_ignore_ascii_case(&root.to_string_lossy())
    {
        return None;
    }
    Some(
        parsed
            .folders
            .into_iter()
            .map(|folder| (folder.path.to_ascii_lowercase(), folder))
            .collect(),
    )
}

fn save_cache(cache_dir: &Path, root: &Path, folders: Vec<CachedFolder>) {
    let file = CacheFile {
        version: CACHE_VERSION,
        root: root.to_string_lossy().into_owned(),
        saved_at_ms: now_ms(),
        folders,
    };
    if let Ok(bytes) = serde_json::to_vec(&file) {
        let _ = crate::core::atomic_write::write_atomic(&cache_file_path(cache_dir, root), &bytes);
    }
}

fn entries_signature(entries: &[EntryInfo]) -> String {
    let mut items: Vec<(&str, bool, u64, u64)> = entries
        .iter()
        .map(|entry| {
            (
                entry.name.as_str(),
                entry.is_dir,
                entry.mtime_ms,
                if entry.is_dir { 0 } else { entry.size },
            )
        })
        .collect();
    items.sort_unstable();
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for (name, is_dir, mtime, size) in items {
        for byte in name.to_ascii_lowercase().bytes() {
            hash ^= u64::from(byte);
            hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
        }
        hash ^= u64::from(is_dir) ^ mtime.rotate_left(17) ^ size.rotate_left(31);
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    format!("{hash:016x}")
}

// ---------- Entrada pública ----------

/// Raiz de volume (`C:\`): só aí o backend MFT pode ser tentado.
pub(crate) fn is_volume_root(root: &Path) -> bool {
    let mut components = root.components();
    matches!(components.next(), Some(Component::Prefix(_)))
        && matches!(components.next(), Some(Component::RootDir))
        && components.next().is_none()
}

#[allow(dead_code)]
pub fn analyze(
    root: &Path,
    cancelled: impl Fn() -> bool + Sync,
) -> Result<DiskReport, ScanError> {
    analyze_with(root, cancelled, None)
}

/// Variante com diretório de cache injetável (testes / `Scans`).
pub fn analyze_with(
    root: &Path,
    cancelled: impl Fn() -> bool + Sync,
    cache_dir: Option<&Path>,
) -> Result<DiskReport, ScanError> {
    if !root.is_absolute() || !plain_metadata(root).map_err(map_scan_error)?.is_dir() {
        return Err(ScanError::InvalidPath);
    }
    if is_volume_root(root) {
        if let Some(data) = crate::core::mft::try_scan_volume(root, &cancelled)? {
            return Ok(report_from_data(data, ScanBackend::Mft, 0, 0));
        }
    }
    walk_report(root, &cancelled, cache_dir)
}

fn walk_report(
    root: &Path,
    cancelled: &(dyn Fn() -> bool + Sync),
    cache_dir: Option<&Path>,
) -> Result<DiskReport, ScanError> {
    if cancelled() {
        return Err(ScanError::Cancelled);
    }
    let root_entries = list_dir(root).0;
    let cached = cache_dir.and_then(|dir| load_cache(dir, root));

    let mut items: Vec<ScannedItem> = Vec::new();
    let mut total_bytes = 0u64;
    let mut file_count = 0u64;
    let mut skipped = 0u64;
    let mut largest = BinaryHeap::<Reverse<(u64, String)>>::new();
    let mut by_type: TypeMap = BTreeMap::new();
    let mut dir_tasks: Vec<EntryInfo> = Vec::new();

    for entry in root_entries {
        if entry.is_dir {
            dir_tasks.push(entry);
        } else {
            items.push(ScannedItem {
                path: entry.path_str.clone(),
                kind: ItemKind::File,
                size_bytes: entry.size,
                protected: false,
                excluded: false,
            });
            total_bytes += entry.size;
            file_count += 1;
            push_largest(&mut largest, entry.size, &entry.path_str);
            add_file_type(&mut by_type, &entry.path_str, entry.size);
        }
    }

    let mut hits = 0usize;
    let mut misses = 0usize;
    let mut cache_folders: Vec<CachedFolder> = Vec::new();
    let mut scan_tasks: Vec<(String, Vec<EntryInfo>, u64, String)> = Vec::new();

    for task in dir_tasks {
        if cancelled() {
            return Err(ScanError::Cancelled);
        }
        let (entries, extra_skipped) = list_dir(&task.path);
        skipped += extra_skipped;
        let dir_mtime = plain_metadata(&task.path)
            .ok()
            .and_then(|meta| meta.modified().ok())
            .map(to_ms)
            .unwrap_or(0);
        let signature = entries_signature(&entries);
        if let Some(hit) = cached
            .as_ref()
            .and_then(|folders| folders.get(&task.path_str.to_ascii_lowercase()))
        {
            if hit.dir_mtime_ms == dir_mtime && hit.signature == signature {
                hits += 1;
                items.push(ScannedItem {
                    path: task.path_str.clone(),
                    kind: ItemKind::Directory,
                    size_bytes: hit.size_bytes,
                    protected: false,
                    excluded: false,
                });
                total_bytes += hit.size_bytes;
                file_count += hit.file_count;
                skipped += hit.skipped;
                for (size, path) in &hit.largest {
                    push_largest(&mut largest, *size, path);
                }
                for usage in &hit.by_type {
                    let entry = by_type.entry(usage.category).or_insert((0, 0));
                    entry.0 += usage.bytes;
                    entry.1 += usage.file_count;
                }
                cache_folders.push(hit.clone());
                continue;
            }
        }
        misses += 1;
        scan_tasks.push((task.path_str.clone(), entries, dir_mtime, signature));
    }

    if !scan_tasks.is_empty() {
        let queue: Mutex<VecDeque<(String, Vec<EntryInfo>, u64, String)>> =
            Mutex::new(scan_tasks.into_iter().collect());
        let results: Mutex<Vec<(String, u64, String, Option<SubtreeScan>)>> = Mutex::new(Vec::new());
        let aborted = std::sync::atomic::AtomicBool::new(false);
        let worker_count = std::thread::available_parallelism()
            .map(|n| n.get())
            .unwrap_or(1)
            .clamp(1, 8)
            .min(queue.lock().map(|q| q.len()).unwrap_or(1).max(1));
        std::thread::scope(|scope| {
            for _ in 0..worker_count {
                scope.spawn(|| loop {
                    let next = { queue.lock().ok().and_then(|mut q| q.pop_front()) };
                    let Some((path_str, entries, dir_mtime, signature)) = next else {
                        break;
                    };
                    if cancelled() || aborted.load(std::sync::atomic::Ordering::Relaxed) {
                        aborted.store(true, std::sync::atomic::Ordering::Relaxed);
                        break;
                    }
                    let scan = scan_folder_from_entries(&path_str, &entries, cancelled);
                    if scan.is_none() {
                        aborted.store(true, std::sync::atomic::Ordering::Relaxed);
                    }
                    if let Ok(mut out) = results.lock() {
                        out.push((path_str, dir_mtime, signature, scan));
                    }
                });
            }
        });
        if aborted.load(std::sync::atomic::Ordering::Relaxed) || cancelled() {
            return Err(if cancelled() {
                ScanError::Cancelled
            } else {
                ScanError::Io
            });
        }
        for (path_str, dir_mtime, signature, scan) in results.into_inner().unwrap_or_default() {
            let Some(scan) = scan else {
                return Err(if cancelled() {
                    ScanError::Cancelled
                } else {
                    ScanError::Io
                });
            };
            items.push(scan.top.clone());
            total_bytes += scan.top.size_bytes;
            file_count += scan.file_count;
            skipped += scan.skipped;
            for (size, path) in &scan.largest {
                push_largest(&mut largest, *size, path);
            }
            for usage in &scan.by_type {
                let entry = by_type.entry(usage.category).or_insert((0, 0));
                entry.0 += usage.bytes;
                entry.1 += usage.file_count;
            }
            cache_folders.push(CachedFolder {
                path: path_str,
                dir_mtime_ms: dir_mtime,
                signature,
                size_bytes: scan.top.size_bytes,
                file_count: scan.file_count,
                skipped: scan.skipped,
                largest: scan.largest,
                by_type: scan.by_type,
            });
        }
    }

    if let Some(dir) = cache_dir {
        save_cache(dir, root, cache_folders);
    }

    let largest_items: Vec<ScannedItem> = largest
        .into_sorted_vec()
        .into_iter()
        .map(|Reverse((size_bytes, path))| ScannedItem {
            path,
            size_bytes,
            kind: ItemKind::File,
            protected: false,
            excluded: false,
        })
        .collect();
    Ok(report_from_data(
        ScanData {
            items,
            largest: largest_items,
            total_bytes,
            file_count,
            skipped,
            by_type: type_usage(&by_type),
        },
        ScanBackend::Walk,
        hits,
        misses,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    fn tmp(name: &str) -> PathBuf {
        static N: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        let n = N.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!(
            "cleanarator-map-{name}-{}-{n}",
            std::process::id()
        ));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn totals_nested_files_and_limits_results_without_modifying_files() {
        let root = tmp("basic");
        let sub = root.join("sub");
        fs::create_dir(&sub).unwrap();
        for i in 1..=101 { fs::write(sub.join(i.to_string()), vec![0; i]).unwrap(); }
        fs::write(root.join("file"), [0; 4]).unwrap();
        assert!(analyze(&root, || true).is_err());
        let report = analyze(&root, || false).unwrap();
        assert_eq!(report.items.len(), 2);
        assert_eq!(report.items[0].size_bytes, 5151);
        assert_eq!(report.total_bytes, 5155);
        assert_eq!(report.largest.len(), 100);
        assert_eq!(report.largest[0].size_bytes, 101);
        assert_eq!(report.backend, ScanBackend::Walk);
        assert_eq!(fs::read_dir(sub).unwrap().count(), 101);
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn classifies_extensions_into_file_type_categories() {
        assert_eq!(classify_extension(r"C:\a\movie.MP4"), FileTypeCategory::Video);
        assert_eq!(classify_extension(r"C:\a\photo.jpeg"), FileTypeCategory::Image);
        assert_eq!(classify_extension(r"C:\a\installer.ISO"), FileTypeCategory::Iso);
        assert_eq!(classify_extension(r"C:\a\backup.7z"), FileTypeCategory::Archive);
        assert_eq!(classify_extension(r"C:\a\crash.dmp"), FileTypeCategory::MemoryDump);
        assert_eq!(classify_extension(r"C:\a\song.flac"), FileTypeCategory::Audio);
        assert_eq!(classify_extension(r"C:\a\doc.pdf"), FileTypeCategory::Document);
        assert_eq!(classify_extension(r"C:\a\main.rs"), FileTypeCategory::Code);
        assert_eq!(classify_extension(r"C:\a\app.exe"), FileTypeCategory::Executable);
        assert_eq!(classify_extension(r"C:\a\pagefile.sys"), FileTypeCategory::Executable);
        assert_eq!(classify_extension(r"C:\a\unknown.xyz"), FileTypeCategory::Other);
        assert_eq!(classify_extension(r"C:\a\noextension"), FileTypeCategory::Other);
    }

    #[test]
    fn aggregates_file_types_without_scanning_twice() {
        let root = tmp("types");
        fs::create_dir_all(root.join("videos")).unwrap();
        fs::create_dir_all(root.join("docs")).unwrap();
        fs::write(root.join("videos").join("a.mp4"), vec![0u8; 100]).unwrap();
        fs::write(root.join("videos").join("b.mkv"), vec![0u8; 50]).unwrap();
        fs::write(root.join("docs").join("c.pdf"), vec![0u8; 30]).unwrap();
        fs::write(root.join("dump.dmp"), vec![0u8; 70]).unwrap();
        fs::write(root.join("blob.xyz"), vec![0u8; 5]).unwrap();
        let report = analyze(&root, || false).unwrap();
        let usage = |c: FileTypeCategory| {
            report.by_type.iter().find(|u| u.category == c).cloned()
        };
        let video = usage(FileTypeCategory::Video).unwrap();
        assert_eq!((video.bytes, video.file_count), (150, 2));
        assert_eq!(usage(FileTypeCategory::Document).unwrap().bytes, 30);
        assert_eq!(usage(FileTypeCategory::MemoryDump).unwrap().bytes, 70);
        assert_eq!(usage(FileTypeCategory::Other).unwrap().bytes, 5);
        assert!(usage(FileTypeCategory::Audio).is_none());
        // Ordenado por bytes desc.
        assert_eq!(report.by_type[0].category, FileTypeCategory::Video);
        fs::remove_dir_all(root).ok();
    }

    #[test]
    fn incremental_cache_reuses_unchanged_top_folders_and_invalidates_on_change() {
        let root = tmp("cache-root");
        let cache_dir = tmp("cache-dir");
        fs::create_dir_all(root.join("alpha").join("nested")).unwrap();
        fs::create_dir_all(root.join("beta")).unwrap();
        fs::write(root.join("alpha").join("a.bin"), vec![0u8; 10]).unwrap();
        fs::write(root.join("alpha").join("nested").join("n.bin"), vec![0u8; 5]).unwrap();
        fs::write(root.join("beta").join("b.bin"), vec![0u8; 7]).unwrap();

        // No NTFS o LastWriteTime das pastas é atualizado de forma preguiçosa
        // (pode mudar ms depois de criar ficheiros); dois varrimentos de
        // aquecimento estabilizam as assinaturas antes de medir a cache.
        let _ = analyze_with(&root, || false, Some(&cache_dir)).unwrap();
        let _ = analyze_with(&root, || false, Some(&cache_dir)).unwrap();

        let baseline = analyze_with(&root, || false, Some(&cache_dir)).unwrap();
        assert_eq!(baseline.cache_hits, 2, "pastas estáveis vêm da cache");
        assert_eq!(baseline.cache_misses, 0);
        assert_eq!(baseline.total_bytes, 22);
        assert!(cache_file_path(&cache_dir, &root).exists());

        // Repetir sem alterações: 100% cache e mesmos totais.
        let second = analyze_with(&root, || false, Some(&cache_dir)).unwrap();
        assert_eq!(second.cache_hits, 2);
        assert_eq!(second.cache_misses, 0);
        assert_eq!(second.total_bytes, baseline.total_bytes);
        assert_eq!(second.file_count, baseline.file_count);
        assert_eq!(second.by_type, baseline.by_type);
        assert_eq!(second.largest.len(), baseline.largest.len());

        // Alterar ficheiro direto numa pasta → só essa pasta é rescandida.
        let file = root.join("alpha").join("a.bin");
        fs::write(&file, vec![0u8; 30]).unwrap();
        let file_handle = fs::File::options().write(true).open(&file).unwrap();
        file_handle
            .set_times(fs::FileTimes::new().set_modified(SystemTime::now() + Duration::from_secs(5)))
            .unwrap();
        let third = analyze_with(&root, || false, Some(&cache_dir)).unwrap();
        assert_eq!(third.cache_hits, 1, "beta continua em cache");
        assert_eq!(third.cache_misses, 1, "alpha foi rescandida");
        assert_eq!(third.total_bytes, 42);

        // Adicionar ficheiro numa subpasta de alpha: o tamanho total acaba por
        // refletir a alteração (após o flush do mtime da subpasta).
        fs::write(root.join("alpha").join("nested").join("new.bin"), vec![0u8; 8]).unwrap();
        // Espera pelo flush do LastWriteTime da subpasta no NTFS.
        std::thread::sleep(Duration::from_millis(120));
        let _ = analyze_with(&root, || false, Some(&cache_dir)).unwrap();
        let fourth = analyze_with(&root, || false, Some(&cache_dir)).unwrap();
        assert!(fourth.total_bytes >= 50, "total={}", fourth.total_bytes);

        // Cancelamento devolve erro tipado (sem gravar cache, sem erro genérico de I/O).
        assert!(matches!(
            analyze_with(&root, || true, Some(&cache_dir)),
            Err(ScanError::Cancelled)
        ));
        fs::remove_dir_all(&root).ok();
        fs::remove_dir_all(&cache_dir).ok();
    }

    #[test]
    fn volume_root_detection_and_fallback_for_non_volume_paths() {
        assert!(is_volume_root(Path::new(r"C:\")));
        assert!(!is_volume_root(Path::new(r"C:\Users")));
        assert!(!is_volume_root(Path::new(r"relative")));
        // Subpasta: nunca tenta MFT, usa walk.
        let root = tmp("fallback");
        fs::write(root.join("f"), b"123").unwrap();
        let report = analyze(&root, || false).unwrap();
        assert_eq!(report.backend, ScanBackend::Walk);
        assert_eq!(report.total_bytes, 3);
        fs::remove_dir_all(root).ok();
    }
}

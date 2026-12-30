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

mod index;
pub(crate) use index::DiskIndex;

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
    /// Drill-down servido pela cache de uma análise anterior, sem novo varrimento.
    Cached,
}

/// Origem do resultado: um drill-down servido inteiramente pela cache de uma
/// raiz ancestral não deve criar um novo resumo histórico de comparação (M4.2).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ScanOrigin {
    Primary,
    DrillDownCached,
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
    let omitted = items.len().saturating_sub(500);
    let order = |a: &ScannedItem, b: &ScannedItem| {
        b.size_bytes.cmp(&a.size_bytes).then_with(|| a.path.cmp(&b.path))
    };
    if omitted != 0 {
        items.select_nth_unstable_by(500, order);
        items.truncate(500);
    }
    items.sort_unstable_by(order);
    // Marca protegidos (blocklist) e excluídos (definições) já no núcleo — a UI
    // não precisa de adivinhar e nunca deixa selecionar o que não pode ser limpo.
    let blocklist = crate::core::delete::blocklist::Blocklist::windows_default();
    let current_settings = crate::core::settings::load_current().settings;
    let exclusions = crate::core::settings::ExclusionList::from_settings(&current_settings);
    let mark = |item: &mut ScannedItem| {
        item.protected = blocklist.is_blocked(&item.path);
        item.excluded = exclusions.protects_path(&item.path);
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

fn list_dir(dir: &Path, validate_dirs: bool, cancelled: &(dyn Fn() -> bool + Sync)) -> (Vec<EntryInfo>, u64) {
    let mut entries = Vec::new();
    let mut skipped = 0u64;
    match fs::read_dir(dir) {
        Ok(iter) => {
            for entry in iter {
                if cancelled() { break; }
                let Ok(entry) = entry else {
                    skipped += 1;
                    continue;
                };
                let path = entry.path();
                // O Windows já devolve tamanho, data e reparse point na enumeração.
                // Só as pastas usadas na assinatura da cache exigem mtime fresco.
                let Ok(meta) = entry.metadata() else {
                    skipped += 1;
                    continue;
                };
                if is_link(&meta) {
                    skipped += 1;
                    continue;
                }
                let meta = if validate_dirs && meta.is_dir() {
                    match fs::symlink_metadata(&path) {
                        Ok(fresh) if fresh.is_dir() && !is_link(&fresh) => fresh,
                        _ => { skipped += 1; continue; }
                    }
                } else {
                    meta
                };
                let Some(path_str) = path.to_str().map(str::to_owned) else {
                    skipped += 1;
                    continue;
                };
                entries.push(EntryInfo {
                    path,
                    name: Path::new(&path_str).file_name().unwrap_or_default().to_string_lossy().into_owned(),
                    path_str,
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

struct FolderScanResult {
    index: DiskIndex,
    top: CachedFolder,
    /// Resumos de pastas descendentes suficientemente grandes para
    /// compensar um drill-down direto (ver `CACHE_DESCENDANT_MIN_FILES`).
    descendants: Vec<CachedFolder>,
}

struct ScanFrame {
    direct_files: Vec<(String, u64)>,
    own_skipped: u64,
    path_str: String,
    name: String,
    dir_mtime_ms: u64,
    signature: String,
    pending_dirs: Vec<EntryInfo>,
    children: Vec<(String, u64)>,
    total: u64,
    files: u64,
    skipped: u64,
    largest: BinaryHeap<Reverse<(u64, String)>>,
    by_type: TypeMap,
    depth: usize,
}

fn make_scan_frame(
    path_str: String,
    name: String,
    entries: Vec<EntryInfo>,
    dir_mtime_ms: u64,
    signature: String,
    initial_skipped: u64,
    depth: usize,
) -> ScanFrame {
    let mut pending_dirs = Vec::new();
    let mut direct_files = Vec::new();
    let mut total = 0u64;
    let mut files = 0u64;
    let mut largest = BinaryHeap::<Reverse<(u64, String)>>::new();
    let mut by_type: TypeMap = BTreeMap::new();
    for entry in entries {
        if entry.is_dir {
            pending_dirs.push(entry);
        } else {
            total += entry.size;
            files += 1;
            push_largest(&mut largest, entry.size, &entry.path_str);
            add_file_type(&mut by_type, &entry.name, entry.size);
            direct_files.push((entry.name, entry.size));
        }
    }
    ScanFrame {
        direct_files,
        own_skipped: initial_skipped,
        path_str,
        name,
        dir_mtime_ms,
        signature,
        pending_dirs,
        children: Vec::new(),
        total,
        files,
        skipped: initial_skipped,
        largest,
        by_type,
        depth,
    }
}

/// Percorre a subárvore de `top_path` uma única vez, calculando o resumo de
/// cada pasta a partir dos filhos (bottom-up). O topo é sempre devolvido; as
/// pastas descendentes só são retidas quando valem a pena para drill-down.
fn scan_folder_from_entries(
    top_path: &str,
    top_entries: Vec<EntryInfo>,
    top_dir_mtime_ms: u64,
    top_signature: String,
    top_skipped: u64,
    persist: bool,
    cancelled: &(dyn Fn() -> bool + Sync),
) -> Option<FolderScanResult> {
    let mut descendants = Vec::new();
    let mut index = DiskIndex::default();
    let top_frame = make_scan_frame(
        top_path.to_string(),
        String::new(),
        top_entries,
        top_dir_mtime_ms,
        top_signature,
        top_skipped,
        0,
    );
    let mut stack = vec![top_frame];
    while !stack.is_empty() {
        if cancelled() {
            return None;
        }
        let next_child = stack
            .last_mut()
            .expect("stack checked non-empty")
            .pending_dirs
            .pop();
        if let Some(child) = next_child {
            let (entries, extra_skipped) = list_dir(&child.path, persist, cancelled);
            if cancelled() {
                return None;
            }
            let signature = if persist { entries_signature(&entries) } else { String::new() };
            let depth = stack.len();
            let frame = make_scan_frame(
                child.path_str,
                child.name,
                entries,
                child.mtime_ms,
                signature,
                extra_skipped,
                depth,
            );
            stack.push(frame);
            continue;
        }
        let frame = stack.pop().expect("stack checked non-empty");
        let largest = frame
            .largest
            .into_sorted_vec()
            .into_iter()
            .map(|Reverse((size, path))| (size, path))
            .collect();
        let children = frame.children;
        index.insert(PathBuf::from(&frame.path_str), frame.direct_files,
            children.iter().map(|(name, _)| name.clone()).collect(), frame.own_skipped);
        let folder = CachedFolder {
            path: frame.path_str,
            dir_mtime_ms: frame.dir_mtime_ms,
            signature: frame.signature,
            size_bytes: frame.total,
            file_count: frame.files,
            skipped: frame.skipped,
            largest,
            by_type: type_usage(&frame.by_type),
            children,
        };
        index.remember(Path::new(&folder.path), folder.size_bytes, folder.file_count,
            folder.skipped, &folder.largest, &folder.by_type);
        if frame.depth == 0 {
            return Some(FolderScanResult {
                index,
                top: folder,
                descendants,
            });
        }
        if persist && folder.file_count >= CACHE_DESCENDANT_MIN_FILES {
            descendants.push(folder.clone());
        }
        let parent = stack.last_mut().expect("non-top frame has parent");
        parent.children.push((frame.name, folder.size_bytes));
        parent.total += folder.size_bytes;
        parent.files += folder.file_count;
        parent.skipped += folder.skipped;
        for (size, path) in &folder.largest {
            push_largest(&mut parent.largest, *size, path);
        }
        for usage in &folder.by_type {
            let entry = parent.by_type.entry(usage.category).or_insert((0, 0));
            entry.0 += usage.bytes;
            entry.1 += usage.file_count;
        }
    }
    None
}

// ---------- Cache incremental ----------

const CACHE_VERSION: u32 = 2;
/// Pastas descendentes (além dos filhos diretos da raiz, sempre guardados)
/// só são guardadas na cache quando têm pelo menos estes ficheiros: são as que
/// compensam abrir sem re-varrer. Pastas pequenas percorrem-se depressa.
const CACHE_DESCENDANT_MIN_FILES: u64 = 500;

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
    /// Filhos diretos `(nome, tamanho)`: permitem reconstruir `items` num
    /// drill-down sem voltar a percorrer a subárvore.
    children: Vec<(String, u64)>,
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

/// Normaliza caminhos para chaves de cache (separador `\`, minúsculas, sem
/// `\` final exceto na raiz do volume).
fn normalize_cache_key(path: &str) -> String {
    let mut key = path.replace('/', "\\").to_ascii_lowercase();
    while key.len() > 3 && key.ends_with('\\') {
        key.pop();
    }
    key
}

pub fn cache_file_path(cache_dir: &Path, root: &Path) -> PathBuf {
    let key = fnv_hex(&normalize_cache_key(&root.to_string_lossy()));
    cache_dir.join(format!("cache-{key}.json"))
}

fn read_cache_file(cache_dir: &Path, root: &Path) -> Option<CacheFile> {
    let path = cache_file_path(cache_dir, root);
    let bytes = fs::read(path).ok()?;
    let parsed: CacheFile = serde_json::from_slice(&bytes).ok()?;
    if parsed.version != CACHE_VERSION {
        return None;
    }
    if normalize_cache_key(&parsed.root) != normalize_cache_key(&root.to_string_lossy()) {
        return None;
    }
    Some(parsed)
}

fn load_cache(cache_dir: &Path, root: &Path) -> Option<HashMap<String, CachedFolder>> {
    let parsed = read_cache_file(cache_dir, root)?;
    Some(
        parsed
            .folders
            .into_iter()
            .map(|folder| (normalize_cache_key(&folder.path), folder))
            .collect(),
    )
}

/// Procura, nas caches de raízes **ancestrais**, o resumo já medido de `root`
/// (ex.: abrir `C:\Users\pedri` depois de analisar `C:\`). A validação de
/// mtime + assinatura das entradas diretas é feita por `analyze_with_origin`
/// com uma única listagem de `root`.
fn load_folder_cache(cache_dir: &Path, root: &Path) -> Option<CachedFolder> {
    let target_key = normalize_cache_key(&root.to_string_lossy());
    let ancestors = root.ancestors().skip(1).filter(|path| !path.as_os_str().is_empty());
    for source in std::iter::once(root).chain(ancestors) {
        let Some(parsed) = read_cache_file(cache_dir, source) else {
            continue;
        };
        if let Some(found) = parsed
            .folders
            .into_iter()
            .find(|folder| normalize_cache_key(&folder.path) == target_key)
        {
            return Some(found);
        }
    }
    None
}

fn is_child_of_cache_key(folder_key: &str, target_key: &str) -> bool {
    let prefix = if target_key.ends_with('\\') {
        target_key.to_string()
    } else {
        format!("{target_key}\\")
    };
    folder_key.len() > prefix.len() && folder_key.starts_with(&prefix)
}

/// Resumos de pastas dentro de `root` já medidos numa cache ancestral, para o
/// caminho lento (`walk_report`) reutilizar os filhos diretos que continuam
/// válidos e preservar descendentes sob filhos em cache-hit.
fn load_ancestor_subtree_cache(
    cache_dir: &Path,
    root: &Path,
) -> Option<HashMap<String, CachedFolder>> {
    let target_key = normalize_cache_key(&root.to_string_lossy());
    for ancestor in root.ancestors().skip(1) {
        if ancestor.as_os_str().is_empty() {
            continue;
        }
        let Some(parsed) = read_cache_file(cache_dir, ancestor) else {
            continue;
        };
        let found: HashMap<String, CachedFolder> = parsed
            .folders
            .into_iter()
            .filter_map(|folder| {
                let key = normalize_cache_key(&folder.path);
                if is_child_of_cache_key(&key, &target_key) {
                    Some((key, folder))
                } else {
                    None
                }
            })
            .collect();
        if !found.is_empty() {
            return Some(found);
        }
    }
    None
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
    analyze_with_origin(root, cancelled, cache_dir).map(|(report, _)| report)
}

/// Tentativa de drill-down servida pela cache de uma raiz ancestral: valida
/// apenas `dir_mtime + assinatura` das entradas diretas de `root` (1 nível) e
/// reconstrói o `DiskReport` sem `walk_report` nem percorrer a subárvore.
fn try_cached_drilldown(
    root: &Path,
    cancelled: &(dyn Fn() -> bool + Sync),
    cache_dir: &Path,
) -> Result<Option<DiskReport>, ScanError> {
    if cancelled() {
        return Err(ScanError::Cancelled);
    }
    let Some(hit) = load_folder_cache(cache_dir, root) else {
        return Ok(None);
    };
    let (entries, skipped) = list_dir(root, true, cancelled);
    if skipped > 0 { return Ok(None); }
    if cancelled() {
        return Err(ScanError::Cancelled);
    }
    let dir_mtime = plain_metadata(root)
        .ok()
        .and_then(|meta| meta.modified().ok())
        .map(to_ms)
        .unwrap_or(0);
    let signature = entries_signature(&entries);
    if hit.dir_mtime_ms != dir_mtime || hit.signature != signature {
        return Ok(None);
    }
    let mut items: Vec<ScannedItem> = Vec::new();
    for entry in entries {
        if entry.is_dir {
            continue;
        }
        items.push(ScannedItem {
            path: entry.path_str,
            kind: ItemKind::File,
            size_bytes: entry.size,
            protected: false,
            excluded: false,
        });
    }
    for (name, size_bytes) in &hit.children {
        if cancelled() {
            return Err(ScanError::Cancelled);
        }
        let child = Path::new(&hit.path).join(name);
        let Some(path) = child.to_str() else {
            continue;
        };
        items.push(ScannedItem {
            path: path.to_string(),
            kind: ItemKind::Directory,
            size_bytes: *size_bytes,
            protected: false,
            excluded: false,
        });
    }
    let largest = hit
        .largest
        .iter()
        .map(|(size_bytes, path)| ScannedItem {
            path: path.clone(),
            kind: ItemKind::File,
            size_bytes: *size_bytes,
            protected: false,
            excluded: false,
        })
        .collect();
    let data = ScanData {
        items,
        largest,
        total_bytes: hit.size_bytes,
        file_count: hit.file_count,
        skipped: hit.skipped,
        by_type: hit.by_type.clone(),
    };
    Ok(Some(report_from_data(data, ScanBackend::Cached, 1, 0)))
}

/// Como `analyze_with`, mas indica se o resultado veio da cache de uma raiz
/// ancestral (drill-down), para não poluir o histórico de comparações.
pub fn analyze_with_origin(
    root: &Path,
    cancelled: impl Fn() -> bool + Sync,
    cache_dir: Option<&Path>,
) -> Result<(DiskReport, ScanOrigin), ScanError> {
    if !root.is_absolute() || !plain_metadata(root).map_err(map_scan_error)?.is_dir() {
        return Err(ScanError::InvalidPath);
    }
    if is_volume_root(root) {
        if let Some((data, _)) = crate::core::mft::try_scan_volume(root, &cancelled)? {
            return Ok((report_from_data(data, ScanBackend::Mft, 0, 0), ScanOrigin::Primary));
        }
    }
    if let Some(dir) = cache_dir {
        if let Some(report) = try_cached_drilldown(root, &cancelled, dir)? {
            return Ok((report, ScanOrigin::DrillDownCached));
        }
    }
    // Cache da própria raiz; se não existir, aproveita registos de subpastas
    // gravados quando se analisou uma raiz ancestral (ex.: `C:\`).
    let cached = match cache_dir {
        Some(dir) => match load_cache(dir, root) {
            Some(map) => Some(map),
            None => load_ancestor_subtree_cache(dir, root),
        },
        None => None,
    };
    let report = walk_report(root, &cancelled, cache_dir, cached, &mut DiskIndex::default())?;
    Ok((report, ScanOrigin::Primary))
}

/// Análise explícita da interface. É uma fotografia completa, incluindo
/// alterações profundas que a assinatura de um único nível não deteta.
/// A cache incremental v2 continua disponível para pedidos sem índice.
pub(crate) fn analyze_indexed(
    root: &Path,
    cancelled: impl Fn() -> bool + Sync,
) -> Result<(DiskReport, DiskIndex), ScanError> {
    if cancelled() { return Err(ScanError::Cancelled); }
    if !root.is_absolute() || !plain_metadata(root).map_err(map_scan_error)?.is_dir() {
        return Err(ScanError::InvalidPath);
    }
    if is_volume_root(root)
        && let Some((data, index)) = crate::core::mft::try_scan_volume(root, &cancelled)?
    {
        return Ok((report_from_data(data, ScanBackend::Mft, 0, 0), index));
    }
    let mut index = DiskIndex::default();
    let report = walk_report(root, &cancelled, None, None, &mut index)?;
    Ok((report, index))
}

fn walk_report(
    root: &Path,
    cancelled: &(dyn Fn() -> bool + Sync),
    cache_dir: Option<&Path>,
    cached: Option<HashMap<String, CachedFolder>>,
    index: &mut DiskIndex,
) -> Result<DiskReport, ScanError> {
    if cancelled() {
        return Err(ScanError::Cancelled);
    }
    let persist = cache_dir.is_some();
    let (root_entries, root_skipped) = list_dir(root, persist, cancelled);
    if cancelled() { return Err(ScanError::Cancelled); }
    let mut direct_files = Vec::new();
    let mut direct_dirs = Vec::new();

    let mut items: Vec<ScannedItem> = Vec::new();
    let mut total_bytes = 0u64;
    let mut file_count = 0u64;
    let mut skipped = root_skipped;
    let mut largest = BinaryHeap::<Reverse<(u64, String)>>::new();
    let mut by_type: TypeMap = BTreeMap::new();
    let mut dir_tasks: Vec<EntryInfo> = Vec::new();

    for entry in root_entries {
        if entry.is_dir {
            direct_dirs.push(entry.name.clone());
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
            add_file_type(&mut by_type, &entry.name, entry.size);
            direct_files.push((entry.name, entry.size));
        }
    }

    index.insert(root.to_owned(), direct_files, direct_dirs, root_skipped);
    let mut hits = 0usize;
    let mut misses = 0usize;
    let mut new_cache: HashMap<String, CachedFolder> = HashMap::new();
    let mut hit_prefixes: Vec<String> = Vec::new();
    let mut scan_tasks = Vec::new();

    for task in dir_tasks {
        if cancelled() {
            return Err(ScanError::Cancelled);
        }
        if !persist {
            // Também as pastas de topo são enumeradas pelos workers.
            misses += 1;
            scan_tasks.push((task.path_str, None, task.mtime_ms, String::new()));
            continue;
        }
        let (entries, extra_skipped) = list_dir(&task.path, true, cancelled);
        let dir_mtime = task.mtime_ms;
        let signature = entries_signature(&entries);
        let key = normalize_cache_key(&task.path_str);
        if let Some(hit) = cached.as_ref().and_then(|folders| folders.get(&key)) {
            if extra_skipped == 0 && hit.dir_mtime_ms == dir_mtime && hit.signature == signature {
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
                new_cache.insert(key.clone(), hit.clone());
                hit_prefixes.push(key);
                continue;
            }
        }
        misses += 1;
        scan_tasks.push((task.path_str, Some((entries, extra_skipped)), dir_mtime, signature));
    }

    if !scan_tasks.is_empty() {
        let queue = Mutex::new(VecDeque::from(scan_tasks));
        let results: Mutex<Vec<(String, Option<FolderScanResult>)>> = Mutex::new(Vec::new());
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
                    let (entries, skipped) = entries.unwrap_or_else(|| list_dir(Path::new(&path_str), false, cancelled));
                    let scan = scan_folder_from_entries(
                        &path_str,
                        entries,
                        dir_mtime,
                        signature,
                        skipped,
                        persist,
                        cancelled,
                    );
                    if scan.is_none() {
                        aborted.store(true, std::sync::atomic::Ordering::Relaxed);
                    }
                    if let Ok(mut out) = results.lock() {
                        out.push((path_str, scan));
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
        for (path_str, scan) in results.into_inner().unwrap_or_default() {
            let Some(scan) = scan else {
                return Err(if cancelled() {
                    ScanError::Cancelled
                } else {
                    ScanError::Io
                });
            };
            index.extend(scan.index);
            let folder = scan.top;
            let key = normalize_cache_key(&folder.path);
            items.push(ScannedItem {
                path: path_str,
                kind: ItemKind::Directory,
                size_bytes: folder.size_bytes,
                protected: false,
                excluded: false,
            });
            total_bytes += folder.size_bytes;
            file_count += folder.file_count;
            skipped += folder.skipped;
            for (size, path) in &folder.largest {
                push_largest(&mut largest, *size, path);
            }
            for usage in &folder.by_type {
                let entry = by_type.entry(usage.category).or_insert((0, 0));
                entry.0 += usage.bytes;
                entry.1 += usage.file_count;
            }
            if persist { new_cache.insert(key, folder); }
            for descendant in scan.descendants {
                let key = normalize_cache_key(&descendant.path);
                new_cache.insert(key, descendant);
            }
        }
    }

    // Preserva descendentes das subpastas que vieram da cache (hit): o
    // varrimento não as revisitou, mas continuam válidas para drill-down.
    if let Some(old) = cached.as_ref() {
        for prefix in &hit_prefixes {
            let child_prefix = format!("{prefix}\\");
            for (key, folder) in old {
                if key.len() > child_prefix.len() && key.starts_with(&child_prefix) {
                    new_cache
                        .entry(key.clone())
                        .or_insert_with(|| folder.clone());
                }
            }
        }
    }

    if let Some(dir) = cache_dir {
        let mut folders: Vec<CachedFolder> = new_cache.into_values().collect();
        folders.sort_by(|a, b| {
            normalize_cache_key(&a.path).cmp(&normalize_cache_key(&b.path))
        });
        save_cache(dir, root, folders);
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
    let by_type = type_usage(&by_type);
    if !persist {
        let top = largest_items.iter().map(|item| (item.size_bytes, item.path.clone())).collect::<Vec<_>>();
        index.remember(root, total_bytes, file_count, skipped, &top, &by_type);
    }
    Ok(report_from_data(
        ScanData {
            items,
            largest: largest_items,
            total_bytes,
            file_count,
            skipped,
            by_type,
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
    fn subfolder_drilldown_reuses_parent_cache_without_full_walk() {
        let root = tmp("drill-root");
        let cache_dir = tmp("drill-cache");
        let project = root.join("project");
        let nested = project.join("nested");
        let deep = project.join("deep");
        fs::create_dir_all(&nested).unwrap();
        fs::create_dir_all(&deep).unwrap();
        fs::write(project.join("a.bin"), vec![0u8; 12]).unwrap();
        fs::write(nested.join("b.txt"), vec![0u8; 8]).unwrap();
        for i in 0..CACHE_DESCENDANT_MIN_FILES {
            fs::write(deep.join(format!("f-{i:04}.txt")), b"x").unwrap();
        }
        // Estabiliza mtimes de pasta no NTFS antes de gravar a cache.
        std::thread::sleep(Duration::from_millis(150));
        let _ = analyze_with(&root, || false, Some(&cache_dir)).unwrap();
        let _ = analyze_with(&root, || false, Some(&cache_dir)).unwrap();

        let (report, origin) =
            analyze_with_origin(&project, || false, Some(&cache_dir)).unwrap();
        assert_eq!(origin, ScanOrigin::DrillDownCached);
        assert_eq!(report.backend, ScanBackend::Cached);
        assert_eq!(report.cache_hits, 1);
        assert_eq!(report.cache_misses, 0);
        assert_eq!(report.total_bytes, 12 + 8 + CACHE_DESCENDANT_MIN_FILES);
        assert_eq!(report.file_count, 2 + CACHE_DESCENDANT_MIN_FILES);
        let directory = |name: &str| {
            report
                .items
                .iter()
                .find(|item| item.kind == ItemKind::Directory && item.path.ends_with(name))
                .map(|item| item.size_bytes)
        };
        assert_eq!(directory("nested"), Some(8));
        assert_eq!(directory("deep"), Some(CACHE_DESCENDANT_MIN_FILES));
        assert!(report.items.iter().any(|item| item.kind == ItemKind::File && item.size_bytes == 12));
        // Descendente grande também foi guardado na cache ancestral: abrir
        // `deep` diretamente reutiliza o resumo sem varrer os 500 ficheiros.
        let (deep_report, deep_origin) =
            analyze_with_origin(&deep, || false, Some(&cache_dir)).unwrap();
        assert_eq!(deep_origin, ScanOrigin::DrillDownCached);
        assert_eq!(deep_report.cache_hits, 1);
        assert_eq!(deep_report.cache_misses, 0);
        assert_eq!(deep_report.total_bytes, CACHE_DESCENDANT_MIN_FILES);
        assert_eq!(deep_report.file_count, CACHE_DESCENDANT_MIN_FILES);
        assert_eq!(deep_report.items.len() as u64, CACHE_DESCENDANT_MIN_FILES);
        assert_eq!(deep_report.largest.len(), 100);
        // Cancelamento continua a devolver o erro tipado mesmo com cache válida.
        assert!(matches!(
            analyze_with_origin(&project, || true, Some(&cache_dir)),
            Err(ScanError::Cancelled)
        ));
        fs::remove_dir_all(&root).ok();
        fs::remove_dir_all(&cache_dir).ok();
    }

    #[test]
    fn drilldown_cache_invalidates_when_file_inside_subfolder_changes() {
        let root = tmp("drill-invalidate-root");
        let cache_dir = tmp("drill-invalidate-cache");
        let sub = root.join("sub");
        fs::create_dir_all(&sub).unwrap();
        let file = sub.join("data.bin");
        fs::write(&file, vec![0u8; 10]).unwrap();
        std::thread::sleep(Duration::from_millis(150));
        let _ = analyze_with(&root, || false, Some(&cache_dir)).unwrap();
        let _ = analyze_with(&root, || false, Some(&cache_dir)).unwrap();

        let (first, origin) = analyze_with_origin(&sub, || false, Some(&cache_dir)).unwrap();
        assert_eq!(origin, ScanOrigin::DrillDownCached);
        assert_eq!(first.total_bytes, 10);

        fs::write(&file, vec![0u8; 40]).unwrap();
        let handle = fs::File::options().write(true).open(&file).unwrap();
        handle
            .set_times(
                fs::FileTimes::new()
                    .set_modified(SystemTime::now() + Duration::from_secs(5)),
            )
            .unwrap();
        let (second, origin) = analyze_with_origin(&sub, || false, Some(&cache_dir)).unwrap();
        assert_eq!(origin, ScanOrigin::Primary);
        assert_eq!(second.total_bytes, 40);
        fs::remove_dir_all(&root).ok();
        fs::remove_dir_all(&cache_dir).ok();
    }

    #[test]
    fn index_survives_offline_navigation_and_only_drops_actual_removals() {
        use crate::core::delete::{make_result, DeleteStatus};
        let root = tmp("offline");
        let nested = root.join(r"a\b\c\d");
        fs::create_dir_all(&nested).unwrap();
        let file = nested.join("f.txt");
        fs::write(&file, b"abc").unwrap();
        fs::write(nested.join("keep.rs"), b"keep").unwrap();
        let (initial, mut index) = analyze_indexed(&root, || false).unwrap();
        assert_eq!(initial.total_bytes, 7);
        // As consultas seguintes não podem depender da existência do original.
        fs::remove_dir_all(&root).unwrap();
        for folder in nested.ancestors().take(5) {
            let report = index.open(folder).unwrap();
            assert_eq!(report.backend, ScanBackend::Cached);
            assert_eq!((report.file_count, report.total_bytes), (2, 7));
            assert_eq!(report.largest.len(), 2);
            assert_eq!(report.by_type, initial.by_type);
        }
        for status in [DeleteStatus::Simulated, DeleteStatus::InUse, DeleteStatus::Protected] {
            index.apply_results(&[make_result(file.to_str().unwrap(), status, 0, 3, None, None)]);
            assert_eq!(index.open(&nested).unwrap().total_bytes(), 7);
        }
        index.apply_results(&[make_result(file.to_str().unwrap(), DeleteStatus::Recycled, 0, 3, None, None)]);
        assert_eq!(index.open(&root).unwrap().total_bytes(), 4);
        assert_eq!(index.open(&nested).unwrap().items.len(), 1);
        index.apply_results(&[make_result(root.join("a").to_str().unwrap(), DeleteStatus::Deleted, 4, 4, None, None)]);
        assert!(index.open(&root).unwrap().items.is_empty());
        assert!(matches!(index.open(&nested), Err(ScanError::NotFound)));
        index.apply_results(&[make_result(root.to_str().unwrap(), DeleteStatus::NotFound, 0, 0, None, None)]);
        assert!(matches!(index.open(&root), Err(ScanError::NotFound)));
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

    #[test]
    #[ignore = "medição local de leitura em node_modules após npm ci"]
    fn bench_dependency_tree() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap().join("node_modules");
        let start = std::time::Instant::now();
        let (report, index) = analyze_indexed(&root, || false).unwrap();
        let scanned = start.elapsed();
        let mut opened = 0;
        for item in report.items().iter().filter(|item| item.kind == ItemKind::Directory).take(20) {
            let child = index.open(Path::new(&item.path)).unwrap();
            assert_eq!(child.total_bytes(), item.size_bytes);
            opened += 1;
        }
        assert!(opened > 0);
        let elapsed = start.elapsed() - scanned;
        println!("BENCH dependencies files={} analysis={scanned:?} open{opened}={elapsed:?}", report.file_count());
    }

    #[test]
    #[ignore = "benchmark manual de varrimento e drill-down"]
    fn bench_scan_and_drilldown() {
        use std::time::Instant;

        // Cenário 1: raiz pequena.
        let small = tmp("bench-small");
        for d in 0..5 {
            let dir = small.join(format!("dir-{d:02}"));
            fs::create_dir_all(&dir).unwrap();
            for f in 0..20 {
                fs::write(dir.join(format!("f-{f:03}.tmp")), b"x").unwrap();
            }
        }
        let scache = tmp("bench-small-cache");
        std::thread::sleep(Duration::from_millis(150));
        let t0 = Instant::now();
        let scold = analyze_with(&small, || false, Some(&scache)).unwrap();
        let t1 = Instant::now();
        let _ = analyze_with(&small, || false, Some(&scache)).unwrap();
        let t2 = Instant::now();
        let scached = analyze_with(&small, || false, Some(&scache)).unwrap();
        let t3 = Instant::now();
        println!(
            "BENCH small cold={:?} summaries={} | cached={:?} hits={} misses={}",
            t1 - t0, scold.file_count(), t3 - t2, scached.cache_hits, scached.cache_misses
        );

        // Cenário 2: ~50 mil ficheiros (10 x 10 x 500).
        let large = tmp("bench-large");
        for d in 0..10 {
            let dir = large.join(format!("top-{d:02}"));
            for s in 0..10 {
                let sub = dir.join(format!("sub-{s:02}"));
                fs::create_dir_all(&sub).unwrap();
                for f in 0..500 {
                    fs::write(sub.join(format!("f-{f:03}.tmp")), b"x").unwrap();
                }
            }
        }
        let lcache = tmp("bench-large-cache");
        std::thread::sleep(Duration::from_millis(150));
        let top = large.join("top-00");
        let nested = top.join("sub-00");
        let started = Instant::now();
        let (report, index) = analyze_indexed(&large, || false).unwrap();
        let scanned = Instant::now();
        let first = index.open(&top).unwrap();
        let opened = Instant::now();
        let second = index.open(&nested).unwrap();
        let deep = Instant::now();
        let back = index.open(&large).unwrap();
        let end = Instant::now();
        assert_eq!((report.total_bytes, first.total_bytes, second.total_bytes, back.total_bytes), (50000, 5000, 500, 50000));
        println!("BENCH index50k cold={:?} | top5000={:?} | nested500={:?} | back={:?}", scanned-started, opened-scanned, deep-opened, end-deep);

        let l0 = Instant::now();
        let lcold = analyze_with(&large, || false, Some(&lcache)).unwrap();
        let l1 = Instant::now();
        let _ = analyze_with(&large, || false, Some(&lcache)).unwrap();
        let l2 = Instant::now();
        let lcached = analyze_with(&large, || false, Some(&lcache)).unwrap();
        let l3 = Instant::now();
        println!(
            "BENCH large50k cold={:?} summaries={} | cached={:?} hits={} misses={}",
            l1 - l0, lcold.file_count(), l3 - l2, lcached.cache_hits, lcached.cache_misses
        );

        // Cenário 3: drill-down em pasta já varrida (5.000 ficheiros em 10 subpastas).
        let d0 = Instant::now();
        let drill = analyze_with(&top, || false, Some(&lcache)).unwrap();
        let d1 = Instant::now();
        let n0 = Instant::now();
        let ndrill = analyze_with(&nested, || false, Some(&lcache)).unwrap();
        let n1 = Instant::now();
        println!(
            "BENCH drilldown top5000={:?} hits={} misses={} bytes={} | nested500={:?} hits={} misses={} bytes={}",
            d1 - d0, drill.cache_hits, drill.cache_misses, drill.total_bytes(),
            n1 - n0, ndrill.cache_hits, ndrill.cache_misses, ndrill.total_bytes()
        );

        fs::remove_dir_all(&large).ok();
        fs::remove_dir_all(&lcache).ok();
        fs::remove_dir_all(&small).ok();
        fs::remove_dir_all(&scache).ok();
    }
}

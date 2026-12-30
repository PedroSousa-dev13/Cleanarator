//! Mapa da última análise. Os nomes de ficheiro são relativos à pasta e
//! nunca se grava a lista completa em disco. Os totais das pastas grandes
//! evitam repetir a agregação ao navegar ou após uma remoção.
use super::{
    DiskReport, ItemKind, ScanBackend, ScanData, ScanError, ScannedItem, TypeMap, TypeUsage,
    add_file_type, push_largest, report_from_data, type_usage,
};
use crate::core::delete::{DeleteItemResult, DeleteStatus};
use std::cmp::Reverse;
use std::collections::{BinaryHeap, HashMap, HashSet};
use std::path::{Path, PathBuf};

#[derive(Default)]
pub(crate) struct DiskIndex {
    folders: HashMap<PathBuf, Folder>,
}

#[derive(Default)]
struct Folder {
    files: Vec<(String, u64)>,
    dirs: Vec<String>,
    skipped: u64,
    summary: Option<Box<Summary>>,
    totals: Option<(u64, u64)>,
}

struct Summary {
    total: u64,
    count: u64,
    skipped: u64,
    largest: Vec<(u64, String)>,
    types: Vec<TypeUsage>,
}

impl DiskIndex {
    pub fn insert(
        &mut self,
        path: PathBuf,
        files: Vec<(String, u64)>,
        dirs: Vec<String>,
        skipped: u64,
    ) {
        self.folders.insert(
            path,
            Folder {
                files,
                dirs,
                skipped,
                summary: None,
                totals: None,
            },
        );
    }

    pub fn extend(&mut self, other: Self) {
        self.folders.extend(other.folders);
    }

    // Constrói os resumos na primeira passagem. As pastas pequenas só
    // precisam dos nomes e tamanhos. O limite não afeta a navegabilidade.
    pub fn remember(
        &mut self,
        path: &Path,
        total: u64,
        count: u64,
        skipped: u64,
        largest: &[(u64, String)],
        types: &[TypeUsage],
    ) {
        if let Some(folder) = self.folders.get_mut(path) {
            folder.totals = Some((total, count));
            if count >= super::CACHE_DESCENDANT_MIN_FILES {
                folder.summary = Some(Box::new(Summary {
                    total,
                    count,
                    skipped,
                    largest: largest.to_vec(),
                    types: types.to_vec(),
                }));
            }
        }
    }

    fn summarize(&self, root: &Path) -> Result<Summary, ScanError> {
        let mut pending = vec![root.to_owned()];
        let mut total = 0;
        let mut count = 0;
        let mut skipped = 0;
        let mut types = TypeMap::new();
        let mut largest = BinaryHeap::new();
        while let Some(dir) = pending.pop() {
            let folder = self.folders.get(&dir).ok_or(ScanError::NotFound)?;
            if let Some(summary) = &folder.summary {
                total += summary.total;
                count += summary.count;
                skipped += summary.skipped;
                for (bytes, path) in &summary.largest {
                    push_largest(&mut largest, *bytes, path);
                }
                for usage in &summary.types {
                    let entry = types.entry(usage.category).or_default();
                    entry.0 += usage.bytes;
                    entry.1 += usage.file_count;
                }
                continue;
            }
            skipped += folder.skipped;
            pending.extend(folder.dirs.iter().map(|name| dir.join(name)));
            for (name, bytes) in &folder.files {
                total += bytes;
                count += 1;
                add_file_type(&mut types, name, *bytes);
                if largest.len() < 100
                    || largest.peek().is_some_and(|Reverse((min, _))| bytes > min)
                {
                    push_largest(&mut largest, *bytes, &dir.join(name).to_string_lossy());
                }
            }
        }
        Ok(Summary {
            total,
            count,
            skipped,
            types: type_usage(&types),
            largest: largest
                .into_sorted_vec()
                .into_iter()
                .map(|Reverse(item)| item)
                .collect(),
        })
    }

    // A MFT já contém a árvore inteira. Agregar em pós-ordem permite usar
    // os mesmos resumos da navegação sem consultar o sistema de ficheiros.
    pub fn aggregate(&mut self, root: &Path, skipped: u64) -> Result<(), ScanError> {
        let folder = self.folders.get(root).ok_or(ScanError::NotFound)?;
        let mut total = folder.files.iter().map(|(_, size)| *size).sum::<u64>();
        let mut count = folder.files.len() as u64;
        for dir in &folder.dirs {
            let (bytes, files) = self
                .folders
                .get(&root.join(dir))
                .and_then(|child| child.totals)
                .ok_or(ScanError::NotFound)?;
            total += bytes;
            count += files;
        }
        let folder = self.folders.get_mut(root).ok_or(ScanError::NotFound)?;
        folder.skipped = skipped;
        folder.totals = Some((total, count));
        // No caso mais comum, não alocar nem ordenar os 100 maiores por pasta.
        if count < super::CACHE_DESCENDANT_MIN_FILES {
            return Ok(());
        }
        let summary = self.summarize(root)?;
        self.remember(
            root,
            summary.total,
            summary.count,
            summary.skipped,
            &summary.largest,
            &summary.types,
        );
        Ok(())
    }

    pub fn data(&self, root: &Path) -> Result<ScanData, ScanError> {
        let folder = self.folders.get(root).ok_or(ScanError::NotFound)?;
        let item = |path, kind, size_bytes| ScannedItem {
            path,
            kind,
            size_bytes,
            protected: false,
            excluded: false,
        };
        let mut items = Vec::with_capacity(folder.files.len() + folder.dirs.len());
        for (name, size) in &folder.files {
            items.push(item(
                root.join(name).to_string_lossy().into_owned(),
                ItemKind::File,
                *size,
            ));
        }
        for name in &folder.dirs {
            let path = root.join(name);
            let dir = self.folders.get(&path).ok_or(ScanError::NotFound)?;
            let bytes = match dir.totals {
                Some((bytes, _)) => bytes,
                None => self.summarize(&path)?.total,
            };
            items.push(item(
                path.to_string_lossy().into_owned(),
                ItemKind::Directory,
                bytes,
            ));
        }
        let summary = self.summarize(root)?;
        Ok(ScanData {
            items,
            largest: summary
                .largest
                .into_iter()
                .map(|(bytes, path)| item(path, ItemKind::File, bytes))
                .collect(),
            total_bytes: summary.total,
            file_count: summary.count,
            skipped: summary.skipped,
            by_type: summary.types,
        })
    }

    pub fn open(&self, root: &Path) -> Result<DiskReport, ScanError> {
        Ok(report_from_data(
            self.data(root)?,
            ScanBackend::Cached,
            1,
            0,
        ))
    }

    // Agrupar por pasta evita percorrer a lista inteira por cada ficheiro.
    // Só se retiram alvos confirmados pelo núcleo ou que já não existem.
    pub fn apply_results(&mut self, results: &[DeleteItemResult]) {
        let mut removed: HashMap<&Path, HashSet<&str>> = HashMap::new();
        for result in results {
            if !matches!(
                result.status,
                DeleteStatus::Deleted | DeleteStatus::Recycled | DeleteStatus::NotFound
            ) {
                continue;
            }
            let path = Path::new(&result.path);
            if let (Some(parent), Some(name)) =
                (path.parent(), path.file_name().and_then(|n| n.to_str()))
            {
                removed.entry(parent).or_default().insert(name);
            }
        }
        let mut discarded = Vec::new();
        for (path, names) in removed {
            let Some(folder) = self.folders.get_mut(path) else {
                // A própria raiz pode ter sido removida noutra vista.
                discarded.extend(
                    names
                        .iter()
                        .map(|name| path.join(name))
                        .filter(|dir| self.folders.contains_key(dir)),
                );
                continue;
            };
            folder
                .files
                .retain(|(name, _)| !names.contains(name.as_str()));
            folder.dirs.retain(|name| {
                if names.contains(name.as_str()) {
                    discarded.push(path.join(name));
                    return false;
                }
                true
            });
            for ancestor in path.ancestors() {
                let Some(dir) = self.folders.get_mut(ancestor) else {
                    break;
                };
                dir.summary = None;
                dir.totals = None;
            }
        }
        while let Some(dir) = discarded.pop() {
            if let Some(folder) = self.folders.remove(&dir) {
                discarded.extend(folder.dirs.iter().map(|name| dir.join(name)));
            }
        }
    }
}

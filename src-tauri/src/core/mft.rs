// M4.1b — Backend MFT para NTFS (admin).
//
// Lê a Master File Table em bruto (`\\.\C:`) quando a raiz é uma raiz de
// volume NTFS e o processo tem acesso ao volume (administrador). Reconstrói a
// árvore FRN → pai a partir dos atributos `$FILE_NAME` e agrega tamanhos
// recursivos com os `$DATA`. Sem acesso, não-NTFS ou subpastas, devolve
// `None` e o chamador cai no varrimento por pastas (walk).
//
// Toda a análise binária (boot sector, runlist, registo FILE com fixups,
// atributos) é feita em funções puras sobre slices — testável com registos
// sintéticos, sem admin nem volume real.

use crate::core::disk::{FileTypeCategory, ScanData, TypeUsage, classify_extension, is_volume_root};
use crate::core::scan::{ItemKind, ScanError, ScannedItem};
use std::cmp::Reverse;
use std::collections::{BTreeMap, BinaryHeap, VecDeque};
use std::path::Path;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Geometry {
    pub bytes_per_sector: u32,
    pub cluster_size: u32,
    pub record_size: u32,
    pub mft_lcn: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DataRun {
    /// `u64::MAX` = run esparso (sparse).
    pub lcn: u64,
    pub clusters: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RecordInfo {
    pub parent_frn: u64,
    pub name: String,
    pub is_dir: bool,
    pub in_use: bool,
    pub size: u64,
    pub modified_ms: u64,
}

/// Interpreta o setor de arranque NTFS (512 bytes).
pub fn parse_boot_sector(boot: &[u8]) -> Option<Geometry> {
    if boot.len() < 512 || &boot[3..11] != b"NTFS    " {
        return None;
    }
    let bytes_per_sector = u16::from_le_bytes([boot[0x0B], boot[0x0C]]) as u32;
    let sectors_per_cluster = boot[0x0D] as u32;
    if bytes_per_sector == 0 || sectors_per_cluster == 0 {
        return None;
    }
    let cluster_size = bytes_per_sector.checked_mul(sectors_per_cluster)?;
    let raw = boot[0x40] as i8;
    let record_size = if raw > 0 {
        cluster_size.checked_mul(raw as u32)?
    } else if raw < 0 {
        1u32.checked_shl((-raw) as u32)?
    } else {
        return None;
    };
    if !record_size.is_power_of_two() || record_size < 512 || record_size > 65_536 {
        return None;
    }
    let mft_lcn = u64::from_le_bytes(boot[0x30..0x38].try_into().ok()?);
    Some(Geometry {
        bytes_per_sector,
        cluster_size,
        record_size,
        mft_lcn,
    })
}

/// Runlist NTFS: pares (tamanho em clusters, delta assinado do LCN).
pub fn parse_runlist(bytes: &[u8]) -> Vec<DataRun> {
    let mut runs = Vec::new();
    let mut i = 0usize;
    let mut prev_lcn: i64 = 0;
    while i < bytes.len() {
        let header = bytes[i];
        i += 1;
        if header == 0 {
            break;
        }
        let len_size = (header & 0x0F) as usize;
        let off_size = (header >> 4) as usize;
        if len_size == 0 || len_size > 8 || off_size > 8 || i + len_size + off_size > bytes.len() {
            break;
        }
        let mut len = 0u64;
        for k in 0..len_size {
            len |= u64::from(bytes[i + k]) << (8 * k);
        }
        i += len_size;
        if len == 0 {
            break;
        }
        if off_size == 0 {
            runs.push(DataRun {
                lcn: u64::MAX,
                clusters: len,
            });
            continue;
        }
        let mut delta = 0i64;
        for k in 0..off_size {
            delta |= i64::from(bytes[i + k]) << (8 * k);
        }
        if bytes[i + off_size - 1] & 0x80 != 0 {
            for k in off_size..8 {
                delta |= 0xFFi64 << (8 * k);
            }
        }
        i += off_size;
        let lcn = prev_lcn + delta;
        if lcn < 0 {
            break;
        }
        prev_lcn = lcn;
        runs.push(DataRun {
            lcn: lcn as u64,
            clusters: len,
        });
    }
    runs
}

/// Aplica a correção de fixup NTFS (proteção contra escrita parcial) sobre
/// uma cópia do registo. Devolve `false` se a assinatura de fixup não bater.
fn apply_fixup(record: &mut [u8], bytes_per_sector: u32) -> bool {
    if record.len() < 48 {
        return false;
    }
    let usa_offset = u16::from_le_bytes([record[4], record[5]]) as usize;
    let usa_count = u16::from_le_bytes([record[6], record[7]]) as usize;
    if usa_count < 1 || usa_offset + usa_count * 2 > record.len() {
        return false;
    }
    let usn = [record[usa_offset], record[usa_offset + 1]];
    let sector = (bytes_per_sector as usize).max(1);
    for i in 1..usa_count {
        let end = i * sector;
        if end > record.len() {
            return false;
        }
        if record[end - 2] != usn[0] || record[end - 1] != usn[1] {
            return false;
        }
        record[end - 2] = record[usa_offset + i * 2];
        record[end - 1] = record[usa_offset + i * 2 + 1];
    }
    true
}

fn filetime_to_ms(filetime: u64) -> u64 {
    (filetime / 10_000).saturating_sub(11_644_473_600_000)
}

fn ns_rank(namespace: u8) -> u8 {
    match namespace {
        1 => 4, // Win32
        3 => 3, // Win32 & DOS
        0 => 2, // POSIX
        2 => 1, // DOS 8.3
        _ => 0,
    }
}

/// Lê um registo FILE já corrigido por fixups. Devolve `None` para registos
/// inválidos, apagados/fora de uso (o chamador guarda o estado), extents
/// (`base_record != 0`) ou sem `$FILE_NAME` utilizável.
pub fn parse_mft_record(raw: &[u8], bytes_per_sector: u32) -> Option<RecordInfo> {
    if raw.len() < 48 || &raw[0..4] != b"FILE" {
        return None;
    }
    let mut record = raw.to_vec();
    if !apply_fixup(&mut record, bytes_per_sector) {
        return None;
    }
    let flags = u16::from_le_bytes([record[0x16], record[0x17]]);
    let in_use = flags & 1 != 0;
    let is_dir_flag = flags & 2 != 0;
    let base_ref = u64::from_le_bytes(record[0x20..0x28].try_into().ok()?);
    if base_ref != 0 {
        return None;
    }
    let first_attr = u16::from_le_bytes([record[0x14], record[0x15]]) as usize;
    let mut pos = first_attr;
    let mut parent_frn = 0u64;
    let mut name: Option<(u8, String)> = None;
    let mut size = 0u64;
    let mut data_seen = false;
    let mut modified_ms = 0u64;

    while pos + 4 <= record.len() {
        let attr_type = u32::from_le_bytes(record[pos..pos + 4].try_into().ok()?);
        if attr_type == 0xFFFF_FFFF {
            break;
        }
        if pos + 8 > record.len() {
            break;
        }
        let attr_len = u32::from_le_bytes(record[pos + 4..pos + 8].try_into().ok()?) as usize;
        if attr_len < 16 || pos + attr_len > record.len() {
            break;
        }
        let non_resident = record[pos + 8] != 0;
        let name_len = record[pos + 9] as usize;

        if non_resident {
            if pos + 64 <= record.len() && pos + 64 <= pos + attr_len && attr_type == 0x80 && name_len == 0 {
                let real_size = u64::from_le_bytes(record[pos + 48..pos + 56].try_into().ok()?);
                if !data_seen || real_size > size {
                    size = real_size;
                    data_seen = true;
                }
            }
        } else if pos + 24 <= record.len() {
            let value_len = u32::from_le_bytes(record[pos + 16..pos + 20].try_into().ok()?) as usize;
            let value_offset = u16::from_le_bytes([record[pos + 20], record[pos + 21]]) as usize;
            if pos + value_offset + value_len <= record.len() {
                let value = &record[pos + value_offset..pos + value_offset + value_len];
                match attr_type {
                    0x10 if value.len() >= 36 => {
                        modified_ms = filetime_to_ms(u64::from_le_bytes(
                            value[8..16].try_into().ok()?,
                        ));
                    }
                    0x30 if value.len() >= 66 && value[64] > 0 => {
                        let namespace = value[65];
                        let file_name_len = value[64] as usize;
                        let utf16_len = file_name_len.min((value.len() - 66) / 2);
                        let units: Vec<u16> = (0..utf16_len)
                            .map(|i| u16::from_le_bytes([value[66 + i * 2], value[66 + i * 2 + 1]]))
                            .collect();
                        let text = String::from_utf16_lossy(&units);
                        let parent = u64::from_le_bytes(value[0..8].try_into().ok()?)
                            & 0x0000_FFFF_FFFF_FFFF;
                        let better = match &name {
                            None => true,
                            Some((existing_ns, _)) => ns_rank(namespace) > ns_rank(*existing_ns),
                        };
                        if better {
                            parent_frn = parent;
                            name = Some((namespace, text));
                        }
                    }
                    0x80 if name_len == 0 => {
                        if !data_seen || (value_len as u64) > size {
                            size = value_len as u64;
                            data_seen = true;
                        }
                    }
                    _ => {}
                }
            }
        }
        pos += attr_len;
    }
    let (_, name) = name?;
    Some(RecordInfo {
        parent_frn,
        name,
        is_dir: is_dir_flag,
        in_use,
        size: if is_dir_flag { 0 } else { size },
        modified_ms,
    })
}

/// Runs de dados do atributo `$DATA` não residente do registo 0 (`$MFT`).
pub fn mft_data_runs(record0: &[u8], bytes_per_sector: u32) -> Option<Vec<DataRun>> {
    if record0.len() < 48 || &record0[0..4] != b"FILE" {
        return None;
    }
    let mut record = record0.to_vec();
    if !apply_fixup(&mut record, bytes_per_sector) {
        return None;
    }
    let first_attr = u16::from_le_bytes([record[0x14], record[0x15]]) as usize;
    let mut pos = first_attr;
    while pos + 8 <= record.len() {
        let attr_type = u32::from_le_bytes(record[pos..pos + 4].try_into().ok()?);
        if attr_type == 0xFFFF_FFFF {
            break;
        }
        let attr_len = u32::from_le_bytes(record[pos + 4..pos + 8].try_into().ok()?) as usize;
        if attr_len < 16 || pos + attr_len > record.len() {
            break;
        }
        let non_resident = record[pos + 8] != 0;
        let name_len = record[pos + 9] as usize;
        if attr_type == 0x80 && name_len == 0 && non_resident && pos + 64 <= record.len() {
            let mapping_offset = u16::from_le_bytes([record[pos + 32], record[pos + 33]]) as usize;
            if pos + mapping_offset <= pos + attr_len {
                let runs = parse_runlist(&record[pos + mapping_offset..pos + attr_len]);
                if !runs.is_empty() {
                    return Some(runs);
                }
            }
        }
        pos += attr_len;
    }
    None
}

fn push_largest(heap: &mut BinaryHeap<Reverse<(u64, String)>>, size: u64, path: &str) {
    if heap.len() < 100 || heap.peek().is_some_and(|Reverse((min, _))| size > *min) {
        heap.push(Reverse((size, path.to_string())));
        if heap.len() > 100 {
            heap.pop();
        }
    }
}

/// Constrói os dados do relatório a partir dos registos (FRN = índice na
/// lista). Raiz = FRN 5. Registos fora da árvore da raiz contam como `skipped`.
pub fn build_scan_data(records: &[Option<RecordInfo>], root_path: &str) -> Option<ScanData> {
    const ROOT_FRN: usize = 5;
    if records.len() <= ROOT_FRN || records[ROOT_FRN].is_none() {
        return None;
    }
    let mut children: Vec<Vec<usize>> = vec![Vec::new(); records.len()];
    for (index, record) in records.iter().enumerate() {
        let Some(record) = record else { continue };
        if !record.in_use || index == ROOT_FRN {
            continue;
        }
        let parent = record.parent_frn as usize;
        if parent < records.len() && parent != index {
            children[parent].push(index);
        }
    }

    // Totais recursivos em pós-ordem iterativa (protege contra ciclos).
    let mut totals = vec![0u64; records.len()];
    let mut file_counts = vec![0u64; records.len()];
    let mut visited = vec![false; records.len()];
    let mut stack = vec![(ROOT_FRN, false)];
    while let Some((frn, expanded)) = stack.pop() {
        if expanded {
            let Some(record) = &records[frn] else { continue };
            let mut total = if record.is_dir { 0 } else { record.size };
            let mut count = if record.is_dir { 0 } else { 1 };
            for &child in &children[frn] {
                total = total.saturating_add(totals[child]);
                count += file_counts[child];
            }
            totals[frn] = total;
            file_counts[frn] = count;
        } else {
            if visited[frn] {
                continue;
            }
            visited[frn] = true;
            stack.push((frn, true));
            for &child in &children[frn] {
                if !visited[child] {
                    stack.push((child, false));
                }
            }
        }
    }

    let root_prefix = if root_path.ends_with('\\') {
        root_path.to_string()
    } else {
        format!("{root_path}\\")
    };
    let mut paths: Vec<Option<String>> = vec![None; records.len()];
    let mut queue: VecDeque<usize> = VecDeque::new();
    let mut items: Vec<ScannedItem> = Vec::new();
    for &child in &children[ROOT_FRN] {
        let Some(record) = &records[child] else { continue };
        if !record.in_use || paths[child].is_some() {
            continue;
        }
        let path = format!("{root_prefix}{}", record.name);
        paths[child] = Some(path.clone());
        items.push(ScannedItem {
            path,
            kind: if record.is_dir {
                ItemKind::Directory
            } else {
                ItemKind::File
            },
            size_bytes: totals[child],
            protected: false,
            excluded: false,
        });
        queue.push_back(child);
    }

    let mut total_bytes = 0u64;
    let mut file_count = 0u64;
    let mut largest = BinaryHeap::<Reverse<(u64, String)>>::new();
    let mut by_type: BTreeMap<FileTypeCategory, (u64, u64)> = BTreeMap::new();
    while let Some(frn) = queue.pop_front() {
        let Some(record) = &records[frn] else { continue };
        let Some(path) = paths[frn].clone() else { continue };
        if !record.is_dir {
            total_bytes += record.size;
            file_count += 1;
            push_largest(&mut largest, record.size, &path);
            let entry = by_type.entry(classify_extension(&path)).or_insert((0, 0));
            entry.0 += record.size;
            entry.1 += 1;
        }
        for &child in &children[frn] {
            if paths[child].is_some() {
                continue;
            }
            let Some(child_record) = &records[child] else { continue };
            if !child_record.in_use {
                continue;
            }
            let child_path = format!("{path}\\{}", child_record.name);
            paths[child] = Some(child_path);
            queue.push_back(child);
        }
    }

    let skipped = records
        .iter()
        .enumerate()
        .filter(|(index, record)| {
            *index != ROOT_FRN
                && record.as_ref().is_some_and(|r| r.in_use)
                && paths[*index].is_none()
        })
        .count() as u64;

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
    let mut by_type_usage: Vec<TypeUsage> = by_type
        .iter()
        .map(|(category, (bytes, count))| TypeUsage {
            category: *category,
            bytes: *bytes,
            file_count: *count,
        })
        .collect();
    by_type_usage.sort_by(|a, b| {
        b.bytes
            .cmp(&a.bytes)
            .then_with(|| a.category.cmp(&b.category))
    });

    Some(ScanData {
        items,
        largest: largest_items,
        total_bytes,
        file_count,
        skipped,
        by_type: by_type_usage,
    })
}

// ---------- Acesso ao volume (Windows, admin) ----------

fn device_path(root: &Path) -> Option<String> {
    let text = root.to_string_lossy();
    let bytes = text.as_bytes();
    if bytes.len() >= 2 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':' {
        Some(format!("\\\\.\\{}:", (bytes[0] as char).to_ascii_uppercase()))
    } else {
        None
    }
}

#[cfg(windows)]
struct VolumeReader {
    handle: windows_sys::Win32::Foundation::HANDLE,
}

#[cfg(windows)]
impl VolumeReader {
    fn open(device: &str) -> std::io::Result<Self> {
        use std::os::windows::ffi::OsStrExt;
        use windows_sys::Win32::Foundation::{CloseHandle, INVALID_HANDLE_VALUE};
        use windows_sys::Win32::Storage::FileSystem::{
            CreateFileW, FILE_ATTRIBUTE_NORMAL, FILE_SHARE_READ, FILE_SHARE_WRITE,
            OPEN_EXISTING,
        };
        let wide: Vec<u16> = std::ffi::OsStr::new(device)
            .encode_wide()
            .chain(Some(0))
            .collect();
        // SAFETY: `wide` é UTF-16 terminado em NUL; handle fechado no Drop.
        let handle = unsafe {
            CreateFileW(
                wide.as_ptr(),
                windows_sys::Win32::Foundation::GENERIC_READ,
                FILE_SHARE_READ | FILE_SHARE_WRITE,
                std::ptr::null(),
                OPEN_EXISTING,
                FILE_ATTRIBUTE_NORMAL,
                std::ptr::null_mut(),
            )
        };
        if handle == INVALID_HANDLE_VALUE || handle.is_null() {
            let err = std::io::Error::last_os_error();
            // Garante que um handle inválido nunca é fechado.
            if handle == INVALID_HANDLE_VALUE {
                return Err(err);
            }
            unsafe { CloseHandle(handle) };
            return Err(err);
        }
        Ok(Self { handle })
    }

    fn read_at(&mut self, offset: u64, buf: &mut [u8]) -> std::io::Result<()> {
        use windows_sys::Win32::Storage::FileSystem::{ReadFile, SetFilePointerEx};
        let mut done = 0usize;
        while done < buf.len() {
            let chunk = (buf.len() - done).min(1 << 20);
            // SAFETY: handle válido; posiciona no offset absoluto pedido.
            let moved = unsafe {
                SetFilePointerEx(
                    self.handle,
                    (offset + done as u64) as i64,
                    std::ptr::null_mut(),
                    0,
                )
            };
            if moved == 0 {
                return Err(std::io::Error::last_os_error());
            }
            let mut read = 0u32;
            // SAFETY: `buf` tem espaço para `chunk` bytes; `read` é escrito.
            let ok = unsafe {
                ReadFile(
                    self.handle,
                    buf[done..].as_mut_ptr(),
                    chunk as u32,
                    &mut read,
                    std::ptr::null_mut(),
                )
            };
            if ok == 0 || read == 0 {
                return Err(std::io::Error::new(
                    std::io::ErrorKind::UnexpectedEof,
                    "short read",
                ));
            }
            done += read as usize;
        }
        Ok(())
    }
}

#[cfg(windows)]
impl Drop for VolumeReader {
    fn drop(&mut self) {
        // SAFETY: handle obtido por CreateFileW e ainda aberto.
        unsafe {
            windows_sys::Win32::Foundation::CloseHandle(self.handle);
        }
    }
}

#[cfg(windows)]
pub fn try_scan_volume(
    root: &Path,
    cancelled: &(dyn Fn() -> bool + Sync),
) -> Result<Option<ScanData>, ScanError> {
    if !is_volume_root(root) {
        return Ok(None);
    }
    let Some(device) = device_path(root) else {
        return Ok(None);
    };
    let Ok(mut reader) = VolumeReader::open(&device) else {
        // Sem administrador / volume ocupado / não-NTFS → walk.
        return Ok(None);
    };
    let mut boot = [0u8; 512];
    if reader.read_at(0, &mut boot).is_err() {
        return Ok(None);
    }
    let Some(geo) = parse_boot_sector(&boot) else {
        return Ok(None);
    };
    let record_size = geo.record_size as usize;
    let mut record0 = vec![0u8; record_size];
    let mft_offset = geo.mft_lcn.saturating_mul(u64::from(geo.cluster_size));
    if reader.read_at(mft_offset, &mut record0).is_err() {
        return Ok(None);
    }
    let Some(runs) = mft_data_runs(&record0, geo.bytes_per_sector) else {
        return Ok(None);
    };
    let total_clusters: u64 = runs
        .iter()
        .filter(|run| run.lcn != u64::MAX)
        .map(|run| run.clusters)
        .sum();
    let mft_bytes = total_clusters.saturating_mul(u64::from(geo.cluster_size));
    let record_count = (mft_bytes / u64::from(geo.record_size)) as usize;
    if record_count == 0 || record_count > 50_000_000 {
        return Ok(None);
    }
    let mut records: Vec<Option<RecordInfo>> = vec![None; record_count];
    let chunk_records = (1_048_576 / record_size).max(1);
    let mut buffer = vec![0u8; chunk_records * record_size];
    let mut stream_offset = 0u64;
    for run in runs {
        if cancelled() {
            return Err(ScanError::Cancelled);
        }
        let run_bytes = run.clusters.saturating_mul(u64::from(geo.cluster_size));
        if run.lcn == u64::MAX {
            stream_offset += run_bytes;
            continue;
        }
        let run_start = run.lcn.saturating_mul(u64::from(geo.cluster_size));
        let mut done = 0u64;
        while done < run_bytes {
            if cancelled() {
                return Err(ScanError::Cancelled);
            }
            let want = ((run_bytes - done) as usize)
                .min(buffer.len())
                .min(u32::MAX as usize);
            let aligned = (want / record_size) * record_size;
            if aligned == 0 {
                break;
            }
            if reader.read_at(run_start + done, &mut buffer[..aligned]).is_err() {
                break;
            }
            for (i, raw) in buffer[..aligned].chunks_exact(record_size).enumerate() {
                let absolute = stream_offset + done + (i * record_size) as u64;
                let index = (absolute / u64::from(geo.record_size)) as usize;
                if index < records.len() {
                    records[index] = parse_mft_record(raw, geo.bytes_per_sector);
                }
            }
            done += aligned as u64;
        }
        stream_offset += run_bytes;
    }
    let root_path = root.to_string_lossy().into_owned();
    Ok(build_scan_data(&records, &root_path))
}

#[cfg(not(windows))]
pub fn try_scan_volume(
    _root: &Path,
    _cancelled: &(dyn Fn() -> bool + Sync),
) -> Result<Option<ScanData>, ScanError> {
    Ok(None)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    const SECTOR: usize = 512;
    const RECORD: usize = 1024;

    /// Constrói um setor de arranque NTFS válido (cluster = 1 setor).
    fn boot_sector(mft_lcn: u64) -> Vec<u8> {
        let mut boot = vec![0u8; 512];
        boot[3..11].copy_from_slice(b"NTFS    ");
        boot[0x0B..0x0D].copy_from_slice(&(512u16).to_le_bytes());
        boot[0x0D] = 1; // 1 setor por cluster
        boot[0x30..0x38].copy_from_slice(&mft_lcn.to_le_bytes());
        boot[0x40] = (-10i8) as u8; // 2^-(-10) = 1024 bytes por registo
        boot[510] = 0x55;
        boot[511] = 0xAA;
        boot
    }

    /// Atributo residente.
    fn resident_attr(attr_type: u32, value: &[u8]) -> Vec<u8> {
        let mut len = 24 + value.len();
        while len % 8 != 0 {
            len += 1;
        }
        let mut attr = vec![0u8; len];
        attr[0..4].copy_from_slice(&attr_type.to_le_bytes());
        attr[4..8].copy_from_slice(&(len as u32).to_le_bytes());
        attr[8] = 0; // residente
        attr[16..20].copy_from_slice(&(value.len() as u32).to_le_bytes());
        attr[20..22].copy_from_slice(&(24u16).to_le_bytes());
        attr[24..24 + value.len()].copy_from_slice(value);
        attr
    }

    /// Atributo não residente com runlist (para `$MFT`).
    fn nonresident_attr(attr_type: u32, runlist: &[u8], real_size: u64) -> Vec<u8> {
        let mut len = 64 + runlist.len();
        while len % 8 != 0 {
            len += 1;
        }
        let mut attr = vec![0u8; len];
        attr[0..4].copy_from_slice(&attr_type.to_le_bytes());
        attr[4..8].copy_from_slice(&(len as u32).to_le_bytes());
        attr[8] = 1; // não residente
        attr[32..34].copy_from_slice(&(64u16).to_le_bytes());
        attr[40..48].copy_from_slice(&real_size.to_le_bytes());
        attr[48..56].copy_from_slice(&real_size.to_le_bytes());
        attr[64..64 + runlist.len()].copy_from_slice(runlist);
        attr
    }

    fn std_info(mtime_ft: u64) -> Vec<u8> {
        let mut value = vec![0u8; 48];
        value[8..16].copy_from_slice(&mtime_ft.to_le_bytes());
        value
    }

    fn file_name_attr(parent_frn: u64, name: &str, is_dir: bool, size: u64) -> Vec<u8> {
        let units: Vec<u16> = name.encode_utf16().collect();
        let mut value = vec![0u8; 66 + units.len() * 2];
        value[0..8].copy_from_slice(&parent_frn.to_le_bytes());
        value[48..56].copy_from_slice(&size.to_le_bytes());
        value[56..60].copy_from_slice(&(if is_dir { 0x1000_0000u32 } else { 0x20u32 }).to_le_bytes());
        value[64] = units.len() as u8;
        value[65] = 1; // Win32
        for (i, unit) in units.iter().enumerate() {
            value[66 + i * 2..66 + i * 2 + 2].copy_from_slice(&unit.to_le_bytes());
        }
        value
    }

    /// Registo FILE válido com fixups e atributos dados.
    fn record(seq: u16, flags: u16, attrs: &[Vec<u8>]) -> Vec<u8> {
        let mut rec = vec![0u8; RECORD];
        rec[0..4].copy_from_slice(b"FILE");
        rec[4..6].copy_from_slice(&(0x30u16).to_le_bytes()); // usa_offset
        rec[6..8].copy_from_slice(&(3u16).to_le_bytes()); // usa_count = 1 + 2 setores
        rec[0x10..0x12].copy_from_slice(&seq.to_le_bytes());
        rec[0x12..0x14].copy_from_slice(&(1u16).to_le_bytes());
        rec[0x14..0x16].copy_from_slice(&(0x38u16).to_le_bytes()); // primeira attr
        rec[0x16..0x18].copy_from_slice(&flags.to_le_bytes());
        rec[0x1C..0x20].copy_from_slice(&(RECORD as u32).to_le_bytes());
        let mut pos = 0x38usize;
        for attr in attrs {
            rec[pos..pos + attr.len()].copy_from_slice(attr);
            pos += attr.len();
        }
        rec[pos..pos + 4].copy_from_slice(&0xFFFF_FFFFu32.to_le_bytes());
        rec[0x18..0x1C].copy_from_slice(&((pos + 8) as u32).to_le_bytes());
        // Fixup: grava o USN no fim de cada setor e guarda os valores originais.
        let usn = [0x01u8, 0x00];
        let mut usa = vec![0u8; 6];
        usa[0..2].copy_from_slice(&usn);
        for sector in 1..3 {
            let end = sector * SECTOR;
            usa[sector * 2..sector * 2 + 2].copy_from_slice(&rec[end - 2..end]);
            rec[end - 2..end].copy_from_slice(&usn);
        }
        rec[0x30..0x36].copy_from_slice(&usa);
        rec
    }

    fn file_record(parent: u64, name: &str, size: usize, flags: u16) -> Vec<u8> {
        record(
            1,
            flags,
            &[
                resident_attr(0x10, &std_info(133_000_000_000_000_000)),
                resident_attr(0x30, &file_name_attr(parent, name, false, size as u64)),
                resident_attr(0x80, &vec![0u8; size]),
            ],
        )
    }

    fn dir_record(parent: u64, name: &str) -> Vec<u8> {
        record(
            1,
            0x03, // in use | directory
            &[
                resident_attr(0x10, &std_info(0)),
                resident_attr(0x30, &file_name_attr(parent, name, true, 0)),
            ],
        )
    }

    #[test]
    fn parses_boot_sector_and_runlist_with_signed_deltas() {
        let geo = parse_boot_sector(&boot_sector(4)).unwrap();
        assert_eq!(
            geo,
            Geometry {
                bytes_per_sector: 512,
                cluster_size: 512,
                record_size: 1024,
                mft_lcn: 4
            }
        );
        assert!(parse_boot_sector(&vec![0u8; 512]).is_none());
        let mut bad = boot_sector(4);
        bad[3..11].copy_from_slice(b"FAT32   ");
        assert!(parse_boot_sector(&bad).is_none());

        // Runlist: run1 len=2 lcn=10 (delta +10); run2 len=3 delta -4 → lcn 6; fim 0.
        let runs = parse_runlist(&[0x11, 2, 10, 0x11, 3, 0xFC, 0x00]);
        assert_eq!(
            runs,
            vec![
                DataRun { lcn: 10, clusters: 2 },
                DataRun { lcn: 6, clusters: 3 }
            ]
        );
        // Run esparso (offset size 0) e lixo no fim.
        let sparse = parse_runlist(&[0x01, 4, 0x11, 1, 2, 0x00, 0xAA]);
        assert_eq!(
            sparse,
            vec![
                DataRun { lcn: u64::MAX, clusters: 4 },
                DataRun { lcn: 2, clusters: 1 }
            ]
        );
        assert!(parse_runlist(&[]).is_empty());
    }

    #[test]
    fn parses_fixups_attributes_and_best_namespace() {
        let raw = file_record(10, "doc.txt", 20, 0x01);
        let info = parse_mft_record(&raw, 512).unwrap();
        assert_eq!(info.parent_frn, 10);
        assert_eq!(info.name, "doc.txt");
        assert!(!info.is_dir);
        assert!(info.in_use);
        assert_eq!(info.size, 20);
        assert_eq!(info.modified_ms, 133_000_000_000_000_000 / 10_000 - 11_644_473_600_000);

        // Registo apagado (flags sem in-use) continua parseável, mas in_use=false.
        let deleted = parse_mft_record(&file_record(5, "gone.tmp", 5, 0x00), 512).unwrap();
        assert!(!deleted.in_use);

        // Fixup corrompido → None.
        let mut corrupt = raw.clone();
        corrupt[510] = 0xAA;
        assert!(parse_mft_record(&corrupt, 512).is_none());
        // Assinatura errada → None.
        let mut baad = raw.clone();
        baad[0..4].copy_from_slice(b"BAAD");
        assert!(parse_mft_record(&baad, 512).is_none());

        // Dois $FILE_NAME: DOS 8.3 + Win32 → escolhe o Win32.
        let mut rec = record(
            1,
            0x01,
            &[
                resident_attr(0x30, &{
                    let mut v = file_name_attr(5, "DOCUME~1.TXT", false, 20);
                    v[65] = 2; // DOS
                    v
                }),
                resident_attr(0x30, &file_name_attr(5, "Documento Longo.txt", false, 20)),
                resident_attr(0x80, &vec![0u8; 20]),
            ],
        );
        let info = parse_mft_record(&rec, 512).unwrap();
        assert_eq!(info.name, "Documento Longo.txt");
        // Reaplica fixups para reutilizar a variável.
        rec[510..512].copy_from_slice(&[0x01, 0x00]);
        let _ = rec;
    }

    #[test]
    fn builds_tree_with_recursive_totals_types_and_skips_deleted() {
        let mut records: Vec<Option<RecordInfo>> = vec![None; 16];
        records[5] = Some(RecordInfo {
            parent_frn: 5,
            name: ".".into(),
            is_dir: true,
            in_use: true,
            size: 0,
            modified_ms: 0,
        });
        records[10] = Some(RecordInfo {
            parent_frn: 5,
            name: "Windows".into(),
            is_dir: true,
            in_use: true,
            size: 0,
            modified_ms: 0,
        });
        records[11] = Some(RecordInfo {
            parent_frn: 10,
            name: "pagefile.sys".into(),
            is_dir: false,
            in_use: true,
            size: 30,
            modified_ms: 0,
        });
        records[12] = Some(RecordInfo {
            parent_frn: 5,
            name: "doc.txt".into(),
            is_dir: false,
            in_use: true,
            size: 20,
            modified_ms: 0,
        });
        records[13] = Some(RecordInfo {
            parent_frn: 10,
            name: "video.mp4".into(),
            is_dir: false,
            in_use: true,
            size: 10,
            modified_ms: 0,
        });
        records[14] = Some(RecordInfo {
            parent_frn: 10,
            name: "apagado.tmp".into(),
            is_dir: false,
            in_use: false,
            size: 999,
            modified_ms: 0,
        });
        records[15] = Some(RecordInfo {
            parent_frn: 999,
            name: "orfao.bin".into(),
            is_dir: false,
            in_use: true,
            size: 5,
            modified_ms: 0,
        });

        let data = build_scan_data(&records, r"C:\").unwrap();
        assert_eq!(data.total_bytes, 60);
        assert_eq!(data.file_count, 3);
        assert_eq!(data.skipped, 1, "orfao fora da árvore da raiz");
        let item = |name: &str| {
            data.items
                .iter()
                .find(|i| i.path.ends_with(name))
                .unwrap()
        };
        assert_eq!(item("Windows").size_bytes, 40);
        assert_eq!(item("Windows").kind, ItemKind::Directory);
        assert_eq!(item("doc.txt").size_bytes, 20);
        assert_eq!(data.largest.len(), 3);
        assert_eq!(data.largest[0].size_bytes, 30);
        assert!(data.largest[0].path.ends_with("pagefile.sys"));
        let usage = |c: FileTypeCategory| data.by_type.iter().find(|u| u.category == c).cloned();
        assert_eq!(usage(FileTypeCategory::Video).unwrap().bytes, 10);
        assert_eq!(usage(FileTypeCategory::Document).unwrap().bytes, 20);
        assert_eq!(usage(FileTypeCategory::Executable).unwrap().bytes, 30);
        // Sem raiz válida → None.
        assert!(build_scan_data(&records[..5], r"C:\").is_none());
    }

    #[test]
    fn synthetic_volume_bytes_are_parsed_into_mft_runs_and_records() {
        // Monta um "volume" em memória: setor de arranque + registo 0 ($MFT
        // não residente a apontar para o cluster 4) + registos das entradas.
        let mut volume = vec![0u8; 4 * SECTOR]; // 4 clusters de 512 bytes
        volume[..512].copy_from_slice(&boot_sector(4));
        let mft_records = vec![
            record(
                1,
                0x01,
                &[nonresident_attr(0x80, &[0x11, 4, 4, 0x00], 4 * RECORD as u64)],
            ),
            vec![0u8; RECORD],
            vec![0u8; RECORD],
            vec![0u8; RECORD],
            vec![0u8; RECORD],
            dir_record(5, "."),
            file_record(5, "notas.txt", 20, 0x01),
            file_record(5, "foto.jpg", 10, 0x01),
        ];
        for (index, rec) in mft_records.iter().enumerate() {
            let start = 4 * SECTOR + index * RECORD;
            if volume.len() < start + RECORD {
                volume.resize(start + RECORD, 0);
            }
            volume[start..start + RECORD].copy_from_slice(rec);
        }
        let geo = parse_boot_sector(&volume[..512]).unwrap();
        let rec0 = &volume[4 * SECTOR..4 * SECTOR + RECORD as usize];
        let runs = mft_data_runs(rec0, geo.bytes_per_sector).unwrap();
        assert_eq!(runs, vec![DataRun { lcn: 4, clusters: 4 }]);
        let mut records: Vec<Option<RecordInfo>> = vec![None; 8];
        for index in 0..8usize {
            let start = 4 * SECTOR + index * RECORD;
            let raw = &volume[start..start + RECORD];
            records[index] = parse_mft_record(raw, geo.bytes_per_sector);
        }
        let data = build_scan_data(&records, r"C:\").unwrap();
        assert_eq!(data.total_bytes, 30);
        assert_eq!(data.file_count, 2);
        assert!(data.items.iter().any(|i| i.path == r"C:\notas.txt"));
        assert!(data.items.iter().any(|i| i.path == r"C:\foto.jpg"));
        assert_eq!(data.largest[0].path, r"C:\notas.txt");
    }

    #[test]
    fn non_volume_roots_never_attempt_raw_volume_access() {
        let dir = std::env::temp_dir().join(format!("cleanarator-mft-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let result = try_scan_volume(&dir, &|| false).unwrap();
        assert!(result.is_none());
        assert_eq!(device_path(PathBuf::from(r"c:\").as_path()).as_deref(), Some(r"\\.\C:"));
        assert_eq!(device_path(PathBuf::from(r"relative").as_path()).as_deref(), None);
        std::fs::remove_dir_all(dir).ok();
    }
}

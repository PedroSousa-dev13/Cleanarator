// M2.4 — Ícones dos programas.
//
// Extrai o ícone de `DisplayIcon` via `SHGetFileInfoW` + `GetIconInfo` +
// `GetDIBits`, converte para PNG (RGBA 8-bit, deflate STORE — sem crates
// novas) e devolve um data URL base64. Cache em
// `%LOCALAPPDATA%\Cleanarator\Icons\<hash>.png`. Sem ícone → `None` (a UI
// mostra a inicial do nome).

use crate::core::atomic_write::write_atomic;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

pub fn default_icons_dir() -> io::Result<PathBuf> {
    let local = std::env::var_os("LOCALAPPDATA")
        .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "LOCALAPPDATA missing"))?;
    Ok(PathBuf::from(local).join(r"Cleanarator\Icons"))
}

/// Chave de cache estável (FNV-1a 64-bit) do caminho normalizado.
pub fn icon_cache_key(source: &str) -> String {
    let lower = source.trim().replace('/', "\\").to_ascii_lowercase();
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for byte in lower.as_bytes() {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    format!("{hash:016x}")
}

pub fn icon_cache_path(dir: &Path, source: &str) -> PathBuf {
    dir.join(format!("{}.png", icon_cache_key(source)))
}

pub fn base64_encode(data: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(data.len().div_ceil(3) * 4);
    for chunk in data.chunks(3) {
        let b0 = chunk[0] as u32;
        let b1 = chunk.get(1).copied().unwrap_or(0) as u32;
        let b2 = chunk.get(2).copied().unwrap_or(0) as u32;
        let n = (b0 << 16) | (b1 << 8) | b2;
        out.push(TABLE[((n >> 18) & 63) as usize] as char);
        out.push(TABLE[((n >> 12) & 63) as usize] as char);
        if chunk.len() > 1 {
            out.push(TABLE[((n >> 6) & 63) as usize] as char);
        } else {
            out.push('=');
        }
        if chunk.len() > 2 {
            out.push(TABLE[(n & 63) as usize] as char);
        } else {
            out.push('=');
        }
    }
    out
}

pub fn crc32(data: &[u8]) -> u32 {
    let mut crc: u32 = 0xffff_ffff;
    for byte in data {
        crc ^= u32::from(*byte);
        for _ in 0..8 {
            let mask = (crc & 1).wrapping_neg();
            crc = (crc >> 1) ^ (0xedb8_8320 & mask);
        }
    }
    !crc
}

fn adler32(data: &[u8]) -> u32 {
    let mut a: u32 = 1;
    let mut b: u32 = 0;
    for byte in data {
        a = (a + u32::from(*byte)) % 65521;
        b = (b + a) % 65521;
    }
    (b << 16) | a
}

fn push_chunk(out: &mut Vec<u8>, kind: &[u8; 4], data: &[u8]) {
    out.extend_from_slice(&(data.len() as u32).to_be_bytes());
    let mut crc_input = Vec::with_capacity(4 + data.len());
    crc_input.extend_from_slice(kind);
    crc_input.extend_from_slice(data);
    out.extend_from_slice(&crc_input);
    out.extend_from_slice(&crc32(&crc_input).to_be_bytes());
}

/// Codifica uma imagem RGBA (8 bits/canal, linhas de cima para baixo) em PNG
/// válido. Usa blocos deflate STORE (não comprimidos) — suficiente para
/// ícones 32×32/48×48 e zero dependências.
pub fn encode_png_rgba(width: u32, height: u32, rgba: &[u8]) -> Vec<u8> {
    let w = width as usize;
    let h = height as usize;
    assert_eq!(rgba.len(), w * h * 4, "RGBA com tamanho inválido");
    let mut raw = Vec::with_capacity((w * 4 + 1) * h);
    for row in 0..h {
        raw.push(0); // filtro None
        let start = row * w * 4;
        raw.extend_from_slice(&rgba[start..start + w * 4]);
    }

    // zlib: cabeçalho + blocos STORE (≤65535 bytes) + adler32.
    let mut zlib = Vec::with_capacity(raw.len() + 64);
    zlib.push(0x78);
    zlib.push(0x01);
    let chunks: Vec<&[u8]> = raw.chunks(65_535).collect();
    for (index, chunk) in chunks.iter().enumerate() {
        let last = index + 1 == chunks.len();
        zlib.push(if last { 0x01 } else { 0x00 });
        let len = chunk.len() as u16;
        zlib.extend_from_slice(&len.to_le_bytes());
        zlib.extend_from_slice(&(!len).to_le_bytes());
        zlib.extend_from_slice(chunk);
    }
    zlib.extend_from_slice(&adler32(&raw).to_be_bytes());

    let mut png = Vec::new();
    png.extend_from_slice(&[137, 80, 78, 71, 13, 10, 26, 10]);
    let mut ihdr = Vec::with_capacity(13);
    ihdr.extend_from_slice(&width.to_be_bytes());
    ihdr.extend_from_slice(&height.to_be_bytes());
    ihdr.extend_from_slice(&[8, 6, 0, 0, 0]); // 8-bit RGBA, sem interlace
    push_chunk(&mut png, b"IHDR", &ihdr);
    push_chunk(&mut png, b"IDAT", &zlib);
    push_chunk(&mut png, b"IEND", &[]);
    png
}

/// Devolve o data URL PNG do ícone, usando/atualizando a cache em disco.
pub fn get_icon_data_url(source: &str) -> Option<String> {
    let source = source.trim();
    if source.is_empty() {
        return None;
    }
    let cache_dir = default_icons_dir().ok()?;
    get_icon_data_url_with_cache(source, &cache_dir)
}

pub fn get_icon_data_url_with_cache(source: &str, cache_dir: &Path) -> Option<String> {
    let source = source.trim();
    if source.is_empty() {
        return None;
    }
    let cache_file = icon_cache_path(cache_dir, source);
    if let Ok(meta) = crate::core::scan::plain_metadata(&cache_file) {
        if meta.is_file() && meta.len() > 8 {
            if let Ok(bytes) = fs::read(&cache_file) {
                if bytes.starts_with(&[137, 80, 78, 71]) {
                    return Some(format!("data:image/png;base64,{}", base64_encode(&bytes)));
                }
            }
        }
    }
    let png = extract_icon_png(source)?;
    let _ = write_atomic(&cache_file, &png);
    Some(format!("data:image/png;base64,{}", base64_encode(&png)))
}

#[cfg(windows)]
pub fn extract_icon_png(source_path: &str) -> Option<Vec<u8>> {
    use std::mem::size_of;
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::Graphics::Gdi::{
        BITMAP, BITMAPINFO, BITMAPINFOHEADER, BI_RGB, DIB_RGB_COLORS, DeleteObject, GetDC,
        GetDIBits, GetObjectW, ReleaseDC,
    };
    use windows_sys::Win32::UI::Shell::{
        SHFILEINFOW, SHGFI_ICON, SHGFI_LARGEICON, SHGetFileInfoW,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::{DestroyIcon, GetIconInfo, ICONINFO};

    let wide: Vec<u16> = std::ffi::OsStr::new(source_path)
        .encode_wide()
        .chain(Some(0))
        .collect();
    let mut shfi = SHFILEINFOW::default();
    // SAFETY: `wide` é UTF-16 terminado em NUL e `shfi` tem o tamanho correto.
    let ok = unsafe {
        SHGetFileInfoW(
            wide.as_ptr(),
            0,
            &mut shfi,
            size_of::<SHFILEINFOW>() as u32,
            SHGFI_ICON | SHGFI_LARGEICON,
        )
    };
    if ok == 0 || shfi.hIcon.is_null() {
        return None;
    }
    let hicon = shfi.hIcon;

    let mut info = ICONINFO::default();
    // SAFETY: `hicon` válido; `info` tem tamanho correto.
    let info_ok = unsafe { GetIconInfo(hicon, &mut info) } != 0;
    if !info_ok || info.hbmColor.is_null() {
        if info_ok {
            // SAFETY: bitmaps obtidos por GetIconInfo devem ser libertados.
            unsafe {
                if !info.hbmMask.is_null() {
                    DeleteObject(info.hbmMask);
                }
                if !info.hbmColor.is_null() {
                    DeleteObject(info.hbmColor);
                }
            }
        }
        // SAFETY: ícone obtido por SHGetFileInfoW.
        unsafe {
            DestroyIcon(hicon);
        }
        return None;
    }

    let result = (|| -> Option<Vec<u8>> {
        let mut bmp = BITMAP::default();
        // SAFETY: `bmp` tem o tamanho certo para GetObjectW.
        let got = unsafe {
            GetObjectW(
                info.hbmColor,
                size_of::<BITMAP>() as i32,
                &mut bmp as *mut _ as *mut core::ffi::c_void,
            )
        };
        if got == 0 || bmp.bmWidth <= 0 || bmp.bmHeight <= 0 {
            return None;
        }
        let width = bmp.bmWidth;
        let height = bmp.bmHeight;
        // SAFETY: GetDC(NULL) devolve o DC do ecrã; libertado com ReleaseDC.
        let hdc = unsafe { GetDC(std::ptr::null_mut()) };
        if hdc.is_null() {
            return None;
        }
        let mut bmi = BITMAPINFO::default();
        bmi.bmiHeader = BITMAPINFOHEADER {
            biSize: size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: width,
            biHeight: -height, // top-down
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB,
            biSizeImage: 0,
            biXPelsPerMeter: 0,
            biYPelsPerMeter: 0,
            biClrUsed: 0,
            biClrImportant: 0,
        };
        let mut pixels = vec![0u8; (width as usize) * (height as usize) * 4];
        // SAFETY: buffers com o tamanho pedido; `bmi` descreve o formato BGRA.
        let lines = unsafe {
            GetDIBits(
                hdc,
                info.hbmColor,
                0,
                height as u32,
                pixels.as_mut_ptr() as *mut core::ffi::c_void,
                &mut bmi,
                DIB_RGB_COLORS,
            )
        };
        // SAFETY: DC obtido por GetDC.
        unsafe {
            ReleaseDC(std::ptr::null_mut(), hdc);
        }
        if lines == 0 {
            return None;
        }
        // BGRA → RGBA; se o ícone não trouxer alfa (tudo 0), torna opaco.
        let mut has_alpha = false;
        for px in pixels.chunks_exact_mut(4) {
            px.swap(0, 2);
            if px[3] != 0 {
                has_alpha = true;
            }
        }
        if !has_alpha {
            for px in pixels.chunks_exact_mut(4) {
                px[3] = 255;
            }
        }
        Some(encode_png_rgba(width as u32, height as u32, &pixels))
    })();

    // SAFETY: recursos obtidos por GetIconInfo/SHGetFileInfoW.
    unsafe {
        if !info.hbmMask.is_null() {
            DeleteObject(info.hbmMask);
        }
        if !info.hbmColor.is_null() {
            DeleteObject(info.hbmColor);
        }
        DestroyIcon(hicon);
    }
    result
}

#[cfg(not(windows))]
pub fn extract_icon_png(_source_path: &str) -> Option<Vec<u8>> {
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn tmp(name: &str) -> PathBuf {
        let n = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let dir = std::env::temp_dir().join(format!(
            "cleanarator-icons-{name}-{}-{n}",
            std::process::id()
        ));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn base64_matches_rfc4648_vectors() {
        assert_eq!(base64_encode(b""), "");
        assert_eq!(base64_encode(b"f"), "Zg==");
        assert_eq!(base64_encode(b"fo"), "Zm8=");
        assert_eq!(base64_encode(b"foo"), "Zm9v");
        assert_eq!(base64_encode(b"foobar"), "Zm9vYmFy");
    }

    #[test]
    fn png_encoder_produces_valid_structure_and_crcs() {
        // 2×1: pixel vermelho opaco, pixel azul semi-transparente.
        let rgba = [255, 0, 0, 255, 0, 0, 255, 128];
        let png = encode_png_rgba(2, 1, &rgba);
        assert_eq!(&png[..8], &[137, 80, 78, 71, 13, 10, 26, 10]);
        // IHDR
        assert_eq!(&png[12..16], b"IHDR");
        assert_eq!(u32::from_be_bytes(png[16..20].try_into().unwrap()), 2);
        assert_eq!(u32::from_be_bytes(png[20..24].try_into().unwrap()), 1);
        assert_eq!(&png[24..29], &[8, 6, 0, 0, 0]);
        // Verifica CRC de cada chunk percorrendo o ficheiro.
        let mut offset = 8usize;
        let mut seen = Vec::new();
        while offset + 12 <= png.len() {
            let len = u32::from_be_bytes(png[offset..offset + 4].try_into().unwrap()) as usize;
            let kind = &png[offset + 4..offset + 8];
            let data_end = offset + 8 + len;
            let crc_stored = u32::from_be_bytes(png[data_end..data_end + 4].try_into().unwrap());
            let crc_calc = crc32(&png[offset + 4..data_end]);
            assert_eq!(crc_stored, crc_calc, "CRC inválido em {:?}", String::from_utf8_lossy(kind));
            seen.push(String::from_utf8_lossy(kind).into_owned());
            offset = data_end + 4;
        }
        assert_eq!(seen, ["IHDR", "IDAT", "IEND"]);
        assert_eq!(offset, png.len());
        // IDAT começa com cabeçalho zlib e termina com adler32 do raw.
        let idat_offset = 8 + 25;
        assert_eq!(png[idat_offset + 4..idat_offset + 8], *b"IDAT");
        assert_eq!(&png[idat_offset + 8..idat_offset + 10], &[0x78, 0x01]);
    }

    #[test]
    fn cache_key_is_stable_and_case_insensitive() {
        assert_eq!(
            icon_cache_key(r"C:\Program Files\App\app.exe"),
            icon_cache_key(r"c:/program files/app/APP.EXE")
        );
        assert_ne!(
            icon_cache_key(r"C:\Program Files\App\app.exe"),
            icon_cache_key(r"C:\Program Files\App2\app.exe")
        );
    }

    #[test]
    fn cache_reuses_existing_png_without_extracting_again() {
        let dir = tmp("cache");
        let source = r"C:\nao\existe\app.exe";
        // Sem ficheiro de origem não há extração → None.
        assert!(get_icon_data_url_with_cache(source, &dir).is_none());
        // Coloca um PNG válido na cache: é servido diretamente.
        let png = encode_png_rgba(1, 1, &[1, 2, 3, 255]);
        let cache_file = icon_cache_path(&dir, source);
        fs::write(&cache_file, &png).unwrap();
        let url = get_icon_data_url_with_cache(source, &dir).expect("cache usada");
        assert!(url.starts_with("data:image/png;base64,"));
        assert_eq!(url.strip_prefix("data:image/png;base64,").unwrap(), base64_encode(&png));
        fs::remove_dir_all(&dir).ok();
    }

    #[cfg(windows)]
    #[test]
    fn extracts_png_from_system_executable_and_caches_it() {
        let source = r"C:\Windows\System32\notepad.exe";
        if !Path::new(source).exists() {
            return;
        }
        let png = extract_icon_png(source).expect("ícone do notepad.exe");
        assert_eq!(&png[..8], &[137, 80, 78, 71, 13, 10, 26, 10]);
        let width = u32::from_be_bytes(png[16..20].try_into().unwrap());
        let height = u32::from_be_bytes(png[20..24].try_into().unwrap());
        assert!(width >= 16 && height >= 16 && width <= 256, "{width}x{height}");

        let dir = tmp("extract");
        let url = get_icon_data_url_with_cache(source, &dir).expect("data url");
        assert!(url.starts_with("data:image/png;base64,"));
        let cached = icon_cache_path(&dir, source);
        assert!(cached.exists(), "ícone guardado em cache");
        let cached_bytes = fs::read(&cached).unwrap();
        assert_eq!(&cached_bytes[..8], &png[..8]);
        // Segunda chamada lê da cache e devolve o mesmo URL.
        assert_eq!(get_icon_data_url_with_cache(source, &dir).as_deref(), Some(url.as_str()));
        fs::remove_dir_all(&dir).ok();
    }
}

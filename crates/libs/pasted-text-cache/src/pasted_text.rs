use std::path::{Path, PathBuf};

#[cfg(not(target_arch = "wasm32"))]
use std::io::Write as _;
#[cfg(not(target_arch = "wasm32"))]
use std::time::{SystemTime, UNIX_EPOCH};

pub const PASTED_TEXT_FILE_REFERENCE_THRESHOLD_CHARS: usize = 500;

#[cfg(not(target_arch = "wasm32"))]
const PASTED_TEXT_CACHE_DIR_NAME: &str = "vibewindow-pasted-text-cache";
#[cfg(not(target_arch = "wasm32"))]
const PASTED_TEXT_FILE_PREFIX: &str = "vibewindow-paste-";
#[cfg(not(target_arch = "wasm32"))]
const PASTED_TEXT_FILE_SUFFIX: &str = ".txt";
#[cfg(not(target_arch = "wasm32"))]
const PASTED_TEXT_CACHE_MAX_FILES: usize = 64;

fn exceeds_threshold(text: &str) -> bool {
    text.len() > PASTED_TEXT_FILE_REFERENCE_THRESHOLD_CHARS
        && text.chars().nth(PASTED_TEXT_FILE_REFERENCE_THRESHOLD_CHARS).is_some()
}

pub fn cache_large_pasted_text(text: &str) -> std::io::Result<Option<PathBuf>> {
    if !exceeds_threshold(text) {
        return Ok(None);
    }

    #[cfg(not(target_arch = "wasm32"))]
    {
        cache_large_pasted_text_in(&default_cache_dir(), text, PASTED_TEXT_CACHE_MAX_FILES)
    }

    #[cfg(target_arch = "wasm32")]
    {
        Ok(None)
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn default_cache_dir() -> PathBuf {
    std::env::temp_dir().join(PASTED_TEXT_CACHE_DIR_NAME)
}

#[cfg(not(target_arch = "wasm32"))]
fn ensure_cache_dir(cache_dir: &Path) -> std::io::Result<()> {
    match std::fs::symlink_metadata(cache_dir) {
        Ok(meta) => {
            if meta.file_type().is_symlink() || !meta.is_dir() {
                return Err(std::io::Error::new(
                    std::io::ErrorKind::PermissionDenied,
                    "pasted text cache path is not a regular directory",
                ));
            }
            return Ok(());
        }
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
        Err(error) => return Err(error),
    }

    let mut builder = std::fs::DirBuilder::new();
    builder.recursive(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::DirBuilderExt as _;
        builder.mode(0o700);
    }
    match builder.create(cache_dir) {
        Ok(()) => Ok(()),
        Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {
            let meta = std::fs::symlink_metadata(cache_dir)?;
            if meta.file_type().is_symlink() || !meta.is_dir() {
                return Err(std::io::Error::new(
                    std::io::ErrorKind::PermissionDenied,
                    "pasted text cache path is not a regular directory",
                ));
            }
            Ok(())
        }
        Err(error) => Err(error),
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn cache_large_pasted_text_in(
    cache_dir: &Path,
    text: &str,
    max_files: usize,
) -> std::io::Result<Option<PathBuf>> {
    if !exceeds_threshold(text) {
        return Ok(None);
    }

    ensure_cache_dir(cache_dir)?;
    let digest = sha256_hex(text.as_bytes());
    let target =
        cache_dir.join(format!("{PASTED_TEXT_FILE_PREFIX}{digest}{PASTED_TEXT_FILE_SUFFIX}"));

    if let Ok(meta) = std::fs::symlink_metadata(&target)
        && !meta.file_type().is_symlink()
        && meta.is_file()
        && meta.len() == text.len() as u64
    {
        touch_modified_time(&target);
        return Ok(Some(target));
    }

    let mut file = tempfile::Builder::new()
        .prefix(".vibewindow-paste-")
        .suffix(".tmp")
        .tempfile_in(cache_dir)?;
    file.write_all(text.as_bytes())?;
    file.flush()?;
    if let Err(error) = file.persist(&target) {
        if let Ok(meta) = std::fs::symlink_metadata(&target)
            && !meta.file_type().is_symlink()
            && meta.is_file()
            && meta.len() == text.len() as u64
        {
            touch_modified_time(&target);
            return Ok(Some(target));
        }
        return Err(error.error);
    }

    prune_old_cache_files(cache_dir, &target, max_files);
    Ok(Some(target))
}

#[cfg(not(target_arch = "wasm32"))]
fn touch_modified_time(path: &Path) {
    if let Ok(file) = std::fs::OpenOptions::new().write(true).open(path) {
        let _ = file.set_modified(SystemTime::now());
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn prune_old_cache_files(cache_dir: &Path, keep_path: &Path, max_files: usize) {
    if max_files == 0 {
        return;
    }
    let Ok(entries) = std::fs::read_dir(cache_dir) else {
        return;
    };
    let mut others: Vec<(SystemTime, PathBuf)> = Vec::new();
    let mut total_count = 0usize;
    for entry in entries.flatten() {
        let name = entry.file_name();
        let name = name.to_string_lossy();
        if !name.starts_with(PASTED_TEXT_FILE_PREFIX) || !name.ends_with(PASTED_TEXT_FILE_SUFFIX) {
            continue;
        }
        let path = entry.path();
        total_count += 1;
        if path == keep_path {
            continue;
        }
        let modified = entry.metadata().and_then(|meta| meta.modified()).unwrap_or(UNIX_EPOCH);
        others.push((modified, path));
    }
    if total_count <= max_files {
        return;
    }
    let to_remove = total_count - max_files;
    others.sort_by(|left, right| left.0.cmp(&right.0).then_with(|| left.1.cmp(&right.1)));
    for (_, path) in others.into_iter().take(to_remove) {
        let _ = std::fs::remove_file(path);
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn sha256_hex(data: &[u8]) -> String {
    const K: [u32; 64] = [
        0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4,
        0xab1c5ed5, 0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe,
        0x9bdc06a7, 0xc19bf174, 0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f,
        0x4a7484aa, 0x5cb0a9dc, 0x76f988da, 0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7,
        0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967, 0x27b70a85, 0x2e1b2138, 0x4d2c6dfc,
        0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85, 0xa2bfe8a1, 0xa81a664b,
        0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070, 0x19a4c116,
        0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
        0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7,
        0xc67178f2,
    ];

    let mut h: [u32; 8] = [
        0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab,
        0x5be0cd19,
    ];

    let compress = |state: &mut [u32; 8], block: &[u8; 64]| {
        let mut w = [0u32; 64];
        for (index, chunk) in block.chunks_exact(4).enumerate() {
            w[index] = u32::from_be_bytes([chunk[0], chunk[1], chunk[2], chunk[3]]);
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16].wrapping_add(s0).wrapping_add(w[i - 7]).wrapping_add(s1);
        }
        let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut hh] = *state;
        for i in 0..64 {
            let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let ch = (e & f) ^ ((!e) & g);
            let temp1 = hh.wrapping_add(s1).wrapping_add(ch).wrapping_add(K[i]).wrapping_add(w[i]);
            let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let maj = (a & b) ^ (a & c) ^ (b & c);
            let temp2 = s0.wrapping_add(maj);

            hh = g;
            g = f;
            f = e;
            e = d.wrapping_add(temp1);
            d = c;
            c = b;
            b = a;
            a = temp1.wrapping_add(temp2);
        }
        state[0] = state[0].wrapping_add(a);
        state[1] = state[1].wrapping_add(b);
        state[2] = state[2].wrapping_add(c);
        state[3] = state[3].wrapping_add(d);
        state[4] = state[4].wrapping_add(e);
        state[5] = state[5].wrapping_add(f);
        state[6] = state[6].wrapping_add(g);
        state[7] = state[7].wrapping_add(hh);
    };

    let mut chunks = data.chunks_exact(64);
    for chunk in &mut chunks {
        let block: &[u8; 64] = chunk.try_into().expect("64-byte SHA-256 block");
        compress(&mut h, block);
    }

    let rem = chunks.remainder();
    let bit_len = (data.len() as u64).wrapping_mul(8);
    let mut pad = [0u8; 128];
    pad[..rem.len()].copy_from_slice(rem);
    pad[rem.len()] = 0x80;
    let total_len = if rem.len() < 56 { 64 } else { 128 };
    pad[total_len - 8..total_len].copy_from_slice(&bit_len.to_be_bytes());
    for block_slice in pad[..total_len].chunks_exact(64) {
        let block: &[u8; 64] = block_slice.try_into().expect("64-byte padded SHA-256 block");
        compress(&mut h, block);
    }

    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut out = String::with_capacity(64);
    for word in h {
        for byte in word.to_be_bytes() {
            out.push(HEX[(byte >> 4) as usize] as char);
            out.push(HEX[(byte & 0x0f) as usize] as char);
        }
    }
    out
}

pub fn document_reference(path: &Path) -> String {
    format!("[DOCUMENT:{}]", path.display())
}

#[cfg(test)]
#[path = "pasted_text_tests.rs"]
mod tests;

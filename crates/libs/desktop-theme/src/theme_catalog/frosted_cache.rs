use std::path::{Path, PathBuf};

use anyhow::Result;
use iced::widget::image;

pub const FROSTED_CACHE_DIR_NAME: &str = ".frosted_cache";
pub const FROSTED_CACHE_MAX_MEMORY_ENTRIES: usize = 16;
pub const FROSTED_MAX_LONG_EDGE_PX: u32 = 640;

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct FrostedCacheKey {
    pub source_path: PathBuf,
    pub blur_radius: u8,
    pub is_dark: bool,
}

#[derive(Debug, Clone)]
pub struct FrostedWallpaperResult {
    pub cache_path: PathBuf,
    pub handle: image::Handle,
}

#[cfg(not(target_arch = "wasm32"))]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
struct SourceFingerprint {
    file_len: u64,
    mtime_secs: u64,
    mtime_nanos: u32,
}

#[cfg(not(target_arch = "wasm32"))]
#[derive(Debug, Clone)]
struct CachedFrostedEntry {
    fingerprint: SourceFingerprint,
    cache_path: PathBuf,
    handle: image::Handle,
}

#[cfg(not(target_arch = "wasm32"))]
struct BoundedFrostedCache {
    entries: std::collections::HashMap<FrostedCacheKey, CachedFrostedEntry>,
    order: std::collections::VecDeque<FrostedCacheKey>,
    max_entries: usize,
}

#[cfg(not(target_arch = "wasm32"))]
impl BoundedFrostedCache {
    fn new(max_entries: usize) -> Self {
        Self {
            entries: std::collections::HashMap::with_capacity(max_entries),
            order: std::collections::VecDeque::with_capacity(max_entries),
            max_entries,
        }
    }

    fn touch(&mut self, key: &FrostedCacheKey) {
        if let Some(pos) = self.order.iter().position(|existing| existing == key) {
            self.order.remove(pos);
        }
        self.order.push_back(key.clone());
    }

    fn get(&mut self, key: &FrostedCacheKey) -> Option<CachedFrostedEntry> {
        let entry = self.entries.get(key).cloned()?;
        self.touch(key);
        Some(entry)
    }

    fn insert(&mut self, key: FrostedCacheKey, entry: CachedFrostedEntry) {
        if self.entries.contains_key(&key) {
            self.entries.insert(key.clone(), entry);
            self.touch(&key);
            return;
        }
        while self.entries.len() >= self.max_entries {
            if let Some(oldest) = self.order.pop_front() {
                self.entries.remove(&oldest);
            } else {
                self.entries.clear();
                break;
            }
        }
        self.order.push_back(key.clone());
        self.entries.insert(key, entry);
    }

    fn len(&self) -> usize {
        self.entries.len()
    }

    fn clear(&mut self) {
        self.entries.clear();
        self.order.clear();
    }
}

#[cfg(not(target_arch = "wasm32"))]
static FROSTED_MEMORY_CACHE: once_cell::sync::Lazy<parking_lot::Mutex<BoundedFrostedCache>> =
    once_cell::sync::Lazy::new(|| {
        parking_lot::Mutex::new(BoundedFrostedCache::new(FROSTED_CACHE_MAX_MEMORY_ENTRIES))
    });

pub fn frosted_cache_dir(themes_root: impl AsRef<Path>) -> PathBuf {
    themes_root.as_ref().join(FROSTED_CACHE_DIR_NAME)
}

pub fn lookup_cached_frosted_handle(key: &FrostedCacheKey) -> Option<image::Handle> {
    #[cfg(target_arch = "wasm32")]
    {
        let _ = key;
        None
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        FROSTED_MEMORY_CACHE.lock().get(key).map(|entry| entry.handle)
    }
}

pub fn cached_frosted_handle_count() -> usize {
    #[cfg(target_arch = "wasm32")]
    {
        0
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        FROSTED_MEMORY_CACHE.lock().len()
    }
}

pub fn clear_frosted_memory_cache() {
    #[cfg(not(target_arch = "wasm32"))]
    {
        FROSTED_MEMORY_CACHE.lock().clear();
    }
}

#[cfg(target_arch = "wasm32")]
pub fn prepare_frosted_wallpaper(
    _cache_root: &Path,
    _key: &FrostedCacheKey,
) -> Result<FrostedWallpaperResult> {
    anyhow::bail!("frosted wallpaper disk cache is unavailable on wasm32")
}

#[cfg(target_arch = "wasm32")]
pub fn prune_frosted_cache_dir(_cache_root: &Path, _max_entries: usize) -> Result<usize> {
    Ok(0)
}

#[cfg(not(target_arch = "wasm32"))]
pub fn prepare_frosted_wallpaper(
    cache_root: &Path,
    key: &FrostedCacheKey,
) -> Result<FrostedWallpaperResult> {
    use anyhow::Context as _;
    use std::fs;
    use std::sync::atomic::{AtomicU64, Ordering};

    static TEMP_FILE_COUNTER: AtomicU64 = AtomicU64::new(0);

    let fingerprint = read_source_fingerprint(&key.source_path)?;
    let cache_path = cache_file_path(cache_root, key, fingerprint);

    if let Some(cached) = FROSTED_MEMORY_CACHE.lock().get(key)
        && cached.fingerprint == fingerprint
        && cached.cache_path == cache_path
        && cache_path.is_file()
    {
        return Ok(FrostedWallpaperResult { cache_path: cached.cache_path, handle: cached.handle });
    }

    if cache_path.is_file() {
        let handle = image::Handle::from_path(cache_path.clone());
        FROSTED_MEMORY_CACHE.lock().insert(
            key.clone(),
            CachedFrostedEntry {
                fingerprint,
                cache_path: cache_path.clone(),
                handle: handle.clone(),
            },
        );
        return Ok(FrostedWallpaperResult { cache_path, handle });
    }

    let decoded = ::image::open(&key.source_path).with_context(|| {
        format!("failed to decode wallpaper image {}", key.source_path.display())
    })?;
    let rgba = decoded.to_rgba8();
    let (orig_w, orig_h) = rgba.dimensions();
    let long_edge = orig_w.max(orig_h).max(1);
    let (resized, scale) = if long_edge > FROSTED_MAX_LONG_EDGE_PX {
        let scale = FROSTED_MAX_LONG_EDGE_PX as f32 / long_edge as f32;
        let new_w = ((orig_w as f32 * scale).round() as u32).max(1);
        let new_h = ((orig_h as f32 * scale).round() as u32).max(1);
        (
            ::image::imageops::resize(&rgba, new_w, new_h, ::image::imageops::FilterType::Triangle),
            scale,
        )
    } else {
        (rgba, 1.0)
    };

    let mut processed = if key.blur_radius == 0 {
        resized
    } else {
        let sigma = (f32::from(key.blur_radius) * scale * 0.65).clamp(0.8, 32.0);
        ::image::imageops::blur(&resized, sigma)
    };
    apply_atmosphere_grade(&mut processed, key.is_dark);

    fs::create_dir_all(cache_root).with_context(|| {
        format!("failed to create frosted cache directory {}", cache_root.display())
    })?;

    let seq = TEMP_FILE_COUNTER.fetch_add(1, Ordering::Relaxed);
    let tmp_path = cache_root.join(format!(".frosted_{}_{seq}.tmp", std::process::id()));
    let write_res = processed
        .save_with_format(&tmp_path, ::image::ImageFormat::Png)
        .with_context(|| format!("failed to encode frosted wallpaper {}", tmp_path.display()));
    if let Err(err) = write_res {
        let _ = fs::remove_file(&tmp_path);
        return Err(err);
    }

    if let Err(err) = atomic_replace(&tmp_path, &cache_path) {
        let _ = fs::remove_file(&tmp_path);
        return Err(err);
    }

    let handle = image::Handle::from_path(cache_path.clone());
    FROSTED_MEMORY_CACHE.lock().insert(
        key.clone(),
        CachedFrostedEntry { fingerprint, cache_path: cache_path.clone(), handle: handle.clone() },
    );
    Ok(FrostedWallpaperResult { cache_path, handle })
}

#[cfg(not(target_arch = "wasm32"))]
pub fn prune_frosted_cache_dir(cache_root: &Path, max_entries: usize) -> Result<usize> {
    use anyhow::Context as _;
    use std::fs;
    use std::time::SystemTime;

    if !cache_root.exists() {
        return Ok(0);
    }

    let mut files: Vec<(PathBuf, SystemTime)> = Vec::new();
    let entries = fs::read_dir(cache_root).with_context(|| {
        format!("failed to read frosted cache directory {}", cache_root.display())
    })?;
    for entry in entries {
        let entry = entry.with_context(|| {
            format!("failed to read entry in frosted cache directory {}", cache_root.display())
        })?;
        let path = entry.path();
        let Ok(meta) = entry.metadata() else {
            continue;
        };
        if !meta.is_file() {
            continue;
        }
        let is_png = path.extension().and_then(|ext| ext.to_str()).is_some_and(|ext| ext == "png");
        if !is_png {
            continue;
        }
        let modified = meta.modified().unwrap_or(SystemTime::UNIX_EPOCH);
        files.push((path, modified));
    }

    if files.len() <= max_entries {
        return Ok(0);
    }

    files.sort_by(|(path_a, time_a), (path_b, time_b)| time_a.cmp(time_b).then(path_a.cmp(path_b)));
    let remove_count = files.len() - max_entries;
    let mut removed = 0usize;
    for (path, _) in files.into_iter().take(remove_count) {
        if fs::remove_file(&path).is_ok() {
            removed += 1;
        }
    }
    Ok(removed)
}

#[cfg(not(target_arch = "wasm32"))]
fn read_source_fingerprint(path: &Path) -> Result<SourceFingerprint> {
    use anyhow::Context as _;
    use std::time::UNIX_EPOCH;

    let meta = std::fs::metadata(path)
        .with_context(|| format!("failed to read wallpaper metadata {}", path.display()))?;
    if !meta.is_file() {
        anyhow::bail!("wallpaper path is not a file: {}", path.display());
    }
    let (mtime_secs, mtime_nanos) = meta
        .modified()
        .ok()
        .and_then(|time| time.duration_since(UNIX_EPOCH).ok())
        .map(|duration| (duration.as_secs(), duration.subsec_nanos()))
        .unwrap_or((0, 0));

    Ok(SourceFingerprint { file_len: meta.len(), mtime_secs, mtime_nanos })
}

#[cfg(not(target_arch = "wasm32"))]
fn cache_file_path(
    cache_root: &Path,
    key: &FrostedCacheKey,
    fingerprint: SourceFingerprint,
) -> PathBuf {
    use sha2::{Digest, Sha256};
    use std::fmt::Write as _;

    let mut hasher = Sha256::new();
    hasher.update(key.source_path.to_string_lossy().as_bytes());
    hasher.update(fingerprint.file_len.to_le_bytes());
    hasher.update(fingerprint.mtime_secs.to_le_bytes());
    hasher.update(fingerprint.mtime_nanos.to_le_bytes());
    hasher.update([key.blur_radius, u8::from(key.is_dark)]);

    let digest = hasher.finalize();
    let mut hash_prefix = String::with_capacity(24);
    for byte in &digest[..12] {
        let _ = write!(&mut hash_prefix, "{byte:02x}");
    }
    let mode = if key.is_dark { "dark" } else { "light" };
    cache_root.join(format!("{hash_prefix}_r{}_{mode}.png", key.blur_radius))
}

#[cfg(not(target_arch = "wasm32"))]
fn apply_atmosphere_grade(img: &mut ::image::RgbaImage, is_dark: bool) {
    for pixel in img.pixels_mut() {
        let r = f32::from(pixel[0]) / 255.0;
        let g = f32::from(pixel[1]) / 255.0;
        let b = f32::from(pixel[2]) / 255.0;
        let luma = 0.2126 * r + 0.7152 * g + 0.0722 * b;

        let (nr, ng, nb) = if is_dark {
            let sat = 1.12_f32;
            let exposure = 0.84_f32;
            (
                ((luma + (r - luma) * sat) * exposure).clamp(0.0, 1.0),
                ((luma + (g - luma) * sat) * exposure).clamp(0.0, 1.0),
                ((luma + (b - luma) * sat) * exposure).clamp(0.0, 1.0),
            )
        } else {
            let sat = 1.04_f32;
            let lift = 0.14_f32;
            let sr = (luma + (r - luma) * sat).clamp(0.0, 1.0);
            let sg = (luma + (g - luma) * sat).clamp(0.0, 1.0);
            let sb = (luma + (b - luma) * sat).clamp(0.0, 1.0);
            (sr + (1.0 - sr) * lift, sg + (1.0 - sg) * lift, sb + (1.0 - sb) * lift)
        };

        pixel[0] = (nr * 255.0).round() as u8;
        pixel[1] = (ng * 255.0).round() as u8;
        pixel[2] = (nb * 255.0).round() as u8;
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn atomic_replace(tmp_path: &Path, dest_path: &Path) -> Result<()> {
    use anyhow::Context as _;
    use std::fs;

    match fs::rename(tmp_path, dest_path) {
        Ok(()) => Ok(()),
        Err(first_err) => {
            if dest_path.exists() {
                let _ = fs::remove_file(dest_path);
                fs::rename(tmp_path, dest_path).with_context(|| {
                    format!(
                        "failed to finalize frosted cache {} -> {}",
                        tmp_path.display(),
                        dest_path.display()
                    )
                })
            } else {
                Err(first_err).with_context(|| {
                    format!(
                        "failed to finalize frosted cache {} -> {}",
                        tmp_path.display(),
                        dest_path.display()
                    )
                })
            }
        }
    }
}

#[cfg(all(test, not(target_arch = "wasm32")))]
static FROSTED_CACHE_TEST_LOCK: once_cell::sync::Lazy<parking_lot::Mutex<()>> =
    once_cell::sync::Lazy::new(|| parking_lot::Mutex::new(()));

#[cfg(test)]
#[path = "frosted_cache_tests.rs"]
mod frosted_cache_tests;

#[cfg(test)]
#[path = "frosted_cache_perf_tests.rs"]
mod frosted_cache_perf_tests;

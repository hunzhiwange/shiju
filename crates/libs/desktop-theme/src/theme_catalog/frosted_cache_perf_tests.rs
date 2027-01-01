use super::{FROSTED_CACHE_MAX_MEMORY_ENTRIES, FROSTED_MAX_LONG_EDGE_PX};

#[test]
fn frosted_cache_perf_budget_constants_stay_within_envelope() {
    assert!(
        FROSTED_MAX_LONG_EDGE_PX <= 640,
        "frosted wallpaper long-edge budget exceeded 640px: {FROSTED_MAX_LONG_EDGE_PX}"
    );
    assert!(
        FROSTED_CACHE_MAX_MEMORY_ENTRIES <= 16,
        "frosted wallpaper memory LRU budget exceeded 16 entries: {FROSTED_CACHE_MAX_MEMORY_ENTRIES}"
    );
}

#[cfg(not(target_arch = "wasm32"))]
mod native_perf_tests {
    use std::fs;
    use std::path::Path;

    use super::super::{
        FROSTED_CACHE_MAX_MEMORY_ENTRIES, FROSTED_CACHE_TEST_LOCK, FROSTED_MAX_LONG_EDGE_PX,
        FrostedCacheKey, cached_frosted_handle_count, clear_frosted_memory_cache,
        lookup_cached_frosted_handle, prepare_frosted_wallpaper, prune_frosted_cache_dir,
    };

    struct CacheTestGuard {
        _lock: parking_lot::MutexGuard<'static, ()>,
    }

    impl CacheTestGuard {
        fn acquire() -> Self {
            let lock = FROSTED_CACHE_TEST_LOCK.lock();
            clear_frosted_memory_cache();
            Self { _lock: lock }
        }
    }

    impl Drop for CacheTestGuard {
        fn drop(&mut self) {
            clear_frosted_memory_cache();
        }
    }

    fn write_test_wallpaper_png(path: &Path, width: u32, height: u32, seed: u8) {
        let img = ::image::RgbaImage::from_fn(width, height, |x, y| {
            let r = ((x.wrapping_mul(3) + u32::from(seed) * 11) % 256) as u8;
            let g = ((y.wrapping_mul(5) + u32::from(seed) * 17) % 256) as u8;
            let b = ((x ^ y).wrapping_add(u32::from(seed) * 29) % 256) as u8;
            ::image::Rgba([r, g, b, 255])
        });
        img.save_with_format(path, ::image::ImageFormat::Png).expect("write test wallpaper png");
    }

    #[test]
    fn frosted_cache_perf_downsamples_1920x1200_and_portrait_to_640px_long_edge() {
        let _guard = CacheTestGuard::acquire();
        let temp = tempfile::tempdir().expect("tempdir");
        let cache_root = temp.path().join(".frosted_cache");

        // Landscape 1920x1200 must scale proportionally to 640x400.
        let landscape = temp.path().join("wallpaper_1920x1200.png");
        write_test_wallpaper_png(&landscape, 1920, 1200, 1);
        let landscape_key =
            FrostedCacheKey { source_path: landscape, blur_radius: 24, is_dark: true };
        let landscape_res =
            prepare_frosted_wallpaper(&cache_root, &landscape_key).expect("prepare 1920x1200");
        assert!(landscape_res.cache_path.is_file());

        let decoded_landscape =
            ::image::open(&landscape_res.cache_path).expect("decode cached landscape").to_rgba8();
        let (lw, lh) = decoded_landscape.dimensions();
        assert_eq!((lw, lh), (640, 400));
        assert!(lw.max(lh) <= FROSTED_MAX_LONG_EDGE_PX);

        // Portrait 1200x1920 must scale proportionally to 400x640.
        let portrait = temp.path().join("wallpaper_1200x1920.png");
        write_test_wallpaper_png(&portrait, 1200, 1920, 2);
        let portrait_key =
            FrostedCacheKey { source_path: portrait, blur_radius: 20, is_dark: false };
        let portrait_res =
            prepare_frosted_wallpaper(&cache_root, &portrait_key).expect("prepare 1200x1920");
        assert!(portrait_res.cache_path.is_file());

        let decoded_portrait =
            ::image::open(&portrait_res.cache_path).expect("decode cached portrait").to_rgba8();
        let (pw, ph) = decoded_portrait.dimensions();
        assert_eq!((pw, ph), (400, 640));
        assert!(pw.max(ph) <= FROSTED_MAX_LONG_EDGE_PX);
    }

    #[test]
    fn frosted_cache_perf_memory_and_disk_hits_do_not_rewrite_disk_file() {
        let _guard = CacheTestGuard::acquire();
        let temp = tempfile::tempdir().expect("tempdir");
        let cache_root = temp.path().join(".frosted_cache");
        let source = temp.path().join("wallpaper_1920x1200.png");
        write_test_wallpaper_png(&source, 1920, 1200, 7);

        let key = FrostedCacheKey { source_path: source, blur_radius: 22, is_dark: true };
        assert!(lookup_cached_frosted_handle(&key).is_none());

        let first = prepare_frosted_wallpaper(&cache_root, &key).expect("initial prepare");
        let meta_initial = fs::metadata(&first.cache_path).expect("initial cache metadata");
        let bytes_initial = fs::read(&first.cache_path).expect("initial cache bytes");

        // Pure O(1) memory lookups repeatedly succeed without touching disk.
        for _ in 0..200 {
            assert!(
                lookup_cached_frosted_handle(&key).is_some(),
                "memory cache lookup must stay hot on repeated queries"
            );
        }

        // Second prepare hits memory cache and preserves exact disk file without rewrite.
        let second = prepare_frosted_wallpaper(&cache_root, &key).expect("memory hit prepare");
        assert_eq!(second.cache_path, first.cache_path);
        let meta_after_mem = fs::metadata(&second.cache_path).expect("metadata after memory hit");
        assert_eq!(meta_after_mem.len(), meta_initial.len());
        assert_eq!(
            meta_after_mem.modified().expect("modified after memory hit"),
            meta_initial.modified().expect("initial modified")
        );
        #[cfg(unix)]
        {
            use std::os::unix::fs::MetadataExt;
            assert_eq!(meta_after_mem.ino(), meta_initial.ino());
        }

        // Clearing memory cache forces disk hit; must still avoid rewriting the PNG file.
        clear_frosted_memory_cache();
        assert!(lookup_cached_frosted_handle(&key).is_none());

        let third = prepare_frosted_wallpaper(&cache_root, &key).expect("disk hit prepare");
        assert_eq!(third.cache_path, first.cache_path);
        assert!(lookup_cached_frosted_handle(&key).is_some());

        let meta_after_disk = fs::metadata(&third.cache_path).expect("metadata after disk hit");
        assert_eq!(meta_after_disk.len(), meta_initial.len());
        assert_eq!(
            meta_after_disk.modified().expect("modified after disk hit"),
            meta_initial.modified().expect("initial modified")
        );
        #[cfg(unix)]
        {
            use std::os::unix::fs::MetadataExt;
            assert_eq!(meta_after_disk.ino(), meta_initial.ino());
        }
        assert_eq!(fs::read(&third.cache_path).expect("bytes after disk hit"), bytes_initial);
    }

    #[test]
    fn frosted_cache_perf_24_wallpapers_cap_memory_lru_at_16_and_prune_disk_cache() {
        let _guard = CacheTestGuard::acquire();
        let temp = tempfile::tempdir().expect("tempdir");
        let cache_root = temp.path().join(".frosted_cache");

        let mut keys = Vec::with_capacity(24);
        for idx in 0..24u8 {
            let source = temp.path().join(format!("wall_{idx:02}.png"));
            write_test_wallpaper_png(&source, 96, 64, idx.wrapping_add(1));
            let key =
                FrostedCacheKey { source_path: source, blur_radius: 18, is_dark: idx % 2 == 0 };
            let prepared =
                prepare_frosted_wallpaper(&cache_root, &key).expect("prepare wallpaper entry");
            assert!(prepared.cache_path.is_file());
            assert!(
                cached_frosted_handle_count() <= FROSTED_CACHE_MAX_MEMORY_ENTRIES,
                "memory cache exceeded cap after wallpaper {idx}: {}",
                cached_frosted_handle_count()
            );
            keys.push(key);
        }

        assert_eq!(cached_frosted_handle_count(), FROSTED_CACHE_MAX_MEMORY_ENTRIES);

        // Oldest 8 wallpapers were evicted from memory LRU; newest 16 remain resident.
        for (idx, key) in keys.iter().enumerate() {
            if idx < 24 - FROSTED_CACHE_MAX_MEMORY_ENTRIES {
                assert!(
                    lookup_cached_frosted_handle(key).is_none(),
                    "expected evicted oldest key {idx} to be absent from memory cache"
                );
            } else {
                assert!(
                    lookup_cached_frosted_handle(key).is_some(),
                    "expected recent key {idx} to stay resident in memory cache"
                );
            }
        }

        let sentinel = cache_root.join("keep_metadata.txt");
        fs::write(&sentinel, "do-not-delete").expect("write non-png sentinel");

        let removed =
            prune_frosted_cache_dir(&cache_root, FROSTED_CACHE_MAX_MEMORY_ENTRIES).expect("prune");
        assert_eq!(removed, 24 - FROSTED_CACHE_MAX_MEMORY_ENTRIES);

        let remaining_pngs = fs::read_dir(&cache_root)
            .expect("read cache dir")
            .filter_map(|entry| entry.ok())
            .filter(|entry| entry.path().extension().and_then(|ext| ext.to_str()) == Some("png"))
            .count();
        assert_eq!(remaining_pngs, FROSTED_CACHE_MAX_MEMORY_ENTRIES);
        assert!(sentinel.is_file(), "prune must preserve non-png files");
    }

    #[test]
    fn frosted_cache_perf_source_update_invalidates_and_recomputes() {
        let _guard = CacheTestGuard::acquire();
        let temp = tempfile::tempdir().expect("tempdir");
        let cache_root = temp.path().join(".frosted_cache");
        let source = temp.path().join("dynamic_wallpaper.png");

        write_test_wallpaper_png(&source, 160, 100, 3);
        let key = FrostedCacheKey { source_path: source.clone(), blur_radius: 20, is_dark: true };
        let initial = prepare_frosted_wallpaper(&cache_root, &key).expect("initial prepare");
        assert!(initial.cache_path.is_file());

        // Replace source image with distinct dimensions and byte length so fingerprint changes deterministically.
        write_test_wallpaper_png(&source, 1280, 720, 42);
        let updated = prepare_frosted_wallpaper(&cache_root, &key).expect("recomputed prepare");

        assert_ne!(
            updated.cache_path, initial.cache_path,
            "updated source wallpaper must invalidate previous cache entry"
        );
        assert!(updated.cache_path.is_file());
        assert!(lookup_cached_frosted_handle(&key).is_some());

        let decoded = ::image::open(&updated.cache_path).expect("decode updated png").to_rgba8();
        let (w, h) = decoded.dimensions();
        assert_eq!((w, h), (640, 360));
        assert!(w.max(h) <= FROSTED_MAX_LONG_EDGE_PX);
    }
}

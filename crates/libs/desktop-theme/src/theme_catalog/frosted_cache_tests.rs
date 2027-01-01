use std::path::Path;

use super::{FROSTED_CACHE_DIR_NAME, frosted_cache_dir};

#[test]
fn frosted_cache_dir_appends_hidden_directory_name() {
    let dir = frosted_cache_dir(Path::new("/tmp/shiju-themes"));
    assert_eq!(dir, Path::new("/tmp/shiju-themes").join(FROSTED_CACHE_DIR_NAME));
}

#[cfg(not(target_arch = "wasm32"))]
mod native_tests {
    use std::fs;
    use std::path::PathBuf;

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

    fn write_split_png(
        path: &PathBuf,
        width: u32,
        height: u32,
        left_rgb: [u8; 3],
        right_rgb: [u8; 3],
    ) {
        let img = ::image::RgbaImage::from_fn(width, height, |x, _y| {
            let rgb = if x < width / 2 { left_rgb } else { right_rgb };
            ::image::Rgba([rgb[0], rgb[1], rgb[2], 255])
        });
        img.save_with_format(path, ::image::ImageFormat::Png).expect("write test png");
    }

    #[test]
    fn prepare_frosted_wallpaper_downsamples_to_640px_and_blurs() {
        let _guard = CacheTestGuard::acquire();
        let temp = tempfile::tempdir().expect("tempdir");
        let source = temp.path().join("wallpaper.png");
        let cache_root = temp.path().join(".frosted_cache");
        write_split_png(&source, 1280, 800, [10, 20, 40], [230, 240, 250]);

        let key = FrostedCacheKey { source_path: source, blur_radius: 24, is_dark: true };
        assert!(lookup_cached_frosted_handle(&key).is_none());

        let result = prepare_frosted_wallpaper(&cache_root, &key).expect("prepare frosted");
        assert!(result.cache_path.is_file(), "cached png must be persisted");
        assert_eq!(result.cache_path.parent(), Some(cache_root.as_path()));
        assert!(
            lookup_cached_frosted_handle(&key).is_some(),
            "memory cache must contain prepared handle"
        );

        let decoded = ::image::open(&result.cache_path).expect("decode cached png").to_rgba8();
        let (w, h) = decoded.dimensions();
        assert_eq!(w, FROSTED_MAX_LONG_EDGE_PX);
        assert_eq!(h, 400);
        assert!(w.max(h) <= FROSTED_MAX_LONG_EDGE_PX);

        // Verify blur smoothed the vertical seam between left and right halves.
        let far_left = decoded.get_pixel(8, 200)[0];
        let seam = decoded.get_pixel(w / 2, 200)[0];
        let far_right = decoded.get_pixel(w - 8, 200)[0];
        assert!(
            far_left < seam && seam < far_right,
            "expected blurred seam transition: left={far_left}, seam={seam}, right={far_right}"
        );
    }

    #[test]
    fn prepare_frosted_wallpaper_reuses_memory_and_disk_cache() {
        let _guard = CacheTestGuard::acquire();
        let temp = tempfile::tempdir().expect("tempdir");
        let source = temp.path().join("wall.png");
        let cache_root = temp.path().join(".frosted_cache");
        write_split_png(&source, 320, 200, [20, 40, 80], [180, 200, 220]);

        let key = FrostedCacheKey { source_path: source, blur_radius: 16, is_dark: false };
        let first = prepare_frosted_wallpaper(&cache_root, &key).expect("first prepare");
        let first_bytes = fs::read(&first.cache_path).expect("read cached bytes");

        // Second call hits memory cache and keeps exact same cache path.
        let second = prepare_frosted_wallpaper(&cache_root, &key).expect("second prepare");
        assert_eq!(second.cache_path, first.cache_path);

        // Clearing memory cache should reload from existing disk cache file.
        clear_frosted_memory_cache();
        assert!(lookup_cached_frosted_handle(&key).is_none());

        let third = prepare_frosted_wallpaper(&cache_root, &key).expect("third prepare");
        assert_eq!(third.cache_path, first.cache_path);
        assert_eq!(fs::read(&third.cache_path).expect("read after disk hit"), first_bytes);
        assert!(lookup_cached_frosted_handle(&key).is_some());
    }

    #[test]
    fn prepare_frosted_wallpaper_invalidates_when_source_changes() {
        let _guard = CacheTestGuard::acquire();
        let temp = tempfile::tempdir().expect("tempdir");
        let source = temp.path().join("mutable.png");
        let cache_root = temp.path().join(".frosted_cache");
        write_split_png(&source, 200, 120, [10, 10, 10], [200, 200, 200]);

        let key = FrostedCacheKey { source_path: source.clone(), blur_radius: 18, is_dark: true };
        let first = prepare_frosted_wallpaper(&cache_root, &key).expect("initial prepare");

        // Replace source with different dimensions/length so fingerprint changes deterministically.
        write_split_png(&source, 420, 240, [40, 120, 220], [240, 180, 90]);
        let second = prepare_frosted_wallpaper(&cache_root, &key).expect("recomputed prepare");

        assert_ne!(
            second.cache_path, first.cache_path,
            "modified source must produce a new cache entry"
        );
        assert!(second.cache_path.is_file());
        let decoded = ::image::open(&second.cache_path).expect("decode updated").to_rgba8();
        assert_eq!(decoded.dimensions(), (420, 240));
    }

    #[test]
    fn frosted_memory_cache_enforces_lru_cap_of_16() {
        let _guard = CacheTestGuard::acquire();
        let temp = tempfile::tempdir().expect("tempdir");
        let source = temp.path().join("tiny.png");
        let cache_root = temp.path().join(".frosted_cache");
        write_split_png(&source, 48, 32, [30, 50, 90], [160, 190, 210]);

        let first_key =
            FrostedCacheKey { source_path: source.clone(), blur_radius: 1, is_dark: true };
        let second_key =
            FrostedCacheKey { source_path: source.clone(), blur_radius: 2, is_dark: true };
        prepare_frosted_wallpaper(&cache_root, &first_key).expect("key 1");
        prepare_frosted_wallpaper(&cache_root, &second_key).expect("key 2");

        // Touch first_key so second_key becomes least recently used.
        assert!(lookup_cached_frosted_handle(&first_key).is_some());

        for radius in 3..=24u8 {
            let key = FrostedCacheKey {
                source_path: source.clone(),
                blur_radius: radius,
                is_dark: radius % 2 == 0,
            };
            prepare_frosted_wallpaper(&cache_root, &key).expect("prepare key");
            assert!(
                cached_frosted_handle_count() <= FROSTED_CACHE_MAX_MEMORY_ENTRIES,
                "memory cache count must never exceed {FROSTED_CACHE_MAX_MEMORY_ENTRIES}"
            );
        }

        assert_eq!(cached_frosted_handle_count(), FROSTED_CACHE_MAX_MEMORY_ENTRIES);
        assert!(
            lookup_cached_frosted_handle(&second_key).is_none(),
            "oldest unaccessed entry should have been evicted"
        );
    }

    #[test]
    fn prune_frosted_cache_dir_removes_oldest_png_entries_only() {
        let _guard = CacheTestGuard::acquire();
        let temp = tempfile::tempdir().expect("tempdir");
        let cache_root = temp.path().join(".frosted_cache");
        fs::create_dir_all(&cache_root).expect("create cache root");

        for idx in 0..6 {
            let path = cache_root.join(format!("entry_{idx:02}.png"));
            fs::write(&path, format!("png-{idx}")).expect("write dummy png");
        }
        let note = cache_root.join("README.txt");
        fs::write(&note, "keep me").expect("write non-png");

        let removed = prune_frosted_cache_dir(&cache_root, 3).expect("prune");
        assert_eq!(removed, 3);

        let remaining_pngs = fs::read_dir(&cache_root)
            .expect("read dir")
            .filter_map(|e| e.ok())
            .filter(|e| e.path().extension().and_then(|s| s.to_str()) == Some("png"))
            .count();
        assert_eq!(remaining_pngs, 3);
        assert!(note.is_file(), "non-png files must not be deleted by prune");
    }
}

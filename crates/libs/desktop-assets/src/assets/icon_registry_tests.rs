use super::*;
use crate::assets::get_icon;
use crate::assets::named_icons::{
    NAMED_ICON_IMAGE_CACHE_MAX_ENTRIES, get_named_icon_image, named_icon_image_cache_len,
    shared_empty_fontdb_for_test,
};
use iced::Color;
use std::collections::HashSet;

struct OverrideGuard {
    _lock: parking_lot::MutexGuard<'static, ()>,
}

impl OverrideGuard {
    fn acquire() -> Self {
        let lock = OVERRIDE_TEST_LOCK.lock();
        clear_active_icon_overrides();
        Self { _lock: lock }
    }
}

impl Drop for OverrideGuard {
    fn drop(&mut self) {
        clear_active_icon_overrides();
    }
}

#[test]
fn icon_slot_catalog_keys_and_icons_are_unique_lowercase_and_bijective() {
    let _guard = OverrideGuard::acquire();
    let slots = all_customizable_icon_slots();
    assert!(slots.len() >= 40, "expected at least 40 customizable icon slots, got {}", slots.len());

    let mut seen_keys = HashSet::new();
    let mut seen_icons = HashSet::new();

    for desc in slots {
        assert!(!desc.slot_key.is_empty());
        assert!(desc.slot_key.len() <= 64, "slot key too long: {}", desc.slot_key);
        assert!(
            desc.slot_key.chars().all(|ch| ch.is_ascii_lowercase()
                || ch.is_ascii_digit()
                || matches!(ch, '.' | '_' | '-')),
            "slot key must be lowercase [a-z0-9._-]: {}",
            desc.slot_key
        );
        assert!(!desc.category.is_empty());
        assert!(!desc.label_zh.is_empty());
        assert!(seen_keys.insert(desc.slot_key), "duplicate slot key: {}", desc.slot_key);
        assert!(seen_icons.insert(desc.icon), "duplicate icon in catalog: {:?}", desc.icon);

        assert_eq!(icon_for_slot_key(desc.slot_key), Some(desc.icon));
        assert_eq!(icon_slot_key(desc.icon), Some(desc.slot_key));

        // Verify every catalog icon resolves in the default SVG registry (no PNG-only icons).
        std::hint::black_box(get_icon(desc.icon));
    }

    assert_eq!(icon_for_slot_key("nonexistent.slot"), None);
    assert_eq!(icon_slot_key(Icon::AppFinder), None);
}

#[test]
fn feather_and_shiju_glass_mapping_assets_exist_and_load_as_valid_svg() {
    let mut seen_feather = HashSet::new();
    for &(icon, name) in FEATHER_ICON_MAP {
        assert!(seen_feather.insert(icon), "duplicate icon in FEATHER_ICON_MAP: {icon:?}");
        let bytes = named_icon_svg_bytes("feather", name, None)
            .unwrap_or_else(|| panic!("missing feather asset for {icon:?}: feather/{name}.svg"));
        assert!(
            validate_custom_svg_bytes(bytes).is_ok(),
            "feather asset feather/{name}.svg failed SVG validation"
        );
        assert!(
            get_named_icon_svg("feather", name).is_some(),
            "failed to build svg::Handle for feather/{name}.svg"
        );
        assert!(
            resolve_family_icon_handle("feather", icon).is_some(),
            "resolve_family_icon_handle(feather, {icon:?}) returned None"
        );
    }

    let mut seen_shiju = HashSet::new();
    for &(icon, name) in SHIJU_GLASS_BOOTSTRAP_OVERRIDES {
        assert!(
            seen_shiju.insert(icon),
            "duplicate icon in SHIJU_GLASS_BOOTSTRAP_OVERRIDES: {icon:?}"
        );
        let bytes = named_icon_svg_bytes("bootstrap", name, None).unwrap_or_else(|| {
            panic!("missing bootstrap asset for {icon:?}: bootstrap/{name}.svg")
        });
        assert!(
            validate_custom_svg_bytes(bytes).is_ok(),
            "bootstrap asset bootstrap/{name}.svg failed SVG validation"
        );
        assert!(
            resolve_family_icon_handle("shiju-glass", icon).is_some(),
            "resolve_family_icon_handle(shiju-glass, {icon:?}) returned None"
        );
    }

    // Curated shiju-glass hybrid keeps feather for general UI icons and bootstrap for specialized symbols.
    assert_eq!(
        resolve_family_icon_handle("shiju-glass", Icon::Search),
        resolve_family_icon_handle("feather", Icon::Search)
    );
    assert_ne!(
        resolve_family_icon_handle("shiju-glass", Icon::Robot),
        resolve_family_icon_handle("feather", Icon::Robot)
    );
    assert_eq!(
        resolve_family_icon_handle("shiju-glass", Icon::Robot),
        get_named_icon_svg("bootstrap", "robot")
    );
    // Unmapped icons fall back cleanly to default ICONS table.
    assert!(resolve_family_icon_handle("feather", Icon::Rust).is_none());
    assert!(resolve_family_icon_handle("bootstrap", Icon::Search).is_none());
}

#[test]
fn active_overrides_priority_family_named_custom_and_clear() {
    let _guard = OverrideGuard::acquire();

    let default_search = get_icon(Icon::Search);
    let default_plus = get_icon(Icon::Plus);
    let default_rust = get_icon(Icon::Rust);

    // 1. Family override switches mapped icons to feather and keeps unmapped icons on default.
    let (feather_only, diagnostics) =
        ActiveIconOverrides::from_entries(Some("feather"), Vec::<(&str, IconOverrideEntry)>::new());
    assert!(diagnostics.is_empty());
    assert_eq!(feather_only.family(), Some("feather"));
    set_active_icon_overrides(feather_only);

    let feather_search = get_named_icon_svg("feather", "search").expect("feather/search exists");
    let feather_gear = get_named_icon_svg("feather", "settings").expect("feather/settings exists");
    assert_eq!(get_icon(Icon::Search), feather_search);
    assert_ne!(get_icon(Icon::Search), default_search);
    assert_eq!(get_icon(Icon::Gear), feather_gear);
    assert_eq!(get_icon(Icon::Rust), default_rust);

    // 2. Per-slot custom SVG and named overrides take precedence over active family.
    let custom_svg = br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24"><circle cx="12" cy="12" r="9"/></svg>"#.to_vec();
    let expected_custom = svg::Handle::from_memory(custom_svg.clone());
    let expected_named = get_named_icon_svg("bootstrap", "star").expect("bootstrap/star exists");

    let (layered, diagnostics) = ActiveIconOverrides::from_entries(
        Some("feather"),
        [
            ("actions.search", IconOverrideEntry::CustomSvgBytes(custom_svg)),
            (
                "sidebar.new_item",
                IconOverrideEntry::Named {
                    family: "bootstrap".to_string(),
                    name: "star".to_string(),
                },
            ),
        ],
    );
    assert!(diagnostics.is_empty());
    set_active_icon_overrides(layered);

    assert_eq!(get_icon(Icon::Search), expected_custom);
    assert_ne!(get_icon(Icon::Search), feather_search);
    assert_eq!(get_icon(Icon::Plus), expected_named);
    assert_ne!(get_icon(Icon::Plus), default_plus);
    assert_eq!(get_icon(Icon::Gear), feather_gear);

    // 3. Clearing overrides restores default handles immediately.
    clear_active_icon_overrides();
    assert!(active_icon_overrides().is_empty());
    assert_eq!(get_icon(Icon::Search), default_search);
    assert_eq!(get_icon(Icon::Plus), default_plus);
}

#[test]
fn from_entries_skips_invalid_entries_and_reports_diagnostics() {
    let valid_svg = br#"<svg viewBox="0 0 16 16"><path d="M2 2h12v12H2z"/></svg>"#.to_vec();
    let unsafe_svg = br#"<svg viewBox="0 0 16 16"><script>alert(1)</script></svg>"#.to_vec();

    let (overrides, diagnostics) = ActiveIconOverrides::from_entries(
        Some("bad/family"),
        [
            ("composer.send", IconOverrideEntry::CustomSvgBytes(valid_svg)),
            (
                "unknown.slot",
                IconOverrideEntry::Named {
                    family: "feather".to_string(),
                    name: "search".to_string(),
                },
            ),
            (
                "actions.search",
                IconOverrideEntry::Named {
                    family: "feather".to_string(),
                    name: "definitely-missing".to_string(),
                },
            ),
            ("actions.close", IconOverrideEntry::CustomSvgBytes(unsafe_svg)),
        ],
    );

    assert_eq!(overrides.family(), None);
    assert_eq!(overrides.slot_handles().len(), 1);
    assert!(overrides.slot_handles().contains_key(&Icon::ArrowUp));
    assert_eq!(diagnostics.len(), 4);
}

#[test]
fn validate_custom_svg_bytes_accepts_valid_and_rejects_unsafe_payloads() {
    assert!(
        validate_custom_svg_bytes(
            br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24"><path d="M0 0h24v24H0z"/></svg>"#
        )
        .is_ok()
    );
    assert!(validate_custom_svg_bytes(br#"<svg viewBox="0 0 16 16"/>"#).is_ok());

    assert!(validate_custom_svg_bytes(b"").is_err());

    let mut oversized = br#"<svg viewBox="0 0 16 16">"#.to_vec();
    oversized.resize(MAX_CUSTOM_SVG_BYTES + 1, b' ');
    assert!(validate_custom_svg_bytes(&oversized).is_err());

    assert!(validate_custom_svg_bytes(&[0xff, 0xfe, 0xfd]).is_err());
    assert!(validate_custom_svg_bytes(b"<xml><path/></xml>").is_err());
    assert!(validate_custom_svg_bytes(b"<svgx></svgx>").is_err());

    for unsafe_payload in [
        br#"<svg><script>alert(1)</script></svg>"#.as_slice(),
        br#"<svg><ScRiPt>alert(1)</ScRiPt></svg>"#.as_slice(),
        br#"<svg><a href="javascript:alert(1)"></a></svg>"#.as_slice(),
        br#"<svg><a href="JaVaScRiPt:alert(1)"></a></svg>"#.as_slice(),
        br#"<svg onload="alert(1)"></svg>"#.as_slice(),
        br#"<svg onclick = "alert(1)"></svg>"#.as_slice(),
        br#"<svg><foreignObject></foreignObject></svg>"#.as_slice(),
    ] {
        assert!(
            validate_custom_svg_bytes(unsafe_payload).is_err(),
            "expected payload to be rejected: {}",
            String::from_utf8_lossy(unsafe_payload)
        );
    }
}

#[test]
fn get_named_icon_svg_caches_handles_and_rejects_missing_assets() {
    let first = get_named_icon_svg(" Feather ", "arrow_up.svg").expect("feather/arrow-up exists");
    let second = get_named_icon_svg("feather", "arrow-up").expect("feather/arrow-up exists");
    assert_eq!(first, second);
    assert_eq!(first.id(), second.id());

    assert!(get_named_icon_svg("bad/path", "arrow-up").is_none());
    assert!(get_named_icon_svg("feather", "definitely-missing").is_none());
}

#[test]
fn named_icons_cache_is_bounded_and_uses_shared_empty_fontdb() {
    let db1 = shared_empty_fontdb_for_test();
    let db2 = shared_empty_fontdb_for_test();
    assert!(db1.is_empty());
    assert!(Arc::ptr_eq(&db1, &db2));

    let total_requests = NAMED_ICON_IMAGE_CACHE_MAX_ENTRIES + 8;
    for idx in 0..total_requests {
        let r = (idx % 256) as u8;
        let g = ((idx / 256) % 256) as u8;
        let b = ((idx * 17) % 256) as u8;
        let handle = get_named_icon_image("feather", "search", Color::from_rgb8(r, g, b));
        assert!(handle.is_some());
    }

    assert!(
        named_icon_image_cache_len() <= NAMED_ICON_IMAGE_CACHE_MAX_ENTRIES,
        "named icon image cache exceeded cap: {}",
        named_icon_image_cache_len()
    );
}

#[test]
fn fast_path_skips_rwlock_when_empty_and_toggles_with_override_changes() {
    let _guard = OverrideGuard::acquire();

    assert!(!has_active_icon_overrides());
    let default_search = get_icon(Icon::Search);

    // Hold the exclusive write lock while HAS_ICON_OVERRIDES is false to verify the
    // fast path returns immediately without acquiring ACTIVE_ICON_OVERRIDES.read().
    {
        let _exclusive = ACTIVE_ICON_OVERRIDES.write();
        assert!(resolve_icon_handle(Icon::Search).is_none());
        assert_eq!(get_icon(Icon::Search), default_search);
    }

    // Default built-in family ("bootstrap") without slot overrides stays on the lock-free path.
    let (bootstrap_only, diagnostics) = ActiveIconOverrides::from_entries(
        Some("bootstrap"),
        Vec::<(&str, IconOverrideEntry)>::new(),
    );
    assert!(diagnostics.is_empty());
    set_active_icon_overrides(bootstrap_only);
    assert_eq!(active_icon_overrides().family(), Some("bootstrap"));
    assert!(!has_active_icon_overrides());
    {
        let _exclusive = ACTIVE_ICON_OVERRIDES.write();
        assert!(resolve_icon_handle(Icon::Search).is_none());
        assert_eq!(get_icon(Icon::Search), default_search);
    }

    // Enabling a non-default icon family flips the atomic fast-path gate on.
    let (feather, diagnostics) =
        ActiveIconOverrides::from_entries(Some("feather"), Vec::<(&str, IconOverrideEntry)>::new());
    assert!(diagnostics.is_empty());
    set_active_icon_overrides(feather);
    assert!(has_active_icon_overrides());
    let feather_search = get_named_icon_svg("feather", "search").expect("feather/search exists");
    assert_eq!(resolve_icon_handle(Icon::Search), Some(feather_search.clone()));
    assert_eq!(get_icon(Icon::Search), feather_search);

    // Setting an empty override struct restores the lock-free fast path.
    set_active_icon_overrides(ActiveIconOverrides::default());
    assert!(!has_active_icon_overrides());
    assert!(resolve_icon_handle(Icon::Search).is_none());
    assert_eq!(get_icon(Icon::Search), default_search);

    // Per-slot custom SVG without a family also enables override lookup.
    let custom_svg =
        br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24"><rect width="24" height="24"/></svg>"#
            .to_vec();
    let expected_custom = svg::Handle::from_memory(custom_svg.clone());
    let (slot_only, diagnostics) = ActiveIconOverrides::from_entries(
        None,
        [("actions.search", IconOverrideEntry::CustomSvgBytes(custom_svg))],
    );
    assert!(diagnostics.is_empty());
    set_active_icon_overrides(slot_only);
    assert!(has_active_icon_overrides());
    assert_eq!(get_icon(Icon::Search), expected_custom);

    // Clearing overrides resets the atomic flag and restores default icons.
    clear_active_icon_overrides();
    assert!(!has_active_icon_overrides());
    assert!(resolve_icon_handle(Icon::Search).is_none());
    assert_eq!(get_icon(Icon::Search), default_search);
}

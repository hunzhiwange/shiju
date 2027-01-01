use super::*;
use crate::assets::get_icon;
use crate::assets::named_icons::{
    NAMED_ICON_IMAGE_CACHE_MAX_ENTRIES, get_named_icon_image, named_icon_catalog,
    named_icon_image_cache_len, shared_empty_fontdb_for_test,
};
use iced::Color;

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
fn icon_perf_1000_high_frequency_get_icon_queries_hit_active_overrides_without_reload() {
    let _guard = OverrideGuard::acquire();

    const HOT_SLOTS: [Icon; 10] = [
        Icon::Home,
        Icon::LayoutSidebar,
        Icon::Search,
        Icon::Plus,
        Icon::ArrowUp,
        Icon::Sliders,
        Icon::Gear,
        Icon::Palette,
        Icon::Robot,
        Icon::X,
    ];

    let default_handles: Vec<(Icon, svg::Handle)> =
        HOT_SLOTS.iter().map(|&icon| (icon, get_icon(icon))).collect();
    let default_rust = get_icon(Icon::Rust);

    let custom_send_svg =
        br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24"><path d="M4 12h16M13 5l7 7-7 7"/></svg>"#
            .to_vec();
    let expected_custom_send = svg::Handle::from_memory(custom_send_svg.clone());
    let expected_named_plus =
        get_named_icon_svg("bootstrap", "star").expect("bootstrap/star embedded icon must exist");

    let (overrides, diagnostics) = ActiveIconOverrides::from_entries(
        Some("shiju-glass"),
        [
            ("composer.send", IconOverrideEntry::CustomSvgBytes(custom_send_svg)),
            (
                "sidebar.new_item",
                IconOverrideEntry::Named {
                    family: "bootstrap".to_string(),
                    name: "star".to_string(),
                },
            ),
        ],
    );
    assert!(diagnostics.is_empty(), "unexpected diagnostics: {diagnostics:?}");
    set_active_icon_overrides(overrides);

    let expected_handles: Vec<(Icon, svg::Handle)> = HOT_SLOTS
        .iter()
        .map(|&icon| {
            let expected = match icon {
                Icon::ArrowUp => expected_custom_send.clone(),
                Icon::Plus => expected_named_plus.clone(),
                other => resolve_family_icon_handle("shiju-glass", other)
                    .unwrap_or_else(|| panic!("shiju-glass must resolve {other:?}")),
            };
            (icon, expected)
        })
        .collect();

    // Simulate 5 frames * 200 icon queries = 1,000 high-frequency queries across active overrides.
    for _round in 0..100 {
        for (icon, expected) in &expected_handles {
            let actual = get_icon(*icon);
            assert_eq!(&actual, expected, "override mismatch for {icon:?}");
            assert_eq!(actual.id(), expected.id(), "handle id drifted for {icon:?}");
        }
    }
    assert_eq!(get_icon(Icon::Rust), default_rust, "unmapped icon must fall back to default");

    // Switching family immediately swaps resolved handles with zero disk I/O.
    let (feather_overrides, diagnostics) =
        ActiveIconOverrides::from_entries(Some("feather"), Vec::<(&str, IconOverrideEntry)>::new());
    assert!(diagnostics.is_empty());
    set_active_icon_overrides(feather_overrides);

    let feather_robot =
        resolve_family_icon_handle("feather", Icon::Robot).expect("feather robot must exist");
    let shiju_robot = resolve_family_icon_handle("shiju-glass", Icon::Robot)
        .expect("shiju-glass robot must exist");
    assert_ne!(feather_robot, shiju_robot);

    for _round in 0..20 {
        assert_eq!(get_icon(Icon::Robot), feather_robot);
        assert_ne!(get_icon(Icon::ArrowUp), expected_custom_send);
        for &icon in &HOT_SLOTS {
            let expected = resolve_family_icon_handle("feather", icon)
                .unwrap_or_else(|| panic!("feather must resolve {icon:?}"));
            assert_eq!(get_icon(icon), expected);
        }
    }

    // Clearing restores exact baseline handles.
    clear_active_icon_overrides();
    for (icon, baseline) in &default_handles {
        assert_eq!(&get_icon(*icon), baseline, "baseline handle not restored for {icon:?}");
    }
}

#[test]
fn icon_perf_raster_cache_stays_bounded_and_never_loads_system_fonts() {
    let _guard = OverrideGuard::acquire();

    let fontdb_before = shared_empty_fontdb_for_test();
    assert!(fontdb_before.is_empty(), "shared fontdb must never scan system fonts");
    assert_eq!(fontdb_before.len(), 0);

    let total_colors = NAMED_ICON_IMAGE_CACHE_MAX_ENTRIES + 48;
    let mut last_color = Color::BLACK;
    for idx in 0..total_colors {
        let r = (idx % 256) as u8;
        let g = ((idx * 37) % 256) as u8;
        let b = ((idx / 256 * 83 + idx * 13) % 256) as u8;
        let color = Color::from_rgb8(r, g, b);
        last_color = color;

        let handle = get_named_icon_image("feather", "search", color);
        assert!(handle.is_some(), "rasterizing feather/search failed at iteration {idx}");
        assert!(
            named_icon_image_cache_len() <= NAMED_ICON_IMAGE_CACHE_MAX_ENTRIES,
            "raster cache exceeded max entries ({NAMED_ICON_IMAGE_CACHE_MAX_ENTRIES}) at {idx}: {}",
            named_icon_image_cache_len()
        );
    }

    assert_eq!(named_icon_image_cache_len(), NAMED_ICON_IMAGE_CACHE_MAX_ENTRIES);
    assert!(get_named_icon_image("feather", "search", last_color).is_some());
    assert_eq!(named_icon_image_cache_len(), NAMED_ICON_IMAGE_CACHE_MAX_ENTRIES);

    let fontdb_after = shared_empty_fontdb_for_test();
    assert!(Arc::ptr_eq(&fontdb_before, &fontdb_after));
    assert!(fontdb_after.is_empty());
    assert_eq!(fontdb_after.len(), 0);
}

#[test]
fn icon_perf_named_svg_handle_cache_stays_bounded_over_embedded_catalog() {
    let _guard = OverrideGuard::acquire();

    let target_queries = NAMED_SVG_HANDLE_CACHE_MAX_ENTRIES + 64;
    let mut queried = 0usize;

    'outer: for family in named_icon_catalog() {
        if !matches!(family.family.as_str(), "bootstrap" | "feather") {
            continue;
        }
        for name in &family.icons {
            if get_named_icon_svg(&family.family, name).is_some() {
                queried += 1;
                assert!(
                    named_svg_handle_cache_len() <= NAMED_SVG_HANDLE_CACHE_MAX_ENTRIES,
                    "named svg handle cache exceeded cap ({NAMED_SVG_HANDLE_CACHE_MAX_ENTRIES}): {}",
                    named_svg_handle_cache_len()
                );
                if queried >= target_queries {
                    break 'outer;
                }
            }
        }
    }

    assert_eq!(
        queried, target_queries,
        "embedded bootstrap/feather catalog must contain at least {target_queries} icons"
    );
    assert_eq!(named_svg_handle_cache_len(), NAMED_SVG_HANDLE_CACHE_MAX_ENTRIES);
}

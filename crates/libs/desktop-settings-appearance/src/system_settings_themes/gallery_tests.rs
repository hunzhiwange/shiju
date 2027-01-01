use super::gallery::{
    GALLERY_PAGE_SIZE, ThemeGallerySource, build_gallery_entries, clamp_gallery_page,
    collect_gallery_badges, gallery_page_count, gallery_page_range, palette_hex_from_theme,
};
use desktop_theme::{
    GlassStyle, OBSIDIAN_GLASS_THEME_ID, PORCELAIN_GLASS_THEME_ID, SHIJU_THEME_ID, ThemeAssets,
    ThemeChrome, ThemeDefinition, ThemeIconSource, ThemeIcons, ThemePaletteHex, ThemeStore,
    ensure_bundled_presets, list_bundled_preset_ids, set_test_themes_root, to_iced_theme,
};
use desktop_ui_controls::system_settings_common::primary_action_btn_style;
use iced::widget::button;
use iced::{Background, Color, Theme};

#[test]
fn primary_button_labels_stay_white_and_readable_in_every_gallery_theme() {
    let temp = tempfile::tempdir().expect("tempdir");
    let store = ThemeStore::new(temp.path());
    ensure_bundled_presets(temp.path()).expect("seed bundled presets");
    let mut themes = Theme::ALL.to_vec();
    for id in list_bundled_preset_ids() {
        let definition = store.load(&id).expect("load bundled preset");
        themes.push(to_iced_theme(&definition).expect("convert bundled preset"));
    }

    for theme in themes {
        for status in [button::Status::Active, button::Status::Hovered, button::Status::Pressed] {
            let style = primary_action_btn_style(&theme, status);
            assert_eq!(style.text_color, Color::WHITE, "{theme} in {status:?}");
            let Some(Background::Color(fill)) = style.background else {
                panic!("missing button fill for {theme} in {status:?}");
            };
            let [r, g, b, a] = fill.into_rgba8();
            assert_eq!(a, 255, "{theme} in {status:?}");
            let contrast = style.text_color.relative_contrast(Color::from_rgb8(r, g, b));
            assert!(contrast >= 4.5, "{theme} in {status:?} has {contrast:.2}:1 contrast");
        }
    }
}

fn sample_custom_theme() -> ThemeDefinition {
    ThemeDefinition {
        id: "mint-night".to_string(),
        name: "Mint Night".to_string(),
        tagline: Some("Cool mint accents".to_string()),
        palette: ThemePaletteHex {
            background: "#0b1220".to_string(),
            text: "#e2e8f0".to_string(),
            primary: "#34d399".to_string(),
            success: "#22c55e".to_string(),
            warning: "#f59e0b".to_string(),
            danger: "#ef4444".to_string(),
        },
        assets: ThemeAssets::default(),
        chrome: ThemeChrome::default(),
        icons: ThemeIcons::default(),
    }
}

#[test]
fn themes_gallery_lists_builtin_and_custom() {
    let temp = tempfile::tempdir().expect("tempdir");
    let store = ThemeStore::new(temp.path());
    store.save(&sample_custom_theme()).expect("save custom theme");
    set_test_themes_root(Some(temp.path().to_path_buf()));

    let entries = build_gallery_entries(Some(&store)).expect("build gallery");

    let builtin_count =
        entries.iter().filter(|entry| entry.source == ThemeGallerySource::Builtin).count();
    assert_eq!(builtin_count, Theme::ALL.len());
    assert!(
        entries.iter().any(|entry| {
            entry.source == ThemeGallerySource::Builtin && entry.name == Theme::Light.to_string()
        }),
        "gallery should include builtin Light"
    );

    let custom = entries
        .iter()
        .find(|entry| entry.source == ThemeGallerySource::Custom && entry.id == "mint-night")
        .expect("custom theme present");
    assert_eq!(custom.name, "Mint Night");
    assert_eq!(custom.tagline.as_deref(), Some("Cool mint accents"));
    assert_eq!(custom.palette.primary, "#34d399");
    assert!(custom.cover_path.is_none());

    let light_palette = palette_hex_from_theme(&Theme::Light);
    let light_entry = entries
        .iter()
        .find(|entry| entry.source == ThemeGallerySource::Builtin && entry.id == "Light")
        .expect("Light entry");
    assert_eq!(light_entry.palette, light_palette);

    set_test_themes_root(None);
}

#[test]
fn build_gallery_entries_marks_bundled_presets_and_cover() {
    let ids = list_bundled_preset_ids();
    assert!(!ids.is_empty(), "bundled presets must be embedded for gallery source test");
    let sample_id = ids[0].clone();

    let temp = tempfile::tempdir().expect("tempdir");
    let themes_root = temp.path().join("themes");
    let store = ThemeStore::new(&themes_root);
    ensure_bundled_presets(&themes_root).expect("seed bundled presets");
    store.save(&sample_custom_theme()).expect("save non-bundled custom");

    set_test_themes_root(Some(themes_root));
    let entries = build_gallery_entries(Some(&store)).expect("build gallery");

    let default_preset = entries.first().expect("default preset on the first page");
    assert_eq!(default_preset.id, SHIJU_THEME_ID);
    assert_eq!(default_preset.source, ThemeGallerySource::Preset);
    assert!(default_preset.cover_path.is_some());

    let preset = entries
        .iter()
        .find(|entry| entry.id == sample_id)
        .expect("seeded preset should appear in gallery");
    assert_eq!(
        preset.source,
        ThemeGallerySource::Preset,
        "bundled id `{sample_id}` must be marked Preset, not Custom/Builtin"
    );
    assert!(
        preset
            .cover_path
            .as_ref()
            .is_some_and(|path| !path.is_empty() && std::path::Path::new(path).is_file()),
        "preset cover_path should be a non-empty existing file after seed; got {:?}",
        preset.cover_path
    );

    let custom =
        entries.iter().find(|entry| entry.id == "mint-night").expect("plain custom theme present");
    assert_eq!(custom.source, ThemeGallerySource::Custom, "non-bundled custom must stay Custom");

    let last_builtin = entries
        .iter()
        .rposition(|entry| entry.source == ThemeGallerySource::Builtin)
        .expect("builtins present");
    let first_preset = entries
        .iter()
        .position(|entry| entry.source == ThemeGallerySource::Preset && entry.id != SHIJU_THEME_ID)
        .expect("presets present");
    let first_custom = entries
        .iter()
        .position(|entry| entry.source == ThemeGallerySource::Custom)
        .expect("customs present");
    assert!(
        last_builtin < first_preset && first_preset < first_custom,
        "order should be Builtin → Preset → Custom; last_builtin={last_builtin}, first_preset={first_preset}, first_custom={first_custom}"
    );

    set_test_themes_root(None);
}

#[test]
fn build_gallery_entries_marks_modified_bundled_preset() {
    let sample_id = list_bundled_preset_ids().into_iter().next().expect("bundled preset");
    let temp = tempfile::tempdir().expect("tempdir");
    let themes_root = temp.path().join("themes");
    let store = ThemeStore::new(&themes_root);
    ensure_bundled_presets(&themes_root).expect("seed bundled presets");
    set_test_themes_root(Some(themes_root));

    let clean_entries = build_gallery_entries(Some(&store)).expect("build clean gallery");
    let clean_preset =
        clean_entries.iter().find(|entry| entry.id == sample_id).expect("clean preset entry");
    assert!(!clean_preset.modified, "freshly seeded preset should not be marked modified");

    let mut edited = store.load(&sample_id).expect("load seeded preset");
    edited.name = "user-edited-preset".to_string();
    store.save(&edited).expect("save edited preset");

    let edited_entries = build_gallery_entries(Some(&store)).expect("build edited gallery");
    let edited_preset =
        edited_entries.iter().find(|entry| entry.id == sample_id).expect("edited preset entry");
    assert!(edited_preset.modified, "locally edited bundled preset should be marked modified");

    set_test_themes_root(None);
}

#[test]
fn themes_gallery_exposes_cover_path_when_asset_present() {
    let temp = tempfile::tempdir().expect("tempdir");
    let fixtures = temp.path().join("fixtures");
    std::fs::create_dir_all(&fixtures).expect("fixtures");
    let cover_src = fixtures.join("photo.png");
    std::fs::write(
        &cover_src,
        [
            0x89u8, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a, 0x00, 0x00, 0x00, 0x0d, 0x49, 0x48,
            0x44, 0x52, 0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x01, 0x08, 0x02, 0x00, 0x00,
            0x00, 0x90, 0x77, 0x53, 0xde, 0x00, 0x00, 0x00, 0x0c, 0x49, 0x44, 0x41, 0x54, 0x08,
            0xd7, 0x63, 0xf8, 0xff, 0xff, 0x3f, 0x00, 0x05, 0xfe, 0x02, 0xfe, 0xdc, 0xcc, 0x59,
            0xe7, 0x00, 0x00, 0x00, 0x00, 0x49, 0x45, 0x4e, 0x44, 0xae, 0x42, 0x60, 0x82,
        ],
    )
    .expect("write cover");

    let store = ThemeStore::new(temp.path().join("themes"));
    let mut definition = sample_custom_theme();
    let saved = store
        .save_with_sources(
            &definition,
            &desktop_theme::ThemeAssetSources {
                cover: Some(cover_src),
                background: None,
                ..Default::default()
            },
        )
        .expect("save with cover");
    definition = saved;

    set_test_themes_root(Some(temp.path().join("themes")));
    let entries = build_gallery_entries(Some(&store)).expect("build gallery");
    let custom = entries.iter().find(|entry| entry.id == definition.id).expect("custom");
    assert!(
        custom.cover_path.as_ref().is_some_and(|path| {
            std::path::Path::new(path).file_name().and_then(|n| n.to_str()) == Some("cover.png")
        }),
        "expected cover path, got {:?}",
        custom.cover_path
    );
    set_test_themes_root(None);
}

#[test]
fn themes_gallery_pages_twelve_cards() {
    assert_eq!(GALLERY_PAGE_SIZE, 12);

    let total = 25;
    assert_eq!(gallery_page_count(total), 3);
    assert_eq!(gallery_page_range(total, 0), (0, 12));
    assert_eq!(gallery_page_range(total, 1), (12, 24));
    assert_eq!(gallery_page_range(total, 2), (24, 25));
}

#[test]
fn themes_gallery_page_clamps_after_shrink() {
    assert_eq!(clamp_gallery_page(0, 25), 0);
    assert_eq!(clamp_gallery_page(2, 25), 2);
    assert_eq!(clamp_gallery_page(100, 25), 2);

    assert_eq!(clamp_gallery_page(2, 12), 0);
    assert_eq!(clamp_gallery_page(1, 12), 0);

    assert_eq!(clamp_gallery_page(1, 13), 1);
    assert_eq!(gallery_page_count(0), 1);
    assert_eq!(clamp_gallery_page(3, 0), 0);
}

#[test]
fn paired_themes_use_one_card_and_reveal_either_variant_on_the_same_page() {
    use super::gallery::{gallery_card_count, reveal_theme};
    use super::state::ThemesSettingsState;

    let root = tempfile::tempdir().unwrap();
    set_test_themes_root(Some(root.path().to_owned()));
    let store = ThemeStore::new(root.path());
    ensure_bundled_presets(root.path()).unwrap();
    let mut state = ThemesSettingsState {
        entries: build_gallery_entries(Some(&store)).unwrap(),
        ..Default::default()
    };
    assert_eq!(gallery_card_count(&state.entries), state.entries.len() - 22);
    let porcelain_key = format!("custom:{PORCELAIN_GLASS_THEME_ID}");
    let obsidian_key = format!("custom:{OBSIDIAN_GLASS_THEME_ID}");
    for (light, dark) in [
        ("Light", "Dark"),
        ("Solarized Light", "Solarized Dark"),
        (porcelain_key.as_str(), obsidian_key.as_str()),
        ("custom:tahoe-light", "custom:tahoe-dark"),
    ] {
        state.page_index = usize::MAX;
        reveal_theme(&mut state, light);
        let light_page = state.page_index;
        assert_ne!(light_page, usize::MAX);
        state.page_index = usize::MAX;
        reveal_theme(&mut state, dark);
        assert_eq!(state.page_index, light_page);
    }
    reveal_theme(&mut state, "custom:shiju-monochrome");
    assert_eq!(state.page_index, 0);
    set_test_themes_root(None);
}

#[test]
fn collect_gallery_badges_identifies_glass_and_custom_icon_themes() {
    let temp = tempfile::tempdir().expect("tempdir");
    let themes_root = temp.path().join("themes");
    let store = ThemeStore::new(&themes_root);
    ensure_bundled_presets(&themes_root).expect("seed bundled presets");

    let plain = sample_custom_theme();
    store.save(&plain).expect("save plain custom theme");

    let mut solid_only = sample_custom_theme();
    solid_only.id = "solid-plain".to_string();
    solid_only.name = "Solid Plain".to_string();
    solid_only.chrome.glass_style = Some(GlassStyle::Solid);
    store.save(&solid_only).expect("save explicit solid custom theme");

    let mut iconic = sample_custom_theme();
    iconic.id = "glass-iconic".to_string();
    iconic.name = "Glass Iconic".to_string();
    iconic.chrome.glass_style = Some(GlassStyle::Liquid);
    iconic
        .icons
        .overrides
        .insert("composer.send".to_string(), ThemeIconSource::named("feather", "send"));
    store.save(&iconic).expect("save glass iconic theme");

    set_test_themes_root(Some(themes_root));
    let badges = collect_gallery_badges(Some(&store));

    let light_badge = badges.get("Light").expect("builtin themes default to liquid glass badge");
    assert_eq!(light_badge.glass_style, GlassStyle::Liquid);
    assert!(!light_badge.has_custom_icons);

    let obsidian_badge =
        badges.get(OBSIDIAN_GLASS_THEME_ID).expect("obsidian-glass should expose glass badge");
    assert_eq!(obsidian_badge.glass_style, GlassStyle::Liquid);

    let porcelain_badge =
        badges.get(PORCELAIN_GLASS_THEME_ID).expect("porcelain-glass should expose glass badge");
    assert_eq!(porcelain_badge.glass_style, GlassStyle::Liquid);

    let default_custom_badge = badges
        .get("mint-night")
        .expect("custom theme without explicit glass_style defaults to liquid");
    assert_eq!(default_custom_badge.glass_style, GlassStyle::Liquid);
    assert!(!default_custom_badge.has_custom_icons);

    let iconic_badge = badges.get("glass-iconic").expect("custom glass iconic theme badge");
    assert_eq!(iconic_badge.glass_style, GlassStyle::Liquid);
    assert!(iconic_badge.has_custom_icons);

    let solid_badge = badges.get("solid-plain").expect("explicit solid material");
    assert_eq!(solid_badge.glass_style, GlassStyle::Solid);
    assert!(!solid_badge.has_custom_icons);
    set_test_themes_root(None);
}

use std::fs;

use super::{
    AVA_WARFARE_DARK_THEME_ID, AVA_WARFARE_THEME_ID, AmbientGlowStyle,
    COUNTER_STRIKE_DARK_THEME_ID, COUNTER_STRIKE_THEME_ID, CROSSFIRE_DARK_THEME_ID,
    CROSSFIRE_THEME_ID, ChromeDensity, DOTA1_ANCIENTS_DARK_THEME_ID, DOTA1_ANCIENTS_THEME_ID,
    DOTA2_MAP_DARK_THEME_ID, DOTA2_MAP_THEME_ID, GlassStyle, HONOR_OF_KINGS_DARK_THEME_ID,
    HONOR_OF_KINGS_THEME_ID, NEED_FOR_SPEED_DARK_THEME_ID, NEED_FOR_SPEED_THEME_ID,
    OBSIDIAN_GLASS_THEME_ID, PORCELAIN_GLASS_THEME_ID, QQ_2009_DARK_THEME_ID, QQ_2009_THEME_ID,
    QQ_SPEED_DARK_THEME_ID, QQ_SPEED_THEME_ID, QQ_XUANWU_DARK_THEME_ID, QQ_XUANWU_THEME_ID,
    AUDITION_DARK_THEME_ID, AUDITION_THEME_ID,
    TTPLAYER_CLASSIC_DARK_THEME_ID, TTPLAYER_CLASSIC_THEME_ID, ThemeStore,
    WECHAT_DARK_THEME_ID, WECHAT_THEME_ID, WINDOWS_7_AERO_DARK_THEME_ID, WINDOWS_7_AERO_THEME_ID,
    WINDOWS_7_GLASS_DARK_THEME_ID, WINDOWS_7_GLASS_THEME_ID,
    WINDOWS_XP_BLISS_DARK_THEME_ID, WINDOWS_XP_BLISS_THEME_ID, WINDOWS_XP_CLASSIC_DARK_THEME_ID,
    WINDOWS_XP_CLASSIC_THEME_ID,
    WindowBackdropPreference, bundled_preset_is_modified, ensure_bundled_presets,
    is_bundled_preset_id, list_bundled_preset_ids, restore_bundled_preset,
};

#[test]
fn ensure_bundled_presets_seeds_missing_and_skips_existing() {
    let ids = list_bundled_preset_ids();
    assert!(!ids.is_empty(), "bundled presets must be embedded via include_dir");
    let sample_id = ids[0].clone();
    assert!(
        is_bundled_preset_id(&sample_id),
        "sample id `{sample_id}` should be recognized as bundled"
    );

    let temp = tempfile::tempdir().expect("tempdir");
    let themes_root = temp.path().join("themes");
    let store = ThemeStore::new(&themes_root);

    let first = ensure_bundled_presets(&themes_root).expect("first ensure");
    assert!(
        first.seeded.contains(&sample_id),
        "first ensure should seed `{sample_id}`; seeded={:?}",
        first.seeded
    );
    assert!(
        !first.skipped.contains(&sample_id),
        "first ensure should not skip missing `{sample_id}`"
    );

    let loaded = store.load(&sample_id).expect("load seeded preset");
    assert_eq!(loaded.id, sample_id);
    let original_name = loaded.name.clone();
    assert!(!original_name.is_empty());

    let mut edited = loaded;
    edited.name = "user-edited-preset-name".to_string();
    store.save(&edited).expect("save edited name");

    let second = ensure_bundled_presets(&themes_root).expect("second ensure");
    assert!(
        second.skipped.contains(&sample_id),
        "second ensure should skip existing `{sample_id}`; skipped={:?}",
        second.skipped
    );
    assert!(
        !second.seeded.contains(&sample_id),
        "second ensure must not re-seed existing `{sample_id}`"
    );

    let after = store.load(&sample_id).expect("reload after second ensure");
    assert_eq!(
        after.name, "user-edited-preset-name",
        "ensure must not overwrite user-edited theme.json (bundled name was `{original_name}`)"
    );

    let theme_json = themes_root.join(&sample_id).join("theme.json");
    assert!(theme_json.is_file(), "theme.json should remain at {}", theme_json.display());
    let raw = fs::read_to_string(&theme_json).expect("read theme.json");
    assert!(raw.contains("user-edited-preset-name"), "disk theme.json must keep edited name");
}

#[test]
fn bundled_preset_is_modified_detects_local_edits() {
    let sample_id = list_bundled_preset_ids().into_iter().next().expect("bundled preset");
    let temp = tempfile::tempdir().expect("tempdir");
    let themes_root = temp.path().join("themes");
    ensure_bundled_presets(&themes_root).expect("seed bundled presets");

    assert!(
        !bundled_preset_is_modified(&themes_root, &sample_id).expect("check seeded preset"),
        "freshly seeded preset should match embedded bytes"
    );

    let theme_json = themes_root.join(&sample_id).join("theme.json");
    fs::write(&theme_json, b"user-edited-theme-json").expect("edit theme.json");

    assert!(
        bundled_preset_is_modified(&themes_root, &sample_id).expect("check edited preset"),
        "edited theme.json should mark the preset as modified"
    );
}

#[test]
fn restore_bundled_preset_overwrites_local_edits() {
    let sample_id = list_bundled_preset_ids().into_iter().next().expect("bundled preset");
    let temp = tempfile::tempdir().expect("tempdir");
    let themes_root = temp.path().join("themes");
    ensure_bundled_presets(&themes_root).expect("seed bundled presets");

    let preset_dir = themes_root.join(&sample_id);
    let theme_json = preset_dir.join("theme.json");
    let embedded_theme_json = fs::read(&theme_json).expect("read seeded theme.json");
    fs::write(&theme_json, b"user-edited-theme-json").expect("edit theme.json");
    let extra_file = preset_dir.join("user-extra.txt");
    fs::write(&extra_file, b"not bundled").expect("write extra file");

    restore_bundled_preset(&themes_root, &sample_id).expect("restore bundled preset");

    assert_eq!(
        fs::read(&theme_json).expect("read restored theme.json"),
        embedded_theme_json,
        "restore should write the embedded theme.json bytes"
    );
    assert!(!extra_file.exists(), "restore should replace the entire local preset directory");
    assert!(
        !bundled_preset_is_modified(&themes_root, &sample_id).expect("check restored preset"),
        "restored preset should match embedded bytes"
    );
}

#[test]
fn restore_bundled_preset_rejects_unknown_id() {
    let temp = tempfile::tempdir().expect("tempdir");
    let themes_root = temp.path().join("themes");

    let error = restore_bundled_preset(&themes_root, "not-a-bundled-preset")
        .expect_err("unknown preset id should be rejected");

    assert!(
        error.to_string().contains("not-a-bundled-preset"),
        "error should name the rejected preset id: {error:#}"
    );
    assert!(
        !themes_root.join("not-a-bundled-preset").exists(),
        "rejecting an unknown id must not create a local directory"
    );
}

#[test]
fn flagship_glass_presets_seed_all_textures_and_parameters() {
    assert!(is_bundled_preset_id(OBSIDIAN_GLASS_THEME_ID));
    assert!(is_bundled_preset_id(PORCELAIN_GLASS_THEME_ID));
    assert!(is_bundled_preset_id(WINDOWS_XP_BLISS_THEME_ID));
    assert!(is_bundled_preset_id(WINDOWS_XP_BLISS_DARK_THEME_ID));
    assert!(is_bundled_preset_id(WINDOWS_7_AERO_THEME_ID));
    assert!(is_bundled_preset_id(WINDOWS_7_AERO_DARK_THEME_ID));
    assert!(is_bundled_preset_id(WINDOWS_7_GLASS_THEME_ID));
    assert!(is_bundled_preset_id(WINDOWS_7_GLASS_DARK_THEME_ID));
    assert!(is_bundled_preset_id(QQ_2009_THEME_ID));
    assert!(is_bundled_preset_id(QQ_2009_DARK_THEME_ID));
    assert!(is_bundled_preset_id(WECHAT_THEME_ID));
    assert!(is_bundled_preset_id(WECHAT_DARK_THEME_ID));
    for id in [
        WINDOWS_XP_CLASSIC_THEME_ID,
        WINDOWS_XP_CLASSIC_DARK_THEME_ID,
        CROSSFIRE_THEME_ID,
        CROSSFIRE_DARK_THEME_ID,
        QQ_SPEED_THEME_ID,
        QQ_SPEED_DARK_THEME_ID,
        NEED_FOR_SPEED_THEME_ID,
        NEED_FOR_SPEED_DARK_THEME_ID,
        AVA_WARFARE_THEME_ID,
        AVA_WARFARE_DARK_THEME_ID,
        HONOR_OF_KINGS_THEME_ID,
        HONOR_OF_KINGS_DARK_THEME_ID,
        "fei-penta",
        "fei-penta-dark",
        DOTA1_ANCIENTS_THEME_ID,
        DOTA1_ANCIENTS_DARK_THEME_ID,
        DOTA2_MAP_THEME_ID,
        DOTA2_MAP_DARK_THEME_ID,
        QQ_XUANWU_THEME_ID,
        AUDITION_THEME_ID,
        QQ_XUANWU_DARK_THEME_ID,
        AUDITION_DARK_THEME_ID,
        COUNTER_STRIKE_THEME_ID,
        COUNTER_STRIKE_DARK_THEME_ID,
        TTPLAYER_CLASSIC_THEME_ID,
        TTPLAYER_CLASSIC_DARK_THEME_ID,
    ] {
        assert!(is_bundled_preset_id(id), "expected `{id}` to be bundled");
    }
    assert_eq!(list_bundled_preset_ids().len(), 66);

    let temp = tempfile::tempdir().expect("tempdir");
    let themes_root = temp.path().join("themes");
    let store = ThemeStore::new(&themes_root);

    let report = ensure_bundled_presets(&themes_root).expect("seed all bundled presets");
    assert_eq!(report.seeded.len(), 66);

    let obsidian = store.load(OBSIDIAN_GLASS_THEME_ID).expect("load obsidian-glass");
    assert_eq!(obsidian.palette.background, "#09090b");
    assert_eq!(obsidian.chrome.glass_style, Some(GlassStyle::Liquid));
    assert_eq!(obsidian.chrome.window_backdrop, Some(WindowBackdropPreference::LiquidGlass));
    assert_eq!(obsidian.chrome.blur_radius_px, Some(24));
    assert_eq!(obsidian.chrome.specular_intensity, Some(78));
    assert_eq!(obsidian.chrome.hairline_alpha, Some(9));
    assert_eq!(obsidian.chrome.ambient_glow, Some(AmbientGlowStyle::FrostStardust));
    assert_eq!(obsidian.chrome.chrome_density, Some(ChromeDensity::Minimal));
    assert_eq!(obsidian.chrome.sidebar_fade_px, Some(42));
    assert_eq!(obsidian.icons.family.as_deref(), Some("feather"));
    for file in ["cover.webp", "background.webp", "sidebar_bg.webp", "composer_rim_texture.webp"] {
        assert!(
            themes_root.join(OBSIDIAN_GLASS_THEME_ID).join(file).is_file(),
            "obsidian-glass missing seeded asset `{file}`"
        );
    }

    let porcelain = store.load(PORCELAIN_GLASS_THEME_ID).expect("load porcelain-glass");
    assert_eq!(porcelain.palette.background, "#f4f6fa");
    assert_eq!(porcelain.chrome.glass_style, Some(GlassStyle::Liquid));
    assert_eq!(porcelain.chrome.window_backdrop, Some(WindowBackdropPreference::LiquidGlass));
    assert_eq!(porcelain.chrome.blur_radius_px, Some(26));
    assert_eq!(porcelain.chrome.specular_intensity, Some(85));
    assert_eq!(porcelain.chrome.hairline_alpha, Some(8));
    assert_eq!(porcelain.chrome.ambient_glow, Some(AmbientGlowStyle::Subtle));
    assert_eq!(porcelain.chrome.chrome_density, Some(ChromeDensity::Minimal));
    assert_eq!(porcelain.chrome.sidebar_fade_px, Some(42));
    assert_eq!(porcelain.icons.family.as_deref(), Some("feather"));
    for file in ["cover.webp", "background.webp", "sidebar_bg.webp", "composer_rim_texture.webp"] {
        assert!(
            themes_root.join(PORCELAIN_GLASS_THEME_ID).join(file).is_file(),
            "porcelain-glass missing seeded asset `{file}`"
        );
    }

    assert!(!bundled_preset_is_modified(&themes_root, OBSIDIAN_GLASS_THEME_ID).expect("clean"));
    assert!(!bundled_preset_is_modified(&themes_root, PORCELAIN_GLASS_THEME_ID).expect("clean"));

    let xp = store.load(WINDOWS_XP_BLISS_THEME_ID).expect("load windows-xp-bliss");
    assert_eq!(xp.palette.background, "#f5f6f8");
    assert_eq!(xp.palette.primary, "#0054e3");
    assert_eq!(xp.chrome.glass_style, Some(GlassStyle::Liquid));
    assert_eq!(xp.chrome.window_backdrop, Some(WindowBackdropPreference::LiquidGlass));
    assert_eq!(xp.chrome.blur_radius_px, Some(0));
    assert_eq!(xp.icons.family.as_deref(), Some("bootstrap"));
    for file in ["cover.webp", "background.webp", "chat_header.webp", "composer_rim_texture.webp"] {
        assert!(
            themes_root.join(WINDOWS_XP_BLISS_THEME_ID).join(file).is_file(),
            "windows-xp-bliss missing seeded asset `{file}`"
        );
    }
    assert!(!bundled_preset_is_modified(&themes_root, WINDOWS_XP_BLISS_THEME_ID).expect("clean"));

    let xp_dark = store.load(WINDOWS_XP_BLISS_DARK_THEME_ID).expect("load windows-xp-bliss-dark");
    assert_eq!(xp_dark.palette.background, "#0d1526");
    assert_eq!(xp_dark.palette.primary, "#2e74e6");
    assert_eq!(xp_dark.chrome.glass_style, Some(GlassStyle::Liquid));
    assert_eq!(xp_dark.chrome.window_backdrop, Some(WindowBackdropPreference::LiquidGlass));
    assert_eq!(xp_dark.chrome.blur_radius_px, Some(0));
    assert_eq!(xp_dark.icons.family.as_deref(), Some("bootstrap"));
    for file in ["cover.webp", "background.webp", "chat_header.webp", "composer_rim_texture.webp"] {
        assert!(
            themes_root.join(WINDOWS_XP_BLISS_DARK_THEME_ID).join(file).is_file(),
            "windows-xp-bliss-dark missing seeded asset `{file}`"
        );
    }
    assert!(
        !bundled_preset_is_modified(&themes_root, WINDOWS_XP_BLISS_DARK_THEME_ID).expect("clean")
    );

    for (id, expected_bg, expected_primary) in [
        (WINDOWS_7_AERO_THEME_ID, "#e8f1fa", "#0067c0"),
        (WINDOWS_7_AERO_DARK_THEME_ID, "#091424", "#2c84e8"),
        (WINDOWS_7_GLASS_THEME_ID, "#e9ecea", "#425953"),
        (WINDOWS_7_GLASS_DARK_THEME_ID, "#191c1b", "#aecbc0"),
        (QQ_2009_THEME_ID, "#e6f4ff", "#148be8"),
        (QQ_2009_DARK_THEME_ID, "#081526", "#2694eb"),
        (WECHAT_THEME_ID, "#f5f5f5", "#07c160"),
        (WECHAT_DARK_THEME_ID, "#111111", "#07c160"),
        (WINDOWS_XP_CLASSIC_THEME_ID, "#d4d0c8", "#0a246a"),
        (WINDOWS_XP_CLASSIC_DARK_THEME_ID, "#1c1e22", "#4b83bd"),
        (CROSSFIRE_THEME_ID, "#f4f0ea", "#c44d14"),
        (CROSSFIRE_DARK_THEME_ID, "#111317", "#f07c28"),
        (QQ_SPEED_THEME_ID, "#ecf6ff", "#0066e0"),
        (QQ_SPEED_DARK_THEME_ID, "#080f22", "#2ea4ff"),
        (NEED_FOR_SPEED_THEME_ID, "#f1f4f8", "#c74312"),
        (NEED_FOR_SPEED_DARK_THEME_ID, "#0a0d14", "#ff6a2b"),
        (AVA_WARFARE_THEME_ID, "#eef1ed", "#365c42"),
        (AVA_WARFARE_DARK_THEME_ID, "#0d1311", "#52b874"),
        (HONOR_OF_KINGS_THEME_ID, "#f6f3eb", "#966312"),
        (HONOR_OF_KINGS_DARK_THEME_ID, "#0c1020", "#e6b04c"),
        (DOTA1_ANCIENTS_THEME_ID, "#f1f5ec", "#296e32"),
        (DOTA1_ANCIENTS_DARK_THEME_ID, "#0a111a", "#42a8f5"),
        (DOTA2_MAP_THEME_ID, "#f2f3ee", "#a63522"),
        (DOTA2_MAP_DARK_THEME_ID, "#0e1114", "#eb5338"),
        (QQ_XUANWU_THEME_ID, "#fdf2f8", "#c22978"),
        (AUDITION_THEME_ID, "#eafaff", "#006a85"),
        (QQ_XUANWU_DARK_THEME_ID, "#120a1c", "#f264b6"),
        (AUDITION_DARK_THEME_ID, "#080f25", "#55eaff"),
        (COUNTER_STRIKE_THEME_ID, "#f3efe4", "#4a5838"),
        (COUNTER_STRIKE_DARK_THEME_ID, "#151912", "#f2a922"),
        (TTPLAYER_CLASSIC_THEME_ID, "#ecf3fa", "#0f68b8"),
        (TTPLAYER_CLASSIC_DARK_THEME_ID, "#0a111c", "#2ed47a"),
    ] {
        let def = store.load(id).unwrap_or_else(|err| panic!("load {id}: {err}"));
        assert_eq!(def.palette.background, expected_bg);
        assert_eq!(def.palette.primary, expected_primary);
        let (style, backdrop) = if id == WINDOWS_XP_CLASSIC_THEME_ID {
            (GlassStyle::Solid, WindowBackdropPreference::None)
        } else {
            (GlassStyle::Liquid, WindowBackdropPreference::LiquidGlass)
        };
        assert_eq!(def.chrome.glass_style, Some(style));
        assert_eq!(def.chrome.window_backdrop, Some(backdrop));
        assert_eq!(def.chrome.blur_radius_px, Some(0));
        assert_eq!(def.icons.family.as_deref(), Some("bootstrap"));
        for file in
            ["cover.webp", "background.webp", "chat_header.webp", "composer_rim_texture.webp"]
        {
            assert!(
                themes_root.join(id).join(file).is_file(),
                "{id} missing seeded asset `{file}`"
            );
        }
        assert!(!bundled_preset_is_modified(&themes_root, id).expect("clean"));
    }
}

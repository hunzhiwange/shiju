use super::model::parse_rrggbb;
use super::{
    AVA_WARFARE_DARK_THEME_ID, AVA_WARFARE_THEME_ID, COUNTER_STRIKE_DARK_THEME_ID,
    COUNTER_STRIKE_THEME_ID, CROSSFIRE_DARK_THEME_ID, CROSSFIRE_THEME_ID,
    DOTA1_ANCIENTS_DARK_THEME_ID, DOTA1_ANCIENTS_THEME_ID, DOTA2_MAP_DARK_THEME_ID,
    DOTA2_MAP_THEME_ID, GlassStyle, HONOR_OF_KINGS_DARK_THEME_ID, HONOR_OF_KINGS_THEME_ID,
    MONOCHROME_THEME_ID, NEED_FOR_SPEED_DARK_THEME_ID, NEED_FOR_SPEED_THEME_ID,
    OBSIDIAN_GLASS_THEME_ID, PORCELAIN_GLASS_THEME_ID, QQ_2009_DARK_THEME_ID, QQ_2009_THEME_ID,
    QQ_SPEED_DARK_THEME_ID, QQ_SPEED_THEME_ID, QQ_XUANWU_DARK_THEME_ID, QQ_XUANWU_THEME_ID,
    AUDITION_DARK_THEME_ID, AUDITION_THEME_ID,
    SHIJU_THEME_ID, TTPLAYER_CLASSIC_DARK_THEME_ID, TTPLAYER_CLASSIC_THEME_ID, ThemeDefinition,
    WECHAT_DARK_THEME_ID, WECHAT_THEME_ID, WINDOWS_7_AERO_DARK_THEME_ID, WINDOWS_7_AERO_THEME_ID,
    WINDOWS_7_GLASS_DARK_THEME_ID, WINDOWS_7_GLASS_THEME_ID,
    WINDOWS_XP_BLISS_DARK_THEME_ID, WINDOWS_XP_BLISS_THEME_ID, WINDOWS_XP_CLASSIC_DARK_THEME_ID,
    WINDOWS_XP_CLASSIC_THEME_ID,
    WindowBackdropPreference,
};
use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};

const EXPECTED_PRESET_IDS: &[&str] = &[
    AVA_WARFARE_THEME_ID,
    AVA_WARFARE_DARK_THEME_ID,
    "blue-window-messenger",
    "cherry-frost",
    "clear-cyan",
    COUNTER_STRIKE_THEME_ID,
    COUNTER_STRIKE_DARK_THEME_ID,
    "cream-sage",
    CROSSFIRE_THEME_ID,
    CROSSFIRE_DARK_THEME_ID,
    DOTA1_ANCIENTS_THEME_ID,
    DOTA1_ANCIENTS_DARK_THEME_ID,
    DOTA2_MAP_THEME_ID,
    DOTA2_MAP_DARK_THEME_ID,
    "focus-capybara",
    "hacker-zero",
    "honey-milk",
    HONOR_OF_KINGS_THEME_ID,
    HONOR_OF_KINGS_DARK_THEME_ID,
    "fei-penta",
    "fei-penta-dark",
    "ink-gold",
    "linen-rose",
    "mecha-cat-studio",
    "mirror-lake-ribbon",
    "moonlit-immortal",
    NEED_FOR_SPEED_THEME_ID,
    NEED_FOR_SPEED_DARK_THEME_ID,
    "neon-star-hunter",
    OBSIDIAN_GLASS_THEME_ID,
    "peach-blush",
    PORCELAIN_GLASS_THEME_ID,
    "potion-workshop",
    QQ_2009_THEME_ID,
    QQ_2009_DARK_THEME_ID,
    QQ_SPEED_THEME_ID,
    QQ_SPEED_DARK_THEME_ID,
    QQ_XUANWU_THEME_ID,
    AUDITION_THEME_ID,
    QQ_XUANWU_DARK_THEME_ID,
    AUDITION_DARK_THEME_ID,
    "shanhai-nexus",
    SHIJU_THEME_ID,
    MONOCHROME_THEME_ID,
    "soft-moss",
    "starcap-teemo",
    "tahoe-beach-dawn",
    "tahoe-beach-day",
    "tahoe-beach-dusk",
    "tahoe-beach-night",
    "tahoe-dark",
    "tahoe-light",
    TTPLAYER_CLASSIC_THEME_ID,
    TTPLAYER_CLASSIC_DARK_THEME_ID,
    "vanilla-sky",
    "velvet-plum",
    WECHAT_THEME_ID,
    WECHAT_DARK_THEME_ID,
    WINDOWS_7_AERO_THEME_ID,
    WINDOWS_7_AERO_DARK_THEME_ID,
    WINDOWS_7_GLASS_THEME_ID,
    WINDOWS_7_GLASS_DARK_THEME_ID,
    WINDOWS_XP_BLISS_THEME_ID,
    WINDOWS_XP_BLISS_DARK_THEME_ID,
    WINDOWS_XP_CLASSIC_THEME_ID,
    WINDOWS_XP_CLASSIC_DARK_THEME_ID,
];

const TAHOE_PRESET_IDS: &[&str] = &[
    "tahoe-beach-dawn",
    "tahoe-beach-day",
    "tahoe-beach-dusk",
    "tahoe-beach-night",
    "tahoe-dark",
    "tahoe-light",
];

const ALLOWED_ICON_FAMILIES: &[&str] = &["feather", "bootstrap", "shiju-glass"];

fn presets_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("assets/presets")
}

fn assert_asset_exists(dir: &Path, field: &str, name: Option<&str>) {
    let Some(name) = name else {
        return;
    };
    let path = dir.join(name);
    assert!(
        path.is_file(),
        "preset `{}` declares {field}={name} but file missing at {}",
        dir.file_name().and_then(|s| s.to_str()).unwrap_or("?"),
        path.display()
    );
}

#[test]
fn bundled_preset_packages_validate_and_assets_exist() {
    let root = presets_root();
    assert!(root.is_dir(), "expected presets directory at {}", root.display());

    let mut found = BTreeSet::new();
    for entry in fs::read_dir(&root).expect("read presets root") {
        let entry = entry.expect("read preset entry");
        if !entry.file_type().expect("file type").is_dir() {
            continue;
        }
        let id = entry.file_name().to_string_lossy().into_owned();
        let theme_path = entry.path().join("theme.json");
        assert!(
            theme_path.is_file(),
            "missing theme.json for preset `{id}` at {}",
            theme_path.display()
        );
        let raw = fs::read_to_string(&theme_path).expect("read theme.json");
        let definition: ThemeDefinition = serde_json::from_str(&raw)
            .unwrap_or_else(|err| panic!("deserialize theme.json for `{id}` failed: {err}\n{raw}"));
        assert_eq!(definition.id, id, "theme.json id must match directory name");
        definition.validate().unwrap_or_else(|err| panic!("validate `{id}` failed: {err}"));

        // WCAG AA text-on-background readability guardrail for all bundled themes.
        let bg = parse_rrggbb(&definition.palette.background).expect("valid background hex");
        let text = parse_rrggbb(&definition.palette.text).expect("valid text hex");
        let contrast = text.relative_contrast(bg);
        assert!(
            contrast >= 4.5,
            "preset `{id}` text/background contrast {contrast:.2}:1 is below WCAG AA 4.5:1"
        );

        let (style, backdrop) = if id == WINDOWS_XP_CLASSIC_THEME_ID {
            (GlassStyle::Solid, WindowBackdropPreference::None)
        } else {
            (GlassStyle::Liquid, WindowBackdropPreference::LiquidGlass)
        };
        assert_eq!(definition.chrome.glass_style, Some(style), "{id}");
        assert_eq!(definition.chrome.window_backdrop, Some(backdrop), "{id}");
        let icon_family = definition
            .icons
            .family
            .as_deref()
            .unwrap_or_else(|| panic!("preset `{id}` must declare icons.family"));
        assert!(
            ALLOWED_ICON_FAMILIES.contains(&icon_family),
            "preset `{id}` has unexpected icons.family `{icon_family}`"
        );

        assert_asset_exists(&entry.path(), "cover", definition.assets.cover.as_deref());
        assert_asset_exists(&entry.path(), "background", definition.assets.background.as_deref());
        assert_asset_exists(&entry.path(), "chat_header", definition.assets.chat_header.as_deref());
        assert_asset_exists(&entry.path(), "chat_body", definition.assets.chat_body.as_deref());
        assert_asset_exists(&entry.path(), "chat_input", definition.assets.chat_input.as_deref());
        assert_asset_exists(&entry.path(), "sidebar_bg", definition.assets.sidebar_bg.as_deref());
        assert_asset_exists(
            &entry.path(),
            "composer_rim_texture",
            definition.assets.composer_rim_texture.as_deref(),
        );

        if id == MONOCHROME_THEME_ID {
            assert!(definition.assets.is_empty(), "monochrome uses only the palette");
        } else {
            assert!(definition.assets.cover.is_some(), "preset `{id}` must declare cover");
            assert!(
                definition.assets.background.is_some(),
                "preset `{id}` must declare background"
            );
        }

        if id == OBSIDIAN_GLASS_THEME_ID || id == PORCELAIN_GLASS_THEME_ID {
            assert!(
                definition.assets.sidebar_bg.is_some(),
                "flagship preset `{id}` must declare sidebar_bg"
            );
            assert!(
                definition.assets.composer_rim_texture.is_some(),
                "flagship preset `{id}` must declare composer_rim_texture"
            );
            assert_eq!(definition.icons.family.as_deref(), Some("feather"));
            assert_eq!(
                definition.chrome.window_backdrop,
                Some(WindowBackdropPreference::LiquidGlass)
            );
        }

        if TAHOE_PRESET_IDS.contains(&id.as_str()) {
            assert_eq!(
                definition.chrome.glass_style,
                Some(GlassStyle::Liquid),
                "tahoe preset `{id}` must use liquid glass"
            );
            assert!(
                definition.assets.composer_rim_texture.is_some(),
                "tahoe preset `{id}` must declare composer_rim_texture"
            );
            let blur = definition.chrome.blur_radius_px.unwrap_or(0);
            assert!(
                (24..=28).contains(&blur),
                "tahoe preset `{id}` blur_radius_px={blur} must be in 24..=28"
            );
            let spec = definition.chrome.specular_intensity.unwrap_or(0);
            assert!(
                (75..=88).contains(&spec),
                "tahoe preset `{id}` specular_intensity={spec} must be in 75..=88"
            );
            assert_eq!(
                definition.chrome.window_backdrop,
                Some(WindowBackdropPreference::LiquidGlass)
            );
            assert_eq!(definition.icons.family.as_deref(), Some("feather"));
        }

        found.insert(id);
    }

    let expected: BTreeSet<String> =
        EXPECTED_PRESET_IDS.iter().map(|id| (*id).to_string()).collect();
    assert_eq!(
        found,
        expected,
        "expected exactly {} bundled presets, found {}",
        expected.len(),
        found.len()
    );
    assert_eq!(found.len(), 66, "bundled preset catalog must contain 66 presets");
    println!("validated {} presets: {:?}", found.len(), found);
}

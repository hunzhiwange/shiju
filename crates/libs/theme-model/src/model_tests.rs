use std::collections::BTreeMap;

use super::{
    AmbientGlowStyle, ChromeDensity, GlassStyle, IconStrokeStyle, IconTintMode, MAX_BLUR_RADIUS_PX,
    MAX_HAIRLINE_ALPHA, MAX_ICON_TOKEN_LEN, MAX_SIDEBAR_FADE_PX, MAX_SPECULAR_INTENSITY,
    ThemeAssets, ThemeChrome, ThemeDefinition, ThemeIconSource, ThemeIcons, ThemePaletteHex,
    WindowBackdropPreference,
};

fn valid_palette() -> ThemePaletteHex {
    ThemePaletteHex {
        background: "#1a1a1a".to_string(),
        text: "#f5f5f5".to_string(),
        primary: "#3b82f6".to_string(),
        success: "#22c55e".to_string(),
        warning: "#f59e0b".to_string(),
        danger: "#ef4444".to_string(),
    }
}

fn base_definition() -> ThemeDefinition {
    ThemeDefinition {
        id: "ok-theme".to_string(),
        name: "Ok".to_string(),
        tagline: None,
        palette: valid_palette(),
        assets: ThemeAssets::default(),
        chrome: ThemeChrome::default(),
        icons: ThemeIcons::default(),
    }
}

#[test]
fn theme_definition_rejects_invalid_id() {
    let definition = ThemeDefinition {
        id: "Bad_ID!".to_string(),
        name: "Broken".to_string(),
        tagline: None,
        palette: valid_palette(),
        assets: ThemeAssets::default(),
        chrome: ThemeChrome::default(),
        icons: ThemeIcons::default(),
    };
    assert!(definition.validate().is_err());
}

#[test]
fn theme_definition_truncates_name_and_tagline() {
    let long_name = "n".repeat(100);
    let long_tagline = "t".repeat(200);
    let mut definition = ThemeDefinition {
        id: "ok-theme".to_string(),
        name: long_name,
        tagline: Some(long_tagline),
        palette: valid_palette(),
        assets: ThemeAssets::default(),
        chrome: ThemeChrome::default(),
        icons: ThemeIcons::default(),
    };
    definition.normalize();
    definition.validate().expect("normalized definition should validate");
    assert_eq!(definition.name.chars().count(), 80);
    assert_eq!(definition.tagline.as_ref().map(|s| s.chars().count()), Some(160));
}

#[test]
fn theme_definition_accepts_assets_and_chrome() {
    let definition = ThemeDefinition {
        assets: ThemeAssets {
            cover: Some("cover.png".to_string()),
            background: Some("background.webp".to_string()),
            chat_header: Some("chat_header.png".to_string()),
            chat_body: Some("chat_body.jpg".to_string()),
            chat_input: Some("chat_input.webp".to_string()),
            sidebar_bg: Some("sidebar_bg.webp".to_string()),
            composer_rim_texture: Some("composer_rim_texture.webp".to_string()),
        },
        chrome: ThemeChrome {
            input_bg: Some("#111827".to_string()),
            input_border: Some("#374151".to_string()),
            input_text: Some("#f9fafb".to_string()),
            panel_bg: Some("#1f2937".to_string()),
            panel_border: Some("#4b5563".to_string()),
            button_bg: Some("#2563eb".to_string()),
            button_text: Some("#ffffff".to_string()),
            radius_px: Some(12),
            panel_alpha: Some(200),
            chat_header_alpha: Some(180),
            chat_body_alpha: Some(200),
            chat_input_alpha: Some(220),
            chat_header_image_fit: Some("contain".to_string()),
            chat_body_image_fit: Some("fill".to_string()),
            chat_input_image_fit: Some("scale_down".to_string()),
            ..ThemeChrome::default()
        },
        ..base_definition()
    };
    definition.validate().expect("definition with assets and chrome should validate");
}

#[test]
fn theme_chrome_accepts_per_zone_image_fit() {
    let definition = ThemeDefinition {
        chrome: ThemeChrome {
            chat_header_image_fit: Some("contain".to_string()),
            chat_body_image_fit: Some("fill".to_string()),
            chat_input_image_fit: Some("none".to_string()),
            ..ThemeChrome::default()
        },
        ..base_definition()
    };
    definition.validate().expect("per-zone image fit should validate");
    assert_eq!(definition.chrome.chat_header_image_fit.as_deref(), Some("contain"));
    assert_eq!(definition.chrome.chat_body_image_fit.as_deref(), Some("fill"));
    assert_eq!(definition.chrome.chat_input_image_fit.as_deref(), Some("none"));

    let json = serde_json::to_value(&definition).expect("serialize");
    let appearance = json.get("appearance").expect("appearance object");
    assert!(json.get("chrome").is_none(), "new theme JSON must not serialize legacy `chrome`");
    assert!(
        appearance.get("panel_image_fit").is_none(),
        "global panel_image_fit must not be serialized"
    );
    assert_eq!(appearance["chat_header_image_fit"], "contain");
    assert_eq!(appearance["chat_body_image_fit"], "fill");
    assert_eq!(appearance["chat_input_image_fit"], "none");
}

#[test]
fn theme_chrome_folds_legacy_panel_image_fit_into_zones() {
    let json = r##"{
        "id": "legacy-fit",
        "name": "Legacy Fit",
        "palette": {
            "background": "#1a1a1a",
            "text": "#f5f5f5",
            "primary": "#3b82f6",
            "success": "#22c55e",
            "warning": "#f59e0b",
            "danger": "#ef4444"
        },
        "appearance": {
            "panel_image_fit": "contain"
        }
    }"##;
    let definition: ThemeDefinition =
        serde_json::from_str(json).expect("legacy panel_image_fit should deserialize");
    assert_eq!(definition.chrome.chat_header_image_fit.as_deref(), Some("contain"));
    assert_eq!(definition.chrome.chat_body_image_fit.as_deref(), Some("contain"));
    assert_eq!(definition.chrome.chat_input_image_fit.as_deref(), Some("contain"));
    definition.validate().expect("folded legacy fit should validate");

    let mixed = r##"{
        "id": "mixed-fit",
        "name": "Mixed Fit",
        "palette": {
            "background": "#1a1a1a",
            "text": "#f5f5f5",
            "primary": "#3b82f6",
            "success": "#22c55e",
            "warning": "#f59e0b",
            "danger": "#ef4444"
        },
        "appearance": {
            "panel_image_fit": "contain",
            "chat_header_image_fit": "fill"
        }
    }"##;
    let mixed_def: ThemeDefinition =
        serde_json::from_str(mixed).expect("mixed legacy + zone fit should deserialize");
    assert_eq!(
        mixed_def.chrome.chat_header_image_fit.as_deref(),
        Some("fill"),
        "explicit zone fit must win over legacy"
    );
    assert_eq!(mixed_def.chrome.chat_body_image_fit.as_deref(), Some("contain"));
    assert_eq!(mixed_def.chrome.chat_input_image_fit.as_deref(), Some("contain"));
}

#[test]
fn theme_definition_rejects_invalid_zone_image_fit() {
    let mut definition = base_definition();
    definition.chrome.chat_body_image_fit = Some("stretch".to_string());
    let err = definition.validate().expect_err("unknown zone image fit should be rejected");
    assert!(
        err.to_string().contains("image_fit") || err.to_string().contains("stretch"),
        "unexpected error: {err}"
    );

    definition.chrome.chat_body_image_fit = None;
    definition.chrome.chat_header_image_fit = Some("stretch".to_string());
    assert!(definition.validate().is_err());

    definition.chrome.chat_header_image_fit = None;
    definition.chrome.chat_input_image_fit = Some("stretch".to_string());
    assert!(definition.validate().is_err());
}

#[test]
fn theme_definition_rejects_invalid_asset_name() {
    let mut definition = base_definition();
    definition.assets.cover = Some("../cover.png".to_string());
    let err = definition.validate().expect_err("relative path traversal should be rejected");
    assert!(
        err.to_string().contains("cover") || err.to_string().contains("asset"),
        "error should mention the invalid asset: {err}"
    );

    definition.assets.cover = Some("/abs/cover.png".to_string());
    assert!(definition.validate().is_err());

    definition.assets.cover = Some("subdir/cover.png".to_string());
    assert!(definition.validate().is_err());

    definition.assets.cover = Some("cover.png".to_string());
    definition.assets.sidebar_bg = Some("../sidebar.webp".to_string());
    assert!(definition.validate().is_err());

    definition.assets.sidebar_bg = Some("nested/sidebar.webp".to_string());
    assert!(definition.validate().is_err());

    definition.assets.sidebar_bg = Some("sidebar.webp".to_string());
    definition.assets.composer_rim_texture = Some("/abs/rim.webp".to_string());
    assert!(definition.validate().is_err());

    definition.assets.composer_rim_texture = Some(String::new());
    assert!(definition.validate().is_err());

    definition.assets.composer_rim_texture = Some("rim.webp".to_string());
    definition.chrome.input_bg = Some("not-a-color".to_string());
    assert!(definition.validate().is_err());
}

#[test]
fn theme_definition_deserializes_without_optional_sections() {
    let json = r##"{
        "id": "legacy-theme",
        "name": "Legacy",
        "palette": {
            "background": "#1a1a1a",
            "text": "#f5f5f5",
            "primary": "#3b82f6",
            "success": "#22c55e",
            "warning": "#f59e0b",
            "danger": "#ef4444"
        }
    }"##;
    let definition: ThemeDefinition =
        serde_json::from_str(json).expect("theme.json without optional sections should load");
    assert_eq!(definition.assets, ThemeAssets::default());
    assert_eq!(definition.chrome, ThemeChrome::default());
    assert_eq!(definition.icons, ThemeIcons::default());
    assert!(definition.assets.is_empty());
    assert!(definition.chrome.is_empty());
    assert!(definition.icons.is_empty());
    definition.validate().expect("legacy definition should validate");

    let serialized = serde_json::to_value(&definition).expect("serialize minimal legacy theme");
    assert!(serialized.get("assets").is_none(), "empty assets must be omitted");
    assert!(serialized.get("appearance").is_none(), "empty appearance must be omitted");
    assert!(serialized.get("icons").is_none(), "empty icons must be omitted");
    assert!(serialized.get("tagline").is_none(), "empty tagline must be omitted");
}

#[test]
fn glass_and_icon_enums_roundtrip_and_parse() {
    assert_eq!(GlassStyle::default(), GlassStyle::Liquid);
    for style in GlassStyle::ALL {
        let json = serde_json::to_string(style).expect("serialize GlassStyle");
        let parsed: GlassStyle = serde_json::from_str(&json).expect("deserialize GlassStyle");
        assert_eq!(*style, parsed);
        assert_eq!(GlassStyle::parse(style.as_str()), Some(*style));
        assert_eq!(style.to_string().parse::<GlassStyle>().expect("from_str"), *style);
    }
    assert!(GlassStyle::parse("unknown").is_none());
    assert!("unknown".parse::<GlassStyle>().is_err());

    assert_eq!(AmbientGlowStyle::default(), AmbientGlowStyle::None);
    assert_eq!(
        serde_json::to_value(AmbientGlowStyle::FrostStardust).expect("serialize"),
        "frost_stardust"
    );
    for glow in AmbientGlowStyle::ALL {
        let json = serde_json::to_string(glow).expect("serialize AmbientGlowStyle");
        let parsed: AmbientGlowStyle =
            serde_json::from_str(&json).expect("deserialize AmbientGlowStyle");
        assert_eq!(*glow, parsed);
        assert_eq!(AmbientGlowStyle::parse(glow.as_str()), Some(*glow));
        assert_eq!(glow.to_string().parse::<AmbientGlowStyle>().expect("from_str"), *glow);
    }
    assert!(AmbientGlowStyle::parse("sparkle").is_none());

    assert_eq!(WindowBackdropPreference::default(), WindowBackdropPreference::LiquidGlass);
    assert_eq!(
        serde_json::to_value(WindowBackdropPreference::LiquidGlass).expect("serialize"),
        "liquid_glass"
    );
    for backdrop in WindowBackdropPreference::ALL {
        let json = serde_json::to_string(backdrop).expect("serialize WindowBackdropPreference");
        let parsed: WindowBackdropPreference =
            serde_json::from_str(&json).expect("deserialize WindowBackdropPreference");
        assert_eq!(*backdrop, parsed);
        assert_eq!(WindowBackdropPreference::parse(backdrop.as_str()), Some(*backdrop));
        assert_eq!(
            backdrop.to_string().parse::<WindowBackdropPreference>().expect("from_str"),
            *backdrop
        );
    }
    assert!(WindowBackdropPreference::parse("blur").is_none());

    assert_eq!(ChromeDensity::default(), ChromeDensity::Balanced);
    for density in ChromeDensity::ALL {
        let json = serde_json::to_string(density).expect("serialize ChromeDensity");
        let parsed: ChromeDensity = serde_json::from_str(&json).expect("deserialize ChromeDensity");
        assert_eq!(*density, parsed);
        assert_eq!(ChromeDensity::parse(density.as_str()), Some(*density));
        assert_eq!(density.to_string().parse::<ChromeDensity>().expect("from_str"), *density);
    }
    assert!(ChromeDensity::parse("dense").is_none());

    assert_eq!(IconStrokeStyle::default(), IconStrokeStyle::Regular);
    for stroke in IconStrokeStyle::ALL {
        let json = serde_json::to_string(stroke).expect("serialize IconStrokeStyle");
        let parsed: IconStrokeStyle =
            serde_json::from_str(&json).expect("deserialize IconStrokeStyle");
        assert_eq!(*stroke, parsed);
        assert_eq!(IconStrokeStyle::parse(stroke.as_str()), Some(*stroke));
        assert_eq!(stroke.to_string().parse::<IconStrokeStyle>().expect("from_str"), *stroke);
    }
    assert!(IconStrokeStyle::parse("heavy").is_none());

    assert_eq!(IconTintMode::default(), IconTintMode::Monochrome);
    assert_eq!(
        serde_json::to_value(IconTintMode::AdaptiveGlass).expect("serialize"),
        "adaptive_glass"
    );
    for tint in IconTintMode::ALL {
        let json = serde_json::to_string(tint).expect("serialize IconTintMode");
        let parsed: IconTintMode = serde_json::from_str(&json).expect("deserialize IconTintMode");
        assert_eq!(*tint, parsed);
        assert_eq!(IconTintMode::parse(tint.as_str()), Some(*tint));
        assert_eq!(tint.to_string().parse::<IconTintMode>().expect("from_str"), *tint);
    }
    assert!(IconTintMode::parse("rainbow").is_none());
}

#[test]
fn full_glass_assets_and_icons_roundtrip() {
    let mut overrides = BTreeMap::new();
    overrides.insert("nav.home".to_string(), ThemeIconSource::named("feather", "home"));
    overrides
        .insert("composer.send".to_string(), ThemeIconSource::asset("icons/composer.send.svg"));

    let definition = ThemeDefinition {
        id: "obsidian-glass".to_string(),
        name: "Obsidian Glass".to_string(),
        tagline: Some("Deep obsidian frosted glass".to_string()),
        palette: valid_palette(),
        assets: ThemeAssets {
            cover: Some("cover.webp".to_string()),
            background: Some("background.webp".to_string()),
            sidebar_bg: Some("sidebar_bg.webp".to_string()),
            composer_rim_texture: Some("composer_rim_texture.webp".to_string()),
            ..ThemeAssets::default()
        },
        chrome: ThemeChrome {
            glass_style: Some(GlassStyle::Obsidian),
            blur_radius_px: Some(MAX_BLUR_RADIUS_PX),
            specular_intensity: Some(MAX_SPECULAR_INTENSITY),
            hairline_alpha: Some(MAX_HAIRLINE_ALPHA),
            ambient_glow: Some(AmbientGlowStyle::FrostStardust),
            window_backdrop: Some(WindowBackdropPreference::Vibrancy),
            sidebar_alpha: Some(216),
            topbar_alpha: Some(204),
            modal_alpha: Some(240),
            sidebar_fade_px: Some(MAX_SIDEBAR_FADE_PX),
            chrome_density: Some(ChromeDensity::Minimal),
            ..ThemeChrome::default()
        },
        icons: ThemeIcons {
            family: Some("shiju-glass".to_string()),
            stroke_style: Some(IconStrokeStyle::Thin),
            tint_mode: Some(IconTintMode::AdaptiveGlass),
            overrides,
        },
    };

    assert!(!definition.assets.is_empty());
    assert!(!definition.chrome.is_empty());
    assert!(!definition.icons.is_empty());
    definition.validate().expect("full glass and icon definition should validate");

    let value = serde_json::to_value(&definition).expect("serialize full theme");
    assert_eq!(value["assets"]["sidebar_bg"], "sidebar_bg.webp");
    assert_eq!(value["assets"]["composer_rim_texture"], "composer_rim_texture.webp");
    assert_eq!(value["appearance"]["glass_style"], "obsidian");
    assert_eq!(value["appearance"]["blur_radius_px"], MAX_BLUR_RADIUS_PX);
    assert_eq!(value["appearance"]["specular_intensity"], MAX_SPECULAR_INTENSITY);
    assert_eq!(value["appearance"]["hairline_alpha"], MAX_HAIRLINE_ALPHA);
    assert_eq!(value["appearance"]["ambient_glow"], "frost_stardust");
    assert_eq!(value["appearance"]["window_backdrop"], "vibrancy");
    assert_eq!(value["appearance"]["sidebar_alpha"], 216);
    assert_eq!(value["appearance"]["topbar_alpha"], 204);
    assert_eq!(value["appearance"]["modal_alpha"], 240);
    assert_eq!(value["appearance"]["sidebar_fade_px"], MAX_SIDEBAR_FADE_PX);
    assert_eq!(value["appearance"]["chrome_density"], "minimal");
    assert_eq!(value["icons"]["family"], "shiju-glass");
    assert_eq!(value["icons"]["stroke_style"], "thin");
    assert_eq!(value["icons"]["tint_mode"], "adaptive_glass");
    assert_eq!(value["icons"]["overrides"]["composer.send"], "icons/composer.send.svg");
    assert_eq!(value["icons"]["overrides"]["nav.home"], "feather:home");

    let json = serde_json::to_string(&definition).expect("serialize to string");
    let decoded: ThemeDefinition = serde_json::from_str(&json).expect("deserialize roundtrip");
    assert_eq!(decoded, definition);
    decoded.validate().expect("roundtripped definition should validate");
}

#[test]
fn theme_icon_source_supports_compact_and_structured_json() {
    let named_compact: ThemeIconSource =
        serde_json::from_str(r#""feather:arrow-up""#).expect("compact named");
    assert_eq!(named_compact.as_named(), Some(("feather", "arrow-up")));
    assert_eq!(named_compact.as_asset_path(), None);
    assert_eq!(named_compact.to_string(), "feather:arrow-up");
    assert_eq!(named_compact.to_spec_string(), "feather:arrow-up");
    named_compact.validate().expect("valid named source");

    let named_obj: ThemeIconSource =
        serde_json::from_str(r#"{"family":"feather","name":"arrow-up"}"#).expect("object named");
    assert_eq!(named_obj, named_compact);

    let asset_compact: ThemeIconSource =
        serde_json::from_str(r#""icons/composer.send.svg""#).expect("compact asset");
    assert_eq!(asset_compact.as_asset_path(), Some("icons/composer.send.svg"));
    assert_eq!(asset_compact.as_named(), None);
    assert_eq!(asset_compact.to_string(), "icons/composer.send.svg");
    asset_compact.validate().expect("valid asset source");

    let asset_obj: ThemeIconSource =
        serde_json::from_str(r#"{"path":"icons/composer.send.svg"}"#).expect("object asset");
    assert_eq!(asset_obj, asset_compact);

    assert_eq!(
        "feather:arrow-up".parse::<ThemeIconSource>().expect("from_str named"),
        named_compact
    );
    assert_eq!(
        "icons/composer.send.svg".parse::<ThemeIconSource>().expect("from_str asset"),
        asset_compact
    );
    assert!("../evil.svg".parse::<ThemeIconSource>().is_err());
}

#[test]
fn theme_definition_normalizes_icon_family() {
    let mut definition = base_definition();
    definition.icons.family = Some("  Feather  ".to_string());
    definition.normalize();
    assert_eq!(definition.icons.family.as_deref(), Some("feather"));
    definition.validate().expect("normalized icon family should validate");

    definition.icons.family = Some("   ".to_string());
    definition.normalize();
    assert_eq!(definition.icons.family, None);
    assert!(definition.icons.is_empty());
}

#[test]
fn theme_definition_rejects_out_of_range_glass_parameters() {
    let mut def = base_definition();
    def.chrome.blur_radius_px = Some(0);
    def.chrome.specular_intensity = Some(0);
    def.chrome.hairline_alpha = Some(0);
    def.chrome.sidebar_fade_px = Some(0);
    def.validate().expect("zero lower bounds should be valid");

    let mut bad_blur = base_definition();
    bad_blur.chrome.blur_radius_px = Some(MAX_BLUR_RADIUS_PX + 1);
    let err = bad_blur.validate().expect_err("blur_radius_px > 48 must fail");
    assert!(err.to_string().contains("blur_radius_px"), "unexpected error: {err}");

    let mut bad_specular = base_definition();
    bad_specular.chrome.specular_intensity = Some(MAX_SPECULAR_INTENSITY + 1);
    let err = bad_specular.validate().expect_err("specular_intensity > 100 must fail");
    assert!(err.to_string().contains("specular_intensity"), "unexpected error: {err}");

    let mut bad_hairline = base_definition();
    bad_hairline.chrome.hairline_alpha = Some(MAX_HAIRLINE_ALPHA + 1);
    let err = bad_hairline.validate().expect_err("hairline_alpha > 100 must fail");
    assert!(err.to_string().contains("hairline_alpha"), "unexpected error: {err}");

    let mut bad_fade = base_definition();
    bad_fade.chrome.sidebar_fade_px = Some(MAX_SIDEBAR_FADE_PX + 1);
    let err = bad_fade.validate().expect_err("sidebar_fade_px > 120 must fail");
    assert!(err.to_string().contains("sidebar_fade_px"), "unexpected error: {err}");
}

#[test]
fn theme_definition_rejects_invalid_icon_slots_and_path_traversal() {
    for bad_family in ["", "Feather", "bad family", "../feather", ".feather"] {
        let mut def = base_definition();
        def.icons.family = Some(bad_family.to_string());
        assert!(def.validate().is_err(), "expected invalid icon family `{bad_family}` to fail");
    }
    let mut too_long_family = base_definition();
    too_long_family.icons.family = Some("a".repeat(MAX_ICON_TOKEN_LEN + 1));
    assert!(too_long_family.validate().is_err());

    for bad_slot in ["", "Nav.Home", "nav/home", "..", ".hidden", "nav..home", "bad slot"] {
        let mut def = base_definition();
        def.icons.overrides.insert(bad_slot.to_string(), ThemeIconSource::named("feather", "home"));
        assert!(def.validate().is_err(), "expected invalid slot key `{bad_slot}` to fail");
    }
    let mut too_long_slot = base_definition();
    too_long_slot
        .icons
        .overrides
        .insert("s".repeat(MAX_ICON_TOKEN_LEN + 1), ThemeIconSource::named("feather", "home"));
    assert!(too_long_slot.validate().is_err());

    for bad_asset in [
        "../evil.svg",
        "icons/../evil.svg",
        "icons/a/b.svg",
        "icons/a.png",
        "icons/a.SVG",
        "/icons/a.svg",
        r"icons\a.svg",
        r"C:\evil.svg",
        "icons/.svg",
        "icons/.hidden.svg",
        "icons/a..b.svg",
        "icons/Upper.svg",
        "plain.svg",
        "",
    ] {
        let json = format!(
            r##"{{
                "id": "bad-icon-asset",
                "name": "Bad Icon Asset",
                "palette": {{
                    "background": "#1a1a1a",
                    "text": "#f5f5f5",
                    "primary": "#3b82f6",
                    "success": "#22c55e",
                    "warning": "#f59e0b",
                    "danger": "#ef4444"
                }},
                "icons": {{
                    "overrides": {{
                        "composer.send": {}
                    }}
                }}
            }}"##,
            serde_json::to_string(bad_asset).expect("quote bad asset")
        );
        let def: ThemeDefinition =
            serde_json::from_str(&json).expect("deserialization should produce candidate");
        assert!(def.validate().is_err(), "expected invalid icon asset `{bad_asset}` to fail");
    }

    for (bad_family, bad_name) in [
        ("", "send"),
        ("feather", ""),
        ("Feather", "send"),
        ("feather", "Send"),
        ("feather", "send:extra"),
        ("feather", "a..b"),
    ] {
        let mut def = base_definition();
        def.icons
            .overrides
            .insert("composer.send".to_string(), ThemeIconSource::named(bad_family, bad_name));
        assert!(
            def.validate().is_err(),
            "expected invalid named icon `{bad_family}:{bad_name}` to fail"
        );
    }
}

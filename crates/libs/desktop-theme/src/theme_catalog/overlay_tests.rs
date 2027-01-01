use std::collections::BTreeMap;
use std::fs;

use iced::Theme;

use super::overlay::{
    builtin_overlay_slug, delete_builtin_overlay, load_builtin_overlay, resolve_builtin_appearance,
    save_builtin_overlay, save_builtin_overlay_with_sources,
};
use super::{
    ThemeAssetSources, ThemeAssets, ThemeChrome, ThemeDefinition, ThemeIconSource, ThemeIcons,
    ThemePaletteHex, resolve_app_theme_name, set_test_themes_root,
};

fn overlay_definition(slug: &str, name: &str, primary: &str) -> ThemeDefinition {
    ThemeDefinition {
        id: slug.to_string(),
        name: name.to_string(),
        tagline: None,
        palette: ThemePaletteHex {
            background: "#111111".to_string(),
            text: "#eeeeee".to_string(),
            primary: primary.to_string(),
            success: "#22c55e".to_string(),
            warning: "#f59e0b".to_string(),
            danger: "#ef4444".to_string(),
        },
        assets: ThemeAssets::default(),
        chrome: ThemeChrome::default(),
        icons: ThemeIcons::default(),
    }
}

fn with_temp_themes_root<T>(f: impl FnOnce(std::path::PathBuf) -> T) -> T {
    let temp = tempfile::tempdir().expect("tempdir");
    let root = temp.path().to_path_buf();
    set_test_themes_root(Some(root.clone()));
    let result = f(root);
    set_test_themes_root(None);
    result
}

#[test]
fn builtin_overlay_slug_is_stable_and_valid() {
    let slug = builtin_overlay_slug("Catppuccin Mocha");
    assert_eq!(slug, "catppuccin-mocha");
    assert_eq!(builtin_overlay_slug("Dark"), "dark");
}

#[test]
fn builtin_overlay_save_and_resolve_applies_patch() {
    with_temp_themes_root(|root| {
        let builtin_name = Theme::Dark.to_string();
        let slug = builtin_overlay_slug(&builtin_name);
        let patched = overlay_definition(&slug, &builtin_name, "#14b8a6");

        save_builtin_overlay(&root, &builtin_name, &patched).expect("save overlay");

        let overlay_path = root.join("overlays").join(&slug).join("theme.json");
        assert!(
            overlay_path.is_file(),
            "overlay theme.json should exist at {}",
            overlay_path.display()
        );

        let loaded =
            load_builtin_overlay(&root, &builtin_name).expect("load").expect("overlay present");
        assert_eq!(loaded.palette.primary, "#14b8a6");

        let resolved = resolve_app_theme_name(&builtin_name, None).expect("resolve builtin");
        assert_eq!(resolved.to_string(), builtin_name);
        assert_eq!(
            resolved.palette().primary,
            iced::Color::from_rgb8(0x14, 0xb8, 0xa6),
            "resolve must apply overlay primary color"
        );
        assert_ne!(
            resolved.palette(),
            Theme::Dark.palette(),
            "overlaid palette must differ from pure builtin"
        );
    });
}

#[test]
fn builtin_overlay_restore_clears_patch() {
    with_temp_themes_root(|root| {
        let builtin_name = Theme::Dark.to_string();
        let slug = builtin_overlay_slug(&builtin_name);
        let patched = overlay_definition(&slug, &builtin_name, "#14b8a6");
        save_builtin_overlay(&root, &builtin_name, &patched).expect("save overlay");

        delete_builtin_overlay(&root, &builtin_name).expect("restore default");

        let overlay_dir = root.join("overlays").join(&slug);
        assert!(!overlay_dir.exists(), "overlay directory must be removed after restore");
        assert!(
            load_builtin_overlay(&root, &builtin_name).expect("load").is_none(),
            "load must return None after restore"
        );

        let resolved = resolve_app_theme_name(&builtin_name, None).expect("resolve builtin");
        assert_eq!(resolved, Theme::Dark);
        assert_eq!(resolved.palette(), Theme::Dark.palette());
    });
}

#[test]
fn builtin_overlay_with_sources_persists_sidebar_rim_and_icon_overrides() {
    with_temp_themes_root(|root| {
        let fixtures = root.join("_fixtures");
        fs::create_dir_all(&fixtures).expect("fixtures");
        let png: &[u8] = &[
            0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a, 0x00, 0x00, 0x00, 0x0d, 0x49, 0x48,
            0x44, 0x52, 0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x01, 0x08, 0x02, 0x00, 0x00,
            0x00, 0x90, 0x77, 0x53, 0xde, 0x00, 0x00, 0x00, 0x0c, 0x49, 0x44, 0x41, 0x54, 0x08,
            0xd7, 0x63, 0xf8, 0xff, 0xff, 0x3f, 0x00, 0x05, 0xfe, 0x02, 0xfe, 0xdc, 0xcc, 0x59,
            0xe7, 0x00, 0x00, 0x00, 0x00, 0x49, 0x45, 0x4e, 0x44, 0xae, 0x42, 0x60, 0x82,
        ];
        let sidebar_src = fixtures.join("sidebar.png");
        let rim_src = fixtures.join("rim.png");
        let icon_src = fixtures.join("send.svg");
        fs::write(&sidebar_src, png).expect("write sidebar");
        fs::write(&rim_src, png).expect("write rim");
        fs::write(
            &icon_src,
            br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24"><path d="M4 12h16"/></svg>"#,
        )
        .expect("write svg");

        let mut icon_overrides = BTreeMap::new();
        icon_overrides.insert("composer.send".to_string(), icon_src);

        let builtin_name = Theme::Dark.to_string();
        let slug = builtin_overlay_slug(&builtin_name);
        let patched = overlay_definition(&slug, &builtin_name, "#38bdf8");

        let saved = save_builtin_overlay_with_sources(
            &root,
            &builtin_name,
            &patched,
            &ThemeAssetSources {
                sidebar_bg: Some(sidebar_src),
                composer_rim_texture: Some(rim_src),
                icon_overrides,
                ..ThemeAssetSources::default()
            },
        )
        .expect("save overlay with sources");

        assert_eq!(saved.assets.sidebar_bg.as_deref(), Some("sidebar_bg.png"));
        assert_eq!(saved.assets.composer_rim_texture.as_deref(), Some("composer_rim_texture.png"));
        assert_eq!(
            saved.icons.overrides.get("composer.send"),
            Some(&ThemeIconSource::asset("icons/composer.send.svg"))
        );

        let (_, skin) =
            resolve_builtin_appearance(&Theme::Dark, Some(&root)).expect("resolve appearance");
        let skin = skin.expect("overlay skin present");
        assert!(skin.sidebar_bg_path.as_ref().is_some_and(|p| p.is_file()));
        assert!(skin.composer_rim_texture_path.as_ref().is_some_and(|p| p.is_file()));
        assert!(skin.icon_asset_paths.get("composer.send").is_some_and(|p| p.is_file()));
    });
}

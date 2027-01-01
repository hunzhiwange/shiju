use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use super::ThemeStore;
use super::assets::ThemeAssetSources;
use theme_model::{
    ThemeAssets, ThemeChrome, ThemeDefinition, ThemeIconSource, ThemeIcons, ThemePaletteHex,
};

fn sample_definition(id: &str, name: &str) -> ThemeDefinition {
    ThemeDefinition {
        id: id.to_string(),
        name: name.to_string(),
        tagline: Some("a calm local palette".to_string()),
        palette: ThemePaletteHex {
            background: "#1e1e2e".to_string(),
            text: "#cdd6f4".to_string(),
            primary: "#89b4fa".to_string(),
            success: "#a6e3a1".to_string(),
            warning: "#f9e2af".to_string(),
            danger: "#f38ba8".to_string(),
        },
        assets: ThemeAssets::default(),
        chrome: ThemeChrome::default(),
        icons: ThemeIcons::default(),
    }
}

fn minimal_png_bytes() -> &'static [u8] {
    &[
        0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a, 0x00, 0x00, 0x00, 0x0d, 0x49, 0x48, 0x44,
        0x52, 0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x01, 0x08, 0x02, 0x00, 0x00, 0x00, 0x90,
        0x77, 0x53, 0xde, 0x00, 0x00, 0x00, 0x0c, 0x49, 0x44, 0x41, 0x54, 0x08, 0xd7, 0x63, 0xf8,
        0xff, 0xff, 0x3f, 0x00, 0x05, 0xfe, 0x02, 0xfe, 0xdc, 0xcc, 0x59, 0xe7, 0x00, 0x00, 0x00,
        0x00, 0x49, 0x45, 0x4e, 0x44, 0xae, 0x42, 0x60, 0x82,
    ]
}

fn minimal_jpeg_bytes() -> &'static [u8] {
    &[
        0xff, 0xd8, 0xff, 0xe0, 0x00, 0x10, 0x4a, 0x46, 0x49, 0x46, 0x00, 0x01, 0x01, 0x00, 0x00,
        0x01, 0x00, 0x01, 0x00, 0x00, 0xff, 0xd9,
    ]
}

fn minimal_svg_bytes(path_d: &str) -> Vec<u8> {
    format!(
        r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24"><path d="{path_d}"/></svg>"#
    )
    .into_bytes()
}

fn write_fixture(dir: &Path, name: &str, bytes: &[u8]) -> PathBuf {
    let path = dir.join(name);
    fs::write(&path, bytes).expect("write fixture");
    path
}

#[test]
fn theme_catalog_save_list_load_delete_roundtrip() {
    let temp = tempfile::tempdir().expect("tempdir");
    let store = ThemeStore::new(temp.path());

    let first = sample_definition("ocean-dusk", "Ocean Dusk");
    let second = sample_definition("forest", "Forest");

    store.save(&first).expect("save first");
    store.save(&second).expect("save second");

    let mut listed = store.list().expect("list");
    listed.sort_by(|a, b| a.id.cmp(&b.id));
    assert_eq!(listed.len(), 2);
    assert_eq!(listed[0].id, "forest");
    assert_eq!(listed[1].id, "ocean-dusk");
    assert_eq!(listed[1].name, "Ocean Dusk");
    assert_eq!(listed[1].tagline.as_deref(), Some("a calm local palette"));
    assert_eq!(listed[1].palette.primary, "#89b4fa");

    let loaded = store.load("ocean-dusk").expect("load");
    assert_eq!(loaded, first);

    store.delete("ocean-dusk").expect("delete");
    let remaining = store.list().expect("list after delete");
    assert_eq!(remaining.len(), 1);
    assert_eq!(remaining[0].id, "forest");
    assert!(store.load("ocean-dusk").is_err());
}

#[test]
fn theme_catalog_rejects_invalid_hex_color() {
    let temp = tempfile::tempdir().expect("tempdir");
    let store = ThemeStore::new(temp.path());

    let mut invalid = sample_definition("bad-color", "Bad Color");
    invalid.palette.primary = "89b4fa".to_string();

    let err = store.save(&invalid).expect_err("hashless hex must be rejected");
    assert!(
        err.to_string().to_lowercase().contains("color")
            || err.to_string().to_lowercase().contains("hex")
            || err.to_string().contains("#rrggbb"),
        "unexpected error: {err}"
    );
    assert!(store.list().expect("list").is_empty());
}

#[test]
fn theme_store_save_copies_cover_and_background() {
    let temp = tempfile::tempdir().expect("tempdir");
    let fixtures = temp.path().join("fixtures");
    fs::create_dir_all(&fixtures).expect("fixtures dir");
    let cover_src = write_fixture(&fixtures, "photo.png", minimal_png_bytes());
    let background_src = write_fixture(&fixtures, "wall.jpg", minimal_jpeg_bytes());

    let store = ThemeStore::new(temp.path().join("themes"));
    let definition = sample_definition("ocean-dusk", "Ocean Dusk");
    let sources = ThemeAssetSources {
        cover: Some(cover_src),
        background: Some(background_src),
        ..ThemeAssetSources::default()
    };

    let saved = store.save_with_sources(&definition, &sources).expect("save with image sources");

    assert_eq!(saved.assets.cover.as_deref(), Some("cover.png"));
    assert_eq!(saved.assets.background.as_deref(), Some("background.jpg"));

    let theme_dir = temp.path().join("themes").join("ocean-dusk");
    assert!(theme_dir.join("theme.json").is_file());
    assert!(theme_dir.join("cover.png").is_file());
    assert!(theme_dir.join("background.jpg").is_file());
    assert_eq!(fs::read(theme_dir.join("cover.png")).expect("read cover"), minimal_png_bytes());
    assert_eq!(
        fs::read(theme_dir.join("background.jpg")).expect("read background"),
        minimal_jpeg_bytes()
    );

    let loaded = store.load("ocean-dusk").expect("load");
    assert_eq!(loaded.assets, saved.assets);

    store.delete("ocean-dusk").expect("delete");
    assert!(!theme_dir.exists(), "delete must remove theme directory and assets");
}

#[test]
fn theme_store_save_copies_chat_panel_assets() {
    let temp = tempfile::tempdir().expect("tempdir");
    let fixtures = temp.path().join("fixtures");
    fs::create_dir_all(&fixtures).expect("fixtures dir");
    let header_src = write_fixture(&fixtures, "header.png", minimal_png_bytes());
    let body_src = write_fixture(&fixtures, "body.jpg", minimal_jpeg_bytes());
    let input_src = write_fixture(&fixtures, "input.webp", minimal_png_bytes());

    let store = ThemeStore::new(temp.path().join("themes"));
    let definition = sample_definition("panel-skin", "Panel Skin");
    let sources = ThemeAssetSources {
        cover: None,
        background: None,
        chat_header: Some(header_src),
        chat_body: Some(body_src),
        chat_input: Some(input_src),
        ..ThemeAssetSources::default()
    };

    let saved =
        store.save_with_sources(&definition, &sources).expect("save with chat panel image sources");

    assert_eq!(saved.assets.chat_header.as_deref(), Some("chat_header.png"));
    assert_eq!(saved.assets.chat_body.as_deref(), Some("chat_body.jpg"));
    assert_eq!(saved.assets.chat_input.as_deref(), Some("chat_input.webp"));

    let theme_dir = temp.path().join("themes").join("panel-skin");
    assert!(theme_dir.join("chat_header.png").is_file());
    assert!(theme_dir.join("chat_body.jpg").is_file());
    assert!(theme_dir.join("chat_input.webp").is_file());

    let loaded = store.load("panel-skin").expect("load");
    assert_eq!(loaded.assets.chat_header, saved.assets.chat_header);
    assert_eq!(loaded.assets.chat_body, saved.assets.chat_body);
    assert_eq!(loaded.assets.chat_input, saved.assets.chat_input);
}

#[test]
fn theme_store_save_copies_glass_textures_and_custom_icons() {
    let temp = tempfile::tempdir().expect("tempdir");
    let fixtures = temp.path().join("fixtures");
    fs::create_dir_all(&fixtures).expect("fixtures dir");
    let sidebar_src = write_fixture(&fixtures, "side.png", minimal_png_bytes());
    let rim_src = write_fixture(&fixtures, "rim.webp", minimal_jpeg_bytes());
    let send_svg_bytes = minimal_svg_bytes("M4 12h16");
    let send_icon_src = write_fixture(&fixtures, "send.svg", &send_svg_bytes);

    let store = ThemeStore::new(temp.path().join("themes"));
    let mut definition = sample_definition("obsidian-glass", "Obsidian Glass");
    definition
        .icons
        .overrides
        .insert("nav.home".to_string(), ThemeIconSource::named("feather", "home"));

    let mut icon_overrides = BTreeMap::new();
    icon_overrides.insert("composer.send".to_string(), send_icon_src);
    let sources = ThemeAssetSources {
        sidebar_bg: Some(sidebar_src),
        composer_rim_texture: Some(rim_src),
        icon_overrides,
        ..ThemeAssetSources::default()
    };

    let saved = store.save_with_sources(&definition, &sources).expect("save glass theme");
    assert_eq!(saved.assets.sidebar_bg.as_deref(), Some("sidebar_bg.png"));
    assert_eq!(saved.assets.composer_rim_texture.as_deref(), Some("composer_rim_texture.webp"));
    assert_eq!(
        saved.icons.overrides.get("composer.send"),
        Some(&ThemeIconSource::asset("icons/composer.send.svg"))
    );
    assert_eq!(
        saved.icons.overrides.get("nav.home"),
        Some(&ThemeIconSource::named("feather", "home"))
    );

    let theme_dir = temp.path().join("themes").join("obsidian-glass");
    assert_eq!(
        fs::read(theme_dir.join("sidebar_bg.png")).expect("read sidebar"),
        minimal_png_bytes()
    );
    assert_eq!(
        fs::read(theme_dir.join("composer_rim_texture.webp")).expect("read rim"),
        minimal_jpeg_bytes()
    );
    assert_eq!(
        fs::read(theme_dir.join("icons/composer.send.svg")).expect("read icon"),
        send_svg_bytes
    );

    let resolved = store
        .theme_icon_asset_path("obsidian-glass", "icons/composer.send.svg")
        .expect("resolve stored icon path");
    assert_eq!(resolved, theme_dir.join("icons/composer.send.svg"));

    let loaded = store.load("obsidian-glass").expect("load saved glass theme");
    assert_eq!(loaded, saved);
}

#[test]
fn theme_store_save_cleans_up_removed_and_replaced_custom_icons() {
    let temp = tempfile::tempdir().expect("tempdir");
    let fixtures = temp.path().join("fixtures");
    fs::create_dir_all(&fixtures).expect("fixtures dir");
    let send_src = write_fixture(&fixtures, "send.svg", &minimal_svg_bytes("M2 12h20"));
    let home_src = write_fixture(&fixtures, "home.svg", &minimal_svg_bytes("M3 10l9-7 9 7"));
    let outside_file = write_fixture(temp.path(), "outside.svg", &minimal_svg_bytes("M0 0h10"));

    let themes_root = temp.path().join("themes");
    let store = ThemeStore::new(&themes_root);
    let definition = sample_definition("obsidian-glass", "Obsidian Glass");

    let mut initial_icons = BTreeMap::new();
    initial_icons.insert("composer.send".to_string(), send_src);
    initial_icons.insert("nav.home".to_string(), home_src);
    let mut saved = store
        .save_with_sources(
            &definition,
            &ThemeAssetSources { icon_overrides: initial_icons, ..ThemeAssetSources::default() },
        )
        .expect("initial save");

    let theme_dir = themes_root.join("obsidian-glass");
    assert!(theme_dir.join("icons/composer.send.svg").is_file());
    assert!(theme_dir.join("icons/nav.home.svg").is_file());

    // Replace `nav.home` with a named icon; keep `composer.send` as custom SVG.
    saved.icons.overrides.insert("nav.home".to_string(), ThemeIconSource::named("feather", "home"));
    let updated = store.save_with_sources(&saved, &ThemeAssetSources::default()).expect("update 1");
    assert!(theme_dir.join("icons/composer.send.svg").is_file());
    assert!(!theme_dir.join("icons/nav.home.svg").exists());
    assert!(outside_file.is_file());

    // Remove the last custom SVG icon and verify `icons/` is cleaned up.
    let mut cleared = updated;
    cleared.icons.overrides.remove("composer.send");
    store.save(&cleared).expect("update 2");
    assert!(!theme_dir.join("icons/composer.send.svg").exists());
    assert!(!theme_dir.join("icons").exists());
    assert!(outside_file.is_file());
}

#[test]
fn theme_store_icon_asset_path_rejects_traversal_and_invalid_ids() {
    let temp = tempfile::tempdir().expect("tempdir");
    let store = ThemeStore::new(temp.path());

    assert!(store.theme_icon_asset_path("ocean", "icons/composer.send.svg").is_some());
    assert!(store.theme_icon_asset_path("../escape", "icons/composer.send.svg").is_none());
    assert!(store.theme_icon_asset_path("a/b", "icons/composer.send.svg").is_none());
    assert!(store.theme_icon_asset_path("ocean", "icons/../../escape.svg").is_none());
    assert!(store.theme_icon_asset_path("ocean", "/icons/composer.send.svg").is_none());
    assert!(store.theme_icon_asset_path("ocean", "icons/composer.send.png").is_none());
    assert!(store.theme_icon_asset_path("ocean", "composer.send.svg").is_none());
}

#[test]
fn theme_store_save_rejects_unsafe_icon_without_leaving_partial_dir() {
    let temp = tempfile::tempdir().expect("tempdir");
    let fixtures = temp.path().join("fixtures");
    fs::create_dir_all(&fixtures).expect("fixtures dir");
    let malicious_svg = write_fixture(
        &fixtures,
        "bad.svg",
        br#"<svg xmlns="http://www.w3.org/2000/svg"><script>alert(1)</script></svg>"#,
    );

    let themes_root = temp.path().join("themes");
    let store = ThemeStore::new(&themes_root);
    let definition = sample_definition("bad-icon", "Bad Icon");
    let mut icon_overrides = BTreeMap::new();
    icon_overrides.insert("composer.send".to_string(), malicious_svg);

    let err = store
        .save_with_sources(
            &definition,
            &ThemeAssetSources { icon_overrides, ..ThemeAssetSources::default() },
        )
        .expect_err("malicious svg must be rejected");
    assert!(err.to_string().to_lowercase().contains("script"), "unexpected error: {err}");
    assert!(!themes_root.join("bad-icon").exists());
    assert!(store.list().expect("list").is_empty());
}

#[test]
fn theme_store_save_rejects_unsupported_image() {
    let temp = tempfile::tempdir().expect("tempdir");
    let fixtures = temp.path().join("fixtures");
    fs::create_dir_all(&fixtures).expect("fixtures dir");
    let bad_src = write_fixture(&fixtures, "cover.gif", b"GIF89a");

    let themes_root = temp.path().join("themes");
    let store = ThemeStore::new(&themes_root);
    let definition = sample_definition("bad-image", "Bad Image");
    let sources = ThemeAssetSources {
        cover: Some(bad_src),
        background: None,
        ..ThemeAssetSources::default()
    };

    let err = store.save_with_sources(&definition, &sources).expect_err("gif must be rejected");
    assert!(
        err.to_string().to_lowercase().contains("unsupported")
            || err.to_string().to_lowercase().contains("image")
            || err.to_string().to_lowercase().contains("gif"),
        "unexpected error: {err}"
    );

    assert!(
        !themes_root.join("bad-image").exists(),
        "failed save must not leave a partial theme directory"
    );
    assert!(store.list().expect("list").is_empty());
}

#[cfg(unix)]
#[test]
fn theme_store_cleanup_and_path_resolution_do_not_traverse_symlink_icons_dir() {
    use std::os::unix::fs::symlink;

    let temp = tempfile::tempdir().expect("tempdir");
    let external_dir = temp.path().join("external");
    fs::create_dir_all(&external_dir).expect("external dir");
    let victim = write_fixture(&external_dir, "victim.svg", &minimal_svg_bytes("M1 1h22"));

    let themes_root = temp.path().join("themes");
    let store = ThemeStore::new(&themes_root);
    let definition = sample_definition("symlink-guard", "Symlink Guard");
    store.save(&definition).expect("initial save");

    let theme_icons_link = themes_root.join("symlink-guard/icons");
    symlink(&external_dir, &theme_icons_link).expect("symlink icons dir");

    assert!(store.theme_icon_asset_path("symlink-guard", "icons/victim.svg").is_none());

    store.save(&definition).expect("resave without custom icons");
    assert!(victim.is_file(), "cleanup must never delete files through a symlinked icons dir");
}

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use desktop_assets::assets::{Icon, clear_active_icon_overrides, get_icon};
use once_cell::sync::Lazy;
use parking_lot::Mutex;

use super::{ActiveThemeSkin, resolve_active_theme_skin, sync_active_theme_icons};
use crate::theme_catalog::{
    ThemeAssetSources, ThemeAssets, ThemeChrome, ThemeDefinition, ThemeIconSource, ThemeIcons,
    ThemePaletteHex, ThemeStore,
};

static ICON_SYNC_TEST_LOCK: Lazy<Mutex<()>> = Lazy::new(|| Mutex::new(()));

struct IconSyncGuard {
    _lock: parking_lot::MutexGuard<'static, ()>,
}

impl IconSyncGuard {
    fn acquire() -> Self {
        let lock = ICON_SYNC_TEST_LOCK.lock();
        clear_active_icon_overrides();
        Self { _lock: lock }
    }
}

impl Drop for IconSyncGuard {
    fn drop(&mut self) {
        clear_active_icon_overrides();
    }
}

fn sample_definition(id: &str) -> ThemeDefinition {
    ThemeDefinition {
        id: id.to_string(),
        name: "Wall Theme".to_string(),
        tagline: None,
        palette: ThemePaletteHex {
            background: "#0b1220".to_string(),
            text: "#e2e8f0".to_string(),
            primary: "#38bdf8".to_string(),
            success: "#22c55e".to_string(),
            warning: "#f59e0b".to_string(),
            danger: "#ef4444".to_string(),
        },
        assets: ThemeAssets::default(),
        chrome: ThemeChrome { input_bg: Some("#111827".to_string()), ..ThemeChrome::default() },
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

fn write_fixture(dir: &Path, name: &str, bytes: &[u8]) -> PathBuf {
    let path = dir.join(name);
    fs::write(&path, bytes).expect("write fixture");
    path
}

#[test]
fn resolve_active_theme_skin_sets_background_path_and_chrome() {
    let temp = tempfile::tempdir().expect("tempdir");
    let fixtures = temp.path().join("fixtures");
    fs::create_dir_all(&fixtures).expect("fixtures");
    let background_src = write_fixture(&fixtures, "wall.png", minimal_png_bytes());

    let store = ThemeStore::new(temp.path().join("themes"));
    let saved = store
        .save_with_sources(
            &sample_definition("wall-night"),
            &ThemeAssetSources {
                cover: None,
                background: Some(background_src),
                ..ThemeAssetSources::default()
            },
        )
        .expect("save");

    let skin = resolve_active_theme_skin(&store, "wall-night").expect("resolve");
    assert_eq!(skin.theme_id, "wall-night");
    assert_eq!(
        skin.background_path.as_ref().map(|p| p.file_name().and_then(|n| n.to_str())),
        Some(Some("background.png"))
    );
    assert!(
        skin.background_path.as_ref().is_some_and(|p| p.is_file()),
        "background file must exist"
    );
    assert_eq!(skin.chrome.input_bg.as_deref(), Some("#111827"));
    assert_eq!(saved.assets.background.as_deref(), Some("background.png"));
}

#[test]
fn resolve_active_theme_skin_missing_background_file_degrades() {
    let temp = tempfile::tempdir().expect("tempdir");
    let store = ThemeStore::new(temp.path().join("themes"));
    let mut definition = sample_definition("missing-wall");
    definition.assets.background = Some("background.png".to_string());
    store.save(&definition).expect("save json without image file");

    let skin = resolve_active_theme_skin(&store, "missing-wall").expect("resolve");
    assert!(skin.background_path.is_none());
    assert_eq!(skin.chrome.input_bg.as_deref(), Some("#111827"));
}

#[test]
fn active_theme_skin_from_definition_without_assets() {
    let temp = tempfile::tempdir().expect("tempdir");
    let store = ThemeStore::new(temp.path().join("themes"));
    let definition = sample_definition("plain");
    store.save(&definition).expect("save");
    let skin = ActiveThemeSkin::from_definition(&store, &definition);
    assert!(skin.background_path.is_none());
    assert!(skin.cover_path.is_none());
    assert!(skin.chat_header_path.is_none());
    assert!(skin.chat_body_path.is_none());
    assert!(skin.chat_input_path.is_none());
    assert!(skin.sidebar_bg_path.is_none());
    assert!(skin.composer_rim_texture_path.is_none());
    assert!(skin.icon_asset_paths.is_empty());
}

#[test]
fn active_theme_skin_resolves_chat_header_path() {
    let temp = tempfile::tempdir().expect("tempdir");
    let fixtures = temp.path().join("fixtures");
    fs::create_dir_all(&fixtures).expect("fixtures");
    let header_src = write_fixture(&fixtures, "header.png", minimal_png_bytes());

    let store = ThemeStore::new(temp.path().join("themes"));
    let saved = store
        .save_with_sources(
            &sample_definition("header-skin"),
            &ThemeAssetSources { chat_header: Some(header_src), ..ThemeAssetSources::default() },
        )
        .expect("save");

    let skin = resolve_active_theme_skin(&store, "header-skin").expect("resolve");
    assert_eq!(
        skin.chat_header_path.as_ref().map(|p| p.file_name().and_then(|n| n.to_str())),
        Some(Some("chat_header.png"))
    );
    assert!(
        skin.chat_header_path.as_ref().is_some_and(|p| p.is_file()),
        "chat header file must exist"
    );
    assert!(skin.chat_body_path.is_none());
    assert!(skin.chat_input_path.is_none());
    assert_eq!(saved.assets.chat_header.as_deref(), Some("chat_header.png"));
}

#[test]
fn active_theme_skin_missing_chat_header_file_degrades() {
    let temp = tempfile::tempdir().expect("tempdir");
    let store = ThemeStore::new(temp.path().join("themes"));
    let mut definition = sample_definition("missing-header");
    definition.assets.chat_header = Some("chat_header.png".to_string());
    store.save(&definition).expect("save json without image file");

    let skin = resolve_active_theme_skin(&store, "missing-header").expect("resolve");
    assert!(skin.chat_header_path.is_none());
    assert!(skin.chat_body_path.is_none());
    assert!(skin.chat_input_path.is_none());
}

#[test]
fn active_theme_skin_resolves_sidebar_rim_and_icon_asset_paths() {
    let temp = tempfile::tempdir().expect("tempdir");
    let fixtures = temp.path().join("fixtures");
    fs::create_dir_all(&fixtures).expect("fixtures");
    let sidebar_src = write_fixture(&fixtures, "sidebar.png", minimal_png_bytes());
    let rim_src = write_fixture(&fixtures, "rim.png", minimal_png_bytes());
    let send_svg = write_fixture(
        &fixtures,
        "send.svg",
        br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24"><path d="M5 12h14"/></svg>"#,
    );

    let mut icon_overrides = BTreeMap::new();
    icon_overrides.insert("composer.send".to_string(), send_svg);

    let store = ThemeStore::new(temp.path().join("themes"));
    let mut def = sample_definition("glass-skin");
    def.icons.family = Some("feather".to_string());
    let saved = store
        .save_with_sources(
            &def,
            &ThemeAssetSources {
                sidebar_bg: Some(sidebar_src),
                composer_rim_texture: Some(rim_src),
                icon_overrides,
                ..ThemeAssetSources::default()
            },
        )
        .expect("save glass skin");

    assert_eq!(saved.assets.sidebar_bg.as_deref(), Some("sidebar_bg.png"));
    assert_eq!(saved.assets.composer_rim_texture.as_deref(), Some("composer_rim_texture.png"));
    assert_eq!(
        saved.icons.overrides.get("composer.send"),
        Some(&ThemeIconSource::asset("icons/composer.send.svg"))
    );

    let skin = resolve_active_theme_skin(&store, "glass-skin").expect("resolve");
    assert!(skin.sidebar_bg_path.as_ref().is_some_and(|p| p.is_file()));
    assert!(skin.composer_rim_texture_path.as_ref().is_some_and(|p| p.is_file()));
    assert!(skin.has_wallpaper_assets());
    assert!(
        skin.icon_asset_paths.get("composer.send").is_some_and(|p| p.is_file()),
        "custom icon svg path must be resolved"
    );
}

#[test]
fn sync_active_theme_icons_applies_custom_svg_and_restores_default_on_clear() {
    let _guard = IconSyncGuard::acquire();
    let default_send = get_icon(Icon::ArrowUp);
    let default_search = get_icon(Icon::Search);

    let temp = tempfile::tempdir().expect("tempdir");
    let fixtures = temp.path().join("fixtures");
    fs::create_dir_all(&fixtures).expect("fixtures");
    let custom_svg = br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24"><circle cx="12" cy="12" r="9"/></svg>"#;
    let send_svg_path = write_fixture(&fixtures, "custom-send.svg", custom_svg);

    let mut icon_overrides = BTreeMap::new();
    icon_overrides.insert("composer.send".to_string(), send_svg_path);

    let store = ThemeStore::new(temp.path().join("themes"));
    let mut def = sample_definition("custom-icons");
    def.icons.family = Some("feather".to_string());
    store
        .save_with_sources(
            &def,
            &ThemeAssetSources { icon_overrides, ..ThemeAssetSources::default() },
        )
        .expect("save theme with custom icon");

    let skin = resolve_active_theme_skin(&store, "custom-icons").expect("resolve skin");
    sync_active_theme_icons(Some(&skin));

    let overridden_send = get_icon(Icon::ArrowUp);
    let overridden_search = get_icon(Icon::Search);
    assert_ne!(
        overridden_send, default_send,
        "custom theme svg must override composer.send (Icon::ArrowUp)"
    );
    assert_ne!(
        overridden_search, default_search,
        "theme icons.family = feather must override default search icon"
    );

    sync_active_theme_icons(None);
    assert_eq!(
        get_icon(Icon::ArrowUp),
        default_send,
        "clearing skin must restore default send icon"
    );
    assert_eq!(
        get_icon(Icon::Search),
        default_search,
        "clearing skin must restore default search icon"
    );
}

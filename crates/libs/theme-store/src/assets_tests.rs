use std::fs;
use std::path::{Path, PathBuf};

use super::assets::{
    MAX_THEME_ICON_BYTES, ThemeAssetKind, copy_theme_asset, copy_theme_icon_asset,
    relative_asset_name, resolve_theme_asset_path, resolve_theme_icon_asset_path,
    supported_image_extension, validate_relative_icon_asset_path, validate_svg_icon_bytes,
};

fn minimal_png_bytes() -> &'static [u8] {
    &[
        0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a, 0x00, 0x00, 0x00, 0x0d, 0x49, 0x48, 0x44,
        0x52, 0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x01, 0x08, 0x02, 0x00, 0x00, 0x00, 0x90,
        0x77, 0x53, 0xde, 0x00, 0x00, 0x00, 0x0c, 0x49, 0x44, 0x41, 0x54, 0x08, 0xd7, 0x63, 0xf8,
        0xff, 0xff, 0x3f, 0x00, 0x05, 0xfe, 0x02, 0xfe, 0xdc, 0xcc, 0x59, 0xe7, 0x00, 0x00, 0x00,
        0x00, 0x49, 0x45, 0x4e, 0x44, 0xae, 0x42, 0x60, 0x82,
    ]
}

fn minimal_svg_bytes() -> &'static [u8] {
    br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24"><path d="M5 12h14"/></svg>"#
}

fn write_fixture(dir: &Path, name: &str, bytes: &[u8]) -> PathBuf {
    let path = dir.join(name);
    fs::write(&path, bytes).expect("write fixture");
    path
}

#[test]
fn supported_image_extension_accepts_png_jpg_jpeg_webp() {
    assert_eq!(supported_image_extension(Path::new("a.PNG")).as_deref(), Some("png"));
    assert_eq!(supported_image_extension(Path::new("a.jpg")).as_deref(), Some("jpg"));
    assert_eq!(supported_image_extension(Path::new("a.jpeg")).as_deref(), Some("jpeg"));
    assert_eq!(supported_image_extension(Path::new("a.webp")).as_deref(), Some("webp"));
    assert!(supported_image_extension(Path::new("a.gif")).is_none());
    assert!(supported_image_extension(Path::new("a.bmp")).is_none());
    assert!(supported_image_extension(Path::new("a")).is_none());
}

#[test]
fn relative_asset_name_uses_kind_and_source_extension() {
    assert_eq!(
        relative_asset_name(ThemeAssetKind::Cover, Path::new("/tmp/photo.JPEG")).unwrap(),
        "cover.jpeg"
    );
    assert_eq!(
        relative_asset_name(ThemeAssetKind::Background, Path::new("wall.webp")).unwrap(),
        "background.webp"
    );
    assert_eq!(
        relative_asset_name(ThemeAssetKind::ChatHeader, Path::new("h.PNG")).unwrap(),
        "chat_header.png"
    );
    assert_eq!(
        relative_asset_name(ThemeAssetKind::ChatBody, Path::new("b.jpg")).unwrap(),
        "chat_body.jpg"
    );
    assert_eq!(
        relative_asset_name(ThemeAssetKind::ChatInput, Path::new("i.webp")).unwrap(),
        "chat_input.webp"
    );
    assert_eq!(
        relative_asset_name(ThemeAssetKind::SidebarBg, Path::new("side.PNG")).unwrap(),
        "sidebar_bg.png"
    );
    assert_eq!(
        relative_asset_name(ThemeAssetKind::ComposerRimTexture, Path::new("rim.webp")).unwrap(),
        "composer_rim_texture.webp"
    );
    let err = relative_asset_name(ThemeAssetKind::Cover, Path::new("x.gif")).unwrap_err();
    assert!(
        err.to_string().to_lowercase().contains("unsupported")
            || err.to_string().to_lowercase().contains("image"),
        "unexpected error: {err}"
    );
}

#[test]
fn copy_theme_asset_writes_bytes_under_theme_dir() {
    let temp = tempfile::tempdir().expect("tempdir");
    let source = write_fixture(temp.path(), "src.png", minimal_png_bytes());
    let theme_dir = temp.path().join("ocean");
    fs::create_dir_all(&theme_dir).expect("theme dir");

    let relative = copy_theme_asset(ThemeAssetKind::Cover, &source, &theme_dir).expect("copy");
    assert_eq!(relative, "cover.png");
    let dest = theme_dir.join("cover.png");
    assert!(dest.is_file());
    assert_eq!(fs::read(&dest).expect("read dest"), minimal_png_bytes());
}

#[test]
fn copy_theme_asset_supports_sidebar_bg_and_composer_rim_texture() {
    let temp = tempfile::tempdir().expect("tempdir");
    let sidebar_src = write_fixture(temp.path(), "sidebar.png", minimal_png_bytes());
    let rim_src = write_fixture(temp.path(), "rim.webp", minimal_png_bytes());
    let theme_dir = temp.path().join("obsidian");
    fs::create_dir_all(&theme_dir).expect("theme dir");

    let sidebar_rel = copy_theme_asset(ThemeAssetKind::SidebarBg, &sidebar_src, &theme_dir)
        .expect("copy sidebar");
    let rim_rel = copy_theme_asset(ThemeAssetKind::ComposerRimTexture, &rim_src, &theme_dir)
        .expect("copy rim");

    assert_eq!(sidebar_rel, "sidebar_bg.png");
    assert_eq!(rim_rel, "composer_rim_texture.webp");
    assert_eq!(
        fs::read(theme_dir.join("sidebar_bg.png")).expect("read sidebar"),
        minimal_png_bytes()
    );
    assert_eq!(
        fs::read(theme_dir.join("composer_rim_texture.webp")).expect("read rim"),
        minimal_png_bytes()
    );
}

#[test]
fn resolve_theme_asset_path_joins_relative_name() {
    let root = PathBuf::from("/themes/ocean");
    let path = resolve_theme_asset_path(&root, "cover.png").expect("resolve");
    assert_eq!(path, PathBuf::from("/themes/ocean/cover.png"));

    assert!(resolve_theme_asset_path(&root, "../escape.png").is_err());
    assert!(resolve_theme_asset_path(&root, "/abs.png").is_err());
    assert!(resolve_theme_asset_path(&root, "sub/cover.png").is_err());
}

#[test]
fn copy_theme_icon_asset_writes_validated_svg_under_icons_dir() {
    let temp = tempfile::tempdir().expect("tempdir");
    let source = write_fixture(temp.path(), "send.SVG", minimal_svg_bytes());
    let theme_dir = temp.path().join("obsidian");

    let relative =
        copy_theme_icon_asset("composer.send", &source, &theme_dir).expect("copy icon svg");
    assert_eq!(relative, "icons/composer.send.svg");

    let dest = theme_dir.join("icons/composer.send.svg");
    assert!(dest.is_file());
    assert_eq!(fs::read(&dest).expect("read copied svg"), minimal_svg_bytes());
}

#[test]
fn copy_theme_icon_asset_rejects_invalid_slot_extension_size_and_unsafe_payloads() {
    let temp = tempfile::tempdir().expect("tempdir");
    let theme_dir = temp.path().join("obsidian");
    let valid_svg = write_fixture(temp.path(), "valid.svg", minimal_svg_bytes());

    assert!(copy_theme_icon_asset("../escape", &valid_svg, &theme_dir).is_err());
    assert!(copy_theme_icon_asset("Composer.Send", &valid_svg, &theme_dir).is_err());
    assert!(copy_theme_icon_asset("sub/send", &valid_svg, &theme_dir).is_err());

    let wrong_ext = write_fixture(temp.path(), "send.png", minimal_svg_bytes());
    assert!(copy_theme_icon_asset("composer.send", &wrong_ext, &theme_dir).is_err());

    let not_svg = write_fixture(temp.path(), "not-svg.svg", b"<html><body>hello</body></html>");
    assert!(copy_theme_icon_asset("composer.send", &not_svg, &theme_dir).is_err());

    let invalid_utf8 = write_fixture(temp.path(), "bad-utf8.svg", &[0xff, 0xfe, 0x00, 0x01]);
    assert!(copy_theme_icon_asset("composer.send", &invalid_utf8, &theme_dir).is_err());

    let script_svg = write_fixture(
        temp.path(),
        "script.svg",
        br#"<svg xmlns="http://www.w3.org/2000/svg"><script>alert(1)</script></svg>"#,
    );
    assert!(copy_theme_icon_asset("composer.send", &script_svg, &theme_dir).is_err());

    let js_uri_svg = write_fixture(
        temp.path(),
        "js-uri.svg",
        br#"<svg xmlns="http://www.w3.org/2000/svg"><a href="javascript:alert(1)"/></svg>"#,
    );
    assert!(copy_theme_icon_asset("composer.send", &js_uri_svg, &theme_dir).is_err());

    let onload_svg = write_fixture(
        temp.path(),
        "onload.svg",
        br#"<svg xmlns="http://www.w3.org/2000/svg" onload="alert(1)"></svg>"#,
    );
    assert!(copy_theme_icon_asset("composer.send", &onload_svg, &theme_dir).is_err());

    let spaced_onload_svg = write_fixture(
        temp.path(),
        "spaced-onload.svg",
        br#"<svg xmlns="http://www.w3.org/2000/svg" onload = "alert(1)"></svg>"#,
    );
    assert!(copy_theme_icon_asset("composer.send", &spaced_onload_svg, &theme_dir).is_err());

    let mut oversized = b"<svg xmlns=\"http://www.w3.org/2000/svg\">".to_vec();
    oversized.resize(MAX_THEME_ICON_BYTES + 1, b' ');
    let oversized_svg = write_fixture(temp.path(), "oversized.svg", &oversized);
    assert!(copy_theme_icon_asset("composer.send", &oversized_svg, &theme_dir).is_err());

    assert!(!theme_dir.join("icons/composer.send.svg").exists());
}

#[test]
fn validate_svg_icon_bytes_accepts_clean_svg_and_rejects_empty() {
    assert!(validate_svg_icon_bytes(minimal_svg_bytes()).is_ok());
    assert!(validate_svg_icon_bytes(b"").is_err());
}

#[test]
fn validate_and_resolve_theme_icon_asset_path_enforces_icons_svg_boundary() {
    let root = PathBuf::from("/themes/obsidian");
    assert!(validate_relative_icon_asset_path("icons/composer.send.svg").is_ok());
    assert_eq!(
        resolve_theme_icon_asset_path(&root, "icons/composer.send.svg").expect("resolve icon"),
        PathBuf::from("/themes/obsidian/icons/composer.send.svg")
    );

    assert!(resolve_theme_icon_asset_path(&root, "icons/../../escape.svg").is_err());
    assert!(resolve_theme_icon_asset_path(&root, "../escape.svg").is_err());
    assert!(resolve_theme_icon_asset_path(&root, "/icons/composer.send.svg").is_err());
    assert!(resolve_theme_icon_asset_path(&root, "icons/nested/composer.send.svg").is_err());
    assert!(resolve_theme_icon_asset_path(&root, "icons/composer.send.png").is_err());
    assert!(resolve_theme_icon_asset_path(&root, "composer.send.svg").is_err());
    assert!(resolve_theme_icon_asset_path(&root, "icons/Upper.svg").is_err());
}

#[cfg(unix)]
#[test]
fn copy_theme_icon_asset_rejects_symlink_source() {
    use std::os::unix::fs::symlink;

    let temp = tempfile::tempdir().expect("tempdir");
    let target = write_fixture(temp.path(), "real.svg", minimal_svg_bytes());
    let link = temp.path().join("link.svg");
    symlink(&target, &link).expect("create symlink");
    let theme_dir = temp.path().join("obsidian");

    let err = copy_theme_icon_asset("composer.send", &link, &theme_dir)
        .expect_err("symlink source must be rejected");
    assert!(err.to_string().to_lowercase().contains("symlink"), "unexpected error: {err}");
}

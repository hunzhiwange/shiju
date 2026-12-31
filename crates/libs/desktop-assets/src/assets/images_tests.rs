use super::*;

#[test]
fn get_image_returns_all_png_backed_assets() {
    for icon in [
        Icon::Logo,
        Icon::AppFinder,
        Icon::AppTerminal,
        Icon::AppTextMate,
        Icon::AppXcode,
        Icon::AppWindsurf,
        Icon::AppHermes,
    ] {
        std::hint::black_box(get_image(icon));
    }
}

#[test]
fn png_assets_have_valid_headers_and_are_not_duplicated_in_named_svgs() {
    const PNG_MAGIC: &[u8; 8] = b"\x89PNG\r\n\x1a\n";

    for icon in [
        Icon::Logo,
        Icon::AppFinder,
        Icon::AppTerminal,
        Icon::AppTextMate,
        Icon::AppXcode,
        Icon::AppWindsurf,
        Icon::AppHermes,
    ] {
        let bytes = image_asset_bytes(icon).expect("PNG-backed icon should return static bytes");
        assert!(bytes.starts_with(PNG_MAGIC), "{icon:?} should start with PNG signature");
    }
    assert!(image_asset_bytes(Icon::Gear).is_none());

    for rel_path in [
        "app/finder.png",
        "app/terminal.png",
        "app/textmate.png",
        "app/xcode.png",
        "app/windsurf.png",
        "app/hermes.png",
    ] {
        assert!(
            crate::assets::named_icons::embedded_icon_svg_bytes(rel_path).is_none(),
            "{rel_path} must not be embedded a second time in NAMED_ICON_SVGS"
        );
    }
}

#[test]
#[should_panic(expected = "Image missing in assets map")]
fn get_image_panics_for_non_png_icon() {
    let _ = get_image(Icon::Gear);
}

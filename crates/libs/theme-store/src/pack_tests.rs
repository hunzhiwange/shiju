use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

use super::assets::{MAX_THEME_ICON_BYTES, ThemeAssetSources};
use super::{
    ThemeStore, export_theme_definition_to_pack, export_theme_dir_to_pack,
    import_theme_pack_into_store,
};
use theme_model::{
    ThemeAssets, ThemeChrome, ThemeDefinition, ThemeIconSource, ThemeIcons, ThemePaletteHex,
};

fn sample_definition(id: &str) -> ThemeDefinition {
    ThemeDefinition {
        id: id.to_string(),
        name: "Ocean Dusk".to_string(),
        tagline: Some("A portable theme".to_string()),
        palette: ThemePaletteHex {
            background: "#1e1e2e".to_string(),
            text: "#cdd6f4".to_string(),
            primary: "#89b4fa".to_string(),
            success: "#a6e3a1".to_string(),
            warning: "#f9e2af".to_string(),
            danger: "#f38ba8".to_string(),
        },
        assets: ThemeAssets {
            cover: Some("cover.png".to_string()),
            background: Some("background.webp".to_string()),
            ..ThemeAssets::default()
        },
        chrome: ThemeChrome::default(),
        icons: ThemeIcons::default(),
    }
}

fn minimal_svg_bytes() -> &'static [u8] {
    br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24"><path d="M5 12h14"/></svg>"#
}

fn write_theme_dir(root: &Path, definition: &ThemeDefinition) {
    let theme_dir = root.join(&definition.id);
    fs::create_dir_all(&theme_dir).expect("create theme directory");
    fs::write(
        theme_dir.join("theme.json"),
        serde_json::to_vec_pretty(definition).expect("serialize theme"),
    )
    .expect("write theme definition");
    fs::write(theme_dir.join("cover.png"), b"cover bytes").expect("write cover");
    fs::write(theme_dir.join("background.webp"), b"background bytes").expect("write background");
    fs::write(theme_dir.join("not-declared.txt"), b"must not be imported")
        .expect("write unrelated file");
}

#[test]
fn theme_pack_round_trips_definition_and_assets() {
    let temp = tempfile::tempdir().expect("tempdir");
    let source_root = temp.path().join("source");
    let definition = sample_definition("ocean-dusk");
    write_theme_dir(&source_root, &definition);
    let pack_path = temp.path().join("ocean-dusk.vwtheme");

    export_theme_dir_to_pack(source_root.join("ocean-dusk"), &pack_path).expect("export pack");

    let installed_root = temp.path().join("installed");
    let installed_store = ThemeStore::new(&installed_root);
    let installed =
        import_theme_pack_into_store(&pack_path, &installed_store).expect("import pack");

    assert_eq!(installed, definition);
    assert_eq!(
        fs::read(installed_root.join("ocean-dusk/cover.png")).expect("read imported cover"),
        b"cover bytes"
    );
    assert_eq!(
        fs::read(installed_root.join("ocean-dusk/background.webp"))
            .expect("read imported background"),
        b"background bytes"
    );
    assert!(!installed_root.join("ocean-dusk/not-declared.txt").exists());
}

#[test]
fn theme_pack_round_trips_glass_textures_and_custom_svg_icons() {
    let temp = tempfile::tempdir().expect("tempdir");
    let fixtures = temp.path().join("fixtures");
    fs::create_dir_all(&fixtures).expect("fixtures dir");

    let cover_src = fixtures.join("cover.png");
    let bg_src = fixtures.join("bg.webp");
    let sidebar_src = fixtures.join("side.png");
    let rim_src = fixtures.join("rim.webp");
    let send_icon_src = fixtures.join("send.svg");
    fs::write(&cover_src, b"cover png bytes").expect("write cover fixture");
    fs::write(&bg_src, b"bg webp bytes").expect("write bg fixture");
    fs::write(&sidebar_src, b"sidebar png bytes").expect("write sidebar fixture");
    fs::write(&rim_src, b"rim webp bytes").expect("write rim fixture");
    fs::write(&send_icon_src, minimal_svg_bytes()).expect("write icon fixture");

    let source_root = temp.path().join("source");
    let source_store = ThemeStore::new(&source_root);
    let mut base_definition =
        ThemeDefinition { assets: ThemeAssets::default(), ..sample_definition("obsidian-glass") };
    base_definition.icons.family = Some("feather".to_string());
    base_definition
        .icons
        .overrides
        .insert("nav.home".to_string(), ThemeIconSource::named("feather", "home"));

    let mut icon_overrides = BTreeMap::new();
    icon_overrides.insert("composer.send".to_string(), send_icon_src);
    let saved = source_store
        .save_with_sources(
            &base_definition,
            &ThemeAssetSources {
                cover: Some(cover_src),
                background: Some(bg_src),
                sidebar_bg: Some(sidebar_src),
                composer_rim_texture: Some(rim_src),
                icon_overrides,
                ..ThemeAssetSources::default()
            },
        )
        .expect("save source theme");

    let pack_path = temp.path().join("obsidian-glass.shijutheme");
    export_theme_dir_to_pack(source_root.join("obsidian-glass"), &pack_path)
        .expect("export shijutheme pack");

    let installed_root = temp.path().join("installed");
    let installed_store = ThemeStore::new(&installed_root);
    let installed =
        import_theme_pack_into_store(&pack_path, &installed_store).expect("import shijutheme pack");

    assert_eq!(installed, saved);
    assert_eq!(
        fs::read(installed_root.join("obsidian-glass/sidebar_bg.png")).expect("read sidebar_bg"),
        b"sidebar png bytes"
    );
    assert_eq!(
        fs::read(installed_root.join("obsidian-glass/composer_rim_texture.webp"))
            .expect("read composer_rim_texture"),
        b"rim webp bytes"
    );
    let imported_icon = installed_store
        .theme_icon_asset_path("obsidian-glass", "icons/composer.send.svg")
        .expect("resolve imported icon path");
    assert_eq!(fs::read(imported_icon).expect("read imported icon svg"), minimal_svg_bytes());
}

#[test]
fn theme_pack_import_allocates_unique_id_on_conflict() {
    let temp = tempfile::tempdir().expect("tempdir");
    let source_root = temp.path().join("source");
    let definition = sample_definition("ocean-dusk");
    write_theme_dir(&source_root, &definition);
    let pack_path = temp.path().join("ocean-dusk.vwtheme");
    export_theme_dir_to_pack(source_root.join("ocean-dusk"), &pack_path).expect("export pack");

    let installed_root = temp.path().join("installed");
    let installed_store = ThemeStore::new(&installed_root);
    let existing = ThemeDefinition {
        assets: ThemeAssets::default(),
        name: "Existing Theme".to_string(),
        ..definition.clone()
    };
    installed_store.save(&existing).expect("save conflicting theme");

    let installed =
        import_theme_pack_into_store(&pack_path, &installed_store).expect("import pack");

    assert_eq!(installed.id, "ocean-dusk-2");
    assert_eq!(installed_store.load("ocean-dusk").expect("load original").name, "Existing Theme");
    assert_eq!(installed_store.load("ocean-dusk-2").expect("load imported"), installed);
}

#[test]
fn theme_pack_rejects_zip_slip_paths() {
    let temp = tempfile::tempdir().expect("tempdir");
    let definition =
        ThemeDefinition { assets: ThemeAssets::default(), ..sample_definition("unsafe-theme") };
    let theme_json = serde_json::to_vec_pretty(&definition).expect("serialize theme");
    let pack_path = temp.path().join("unsafe.vwtheme");
    write_stored_zip(&pack_path, &[("theme.json", &theme_json), ("../escaped.png", b"escape")]);
    let installed_root = temp.path().join("installed");
    let installed_store = ThemeStore::new(&installed_root);

    let err = import_theme_pack_into_store(&pack_path, &installed_store)
        .expect_err("zip-slip path must be rejected");

    assert!(
        err.to_string().contains("..")
            || err.to_string().to_lowercase().contains("path")
            || err.to_string().to_lowercase().contains("relative"),
        "unexpected error: {err:#}"
    );
    assert!(!temp.path().join("escaped.png").exists());
    assert!(!installed_root.join("unsafe-theme").exists());
}

#[test]
fn theme_pack_rejects_icon_path_traversal_without_leaving_dir() {
    let temp = tempfile::tempdir().expect("tempdir");
    let definition =
        ThemeDefinition { assets: ThemeAssets::default(), ..sample_definition("icon-escape") };
    let theme_json = serde_json::to_vec_pretty(&definition).expect("serialize theme");
    let pack_path = temp.path().join("icon-escape.shijutheme");
    write_stored_zip(
        &pack_path,
        &[("theme.json", &theme_json), ("icons/../../escape.svg", minimal_svg_bytes())],
    );
    let installed_root = temp.path().join("installed");
    let installed_store = ThemeStore::new(&installed_root);

    let err = import_theme_pack_into_store(&pack_path, &installed_store)
        .expect_err("icon zip-slip path must be rejected");

    assert!(
        err.to_string().contains("..") || err.to_string().to_lowercase().contains("traversal"),
        "unexpected error: {err:#}"
    );
    assert!(!temp.path().join("escape.svg").exists());
    assert!(!installed_root.join("icon-escape").exists());
}

#[test]
fn theme_pack_rejects_malicious_script_svg_without_leaving_dir() {
    let temp = tempfile::tempdir().expect("tempdir");
    let mut definition =
        ThemeDefinition { assets: ThemeAssets::default(), ..sample_definition("xss-icon-theme") };
    definition
        .icons
        .overrides
        .insert("composer.send".to_string(), ThemeIconSource::asset("icons/composer.send.svg"));
    let theme_json = serde_json::to_vec_pretty(&definition).expect("serialize theme");
    let malicious_svg =
        br#"<svg xmlns="http://www.w3.org/2000/svg"><script>alert('xss')</script></svg>"#;
    let pack_path = temp.path().join("xss.shijutheme");
    write_stored_zip(
        &pack_path,
        &[("theme.json", &theme_json), ("icons/composer.send.svg", malicious_svg)],
    );
    let installed_root = temp.path().join("installed");
    let installed_store = ThemeStore::new(&installed_root);

    let err = import_theme_pack_into_store(&pack_path, &installed_store)
        .expect_err("malicious svg must be rejected");
    let message = format!("{err:#}").to_lowercase();
    assert!(
        message.contains("script") || message.contains("invalid icon"),
        "unexpected error: {err:#}"
    );
    assert!(!installed_root.join("xss-icon-theme").exists());
}

#[test]
fn theme_pack_rejects_oversized_and_undeclared_malicious_icon_entries() {
    let temp = tempfile::tempdir().expect("tempdir");
    let definition =
        ThemeDefinition { assets: ThemeAssets::default(), ..sample_definition("oversized-icon") };
    let theme_json = serde_json::to_vec_pretty(&definition).expect("serialize theme");

    let mut oversized_svg = b"<svg xmlns=\"http://www.w3.org/2000/svg\">".to_vec();
    oversized_svg.resize(MAX_THEME_ICON_BYTES + 1, b' ');
    let oversized_pack = temp.path().join("oversized.shijutheme");
    write_stored_zip(
        &oversized_pack,
        &[("theme.json", &theme_json), ("icons/composer.send.svg", &oversized_svg)],
    );

    let installed_root = temp.path().join("installed");
    let installed_store = ThemeStore::new(&installed_root);
    let err = import_theme_pack_into_store(&oversized_pack, &installed_store)
        .expect_err("oversized icon must be rejected");
    assert!(err.to_string().to_lowercase().contains("limit"), "unexpected error: {err:#}");
    assert!(!installed_root.join("oversized-icon").exists());

    let undeclared_bad_ext_pack = temp.path().join("bad-ext.shijutheme");
    write_stored_zip(
        &undeclared_bad_ext_pack,
        &[("theme.json", &theme_json), ("icons/not-svg.png", b"png")],
    );
    assert!(import_theme_pack_into_store(&undeclared_bad_ext_pack, &installed_store).is_err());
    assert!(!installed_root.join("oversized-icon").exists());

    let undeclared_onload_pack = temp.path().join("undeclared-onload.shijutheme");
    write_stored_zip(
        &undeclared_onload_pack,
        &[
            ("theme.json", &theme_json),
            (
                "icons/extra.svg",
                br#"<svg xmlns="http://www.w3.org/2000/svg" onload="alert(1)"></svg>"#,
            ),
        ],
    );
    assert!(import_theme_pack_into_store(&undeclared_onload_pack, &installed_store).is_err());
    assert!(!installed_root.join("oversized-icon").exists());
}

#[test]
fn export_theme_definition_to_pack_rejects_local_icon_assets_but_allows_named_icons() {
    let temp = tempfile::tempdir().expect("tempdir");
    let mut named_only =
        ThemeDefinition { assets: ThemeAssets::default(), ..sample_definition("named-icons") };
    named_only
        .icons
        .overrides
        .insert("composer.send".to_string(), ThemeIconSource::named("feather", "send"));
    let named_pack = temp.path().join("named.shijutheme");
    export_theme_definition_to_pack(&named_only, &named_pack)
        .expect("named icon overrides do not require a theme directory");

    let mut local_icon = named_only;
    local_icon
        .icons
        .overrides
        .insert("composer.send".to_string(), ThemeIconSource::asset("icons/composer.send.svg"));
    let local_pack = temp.path().join("local.shijutheme");
    assert!(export_theme_definition_to_pack(&local_icon, &local_pack).is_err());
}

fn write_stored_zip(path: &Path, entries: &[(&str, &[u8])]) {
    let mut bytes = Vec::new();
    let mut central_entries = Vec::new();

    for (name, contents) in entries {
        let offset = u32::try_from(bytes.len()).expect("zip offset fits u32");
        let crc = crc32(contents);
        push_u32(&mut bytes, 0x0403_4b50);
        push_u16(&mut bytes, 20);
        push_u16(&mut bytes, 0);
        push_u16(&mut bytes, 0);
        push_u16(&mut bytes, 0);
        push_u16(&mut bytes, 0);
        push_u32(&mut bytes, crc);
        push_u32(&mut bytes, u32::try_from(contents.len()).expect("entry size fits u32"));
        push_u32(&mut bytes, u32::try_from(contents.len()).expect("entry size fits u32"));
        push_u16(&mut bytes, u16::try_from(name.len()).expect("name length fits u16"));
        push_u16(&mut bytes, 0);
        bytes.extend_from_slice(name.as_bytes());
        bytes.extend_from_slice(contents);
        central_entries.push((*name, contents.len(), crc, offset));
    }

    let central_offset = u32::try_from(bytes.len()).expect("central offset fits u32");
    for (name, size, crc, offset) in central_entries {
        push_u32(&mut bytes, 0x0201_4b50);
        push_u16(&mut bytes, 20);
        push_u16(&mut bytes, 20);
        push_u16(&mut bytes, 0);
        push_u16(&mut bytes, 0);
        push_u16(&mut bytes, 0);
        push_u16(&mut bytes, 0);
        push_u32(&mut bytes, crc);
        push_u32(&mut bytes, u32::try_from(size).expect("entry size fits u32"));
        push_u32(&mut bytes, u32::try_from(size).expect("entry size fits u32"));
        push_u16(&mut bytes, u16::try_from(name.len()).expect("name length fits u16"));
        push_u16(&mut bytes, 0);
        push_u16(&mut bytes, 0);
        push_u16(&mut bytes, 0);
        push_u16(&mut bytes, 0);
        push_u32(&mut bytes, 0);
        push_u32(&mut bytes, offset);
        bytes.extend_from_slice(name.as_bytes());
    }

    let central_size = u32::try_from(bytes.len()).expect("zip size fits u32") - central_offset;
    push_u32(&mut bytes, 0x0605_4b50);
    push_u16(&mut bytes, 0);
    push_u16(&mut bytes, 0);
    push_u16(&mut bytes, u16::try_from(entries.len()).expect("entry count fits u16"));
    push_u16(&mut bytes, u16::try_from(entries.len()).expect("entry count fits u16"));
    push_u32(&mut bytes, central_size);
    push_u32(&mut bytes, central_offset);
    push_u16(&mut bytes, 0);

    fs::write(path, bytes).expect("write zip fixture");
}

fn crc32(bytes: &[u8]) -> u32 {
    let mut crc = u32::MAX;
    for &byte in bytes {
        crc ^= u32::from(byte);
        for _ in 0..8 {
            let mask = (crc & 1).wrapping_neg();
            crc = (crc >> 1) ^ (0xedb8_8320 & mask);
        }
    }
    !crc
}

fn push_u16(output: &mut Vec<u8>, value: u16) {
    output.extend_from_slice(&value.to_le_bytes());
}

fn push_u32(output: &mut Vec<u8>, value: u32) {
    output.extend_from_slice(&value.to_le_bytes());
}

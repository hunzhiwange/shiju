use super::gallery::palette_hex_from_theme;
use super::update::{ThemeChromeField, ThemeColorPickerTarget, ThemePaletteField, ThemesMessage};

use super::state::{ThemeEditorTab, ThemeGlassPreset, ThemesSettingsMode};
use desktop_theme::{
    AmbientGlowStyle, ChromeDensity, GlassStyle, IconStrokeStyle, IconTintMode, ThemeAssetSources,
    ThemeAssets, ThemeChrome, ThemeDefinition, ThemeIconSource, ThemeIcons, ThemePaletteHex,
    ThemeStore, WindowBackdropPreference, builtin_overlay_slug, current_themes_root,
    ensure_bundled_presets, export_theme_dir_to_pack, import_theme_pack_into_store,
    list_bundled_preset_ids, save_builtin_overlay, set_test_themes_root, to_iced_theme,
};
use iced::Theme;

fn test_app() -> App {
    App {
        themes_settings: Default::default(),
        app_theme: Theme::Light,
        active_custom_theme_id: None,
        active_theme_skin: None,
        active_toast: None,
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

fn with_temp_themes_root<T>(f: impl FnOnce(&ThemeStore) -> T) -> T {
    struct TempThemesRootGuard {
        _lock: std::sync::MutexGuard<'static, ()>,
    }

    impl Drop for TempThemesRootGuard {
        fn drop(&mut self) {
            desktop_assets::assets::clear_active_icon_overrides();
            desktop_theme::clear_frosted_memory_cache();
            set_test_themes_root(None);
        }
    }

    let lock = crate::APPEARANCE_TEST_LOCK.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    desktop_assets::assets::clear_active_icon_overrides();
    desktop_theme::clear_frosted_memory_cache();
    let temp = tempfile::tempdir().expect("tempdir");
    let store = ThemeStore::new(temp.path());
    set_test_themes_root(Some(temp.path().to_path_buf()));
    let _guard = TempThemesRootGuard { _lock: lock };
    f(&store)
}

#[test]
fn duplicate_builtin_uses_overlay_without_editing_it() {
    with_temp_themes_root(|store| {
        let mut app = test_app();
        let id = Theme::Dark.to_string();
        let duplicate = ThemesMessage::Duplicate {
            id: id.clone(),
            source: super::gallery::ThemeGallerySource::Builtin,
            name: "Dark copy".into(),
        };
        let _ = update(&mut app, SettingsMessage::Themes(duplicate.clone()));
        let draft = app.themes_settings.draft.as_ref().unwrap();
        assert_eq!(draft.primary, palette_hex_from_theme(&Theme::Dark).primary);
        assert!(draft.builtin_base.is_none() && !draft.id_readonly);
        let _ = update(&mut app, SettingsMessage::Themes(ThemesMessage::CancelEdit));
        assert!(store.load("dark-copy").is_err());

        let root = current_themes_root().unwrap();
        let mut overlay = sample_custom_theme();
        overlay.name = id.clone();
        save_builtin_overlay(&root, &id, &overlay).unwrap();
        let _ = update(&mut app, SettingsMessage::Themes(duplicate));
        let _ = update(&mut app, SettingsMessage::Themes(ThemesMessage::SaveDraft));
        assert_eq!(store.load("dark-copy").unwrap().palette, overlay.palette);
        assert_eq!(desktop_theme::load_builtin_overlay(&root, &id).unwrap().unwrap().name, id);
    });
}

#[test]
fn duplicate_custom_copies_assets_and_avoids_original_id_on_rename() {
    with_temp_themes_root(|store| {
        let fixtures = tempfile::tempdir().unwrap();
        let image = fixtures.path().join("wall.png");
        std::fs::write(&image, minimal_png_bytes()).unwrap();
        let sources = ThemeAssetSources { background: Some(image), ..Default::default() };
        let original = store.save_with_sources(&sample_custom_theme(), &sources).unwrap();
        let mut app = test_app();
        let duplicate = ThemesMessage::Duplicate {
            id: original.id.clone(),
            source: super::gallery::ThemeGallerySource::Custom,
            name: "Mint Night copy".into(),
        };
        let _ = update(&mut app, SettingsMessage::Themes(duplicate));
        let _ = update(
            &mut app,
            SettingsMessage::Themes(ThemesMessage::DraftNameChanged(original.name.clone())),
        );
        let _ = update(&mut app, SettingsMessage::Themes(ThemesMessage::SaveDraft));
        let copy = store.load("mint-night-2").unwrap();
        assert_eq!(copy.tagline, original.tagline);
        assert_eq!(copy.assets, original.assets);
        let background = copy.assets.background.unwrap();
        std::fs::remove_file(store.theme_asset_path(&original.id, &background)).unwrap();
        assert_eq!(
            std::fs::read(store.theme_asset_path(&copy.id, &background)).unwrap(),
            minimal_png_bytes()
        );
    });
}

#[test]
fn themes_import_pack_installs_and_refreshes_gallery() {
    with_temp_themes_root(|store| {
        store.save(&sample_custom_theme()).expect("save conflicting theme");
        let source = tempfile::tempdir().expect("source themes");
        let source_store = ThemeStore::new(source.path());
        source_store.save(&sample_custom_theme()).expect("save source theme");
        let pack_path = source.path().join("mint-night.vwtheme");
        export_theme_dir_to_pack(source.path().join("mint-night"), &pack_path)
            .expect("export source pack");

        let mut app = test_app();
        let _ = update(
            &mut app,
            SettingsMessage::Themes(ThemesMessage::ImportPackPicked(Some(
                pack_path.to_string_lossy().into_owned(),
            ))),
        );

        let imported = store.load("mint-night-2").expect("imported conflict copy");
        assert_eq!(imported.name, "Mint Night");
        assert!(
            app.themes_settings.entries.iter().any(|entry| entry.id == "mint-night-2"),
            "imported theme should appear after gallery refresh"
        );
        assert!(
            app.active_toast.as_ref().is_some_and(|toast| toast.message.contains("mint-night-2")),
            "success toast should report allocated id, got {:?}",
            app.active_toast
        );
        assert!(app.themes_settings.error.is_none());
    });
}

#[test]
fn themes_export_pack_writes_vwtheme_file() {
    with_temp_themes_root(|store| {
        store.save(&sample_custom_theme()).expect("save theme");
        let output = tempfile::tempdir().expect("output");
        let pack_path = output.path().join("mint-night.vwtheme");
        let mut app = test_app();

        let _ = update(
            &mut app,
            SettingsMessage::Themes(ThemesMessage::ExportPackPicked {
                theme_id: "mint-night".to_string(),
                path: Some(pack_path.to_string_lossy().into_owned()),
            }),
        );

        assert!(pack_path.is_file(), "export should write .vwtheme file");
        let imported_root = output.path().join("imported");
        let imported_store = ThemeStore::new(&imported_root);
        let imported =
            import_theme_pack_into_store(&pack_path, &imported_store).expect("read exported pack");
        assert_eq!(imported, sample_custom_theme());
        assert!(
            app.active_toast.as_ref().is_some_and(|toast| toast.message.contains("mint-night")),
            "success toast should name exported theme"
        );
        assert!(app.themes_settings.error.is_none());
    });
}

#[test]
fn themes_export_pack_writes_modified_builtin_overlay() {
    with_temp_themes_root(|_store| {
        let builtin_name = Theme::Dark.to_string();
        let root = current_themes_root().expect("themes root");
        let mut overlay = sample_custom_theme();
        overlay.name = builtin_name.clone();
        save_builtin_overlay(&root, &builtin_name, &overlay).expect("save builtin overlay");
        let output = tempfile::tempdir().expect("output");
        let pack_path = output.path().join("dark.vwtheme");
        let mut app = test_app();

        let _ = update(
            &mut app,
            SettingsMessage::Themes(ThemesMessage::ExportPackPicked {
                theme_id: builtin_name.clone(),
                path: Some(pack_path.to_string_lossy().into_owned()),
            }),
        );

        assert!(pack_path.is_file(), "modified builtin should export");
        let imported_store = ThemeStore::new(output.path().join("imported"));
        let imported =
            import_theme_pack_into_store(&pack_path, &imported_store).expect("import overlay pack");
        assert_eq!(imported.id, builtin_overlay_slug(&builtin_name));
        assert_eq!(imported.name, builtin_name);
        assert!(app.themes_settings.error.is_none());
    });
}

#[test]
fn themes_export_pack_writes_unmodified_builtin_palette() {
    with_temp_themes_root(|_store| {
        let builtin = Theme::Dark;
        let builtin_name = builtin.to_string();
        let output = tempfile::tempdir().expect("output");
        let pack_path = output.path().join("dark.vwtheme");
        let mut app = test_app();

        let _ = update(
            &mut app,
            SettingsMessage::Themes(ThemesMessage::ExportPackPicked {
                theme_id: builtin_name.clone(),
                path: Some(pack_path.to_string_lossy().into_owned()),
            }),
        );

        assert!(pack_path.is_file(), "unmodified builtin should export");
        let imported_store = ThemeStore::new(output.path().join("imported"));
        let imported =
            import_theme_pack_into_store(&pack_path, &imported_store).expect("import builtin pack");
        assert_eq!(imported.id, builtin_overlay_slug(&builtin_name));
        assert_eq!(imported.name, builtin_name);
        assert_eq!(imported.palette, palette_hex_from_theme(&builtin));
        assert_eq!(imported.assets, ThemeAssets::default());
        assert_eq!(imported.chrome, ThemeChrome::default());
        assert!(app.themes_settings.error.is_none());
    });
}

#[test]
fn themes_import_invalid_pack_reports_error_without_polluting_store() {
    with_temp_themes_root(|store| {
        let input = tempfile::tempdir().expect("input");
        let pack_path = input.path().join("broken.vwtheme");
        std::fs::write(&pack_path, b"not a zip archive").expect("write invalid pack");
        let mut app = test_app();

        let _ = update(
            &mut app,
            SettingsMessage::Themes(ThemesMessage::ImportPackPicked(Some(
                pack_path.to_string_lossy().into_owned(),
            ))),
        );

        assert!(
            !store.theme_asset_path("broken", "theme.json").exists(),
            "invalid pack must not create a theme directory"
        );
        assert!(
            app.themes_settings
                .error
                .as_ref()
                .is_some_and(|error| error.contains("导入主题包失败")),
            "invalid pack should set an import error, got {:?}",
            app.themes_settings.error
        );
        assert!(
            app.active_toast.as_ref().is_some_and(|toast| toast.message.contains("导入主题包失败"))
        );
    });
}

#[test]
fn themes_delete_custom_removes_from_store() {
    with_temp_themes_root(|store| {
        store.save(&sample_custom_theme()).expect("save");
        let theme = to_iced_theme(&sample_custom_theme()).expect("convert");

        let mut app = test_app();
        app.app_theme = theme;
        app.active_custom_theme_id = Some("mint-night".to_string());

        let _ = update(&mut app, SettingsMessage::Themes(ThemesMessage::Refresh));
        assert!(app.themes_settings.entries.iter().any(|entry| entry.id == "mint-night"));

        let _ = update(
            &mut app,
            SettingsMessage::Themes(ThemesMessage::DeleteCustom("mint-night".to_string())),
        );

        assert!(store.load("mint-night").is_err(), "theme file should be deleted");
        assert!(
            !app.themes_settings.entries.iter().any(|entry| entry.id == "mint-night"),
            "gallery should refresh without deleted theme"
        );
        assert_eq!(app.app_theme.to_string(), Theme::Light.to_string());
        assert!(app.active_custom_theme_id.is_none());
    });
}

#[test]
fn themes_apply_bundled_preset_but_cannot_delete_it() {
    with_temp_themes_root(|store| {
        let root = current_themes_root().expect("themes root");
        ensure_bundled_presets(&root).expect("seed bundled presets");
        let preset_id = list_bundled_preset_ids().into_iter().next().expect("bundled presets");
        let mut app = test_app();

        let _ = update(&mut app, SettingsMessage::Themes(ThemesMessage::Refresh));
        let _ = update(
            &mut app,
            SettingsMessage::Themes(ThemesMessage::ApplyCustom(preset_id.clone())),
        );
        assert_eq!(app.active_custom_theme_id.as_deref(), Some(preset_id.as_str()));

        let _ = update(
            &mut app,
            SettingsMessage::Themes(ThemesMessage::DeleteCustom(preset_id.clone())),
        );
        assert!(store.load(&preset_id).is_ok(), "preset must not be deleted");
        assert_eq!(app.active_custom_theme_id.as_deref(), Some(preset_id.as_str()));
        assert!(
            app.themes_settings.error.as_deref().is_some_and(|error| error.contains("不可删除"))
        );
    });
}

#[test]
fn themes_delete_custom_rejects_bundled_preset() {
    with_temp_themes_root(|store| {
        let root = current_themes_root().expect("themes root");
        ensure_bundled_presets(&root).expect("seed bundled presets");
        let preset_id = list_bundled_preset_ids().into_iter().next().expect("bundled preset");
        let theme_json = root.join(&preset_id).join("theme.json");
        let before = std::fs::read(&theme_json).expect("read preset before delete");
        let mut app = test_app();

        let _ = update(
            &mut app,
            SettingsMessage::Themes(ThemesMessage::DeleteCustom(preset_id.clone())),
        );

        assert!(store.load(&preset_id).is_ok(), "bundled preset must remain loadable");
        assert_eq!(
            std::fs::read(&theme_json).expect("read preset after rejected delete"),
            before,
            "rejected delete must not change bundled preset files"
        );
        assert!(
            app.themes_settings.error.as_deref().is_some_and(|error| error.contains("不可删除")),
            "rejection should set an error, got {:?}",
            app.themes_settings.error
        );
        assert!(
            app.active_toast.as_ref().is_some_and(|toast| toast.message.contains("不可删除")),
            "rejection should show an error toast, got {:?}",
            app.active_toast
        );
    });
}

#[test]
fn themes_restore_preset_default_reseeds_and_clears_modified() {
    with_temp_themes_root(|store| {
        let root = current_themes_root().expect("themes root");
        ensure_bundled_presets(&root).expect("seed bundled presets");
        let preset_id = list_bundled_preset_ids().into_iter().next().expect("bundled preset");
        let original = store.load(&preset_id).expect("load embedded default");
        let mut edited = original.clone();
        edited.name = "user-edited-preset".to_string();
        edited.palette.primary = "#010203".to_string();
        store.save(&edited).expect("save edited preset");

        let mut app = test_app();
        let _ = update(&mut app, SettingsMessage::Themes(ThemesMessage::Refresh));
        assert!(
            app.themes_settings
                .entries
                .iter()
                .find(|entry| entry.id == preset_id)
                .is_some_and(|entry| entry.modified),
            "edited preset should be marked modified before restore"
        );
        let _ = update(
            &mut app,
            SettingsMessage::Themes(ThemesMessage::ApplyCustom(preset_id.clone())),
        );
        let _ =
            update(&mut app, SettingsMessage::Themes(ThemesMessage::EditCustom(preset_id.clone())));

        let _ = update(
            &mut app,
            SettingsMessage::Themes(ThemesMessage::RestorePresetDefault(preset_id.clone())),
        );

        assert_eq!(
            store.load(&preset_id).expect("load restored preset"),
            original,
            "restore should reseed the embedded preset definition"
        );
        assert!(
            app.themes_settings
                .entries
                .iter()
                .find(|entry| entry.id == preset_id)
                .is_some_and(|entry| !entry.modified),
            "restored gallery entry should no longer be modified"
        );
        assert_eq!(app.themes_settings.mode, ThemesSettingsMode::List);
        assert!(app.themes_settings.draft.is_none(), "restoring edited preset should close editor");
        assert_eq!(app.active_custom_theme_id.as_deref(), Some(preset_id.as_str()));
        assert_eq!(
            app.app_theme.palette().primary,
            to_iced_theme(&original).expect("convert embedded default").palette().primary,
            "active preset should be reapplied after restore"
        );
    });
}

#[test]
fn themes_new_theme_requested_is_accepted_without_saving() {
    let mut app = test_app();
    let _task = update(&mut app, SettingsMessage::Themes(ThemesMessage::NewThemeRequested));
    assert_eq!(app.themes_settings.mode, ThemesSettingsMode::Edit);
    assert_eq!(app.themes_settings.editor_tab, ThemeEditorTab::Basics);
    assert!(app.themes_settings.draft.is_some());
}

#[test]
fn themes_editor_tab_selected_switches_and_closes_color_picker() {
    let mut app = test_app();
    let _ = update(&mut app, SettingsMessage::Themes(ThemesMessage::NewThemeRequested));
    let _ = update(
        &mut app,
        SettingsMessage::Themes(ThemesMessage::ColorPickerToggled(
            ThemeColorPickerTarget::Palette(ThemePaletteField::Primary),
        )),
    );
    assert!(app.themes_settings.color_picker_target.is_some());

    let _ = update(
        &mut app,
        SettingsMessage::Themes(ThemesMessage::EditorTabSelected(ThemeEditorTab::Assets)),
    );
    assert_eq!(app.themes_settings.editor_tab, ThemeEditorTab::Assets);
    assert!(app.themes_settings.color_picker_target.is_none());
}

#[test]
fn themes_editor_save_creates_custom_theme() {
    with_temp_themes_root(|store| {
        let mut app = test_app();
        let _ = update(&mut app, SettingsMessage::Themes(ThemesMessage::NewThemeRequested));

        let _ = update(
            &mut app,
            SettingsMessage::Themes(ThemesMessage::DraftNameChanged("Ocean Breeze".to_string())),
        );
        let _ = update(
            &mut app,
            SettingsMessage::Themes(ThemesMessage::DraftTaglineChanged(
                "Soft blue accents".to_string(),
            )),
        );
        let _ = update(
            &mut app,
            SettingsMessage::Themes(ThemesMessage::DraftPaletteChanged(
                ThemePaletteField::Background,
                "#0a1628".to_string(),
            )),
        );
        let _ = update(
            &mut app,
            SettingsMessage::Themes(ThemesMessage::DraftPaletteChanged(
                ThemePaletteField::Text,
                "#e8f1ff".to_string(),
            )),
        );
        let _ = update(
            &mut app,
            SettingsMessage::Themes(ThemesMessage::DraftPaletteChanged(
                ThemePaletteField::Primary,
                "#38bdf8".to_string(),
            )),
        );
        let _ = update(
            &mut app,
            SettingsMessage::Themes(ThemesMessage::DraftPaletteChanged(
                ThemePaletteField::Success,
                "#22c55e".to_string(),
            )),
        );
        let _ = update(
            &mut app,
            SettingsMessage::Themes(ThemesMessage::DraftPaletteChanged(
                ThemePaletteField::Warning,
                "#f59e0b".to_string(),
            )),
        );
        let _ = update(
            &mut app,
            SettingsMessage::Themes(ThemesMessage::DraftPaletteChanged(
                ThemePaletteField::Danger,
                "#ef4444".to_string(),
            )),
        );

        let draft_id = app.themes_settings.draft.as_ref().expect("draft").id.clone();

        let _ = update(&mut app, SettingsMessage::Themes(ThemesMessage::SaveDraft));

        assert_eq!(app.themes_settings.mode, ThemesSettingsMode::List);
        assert!(app.themes_settings.draft.is_none());
        assert!(
            app.themes_settings
                .entries
                .iter()
                .any(|entry| entry.id == draft_id && entry.name == "Ocean Breeze"),
            "saved theme should appear in gallery"
        );
        let loaded = store.load(&draft_id).expect("theme.json on disk");
        assert_eq!(loaded.name, "Ocean Breeze");
        assert_eq!(loaded.palette.primary, "#38bdf8");
    });
}

#[test]
fn themes_editor_rejects_invalid_palette_hex() {
    with_temp_themes_root(|store| {
        let mut app = test_app();
        let _ = update(&mut app, SettingsMessage::Themes(ThemesMessage::NewThemeRequested));
        let _ = update(
            &mut app,
            SettingsMessage::Themes(ThemesMessage::DraftNameChanged("Bad Colors".to_string())),
        );
        let draft_id = app.themes_settings.draft.as_ref().expect("draft").id.clone();
        let _ = update(
            &mut app,
            SettingsMessage::Themes(ThemesMessage::DraftPaletteChanged(
                ThemePaletteField::Primary,
                "zzz".to_string(),
            )),
        );

        let _ = update(&mut app, SettingsMessage::Themes(ThemesMessage::SaveDraft));

        assert_eq!(app.themes_settings.mode, ThemesSettingsMode::Edit);
        assert!(app.themes_settings.draft.is_some());
        assert!(
            app.themes_settings.error.as_ref().is_some_and(|err| {
                err.contains("primary") || err.contains("hex") || err.contains("颜色")
            }),
            "should surface validation error, got {:?}",
            app.themes_settings.error
        );
        assert!(store.load(&draft_id).is_err(), "invalid palette must not write theme.json");
    });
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

#[test]
fn themes_editor_save_persists_cover_image() {
    with_temp_themes_root(|store| {
        let fixtures = tempfile::tempdir().expect("fixtures");
        let cover_src = fixtures.path().join("photo.png");
        std::fs::write(&cover_src, minimal_png_bytes()).expect("write cover");

        let mut app = test_app();
        let _ = update(&mut app, SettingsMessage::Themes(ThemesMessage::NewThemeRequested));
        let _ = update(
            &mut app,
            SettingsMessage::Themes(ThemesMessage::DraftNameChanged("Cover Theme".to_string())),
        );
        let _ = update(
            &mut app,
            SettingsMessage::Themes(ThemesMessage::CoverPicked(Some(
                cover_src.to_string_lossy().into_owned(),
            ))),
        );

        let draft_id = app.themes_settings.draft.as_ref().expect("draft").id.clone();

        let _ = update(&mut app, SettingsMessage::Themes(ThemesMessage::SaveDraft));

        assert_eq!(app.themes_settings.mode, ThemesSettingsMode::List);
        let loaded = store.load(&draft_id).expect("theme.json on disk");
        assert_eq!(loaded.assets.cover.as_deref(), Some("cover.png"));
        let cover_file = store.theme_asset_path(&draft_id, "cover.png");
        assert!(cover_file.is_file(), "cover.png should exist at {}", cover_file.display());
        assert_eq!(std::fs::read(&cover_file).expect("read cover"), minimal_png_bytes());

        let gallery = app
            .themes_settings
            .entries
            .iter()
            .find(|entry| entry.id == draft_id)
            .expect("gallery entry");
        assert!(
            gallery.cover_path.as_ref().is_some_and(|path| {
                std::path::Path::new(path).file_name().and_then(|n| n.to_str()) == Some("cover.png")
            }),
            "gallery entry should expose cover path, got {:?}",
            gallery.cover_path
        );
    });
}

#[test]
fn themes_editor_save_persists_chat_panel_assets_and_resolves_skin() {
    with_temp_themes_root(|store| {
        let fixtures = tempfile::tempdir().expect("fixtures");
        let header_src = fixtures.path().join("header.png");
        std::fs::write(&header_src, minimal_png_bytes()).expect("write header");

        let mut app = test_app();
        let _ = update(&mut app, SettingsMessage::Themes(ThemesMessage::NewThemeRequested));
        let _ = update(
            &mut app,
            SettingsMessage::Themes(ThemesMessage::DraftNameChanged("Panel Theme".to_string())),
        );
        let _ = update(
            &mut app,
            SettingsMessage::Themes(ThemesMessage::ChatHeaderPicked(Some(
                header_src.to_string_lossy().into_owned(),
            ))),
        );

        let draft_id = app.themes_settings.draft.as_ref().expect("draft").id.clone();

        let _ = update(&mut app, SettingsMessage::Themes(ThemesMessage::SaveDraft));

        let loaded = store.load(&draft_id).expect("theme.json on disk");
        assert_eq!(loaded.assets.chat_header.as_deref(), Some("chat_header.png"));
        assert!(store.theme_asset_path(&draft_id, "chat_header.png").is_file());

        let _ =
            update(&mut app, SettingsMessage::Themes(ThemesMessage::ApplyCustom(draft_id.clone())));
        let skin = app.active_theme_skin.as_ref().expect("active skin");
        assert_eq!(
            skin.chat_header_path.as_ref().and_then(|p| p.file_name()).and_then(|n| n.to_str()),
            Some("chat_header.png")
        );
        assert!(skin.chat_header_path.as_ref().is_some_and(|p| p.is_file()));
    });
}

#[test]
fn themes_editor_saves_per_zone_image_fit_and_alpha() {
    with_temp_themes_root(|store| {
        let mut app = test_app();
        let _ = update(&mut app, SettingsMessage::Themes(ThemesMessage::NewThemeRequested));
        let _ = update(
            &mut app,
            SettingsMessage::Themes(ThemesMessage::DraftNameChanged("Zone Fit Theme".to_string())),
        );

        for (field, value) in [
            (ThemeChromeField::PanelAlpha, "200"),
            (ThemeChromeField::ChatHeaderAlpha, "160"),
            (ThemeChromeField::ChatBodyAlpha, "180"),
            (ThemeChromeField::ChatInputAlpha, "220"),
            (ThemeChromeField::ChatHeaderImageFit, "contain"),
            (ThemeChromeField::ChatBodyImageFit, "fill"),
            (ThemeChromeField::ChatInputImageFit, "scale_down"),
        ] {
            let _ = update(
                &mut app,
                SettingsMessage::Themes(ThemesMessage::DraftChromeChanged(
                    field,
                    value.to_string(),
                )),
            );
        }

        let draft = app.themes_settings.draft.as_ref().expect("draft");
        assert_eq!(draft.chrome_panel_alpha, "200");
        assert_eq!(draft.chrome_chat_header_alpha, "160");
        assert_eq!(draft.chrome_chat_body_alpha, "180");
        assert_eq!(draft.chrome_chat_input_alpha, "220");
        assert_eq!(draft.chrome_chat_header_image_fit, "contain");
        assert_eq!(draft.chrome_chat_body_image_fit, "fill");
        assert_eq!(draft.chrome_chat_input_image_fit, "scale_down");

        let draft_id = draft.id.clone();
        let _ = update(&mut app, SettingsMessage::Themes(ThemesMessage::SaveDraft));

        let loaded = store.load(&draft_id).expect("theme.json on disk");
        assert_eq!(loaded.chrome.panel_alpha, Some(200));
        assert_eq!(loaded.chrome.chat_header_alpha, Some(160));
        assert_eq!(loaded.chrome.chat_body_alpha, Some(180));
        assert_eq!(loaded.chrome.chat_input_alpha, Some(220));
        assert_eq!(loaded.chrome.chat_header_image_fit.as_deref(), Some("contain"));
        assert_eq!(loaded.chrome.chat_body_image_fit.as_deref(), Some("fill"));
        assert_eq!(loaded.chrome.chat_input_image_fit.as_deref(), Some("scale_down"));

        let _ = update(&mut app, SettingsMessage::Themes(ThemesMessage::EditCustom(draft_id)));
        let draft = app.themes_settings.draft.as_ref().expect("reopened draft");
        assert_eq!(draft.chrome_chat_header_image_fit, "contain");
        assert_eq!(draft.chrome_chat_body_image_fit, "fill");
        assert_eq!(draft.chrome_chat_input_image_fit, "scale_down");
        assert_eq!(draft.chrome_chat_header_alpha, "160");
        assert_eq!(draft.chrome_chat_body_alpha, "180");
        assert_eq!(draft.chrome_chat_input_alpha, "220");
        assert_eq!(draft.chrome_panel_alpha, "200");
    });
}

#[test]
fn themes_editor_rejects_invalid_chrome_hex() {
    with_temp_themes_root(|store| {
        let mut app = test_app();
        let _ = update(&mut app, SettingsMessage::Themes(ThemesMessage::NewThemeRequested));
        let _ = update(
            &mut app,
            SettingsMessage::Themes(ThemesMessage::DraftNameChanged("Bad Chrome".to_string())),
        );
        let draft_id = app.themes_settings.draft.as_ref().expect("draft").id.clone();
        let _ = update(
            &mut app,
            SettingsMessage::Themes(ThemesMessage::DraftChromeChanged(
                ThemeChromeField::InputBg,
                "zzz".to_string(),
            )),
        );

        let _ = update(&mut app, SettingsMessage::Themes(ThemesMessage::SaveDraft));

        assert_eq!(app.themes_settings.mode, ThemesSettingsMode::Edit);
        assert!(app.themes_settings.draft.is_some());
        assert!(
            app.themes_settings.error.as_ref().is_some_and(|err| {
                err.contains("input_bg") || err.contains("hex") || err.contains("颜色")
            }),
            "should surface chrome validation error, got {:?}",
            app.themes_settings.error
        );
        assert!(store.load(&draft_id).is_err(), "invalid chrome must not write theme.json");
    });
}

#[test]
fn themes_editor_save_refreshes_applied_custom_theme() {
    with_temp_themes_root(|store| {
        store.save(&sample_custom_theme()).expect("save");
        let mut app = test_app();
        let _ = update(
            &mut app,
            SettingsMessage::Themes(ThemesMessage::ApplyCustom("mint-night".to_string())),
        );
        assert_eq!(app.active_custom_theme_id.as_deref(), Some("mint-night"));

        let _ = update(
            &mut app,
            SettingsMessage::Themes(ThemesMessage::EditCustom("mint-night".to_string())),
        );
        assert_eq!(app.themes_settings.mode, ThemesSettingsMode::Edit);

        let _ = update(
            &mut app,
            SettingsMessage::Themes(ThemesMessage::DraftPaletteChanged(
                ThemePaletteField::Primary,
                "#14b8a6".to_string(),
            )),
        );
        let _ = update(
            &mut app,
            SettingsMessage::Themes(ThemesMessage::DraftNameChanged(
                "Mint Night Updated".to_string(),
            )),
        );

        let _ = update(&mut app, SettingsMessage::Themes(ThemesMessage::SaveDraft));

        let loaded = store.load("mint-night").expect("updated on disk");
        assert_eq!(loaded.id, "mint-night");
        assert_eq!(loaded.name, "Mint Night Updated");
        assert_eq!(loaded.palette.primary, "#14b8a6");

        let expected = to_iced_theme(&loaded).expect("convert");
        assert!(matches!(app.app_theme, Theme::Custom(_)));
        assert_eq!(app.app_theme.to_string(), "Mint Night Updated");
        assert_eq!(app.app_theme.palette(), expected.palette());
        assert_eq!(app.active_custom_theme_id.as_deref(), Some("mint-night"));
        assert_eq!(app.themes_settings.mode, ThemesSettingsMode::List);
    });
}

#[test]
fn active_theme_background_path_set_on_apply_custom() {
    with_temp_themes_root(|store| {
        let fixtures = tempfile::tempdir().expect("fixtures");
        let background_src = fixtures.path().join("wall.png");
        std::fs::write(&background_src, minimal_png_bytes()).expect("write background");

        let mut definition = sample_custom_theme();
        definition.id = "wall-night".to_string();
        definition.name = "Wall Night".to_string();
        let saved = store
            .save_with_sources(
                &definition,
                &ThemeAssetSources {
                    cover: None,
                    background: Some(background_src),
                    ..Default::default()
                },
            )
            .expect("save with background");
        assert_eq!(saved.assets.background.as_deref(), Some("background.png"));

        let mut app = test_app();
        let _ = update(
            &mut app,
            SettingsMessage::Themes(ThemesMessage::ApplyCustom("wall-night".to_string())),
        );

        assert_eq!(app.active_custom_theme_id.as_deref(), Some("wall-night"));
        let skin = app.active_theme_skin.as_ref().expect("active skin");
        assert_eq!(
            skin.background_path.as_ref().and_then(|p| p.file_name()).and_then(|n| n.to_str()),
            Some("background.png")
        );
        assert!(
            skin.background_path.as_ref().is_some_and(|p| p.is_file()),
            "background path should point to theme directory file"
        );
    });
}

#[test]
fn active_theme_background_cleared_on_builtin() {
    with_temp_themes_root(|store| {
        let fixtures = tempfile::tempdir().expect("fixtures");
        let background_src = fixtures.path().join("wall.png");
        std::fs::write(&background_src, minimal_png_bytes()).expect("write background");

        let mut definition = sample_custom_theme();
        definition.id = "wall-night".to_string();
        let _ = store
            .save_with_sources(
                &definition,
                &ThemeAssetSources {
                    cover: None,
                    background: Some(background_src),
                    ..Default::default()
                },
            )
            .expect("save");

        let mut app = test_app();
        let _ = update(
            &mut app,
            SettingsMessage::Themes(ThemesMessage::ApplyCustom("wall-night".to_string())),
        );
        assert!(app.active_theme_skin.is_some());

        let _ = update(
            &mut app,
            SettingsMessage::Themes(ThemesMessage::ApplyBuiltin(Theme::Light.to_string())),
        );

        assert!(app.active_custom_theme_id.is_none());
        assert!(app.active_theme_skin.is_none(), "builtin theme must clear wallpaper cache");
    });
}

#[test]
fn themes_edit_builtin_save_and_restore_overlay() {
    with_temp_themes_root(|_store| {
        let builtin_name = Theme::Dark.to_string();
        let mut app = test_app();

        let _ = update(
            &mut app,
            SettingsMessage::Themes(ThemesMessage::EditBuiltin(builtin_name.clone())),
        );
        assert_eq!(app.themes_settings.mode, ThemesSettingsMode::Edit);
        let draft = app.themes_settings.draft.as_ref().expect("draft");
        assert_eq!(draft.builtin_base.as_deref(), Some(builtin_name.as_str()));
        assert!(draft.id_readonly);

        let _ = update(
            &mut app,
            SettingsMessage::Themes(ThemesMessage::DraftPaletteChanged(
                ThemePaletteField::Primary,
                "#14b8a6".to_string(),
            )),
        );
        let _ = update(&mut app, SettingsMessage::Themes(ThemesMessage::SaveDraft));

        assert_eq!(app.themes_settings.mode, ThemesSettingsMode::List);
        let root = desktop_theme::current_themes_root().expect("root");
        let overlay = desktop_theme::load_builtin_overlay(&root, &builtin_name)
            .expect("load")
            .expect("overlay saved");
        assert_eq!(overlay.palette.primary, "#14b8a6");

        let gallery = app
            .themes_settings
            .entries
            .iter()
            .find(|entry| entry.id == builtin_name)
            .expect("gallery builtin");
        assert!(gallery.modified, "gallery should mark builtin as modified");
        assert_eq!(gallery.palette.primary, "#14b8a6");

        let _ = update(
            &mut app,
            SettingsMessage::Themes(ThemesMessage::ApplyBuiltin(builtin_name.clone())),
        );
        assert_eq!(app.app_theme.to_string(), builtin_name);
        assert_eq!(app.app_theme.palette().primary, iced::Color::from_rgb8(0x14, 0xb8, 0xa6));
        assert!(app.active_custom_theme_id.is_none());

        let _ = update(
            &mut app,
            SettingsMessage::Themes(ThemesMessage::RestoreBuiltinDefault(builtin_name.clone())),
        );

        let overlay_dir =
            root.join("overlays").join(desktop_theme::builtin_overlay_slug(&builtin_name));
        assert!(!overlay_dir.exists(), "restore must remove overlay directory");
        assert_eq!(app.app_theme, Theme::Dark);
        assert_eq!(app.app_theme.palette(), Theme::Dark.palette());
        let gallery = app
            .themes_settings
            .entries
            .iter()
            .find(|entry| entry.id == builtin_name)
            .expect("gallery builtin after restore");
        assert!(!gallery.modified);
    });
}

#[test]
fn themes_editor_color_picker_sets_palette_hex() {
    let mut app = test_app();
    let _ = update(&mut app, SettingsMessage::Themes(ThemesMessage::NewThemeRequested));

    let _ = update(
        &mut app,
        SettingsMessage::Themes(ThemesMessage::ColorPickerToggled(
            ThemeColorPickerTarget::Palette(ThemePaletteField::Primary),
        )),
    );
    assert_eq!(
        app.themes_settings.color_picker_target,
        Some(ThemeColorPickerTarget::Palette(ThemePaletteField::Primary))
    );

    let _ = update(
        &mut app,
        SettingsMessage::Themes(ThemesMessage::ColorPickerColorChanged("#aabbcc".to_string())),
    );
    let draft = app.themes_settings.draft.as_ref().expect("draft");
    assert_eq!(draft.primary, "#aabbcc");

    let _ = update(&mut app, SettingsMessage::Themes(ThemesMessage::ColorPickerClosed));
    assert!(app.themes_settings.color_picker_target.is_none());
    let draft = app.themes_settings.draft.as_ref().expect("draft after close");
    assert_eq!(draft.primary, "#aabbcc", "closing picker must keep the committed hex");
}

#[test]
fn themes_editor_manual_hex_input_updates_draft() {
    let mut app = test_app();
    let _ = update(&mut app, SettingsMessage::Themes(ThemesMessage::NewThemeRequested));

    let _ = update(
        &mut app,
        SettingsMessage::Themes(ThemesMessage::DraftPaletteChanged(
            ThemePaletteField::Background,
            "#112233".to_string(),
        )),
    );
    let draft = app.themes_settings.draft.as_ref().expect("draft");
    assert_eq!(draft.background, "#112233");

    let _ = update(
        &mut app,
        SettingsMessage::Themes(ThemesMessage::DraftChromeChanged(
            ThemeChromeField::InputBg,
            "#445566".to_string(),
        )),
    );
    let draft = app.themes_settings.draft.as_ref().expect("draft");
    assert_eq!(draft.chrome_input_bg, "#445566");
}

#[test]
fn themes_gallery_page_clamps_on_refresh_after_shrink() {
    with_temp_themes_root(|store| {
        let page_size = super::gallery::GALLERY_PAGE_SIZE;
        for index in 0..page_size {
            let mut theme = sample_custom_theme();
            theme.id = format!("extra-{index}");
            theme.name = format!("Extra {index}");
            store.save(&theme).expect("save extra");
        }

        let mut app = test_app();
        let _ = update(&mut app, SettingsMessage::Themes(ThemesMessage::Refresh));
        let total = super::gallery::gallery_card_count(&app.themes_settings.entries);
        assert!(total > page_size, "expected more than one page, got {total}");

        let last_page = (total - 1) / page_size;
        app.themes_settings.page_index = last_page;
        assert!(app.themes_settings.page_index > 0);

        for index in 0..page_size {
            store.delete(&format!("extra-{index}")).expect("delete");
        }
        let _ = update(&mut app, SettingsMessage::Themes(ThemesMessage::Refresh));

        let remaining = super::gallery::gallery_card_count(&app.themes_settings.entries);
        let max_page = remaining.div_ceil(page_size).saturating_sub(1);
        assert!(
            app.themes_settings.page_index <= max_page,
            "page_index {} should clamp to <= {max_page} after shrink to {remaining}",
            app.themes_settings.page_index
        );
    });
}

#[test]
fn themes_gallery_next_prev_page_clamps() {
    with_temp_themes_root(|store| {
        store.save(&sample_custom_theme()).expect("save");
        let mut app = test_app();
        let _ = update(&mut app, SettingsMessage::Themes(ThemesMessage::Refresh));

        app.themes_settings.page_index = 0;
        let _ = update(&mut app, SettingsMessage::Themes(ThemesMessage::GalleryPrevPage));
        assert_eq!(app.themes_settings.page_index, 0);

        let total = super::gallery::gallery_card_count(&app.themes_settings.entries);
        let page_size = super::gallery::GALLERY_PAGE_SIZE;
        let max_page = total.div_ceil(page_size).saturating_sub(1);
        app.themes_settings.page_index = max_page;
        let _ = update(&mut app, SettingsMessage::Themes(ThemesMessage::GalleryNextPage));
        assert_eq!(app.themes_settings.page_index, max_page);

        if max_page > 0 {
            app.themes_settings.page_index = 0;
            let _ = update(&mut app, SettingsMessage::Themes(ThemesMessage::GalleryNextPage));
            assert_eq!(app.themes_settings.page_index, 1);
        }
    });
}

const VALID_CUSTOM_SVG: &[u8] =
    br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24"><path d="M5 12h14"/></svg>"##;

#[test]
fn themes_editor_saves_glass_lighting_and_blend_textures() {
    with_temp_themes_root(|store| {
        let fixtures = tempfile::tempdir().expect("fixtures");
        let sidebar_src = fixtures.path().join("sidebar.png");
        let rim_src = fixtures.path().join("rim.png");
        std::fs::write(&sidebar_src, minimal_png_bytes()).expect("write sidebar");
        std::fs::write(&rim_src, minimal_png_bytes()).expect("write rim");

        let mut app = test_app();
        let initial_rev = app.themes_settings.frosted_cache_revision;
        let _ = update(&mut app, SettingsMessage::Themes(ThemesMessage::NewThemeRequested));
        let _ = update(
            &mut app,
            SettingsMessage::Themes(ThemesMessage::DraftNameChanged("Obsidian Studio".to_string())),
        );
        let _ = update(
            &mut app,
            SettingsMessage::Themes(ThemesMessage::ApplyGlassPreset(
                ThemeGlassPreset::ObsidianGlass,
            )),
        );
        let _ =
            update(&mut app, SettingsMessage::Themes(ThemesMessage::DraftBlurRadiusChanged(30)));
        let _ = update(
            &mut app,
            SettingsMessage::Themes(ThemesMessage::DraftSpecularIntensityChanged(86)),
        );
        let _ =
            update(&mut app, SettingsMessage::Themes(ThemesMessage::DraftHairlineAlphaChanged(11)));
        let _ = update(
            &mut app,
            SettingsMessage::Themes(ThemesMessage::DraftAmbientGlowChanged(
                AmbientGlowStyle::Aurora,
            )),
        );
        let _ = update(
            &mut app,
            SettingsMessage::Themes(ThemesMessage::DraftWindowBackdropChanged(
                WindowBackdropPreference::LiquidGlass,
            )),
        );
        let _ = update(
            &mut app,
            SettingsMessage::Themes(ThemesMessage::DraftChromeDensityChanged(
                ChromeDensity::Minimal,
            )),
        );
        let _ = update(
            &mut app,
            SettingsMessage::Themes(ThemesMessage::DraftSidebarAlphaChanged(Some(212))),
        );
        let _ = update(
            &mut app,
            SettingsMessage::Themes(ThemesMessage::DraftTopbarAlphaChanged(Some(204))),
        );
        let _ = update(
            &mut app,
            SettingsMessage::Themes(ThemesMessage::DraftModalAlphaChanged(Some(242))),
        );
        let _ =
            update(&mut app, SettingsMessage::Themes(ThemesMessage::DraftSidebarFadePxChanged(44)));
        let _ = update(
            &mut app,
            SettingsMessage::Themes(ThemesMessage::SidebarBgPicked(Some(
                sidebar_src.to_string_lossy().into_owned(),
            ))),
        );
        let _ = update(
            &mut app,
            SettingsMessage::Themes(ThemesMessage::ComposerRimTexturePicked(Some(
                rim_src.to_string_lossy().into_owned(),
            ))),
        );

        let draft_id = app.themes_settings.draft.as_ref().expect("draft").id.clone();
        let _ = update(&mut app, SettingsMessage::Themes(ThemesMessage::SaveDraft));

        assert_eq!(app.themes_settings.mode, ThemesSettingsMode::List);
        assert!(app.themes_settings.frosted_cache_revision > initial_rev);

        let loaded = store.load(&draft_id).expect("saved glass theme");
        assert_eq!(loaded.chrome.glass_style, Some(GlassStyle::Obsidian));
        assert_eq!(loaded.chrome.blur_radius_px, Some(30));
        assert_eq!(loaded.chrome.specular_intensity, Some(86));
        assert_eq!(loaded.chrome.hairline_alpha, Some(11));
        assert_eq!(loaded.chrome.ambient_glow, Some(AmbientGlowStyle::Aurora));
        assert_eq!(loaded.chrome.window_backdrop, Some(WindowBackdropPreference::LiquidGlass));
        assert_eq!(loaded.chrome.chrome_density, Some(ChromeDensity::Minimal));
        assert_eq!(loaded.chrome.sidebar_alpha, Some(212));
        assert_eq!(loaded.chrome.topbar_alpha, Some(204));
        assert_eq!(loaded.chrome.modal_alpha, Some(242));
        assert_eq!(loaded.chrome.sidebar_fade_px, Some(44));
        assert_eq!(loaded.assets.sidebar_bg.as_deref(), Some("sidebar_bg.png"));
        assert_eq!(loaded.assets.composer_rim_texture.as_deref(), Some("composer_rim_texture.png"));
        assert!(store.theme_asset_path(&draft_id, "sidebar_bg.png").is_file());
        assert!(store.theme_asset_path(&draft_id, "composer_rim_texture.png").is_file());

        let _ =
            update(&mut app, SettingsMessage::Themes(ThemesMessage::ApplyCustom(draft_id.clone())));
        let skin = app.active_theme_skin.as_ref().expect("active skin");
        assert!(skin.sidebar_bg_path.as_ref().is_some_and(|p| p.is_file()));
        assert!(skin.composer_rim_texture_path.as_ref().is_some_and(|p| p.is_file()));
        assert_eq!(skin.chrome.glass_style, Some(GlassStyle::Obsidian));
    });
}

#[test]
fn themes_editor_icon_workshop_assigns_named_icon_and_resets() {
    with_temp_themes_root(|store| {
        let mut app = test_app();
        let _ = update(&mut app, SettingsMessage::Themes(ThemesMessage::NewThemeRequested));
        let _ = update(
            &mut app,
            SettingsMessage::Themes(ThemesMessage::DraftNameChanged("Icon Craft".to_string())),
        );
        let _ = update(
            &mut app,
            SettingsMessage::Themes(ThemesMessage::EditorTabSelected(ThemeEditorTab::Icons)),
        );
        let _ = update(
            &mut app,
            SettingsMessage::Themes(ThemesMessage::DraftIconFamilyChanged(Some(
                "shiju-glass".to_string(),
            ))),
        );
        let _ = update(
            &mut app,
            SettingsMessage::Themes(ThemesMessage::DraftIconStrokeStyleChanged(Some(
                IconStrokeStyle::Thin,
            ))),
        );
        let _ = update(
            &mut app,
            SettingsMessage::Themes(ThemesMessage::DraftIconTintModeChanged(Some(
                IconTintMode::AdaptiveGlass,
            ))),
        );
        let _ = update(
            &mut app,
            SettingsMessage::Themes(ThemesMessage::IconSlotSelected("composer.send".to_string())),
        );
        let _ = update(
            &mut app,
            SettingsMessage::Themes(ThemesMessage::IconPickerFamilyChanged("feather".to_string())),
        );
        let _ = update(&mut app, SettingsMessage::Themes(ThemesMessage::IconPickerNextPage));
        assert_eq!(app.themes_settings.draft.as_ref().expect("draft").icon_picker_page, 1);
        let _ = update(
            &mut app,
            SettingsMessage::Themes(ThemesMessage::IconSearchQueryChanged("send".to_string())),
        );
        assert_eq!(
            app.themes_settings.draft.as_ref().expect("draft").icon_picker_page,
            0,
            "changing search query must reset page to 0"
        );
        let _ = update(
            &mut app,
            SettingsMessage::Themes(ThemesMessage::AssignBuiltInSlotIcon {
                slot: "composer.send".to_string(),
                family: "feather".to_string(),
                name: "send".to_string(),
            }),
        );

        let draft_id = app.themes_settings.draft.as_ref().expect("draft").id.clone();
        let _ = update(&mut app, SettingsMessage::Themes(ThemesMessage::SaveDraft));

        let loaded = store.load(&draft_id).expect("saved icon theme");
        assert_eq!(loaded.icons.family.as_deref(), Some("shiju-glass"));
        assert_eq!(loaded.icons.stroke_style, Some(IconStrokeStyle::Thin));
        assert_eq!(loaded.icons.tint_mode, Some(IconTintMode::AdaptiveGlass));
        assert_eq!(
            loaded.icons.overrides.get("composer.send"),
            Some(&ThemeIconSource::named("feather", "send"))
        );

        let _ = update(&mut app, SettingsMessage::Themes(ThemesMessage::EditCustom(draft_id)));
        let _ = update(
            &mut app,
            SettingsMessage::Themes(ThemesMessage::ResetSlotIcon("composer.send".to_string())),
        );
        assert!(
            !app.themes_settings
                .draft
                .as_ref()
                .expect("draft")
                .icon_overrides
                .contains_key("composer.send")
        );
    });
}

#[test]
fn themes_editor_uploads_valid_custom_svg_and_rejects_malicious_svg() {
    with_temp_themes_root(|store| {
        let fixtures = tempfile::tempdir().expect("fixtures");
        let valid_svg = fixtures.path().join("custom_send.svg");
        let malicious_svg = fixtures.path().join("xss.svg");
        let wrong_ext = fixtures.path().join("not_svg.png");
        std::fs::write(&valid_svg, VALID_CUSTOM_SVG).expect("write valid svg");
        std::fs::write(
            &malicious_svg,
            b"<svg xmlns='http://www.w3.org/2000/svg'><script>alert(1)</script></svg>",
        )
        .expect("write malicious svg");
        std::fs::write(&wrong_ext, minimal_png_bytes()).expect("write png");

        let mut app = test_app();
        let _ = update(&mut app, SettingsMessage::Themes(ThemesMessage::NewThemeRequested));
        let _ = update(
            &mut app,
            SettingsMessage::Themes(ThemesMessage::DraftNameChanged("Custom SVG".to_string())),
        );

        // Reject malicious SVG
        let _ = update(
            &mut app,
            SettingsMessage::Themes(ThemesMessage::CustomSlotSvgPicked {
                slot: "composer.send".to_string(),
                path: Some(malicious_svg.to_string_lossy().into_owned()),
            }),
        );
        let draft = app.themes_settings.draft.as_ref().expect("draft");
        assert!(draft.icon_picker_error.is_some(), "malicious svg must set picker error");
        assert!(draft.icon_overrides.is_empty(), "malicious svg must not mutate overrides");
        assert!(app.themes_settings.error.is_some());

        // Reject non-svg extension
        let _ = update(
            &mut app,
            SettingsMessage::Themes(ThemesMessage::CustomSlotSvgPicked {
                slot: "composer.send".to_string(),
                path: Some(wrong_ext.to_string_lossy().into_owned()),
            }),
        );
        assert!(app.themes_settings.draft.as_ref().expect("draft").icon_overrides.is_empty());

        // Accept valid SVG and persist to icons/<slot>.svg
        let _ = update(
            &mut app,
            SettingsMessage::Themes(ThemesMessage::CustomSlotSvgPicked {
                slot: "composer.send".to_string(),
                path: Some(valid_svg.to_string_lossy().into_owned()),
            }),
        );
        let draft = app.themes_settings.draft.as_ref().expect("draft");
        assert!(draft.icon_picker_error.is_none());
        assert_eq!(
            draft.icon_overrides.get("composer.send"),
            Some(&ThemeIconSource::asset("icons/composer.send.svg"))
        );

        let draft_id = draft.id.clone();
        let _ = update(&mut app, SettingsMessage::Themes(ThemesMessage::SaveDraft));

        let loaded = store.load(&draft_id).expect("saved custom svg theme");
        assert_eq!(
            loaded.icons.overrides.get("composer.send"),
            Some(&ThemeIconSource::asset("icons/composer.send.svg"))
        );
        let icon_file = store
            .theme_icon_asset_path(&draft_id, "icons/composer.send.svg")
            .expect("safe icon path");
        assert!(icon_file.is_file());
        assert_eq!(std::fs::read(&icon_file).expect("read saved icon"), VALID_CUSTOM_SVG);

        // Export to .shijutheme pack and re-import to verify full roundtrip
        let export_dir = tempfile::tempdir().expect("export dir");
        let pack_path = export_dir.path().join("custom-svg.shijutheme");
        let _ = update(
            &mut app,
            SettingsMessage::Themes(ThemesMessage::ExportPackPicked {
                theme_id: draft_id.clone(),
                path: Some(pack_path.to_string_lossy().into_owned()),
            }),
        );
        assert!(pack_path.is_file());
        let imported_store = ThemeStore::new(export_dir.path().join("reimported"));
        let reimported =
            import_theme_pack_into_store(&pack_path, &imported_store).expect("reimport pack");
        assert_eq!(
            reimported.icons.overrides.get("composer.send"),
            Some(&ThemeIconSource::asset("icons/composer.send.svg"))
        );
    });
}

#[test]
fn themes_apply_and_save_syncs_active_icon_overrides() {
    with_temp_themes_root(|store| {
        let mut definition = sample_custom_theme();
        definition.id = "feather-sync".to_string();
        definition.name = "Feather Sync".to_string();
        definition.icons.family = Some("feather".to_string());
        definition
            .icons
            .overrides
            .insert("composer.send".to_string(), ThemeIconSource::named("feather", "send"));
        store.save(&definition).expect("save feather theme");

        let mut app = test_app();
        let _ = update(
            &mut app,
            SettingsMessage::Themes(ThemesMessage::ApplyCustom("feather-sync".to_string())),
        );
        let active = desktop_assets::assets::active_icon_overrides();
        assert_eq!(active.family(), Some("feather"));
        assert!(active.slot_handles().contains_key(&desktop_assets::assets::Icon::ArrowUp));

        let _ = update(
            &mut app,
            SettingsMessage::Themes(ThemesMessage::ApplyBuiltin(Theme::Light.to_string())),
        );
        assert!(desktop_assets::assets::active_icon_overrides().is_empty());
    });
}

struct App {
    themes_settings: super::state::ThemesSettingsState,
    app_theme: Theme,
    active_custom_theme_id: Option<String>,
    active_theme_skin: Option<desktop_theme::ActiveThemeSkin>,
    active_toast: Option<Toast>,
}
#[derive(Debug)]
struct Toast {
    message: String,
}
enum SettingsMessage {
    Themes(ThemesMessage),
}
fn update(app: &mut App, message: SettingsMessage) -> iced::Task<ThemesMessage> {
    let SettingsMessage::Themes(message) = message;
    let mut inputs = super::update::Update {
        themes_settings: &mut app.themes_settings,
        app_theme: &mut app.app_theme,
        active_custom_theme_id: &mut app.active_custom_theme_id,
        active_theme_skin: &mut app.active_theme_skin,
        effects: Vec::new(),
    };
    let task = super::update::update(&mut inputs, message);
    for effect in inputs.effects {
        if let super::update::Effect::Toast(_, source, arguments) = effect {
            app.active_toast = Some(Toast {
                message: desktop_i18n::format::Message::new(source, arguments)
                    .render(desktop_i18n::I18n::new(config_ui::DesktopLocale::SimplifiedChinese))
                    .expect("valid toast template"),
            });
        }
    }
    task
}

#[test]
fn sampled_color_only_applies_to_the_open_picker_target() {
    let mut app = test_app();
    let target = ThemeColorPickerTarget::Palette(ThemePaletteField::Primary);
    let other = ThemeColorPickerTarget::Palette(ThemePaletteField::Text);
    for message in [
        ThemesMessage::NewThemeRequested,
        ThemesMessage::ColorPickerToggled(target),
        ThemesMessage::ScreenColorSelected(target, "#123456".into()),
        ThemesMessage::ScreenColorSelected(other, "#abcdef".into()),
        ThemesMessage::ColorPickerClosed,
        ThemesMessage::ScreenColorSelected(target, "#ffffff".into()),
    ] {
        let _ = update(&mut app, SettingsMessage::Themes(message));
    }
    assert_eq!(app.themes_settings.draft.as_ref().unwrap().primary, "#123456");
}

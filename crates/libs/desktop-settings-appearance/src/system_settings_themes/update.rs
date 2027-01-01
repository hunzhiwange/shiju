use std::path::PathBuf;

use super::editor::{
    allocate_unique_theme_id, draft_from_builtin, draft_from_definition, new_theme_draft,
    slugify_theme_id, try_definition_from_draft,
};
use super::editor_glass::{
    MAX_BLUR_RADIUS_PX, MAX_HAIRLINE_ALPHA, MAX_SIDEBAR_FADE_PX, MAX_SPECULAR_INTENSITY,
    apply_glass_preset, apply_glass_style_defaults,
};
use super::editor_icons::{filtered_named_icons, icon_picker_page_count};
use super::gallery::{
    ThemeGallerySource, gallery_card_count, gallery_page_count, palette_hex_from_theme,
    refresh_gallery_state, reveal_theme,
};
use super::state::{ThemeEditorDraft, ThemeEditorTab, ThemesSettingsMode};
use desktop_assets::assets::{get_named_icon_svg, icon_for_slot_key};
use desktop_theme::{
    ActiveThemeSkin, GlassStyle, ThemeAssetSources, ThemeAssets, ThemeChrome, ThemeDefinition,
    ThemeIconSource, ThemeIcons, builtin_overlay_exists, builtin_overlay_slug, current_themes_root,
    delete_builtin_overlay, ensure_bundled_presets, export_theme_definition_to_pack,
    export_theme_dir_to_pack, find_builtin_theme, import_theme_pack_into_store,
    is_bundled_preset_id, load_builtin_overlay, overlay_theme_store, resolve_app_appearance,
    resolve_builtin_appearance, restore_bundled_preset, save_builtin_overlay,
    save_builtin_overlay_with_sources, sync_active_theme_icons, theme_store_from_home, to_iced_theme,
};

use iced::Task;
use iced::Theme;

pub use super::messages::{
    ThemeChromeField, ThemeColorPickerTarget, ThemePaletteField, ThemesMessage,
};

pub struct Update<'a> {
    pub themes_settings: &'a mut super::state::ThemesSettingsState,
    pub active_custom_theme_id: &'a mut Option<String>,
    pub active_theme_skin: &'a mut Option<ActiveThemeSkin>,
    pub app_theme: &'a mut Theme,
    pub effects: Vec<Effect>,
}
pub enum Effect {
    ApplyTheme,
    SampleScreenColor(ThemeColorPickerTarget),
    SelectScheme { key: Option<String>, scheme: config_ui::AppColorScheme },
    Toast(ToastKind, String, Vec<desktop_i18n::format::Argument>),
}
pub enum ToastKind {
    Success,
    Warning,
    Error,
}
impl Update<'_> {
    fn show_localized_toast(
        &mut self,
        kind: ToastKind,
        source: &str,
        args: Vec<desktop_i18n::format::Argument>,
    ) -> Task<ThemesMessage> {
        self.effects.push(Effect::Toast(kind, source.to_owned(), args));
        Task::none()
    }
}
fn clear_active_theme_skin(app: &mut Update<'_>) {
    desktop_theme::clear_active_theme_skin(app.active_theme_skin);
}
fn existing_custom_ids(app: &Update<'_>, exclude: Option<&str>) -> Vec<String> {
    app.themes_settings
        .entries
        .iter()
        .filter(|entry| {
            matches!(
                entry.source,
                super::gallery::ThemeGallerySource::Custom
                    | super::gallery::ThemeGallerySource::Preset
            )
        })
        .map(|entry| entry.id.clone())
        .filter(|id| exclude.is_none_or(|skip| id != skip))
        .collect()
}
fn apply_theme(app: &mut Update<'_>, theme: Theme) -> Task<ThemesMessage> {
    *app.app_theme = theme;
    app.themes_settings.error = None;
    app.themes_settings.error_translation = None;
    app.effects.push(Effect::ApplyTheme);
    Task::none()
}

fn refresh(app: &mut Update) -> Task<ThemesMessage> {
    let mut toast = Task::none();
    if let Some(root) = current_themes_root()
        && let Err(err) = ensure_bundled_presets(&root)
    {
        tracing::warn!(
            target: "vw_desktop",
            error = %err,
            "failed to seed bundled theme presets"
        );
        toast = app.show_localized_toast(
            ToastKind::Warning,
            "内置预设主题同步失败: %s",
            vec![err.to_string().into()],
        );
    }
    let first_open = app.themes_settings.entries.is_empty();
    refresh_gallery_state(app.themes_settings);
    if first_open {
        let key = desktop_theme::config_value_for_theme(
            app.app_theme,
            app.active_custom_theme_id.as_deref(),
        );
        reveal_theme(app.themes_settings, &key);
    }
    toast
}

fn clear_editor(app: &mut Update) {
    app.themes_settings.mode = ThemesSettingsMode::List;
    app.themes_settings.editor_tab = ThemeEditorTab::Basics;
    app.themes_settings.draft = None;
    app.themes_settings.color_picker_target = None;
    app.themes_settings.color_picker_format = desktop_ui_controls::color_picker::ColorFormat::Hex;
}

fn is_active_builtin(app: &Update, builtin_name: &str) -> bool {
    app.active_custom_theme_id.is_none() && app.app_theme.to_string() == builtin_name
}

fn set_draft_palette(draft: &mut ThemeEditorDraft, field: ThemePaletteField, value: String) {
    match field {
        ThemePaletteField::Background => draft.background = value,
        ThemePaletteField::Text => draft.text = value,
        ThemePaletteField::Primary => draft.primary = value,
        ThemePaletteField::Success => draft.success = value,
        ThemePaletteField::Warning => draft.warning = value,
        ThemePaletteField::Danger => draft.danger = value,
    }
}

fn set_draft_chrome(draft: &mut ThemeEditorDraft, field: ThemeChromeField, value: String) {
    match field {
        ThemeChromeField::InputBg => draft.chrome_input_bg = value,
        ThemeChromeField::InputBorder => draft.chrome_input_border = value,
        ThemeChromeField::InputText => draft.chrome_input_text = value,
        ThemeChromeField::PanelBg => draft.chrome_panel_bg = value,
        ThemeChromeField::PanelBorder => draft.chrome_panel_border = value,
        ThemeChromeField::ButtonBg => draft.chrome_button_bg = value,
        ThemeChromeField::ButtonText => draft.chrome_button_text = value,
        ThemeChromeField::RadiusPx => draft.chrome_radius_px = value,
        ThemeChromeField::PanelAlpha => draft.chrome_panel_alpha = value,
        ThemeChromeField::ChatHeaderAlpha => draft.chrome_chat_header_alpha = value,
        ThemeChromeField::ChatBodyAlpha => draft.chrome_chat_body_alpha = value,
        ThemeChromeField::ChatInputAlpha => draft.chrome_chat_input_alpha = value,
        ThemeChromeField::ChatHeaderImageFit => draft.chrome_chat_header_image_fit = value,
        ThemeChromeField::ChatBodyImageFit => draft.chrome_chat_body_image_fit = value,
        ThemeChromeField::ChatInputImageFit => draft.chrome_chat_input_image_fit = value,
    }
}

fn apply_color_picker_hex(
    draft: &mut ThemeEditorDraft,
    target: ThemeColorPickerTarget,
    hex: String,
) {
    match target {
        ThemeColorPickerTarget::Palette(field) => set_draft_palette(draft, field, hex),
        ThemeColorPickerTarget::Chrome(field) => set_draft_chrome(draft, field, hex),
    }
}

fn reset_color_picker(app: &mut Update) {
    app.themes_settings.color_picker_target = None;
    app.themes_settings.color_picker_format = desktop_ui_controls::color_picker::ColorFormat::Hex;
}

fn sync_new_theme_id(app: &mut Update) {
    let (name, id_readonly) = match app.themes_settings.draft.as_ref() {
        Some(draft) => (draft.name.clone(), draft.id_readonly),
        None => return,
    };
    if id_readonly {
        return;
    }
    let existing = existing_custom_ids(app, None);
    let base = slugify_theme_id(&name);
    let id = allocate_unique_theme_id(&base, &existing);
    if let Some(draft) = app.themes_settings.draft.as_mut() {
        draft.id = id;
    }
}

fn pick_image_task(on_picked: fn(Option<String>) -> ThemesMessage) -> Task<ThemesMessage> {
    Task::perform(
        async {
            #[cfg(not(target_arch = "wasm32"))]
            {
                let handle = rfd::AsyncFileDialog::new()
                    .add_filter("Image", &["png", "jpg", "jpeg", "webp"])
                    .pick_file()
                    .await;
                handle.map(|f| f.path().to_string_lossy().into_owned())
            }
            #[cfg(target_arch = "wasm32")]
            {
                None
            }
        },
        on_picked,
    )
}

fn bump_frosted_cache_revision(app: &mut Update<'_>) {
    app.themes_settings.frosted_cache_revision =
        app.themes_settings.frosted_cache_revision.wrapping_add(1);
}

fn pick_svg_task(slot: String) -> Task<ThemesMessage> {
    Task::perform(
        async {
            #[cfg(not(target_arch = "wasm32"))]
            {
                let handle =
                    rfd::AsyncFileDialog::new().add_filter("SVG Icon", &["svg"]).pick_file().await;
                handle.map(|f| f.path().to_string_lossy().into_owned())
            }
            #[cfg(target_arch = "wasm32")]
            {
                None
            }
        },
        move |path| ThemesMessage::CustomSlotSvgPicked { slot: slot.clone(), path },
    )
}

fn pick_theme_pack_task() -> Task<ThemesMessage> {
    Task::perform(
        async {
            #[cfg(not(target_arch = "wasm32"))]
            {
                rfd::AsyncFileDialog::new()
                    .add_filter("ShiJu Theme", &["shijutheme", "vwtheme", "zip"])
                    .pick_file()
                    .await
                    .map(|file| file.path().to_string_lossy().into_owned())
            }
            #[cfg(target_arch = "wasm32")]
            {
                None
            }
        },
        |picked| ThemesMessage::ImportPackPicked(picked),
    )
}

fn save_theme_pack_task(theme_id: String) -> Task<ThemesMessage> {
    #[cfg(not(target_arch = "wasm32"))]
    let default_id = if find_builtin_theme(&theme_id).is_some() {
        builtin_overlay_slug(&theme_id)
    } else {
        theme_id.clone()
    };
    Task::perform(
        async move {
            #[cfg(not(target_arch = "wasm32"))]
            {
                rfd::AsyncFileDialog::new()
                    .add_filter("ShiJu Theme", &["shijutheme", "vwtheme"])
                    .set_file_name(format!("{default_id}.shijutheme"))
                    .save_file()
                    .await
                    .map(|file| file.path().to_string_lossy().into_owned())
            }
            #[cfg(target_arch = "wasm32")]
            {
                None
            }
        },
        move |path| ThemesMessage::ExportPackPicked { theme_id: theme_id.clone(), path },
    )
}

fn builtin_definition(name: &str, theme: &Theme) -> ThemeDefinition {
    ThemeDefinition {
        id: builtin_overlay_slug(name),
        name: name.to_string(),
        tagline: None,
        palette: palette_hex_from_theme(theme),
        assets: ThemeAssets::default(),
        chrome: ThemeChrome::default(),
        icons: ThemeIcons::default(),
    }
}

fn select_gallery_glass_style(
    app: &mut Update<'_>,
    id: String,
    source: ThemeGallerySource,
    style: GlassStyle,
) -> Task<ThemesMessage> {
    let builtin = source == ThemeGallerySource::Builtin;
    let saved = if builtin {
        let Some(theme) = find_builtin_theme(&id) else {
            return theme_error(app, "未找到内置主题 `%s`", vec![id.into()]);
        };
        let Some(root) = current_themes_root() else {
            return theme_error(app, "无法定位主题仓库", vec![]);
        };
        load_builtin_overlay(&root, &id).and_then(|overlay| {
            let mut definition = overlay.unwrap_or_else(|| builtin_definition(&id, theme));
            apply_glass_style_defaults(&mut definition.chrome, style);
            save_builtin_overlay(&root, &id, &definition).map(|_| ())
        })
    } else {
        let Some(store) = theme_store_from_home() else {
            return theme_error(app, "无法定位主题仓库", vec![]);
        };
        store.load(&id).and_then(|mut definition| {
            apply_glass_style_defaults(&mut definition.chrome, style);
            store.save(&definition)
        })
    };

    if let Err(err) = saved {
        return theme_error(app, "保存主题失败: %s", vec![err.to_string().into()]);
    }

    refresh_gallery_state(app.themes_settings);
    let apply = if builtin { ThemesMessage::ApplyBuiltin(id) } else { ThemesMessage::ApplyCustom(id) };
    update(app, apply)
}

fn export_theme_pack(theme_id: &str, pack_path: &str) -> Result<(), String> {
    if let Some(builtin) = find_builtin_theme(theme_id) {
        if let Some(root) = current_themes_root()
            && builtin_overlay_exists(&root, theme_id)
        {
            let theme_dir = root.join("overlays").join(builtin_overlay_slug(theme_id));
            return export_theme_dir_to_pack(theme_dir, pack_path).map_err(|err| err.to_string());
        }

        let definition = builtin_definition(theme_id, builtin);
        return export_theme_definition_to_pack(&definition, pack_path)
            .map_err(|err| err.to_string());
    }

    let store = theme_store_from_home().ok_or_else(|| "无法定位主题仓库".to_string())?;
    let definition =
        store.load(theme_id).map_err(|err| format!("加载主题 `{theme_id}` 失败: {err}"))?;
    let theme_dir = store
        .theme_asset_path(&definition.id, "theme.json")
        .parent()
        .map(PathBuf::from)
        .ok_or_else(|| format!("无法定位主题 `{theme_id}` 的目录"))?;
    export_theme_dir_to_pack(theme_dir, pack_path).map_err(|err| err.to_string())
}

fn apply_cover_picked(draft: &mut ThemeEditorDraft, path: Option<String>) {
    if let Some(path) = path.filter(|p| !p.trim().is_empty()) {
        draft.cover_source = Some(path);
    }
}

fn apply_background_picked(draft: &mut ThemeEditorDraft, path: Option<String>) {
    if let Some(path) = path.filter(|p| !p.trim().is_empty()) {
        draft.background_source = Some(path);
    }
}

fn apply_chat_header_picked(draft: &mut ThemeEditorDraft, path: Option<String>) {
    if let Some(path) = path.filter(|p| !p.trim().is_empty()) {
        draft.chat_header_source = Some(path);
    }
}

fn apply_chat_body_picked(draft: &mut ThemeEditorDraft, path: Option<String>) {
    if let Some(path) = path.filter(|p| !p.trim().is_empty()) {
        draft.chat_body_source = Some(path);
    }
}

fn apply_chat_input_picked(draft: &mut ThemeEditorDraft, path: Option<String>) {
    if let Some(path) = path.filter(|p| !p.trim().is_empty()) {
        draft.chat_input_source = Some(path);
    }
}

fn apply_sidebar_bg_picked(draft: &mut ThemeEditorDraft, path: Option<String>) {
    if let Some(path) = path.filter(|p| !p.trim().is_empty()) {
        draft.sidebar_bg_source = Some(path);
    }
}

fn apply_composer_rim_texture_picked(draft: &mut ThemeEditorDraft, path: Option<String>) {
    if let Some(path) = path.filter(|p| !p.trim().is_empty()) {
        draft.composer_rim_texture_source = Some(path);
    }
}

fn clear_cover(draft: &mut ThemeEditorDraft) {
    draft.cover_source = None;
    draft.cover_relative = None;
}

fn clear_background(draft: &mut ThemeEditorDraft) {
    draft.background_source = None;
    draft.background_relative = None;
}

fn clear_chat_header(draft: &mut ThemeEditorDraft) {
    draft.chat_header_source = None;
    draft.chat_header_relative = None;
}

fn clear_chat_body(draft: &mut ThemeEditorDraft) {
    draft.chat_body_source = None;
    draft.chat_body_relative = None;
}

fn clear_chat_input(draft: &mut ThemeEditorDraft) {
    draft.chat_input_source = None;
    draft.chat_input_relative = None;
}

fn clear_sidebar_bg(draft: &mut ThemeEditorDraft) {
    draft.sidebar_bg_source = None;
    draft.sidebar_bg_relative = None;
}

fn clear_composer_rim_texture(draft: &mut ThemeEditorDraft) {
    draft.composer_rim_texture_source = None;
    draft.composer_rim_texture_relative = None;
}

fn validate_custom_svg_file(path: &std::path::Path) -> Result<(), String> {
    #[cfg(target_arch = "wasm32")]
    {
        let _ = path;
        Err("custom svg upload is not supported on wasm".to_string())
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        use desktop_assets::assets::{MAX_CUSTOM_SVG_BYTES, validate_custom_svg_bytes};
        use std::io::Read;

        let is_svg = path
            .extension()
            .and_then(|ext| ext.to_str())
            .is_some_and(|ext| ext.eq_ignore_ascii_case("svg"));
        if !is_svg {
            return Err("expected a .svg file".to_string());
        }
        let meta = std::fs::symlink_metadata(path)
            .map_err(|err| format!("failed to inspect svg file: {err}"))?;
        if meta.file_type().is_symlink() || !meta.is_file() {
            return Err("svg source must be a regular file".to_string());
        }
        if meta.len() > MAX_CUSTOM_SVG_BYTES as u64 {
            return Err("svg payload exceeds 512KB limit".to_string());
        }
        let file =
            std::fs::File::open(path).map_err(|err| format!("failed to read svg file: {err}"))?;
        let mut bytes = Vec::new();
        file.take((MAX_CUSTOM_SVG_BYTES + 1) as u64)
            .read_to_end(&mut bytes)
            .map_err(|err| format!("failed to read svg file: {err}"))?;
        validate_custom_svg_bytes(&bytes).map_err(str::to_string)
    }
}

fn asset_sources_from_draft(draft: &ThemeEditorDraft) -> ThemeAssetSources {
    ThemeAssetSources {
        cover: draft.cover_source.as_ref().map(PathBuf::from),
        background: draft.background_source.as_ref().map(PathBuf::from),
        chat_header: draft.chat_header_source.as_ref().map(PathBuf::from),
        chat_body: draft.chat_body_source.as_ref().map(PathBuf::from),
        chat_input: draft.chat_input_source.as_ref().map(PathBuf::from),
        sidebar_bg: draft.sidebar_bg_source.as_ref().map(PathBuf::from),
        composer_rim_texture: draft.composer_rim_texture_source.as_ref().map(PathBuf::from),
        icon_overrides: draft.icon_override_sources.clone(),
    }
}

fn open_theme_editor(
    app: &mut Update,
    mut draft: ThemeEditorDraft,
    store: &desktop_theme::ThemeStore,
    copy_name: Option<String>,
) -> Task<ThemesMessage> {
    if let Some(name) = copy_name {
        // Resolve assets against the original directory before assigning a new ID.
        let source = |relative: Option<String>| {
            relative
                .map(|path| store.theme_asset_path(&draft.id, &path).to_string_lossy().into_owned())
        };
        draft.cover_source = source(draft.cover_relative.take());
        draft.background_source = source(draft.background_relative.take());
        draft.chat_header_source = source(draft.chat_header_relative.take());
        draft.chat_body_source = source(draft.chat_body_relative.take());
        draft.chat_input_source = source(draft.chat_input_relative.take());
        draft.sidebar_bg_source = source(draft.sidebar_bg_relative.take());
        draft.composer_rim_texture_source = source(draft.composer_rim_texture_relative.take());
        for (slot, icon_source) in &draft.icon_overrides {
            if let ThemeIconSource::Asset { path } = icon_source
                && let Some(resolved) = store.theme_icon_asset_path(&draft.id, path)
                && resolved.is_file()
            {
                draft.icon_override_sources.insert(slot.clone(), resolved);
            }
        }
        draft.builtin_base = None;
        draft.id_readonly = false;
        draft.name = name;
        refresh_gallery_state(app.themes_settings);
    }
    app.themes_settings.draft = Some(draft);
    sync_new_theme_id(app);
    app.themes_settings.mode = ThemesSettingsMode::Edit;
    app.themes_settings.editor_tab = ThemeEditorTab::Basics;
    app.themes_settings.error = None;
    app.themes_settings.error_translation = None;
    reset_color_picker(app);
    Task::none()
}

pub fn update(app: &mut Update, message: ThemesMessage) -> Task<ThemesMessage> {
    let copy_name = match &message {
        ThemesMessage::Duplicate { name, .. } => Some(name.clone()),
        _ => None,
    };

    match message {
        ThemesMessage::Refresh => refresh(app),
        ThemesMessage::SelectScheme(scheme) => {
            app.effects.push(Effect::SelectScheme { key: None, scheme });
            Task::none()
        }
        ThemesMessage::SelectVariant { key, scheme } => {
            app.effects.push(Effect::SelectScheme { key: Some(key), scheme });
            Task::none()
        }
        ThemesMessage::SelectGalleryGlassStyle { id, source, style } => {
            select_gallery_glass_style(app, id, source, style)
        }
        ThemesMessage::GalleryPrevPage => {
            app.themes_settings.page_index = app.themes_settings.page_index.saturating_sub(1);
            Task::none()
        }
        ThemesMessage::GalleryNextPage => {
            let count = gallery_card_count(&app.themes_settings.entries);
            let max_page = gallery_page_count(count).saturating_sub(1);
            app.themes_settings.page_index = (app.themes_settings.page_index + 1).min(max_page);
            Task::none()
        }
        ThemesMessage::ImportPack => pick_theme_pack_task(),
        ThemesMessage::ImportPackPicked(None) => Task::none(),
        ThemesMessage::ImportPackPicked(Some(path)) => {
            let Some(store) = theme_store_from_home() else {
                return theme_error(app, "无法定位主题仓库", vec![]);
            };
            match import_theme_pack_into_store(&path, &store) {
                Ok(installed) => {
                    refresh_gallery_state(app.themes_settings);
                    if let Some(error) = app.themes_settings.error.clone() {
                        return app.show_localized_toast(
                            ToastKind::Error,
                            "主题包已导入为 `%s`，但刷新画廊失败: %s",
                            vec![installed.id.to_string().into(), error.into()],
                        );
                    }
                    reveal_theme(app.themes_settings, &format!("custom:{}", installed.id));
                    app.show_localized_toast(
                        ToastKind::Success,
                        "已导入主题包为 `%s`",
                        vec![installed.id.to_string().into()],
                    )
                }
                Err(err) => theme_error(app, "导入主题包失败: %s", vec![err.to_string().into()]),
            }
        }
        ThemesMessage::ExportPack(theme_id) => save_theme_pack_task(theme_id),
        ThemesMessage::ExportPackPicked { theme_id: _, path: None } => Task::none(),
        ThemesMessage::ExportPackPicked { theme_id, path: Some(path) } => {
            match export_theme_pack(&theme_id, &path) {
                Ok(()) => {
                    app.themes_settings.error = None;
                    app.themes_settings.error_translation = None;
                    app.show_localized_toast(
                        ToastKind::Success,
                        "已导出主题包 `%s`",
                        vec![theme_id.to_string().into()],
                    )
                }
                Err(err) => theme_error(
                    app,
                    "导出主题包 `%s` 失败: %s",
                    vec![theme_id.to_string().into(), err.to_string().into()],
                ),
            }
        }
        ThemesMessage::ApplyBuiltin(name) => {
            let Some(builtin) = find_builtin_theme(&name).cloned() else {
                return theme_error(app, "未找到内置主题 `%s`", vec![name.to_string().into()]);
            };
            let root = current_themes_root();
            let (theme, skin) = match resolve_builtin_appearance(&builtin, root.as_deref()) {
                Ok(appearance) => appearance,
                Err(err) => {
                    return theme_error(
                        app,
                        "应用内置主题覆盖失败: %s",
                        vec![err.to_string().into()],
                    );
                }
            };
            *app.active_custom_theme_id = None;
            *app.active_theme_skin = skin;
            sync_active_theme_icons(app.active_theme_skin.as_ref());
            bump_frosted_cache_revision(app);
            let task = apply_theme(app, theme);
            Task::batch([
                task,
                app.show_localized_toast(
                    ToastKind::Success,
                    "已应用主题 %s",
                    vec![name.to_string().into()],
                ),
            ])
        }
        ThemesMessage::ApplyCustom(id) => {
            let Some(store) = theme_store_from_home() else {
                return theme_error(app, "无法定位主题仓库", vec![]);
            };
            let definition = match store.load(&id) {
                Ok(definition) => definition,
                Err(err) => {
                    return theme_error(
                        app,
                        "加载主题 `%s` 失败: %s",
                        vec![id.to_string().into(), err.to_string().into()],
                    );
                }
            };
            let theme = match to_iced_theme(&definition) {
                Ok(theme) => theme,
                Err(err) => {
                    return theme_error(
                        app,
                        "转换主题 `%s` 失败: %s",
                        vec![id.to_string().into(), err.to_string().into()],
                    );
                }
            };
            *app.active_custom_theme_id = Some(id.clone());
            *app.active_theme_skin = Some(ActiveThemeSkin::from_definition(&store, &definition));
            sync_active_theme_icons(app.active_theme_skin.as_ref());
            bump_frosted_cache_revision(app);
            let task = apply_theme(app, theme);
            Task::batch([
                task,
                app.show_localized_toast(
                    ToastKind::Success,
                    "已应用主题 %s",
                    vec![definition.name.to_string().into()],
                ),
            ])
        }
        ThemesMessage::DeleteCustom(id) => {
            if find_builtin_theme(&id).is_some() {
                return theme_error(app, "内置主题 `%s` 不可删除", vec![id.to_string().into()]);
            }
            if is_bundled_preset_id(&id) {
                return theme_error(app, "内置预设主题 `%s` 不可删除", vec![id.to_string().into()]);
            }
            let Some(store) = theme_store_from_home() else {
                return theme_error(app, "无法定位主题仓库", vec![]);
            };

            let mut tasks = Vec::new();
            if app.active_custom_theme_id.as_deref() == Some(id.as_str()) {
                *app.active_custom_theme_id = None;
                clear_active_theme_skin(app);
                sync_active_theme_icons(None);
                bump_frosted_cache_revision(app);
                tasks.push(apply_theme(app, Theme::Light));
            }

            if let Err(err) = store.delete(&id) {
                return theme_error(
                    app,
                    "删除主题 `%s` 失败: %s",
                    vec![id.to_string().into(), err.to_string().into()],
                );
            }

            refresh_gallery_state(app.themes_settings);
            tasks.push(app.show_localized_toast(
                ToastKind::Success,
                "已删除主题 `%s`",
                vec![id.to_string().into()],
            ));
            Task::batch(tasks)
        }
        ThemesMessage::NewThemeRequested => {
            refresh_gallery_state(app.themes_settings);
            let existing = existing_custom_ids(app, None);
            app.themes_settings.draft = Some(new_theme_draft(&existing));
            app.themes_settings.mode = ThemesSettingsMode::Edit;
            app.themes_settings.editor_tab = ThemeEditorTab::Basics;
            app.themes_settings.error = None;
            app.themes_settings.error_translation = None;
            reset_color_picker(app);
            Task::none()
        }
        ThemesMessage::EditCustom(id)
        | ThemesMessage::Duplicate {
            id,
            source: ThemeGallerySource::Custom | ThemeGallerySource::Preset,
            ..
        } => {
            let Some(store) = theme_store_from_home() else {
                return theme_error(app, "无法定位主题仓库", vec![]);
            };
            let definition = match store.load(&id) {
                Ok(definition) => definition,
                Err(err) => {
                    return theme_error(
                        app,
                        "加载主题 `%s` 失败: %s",
                        vec![id.to_string().into(), err.to_string().into()],
                    );
                }
            };
            open_theme_editor(app, draft_from_definition(&definition), &store, copy_name)
        }
        ThemesMessage::EditBuiltin(name)
        | ThemesMessage::Duplicate { id: name, source: ThemeGallerySource::Builtin, .. } => {
            let Some(builtin) = find_builtin_theme(&name) else {
                return theme_error(app, "未找到内置主题 `%s`", vec![name.to_string().into()]);
            };
            let Some(root) = current_themes_root() else {
                return theme_error(app, "无法定位主题仓库", vec![]);
            };
            let overlay = match load_builtin_overlay(&root, &name) {
                Ok(overlay) => overlay,
                Err(err) => {
                    return theme_error(app, "加载内置覆盖失败: %s", vec![err.to_string().into()]);
                }
            };
            let palette = palette_hex_from_theme(builtin);
            let draft = draft_from_builtin(&name, &palette, overlay.as_ref());
            open_theme_editor(app, draft, &overlay_theme_store(root), copy_name)
        }
        ThemesMessage::RestoreBuiltinDefault(name) => {
            let Some(root) = current_themes_root() else {
                return theme_error(app, "无法定位主题仓库", vec![]);
            };
            if let Err(err) = delete_builtin_overlay(&root, &name) {
                return theme_error(app, "恢复默认失败: %s", vec![err.to_string().into()]);
            }

            let mut tasks = Vec::new();
            if is_active_builtin(app, &name) {
                let Some(builtin) = find_builtin_theme(&name).cloned() else {
                    return theme_error(app, "未找到内置主题 `%s`", vec![name.to_string().into()]);
                };
                *app.active_custom_theme_id = None;
                clear_active_theme_skin(app);
                sync_active_theme_icons(None);
                bump_frosted_cache_revision(app);
                tasks.push(apply_theme(app, builtin));
            }

            if app.themes_settings.draft.as_ref().and_then(|draft| draft.builtin_base.as_deref())
                == Some(name.as_str())
            {
                clear_editor(app);
            }

            refresh_gallery_state(app.themes_settings);
            tasks.push(app.show_localized_toast(
                ToastKind::Success,
                "已恢复内置主题 %s 的默认值",
                vec![name.to_string().into()],
            ));
            Task::batch(tasks)
        }
        ThemesMessage::RestorePresetDefault(id) => {
            let Some(root) = current_themes_root() else {
                return theme_error(app, "无法定位主题仓库", vec![]);
            };
            if let Err(err) = restore_bundled_preset(&root, &id) {
                return theme_error(
                    app,
                    "恢复预设主题 `%s` 默认值失败: %s",
                    vec![id.to_string().into(), err.to_string().into()],
                );
            }

            let mut tasks = Vec::new();
            if app.active_custom_theme_id.as_deref() == Some(id.as_str()) {
                tasks.push(update(app, ThemesMessage::ApplyCustom(id.clone())));
            }

            if app.themes_settings.draft.as_ref().map(|draft| draft.id.as_str())
                == Some(id.as_str())
            {
                clear_editor(app);
            }

            refresh_gallery_state(app.themes_settings);
            tasks.push(app.show_localized_toast(
                ToastKind::Success,
                "已恢复预设主题 `%s` 的默认值",
                vec![id.to_string().into()],
            ));
            Task::batch(tasks)
        }
        ThemesMessage::CancelEdit => {
            clear_editor(app);
            app.themes_settings.error = None;
            app.themes_settings.error_translation = None;
            Task::none()
        }
        ThemesMessage::EditorTabSelected(tab) => {
            app.themes_settings.editor_tab = tab;
            reset_color_picker(app);
            Task::none()
        }
        ThemesMessage::DraftNameChanged(name) => {
            if let Some(draft) = app.themes_settings.draft.as_mut() {
                draft.name = name;
            }
            sync_new_theme_id(app);
            Task::none()
        }
        ThemesMessage::DraftTaglineChanged(tagline) => {
            if let Some(draft) = app.themes_settings.draft.as_mut() {
                draft.tagline = tagline;
            }
            Task::none()
        }
        ThemesMessage::DraftPaletteChanged(field, value) => {
            if let Some(draft) = app.themes_settings.draft.as_mut() {
                set_draft_palette(draft, field, value);
            }
            Task::none()
        }
        ThemesMessage::ApplyGlassPreset(preset) => {
            if let Some(draft) = app.themes_settings.draft.as_mut() {
                apply_glass_preset(draft, preset);
            }
            Task::none()
        }
        ThemesMessage::DraftGlassStyleChanged(style) => {
            if let Some(draft) = app.themes_settings.draft.as_mut() {
                draft.glass_style = Some(style);
            }
            Task::none()
        }
        ThemesMessage::DraftBlurRadiusChanged(radius) => {
            if let Some(draft) = app.themes_settings.draft.as_mut() {
                draft.blur_radius_px = Some(radius.min(MAX_BLUR_RADIUS_PX));
            }
            Task::none()
        }
        ThemesMessage::DraftSpecularIntensityChanged(intensity) => {
            if let Some(draft) = app.themes_settings.draft.as_mut() {
                draft.specular_intensity = Some(intensity.min(MAX_SPECULAR_INTENSITY));
            }
            Task::none()
        }
        ThemesMessage::DraftHairlineAlphaChanged(alpha) => {
            if let Some(draft) = app.themes_settings.draft.as_mut() {
                draft.hairline_alpha = Some(alpha.min(MAX_HAIRLINE_ALPHA));
            }
            Task::none()
        }
        ThemesMessage::DraftAmbientGlowChanged(glow) => {
            if let Some(draft) = app.themes_settings.draft.as_mut() {
                draft.ambient_glow = Some(glow);
            }
            Task::none()
        }
        ThemesMessage::DraftWindowBackdropChanged(backdrop) => {
            if let Some(draft) = app.themes_settings.draft.as_mut() {
                draft.window_backdrop = Some(backdrop);
            }
            Task::none()
        }
        ThemesMessage::DraftChromeDensityChanged(density) => {
            if let Some(draft) = app.themes_settings.draft.as_mut() {
                draft.chrome_density = Some(density);
            }
            Task::none()
        }
        ThemesMessage::DraftSidebarAlphaChanged(alpha) => {
            if let Some(draft) = app.themes_settings.draft.as_mut() {
                draft.sidebar_alpha = alpha;
            }
            Task::none()
        }
        ThemesMessage::DraftTopbarAlphaChanged(alpha) => {
            if let Some(draft) = app.themes_settings.draft.as_mut() {
                draft.topbar_alpha = alpha;
            }
            Task::none()
        }
        ThemesMessage::DraftModalAlphaChanged(alpha) => {
            if let Some(draft) = app.themes_settings.draft.as_mut() {
                draft.modal_alpha = alpha;
            }
            Task::none()
        }
        ThemesMessage::DraftSidebarFadePxChanged(fade_px) => {
            if let Some(draft) = app.themes_settings.draft.as_mut() {
                draft.sidebar_fade_px = Some(fade_px.min(MAX_SIDEBAR_FADE_PX));
            }
            Task::none()
        }
        ThemesMessage::PickCover => pick_image_task(ThemesMessage::CoverPicked),
        ThemesMessage::CoverPicked(path) => {
            if let Some(draft) = app.themes_settings.draft.as_mut() {
                apply_cover_picked(draft, path);
            }
            Task::none()
        }
        ThemesMessage::ClearCover => {
            if let Some(draft) = app.themes_settings.draft.as_mut() {
                clear_cover(draft);
            }
            Task::none()
        }
        ThemesMessage::PickBackground => pick_image_task(ThemesMessage::BackgroundPicked),
        ThemesMessage::BackgroundPicked(path) => {
            if let Some(draft) = app.themes_settings.draft.as_mut() {
                apply_background_picked(draft, path);
            }
            Task::none()
        }
        ThemesMessage::ClearBackground => {
            if let Some(draft) = app.themes_settings.draft.as_mut() {
                clear_background(draft);
            }
            Task::none()
        }
        ThemesMessage::PickChatHeader => pick_image_task(ThemesMessage::ChatHeaderPicked),
        ThemesMessage::ChatHeaderPicked(path) => {
            if let Some(draft) = app.themes_settings.draft.as_mut() {
                apply_chat_header_picked(draft, path);
            }
            Task::none()
        }
        ThemesMessage::ClearChatHeader => {
            if let Some(draft) = app.themes_settings.draft.as_mut() {
                clear_chat_header(draft);
            }
            Task::none()
        }
        ThemesMessage::PickChatBody => pick_image_task(ThemesMessage::ChatBodyPicked),
        ThemesMessage::ChatBodyPicked(path) => {
            if let Some(draft) = app.themes_settings.draft.as_mut() {
                apply_chat_body_picked(draft, path);
            }
            Task::none()
        }
        ThemesMessage::ClearChatBody => {
            if let Some(draft) = app.themes_settings.draft.as_mut() {
                clear_chat_body(draft);
            }
            Task::none()
        }
        ThemesMessage::PickChatInput => pick_image_task(ThemesMessage::ChatInputPicked),
        ThemesMessage::ChatInputPicked(path) => {
            if let Some(draft) = app.themes_settings.draft.as_mut() {
                apply_chat_input_picked(draft, path);
            }
            Task::none()
        }
        ThemesMessage::ClearChatInput => {
            if let Some(draft) = app.themes_settings.draft.as_mut() {
                clear_chat_input(draft);
            }
            Task::none()
        }
        ThemesMessage::PickSidebarBg => pick_image_task(ThemesMessage::SidebarBgPicked),
        ThemesMessage::SidebarBgPicked(path) => {
            if let Some(draft) = app.themes_settings.draft.as_mut() {
                apply_sidebar_bg_picked(draft, path);
            }
            Task::none()
        }
        ThemesMessage::ClearSidebarBg => {
            if let Some(draft) = app.themes_settings.draft.as_mut() {
                clear_sidebar_bg(draft);
            }
            Task::none()
        }
        ThemesMessage::PickComposerRimTexture => {
            pick_image_task(ThemesMessage::ComposerRimTexturePicked)
        }
        ThemesMessage::ComposerRimTexturePicked(path) => {
            if let Some(draft) = app.themes_settings.draft.as_mut() {
                apply_composer_rim_texture_picked(draft, path);
            }
            Task::none()
        }
        ThemesMessage::ClearComposerRimTexture => {
            if let Some(draft) = app.themes_settings.draft.as_mut() {
                clear_composer_rim_texture(draft);
            }
            Task::none()
        }
        ThemesMessage::DraftIconFamilyChanged(family) => {
            if let Some(draft) = app.themes_settings.draft.as_mut() {
                draft.icon_family = family
                    .map(|value| value.trim().to_ascii_lowercase())
                    .filter(|value| !value.is_empty());
            }
            Task::none()
        }
        ThemesMessage::DraftIconStrokeStyleChanged(style) => {
            if let Some(draft) = app.themes_settings.draft.as_mut() {
                draft.icon_stroke_style = style;
            }
            Task::none()
        }
        ThemesMessage::DraftIconTintModeChanged(mode) => {
            if let Some(draft) = app.themes_settings.draft.as_mut() {
                draft.icon_tint_mode = mode;
            }
            Task::none()
        }
        ThemesMessage::IconSlotSelected(slot) => {
            if let Some(draft) = app.themes_settings.draft.as_mut() {
                draft.selected_icon_slot = Some(slot);
                draft.icon_picker_error = None;
            }
            Task::none()
        }
        ThemesMessage::IconPickerFamilyChanged(family) => {
            if let Some(draft) = app.themes_settings.draft.as_mut() {
                draft.icon_picker_family = family;
                draft.icon_picker_page = 0;
            }
            Task::none()
        }
        ThemesMessage::IconSearchQueryChanged(query) => {
            if let Some(draft) = app.themes_settings.draft.as_mut() {
                draft.icon_search_query = query;
                draft.icon_picker_page = 0;
            }
            Task::none()
        }
        ThemesMessage::IconPickerPrevPage => {
            if let Some(draft) = app.themes_settings.draft.as_mut() {
                draft.icon_picker_page = draft.icon_picker_page.saturating_sub(1);
            }
            Task::none()
        }
        ThemesMessage::IconPickerNextPage => {
            if let Some(draft) = app.themes_settings.draft.as_mut() {
                let total =
                    filtered_named_icons(&draft.icon_picker_family, &draft.icon_search_query).len();
                let max_page = icon_picker_page_count(total).saturating_sub(1);
                draft.icon_picker_page = (draft.icon_picker_page + 1).min(max_page);
            }
            Task::none()
        }
        ThemesMessage::AssignBuiltInSlotIcon { slot, family, name } => {
            if icon_for_slot_key(&slot).is_none() || get_named_icon_svg(&family, &name).is_none() {
                if let Some(draft) = app.themes_settings.draft.as_mut() {
                    draft.icon_picker_error = Some(format!("无效的内置图标 `{family}:{name}`"));
                }
                return theme_error(app, "无效的 SVG 图标文件", vec![]);
            }
            if let Some(draft) = app.themes_settings.draft.as_mut() {
                draft.icon_override_sources.remove(&slot);
                draft.icon_overrides.insert(slot, ThemeIconSource::named(family, name));
                draft.icon_picker_error = None;
            }
            app.themes_settings.error = None;
            app.themes_settings.error_translation = None;
            Task::none()
        }
        ThemesMessage::PickCustomSlotSvg(slot) => pick_svg_task(slot),
        ThemesMessage::CustomSlotSvgPicked { slot, path } => {
            let Some(path) = path.filter(|p| !p.trim().is_empty()) else {
                return Task::none();
            };
            if icon_for_slot_key(&slot).is_none() {
                if let Some(draft) = app.themes_settings.draft.as_mut() {
                    draft.icon_picker_error = Some(format!("无效的图标槽位 `{slot}`"));
                }
                return theme_error(app, "无效的 SVG 图标文件", vec![]);
            }
            let file_path = PathBuf::from(&path);
            if let Err(reason) = validate_custom_svg_file(&file_path) {
                if let Some(draft) = app.themes_settings.draft.as_mut() {
                    draft.icon_picker_error = Some(format!("无效的 SVG 图标文件: {reason}"));
                }
                return theme_error(app, "无效的 SVG 图标文件", vec![]);
            }
            if let Some(draft) = app.themes_settings.draft.as_mut() {
                draft.icon_override_sources.insert(slot.clone(), file_path);
                draft
                    .icon_overrides
                    .insert(slot.clone(), ThemeIconSource::asset(format!("icons/{slot}.svg")));
                draft.icon_picker_error = None;
            }
            app.themes_settings.error = None;
            app.themes_settings.error_translation = None;
            Task::none()
        }
        ThemesMessage::ResetSlotIcon(slot) => {
            if let Some(draft) = app.themes_settings.draft.as_mut() {
                draft.icon_overrides.remove(&slot);
                draft.icon_override_sources.remove(&slot);
                draft.icon_picker_error = None;
            }
            Task::none()
        }
        ThemesMessage::ResetAllSlotIcons => {
            if let Some(draft) = app.themes_settings.draft.as_mut() {
                draft.icon_overrides.clear();
                draft.icon_override_sources.clear();
                draft.icon_picker_error = None;
            }
            Task::none()
        }
        ThemesMessage::DraftChromeChanged(field, value) => {
            if let Some(draft) = app.themes_settings.draft.as_mut() {
                set_draft_chrome(draft, field, value);
            }
            Task::none()
        }
        ThemesMessage::ColorPickerToggled(target) => {
            if app.themes_settings.color_picker_target == Some(target) {
                reset_color_picker(app);
            } else {
                app.themes_settings.color_picker_target = Some(target);
                app.themes_settings.color_picker_format =
                    desktop_ui_controls::color_picker::ColorFormat::Hex;
            }
            Task::none()
        }
        ThemesMessage::ColorPickerClosed => {
            reset_color_picker(app);
            Task::none()
        }
        ThemesMessage::SampleScreenColor => {
            if let Some(target) = app.themes_settings.color_picker_target {
                app.effects.push(Effect::SampleScreenColor(target));
            }
            Task::none()
        }
        ThemesMessage::ScreenColorSelected(target, _)
            if app.themes_settings.color_picker_target != Some(target) => Task::none(),
        ThemesMessage::ScreenColorSelected(_, hex) | ThemesMessage::ColorPickerColorChanged(hex) => {
            let Some(target) = app.themes_settings.color_picker_target else {
                return Task::none();
            };
            let cleared = hex.is_empty();
            if let Some(draft) = app.themes_settings.draft.as_mut() {
                apply_color_picker_hex(draft, target, hex);
            }
            if cleared {
                reset_color_picker(app);
            }
            Task::none()
        }
        ThemesMessage::ColorPickerFormatChanged(format) => {
            app.themes_settings.color_picker_format = format;
            Task::none()
        }
        ThemesMessage::SaveDraft => {
            let Some(draft) = app.themes_settings.draft.clone() else {
                return theme_error(app, "没有可保存的主题草稿", vec![]);
            };

            if draft.name.trim().is_empty() {
                return theme_error(app, "主题名称不能为空", vec![]);
            }
            if let Some(builtin_name) = draft.builtin_base.clone() {
                let Some(root) = current_themes_root() else {
                    return theme_error(app, "无法定位主题仓库", vec![]);
                };

                let definition = match try_definition_from_draft(&draft) {
                    Ok(definition) => definition,
                    Err(err) => {
                        return theme_error(app, "主题草稿无效：%s", vec![err.into()]);
                    }
                };
                let sources = asset_sources_from_draft(&draft);
                let saved = match save_builtin_overlay_with_sources(
                    &root,
                    &builtin_name,
                    &definition,
                    &sources,
                ) {
                    Ok(saved) => saved,
                    Err(err) => {
                        return theme_error(
                            app,
                            "保存内置覆盖失败: %s",
                            vec![err.to_string().into()],
                        );
                    }
                };

                let mut tasks = Vec::new();
                if is_active_builtin(app, &builtin_name) {
                    match resolve_app_appearance(&builtin_name, None) {
                        Some((theme, skin)) => {
                            *app.active_custom_theme_id = None;
                            *app.active_theme_skin = skin;
                            sync_active_theme_icons(app.active_theme_skin.as_ref());
                            tasks.push(apply_theme(app, theme));
                        }
                        None => {
                            return theme_error(
                                app,
                                "保存后刷新内置主题 `%s` 失败",
                                vec![builtin_name.to_string().into()],
                            );
                        }
                    }
                }

                bump_frosted_cache_revision(app);
                clear_editor(app);
                refresh_gallery_state(app.themes_settings);
                tasks.push(app.show_localized_toast(
                    ToastKind::Success,
                    "已保存内置主题覆盖 %s",
                    vec![saved.name.to_string().into()],
                ));
                return Task::batch(tasks);
            }

            let Some(store) = theme_store_from_home() else {
                return theme_error(app, "无法定位主题仓库", vec![]);
            };

            if app.themes_settings.draft.as_ref().is_some_and(|draft| !draft.id_readonly) {
                refresh_gallery_state(app.themes_settings);
            }
            sync_new_theme_id(app);

            let Some(draft) = app.themes_settings.draft.clone() else {
                return theme_error(app, "没有可保存的主题草稿", vec![]);
            };

            let definition = match try_definition_from_draft(&draft) {
                Ok(definition) => definition,
                Err(err) => {
                    return theme_error(app, "主题草稿无效：%s", vec![err.into()]);
                }
            };

            if !draft.id_readonly && store.theme_asset_path(&definition.id, "theme.json").exists() {
                return theme_error(app, "保存主题失败: %s", vec![definition.id.into()]);
            }
            let sources = asset_sources_from_draft(&draft);
            let saved = match store.save_with_sources(&definition, &sources) {
                Ok(saved) => saved,
                Err(err) => {
                    return theme_error(app, "保存主题失败: %s", vec![err.to_string().into()]);
                }
            };

            let mut tasks = Vec::new();
            if app.active_custom_theme_id.as_deref() == Some(saved.id.as_str()) {
                match to_iced_theme(&saved) {
                    Ok(theme) => {
                        *app.active_theme_skin =
                            Some(ActiveThemeSkin::from_definition(&store, &saved));
                        sync_active_theme_icons(app.active_theme_skin.as_ref());
                        tasks.push(apply_theme(app, theme));
                    }
                    Err(err) => {
                        return theme_error(
                            app,
                            "保存后刷新应用主题失败: %s",
                            vec![err.to_string().into()],
                        );
                    }
                }
            }

            bump_frosted_cache_revision(app);
            clear_editor(app);
            refresh_gallery_state(app.themes_settings);
            reveal_theme(app.themes_settings, &format!("custom:{}", saved.id));
            tasks.push(app.show_localized_toast(
                ToastKind::Success,
                "已保存主题 %s",
                vec![saved.name.to_string().into()],
            ));
            Task::batch(tasks)
        }
    }
}

fn theme_error(
    app: &mut Update,
    source: &str,
    arguments: Vec<desktop_i18n::format::Argument>,
) -> Task<ThemesMessage> {
    let message = desktop_i18n::format::Message::new(source, arguments.clone());
    app.themes_settings.error = Some(
        message
            .render(desktop_i18n::I18n::new(config_ui::DesktopLocale::SimplifiedChinese))
            .expect("valid theme error template"),
    );
    app.themes_settings.error_translation = Some(message);
    app.show_localized_toast(ToastKind::Error, source, arguments)
}

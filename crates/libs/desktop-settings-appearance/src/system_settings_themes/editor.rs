use crate::headings::{
    settings_flexible_row_with_help, settings_group_heading_with_help,
    settings_page_heading_with_help,
};

use super::gallery::{color_to_hex, palette_hex_from_theme};
use super::messages::{ThemeChromeField, ThemeColorPickerTarget, ThemePaletteField, ThemesMessage};
use super::state::{ThemeEditorDraft, ThemeEditorTab};
use crate::system_settings_themes::preview::theme_preview_panel;
use desktop_i18n::I18n;
use desktop_ui_controls::color_picker::{parse_color, render_color_picker};
use desktop_ui_controls::overlays::BelowOverlay;
use desktop_ui_controls::system_settings_common::{
    primary_action_btn_style, rounded_action_btn_style, settings_close_button, settings_divider,
    settings_error_banner, settings_group_card, settings_group_heading, settings_modal_header,
    settings_modal_layout, settings_muted_text_style, settings_page_heading, settings_panel_style,
    settings_row, settings_select, settings_tab_button, settings_tab_row, settings_text_input,
};
use std::collections::BTreeMap;

use super::View;
use desktop_theme::{
    PanelImageFit, ThemeAssets, ThemeChrome, ThemeDefinition, ThemeIcons, ThemePaletteHex,
    is_bundled_preset_id,
};
use iced::widget::{Space, button, column, container, row, text};
use iced::{Alignment, Background, Color, Element, Length, Theme};

pub fn slugify_theme_id(name: &str) -> String {
    let mut out = String::new();
    let mut pending_sep: Option<char> = None;
    for c in name.chars() {
        let lower = c.to_ascii_lowercase();
        if lower.is_ascii_alphanumeric() {
            if let Some(sep) = pending_sep.take()
                && !out.is_empty()
            {
                out.push(sep);
            }
            out.push(lower);
        } else if lower == '_' {
            pending_sep = Some('_');
        } else if c.is_whitespace() || lower == '-' {
            pending_sep = Some('-');
        }
    }
    if out.is_empty() {
        return "theme".to_string();
    }
    out.chars().take(64).collect()
}

pub fn allocate_unique_theme_id(base: &str, existing: &[String]) -> String {
    let base = if base.is_empty() { "theme" } else { base };
    if !existing.iter().any(|id| id == base) {
        return base.to_string();
    }
    let mut n = 2u32;
    loop {
        let candidate = format!("{base}-{n}");
        if candidate.len() <= 64 && !existing.iter().any(|id| id == &candidate) {
            return candidate;
        }
        n = n.saturating_add(1);
        if n > 10_000 {
            return format!("{base}-x");
        }
    }
}

pub fn new_theme_draft(existing_ids: &[String]) -> ThemeEditorDraft {
    let id = allocate_unique_theme_id("theme", existing_ids);
    ThemeEditorDraft {
        id,
        id_readonly: false,
        name: String::new(),
        tagline: String::new(),
        ..ThemeEditorDraft::default()
    }
}

fn optional_hex_to_draft(value: Option<&str>) -> String {
    value.unwrap_or("").to_string()
}

fn draft_optional_hex(value: &str) -> Option<String> {
    let trimmed = value.trim();
    if trimmed.is_empty() { None } else { Some(trimmed.to_string()) }
}

fn draft_optional_u32(field: &str, value: &str) -> Result<Option<u32>, String> {
    let trimmed = value.trim();
    if trimmed.is_empty() {
        return Ok(None);
    }
    trimmed
        .parse::<u32>()
        .map(Some)
        .map_err(|_| format!("invalid {field}: expected unsigned integer, got `{trimmed}`"))
}

fn draft_optional_u8(field: &str, value: &str) -> Result<Option<u8>, String> {
    let trimmed = value.trim();
    if trimmed.is_empty() {
        return Ok(None);
    }
    trimmed
        .parse::<u8>()
        .map(Some)
        .map_err(|_| format!("invalid {field}: expected 0-255, got `{trimmed}`"))
}

fn draft_optional_image_fit(value: &str) -> Result<Option<String>, String> {
    let trimmed = value.trim();
    if trimmed.is_empty() {
        return Ok(None);
    }
    desktop_theme::PanelImageFit::parse(Some(trimmed))?;
    Ok(Some(trimmed.to_ascii_lowercase()))
}

pub fn draft_from_definition(definition: &ThemeDefinition) -> ThemeEditorDraft {
    let default_slot = desktop_assets::assets::all_customizable_icon_slots()
        .first()
        .map(|slot| slot.slot_key.to_string());
    let picker_family = match definition.icons.family.as_deref() {
        Some("bootstrap") => "bootstrap".to_string(),
        _ => "feather".to_string(),
    };
    ThemeEditorDraft {
        id: definition.id.clone(),
        id_readonly: true,
        builtin_base: None,
        name: definition.name.clone(),
        tagline: definition.tagline.clone().unwrap_or_default(),
        background: definition.palette.background.clone(),
        text: definition.palette.text.clone(),
        primary: definition.palette.primary.clone(),
        success: definition.palette.success.clone(),
        warning: definition.palette.warning.clone(),
        danger: definition.palette.danger.clone(),
        cover_relative: definition.assets.cover.clone(),
        background_relative: definition.assets.background.clone(),
        chat_header_relative: definition.assets.chat_header.clone(),
        chat_body_relative: definition.assets.chat_body.clone(),
        chat_input_relative: definition.assets.chat_input.clone(),
        sidebar_bg_relative: definition.assets.sidebar_bg.clone(),
        composer_rim_texture_relative: definition.assets.composer_rim_texture.clone(),
        cover_source: None,
        background_source: None,
        chat_header_source: None,
        chat_body_source: None,
        chat_input_source: None,
        sidebar_bg_source: None,
        composer_rim_texture_source: None,
        chrome_input_bg: optional_hex_to_draft(definition.chrome.input_bg.as_deref()),
        chrome_input_border: optional_hex_to_draft(definition.chrome.input_border.as_deref()),
        chrome_input_text: optional_hex_to_draft(definition.chrome.input_text.as_deref()),
        chrome_panel_bg: optional_hex_to_draft(definition.chrome.panel_bg.as_deref()),
        chrome_panel_border: optional_hex_to_draft(definition.chrome.panel_border.as_deref()),
        chrome_button_bg: optional_hex_to_draft(definition.chrome.button_bg.as_deref()),
        chrome_button_text: optional_hex_to_draft(definition.chrome.button_text.as_deref()),
        chrome_radius_px: definition.chrome.radius_px.map(|v| v.to_string()).unwrap_or_default(),
        chrome_panel_alpha: definition
            .chrome
            .panel_alpha
            .map(|v| v.to_string())
            .unwrap_or_default(),
        chrome_chat_header_alpha: definition
            .chrome
            .chat_header_alpha
            .map(|v| v.to_string())
            .unwrap_or_default(),
        chrome_chat_body_alpha: definition
            .chrome
            .chat_body_alpha
            .map(|v| v.to_string())
            .unwrap_or_default(),
        chrome_chat_input_alpha: definition
            .chrome
            .chat_input_alpha
            .map(|v| v.to_string())
            .unwrap_or_default(),
        chrome_chat_header_image_fit: definition
            .chrome
            .chat_header_image_fit
            .clone()
            .unwrap_or_default(),
        chrome_chat_body_image_fit: definition
            .chrome
            .chat_body_image_fit
            .clone()
            .unwrap_or_default(),
        chrome_chat_input_image_fit: definition
            .chrome
            .chat_input_image_fit
            .clone()
            .unwrap_or_default(),
        glass_style: definition.chrome.glass_style,
        blur_radius_px: definition.chrome.blur_radius_px,
        specular_intensity: definition.chrome.specular_intensity,
        hairline_alpha: definition.chrome.hairline_alpha,
        ambient_glow: definition.chrome.ambient_glow,
        window_backdrop: definition.chrome.window_backdrop,
        sidebar_alpha: definition.chrome.sidebar_alpha,
        topbar_alpha: definition.chrome.topbar_alpha,
        modal_alpha: definition.chrome.modal_alpha,
        sidebar_fade_px: definition.chrome.sidebar_fade_px,
        chrome_density: definition.chrome.chrome_density,
        icon_family: definition.icons.family.clone(),
        icon_stroke_style: definition.icons.stroke_style,
        icon_tint_mode: definition.icons.tint_mode,
        icon_overrides: definition.icons.overrides.clone(),
        icon_override_sources: BTreeMap::new(),
        selected_icon_slot: default_slot,
        icon_search_query: String::new(),
        icon_picker_family: picker_family,
        icon_picker_page: 0,
        icon_picker_error: None,
    }
}

pub fn draft_from_builtin(
    builtin_name: &str,
    palette: &ThemePaletteHex,
    overlay: Option<&ThemeDefinition>,
) -> ThemeEditorDraft {
    let slug = desktop_theme::builtin_overlay_slug(builtin_name);
    if let Some(definition) = overlay {
        let mut draft = draft_from_definition(definition);
        draft.id = slug;
        draft.builtin_base = Some(builtin_name.to_string());
        draft.name = builtin_name.to_string();
        draft
    } else {
        ThemeEditorDraft {
            id: slug,
            id_readonly: true,
            builtin_base: Some(builtin_name.to_string()),
            name: builtin_name.to_string(),
            tagline: String::new(),
            background: palette.background.clone(),
            text: palette.text.clone(),
            primary: palette.primary.clone(),
            success: palette.success.clone(),
            warning: palette.warning.clone(),
            danger: palette.danger.clone(),
            ..ThemeEditorDraft::default()
        }
    }
}

pub fn try_definition_from_draft(draft: &ThemeEditorDraft) -> Result<ThemeDefinition, String> {
    let name = draft.name.trim();
    if name.is_empty() {
        return Err("主题名称不能为空".to_string());
    }
    let tagline = draft.tagline.trim();
    let mut definition = ThemeDefinition {
        id: draft.id.trim().to_string(),
        name: name.to_string(),
        tagline: if tagline.is_empty() { None } else { Some(tagline.to_string()) },
        palette: draft_palette(draft),
        assets: ThemeAssets {
            cover: draft.cover_relative.clone(),
            background: draft.background_relative.clone(),
            chat_header: draft.chat_header_relative.clone(),
            chat_body: draft.chat_body_relative.clone(),
            chat_input: draft.chat_input_relative.clone(),
            sidebar_bg: draft.sidebar_bg_relative.clone(),
            composer_rim_texture: draft.composer_rim_texture_relative.clone(),
        },
        chrome: ThemeChrome {
            input_bg: draft_optional_hex(&draft.chrome_input_bg),
            input_border: draft_optional_hex(&draft.chrome_input_border),
            input_text: draft_optional_hex(&draft.chrome_input_text),
            panel_bg: draft_optional_hex(&draft.chrome_panel_bg),
            panel_border: draft_optional_hex(&draft.chrome_panel_border),
            button_bg: draft_optional_hex(&draft.chrome_button_bg),
            button_text: draft_optional_hex(&draft.chrome_button_text),
            radius_px: draft_optional_u32("chrome.radius_px", &draft.chrome_radius_px)?,
            panel_alpha: draft_optional_u8("chrome.panel_alpha", &draft.chrome_panel_alpha)?,
            chat_header_alpha: draft_optional_u8(
                "chrome.chat_header_alpha",
                &draft.chrome_chat_header_alpha,
            )?,
            chat_body_alpha: draft_optional_u8(
                "chrome.chat_body_alpha",
                &draft.chrome_chat_body_alpha,
            )?,
            chat_input_alpha: draft_optional_u8(
                "chrome.chat_input_alpha",
                &draft.chrome_chat_input_alpha,
            )?,
            chat_header_image_fit: draft_optional_image_fit(&draft.chrome_chat_header_image_fit)?,
            chat_body_image_fit: draft_optional_image_fit(&draft.chrome_chat_body_image_fit)?,
            chat_input_image_fit: draft_optional_image_fit(&draft.chrome_chat_input_image_fit)?,
            glass_style: draft.glass_style,
            blur_radius_px: draft.blur_radius_px,
            specular_intensity: draft.specular_intensity,
            hairline_alpha: draft.hairline_alpha,
            ambient_glow: draft.ambient_glow,
            window_backdrop: draft.window_backdrop,
            sidebar_alpha: draft.sidebar_alpha,
            topbar_alpha: draft.topbar_alpha,
            modal_alpha: draft.modal_alpha,
            sidebar_fade_px: draft.sidebar_fade_px,
            chrome_density: draft.chrome_density,
        },
        icons: ThemeIcons {
            family: draft
                .icon_family
                .as_deref()
                .map(str::trim)
                .filter(|v| !v.is_empty())
                .map(str::to_string),
            stroke_style: draft.icon_stroke_style,
            tint_mode: draft.icon_tint_mode,
            overrides: draft.icon_overrides.clone(),
        },
    };
    definition.normalize();
    definition.validate().map_err(|err| err.to_string())?;
    Ok(definition)
}

pub fn existing_custom_ids<Message: Clone + 'static>(
    app: &View<'_, Message>,
    exclude: Option<&str>,
) -> Vec<String> {
    app.themes_settings
        .entries
        .iter()
        .filter(|entry| {
            matches!(
                entry.source,
                crate::system_settings_themes::gallery::ThemeGallerySource::Custom
                    | crate::system_settings_themes::gallery::ThemeGallerySource::Preset
            )
        })
        .map(|entry| entry.id.clone())
        .filter(|id| exclude.is_none_or(|skip| id != skip))
        .collect()
}

pub(super) fn field_row_with_help<'a, Message: Clone + 'static>(
    app: &View<'_, Message>,
    label: &'static str,
    description: &'static str,
    control: impl Into<Element<'a, Message>>,
) -> Element<'a, Message> {
    settings_flexible_row_with_help(
        app.help,
        I18n::new(app.desktop_locale),
        app.app_theme,
        label,
        description,
        156.0,
        control,
    )
    .into()
}

pub(super) fn theme_form_group<'a, Message: Clone + 'static>(
    heading: Element<'a, Message>,
    fields: impl IntoIterator<Item = Element<'a, Message>>,
) -> Element<'a, Message> {
    let mut fields = fields.into_iter();
    let mut rows = column(fields.next());
    for field in fields {
        rows = rows.push(settings_divider()).push(field);
    }
    column![heading, settings_group_card(rows)].spacing(10).width(Length::Fill).into()
}

fn text_row_with_help<'a, Message: Clone + 'static>(
    app: &View<'_, Message>,
    label: &'static str,
    description: &'static str,
    placeholder: &'static str,
    value: &'a str,
    on_input: impl Fn(String) -> Message + 'a,
) -> Element<'a, Message> {
    let input = settings_text_input(placeholder, value).on_input(on_input).width(Length::Fill);
    field_row_with_help(app, label, description, input)
}

pub(super) fn draft_palette(draft: &ThemeEditorDraft) -> ThemePaletteHex {
    let builtin = draft.builtin_base.as_deref().and_then(desktop_theme::find_builtin_theme);
    let background = parse_color(draft.background.trim())
        .or_else(|| builtin.map(|theme| theme.palette().background))
        .unwrap_or_else(|| {
            if parse_color(draft.text.trim()).is_some_and(iced::theme::palette::is_dark) {
                Theme::Light.palette().background
            } else {
                Theme::Dark.palette().background
            }
        });
    let base = if iced::theme::palette::is_dark(background) { Theme::Dark } else { Theme::Light };
    let defaults = palette_hex_from_theme(builtin.unwrap_or(&base));
    let resolve = |value: &str, fallback: String| {
        if value.trim().is_empty() { fallback } else { value.trim().to_owned() }
    };
    ThemePaletteHex {
        background: resolve(&draft.background, defaults.background),
        text: resolve(&draft.text, defaults.text),
        primary: resolve(&draft.primary, defaults.primary),
        success: resolve(&draft.success, defaults.success),
        warning: resolve(&draft.warning, defaults.warning),
        danger: resolve(&draft.danger, defaults.danger),
    }
}

fn draft_hex_for_target(draft: &ThemeEditorDraft, target: ThemeColorPickerTarget) -> &str {
    match target {
        ThemeColorPickerTarget::Palette(ThemePaletteField::Background) => &draft.background,
        ThemeColorPickerTarget::Palette(ThemePaletteField::Text) => &draft.text,
        ThemeColorPickerTarget::Palette(ThemePaletteField::Primary) => &draft.primary,
        ThemeColorPickerTarget::Palette(ThemePaletteField::Success) => &draft.success,
        ThemeColorPickerTarget::Palette(ThemePaletteField::Warning) => &draft.warning,
        ThemeColorPickerTarget::Palette(ThemePaletteField::Danger) => &draft.danger,
        ThemeColorPickerTarget::Chrome(ThemeChromeField::InputBg) => &draft.chrome_input_bg,
        ThemeColorPickerTarget::Chrome(ThemeChromeField::InputBorder) => &draft.chrome_input_border,
        ThemeColorPickerTarget::Chrome(ThemeChromeField::InputText) => &draft.chrome_input_text,
        ThemeColorPickerTarget::Chrome(ThemeChromeField::PanelBg) => &draft.chrome_panel_bg,
        ThemeColorPickerTarget::Chrome(ThemeChromeField::PanelBorder) => &draft.chrome_panel_border,
        ThemeColorPickerTarget::Chrome(ThemeChromeField::ButtonBg) => &draft.chrome_button_bg,
        ThemeColorPickerTarget::Chrome(ThemeChromeField::ButtonText) => &draft.chrome_button_text,
        ThemeColorPickerTarget::Chrome(ThemeChromeField::RadiusPx)
        | ThemeColorPickerTarget::Chrome(ThemeChromeField::PanelAlpha)
        | ThemeColorPickerTarget::Chrome(ThemeChromeField::ChatHeaderAlpha)
        | ThemeColorPickerTarget::Chrome(ThemeChromeField::ChatBodyAlpha)
        | ThemeColorPickerTarget::Chrome(ThemeChromeField::ChatInputAlpha)
        | ThemeColorPickerTarget::Chrome(ThemeChromeField::ChatHeaderImageFit)
        | ThemeColorPickerTarget::Chrome(ThemeChromeField::ChatBodyImageFit)
        | ThemeColorPickerTarget::Chrome(ThemeChromeField::ChatInputImageFit) => "",
    }
}

fn color_picker_popover<'a, Message: Clone + 'static>(
    app: &View<'a, Message>,
    draft: &'a ThemeEditorDraft,
    target: ThemeColorPickerTarget,
) -> Element<'a, Message> {
    let map = app.map;
    let i18n = I18n::new(app.desktop_locale);
    let current = parse_color(draft_hex_for_target(draft, target).trim())
        .unwrap_or(Color::from_rgb8(0x38, 0xbd, 0xf8));
    let title = match target {
        ThemeColorPickerTarget::Palette(_) => i18n.__("选择调色板颜色"),
        ThemeColorPickerTarget::Chrome(_) => i18n.__("选择控件颜色"),
    };

    use desktop_ui_controls::color_picker::Message as PickerMessage;
    let none = app.none.clone();
    let picker = render_color_picker(
        current,
        app.themes_settings.color_picker_format,
        false,
        PickerMessage::ColorChanged,
        PickerMessage::FormatChanged,
        || PickerMessage::Eyedropper,
    )
    .map(move |message| match message {
        PickerMessage::ColorChanged(color) => {
            map(ThemesMessage::ColorPickerColorChanged(color_to_hex(color)))
        }
        PickerMessage::FormatChanged(format) => {
            map(ThemesMessage::ColorPickerFormatChanged(format))
        }
        PickerMessage::Eyedropper => map(ThemesMessage::SampleScreenColor),
        _ => none.clone(),
    });
    let confirm = button(text(i18n.__("确定")).size(13))
        .on_press(map(ThemesMessage::ColorPickerClosed))
        .padding([6, 16])
        .style(primary_action_btn_style);

    let clear = button(text(i18n.__("清除")).size(13))
        .on_press(map(ThemesMessage::ColorPickerColorChanged(String::new())))
        .padding([6, 10])
        .style(rounded_action_btn_style);
    let mut actions = row![confirm, clear].spacing(6).align_y(Alignment::Center);
    if matches!(
        target,
        ThemeColorPickerTarget::Palette(ThemePaletteField::Background)
            | ThemeColorPickerTarget::Chrome(
                ThemeChromeField::InputBg | ThemeChromeField::PanelBg | ThemeChromeField::ButtonBg
            )
    ) {
        let transparent = color_to_hex(Color { a: 0.0, ..current });
        actions = actions.push(
            button(text(i18n.__("透明")).size(13))
                .on_press(map(ThemesMessage::ColorPickerColorChanged(transparent)))
                .padding([6, 10])
                .style(rounded_action_btn_style),
        );
    }

    settings_modal_layout(text(title).size(14), picker, Some(actions.into()))
        .width(280)
        .height(400)
        .padding(16)
        .style(|theme: &Theme| {
            let mut style = settings_panel_style(theme);
            style.border.radius = 20.0.into();
            style
        })
        .into()
}

fn color_field_row<'a, Message: Clone + 'static>(
    app: &View<'a, Message>,
    draft: &'a ThemeEditorDraft,
    label: &'static str,
    description: &'static str,
    target: ThemeColorPickerTarget,
    value: &'a str,
    on_manual: impl Fn(String) -> ThemesMessage + 'a,
) -> Element<'a, Message> {
    let map = app.map;
    let preview = parse_color(value.trim()).unwrap_or(Color::TRANSPARENT);
    let swatch = button(container(Space::new().width(18).height(18)).style(move |_: &Theme| {
        iced::widget::container::Style {
            background: Some(Background::Color(preview)),
            border: iced::Border {
                color: Color::from_rgb(0.55, 0.55, 0.55),
                width: 1.0,
                radius: 4.0.into(),
            },
            ..Default::default()
        }
    }))
    .padding(4)
    .on_press(map(ThemesMessage::ColorPickerToggled(target)))
    .style(rounded_action_btn_style);

    let open = app.themes_settings.color_picker_target == Some(target);
    let swatch = BelowOverlay::new(swatch, color_picker_popover(app, draft, target))
        .show(open)
        .gap(6.0)
        .on_close(map(ThemesMessage::ColorPickerClosed));

    let clear = (!value.is_empty()).then(|| settings_close_button(map(on_manual(String::new()))));
    let input = settings_text_input(I18n::new(app.desktop_locale).__("默认"), value)
        .on_input(move |value| map(on_manual(value)))
        .width(Length::Fill);

    let mut control = row![swatch, input].spacing(6).align_y(Alignment::Center);
    if let Some(clear) = clear {
        control = control.push(clear);
    }
    settings_flexible_row_with_help(
        app.help,
        I18n::new(app.desktop_locale),
        app.app_theme,
        label,
        description,
        204.0,
        control,
    )
    .into()
}

fn palette_row<'a, Message: Clone + 'static>(
    app: &View<'a, Message>,
    draft: &'a ThemeEditorDraft,
    label: &'static str,
    description: &'static str,
    field: ThemePaletteField,
    value: &'a str,
) -> Element<'a, Message> {
    color_field_row(
        app,
        draft,
        label,
        description,
        ThemeColorPickerTarget::Palette(field),
        value,
        move |value| ThemesMessage::DraftPaletteChanged(field, value),
    )
}

fn chrome_color_row<'a, Message: Clone + 'static>(
    app: &View<'a, Message>,
    draft: &'a ThemeEditorDraft,
    label: &'static str,
    description: &'static str,
    field: ThemeChromeField,
    value: &'a str,
) -> Element<'a, Message> {
    color_field_row(
        app,
        draft,
        label,
        description,
        ThemeColorPickerTarget::Chrome(field),
        value,
        move |value| ThemesMessage::DraftChromeChanged(field, value),
    )
}

fn chrome_row<'a, Message: Clone + 'static>(
    app: &View<'_, Message>,
    label: &'static str,
    description: &'static str,
    field: ThemeChromeField,
    value: &'a str,
    placeholder: &'static str,
) -> Element<'a, Message> {
    let map = app.map;
    settings_row(
        label,
        description,
        156.0,
        settings_text_input(placeholder, value)
            .on_input(move |value| map(ThemesMessage::DraftChromeChanged(field, value)))
            .width(Length::Fill),
    )
}

fn asset_status_label(
    locale: config_ui::DesktopLocale,
    relative: Option<&str>,
    source: Option<&str>,
) -> String {
    if let Some(source) = source.filter(|s| !s.trim().is_empty()) {
        let name =
            std::path::Path::new(source).file_name().and_then(|n| n.to_str()).unwrap_or(source);
        return desktop_i18n::__!(I18n::new(locale), "待复制：%s", name)
            .expect("valid theme asset status template");
    }
    if let Some(relative) = relative.filter(|s| !s.is_empty()) {
        return desktop_i18n::__!(I18n::new(locale), "已入库：%s", relative)
            .expect("valid theme asset status template");
    }
    I18n::new(locale).__("未选择").to_string()
}

fn asset_picker_control<Message: Clone + 'static>(
    app: &View<'_, Message>,
    locale: config_ui::DesktopLocale,
    relative: Option<&str>,
    source: Option<&str>,
    pick: ThemesMessage,
    clear: ThemesMessage,
) -> Element<'static, Message> {
    let map = app.map;
    let i18n = I18n::new(locale);
    let status = text(asset_status_label(locale, relative, source))
        .size(12)
        .width(Length::Fill)
        .wrapping(text::Wrapping::WordOrGlyph)
        .style(settings_muted_text_style);
    let mut buttons = row![
        button(text(i18n.__("选择图片")).size(12))
            .padding([8, 12])
            .on_press(map(pick))
            .style(rounded_action_btn_style),
    ]
    .spacing(8)
    .align_y(Alignment::Center);
    if relative.is_some() || source.is_some() {
        buttons = buttons.push(settings_close_button(map(clear)));
    }
    column![status, buttons.wrap()].spacing(8).width(Length::Fill).into()
}

#[derive(Clone, PartialEq)]
struct ImageFitOption {
    value: PanelImageFit,
    label: &'static str,
}

impl std::fmt::Display for ImageFitOption {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(self.label)
    }
}

fn zone_image_fit_select<Message: Clone + 'static>(
    app: &View<'_, Message>,
    locale: config_ui::DesktopLocale,
    value: &str,
    field: ThemeChromeField,
) -> Element<'static, Message> {
    let map = app.map;
    let i18n = I18n::new(locale);
    let option = |value: PanelImageFit| ImageFitOption { value, label: i18n.__(value.label()) };
    settings_select(
        PanelImageFit::ALL.map(option),
        Some(option(PanelImageFit::parse(Some(value)).unwrap_or_default())),
        move |fit| map(ThemesMessage::DraftChromeChanged(field, fit.value.as_str().to_string())),
    )
    .width(Length::Fill)
    .into()
}

fn background_asset_card<'a, Message: Clone + 'static>(
    app: &View<'_, Message>,
    draft: &'a ThemeEditorDraft,
) -> Element<'a, Message> {
    let i18n = I18n::new(app.desktop_locale);
    theme_form_group(
        settings_group_heading_with_help(
            app.help,
            i18n,
            app.app_theme,
            i18n.__("窗口背景"),
            i18n.__("主窗口壁纸；默认透明度供分区未单独设置时回退。"),
        ),
        [
            field_row_with_help(
                app,
                i18n.__("背景图"),
                i18n.__("主窗口壁纸资源，保存后由应用层加载。"),
                asset_picker_control(
                    app,
                    app.desktop_locale,
                    draft.background_relative.as_deref(),
                    draft.background_source.as_deref(),
                    ThemesMessage::PickBackground,
                    ThemesMessage::ClearBackground,
                ),
            ),
            chrome_row(
                app,
                i18n.__("默认透明度"),
                i18n.__("0–255；分区未单独设置时回退到此值；有壁纸/分区图时留空使用默认半透明。"),
                ThemeChromeField::PanelAlpha,
                &draft.chrome_panel_alpha,
                i18n.__("例如 184"),
            ),
        ],
    )
}

fn zone_asset_card<'a, Message: Clone + 'static>(
    app: &View<'_, Message>,
    title: &'static str,
    description: &'static str,
    pick_label: &'static str,
    pick_description: &'static str,
    relative: Option<&'a str>,
    source: Option<&'a str>,
    pick: ThemesMessage,
    clear: ThemesMessage,
    alpha_field: ThemeChromeField,
    alpha_value: &'a str,
    fit_field: ThemeChromeField,
    fit_value: &'a str,
) -> Element<'a, Message> {
    let i18n = I18n::new(app.desktop_locale);
    theme_form_group(
        settings_group_heading_with_help(app.help, i18n, app.app_theme, title, description),
        [
            field_row_with_help(
                app,
                pick_label,
                pick_description,
                asset_picker_control(app, app.desktop_locale, relative, source, pick, clear),
            ),
            chrome_row(
                app,
                i18n.__("透明度"),
                i18n.__("0–255；仅本分区。"),
                alpha_field,
                alpha_value,
                i18n.__("例如 184"),
            ),
            field_row_with_help(
                app,
                i18n.__("图缩放"),
                i18n.__("本分区背景图 ContentFit；默认覆盖裁剪。"),
                zone_image_fit_select(app, app.desktop_locale, fit_value, fit_field),
            ),
        ],
    )
}

pub fn editor_tab_labels() -> &'static [(&'static str, ThemeEditorTab)] {
    &[
        ("基本信息", ThemeEditorTab::Basics),
        ("调色板", ThemeEditorTab::Palette),
        ("玻璃与光影", ThemeEditorTab::Glass),
        ("资源", ThemeEditorTab::Assets),
        ("图标定制", ThemeEditorTab::Icons),
        ("控件皮肤", ThemeEditorTab::Chrome),
        ("预览", ThemeEditorTab::Preview),
    ]
}

pub fn editor_tab_button<Message: Clone + 'static>(
    app: &View<'_, Message>,
    label: &'static str,
    tab: ThemeEditorTab,
    active_tab: ThemeEditorTab,
) -> Element<'static, Message> {
    let map = app.map;
    settings_tab_button(label, tab == active_tab, Some(map(ThemesMessage::EditorTabSelected(tab))))
        .into()
}

fn basics_tab<'a, Message: Clone + 'static>(
    app: &View<'_, Message>,
    draft: &'a ThemeEditorDraft,
) -> Element<'a, Message> {
    let map = app.map;
    let i18n = I18n::new(app.desktop_locale);
    let id_label = i18n.__("标识");
    let id_input = settings_text_input("", &draft.id).width(Length::Fill);
    let identifier = if draft.id_readonly {
        settings_row(id_label, i18n.__("标识只读"), 156.0, id_input)
    } else {
        field_row_with_help(app, id_label, i18n.__("由名称自动生成；冲突时追加后缀"), id_input)
    };

    theme_form_group(
        settings_group_heading(i18n.__("基本信息"), i18n.__("名称必填。")),
        [
            identifier,
            text_row_with_help(
                app,
                i18n.__("名称"),
                i18n.__("显示在画廊与主题选择中。"),
                i18n.__("例如 Ocean Breeze"),
                &draft.name,
                move |value| map(ThemesMessage::DraftNameChanged(value)),
            ),
            text_row_with_help(
                app,
                i18n.__("标语"),
                i18n.__("可选的一句话描述。"),
                i18n.__("例如 Soft blue accents"),
                &draft.tagline,
                move |value| map(ThemesMessage::DraftTaglineChanged(value)),
            ),
        ],
    )
}

fn palette_tab<'a, Message: Clone + 'static>(
    app: &View<'a, Message>,
    draft: &'a ThemeEditorDraft,
) -> Element<'a, Message> {
    let i18n = I18n::new(app.desktop_locale);
    theme_form_group(
        settings_group_heading(i18n.__("调色板"), i18n.__("支持 #rrggbb 和 #rrggbbaa，留空使用默认色。")),
        [
            palette_row(
                app,
                draft,
                i18n.__("背景"),
                i18n.__("面板与页面背景色。"),
                ThemePaletteField::Background,
                &draft.background,
            ),
            palette_row(
                app,
                draft,
                i18n.__("文本"),
                i18n.__("主文字颜色，需与背景对比充足。"),
                ThemePaletteField::Text,
                &draft.text,
            ),
            palette_row(
                app,
                draft,
                i18n.__("主色"),
                i18n.__("强调按钮与链接。"),
                ThemePaletteField::Primary,
                &draft.primary,
            ),
            palette_row(
                app,
                draft,
                i18n.__("成功"),
                i18n.__("成功状态标签。"),
                ThemePaletteField::Success,
                &draft.success,
            ),
            palette_row(
                app,
                draft,
                i18n.__("警告"),
                i18n.__("警告状态标签。"),
                ThemePaletteField::Warning,
                &draft.warning,
            ),
            palette_row(
                app,
                draft,
                i18n.__("危险"),
                i18n.__("危险/错误状态标签。"),
                ThemePaletteField::Danger,
                &draft.danger,
            ),
        ],
    )
}

fn assets_tab<'a, Message: Clone + 'static>(
    app: &View<'_, Message>,
    draft: &'a ThemeEditorDraft,
) -> Element<'a, Message> {
    let i18n = I18n::new(app.desktop_locale);
    column![
        theme_form_group(
            settings_group_heading_with_help(
                app.help,
                i18n,
                app.app_theme,
                i18n.__("资源"),
                i18n.__("封面用于画廊；背景与聊天分区图供运行时铺图。"),
            ),
            [settings_row(
                i18n.__("封面"),
                i18n.__("画廊卡片缩略图，支持 png/jpg/jpeg/webp。"),
                156.0,
                asset_picker_control(
                    app,
                    app.desktop_locale,
                    draft.cover_relative.as_deref(),
                    draft.cover_source.as_deref(),
                    ThemesMessage::PickCover,
                    ThemesMessage::ClearCover,
                ),
            )],
        ),
        background_asset_card(app, draft),
        zone_asset_card(
            app,
            i18n.__("聊头分区"),
            i18n.__("聊天顶栏选图、透明度与缩放。"),
            i18n.__("聊头背景"),
            i18n.__("聊天顶栏分区图，叠在窗口壁纸之上。"),
            draft.chat_header_relative.as_deref(),
            draft.chat_header_source.as_deref(),
            ThemesMessage::PickChatHeader,
            ThemesMessage::ClearChatHeader,
            ThemeChromeField::ChatHeaderAlpha,
            &draft.chrome_chat_header_alpha,
            ThemeChromeField::ChatHeaderImageFit,
            &draft.chrome_chat_header_image_fit,
        ),
        zone_asset_card(
            app,
            i18n.__("消息区分区"),
            i18n.__("消息列表选图、透明度与缩放。"),
            i18n.__("消息区背景"),
            i18n.__("消息列表分区图。"),
            draft.chat_body_relative.as_deref(),
            draft.chat_body_source.as_deref(),
            ThemesMessage::PickChatBody,
            ThemesMessage::ClearChatBody,
            ThemeChromeField::ChatBodyAlpha,
            &draft.chrome_chat_body_alpha,
            ThemeChromeField::ChatBodyImageFit,
            &draft.chrome_chat_body_image_fit,
        ),
        zone_asset_card(
            app,
            i18n.__("输入区分区"),
            i18n.__("输入卡选图、透明度与缩放。"),
            i18n.__("输入区背景"),
            i18n.__("输入卡分区图。"),
            draft.chat_input_relative.as_deref(),
            draft.chat_input_source.as_deref(),
            ThemesMessage::PickChatInput,
            ThemesMessage::ClearChatInput,
            ThemeChromeField::ChatInputAlpha,
            &draft.chrome_chat_input_alpha,
            ThemeChromeField::ChatInputImageFit,
            &draft.chrome_chat_input_image_fit,
        ),
        theme_form_group(
            settings_group_heading_with_help(
                app.help,
                i18n,
                app.app_theme,
                i18n.__("壁纸与融合贴图"),
                i18n.__("玻璃材质风格"),
            ),
            [
                field_row_with_help(
                    app,
                    i18n.__("侧边栏融合底图"),
                    i18n.__("壁纸与融合贴图"),
                    asset_picker_control(
                        app,
                        app.desktop_locale,
                        draft.sidebar_bg_relative.as_deref(),
                        draft.sidebar_bg_source.as_deref(),
                        ThemesMessage::PickSidebarBg,
                        ThemesMessage::ClearSidebarBg,
                    ),
                ),
                field_row_with_help(
                    app,
                    i18n.__("输入舱冰霜纹理"),
                    i18n.__("壁纸与融合贴图"),
                    asset_picker_control(
                        app,
                        app.desktop_locale,
                        draft.composer_rim_texture_relative.as_deref(),
                        draft.composer_rim_texture_source.as_deref(),
                        ThemesMessage::PickComposerRimTexture,
                        ThemesMessage::ClearComposerRimTexture,
                    ),
                ),
            ],
        ),
    ]
    .spacing(16)
    .into()
}

fn chrome_tab<'a, Message: Clone + 'static>(
    app: &View<'a, Message>,
    draft: &'a ThemeEditorDraft,
) -> Element<'a, Message> {
    let map = app.map;
    let i18n = I18n::new(app.desktop_locale);
    theme_form_group(
        column![
            settings_group_heading_with_help(
                app.help,
                i18n,
                app.app_theme,
                i18n.__("控件皮肤"),
                i18n.__("可选覆盖。"),
            ),
            text(i18n.__("非法 hex 会阻止保存。")).size(13).style(settings_muted_text_style),
        ]
        .spacing(6)
        .into(),
        [
            chrome_color_row(
                app,
                draft,
                i18n.__("输入背景"),
                i18n.__("可选；留空使用默认。"),
                ThemeChromeField::InputBg,
                &draft.chrome_input_bg,
            ),
            chrome_color_row(
                app,
                draft,
                i18n.__("输入边框"),
                i18n.__("可选。"),
                ThemeChromeField::InputBorder,
                &draft.chrome_input_border,
            ),
            chrome_color_row(
                app,
                draft,
                i18n.__("输入文字"),
                i18n.__("可选；未填时回退调色板文字色。"),
                ThemeChromeField::InputText,
                &draft.chrome_input_text,
            ),
            chrome_color_row(
                app,
                draft,
                i18n.__("面板背景"),
                i18n.__("可选。"),
                ThemeChromeField::PanelBg,
                &draft.chrome_panel_bg,
            ),
            chrome_color_row(
                app,
                draft,
                i18n.__("面板边框"),
                i18n.__("可选。"),
                ThemeChromeField::PanelBorder,
                &draft.chrome_panel_border,
            ),
            chrome_color_row(
                app,
                draft,
                i18n.__("按钮背景"),
                i18n.__("可选。"),
                ThemeChromeField::ButtonBg,
                &draft.chrome_button_bg,
            ),
            chrome_color_row(
                app,
                draft,
                i18n.__("按钮文字"),
                i18n.__("可选。"),
                ThemeChromeField::ButtonText,
                &draft.chrome_button_text,
            ),
            text_row_with_help(
                app,
                i18n.__("圆角"),
                i18n.__("像素；留空使用默认。"),
                i18n.__("例如 10"),
                &draft.chrome_radius_px,
                move |value| {
                    map(ThemesMessage::DraftChromeChanged(ThemeChromeField::RadiusPx, value))
                },
            ),
        ],
    )
}

fn preview_tab<'a, Message: Clone + 'static>(
    app: &View<'_, Message>,
    draft: &'a ThemeEditorDraft,
) -> Element<'a, Message> {
    let i18n = I18n::new(app.desktop_locale);
    column![
        settings_group_heading_with_help(
            app.help,
            i18n,
            app.app_theme,
            i18n.__("预览"),
            i18n.__("暗黑草稿下请确保文字可读。"),
        ),
        theme_preview_panel(app.desktop_locale, draft),
    ]
    .spacing(4)
    .into()
}

fn editor_tab_content<'a, Message: Clone + 'static>(
    app: &View<'a, Message>,
    draft: &'a ThemeEditorDraft,
    active_tab: ThemeEditorTab,
) -> Element<'a, Message> {
    match active_tab {
        ThemeEditorTab::Basics => basics_tab(app, draft),
        ThemeEditorTab::Palette => palette_tab(app, draft),
        ThemeEditorTab::Glass => super::editor_glass::view(app, draft),
        ThemeEditorTab::Assets => assets_tab(app, draft),
        ThemeEditorTab::Icons => super::editor_icons::view(app, draft),
        ThemeEditorTab::Chrome => chrome_tab(app, draft),
        ThemeEditorTab::Preview => preview_tab(app, draft),
    }
}

pub fn view<'a, Message: Clone + 'static>(app: &View<'a, Message>) -> Element<'a, Message> {
    let map = app.map;
    let i18n = I18n::new(app.desktop_locale);
    let cancel = map(ThemesMessage::CancelEdit);
    let Some(draft) = app.themes_settings.draft.as_ref() else {
        let title = settings_page_heading(i18n.__("主题编辑器"), i18n.__("当前没有可编辑的草稿。"));
        return settings_modal_layout(
            settings_modal_header(title, settings_close_button(cancel.clone())),
            button(text(i18n.__("返回画廊")).size(12))
                .padding([8, 14])
                .on_press(cancel)
                .style(rounded_action_btn_style),
            None,
        )
        .width(420)
        .height(220)
        .into();
    };

    let title = if draft.builtin_base.is_some() {
        i18n.__("编辑内置主题")
    } else if draft.id_readonly {
        i18n.__("编辑主题")
    } else {
        i18n.__("新建主题")
    };
    let is_bundled_preset = is_bundled_preset_id(&draft.id);

    let mut actions = row![
        button(text(i18n.__("保存")).size(12))
            .padding([8, 16])
            .on_press(map(ThemesMessage::SaveDraft,))
            .style(primary_action_btn_style),
        button(text(i18n.__("取消")).size(12))
            .padding([8, 16])
            .on_press(cancel.clone())
            .style(rounded_action_btn_style),
    ]
    .spacing(8);

    if let Some(builtin_name) = draft.builtin_base.clone() {
        actions = actions.push(
            button(text(i18n.__("恢复默认")).size(12))
                .padding([8, 16])
                .on_press(map(ThemesMessage::RestoreBuiltinDefault(builtin_name)))
                .style(desktop_ui_controls::system_settings_common::danger_action_btn_style),
        );
    }
    if is_bundled_preset {
        let preset_id = draft.id.clone();
        actions = actions.push(
            button(text(i18n.__("恢复默认")).size(12))
                .padding([8, 16])
                .on_press(map(ThemesMessage::RestorePresetDefault(preset_id)))
                .style(desktop_ui_controls::system_settings_common::danger_action_btn_style),
        );
    }

    let description: std::borrow::Cow<'_, str> = if draft.builtin_base.is_some() {
        format!(
            "{}\n{}",
            i18n.__("修改将保存为本地覆盖层，可随时恢复 Iced 内置默认值。"),
            i18n.__("内置覆盖层标识由主题名派生。"),
        )
        .into()
    } else if is_bundled_preset {
        i18n.__("此预设可编辑并随时恢复嵌入默认值。").into()
    } else {
        i18n.__("按 Tab 分段编辑命名、配色、资源与控件皮肤，预览后保存到本地仓库。").into()
    };
    let heading =
        settings_page_heading_with_help(app.help, i18n, app.app_theme, title, description);
    let heading = if is_bundled_preset {
        column![heading, text(i18n.__("预设不可删除。")).size(13).style(settings_muted_text_style),]
            .spacing(6)
            .into()
    } else {
        heading
    };

    let tabs = settings_tab_row(editor_tab_labels().iter().map(|(label, tab)| {
        editor_tab_button(app, i18n.__(label), *tab, app.themes_settings.editor_tab)
    }));

    let header =
        column![settings_modal_header(heading, settings_close_button(cancel)), tabs.wrap(),]
            .spacing(12);

    let mut footer = column![].spacing(8).width(Length::Fill);
    if let Some(error) = app.themes_settings.error.as_deref() {
        footer = footer.push(settings_error_banner(
            app.themes_settings
                .error_translation
                .as_ref()
                .map(|m| m.render(i18n).expect("valid theme feedback template"))
                .unwrap_or_else(|| error.to_string()),
        ));
    }
    let footer = footer.push(actions.wrap());
    let body = editor_tab_content(app, draft, app.themes_settings.editor_tab);
    settings_modal_layout(header, body, Some(footer.into())).width(760).height(720).into()
}

#[cfg(test)]
#[path = "editor_tests.rs"]
mod editor_tests;

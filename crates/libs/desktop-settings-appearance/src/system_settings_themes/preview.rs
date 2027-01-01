use std::path::PathBuf;

use config_ui::VisualQualityMode;
use desktop_assets::assets::{Icon, all_customizable_icon_slots};
use desktop_i18n::I18n;
use desktop_theme::{
    ActiveThemeSkin, GlassStyle, ThemeAssets, ThemeChrome, ThemeDefinition, ThemeIcons,
    current_themes_root, overlay_theme_store, resolve_glass_tokens,
    theme_store_from_home, to_iced_theme,
};
use desktop_ui_controls::glass::{
    GlassElevation, GlassSurfaceConfig, ambient_glow_layer_from_tokens, glass_surface,
    with_vertical_edge_fade,
};
use desktop_ui_controls::system_settings_common::primary_action_btn_style;
use iced::widget::{
    Space, Stack, button, column, container, image, row,
    svg::{self, Svg},
    text,
};
use iced::{Alignment, Background, Border, Color, Element, Font, Length, Padding, Theme};

use super::editor_glass::glass_style_label;
use super::editor_icons::resolve_draft_slot_preview_handle;
use super::state::ThemeEditorDraft;

fn parse_hex_or(value: &str, fallback: Color) -> Color {
    desktop_ui_controls::color_picker::parse_color(value.trim()).unwrap_or(fallback)
}

fn non_empty_opt(value: &str) -> Option<String> {
    let trimmed = value.trim();
    if trimmed.is_empty() { None } else { Some(trimmed.to_string()) }
}

fn definition_from_draft(draft: &ThemeEditorDraft) -> ThemeDefinition {
    ThemeDefinition {
        id: if draft.id.is_empty() { "preview".to_string() } else { draft.id.clone() },
        name: if draft.name.trim().is_empty() { "预览".to_string() } else { draft.name.clone() },
        tagline: non_empty_opt(&draft.tagline),
        palette: super::editor::draft_palette(draft),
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
            input_bg: non_empty_opt(&draft.chrome_input_bg),
            input_border: non_empty_opt(&draft.chrome_input_border),
            input_text: non_empty_opt(&draft.chrome_input_text),
            panel_bg: non_empty_opt(&draft.chrome_panel_bg),
            panel_border: non_empty_opt(&draft.chrome_panel_border),
            button_bg: non_empty_opt(&draft.chrome_button_bg),
            button_text: non_empty_opt(&draft.chrome_button_text),
            radius_px: draft.chrome_radius_px.trim().parse().ok(),
            panel_alpha: draft.chrome_panel_alpha.trim().parse().ok(),
            chat_header_alpha: draft.chrome_chat_header_alpha.trim().parse().ok(),
            chat_body_alpha: draft.chrome_chat_body_alpha.trim().parse().ok(),
            chat_input_alpha: draft.chrome_chat_input_alpha.trim().parse().ok(),
            chat_header_image_fit: non_empty_opt(&draft.chrome_chat_header_image_fit),
            chat_body_image_fit: non_empty_opt(&draft.chrome_chat_body_image_fit),
            chat_input_image_fit: non_empty_opt(&draft.chrome_chat_input_image_fit),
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
            family: draft.icon_family.clone(),
            stroke_style: draft.icon_stroke_style,
            tint_mode: draft.icon_tint_mode,
            overrides: draft.icon_overrides.clone(),
        },
    }
}

fn resolve_preview_asset_handle(
    draft: &ThemeEditorDraft,
    source: Option<&str>,
    relative: Option<&str>,
) -> Option<image::Handle> {
    if let Some(src) = source.filter(|s| !s.trim().is_empty()) {
        let path = PathBuf::from(src);
        if path.is_file() {
            return Some(image::Handle::from_path(path));
        }
    }
    let relative = relative.filter(|s| !s.trim().is_empty())?;
    let path = if draft.builtin_base.is_some() {
        current_themes_root()
            .map(|root| overlay_theme_store(root).theme_asset_path(&draft.id, relative))
    } else {
        theme_store_from_home().map(|store| store.theme_asset_path(&draft.id, relative))
    }?;
    path.is_file().then(|| image::Handle::from_path(path))
}

fn preview_slot_svg(
    draft: &ThemeEditorDraft,
    slot_key: &str,
    fallback: Icon,
    size: f32,
    color: Color,
) -> Svg<'static> {
    let handle = all_customizable_icon_slots()
        .iter()
        .find(|slot| slot.slot_key == slot_key)
        .map(|slot| resolve_draft_slot_preview_handle(draft, slot))
        .unwrap_or_else(|| desktop_assets::assets::get_icon(fallback));
    Svg::new(handle)
        .width(Length::Fixed(size))
        .height(Length::Fixed(size))
        .style(move |_theme: &Theme, _status: svg::Status| svg::Style { color: Some(color) })
}

fn status_chip<Message: Clone + 'static>(
    label: &'static str,
    color: Color,
    text_color: Color,
) -> Element<'static, Message> {
    container(text(label).size(10).color(text_color))
        .padding([3, 8])
        .style(move |_theme: &Theme| iced::widget::container::Style {
            background: Some(Background::Color(color)),
            border: Border { radius: 6.0.into(), width: 0.0, color: Color::TRANSPARENT },
            ..Default::default()
        })
        .into()
}

pub fn theme_preview_panel<Message: Clone + 'static>(
    locale: config_ui::DesktopLocale,
    draft: &ThemeEditorDraft,
) -> Element<'static, Message> {
    let i18n = I18n::new(locale);
    let definition = definition_from_draft(draft);
    let preview_theme = to_iced_theme(&definition).unwrap_or_else(|_| {
        let palette = iced::theme::Palette {
            background: parse_hex_or(&definition.palette.background, Color::from_rgb8(15, 23, 42)),
            text: parse_hex_or(&definition.palette.text, Color::from_rgb8(226, 232, 240)),
            primary: parse_hex_or(&definition.palette.primary, Color::from_rgb8(56, 189, 248)),
            success: parse_hex_or(&definition.palette.success, Color::from_rgb8(34, 197, 94)),
            warning: parse_hex_or(&definition.palette.warning, Color::from_rgb8(245, 158, 11)),
            danger: parse_hex_or(&definition.palette.danger, Color::from_rgb8(239, 68, 68)),
        };
        Theme::custom(definition.name.clone(), palette)
    });

    let preview_skin = ActiveThemeSkin {
        theme_id: definition.id.clone(),
        chrome: definition.chrome.clone(),
        icons: definition.icons.clone(),
        ..ActiveThemeSkin::default()
    };
    let tokens = resolve_glass_tokens(
        &preview_theme,
        Some(&preview_skin),
        VisualQualityMode::Ultra,
        false,
        true,
    );

    let palette = preview_theme.palette();
    let bg = palette.background;
    let fg = tokens.text_primary;
    let muted = tokens.text_muted;
    let accent = palette.primary;
    let success = palette.success;
    let warning = palette.warning;
    let danger = palette.danger;

    let title = if draft.name.trim().is_empty() {
        i18n.__("未命名主题").to_string()
    } else {
        draft.name.clone()
    };

    // 1. Mini topbar with live custom icons and glass material badges
    let style_label = glass_style_label(i18n, tokens.glass_style);
    let blur_badge_text = format!("{}px", tokens.effective_blur_radius_px);
    let topbar_hairline = tokens.hairline;
    let topbar_content = row![
        preview_slot_svg(draft, "nav.home", Icon::Home, 13.0, fg),
        preview_slot_svg(draft, "sidebar.collapse", Icon::LayoutSidebar, 13.0, muted),
        preview_slot_svg(draft, "settings.appearance", Icon::Palette, 13.0, accent),
        text(title).size(12).color(fg).wrapping(text::Wrapping::WordOrGlyph),
        Space::new().width(Length::Fill),
        container(text(style_label).size(10).color(muted)).padding([2, 6]).style(move |_| {
            iced::widget::container::Style {
                background: Some(accent.scale_alpha(0.14).into()),
                border: Border { radius: 5.0.into(), width: 1.0, color: topbar_hairline },
                ..Default::default()
            }
        }),
        container(text(blur_badge_text).size(10).font(Font::MONOSPACE).color(muted))
            .padding([2, 6])
            .style(move |_| iced::widget::container::Style {
                background: Some(fg.scale_alpha(0.06).into()),
                border: Border { radius: 5.0.into(), width: 1.0, color: topbar_hairline },
                ..Default::default()
            }),
    ]
    .spacing(8)
    .align_y(Alignment::Center)
    .width(Length::Fill);

    let topbar = glass_surface(
        topbar_content.into(),
        &tokens,
        GlassSurfaceConfig {
            elevation: GlassElevation::Chrome,
            radius: 0.0,
            show_top_specular: false,
            frosted_bg: None,
            rim_texture: None,
            padding: Padding::from([8, 12]),
        },
    );

    // 2. Mini sidebar with active pill and bottom EdgeFade
    let active_pill_bg = tokens.sidebar_active_pill;
    let hover_pill_bg = tokens.sidebar_hover_pill;
    let sidebar_hairline = tokens.hairline;
    let sidebar_items = column![
        container(
            row![
                preview_slot_svg(draft, "chat.message", Icon::ChatTextFill, 12.0, accent),
                text(i18n.__("工作区")).size(11).color(fg),
            ]
            .spacing(6)
            .align_y(Alignment::Center),
        )
        .padding([6, 8])
        .width(Length::Fill)
        .style(move |_| iced::widget::container::Style {
            background: Some(active_pill_bg.into()),
            border: Border { radius: 8.0.into(), width: 1.0, color: sidebar_hairline },
            ..Default::default()
        }),
        container(
            row![
                preview_slot_svg(draft, "files.folder", Icon::FolderClosed, 12.0, muted),
                text(i18n.__("新会话")).size(11).color(muted),
            ]
            .spacing(6)
            .align_y(Alignment::Center),
        )
        .padding([6, 8])
        .width(Length::Fill)
        .style(move |_| iced::widget::container::Style {
            background: Some(hover_pill_bg.into()),
            border: Border { radius: 8.0.into(), width: 0.0, color: Color::TRANSPARENT },
            ..Default::default()
        }),
        container(
            row![
                preview_slot_svg(draft, "settings.general", Icon::Gear, 12.0, muted),
                text(i18n.__("设置")).size(11).color(muted),
            ]
            .spacing(6)
            .align_y(Alignment::Center),
        )
        .padding([6, 8])
        .width(Length::Fill),
        Space::new().height(Length::Fill),
    ]
    .spacing(6)
    .width(Length::Fill)
    .height(Length::Fill);

    let sidebar_faded = with_vertical_edge_fade(
        sidebar_items.into(),
        tokens.sidebar_bg,
        0.0,
        tokens.sidebar_fade_px.min(36.0),
    );
    let sidebar_bg_handle = resolve_preview_asset_handle(
        draft,
        draft.sidebar_bg_source.as_deref(),
        draft.sidebar_bg_relative.as_deref(),
    );
    let sidebar = container(glass_surface(
        sidebar_faded,
        &tokens,
        GlassSurfaceConfig {
            elevation: GlassElevation::Sidebar,
            radius: 0.0,
            show_top_specular: false,
            frosted_bg: sidebar_bg_handle,
            rim_texture: None,
            padding: Padding::from([10, 8]),
        },
    ))
    .width(Length::Fixed(138.0))
    .height(Length::Fill);

    // 3. Mini chat stream + floating top-lit glass composer with ambient glow
    let user_bubble = container(text(i18n.__("玻璃与光影")).size(11).color(Color::WHITE))
        .padding([6, 10])
        .style(move |_| iced::widget::container::Style {
            background: Some(accent.into()),
            border: Border { radius: 10.0.into(), width: 0.0, color: Color::TRANSPARENT },
            ..Default::default()
        });

    let assistant_card_content = column![
        text(i18n.__("这是一段预览文本，用于检查背景与文字对比。")).size(12).color(fg),
        row![
            button(text(i18n.__("主色按钮")).size(11)).padding([5, 11]).style(move |_, _| {
                primary_action_btn_style(&preview_theme, button::Status::Active)
            }),
            status_chip(i18n.__("成功"), success, bg),
            status_chip(i18n.__("警告"), warning, bg),
            status_chip(i18n.__("危险"), danger, bg),
        ]
        .spacing(6)
        .align_y(Alignment::Center)
        .wrap(),
    ]
    .spacing(8)
    .width(Length::Fill);

    let assistant_card = glass_surface(
        assistant_card_content.into(),
        &tokens,
        GlassSurfaceConfig {
            elevation: GlassElevation::Card,
            radius: tokens.radius_md,
            show_top_specular: tokens.glass_style != GlassStyle::Solid,
            frosted_bg: None,
            rim_texture: None,
            padding: Padding::from([10, 12]),
        },
    );

    let composer_inner = row![
        preview_slot_svg(draft, "composer.attach", Icon::Paperclip, 13.0, muted),
        preview_slot_svg(draft, "composer.model", Icon::Sliders, 13.0, muted),
        text(i18n.__("发送消息")).size(11).color(muted),
        Space::new().width(Length::Fill),
        container(preview_slot_svg(draft, "composer.send", Icon::ArrowUp, 12.0, Color::WHITE))
            .padding(5)
            .style(move |_| iced::widget::container::Style {
                background: Some(accent.into()),
                border: Border { radius: 999.0.into(), width: 0.0, color: Color::TRANSPARENT },
                ..Default::default()
            }),
    ]
    .spacing(8)
    .align_y(Alignment::Center)
    .width(Length::Fill);

    let mut composer_config = GlassSurfaceConfig::for_elevation(&tokens, GlassElevation::Composer);
    composer_config.padding = Padding::from([8, 10]);
    composer_config.rim_texture = resolve_preview_asset_handle(
        draft,
        draft.composer_rim_texture_source.as_deref(),
        draft.composer_rim_texture_relative.as_deref(),
    );
    let composer_surface = glass_surface(composer_inner.into(), &tokens, composer_config);

    let glow_layer = container(ambient_glow_layer_from_tokens(&tokens, accent, 0.25))
        .width(Length::Fill)
        .height(Length::Fixed(72.0));

    let composer_with_glow = Stack::new().push(glow_layer).push(
        container(composer_surface)
            .padding(Padding { top: 20.0, right: 0.0, bottom: 0.0, left: 0.0 })
            .width(Length::Fill),
    );

    let chat_area = container(
        column![
            row![Space::new().width(Length::Fill), user_bubble].width(Length::Fill),
            assistant_card,
            Space::new().height(Length::Fill),
            composer_with_glow,
        ]
        .spacing(10)
        .width(Length::Fill)
        .height(Length::Fill),
    )
    .padding(12)
    .width(Length::Fill)
    .height(Length::Fill);

    let canvas_bg = tokens.canvas_bg;
    let frame_border = tokens.hairline;
    let workspace =
        column![topbar, row![sidebar, chat_area].width(Length::Fill).height(Length::Fixed(248.0)),]
            .width(Length::Fill);

    container(workspace)
        .width(Length::Fill)
        .clip(true)
        .style(move |_theme: &Theme| iced::widget::container::Style {
            background: Some(Background::Color(canvas_bg)),
            border: Border { radius: 12.0.into(), width: 1.0, color: frame_border },
            shadow: tokens.shadow_card,
            ..Default::default()
        })
        .into()
}

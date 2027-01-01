mod cards;
mod preview;

use std::collections::BTreeMap;

use cards::gallery_cards;

use super::state::ThemeGalleryBadge;
use super::{View, messages::ThemesMessage};
use crate::headings::{settings_hover_help_label, settings_page_heading_with_help};
use config_ui::{AppColorScheme, VisualQualityMode};
use desktop_assets::assets::Icon;
use desktop_i18n::I18n;
use desktop_theme::{
    SHIJU_THEME_ID, ThemePaletteHex, ThemeStore, builtin_overlay_exists,
    bundled_preset_is_modified, current_themes_root, is_bundled_preset_id, palette_for_mode,
    resolve_glass_tokens, theme_store_from_home,
};
use desktop_ui_controls::system_settings_common::{
    icon_btn, primary_action_btn_style, rounded_action_btn_style, settings_error_banner,
    settings_muted_text_style,
};
use iced::theme::Palette;
use iced::widget::{Space, button, column, container, grid, row, text};
use iced::{Alignment, Color, Element, Length, Shadow, Theme, Vector};

pub const GALLERY_PAGE_SIZE: usize = 12;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ThemeGallerySource {
    Builtin,
    Preset,
    Custom,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ThemeGalleryEntry {
    pub id: String,
    pub name: String,
    pub tagline: Option<String>,
    pub source: ThemeGallerySource,
    pub palette: ThemePaletteHex,
    pub cover_path: Option<String>,
    pub modified: bool,
}

pub fn gallery_page_count(total_entries: usize) -> usize {
    total_entries.div_ceil(GALLERY_PAGE_SIZE).max(1)
}

pub fn clamp_gallery_page(page_index: usize, total_entries: usize) -> usize {
    let max_page = gallery_page_count(total_entries).saturating_sub(1);
    page_index.min(max_page)
}

pub fn gallery_page_range(total_entries: usize, page_index: usize) -> (usize, usize) {
    let page = clamp_gallery_page(page_index, total_entries);
    let start = page.saturating_mul(GALLERY_PAGE_SIZE);
    let end = (start + GALLERY_PAGE_SIZE).min(total_entries);
    (start, end)
}

pub fn palette_hex_from_theme(theme: &Theme) -> ThemePaletteHex {
    let palette = theme.palette();
    ThemePaletteHex {
        background: color_to_hex(palette.background),
        text: color_to_hex(palette.text),
        primary: color_to_hex(palette.primary),
        success: color_to_hex(palette.success),
        warning: color_to_hex(palette.warning),
        danger: color_to_hex(palette.danger),
    }
}

pub(super) fn color_to_hex(color: Color) -> String {
    let [r, g, b, a] = color.into_rgba8();
    if a == 255 {
        format!("#{r:02x}{g:02x}{b:02x}")
    } else {
        format!("#{r:02x}{g:02x}{b:02x}{a:02x}")
    }
}

fn parse_hex_color(value: &str) -> Color {
    desktop_ui_controls::color_picker::parse_color(value)
        .unwrap_or(Color::from_rgb8(0x88, 0x88, 0x88))
}

fn cover_path_for(store: &ThemeStore, id: &str, relative: Option<&str>) -> Option<String> {
    let relative = relative?;
    let path = store.theme_asset_path(id, relative);
    path.is_file().then(|| path.to_string_lossy().into_owned())
}

fn badge_from_definition(definition: &desktop_theme::ThemeDefinition) -> ThemeGalleryBadge {
    ThemeGalleryBadge {
        glass_style: definition.chrome.glass_style.unwrap_or_default(),
        has_custom_icons: !definition.icons.is_empty(),
    }
}

pub fn collect_gallery_badges(store: Option<&ThemeStore>) -> BTreeMap<String, ThemeGalleryBadge> {
    let mut badges = BTreeMap::new();
    let root = current_themes_root();
    for theme in Theme::ALL.iter() {
        let name = theme.to_string();
        let badge = root
            .as_ref()
            .and_then(|root| desktop_theme::load_builtin_overlay(root, &name).ok().flatten())
            .as_ref()
            .map_or_else(ThemeGalleryBadge::default, badge_from_definition);
        badges.insert(name, badge);
    }
    if let Some(store) = store
        && let Ok(listed) = store.list()
    {
        for definition in listed {
            let badge = badge_from_definition(&definition);
            badges.insert(definition.id, badge);
        }
    }
    badges
}

pub fn build_gallery_entries(store: Option<&ThemeStore>) -> Result<Vec<ThemeGalleryEntry>, String> {
    let themes_root = current_themes_root();
    let mut entries = Vec::with_capacity(Theme::ALL.len());
    for theme in Theme::ALL.iter() {
        let name = theme.to_string();
        let modified = themes_root.as_ref().is_some_and(|root| builtin_overlay_exists(root, &name));
        let palette = if modified {
            if let Some(root) = themes_root.as_ref() {
                match desktop_theme::load_builtin_overlay(root, &name) {
                    Ok(Some(definition)) => definition.palette,
                    _ => palette_hex_from_theme(theme),
                }
            } else {
                palette_hex_from_theme(theme)
            }
        } else {
            palette_hex_from_theme(theme)
        };
        entries.push(ThemeGalleryEntry {
            id: name.clone(),
            name,
            tagline: None,
            source: ThemeGallerySource::Builtin,
            palette,
            cover_path: None,
            modified,
        });
    }

    if let Some(store) = store {
        let listed = store.list().map_err(|err| err.to_string())?;
        let mut presets = Vec::new();
        let mut customs = Vec::new();
        for definition in listed {
            let cover_path =
                cover_path_for(store, &definition.id, definition.assets.cover.as_deref());
            let source = if is_bundled_preset_id(&definition.id) {
                ThemeGallerySource::Preset
            } else {
                ThemeGallerySource::Custom
            };
            let modified = source == ThemeGallerySource::Preset
                && themes_root.as_ref().is_some_and(|root| {
                    bundled_preset_is_modified(root, &definition.id).unwrap_or(false)
                });
            let entry = ThemeGalleryEntry {
                id: definition.id,
                name: definition.name,
                tagline: definition.tagline,
                source,
                palette: definition.palette,
                cover_path,
                modified,
            };
            match entry.source {
                ThemeGallerySource::Preset if entry.id == SHIJU_THEME_ID => {
                    entries.insert(0, entry);
                }
                ThemeGallerySource::Preset => presets.push(entry),
                ThemeGallerySource::Custom => customs.push(entry),
                ThemeGallerySource::Builtin => unreachable!("store themes are never Builtin"),
            }
        }
        entries.extend(presets);
        entries.extend(customs);
    }

    Ok(entries)
}

fn entry_is_active<Message: Clone + 'static>(
    app: &View<'_, Message>,
    entry: &ThemeGalleryEntry,
) -> bool {
    match entry.source {
        ThemeGallerySource::Builtin => {
            app.active_custom_theme_id.is_none() && app.app_theme.to_string() == entry.id
        }
        ThemeGallerySource::Preset | ThemeGallerySource::Custom => {
            app.active_custom_theme_id.as_deref() == Some(entry.id.as_str())
        }
    }
}

pub(super) fn gallery_card_count(entries: &[ThemeGalleryEntry]) -> usize {
    gallery_cards(entries).len()
}

pub(super) fn reveal_theme(state: &mut super::state::ThemesSettingsState, key: &str) {
    if let Some(index) = gallery_cards(&state.entries)
        .iter()
        .position(|card| card.light.matches_key(key) || card.dark.matches_key(key))
    {
        state.page_index = index / GALLERY_PAGE_SIZE;
    }
}

fn highlight(theme: &Theme) -> Color {
    let palette = theme.palette();
    if palette.primary.relative_contrast(palette.background) >= 3.0 {
        palette.primary
    } else {
        palette.text
    }
}

fn card_style(theme: &Theme, status: button::Status, selected: bool) -> button::Style {
    let mut style = rounded_action_btn_style(theme, status);
    let palette = theme.palette();
    let accent = highlight(theme);
    let tokens = resolve_glass_tokens(theme, None, VisualQualityMode::Balanced, false, false);
    style.border.radius = 14.0.into();
    style.text_color = palette.text;
    if selected {
        style.border.width = 2.0;
        style.border.color = accent;
        style.background = Some(accent.scale_alpha(0.10).into());
        style.shadow = Shadow {
            color: accent.scale_alpha(if tokens.is_dark { 0.24 } else { 0.16 }),
            offset: Vector::new(0.0, 4.0),
            blur_radius: 14.0,
        };
    } else if status == button::Status::Active {
        style.border.width = 1.0;
        style.border.color = tokens.hairline;
        style.background = Some(tokens.glass_card_bottom.scale_alpha(0.86).into());
        style.shadow = tokens.shadow_card;
    } else {
        style.border.width = 1.0;
        style.border.color = accent.scale_alpha(0.68);
        style.background = Some(tokens.glass_card_top.scale_alpha(0.92).into());
        style.shadow = Shadow {
            color: Color::BLACK.scale_alpha(if tokens.is_dark { 0.26 } else { 0.10 }),
            offset: Vector::new(0.0, 6.0),
            blur_radius: 16.0,
        };
    }
    style
}

fn scheme_picker<'a, Message: Clone + 'static>(
    app: &View<'a, Message>,
    light: Palette,
    dark: Palette,
) -> Element<'a, Message> {
    let i18n = I18n::new(app.desktop_locale);
    let choices = [
        (AppColorScheme::System, i18n.__("跟随系统")),
        (AppColorScheme::Light, i18n.__("浅色")),
        (AppColorScheme::Dark, i18n.__("深色")),
    ];
    let cards = choices.into_iter().map(|(scheme, label)| {
        let selected = scheme == app.color_scheme;
        let content = column![
            preview::scheme(light, dark, scheme),
            text(label).size(13).style(move |theme| {
                if selected { text::Style::default() } else { settings_muted_text_style(theme) }
            }),
        ]
        .align_x(Alignment::Center)
        .spacing(8);
        button(content)
            .width(Length::Fill)
            .padding(9)
            .style(move |theme, status| card_style(theme, status, selected))
            .on_press_maybe((!selected).then(|| (app.map)(ThemesMessage::SelectScheme(scheme))))
            .into()
    });
    column![
        text(i18n.__("外观模式")).size(17),
        grid(cards).columns(3).spacing(10).height(Length::Shrink)
    ]
    .spacing(12)
    .into()
}

fn gallery_toolbar<'a, Message: Clone + 'static>(app: &View<'a, Message>) -> Element<'a, Message> {
    let i18n = I18n::new(app.desktop_locale);
    let map = app.map;
    let title = i18n.__("主题画廊");
    let help = [
        i18n.__("点击卡片切换主题。左右色球分别预览浅色和深色，更多操作在卡片右下角。"),
        i18n.__("所有主题均可导出；预设主题可编辑并恢复默认、不可删除，自定义主题可编辑或删除。"),
        i18n.__("内置主题的编辑保存为本地覆盖，可恢复默认。"),
    ]
    .join("\n");
    let heading =
        settings_hover_help_label(app.help, i18n, app.app_theme, title, text(title).size(17), help);
    let actions = row![
        icon_btn(Icon::ArrowClockwise, i18n.__("刷新"), Some(map(ThemesMessage::Refresh))),
        button(text(i18n.__("新建主题")).size(12))
            .padding([6, 11])
            .on_press(map(ThemesMessage::NewThemeRequested))
            .style(primary_action_btn_style),
        button(text(i18n.__("导入主题包")).size(12))
            .padding([6, 11])
            .on_press(map(ThemesMessage::ImportPack))
            .style(rounded_action_btn_style),
    ]
    .spacing(7)
    .align_y(Alignment::Center)
    .wrap();
    container(
        row![heading, Space::new().width(Length::Fill), actions]
            .spacing(6)
            .align_y(Alignment::Center),
    )
    .padding(iced::padding::top(12))
    .into()
}

fn pagination_controls<Message: Clone + 'static>(
    app: &View<'_, Message>,
    total: usize,
) -> Element<'static, Message> {
    let map = app.map;
    let i18n = I18n::new(app.desktop_locale);
    let page_count = gallery_page_count(total);
    let page = clamp_gallery_page(app.themes_settings.page_index, total);
    let can_prev = page > 0;
    let can_next = page + 1 < page_count;

    row![
        button(text(i18n.__("上一页")).size(12))
            .padding([8, 14])
            .on_press_maybe(can_prev.then_some(map(ThemesMessage::GalleryPrevPage)))
            .style(rounded_action_btn_style),
        text(
            desktop_i18n::__!(i18n, "第 %u / %u 页", page + 1, page_count)
                .expect("valid gallery page template")
        )
        .size(12)
        .style(settings_muted_text_style),
        button(text(i18n.__("下一页")).size(12))
            .padding([8, 14])
            .on_press_maybe(can_next.then_some(map(ThemesMessage::GalleryNextPage)))
            .style(rounded_action_btn_style),
    ]
    .spacing(12)
    .align_y(Alignment::Center)
    .into()
}

pub fn view<'a, Message: Clone + 'static>(app: &View<'a, Message>) -> Element<'a, Message> {
    view_with_heading(app, true)
}

pub fn embedded_view<'a, Message: Clone + 'static>(
    app: &View<'a, Message>,
) -> Element<'a, Message> {
    view_with_heading(app, false)
}

fn view_with_heading<'a, Message: Clone + 'static>(
    app: &View<'a, Message>,
    show_heading: bool,
) -> Element<'a, Message> {
    let i18n = I18n::new(app.desktop_locale);
    let cards = gallery_cards(&app.themes_settings.entries);
    let total = cards.len();
    let (start, end) = gallery_page_range(total, app.themes_settings.page_index);
    let (light, dark) =
        cards.iter().find(|card| card.active(app)).map(|card| card.palettes()).unwrap_or_else(
            || {
                let palette = app.app_theme.palette();
                (palette_for_mode(palette, false), palette_for_mode(palette, true))
            },
        );
    let cards_grid: Element<'a, Message> = if total == 0 {
        container(
            text(i18n.__("暂无主题，点击刷新或新建主题。"))
                .size(13)
                .style(settings_muted_text_style),
        )
        .padding([12, 4])
        .width(Length::Fill)
        .into()
    } else {
        grid(cards[start..end].iter().map(|card| card.view(app)))
            .fluid(320)
            .spacing(10)
            .height(Length::Shrink)
            .into()
    };
    let mut body = column![];
    if show_heading {
        body = body.push(settings_page_heading_with_help(
            app.help,
            i18n,
            app.app_theme,
            i18n.__("主题"),
            i18n.__("浏览内置、预设与自定义主题，应用或管理本地主题包。"),
        ));
    }
    body = body.push(scheme_picker(app, light, dark)).push(gallery_toolbar(app));

    if app.themes_settings.mode == super::state::ThemesSettingsMode::List
        && let Some(error) = app.themes_settings.error.as_deref()
    {
        body = body.push(settings_error_banner(
            app.themes_settings
                .error_translation
                .as_ref()
                .map(|m| m.render(i18n).expect("valid theme feedback template"))
                .unwrap_or_else(|| error.to_string()),
        ));
    }

    body = body.push(cards_grid);
    if total > GALLERY_PAGE_SIZE {
        body = body.push(container(pagination_controls(app, total)).center_x(Length::Fill));
    }

    body.spacing(12).into()
}

pub fn refresh_gallery_state(state: &mut super::state::ThemesSettingsState) {
    let store = theme_store_from_home();
    match build_gallery_entries(store.as_ref()) {
        Ok(entries) => {
            let total = gallery_cards(&entries).len();
            state.entries = entries;
            state.entry_badges = collect_gallery_badges(store.as_ref());
            state.page_index = clamp_gallery_page(state.page_index, total);
            state.error = None;
            state.error_translation = None;
        }
        Err(error) => {
            state.error = Some(error);
            state.error_translation = None;
        }
    }
}

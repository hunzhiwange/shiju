use crate::headings::{settings_group_heading_with_help,settings_page_heading_with_help};

use desktop_ui_controls::system_settings_common::{
    danger_action_btn_style, primary_action_btn_style, rounded_action_btn_style,
    settings_error_banner,  settings_muted_text_style,
     settings_panel_style, settings_value_badge,
};
use super::messages::{ThemesMessage};
use desktop_theme::{
    SHIJU_THEME_ID, ThemePaletteHex, ThemeStore, builtin_overlay_exists, bundled_preset_is_modified,
    current_themes_root, is_bundled_preset_id, theme_store_from_home,
};
use super::View;
use iced::widget::image::Handle as ImageHandle;
use iced::widget::{Image, button, column, container, grid, row, text};
use iced::{Alignment, Background, Border, Color, ContentFit, Element, Length, Theme};

pub const GALLERY_PAGE_SIZE: usize = 6;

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

fn color_to_hex(color: Color) -> String {
    format!(
        "#{:02x}{:02x}{:02x}",
        (color.r * 255.0).round() as u8,
        (color.g * 255.0).round() as u8,
        (color.b * 255.0).round() as u8,
    )
}

fn parse_hex_color(value: &str) -> Color {
    if value.len() == 7 && value.as_bytes()[0] == b'#'
        && let (Ok(r), Ok(g), Ok(b)) = (
            u8::from_str_radix(&value[1..3], 16),
            u8::from_str_radix(&value[3..5], 16),
            u8::from_str_radix(&value[5..7], 16),
        ) {
            return Color::from_rgb8(r, g, b);
        }
    Color::from_rgb8(0x88, 0x88, 0x88)
}

fn cover_path_for(store: &ThemeStore, id: &str, relative: Option<&str>) -> Option<String> {
    let relative = relative?;
    let path = store.theme_asset_path(id, relative);
    path.is_file().then(|| path.to_string_lossy().into_owned())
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

fn entry_is_active<Message: Clone + 'static>(app: &View<'_, Message>, entry: &ThemeGalleryEntry) -> bool {
    match entry.source {
        ThemeGallerySource::Builtin => {
            app.active_custom_theme_id.is_none() && app.app_theme.to_string() == entry.id
        }
        ThemeGallerySource::Preset | ThemeGallerySource::Custom => {
            app.active_custom_theme_id.as_deref() == Some(entry.id.as_str())
        }
    }
}

fn palette_swatch_row<Message: Clone + 'static>(
    locale: config_ui::DesktopLocale,
    palette: &ThemePaletteHex,
) -> Element<'static, Message> {
    let swatches = [
        ("背景", &palette.background),
        ("文本", &palette.text),
        ("主色", &palette.primary),
        ("成功", &palette.success),
        ("警告", &palette.warning),
        ("危险", &palette.danger),
    ];
    row(swatches
        .into_iter()
        .map(|(label, hex)| {
            let color = parse_hex_color(hex);
            container(
                column![
                    container(text(" ").size(1))
                        .width(Length::Fixed(22.0))
                        .height(Length::Fixed(14.0))
                        .style(move |_theme: &Theme| iced::widget::container::Style {
                            background: Some(Background::Color(color)),
                            border: Border {
                                radius: 3.0.into(),
                                width: 1.0,
                                color: Color::from_rgba8(15, 23, 42, 0.18),
                            },
                            ..Default::default()
                        }),
                    text(desktop_i18n::I18n::new(locale).__(label))
                        .size(8)
                        .style(settings_muted_text_style),
                ]
                .spacing(3)
                .align_x(Alignment::Center),
            )
            .into()
        })
        .collect::<Vec<_>>())
    .spacing(6)
    .wrap()
    .into()
}

fn cover_thumbnail<Message: Clone + 'static>(path: &str) -> Element<'static, Message> {
    let handle = ImageHandle::from_path(std::path::PathBuf::from(path));
    container(
        Image::new(handle).content_fit(ContentFit::Cover).width(Length::Fill).height(Length::Fill),
    )
    .width(Length::Fill)
    .height(Length::Fixed(72.0))
    .style(|_theme: &Theme| iced::widget::container::Style {
        background: Some(Background::Color(Color::from_rgb8(15, 23, 42))),
        border: Border {
            radius: 10.0.into(),
            width: 1.0,
            color: Color::from_rgba8(148, 163, 184, 0.35),
        },
        ..Default::default()
    })
    .into()
}

fn gallery_card_style(theme: &Theme) -> iced::widget::container::Style {
    let mut style = settings_panel_style(theme);
    style.border.radius = 14.0.into();
    style
}

fn gallery_card<'a, Message: Clone + 'static>(app: &View<'a, Message>, entry: &'a ThemeGalleryEntry) -> Element<'a, Message> {
    let map = app.map;
    let is_active = entry_is_active(app, entry);
    let i18n = desktop_i18n::I18n::new(app.desktop_locale);
    let source_label = match entry.source {
        ThemeGallerySource::Builtin => i18n.__("内置"),
        ThemeGallerySource::Preset => i18n.__("预设"),
        ThemeGallerySource::Custom => i18n.__("自定义"),
    };

    let mut badges = row![settings_value_badge(source_label)].spacing(6);
    if entry.modified {
        badges = badges.push(settings_value_badge(i18n.__("已修改")));
    }
    if is_active {
        badges = badges.push(settings_value_badge(i18n.__("当前应用")));
    }

    let mut header =
        column![text(entry.name.as_str()).size(14).wrapping(text::Wrapping::WordOrGlyph)]
            .spacing(6)
            .width(Length::Fill);
    if let Some(tagline) = entry.tagline.as_deref() {
        header = header.push(
            text(tagline)
                .size(12)
                .wrapping(text::Wrapping::WordOrGlyph)
                .style(settings_muted_text_style),
        );
    }
    let header = header.push(badges.wrap());

    let apply_msg = match entry.source {
        ThemeGallerySource::Builtin => map(
            ThemesMessage::ApplyBuiltin(entry.id.clone()),
        ),
        ThemeGallerySource::Preset | ThemeGallerySource::Custom => {
            map(ThemesMessage::ApplyCustom(entry.id.clone()))
        }
    };

    let mut actions = row![
        button(
            text(if is_active {
                desktop_i18n::I18n::new(app.desktop_locale).__("已应用")
            } else {
                desktop_i18n::I18n::new(app.desktop_locale).__("应用")
            })
            .size(11)
        )
        .padding([6, 10])
        .on_press_maybe(if is_active { None } else { Some(apply_msg) })
        .style(rounded_action_btn_style),
    ]
    .spacing(6);

    actions = actions.push(
        button(text(desktop_i18n::I18n::new(app.desktop_locale).__("导出")).size(11))
            .padding([6, 10])
            .on_press(map(ThemesMessage::ExportPack(
                entry.id.clone(),
            )))
            .style(rounded_action_btn_style),
    );

    actions = actions.push(
        button(text(i18n.__("复制")).size(11))
            .padding([6, 10])
            .on_press(map(ThemesMessage::Duplicate {
                id: entry.id.clone(),
                source: entry.source,
                name: desktop_i18n::__!(i18n, "%s 副本", entry.name.clone())
                    .expect("valid theme copy template"),
            }))
            .style(rounded_action_btn_style),
    );

    match entry.source {
        ThemeGallerySource::Builtin => {
            let edit_name = entry.id.clone();
            actions = actions.push(
                button(text(desktop_i18n::I18n::new(app.desktop_locale).__("编辑")).size(11))
                    .padding([6, 10])
                    .on_press(map(
                        ThemesMessage::EditBuiltin(edit_name),
                    ))
                    .style(rounded_action_btn_style),
            );
            if entry.modified {
                let restore_name = entry.id.clone();
                actions = actions.push(
                    button(
                        text(desktop_i18n::I18n::new(app.desktop_locale).__("恢复默认"))
                            .size(11),
                    )
                    .padding([6, 10])
                    .on_press(map(
                        ThemesMessage::RestoreBuiltinDefault(restore_name),
                    ))
                    .style(danger_action_btn_style),
                );
            }
        }
        ThemeGallerySource::Preset => {
            let edit_id = entry.id.clone();
            actions = actions.push(
                button(text(desktop_i18n::I18n::new(app.desktop_locale).__("编辑")).size(11))
                    .padding([6, 10])
                    .on_press(map(
                        ThemesMessage::EditCustom(edit_id),
                    ))
                    .style(rounded_action_btn_style),
            );
            if entry.modified {
                let restore_id = entry.id.clone();
                actions = actions.push(
                    button(
                        text(desktop_i18n::I18n::new(app.desktop_locale).__("恢复默认"))
                            .size(11),
                    )
                    .padding([6, 10])
                    .on_press(map(
                        ThemesMessage::RestorePresetDefault(restore_id),
                    ))
                    .style(danger_action_btn_style),
                );
            }
        }
        ThemeGallerySource::Custom => {
            let edit_id = entry.id.clone();
            let delete_id = entry.id.clone();
            actions = actions.push(
                button(text(desktop_i18n::I18n::new(app.desktop_locale).__("编辑")).size(11))
                    .padding([6, 10])
                    .on_press(map(
                        ThemesMessage::EditCustom(edit_id),
                    ))
                    .style(rounded_action_btn_style),
            );
            actions = actions.push(
                button(text(desktop_i18n::I18n::new(app.desktop_locale).__("删除")).size(11))
                    .padding([6, 10])
                    .on_press(map(
                        ThemesMessage::DeleteCustom(delete_id),
                    ))
                    .style(danger_action_btn_style),
            );
        }
    }

    let mut body = column![header].spacing(10).width(Length::Fill);
    if let Some(cover_path) = entry.cover_path.as_deref() {
        body = body.push(cover_thumbnail(cover_path));
    }
    body = body.push(palette_swatch_row(app.desktop_locale, &entry.palette));
    body = body.push(actions.wrap());

    container(body).padding([14, 14]).width(Length::Fill).style(gallery_card_style).into()
}

fn pagination_controls<Message: Clone + 'static>(app: &View<'_, Message>) -> Element<'static, Message> {
    let map = app.map;
    let total = app.themes_settings.entries.len();
    let page_count = gallery_page_count(total);
    let page = clamp_gallery_page(app.themes_settings.page_index, total);
    let can_prev = page > 0;
    let can_next = page + 1 < page_count;

    row![
        button(text(desktop_i18n::I18n::new(app.desktop_locale).__("上一页")).size(12))
            .padding([8, 14])
            .on_press_maybe(can_prev.then_some(map(
                ThemesMessage::GalleryPrevPage,
            )))
            .style(rounded_action_btn_style),
        text(
            desktop_i18n::__!(
                desktop_i18n::I18n::new(app.desktop_locale),
                "第 %u / %u 页",
                page + 1,
                page_count
            )
            .expect("valid gallery page template")
        )
        .size(12)
        .style(settings_muted_text_style),
        button(text(desktop_i18n::I18n::new(app.desktop_locale).__("下一页")).size(12))
            .padding([8, 14])
            .on_press_maybe(can_next.then_some(map(
                ThemesMessage::GalleryNextPage,
            )))
            .style(rounded_action_btn_style),
    ]
    .spacing(12)
    .align_y(Alignment::Center)
    .into()
}

pub fn view<'a, Message: Clone + 'static>(app: &View<'a, Message>) -> Element<'a, Message> {
    view_with_heading(app, true)
}

pub fn embedded_view<'a, Message: Clone + 'static>(app: &View<'a, Message>) -> Element<'a, Message> {
    view_with_heading(app, false)
}

fn view_with_heading<'a, Message: Clone + 'static>(
    app: &View<'a, Message>,
    show_heading: bool,
) -> Element<'a, Message> {
    let map = app.map;
    let i18n = desktop_i18n::I18n::new(app.desktop_locale);
    let total = app.themes_settings.entries.len();
    let page = clamp_gallery_page(app.themes_settings.page_index, total);
    let (start, end) = gallery_page_range(total, page);

    let cards_grid: Element<'_, Message> = if total == 0 {
        container(
            text(
                desktop_i18n::I18n::new(app.desktop_locale)
                    .__("暂无主题，点击刷新或新建主题。"),
            )
            .size(13)
            .style(settings_muted_text_style),
        )
        .padding([12, 4])
        .width(Length::Fill)
        .into()
    } else {
        grid(app.themes_settings.entries[start..end].iter().map(|entry| gallery_card(app, entry)))
            .fluid(320)
            .spacing(12)
            .height(Length::Shrink)
            .into()
    };

    let toolbar = row![
        button(text(desktop_i18n::I18n::new(app.desktop_locale).__("刷新")).size(12))
            .padding([8, 14])
            .on_press(map(ThemesMessage::Refresh))
            .style(rounded_action_btn_style),
        button(text(desktop_i18n::I18n::new(app.desktop_locale).__("新建主题")).size(12))
            .padding([8, 14])
            .on_press(map(ThemesMessage::NewThemeRequested,))
            .style(primary_action_btn_style),
        button(text(desktop_i18n::I18n::new(app.desktop_locale).__("导入主题包")).size(12))
            .padding([8, 14])
            .on_press(map(ThemesMessage::ImportPack,))
            .style(rounded_action_btn_style),
    ]
    .spacing(8)
    .align_y(Alignment::Center)
    .wrap();

    let mut body = column![].spacing(12);
    if show_heading {
        body = body.push(settings_page_heading_with_help(app.help,
            i18n,
            app.app_theme,
            i18n.__("主题"),
            i18n.__("浏览内置、预设与自定义主题，应用或管理本地主题包。"),
        ));
    }
    body = body.push(settings_group_heading_with_help(app.help,
            i18n,
            app.app_theme,
            i18n.__("主题画廊"),
            format!(
                "{}\n{}",
                i18n.__(
                    "所有主题均可导出；预设主题可编辑并恢复默认、不可删除，自定义主题可编辑或删除。"
                ),
                i18n.__("内置主题的编辑保存为本地覆盖，可恢复默认。"),
            ),
        ))
        .push(toolbar);

    if app.themes_settings.mode == super::state::ThemesSettingsMode::List
        && let Some(error) = app.themes_settings.error.as_deref()
    {
        body = body.push(settings_error_banner(
            app.themes_settings
                .error_translation
                .as_ref()
                .map(|m| {
                    m.render(desktop_i18n::I18n::new(app.desktop_locale))
                        .expect("valid theme feedback template")
                })
                .unwrap_or_else(|| error.to_string()),
        ));
    }

    body = body.push(cards_grid).push(pagination_controls(app));

    body.spacing(12).into()
}

pub fn refresh_gallery_state(state: &mut super::state::ThemesSettingsState) {
    let store = theme_store_from_home();
    match build_gallery_entries(store.as_ref()) {
        Ok(entries) => {
            let total = entries.len();
            state.entries = entries;
            state.page_index =
                clamp_gallery_page(state.page_index, total);
            state.error = None;
            state.error_translation = None;
        }
        Err(error) => {
            state.error = Some(error);
            state.error_translation = None;
        }
    }
}

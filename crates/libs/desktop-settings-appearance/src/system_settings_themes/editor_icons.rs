use std::fmt;

use desktop_assets::assets::{
    IconSlotDescriptor, all_customizable_icon_slots, canonical_named_icon_family, get_icon,
    get_named_icon_svg, named_icon_catalog, named_icon_family_label, resolve_family_icon_handle,
};
use desktop_i18n::I18n;
use desktop_theme::{
    IconStrokeStyle, IconTintMode, ThemeIconSource, current_themes_root, overlay_theme_store,
    theme_store_from_home,
};
use desktop_ui_controls::system_settings_common::{
    primary_action_btn_style, rounded_action_btn_style, settings_error_banner, settings_group_card,
    settings_group_heading, settings_muted_text_style, settings_select, settings_text_input,
};
use iced::widget::scrollable::{Direction, Scrollbar};
use iced::widget::{
    Space, button, column, container, grid, row, scrollable,
    svg::{self, Svg},
    text, tooltip,
};
use iced::{Alignment, Border, Color, Element, Font, Length, Theme};

use super::View;
use super::editor::{field_row_with_help, theme_form_group};
use super::messages::ThemesMessage;
use super::state::ThemeEditorDraft;

pub const ICON_PICKER_PAGE_SIZE: usize = 36;

const PREFERRED_PICKER_FAMILIES: &[&str] = &["feather", "bootstrap", "app", "file-types"];

const SLOT_CATEGORIES: &[(&str, &str)] = &[
    ("navigation", "首页"),
    ("sidebar", "工作区"),
    ("chat", "对话"),
    ("composer", "输入"),
    ("files", "文件"),
    ("settings", "设置"),
    ("actions", "操作"),
];

pub fn available_icon_picker_families() -> Vec<String> {
    let catalog = named_icon_catalog();
    let mut families = Vec::new();
    for &preferred in PREFERRED_PICKER_FAMILIES {
        if catalog.iter().any(|entry| entry.family == preferred) {
            families.push(preferred.to_string());
        }
    }
    for entry in catalog {
        if !families.iter().any(|existing| existing == &entry.family) {
            families.push(entry.family.clone());
        }
    }
    if families.is_empty() {
        families.push("feather".to_string());
    }
    families
}

pub fn filtered_named_icons(family: &str, query: &str) -> Vec<&'static str> {
    let canonical = canonical_named_icon_family(family).unwrap_or_else(|| "feather".to_string());
    let Some(entry) = named_icon_catalog().iter().find(|item| item.family == canonical) else {
        return Vec::new();
    };
    let tokens: Vec<String> = query
        .split_whitespace()
        .map(|part| part.trim().to_ascii_lowercase())
        .filter(|part| !part.is_empty())
        .collect();
    if tokens.is_empty() {
        return entry.icons.iter().map(String::as_str).collect();
    }
    entry
        .icons
        .iter()
        .map(String::as_str)
        .filter(|name| {
            let lower = name.to_ascii_lowercase();
            tokens.iter().all(|token| lower.contains(token))
        })
        .collect()
}

pub fn icon_picker_page_count(total: usize) -> usize {
    total.div_ceil(ICON_PICKER_PAGE_SIZE).max(1)
}

pub fn clamp_icon_picker_page(page: usize, total: usize) -> usize {
    page.min(icon_picker_page_count(total).saturating_sub(1))
}

pub fn icon_picker_page_slice<'a>(items: &'a [&'static str], page: usize) -> &'a [&'static str] {
    let clamped = clamp_icon_picker_page(page, items.len());
    let start = clamped.saturating_mul(ICON_PICKER_PAGE_SIZE);
    let end = (start + ICON_PICKER_PAGE_SIZE).min(items.len());
    &items[start..end]
}

fn read_validated_svg_handle(path: &std::path::Path) -> Option<svg::Handle> {
    #[cfg(target_arch = "wasm32")]
    {
        let _ = path;
        None
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        use desktop_assets::assets::validate_custom_svg_bytes;

        let bytes = std::fs::read(path).ok()?;
        validate_custom_svg_bytes(&bytes).ok()?;
        Some(svg::Handle::from_memory(bytes))
    }
}

pub fn resolve_draft_slot_preview_handle(
    draft: &ThemeEditorDraft,
    slot: &IconSlotDescriptor,
) -> svg::Handle {
    if let Some(source_path) = draft.icon_override_sources.get(slot.slot_key)
        && let Some(handle) = read_validated_svg_handle(source_path)
    {
        return handle;
    }

    if let Some(override_source) = draft.icon_overrides.get(slot.slot_key) {
        match override_source {
            ThemeIconSource::Named { family, name } => {
                if let Some(handle) = get_named_icon_svg(family, name) {
                    return handle;
                }
            }
            ThemeIconSource::Asset { path } => {
                let resolved_path = if draft.builtin_base.is_some() {
                    current_themes_root().and_then(|root| {
                        overlay_theme_store(root).theme_icon_asset_path(&draft.id, path)
                    })
                } else {
                    theme_store_from_home()
                        .and_then(|store| store.theme_icon_asset_path(&draft.id, path))
                };
                if let Some(asset_path) = resolved_path
                    && let Some(handle) = read_validated_svg_handle(&asset_path)
                {
                    return handle;
                }
            }
        }
    }

    if let Some(family) = draft.icon_family.as_deref()
        && let Some(handle) = resolve_family_icon_handle(family, slot.icon)
    {
        return handle;
    }

    get_icon(slot.icon)
}

#[derive(Clone, PartialEq, Eq)]
struct IconFamilyOption {
    value: Option<String>,
    label: String,
}

impl fmt::Display for IconFamilyOption {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.label)
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
struct OptionalEnumChoice<T: Copy + PartialEq + Eq> {
    value: Option<T>,
    label: &'static str,
}

impl<T: Copy + PartialEq + Eq> fmt::Display for OptionalEnumChoice<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.label)
    }
}

#[derive(Clone, PartialEq, Eq)]
struct PickerFamilyOption {
    value: String,
    label: String,
}

impl fmt::Display for PickerFamilyOption {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.label)
    }
}

fn stroke_style_label(i18n: I18n, style: Option<IconStrokeStyle>) -> &'static str {
    match style {
        None => i18n.__("使用主题默认"),
        Some(IconStrokeStyle::Thin) => i18n.__("细线"),
        Some(IconStrokeStyle::Regular) => i18n.__("标准"),
        Some(IconStrokeStyle::Bold) => i18n.__("加粗"),
    }
}

fn tint_mode_label(i18n: I18n, mode: Option<IconTintMode>) -> &'static str {
    match mode {
        None => i18n.__("使用主题默认"),
        Some(IconTintMode::Monochrome) => i18n.__("单色克制"),
        Some(IconTintMode::Accent) => i18n.__("主题强调色"),
        Some(IconTintMode::AdaptiveGlass) => i18n.__("玻璃自适应"),
    }
}

fn theme_icon_family_label(i18n: I18n, family: Option<&str>) -> String {
    match family {
        None => i18n.__("使用主题默认").to_string(),
        Some("feather") => "Feather".to_string(),
        Some("bootstrap") => "Bootstrap".to_string(),
        Some("shiju-glass") => "ShiJu Glass".to_string(),
        Some(other) => named_icon_family_label(other),
    }
}

fn icon_svg_style(theme: &Theme, _status: svg::Status) -> svg::Style {
    svg::Style { color: Some(theme.palette().text) }
}

fn slot_tile_style(theme: &Theme, status: button::Status, selected: bool) -> button::Style {
    let mut style = rounded_action_btn_style(theme, status);
    let palette = theme.palette();
    style.border.radius = 8.0.into();
    if selected {
        style.border.width = 1.5;
        style.border.color = palette.primary;
        style.background = Some(palette.primary.scale_alpha(0.12).into());
    } else if status == button::Status::Active {
        style.border.color = palette.text.scale_alpha(0.12);
        style.background = Some(palette.background.scale_alpha(0.55).into());
    }
    style
}

fn icon_cell_style(theme: &Theme, status: button::Status, active: bool) -> button::Style {
    let mut style = rounded_action_btn_style(theme, status);
    let palette = theme.palette();
    style.border.radius = 8.0.into();
    if active {
        style.border.width = 1.5;
        style.border.color = palette.primary;
        style.background = Some(palette.primary.scale_alpha(0.14).into());
    } else if status == button::Status::Active {
        style.border.color = palette.text.scale_alpha(0.10);
        style.background = Some(palette.text.scale_alpha(0.03).into());
    }
    style
}

fn selected_slot_descriptor(draft: &ThemeEditorDraft) -> Option<&'static IconSlotDescriptor> {
    let slots = all_customizable_icon_slots();
    draft
        .selected_icon_slot
        .as_deref()
        .and_then(|key| slots.iter().find(|slot| slot.slot_key == key))
        .or_else(|| slots.first())
}

fn override_summary(draft: &ThemeEditorDraft, slot_key: &str) -> Option<String> {
    if let Some(path) = draft.icon_override_sources.get(slot_key) {
        let name = path
            .file_name()
            .and_then(|n| n.to_str())
            .map(str::to_string)
            .unwrap_or_else(|| path.to_string_lossy().into_owned());
        return Some(format!("svg:{name}"));
    }
    draft.icon_overrides.get(slot_key).map(ThemeIconSource::to_spec_string)
}

pub fn view<'a, Message: Clone + 'static>(
    app: &View<'a, Message>,
    draft: &'a ThemeEditorDraft,
) -> Element<'a, Message> {
    let map = app.map;
    let i18n = I18n::new(app.desktop_locale);

    // 1. Global icon family / stroke / tint controls
    let family_options = vec![
        IconFamilyOption { value: None, label: theme_icon_family_label(i18n, None) },
        IconFamilyOption {
            value: Some("feather".to_string()),
            label: theme_icon_family_label(i18n, Some("feather")),
        },
        IconFamilyOption {
            value: Some("bootstrap".to_string()),
            label: theme_icon_family_label(i18n, Some("bootstrap")),
        },
        IconFamilyOption {
            value: Some("shiju-glass".to_string()),
            label: theme_icon_family_label(i18n, Some("shiju-glass")),
        },
    ];
    let selected_family = IconFamilyOption {
        value: draft.icon_family.clone(),
        label: theme_icon_family_label(i18n, draft.icon_family.as_deref()),
    };
    let family_select = settings_select(family_options, Some(selected_family), move |opt| {
        map(ThemesMessage::DraftIconFamilyChanged(opt.value))
    })
    .width(Length::Fill);

    let stroke_options = [
        None,
        Some(IconStrokeStyle::Thin),
        Some(IconStrokeStyle::Regular),
        Some(IconStrokeStyle::Bold),
    ]
    .map(|value| OptionalEnumChoice { value, label: stroke_style_label(i18n, value) });
    let stroke_select = settings_select(
        stroke_options,
        Some(OptionalEnumChoice {
            value: draft.icon_stroke_style,
            label: stroke_style_label(i18n, draft.icon_stroke_style),
        }),
        move |opt| map(ThemesMessage::DraftIconStrokeStyleChanged(opt.value)),
    )
    .width(Length::Fill);

    let tint_options = [
        None,
        Some(IconTintMode::Monochrome),
        Some(IconTintMode::Accent),
        Some(IconTintMode::AdaptiveGlass),
    ]
    .map(|value| OptionalEnumChoice { value, label: tint_mode_label(i18n, value) });
    let tint_select = settings_select(
        tint_options,
        Some(OptionalEnumChoice {
            value: draft.icon_tint_mode,
            label: tint_mode_label(i18n, draft.icon_tint_mode),
        }),
        move |opt| map(ThemesMessage::DraftIconTintModeChanged(opt.value)),
    )
    .width(Length::Fill);

    let global_group = theme_form_group(
        settings_group_heading(i18n.__("图标定制"), i18n.__("图标风格族")),
        [
            field_row_with_help(app, i18n.__("图标风格族"), i18n.__("使用主题默认"), family_select),
            field_row_with_help(app, i18n.__("线条粗细"), i18n.__("标准"), stroke_select),
            field_row_with_help(app, i18n.__("图标着色模式"), i18n.__("单色克制"), tint_select),
        ],
    );

    // 2. Customizable icon slots grouped by category
    let selected_slot = selected_slot_descriptor(draft);
    let selected_slot_key = selected_slot.map(|s| s.slot_key).unwrap_or("");
    let has_any_override =
        !draft.icon_overrides.is_empty() || !draft.icon_override_sources.is_empty();

    let mut slot_sections = column![].spacing(10).width(Length::Fill);
    let all_slots = all_customizable_icon_slots();
    for &(category_key, category_label_zh) in SLOT_CATEGORIES {
        let category_slots: Vec<_> =
            all_slots.iter().filter(|slot| slot.category == category_key).collect();
        if category_slots.is_empty() {
            continue;
        }
        let tiles = category_slots.into_iter().map(|slot| {
            let is_selected = slot.slot_key == selected_slot_key;
            let is_overridden = draft.icon_overrides.contains_key(slot.slot_key)
                || draft.icon_override_sources.contains_key(slot.slot_key);
            let handle = resolve_draft_slot_preview_handle(draft, slot);
            let icon_view = Svg::new(handle)
                .width(Length::Fixed(16.0))
                .height(Length::Fixed(16.0))
                .style(icon_svg_style);
            let mut label_col = column![
                text(i18n.__(slot.label_zh)).size(12),
                text(slot.slot_key).size(10).font(Font::MONOSPACE).style(settings_muted_text_style),
            ]
            .spacing(2)
            .width(Length::Fill);
            if is_overridden {
                label_col = label_col.push(
                    container(text(i18n.__("已覆盖")).size(10)).padding([1, 5]).style(
                        |theme: &Theme| {
                            let primary = theme.palette().primary;
                            iced::widget::container::Style {
                                text_color: Some(primary),
                                background: Some(primary.scale_alpha(0.14).into()),
                                border: Border {
                                    radius: 4.0.into(),
                                    width: 0.0,
                                    color: Color::TRANSPARENT,
                                },
                                ..Default::default()
                            }
                        },
                    ),
                );
            }
            let content = row![icon_view, label_col].spacing(8).align_y(Alignment::Center);
            button(content)
                .padding([7, 9])
                .width(Length::Fill)
                .on_press(map(ThemesMessage::IconSlotSelected(slot.slot_key.to_string())))
                .style(move |theme, status| slot_tile_style(theme, status, is_selected))
                .into()
        });

        slot_sections = slot_sections.push(
            column![
                text(i18n.__(category_label_zh)).size(12).style(settings_muted_text_style),
                grid(tiles).columns(3).spacing(6).height(Length::Shrink),
            ]
            .spacing(6)
            .width(Length::Fill),
        );
    }

    let slots_scroll = scrollable(container(slot_sections).padding([0, 7]).width(Length::Fill))
        .direction(Direction::Vertical(Scrollbar::new().width(4).scroller_width(4)))
        .width(Length::Fill)
        .height(Length::Fixed(210.0));

    let mut slot_header_row =
        row![text(i18n.__("自定义图标槽位")).size(14), Space::new().width(Length::Fill),]
            .spacing(8)
            .align_y(Alignment::Center);
    if has_any_override {
        slot_header_row = slot_header_row.push(
            button(text(i18n.__("重置")).size(11))
                .padding([5, 10])
                .on_press(map(ThemesMessage::ResetAllSlotIcons))
                .style(rounded_action_btn_style),
        );
    }

    let mut selected_bar_items = column![].spacing(8).width(Length::Fill);
    if let Some(slot) = selected_slot {
        let preview_handle = resolve_draft_slot_preview_handle(draft, slot);
        let is_overridden = draft.icon_overrides.contains_key(slot.slot_key)
            || draft.icon_override_sources.contains_key(slot.slot_key);
        let summary = override_summary(draft, slot.slot_key);

        let mut info_row = row![
            Svg::new(preview_handle)
                .width(Length::Fixed(18.0))
                .height(Length::Fixed(18.0))
                .style(icon_svg_style),
            text(i18n.__(slot.label_zh)).size(13),
            text(slot.slot_key).size(11).font(Font::MONOSPACE).style(settings_muted_text_style),
        ]
        .spacing(8)
        .align_y(Alignment::Center);

        if let Some(spec) = summary {
            let spec_text = if spec.is_ascii() {
                text(spec).size(11).font(Font::MONOSPACE)
            } else {
                text(spec).size(11)
            };
            info_row =
                info_row.push(container(spec_text).padding([2, 6]).style(|theme: &Theme| {
                    let palette = theme.palette();
                    iced::widget::container::Style {
                        background: Some(palette.text.scale_alpha(0.08).into()),
                        border: Border {
                            radius: 5.0.into(),
                            width: 0.0,
                            color: Color::TRANSPARENT,
                        },
                        ..Default::default()
                    }
                }));
        }

        let actions = row![
            button(text(i18n.__("上传自定义 SVG")).size(12))
                .padding([6, 11])
                .on_press(map(ThemesMessage::PickCustomSlotSvg(slot.slot_key.to_string())))
                .style(primary_action_btn_style),
            button(text(i18n.__("恢复默认图标")).size(12))
                .padding([6, 11])
                .on_press_maybe(
                    is_overridden
                        .then(|| map(ThemesMessage::ResetSlotIcon(slot.slot_key.to_string()))),
                )
                .style(rounded_action_btn_style),
        ]
        .spacing(8)
        .align_y(Alignment::Center)
        .wrap();

        selected_bar_items = selected_bar_items
            .push(column![info_row.wrap(), actions].spacing(8).width(Length::Fill));
    }

    if let Some(error) = draft.icon_picker_error.as_deref() {
        selected_bar_items = selected_bar_items.push(settings_error_banner(error.to_string()));
    }

    let slots_card = column![
        slot_header_row,
        settings_group_card(
            column![slots_scroll, selected_bar_items].spacing(10).width(Length::Fill),
        ),
    ]
    .spacing(8)
    .width(Length::Fill);

    // 3. Built-in 3,500+ icon search workshop (paginated <= 36 per page, pure SVG vector)
    let picker_families: Vec<PickerFamilyOption> = available_icon_picker_families()
        .into_iter()
        .map(|value| PickerFamilyOption { label: named_icon_family_label(&value), value })
        .collect();
    let active_picker_family = canonical_named_icon_family(&draft.icon_picker_family)
        .unwrap_or_else(|| "feather".to_string());
    let selected_picker_family = PickerFamilyOption {
        label: named_icon_family_label(&active_picker_family),
        value: active_picker_family.clone(),
    };
    let picker_family_select =
        settings_select(picker_families, Some(selected_picker_family), move |opt| {
            map(ThemesMessage::IconPickerFamilyChanged(opt.value))
        })
        .width(Length::Fixed(148.0));

    let search_input = settings_text_input(i18n.__("搜索内置图标"), &draft.icon_search_query)
        .on_input(move |query| map(ThemesMessage::IconSearchQueryChanged(query)))
        .width(Length::Fill);

    let matches = filtered_named_icons(&active_picker_family, &draft.icon_search_query);
    let total_matches = matches.len();
    let page_count = icon_picker_page_count(total_matches);
    let current_page = clamp_icon_picker_page(draft.icon_picker_page, total_matches);
    let page_slice = icon_picker_page_slice(&matches, current_page);

    let count_badge = container(text(format!("{total_matches}")).size(11).font(Font::MONOSPACE))
        .padding([4, 8])
        .style(|theme: &Theme| {
            let palette = theme.palette();
            iced::widget::container::Style {
                background: Some(palette.text.scale_alpha(0.08).into()),
                border: Border { radius: 6.0.into(), width: 0.0, color: Color::TRANSPARENT },
                ..Default::default()
            }
        });

    let search_toolbar = row![picker_family_select, search_input, count_badge]
        .spacing(8)
        .align_y(Alignment::Center)
        .width(Length::Fill);

    let current_assigned_named = selected_slot.and_then(|slot| {
        draft.icon_overrides.get(slot.slot_key).and_then(ThemeIconSource::as_named)
    });

    let picker_grid: Element<'a, Message> = if page_slice.is_empty() {
        container(text(i18n.__("未选择")).size(12).style(settings_muted_text_style))
            .padding([18, 8])
            .center_x(Length::Fill)
            .into()
    } else {
        let cells = page_slice.iter().filter_map(|&icon_name| {
            let handle = get_named_icon_svg(&active_picker_family, icon_name)?;
            let is_active = current_assigned_named
                .is_some_and(|(fam, name)| fam == active_picker_family && name == icon_name);
            let slot_target = selected_slot_key.to_string();
            let fam_clone = active_picker_family.clone();
            let name_clone = icon_name.to_string();
            let cell_body = column![
                Svg::new(handle)
                    .width(Length::Fixed(18.0))
                    .height(Length::Fixed(18.0))
                    .style(icon_svg_style),
                text(icon_name).size(9).font(Font::MONOSPACE).style(settings_muted_text_style),
            ]
            .spacing(4)
            .align_x(Alignment::Center)
            .width(Length::Fill);
            let btn = button(cell_body)
                .padding([7, 4])
                .width(Length::Fill)
                .on_press_maybe((!slot_target.is_empty()).then(|| {
                    map(ThemesMessage::AssignBuiltInSlotIcon {
                        slot: slot_target,
                        family: fam_clone,
                        name: name_clone,
                    })
                }))
                .style(move |theme, status| icon_cell_style(theme, status, is_active));
            Some::<Element<'a, Message>>(
                tooltip(
                    btn,
                    container(text(icon_name).size(11).font(Font::MONOSPACE)).padding([4, 8]),
                    tooltip::Position::Top,
                )
                .gap(4)
                .style(desktop_ui_controls::tooltip::tooltip_dark_style)
                .into(),
            )
        });
        grid(cells).columns(6).spacing(6).height(Length::Shrink).into()
    };

    let can_prev = current_page > 0;
    let can_next = current_page + 1 < page_count;
    let pager = row![
        button(text(i18n.__("上一页")).size(12))
            .padding([6, 12])
            .on_press_maybe(can_prev.then(|| map(ThemesMessage::IconPickerPrevPage)))
            .style(rounded_action_btn_style),
        text(
            desktop_i18n::__!(i18n, "第 %u / %u 页", current_page + 1, page_count)
                .expect("valid icon picker page template"),
        )
        .size(12)
        .style(settings_muted_text_style),
        button(text(i18n.__("下一页")).size(12))
            .padding([6, 12])
            .on_press_maybe(can_next.then(|| map(ThemesMessage::IconPickerNextPage)))
            .style(rounded_action_btn_style),
    ]
    .spacing(10)
    .align_y(Alignment::Center);

    let picker_card = column![
        settings_group_heading(i18n.__("搜索内置图标"), i18n.__("图标定制")),
        settings_group_card(
            column![search_toolbar, picker_grid, container(pager).center_x(Length::Fill),]
                .spacing(10)
                .width(Length::Fill),
        ),
    ]
    .spacing(8)
    .width(Length::Fill);

    column![global_group, slots_card, picker_card].spacing(16).width(Length::Fill).into()
}

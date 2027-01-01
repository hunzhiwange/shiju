pub(super) mod types;
use super::*;
use crate::app::components::system_settings_common::{
    primary_action_btn_style, settings_checkbox_style, settings_close_button, settings_modal_card,
    settings_modal_layout, settings_select,
};
use desktop_ui_controls::color_picker::{self, render_opaque_color_picker};
use desktop_ui_controls::system_settings_common::panels::settings_modal_overlay_with_escape;
use iced::widget::{checkbox, column};
use std::collections::BTreeSet;

pub(super) fn delete_dialog<'a>(
    base: View<'a>,
    i18n: I18n,
    prompt: &'static str,
    label: &'static str,
    cancel: Message,
    confirm: Message,
) -> View<'a> {
    let header = row![
        text(i18n.__(prompt)).font(weight()).size(16).width(Length::Fill),
        settings_close_button(cancel.clone()),
    ]
    .align_y(Alignment::Center);
    let actions = row![
        Space::new().width(Length::Fill),
        button(text(i18n.__("取消")).size(13))
            .padding([7, 16])
            .style(rounded_action_btn_style)
            .on_press(cancel.clone()),
        button(text(i18n.__(label)).size(13))
            .padding([7, 16])
            .style(danger_action_btn_style)
            .on_press(confirm),
    ]
    .spacing(8);
    let card = settings_modal_card(column![header, actions].spacing(20)).max_width(372);
    settings_modal_overlay_with_escape(base, cancel, card)
}

pub(super) fn overlay<'a>(base: View<'a>, state: &Editor, note: &Note, i18n: I18n) -> View<'a> {
    if state.confirmation == Some(Confirm::Delete) {
        let (prompt, label) = if note.placement.trashed {
            ("永久删除这条备忘录？", "永久删除")
        } else if note.modified == 0 {
            ("删除这条备忘录？", "删除")
        } else {
            ("删除这条备忘录？", "移到回收站")
        };
        return delete_dialog(
            base,
            i18n,
            prompt,
            label,
            send(Action::Ask(None)),
            send(Action::Confirm),
        );
    }
    let Some(panel) = &state.table.panel else { return base };
    let Body::Sheet(sheet) = &note.body else { return base };
    let (title, body, secondary, apply) = match panel {
        Panel::Types(col) => return types::types(base, sheet, *col, i18n),
        Panel::Checkbox(col, labels) => return types::checkbox(base, *col, labels, i18n),
        Panel::Options { col, multiple, options } => {
            return types::options(base, *col, *multiple, options, i18n);
        }
        Panel::MultiPicker(selected) => {
            return types::multi_picker(base, sheet, state.cell, selected, i18n);
        }
        Panel::Picker(value, month) => {
            return types::picker(base, sheet, state.cell, *value, *month, i18n);
        }
        Panel::Filter(column, draft) => (
            i18n.__("按内容筛选"),
            column![
                text(filter_column_label(sheet, &state.table, *column, i18n)).size(13),
                filters(sheet, &state.table, *column, draft, i18n),
            ]
            .spacing(10),
            (i18n.__("清除筛选"), Action::ClearFilters),
            Some(Action::ApplyFilter),
        ),
        Panel::FilterRules(draft) => return filter_rules(base, sheet, &state.table, draft, i18n),
        Panel::Color { hex, text: for_text } => {
            let close = send(Action::ClosePanel);
            let title =
                if *for_text { i18n.__("文字颜色") } else { i18n.__("单元格底色") };
            let header = row![
                text(title).font(weight()).size(16).width(Length::Fill),
                settings_close_button(close.clone())
            ]
            .align_y(Alignment::Center);
            let card = settings_modal_card(
                column![header, colors(hex, *for_text, i18n)].spacing(16).padding([0, 7]),
            )
            .max_width(372);
            return settings_modal_overlay_with_escape(base, close, card);
        }
    };
    let close = send(Action::ClosePanel);
    let header = row![
        text(title).font(weight()).size(16).width(Length::Fill),
        settings_close_button(close.clone())
    ]
    .align_y(Alignment::Center);
    let footer = row![
        button(text(secondary.0).size(13))
            .padding([7, 12])
            .style(rounded_action_btn_style)
            .on_press(send(secondary.1)),
        Space::new().width(Length::Fill),
        button(text(i18n.__("应用")).size(13))
            .padding([7, 18])
            .style(primary_action_btn_style)
            .on_press_maybe(apply.map(send))
    ]
    .align_y(Alignment::Center);
    let card =
        settings_modal_layout(header, body, Some(footer.into())).max_width(372).max_height(482);
    settings_modal_overlay_with_escape(base, close, card)
}

fn filter_column_label(sheet: &Sheet, table: &Table, column: Option<u16>, i18n: I18n) -> String {
    let Some(col) = column else { return i18n.__("所有列").to_owned() };
    let letter = char::from(b'A' + col as u8);
    let title = table.display_with(sheet, col, i18n).trim();
    if title.is_empty() {
        letter.to_string()
    } else {
        format!("{letter} · {}", title.chars().take(32).collect::<String>())
    }
}

fn filter_rules<'a>(
    base: View<'a>,
    sheet: &Sheet,
    table: &Table,
    draft: &FilterDraft,
    i18n: I18n,
) -> View<'a> {
    let close = send(Action::ClosePanel);
    let header = row![
        text(i18n.__("按内容筛选")).font(weight()).size(16).width(Length::Fill),
        settings_close_button(close.clone()),
    ]
    .align_y(Alignment::Center);
    let presets = settings_select(0..=sheet.filter_presets.len(), Some(draft.preset.map_or(0, |i| i + 1)), |index: usize| {
        send(Action::SelectFilterPreset(index.checked_sub(1)))
    })
    .format_labels(|&index| match index.checked_sub(1) {
        Some(index) => sheet.filter_presets[index].name.clone(),
        None => i18n.__("新建筛选方案").to_owned(),
    })
    .width(Length::Fill);
    let name = settings_text_input(i18n.__("筛选方案名称"), &draft.name)
        .on_input(|name| send(Action::FilterPresetName(name)));
    let add = button(text(i18n.__("添加条件")).size(13))
        .padding([7, 12])
        .style(rounded_action_btn_style)
        .on_press(send(Action::AddFilterRule));
    let mut body = column![
        presets,
        name,
        text(i18n.__("同时满足所有条件")).size(12).style(settings_muted_text_style),
    ]
    .spacing(10);
    if let Some(rule) = draft.rules.get(draft.selected) {
        let rules = settings_select(0..draft.rules.len(), Some(draft.selected), |index| {
            send(Action::SelectFilterRule(index))
        })
        .format_labels(|&index| {
            let rule = &draft.rules[index];
            let column = filter_column_label(sheet, table, rule.column, i18n);
            let condition = i18n.__(condition_label(rule.filter.condition));
            let query: String = rule.filter.query.trim().chars().take(24).collect();
            let label = format!("{} · {column} · {condition}", index + 1);
            if rule.filter.condition.needs_query() && !query.is_empty() {
                format!("{label} · {query}")
            } else {
                label
            }
        })
        .width(Length::Fill);
        let remove = button(text(i18n.__("删除条件")).size(13))
            .padding([7, 12])
            .style(rounded_action_btn_style)
            .on_press(send(Action::RemoveFilterRule));
        const ALL: u16 = Sheet::MAX_COLUMNS;
        let untitled = rule.column.filter(|&col| !table.can_sort_column(sheet, col));
        let options = std::iter::once(ALL).chain(untitled).chain(table.filter_columns(sheet));
        let column = settings_select(options, Some(rule.column.unwrap_or(ALL)), |col| {
            send(Action::FilterRuleColumn((col != ALL).then_some(col)))
        })
        .format_labels(|&col| filter_column_label(sheet, table, (col != ALL).then_some(col), i18n))
        .width(Length::Fill);
        body = body
            .push(row![rules, remove].spacing(8).align_y(Alignment::Center))
            .push(add)
            .push(column)
            .push(filters(sheet, table, rule.column, &rule.filter, i18n));
    } else {
        body = body.push(add);
    }
    let footer = row![
        button(text(i18n.__("清除筛选")).size(13))
            .padding([7, 12])
            .style(rounded_action_btn_style)
            .on_press(send(Action::ClearFilters)),
        Space::new().width(Length::Fill),
        button(text(i18n.__("保存并应用")).size(13))
            .padding([7, 12])
            .style(rounded_action_btn_style)
            .on_press_maybe(draft.can_save(sheet).then(|| send(Action::SaveFilterPreset))),
        button(text(i18n.__("应用")).size(13))
            .padding([7, 18])
            .style(primary_action_btn_style)
            .on_press(send(Action::ApplyFilter)),
    ]
    .spacing(8)
    .align_y(Alignment::Center);
    let card = settings_modal_layout(header, body, Some(footer.into()))
        .max_width(460)
        .max_height(560);
    settings_modal_overlay_with_escape(base, close, card)
}

const CONDITIONS: [FilterCondition; 6] = [
    FilterCondition::Contains,
    FilterCondition::NotContains,
    FilterCondition::Equals,
    FilterCondition::NotEquals,
    FilterCondition::Empty,
    FilterCondition::NotEmpty,
];

fn condition_label(condition: FilterCondition) -> &'static str {
    match condition {
        FilterCondition::Contains => "包含",
        FilterCondition::NotContains => "不包含",
        FilterCondition::Equals => "等于",
        FilterCondition::NotEquals => "不等于",
        FilterCondition::Empty => "为空",
        FilterCondition::NotEmpty => "不为空",
    }
}

fn filters(
    sheet: &Sheet,
    table: &Table,
    column: Option<u16>,
    draft: &table::Filter,
    i18n: I18n,
) -> View<'static> {
    let selected = CONDITIONS.iter().position(|&condition| condition == draft.condition);
    let condition_picker = settings_select(0..CONDITIONS.len(), selected, |index| {
        send(Action::SetFilterCondition(CONDITIONS[index]))
    })
    .format_labels(|&index| i18n.__(condition_label(CONDITIONS[index])).to_owned())
    .width(Length::Fill);
    let mut body = column![condition_picker].spacing(10);
    if draft.condition.needs_query() {
        let search = settings_text_input(i18n.__("输入文字或数值"), &draft.query)
            .on_input(|s| send(Action::FilterQuery(s)))
            .on_submit(send(Action::ApplyFilter));
        body = body.push(search);
    }
    body = body.push(
        text(i18n.__("保留首行标题，按显示值筛选")).size(12).style(settings_muted_text_style),
    );
    if let Some(col) = column
        && draft.condition == FilterCondition::Contains
    {
        body = body.push(filter_value(draft, "", i18n.__("（空白）")));
        let values: BTreeSet<_> = (1..sheet.rows)
            .map(|row| table.display_with(sheet, row * Sheet::MAX_COLUMNS + col, i18n))
            .collect();
        let query = draft.query.trim().to_lowercase();
        for value in values {
            if !value.trim().is_empty() && value.to_lowercase().contains(&query) {
                body = body.push(filter_value(draft, value, value));
            }
        }
    }
    body.into()
}

fn filter_value(draft: &table::Filter, value: &str, label: &str) -> View<'static> {
    let checked = draft.values.contains(value);
    let value = value.to_owned();
    checkbox(checked)
        .label(label.chars().take(100).collect::<String>())
        .size(16)
        .text_size(13)
        .spacing(8)
        .style(settings_checkbox_style)
        .on_toggle(move |_| send(Action::ToggleValue(value.clone())))
        .into()
}

const PRESETS: [[u8; 3]; 7] = [
    [225, 244, 225],
    [255, 244, 201],
    [222, 236, 255],
    [255, 221, 215],
    [251, 230, 204],
    [211, 242, 240],
    [226, 229, 234],
];

const TEXT_PRESETS: [[u8; 3]; 7] = [
    [40, 135, 77],
    [184, 123, 14],
    [43, 109, 207],
    [211, 61, 61],
    [142, 81, 197],
    [24, 28, 35],
    [255, 255, 255],
];

pub(super) fn initial_text(color: Option<[u8; 3]>) -> String {
    color.map(hex).unwrap_or_default()
}

fn hex([r, g, b]: [u8; 3]) -> String {
    format!("#{r:02X}{g:02X}{b:02X}")
}

pub(super) fn initial(fill: Fill) -> String {
    hex(match fill {
        Fill::Custom(rgb) => rgb,
        Fill::None => return String::new(),
        Fill::Green => PRESETS[0],
        Fill::Yellow => PRESETS[1],
        Fill::Blue => PRESETS[2],
    })
}

fn colors(input: &str, for_text: bool, i18n: I18n) -> View<'static> {
    let palette = if for_text { TEXT_PRESETS } else { PRESETS };
    let selected = table::rgb(input);
    let [r, g, b] = selected.unwrap_or(palette[0]);
    let preview = Color::from_rgb8(r, g, b);
    let picker =
        render_opaque_color_picker(preview, color_picker::Message::ColorChanged).map(|event| {
            match event {
                color_picker::Message::ColorChanged(color)
                | color_picker::Message::ColorCommitted(color) => {
                    let [r, g, b, _] = color.into_rgba8();
                    send(Action::ColorHex(hex([r, g, b])))
                }
                _ => Message::None,
            }
        });
    let presets = row(palette.into_iter().map(|color| {
        let active = selected == Some(color);
        button(Space::new().height(24).width(Length::Fill))
            .width(Length::Fill)
            .padding(0)
            .style(move |theme, status| {
                let mut style = quiet(theme, status, active);
                style.background = Some(Color::from_rgb8(color[0], color[1], color[2]).into());
                style.border = Border {
                    width: if active || status == button::Status::Hovered { 2.0 } else { 1.0 },
                    color: if active {
                        accent(theme)
                    } else {
                        theme.palette().text.scale_alpha(0.22)
                    },
                    radius: 5.0.into(),
                };
                style
            })
            .on_press(send(Action::ColorHex(hex(color))))
            .into()
    }))
    .spacing(6);
    let (label, clear) = if for_text {
        (i18n.__("恢复默认颜色"), Action::TextColor(None))
    } else {
        (i18n.__("无填充"), Action::Fill(Fill::None))
    };
    let clear = button(text(label).size(13))
        .style(rounded_action_btn_style)
        .padding([6, 10])
        .on_press(send(clear));
    let sample = crate::app::components::color_picker::sample_action(|hex| {
        send(Action::ColorHex(hex))
    });
    let field = settings_text_input("#RRGGBB", input)
        .on_input(|s| send(Action::ColorHex(s)))
        .on_submit_maybe(selected.map(|_| send(Action::ClosePanel)));
    let controls = color_picker::color_input_row(preview, field.width(Length::Fill).into(), false, sample);
    column![presets, picker, controls, clear]
        .spacing(12)
        .into()
}

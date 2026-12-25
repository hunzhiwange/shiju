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
            filters(sheet, &state.table, *column, draft, i18n),
            (i18n.__("清除筛选"), Action::ClearFilters),
            Some(Action::ApplyFilter),
        ),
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

fn filters(
    sheet: &Sheet,
    table: &Table,
    column: Option<u16>,
    draft: &table::Filter,
    i18n: I18n,
) -> View<'static> {
    const ALL: u16 = Sheet::MAX_COLUMNS;
    const BLANK: u16 = ALL + 1;
    let blank = column.is_none() && draft.condition == FilterCondition::Empty;
    let selected = column.unwrap_or(if blank { BLANK } else { ALL });
    let options = [ALL, BLANK].into_iter().chain(table.filter_columns(sheet));
    let picker = settings_select(options, Some(selected), |index| {
        send(match index {
            ALL => Action::SelectGlobalFilter { blank: false },
            BLANK => Action::SelectGlobalFilter { blank: true },
            col => Action::ShowFilter(Some(col)),
        })
    })
    .format_labels(|&col| {
        match col {
            ALL => return i18n.__("所有列").to_owned(),
            BLANK => return i18n.__("（空白）").to_owned(),
            _ => {}
        }
        let letter = char::from(b'A' + col as u8);
        let title = table.display_with(sheet, col, i18n);
        if title.trim().is_empty() {
            letter.to_string()
        } else {
            format!("{letter}  ·  {}", title.chars().take(32).collect::<String>())
        }
    })
    .width(Length::Fill);
    let conditions = [
        (FilterCondition::Contains, "包含"),
        (FilterCondition::NotContains, "不包含"),
        (FilterCondition::Equals, "等于"),
        (FilterCondition::NotEquals, "不等于"),
        (FilterCondition::Empty, "为空"),
        (FilterCondition::NotEmpty, "不为空"),
    ];
    let selected = conditions.iter().position(|&(condition, _)| condition == draft.condition);
    let condition_picker = settings_select(0..conditions.len(), selected, move |index| {
        send(Action::SetFilterCondition(conditions[index].0))
    })
    .format_labels(|&index| i18n.__(conditions[index].1).to_owned())
    .width(Length::Fill);
    let mut body = column![picker, condition_picker].spacing(10);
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
    let sample = button(container(text("×").size(20)).center(Length::Fill))
        .width(36)
        .height(34)
        .padding(0)
        .style(move |theme, status| {
            let mut style = quiet(theme, status, false);
            style.background = selected.map(|_| preview.into());
            style.border = Border {
                radius: 6.0.into(),
                width: 1.0,
                color: theme.palette().text.scale_alpha(0.22),
            };
            style.text_color =
                if !matches!(status, button::Status::Hovered | button::Status::Pressed) {
                    Color::TRANSPARENT
                } else if selected.is_none() {
                    theme.palette().text
                } else if 0.299 * preview.r + 0.587 * preview.g + 0.114 * preview.b > 0.5 {
                    Color::BLACK
                } else {
                    Color::WHITE
                };
            style
        })
        .on_press(send(clear));
    let sample = resource_tooltip(sample, label, None);
    let field = settings_text_input("#RRGGBB", input)
        .on_input(|s| send(Action::ColorHex(s)))
        .on_submit_maybe(selected.map(|_| send(Action::ClosePanel)));
    column![presets, picker, row![sample, field].spacing(8).align_y(Alignment::Center)]
        .spacing(12)
        .into()
}

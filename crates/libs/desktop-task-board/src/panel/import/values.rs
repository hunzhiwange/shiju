use super::*;
use crate::import::Choices;
use iced::widget::column;

fn message(action: ExampleAction) -> Message {
    Message::TaskBoard(TaskBoardMessage::ImportExample(action))
}

fn compact(value: &str) -> String {
    let mut label: String = value.chars().take(14).collect();
    if value.len() > label.len() {
        label.push('…');
    }
    label
}

fn summary(app: PanelView<'_>, key: &'static str, label: &str, i18n: I18n) -> String {
    let state = app.import;
    let count = state.defaults.count(key);
    let selected = state
        .defaults
        .selected(key)
        .first()
        .map(String::as_str)
        .or_else(|| state.defaults.properties.keys().next().map(String::as_str))
        .unwrap_or_default();
    let name = app
        .catalog
        .options(key, i18n)
        .into_iter()
        .find(|(_, value)| value == selected)
        .map(|(name, _)| name)
        .unwrap_or_else(|| selected.to_string());
    let suffix = if count > 1 { format!(" +{}", count - 1) } else { String::new() };
    format!("{label} · {}{suffix}", compact(&name))
}

pub(super) fn panel<'a>(app: PanelView<'a>) -> Option<Element<'a, Message>> {
    let state = app.import;
    let i18n = I18n::new(app.desktop_locale);
    let editable = state.pending.is_none();
    let mut panel = column![].spacing(8);
    let mut tabs = row![].spacing(5).align_y(Alignment::Center);
    let mut selected = false;
    for &(key, label) in IMPORT_FIELDS {
        if state.defaults.count(key) == 0 {
            continue;
        }
        selected = true;
        let active = state.picker == Some(key);
        tabs = tabs.push(
            button(text(summary(app, key, i18n.__(label), i18n)).size(12))
                .padding([4, 8])
                .on_press_maybe(editable.then_some(message(ExampleAction::Picker(key))))
                .style(move |theme, status| settings_segment_button_style(theme, status, active)),
        );
    }
    if selected {
        panel = panel.push(tabs.wrap());
    }
    if let Some(key) = state.picker {
        let choices = app.catalog.choices(state, key, i18n);
        let name = IMPORT_FIELDS
            .iter()
            .find(|(field, _)| *field == key)
            .map(|(_, name)| i18n.__(name))
            .unwrap_or(key);
        let mut header =
            row![text(format!("{name} · {key}")).size(13)].spacing(6).align_y(Alignment::Center);
        let mut clear = ExampleAction::ClearDefaults(key);
        let mut clearable = state.defaults.count(key) > 0;
        if let Some(property) = choices.property {
            header = header
                .push(action(
                    i18n.__("返回属性"),
                    TaskBoardMessage::ImportExample(ExampleAction::Property(None)),
                    editable,
                ))
                .push(text(format!("{} · {}", property.name, property.id)).size(12));
            clear = ExampleAction::SetProperty(property.id.clone(), None);
            clearable = !choices.selected.is_empty();
        }
        panel = panel.push(
            header
                .push(action(
                    i18n.__("清除选择"),
                    TaskBoardMessage::ImportExample(clear),
                    editable && clearable,
                ))
                .push(action(
                    i18n.__("完成"),
                    TaskBoardMessage::ImportExample(ExampleAction::Picker(key)),
                    editable,
                ))
                .wrap(),
        );
        let help = match key {
            "task_type" => "所选类型用于示例和 AI 提示词。实际导入未填类型时默认为任务。",
            "properties" => "选择属性后设置具体值。导入时仅补充空白的 properties，填写 {} 可留空。",
            _ if key.ends_with("_ids") => {
                "勾选值会写入示例。导入时仅补充缺失或空白的字段，填写 [] 可留空。"
            }
            _ => "选一个值可补充空白字段。选多个值时，示例逐项轮换，导入时不自动填充。",
        };
        panel = panel.push(text(i18n.__(help)).size(12).style(settings_muted_text_style));
        panel = panel.push(picker(app, &choices));
        if let Some(first) = state.defaults.example_value(key, 0) {
            let sample = if !key.ends_with("_ids") && state.defaults.selected(key).len() > 1 {
                (0..state.defaults.count(key))
                    .filter_map(|index| state.defaults.example_value(key, index))
                    .map(|value| format!("\"{key}\": {value}"))
                    .collect::<Vec<_>>()
                    .join("\n")
            } else {
                format!("\"{key}\": {first}")
            };
            panel = panel.push(scrolled(
                selectable_readonly_text(sample, Length::Fill, iced::Font::DEFAULT, &[], i18n),
                76,
            ));
        }
    } else if !selected {
        return None;
    }
    Some(settings_panel(panel).padding([8, 10]).into())
}

fn picker<'a>(app: PanelView<'a>, choices: &Choices<'_>) -> Element<'a, Message> {
    let state = app.import;
    let editable = state.pending.is_none();
    let i18n = I18n::new(app.desktop_locale);
    let query = state.query.trim().to_lowercase();
    let mut body = column![].spacing(6);
    let mut rows = column![].spacing(3);
    let mut found = false;
    let property_list = choices.key == "properties" && choices.property.is_none();
    for (name, value) in &choices.options {
        if !name.to_lowercase().contains(&query) && !value.to_lowercase().contains(&query) {
            continue;
        }
        found = true;
        let checked = choices.selected.contains(value);
        let toggle = if property_list && checked {
            ExampleAction::SetProperty(value.clone(), None)
        } else {
            choices.toggle(value, !checked)
        };
        let mut check = checkbox(checked)
            .label(name.clone())
            .size(15)
            .spacing(7)
            .text_size(13)
            .style(settings_checkbox_style);
        if editable {
            check = check.on_toggle(move |_| message(toggle.clone()));
        }
        let mut line = row![].spacing(6).align_y(Alignment::Center);
        if choices.key == "title_color"
            && let Some(hex) = value.strip_prefix('#')
            && let Ok(color) = u32::from_str_radix(hex, 16)
        {
            let [_, r, g, b] = color.to_be_bytes();
            line = line.push(container(Space::new().width(14).height(14)).style(move |_| {
                container::Style::default()
                    .background(Color::from_rgb8(r, g, b))
                    .border(iced::border::rounded(7))
            }));
        }
        line = line.push(container(check).width(Length::FillPortion(2)));
        if name != value {
            let id = selectable_readonly_text(
                value.clone(),
                Length::Fill,
                iced::Font::DEFAULT,
                &[],
                i18n,
            );
            line = line.push(container(id).width(Length::FillPortion(3)));
        }
        if property_list {
            line = line.push(action(
                i18n.__("设置值"),
                TaskBoardMessage::ImportExample(ExampleAction::Property(Some(value.clone()))),
                editable,
            ));
        }
        let copy_label =
            if choices.key.ends_with("_ids") || property_list { "复制 ID" } else { "复制值" };
        line = line.push(copy_button(app, i18n.__(copy_label), value.clone()));
        rows = rows.push(line);
    }
    if choices.custom.is_some() || choices.options.len() > 5 || !state.query.is_empty() {
        let placeholder = i18n.__(choices.custom.unwrap_or("按名称或 ID 搜索"));
        let mut input = settings_text_input(placeholder, &state.query).width(Length::Fill);
        if editable {
            input = input.on_input(|v| message(ExampleAction::Search(v)));
        }
        if choices.custom.is_some() {
            let custom = choices.custom_value(&state.query);
            let invalid = !query.is_empty() && custom.is_none() && !found;
            let add = custom
                .filter(|value| editable && !choices.selected.contains(value))
                .map(|value| message(choices.toggle(&value, true)));
            let add_button = button(text(i18n.__("添加")).size(12))
                .padding([6, 10])
                .on_press_maybe(add.clone())
                .style(rounded_action_btn_style);
            body = body.push(
                row![input.on_submit_maybe(add), add_button].spacing(6).align_y(Alignment::Center),
            );
            if invalid {
                body = body.push(
                    text(format!("{} · {placeholder}", i18n.__("字段值无效")))
                        .size(12)
                        .style(settings_muted_text_style),
                );
            }
        } else {
            body = body.push(input);
        }
    }
    if found {
        body = body.push(scrolled(rows.into(), 158));
    } else if choices.custom.is_none() {
        let empty = if query.is_empty() {
            app.catalog.availability(i18n)
        } else {
            i18n.__("没有匹配项")
        };
        body = body.push(text(empty).size(12).style(settings_muted_text_style));
    }
    body.into()
}

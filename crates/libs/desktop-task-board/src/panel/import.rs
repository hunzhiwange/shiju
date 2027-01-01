use super::*;
mod values;
use crate::import::ExampleAction;
use desktop_task_model::{IMPORT_FIELDS, ImportFormat};
use desktop_ui_controls::selectable_text::markdown_selection::selectable_readonly_text;
use desktop_ui_controls::system_settings_common::{
    help::settings_hover_help, settings_panel, settings_text_input,
};
use desktop_ui_controls::system_settings_common::{
    settings_muted_text_style, settings_text_editor,
};
use iced::widget::{
    column,
    scrollable::{Direction, Scrollbar},
};

fn action(
    label: &'static str,
    message: TaskBoardMessage,
    enabled: bool,
) -> iced::widget::Button<'static, Message> {
    button(text(label).size(12))
        .padding([6, 10])
        .on_press_maybe(enabled.then_some(Message::TaskBoard(message)))
        .style(rounded_action_btn_style)
}

pub(super) fn build_import_field<'a>(app: PanelView<'a>) -> Element<'a, Message> {
    let i18n = I18n::new(app.desktop_locale);
    let state = app.import;
    let editable = state.pending.is_none();
    let empty = app.task_board_import_editor.is_empty();
    let example = state.example(app.catalog, i18n);
    let mut formats = row![].spacing(4).align_y(Alignment::Center);
    for (format, label) in
        [(ImportFormat::Json, "JSON"), (ImportFormat::Csv, "CSV"), (ImportFormat::Tsv, "TSV")]
    {
        let active = state.format == format;
        formats = formats.push(
            action(label, TaskBoardMessage::ImportExample(ExampleAction::Format(format)), editable)
                .style(move |theme, status| settings_segment_button_style(theme, status, active)),
        );
    }
    let mut presets = row![].spacing(6).align_y(Alignment::Center);
    for (source, preset) in [
        ("精简", ExampleAction::Minimal),
        ("常用", ExampleAction::Common),
        ("全选", ExampleAction::All),
    ] {
        presets = presets.push(action(
            i18n.__(source),
            TaskBoardMessage::ImportExample(preset),
            editable,
        ));
    }
    let heading = row![
        text(i18n.sprintf("示例字段（%u）", &[state.fields.len().into()])).size(14),
        presets,
        text(i18n.__("勾选字段后，点 + 选择或添加值")).size(12).style(settings_muted_text_style)
    ]
    .align_y(Alignment::Center)
    .spacing(12)
    .wrap();

    let mut fields = row![].spacing(6).align_y(Alignment::Center);
    for &(key, label) in IMPORT_FIELDS {
        let checked = state.fields.contains(&key);
        let mut field = checkbox(checked)
            .label(i18n.__(label))
            .size(15)
            .text_size(13)
            .spacing(7)
            .style(settings_checkbox_style);
        let required = checked
            && matches!(key, "title" | "prompt")
            && !(state.fields.contains(&"title") && state.fields.contains(&"prompt"));
        if editable && !required {
            field = field.on_toggle(move |value| {
                Message::TaskBoard(TaskBoardMessage::ImportExample(ExampleAction::Toggle(
                    key, value,
                )))
            });
        }
        let help = field_help(app, key, app.catalog.help(key, i18n));
        let mut cell = row![container(field).width(Length::Fill), help]
            .align_y(Alignment::Center)
            .spacing(2)
            .width(170);
        if checked {
            let count = state.defaults.count(key);
            let active = state.picker == Some(key);
            let label = if active {
                "−".to_owned()
            } else if count > 0 {
                count.to_string()
            } else {
                "+".to_owned()
            };
            cell = cell.push(
                button(text(label).size(13).center().width(Length::Fill))
                    .width(28)
                    .padding([3, 3])
                    .on_press_maybe(editable.then_some(Message::TaskBoard(
                        TaskBoardMessage::ImportExample(ExampleAction::Picker(key)),
                    )))
                    .style(move |theme, status| {
                        settings_segment_button_style(theme, status, active || count > 0)
                    }),
            );
        } else {
            cell = cell.push(Space::new().width(28));
        }
        fields = fields.push(cell);
    }
    let ready = editable && !app.catalog.loading && !app.catalog.failed;
    let example_error = state.example_error(app.catalog, i18n);
    let can_copy = ready && example_error.is_none();
    let ai_label = i18n.__("复制 AI 提示词");
    let ai_label = if app.last_copied_code_hash.is_some() {
        copy_label(app, ai_label, &state.ai_prompt(app.catalog, i18n))
    } else {
        ai_label
    };
    let mut copy_ai =
        button(text(ai_label).size(12)).padding([6, 10]).style(primary_action_btn_style);
    if can_copy {
        copy_ai = copy_ai.on_press_with(move || Message::Copy(state.ai_prompt(app.catalog, i18n)));
    }
    let tools = row![
        formats,
        action(
            i18n.__(if state.preview { "收起示例" } else { "预览示例" }),
            TaskBoardMessage::ImportExample(ExampleAction::Preview),
            editable
        ),
        action(
            i18n.__("填入示例"),
            TaskBoardMessage::ImportExample(ExampleAction::Insert),
            can_copy && empty
        ),
        button(text(copy_label(app, i18n.__("复制示例"), &example)).size(12))
            .padding([5, 9])
            .style(rounded_action_btn_style)
            .on_press_maybe(can_copy.then(|| Message::Copy(example.clone()))),
        copy_ai,
    ]
    .spacing(6)
    .align_y(Alignment::Center)
    .wrap();
    let mut body = column![heading, fields.wrap()].spacing(9).width(Length::Fill);
    if let Some(defaults) = values::panel(app) {
        body = body.push(defaults);
    }
    if let Some(problem) = example_error {
        body = body.push(text(problem).size(13).style(|theme: &Theme| iced::widget::text::Style {
            color: Some(theme.extended_palette().danger.base.color),
        }));
    }
    body = body.push(tools);
    if state.preview {
        let preview =
            selectable_readonly_text(example.clone(), Length::Fill, iced::Font::DEFAULT, &[], i18n);
        body = body.push(settings_panel(scrolled(preview, 180)).padding([8, 6]));
    }
    body = body.push(text(i18n.__("每项填写 title 或 prompt，未填 task_type 时默认为任务。AI 提示词包含字段说明、项目选项和 JSON 示例。"))
        .size(12).style(settings_muted_text_style));
    if app.catalog.loading || app.catalog.failed {
        let mut status = row![text(app.catalog.availability(i18n)).size(13)]
            .align_y(Alignment::Center)
            .spacing(8);
        if app.catalog.failed {
            status = status.push(action(
                i18n.__("重新加载"),
                TaskBoardMessage::ReloadImportCatalog,
                editable,
            ));
        }
        body = body.push(status);
    }

    let file_tools = row![
        text(i18n.__("批量导入内容")).size(14),
        action(i18n.__("上传文件"), TaskBoardMessage::ImportFilePick, editable),
        action(i18n.__("清空"), TaskBoardMessage::ClearImportEditor, editable && !empty),
        action(i18n.__("检查内容"), TaskBoardMessage::ValidateImport, ready && !empty)
    ]
    .spacing(8)
    .align_y(Alignment::Center)
    .wrap();

    let preview = if !empty || state.preview {
        String::new()
    } else if state.format == ImportFormat::Json {
        example.lines().map(str::trim).collect::<Vec<_>>().join(" ")
    } else {
        example
    };
    let mut editor = settings_text_editor(app.task_board_import_editor)
        .placeholder(format!(
            "{}\n\n{preview}",
            i18n.__("粘贴 JSON 数组或 CSV/TSV 表格，也可点击「填入示例」开始编辑。")
        ))
        .height(188)
        .line_height(1.4);
    if editable {
        editor = editor
            .on_action(|action| Message::TaskBoard(TaskBoardMessage::ImportEditorAction(action)));
    }
    let editor = desktop_ui_controls::selectable_text::with_text_area_menu(
        i18n,
        app.task_board_import_editor,
        editor,
    );
    body.push(settings_divider()).push(file_tools).push(editor).into()
}

pub(super) fn import_feedback(app: PanelView<'_>) -> Element<'static, Message> {
    let i18n = I18n::new(app.desktop_locale);
    let state = app.import;
    let (label, error) = match &state.feedback {
        Some(Ok(label)) => (label.clone(), false),
        Some(Err(label)) => (
            format!(
                "{} · {}",
                i18n.__("导入失败"),
                crate::helpers::execution::truncate_for_ui(label, 120)
            ),
            true,
        ),
        None => {
            let target = app
                .catalog
                .project
                .or(app.project_path.as_deref())
                .and_then(|path| std::path::Path::new(path).file_name())
                .map(|name| format!("{} · {}", i18n.__("导入项目"), name.to_string_lossy()))
                .unwrap_or_else(|| i18n.__("支持 JSON、CSV 和 TSV").to_owned());
            (target, false)
        }
    };
    text(label)
        .size(12)
        .wrapping(iced::widget::text::Wrapping::WordOrGlyph)
        .width(Length::Fill)
        .style(move |theme: &Theme| iced::widget::text::Style {
            color: Some(if error {
                theme.extended_palette().danger.base.color
            } else {
                theme.palette().text.scale_alpha(0.8)
            }),
        })
        .into()
}

fn copy_label(app: PanelView<'_>, label: &'static str, value: &str) -> &'static str {
    use desktop_ui_controls::system_settings_common::help::settings_help_copy_state;
    if app.last_copied_code_hash.is_some()
        && settings_help_copy_state(app.last_copied_code_hash, value).0
            == desktop_assets::assets::Icon::Check
    {
        I18n::new(app.desktop_locale).__("已复制")
    } else {
        label
    }
}

fn copy_button(
    app: PanelView<'_>,
    label: &'static str,
    value: String,
) -> iced::widget::Button<'static, Message> {
    button(text(copy_label(app, label, &value)).size(12))
        .padding([5, 9])
        .style(rounded_action_btn_style)
        .on_press(Message::Copy(value))
}

fn scrolled<'a>(content: Element<'a, Message>, height: u32) -> Element<'a, Message> {
    container(
        scrollable(container(content).padding([0, 7]).width(Length::Fill))
            .direction(Direction::Vertical(Scrollbar::new().width(4).scroller_width(4)))
            .width(Length::Fill)
            .height(Length::Shrink),
    )
    .max_height(height)
    .width(Length::Fill)
    .into()
}

fn field_help(app: PanelView<'_>, key: &'static str, guide: String) -> Element<'static, Message> {
    let i18n = I18n::new(app.desktop_locale);
    let copy = copy_button(app, i18n.__("复制帮助"), format!("{key}\n{guide}"));
    let title = selectable_readonly_text(key, Length::Fill, iced::Font::DEFAULT, &[], i18n);
    let body = selectable_readonly_text(guide, Length::Fill, iced::Font::DEFAULT, &[], i18n);
    settings_hover_help(
        column![
            row![container(title).width(Length::Fill), copy].spacing(6).align_y(Alignment::Center),
            settings_divider(),
            scrolled(body, 236),
        ]
        .spacing(7)
        .into(),
    )
}

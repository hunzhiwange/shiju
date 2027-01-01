use super::*;
use desktop_chat_input::input_panel::layout::composer_toolbar;
use iced::widget::column;
use desktop_ui_controls::text_editor_key_repeat::repeatable_text_editor;

pub(super) fn build_priority_field<'a>(app: PanelView<'a>, is_edit_mode: bool) -> iced::Element<'a, Message> {
    let priority_msg = if is_edit_mode {
        TaskBoardMessage::UpdateEditingTaskPriority
    } else {
        TaskBoardMessage::UpdateDraftPriority
    };
    text_input(
        desktop_i18n::I18n::new(app.desktop_locale).__("1-99999，默认999"),
        &app.task_board_draft.priority,
    )
    .on_input(move |v| Message::TaskBoard(priority_msg(v)))
    .padding(SETTINGS_CONTROL_PADDING)
    .size(SETTINGS_CONTROL_TEXT_SIZE)
    .width(Length::Fill)
    .style(input_style)
    .into()
}



pub(super) fn build_prompt_field<'a>(app: PanelView<'a>) -> iced::Element<'a, Message> {
    let prompt_editor = repeatable_text_editor(app.task_board_prompt_editor)
        .placeholder(desktop_i18n::I18n::new(app.desktop_locale).__("输入大模型提示词..."))
        .on_action(|a| Message::TaskBoard(TaskBoardMessage::PromptEditorAction(a)))
        .size(SETTINGS_CONTROL_TEXT_SIZE)
        .padding(SETTINGS_CONTROL_PADDING)
        .height(Length::Fixed(150.0))
        .style(editor_style);
    let prompt_editor = desktop_ui_controls::selectable_text::with_text_area_menu(
        I18n::new(app.desktop_locale), app.task_board_prompt_editor, prompt_editor,
    );

    label_prompt_field(I18n::new(app.desktop_locale).__("大模型提示词"), prompt_editor)
}

pub(super) fn label_prompt_field<'a, M: 'a>(
    label: &'a str,
    editor: Element<'a, M>,
) -> Element<'a, M> {
    column![input_label(label), editor].spacing(6).width(Length::Fill).into()
}

pub(super) fn build_create_form<'a, M: Clone + 'a>(
    app: PanelView<'a>,
    map: impl Fn(Message) -> M + Copy + 'a,
    prompt: Option<Element<'a, M>>,
) -> Element<'a, M> {
    use iced::widget::scrollable::{Direction, Scrollbar};
    use desktop_ui_controls::system_settings_common::{settings_text_editor, settings_text_input};

    let i18n = I18n::new(app.desktop_locale);
    let title = settings_text_input(i18n.__("任务名称"), &app.task_board_draft.description)
        .id(CREATE_TITLE_INPUT_ID)
        .width(Length::Fill)
        .on_input(|title| Message::TaskBoard(TaskBoardMessage::UpdateDraftDescription(title)));
    let title: Element<'a, Message> =
        column![input_label(i18n.__("任务名称")), title].spacing(6).into();
    let editor = prompt.unwrap_or_else(|| {
        let editor: Element<'a, Message> = settings_text_editor(app.task_board_prompt_editor)
            .placeholder(i18n.__("输入大模型提示词..."))
            .height(184)
            .line_height(1.5)
            .on_action(|action| Message::TaskBoard(TaskBoardMessage::PromptEditorAction(action)))
            .into();
        desktop_ui_controls::selectable_text::with_text_area_menu(i18n, app.task_board_prompt_editor, editor).map(map)
    });
    let fields = column![
        title.map(map),
        label_prompt_field(i18n.__("任务需求"), editor),
    ]
    .spacing(14)
    .width(Length::Fill);
    let body = scrollable(container(fields).padding([0, 7]).width(Length::Fill))
        .direction(Direction::Vertical(
            Scrollbar::new().width(4).scroller_width(4),
        ))
        .width(Length::Fill)
        .height(Length::Fill);

    let priority = row![
        input_label(i18n.__("优先级")),
        container(build_priority_field(app, false)).width(104),
    ]
    .spacing(6)
    .align_y(Alignment::Center);
    let toolbar: Element<'a, Message> = composer_toolbar(row![priority]).into();
    column![body, toolbar.map(map)].spacing(6).height(Length::Fill).into()
}

pub(super) fn build_create_footer(app: PanelView<'_>) -> Element<'_, Message> {
    row![
        container(build_create_options_row(app)).width(Length::Fill),
        build_submit_button(app, false),
    ]
    .spacing(12)
    .align_y(Alignment::Center)
    .into()
}

pub(super) fn build_mode_toggle(app: PanelView<'_>) -> iced::Element<'_, Message> {
    row![
        button(text(desktop_i18n::I18n::new(app.desktop_locale).__("单个任务")).size(13))
            .on_press_maybe(app.import.pending.is_none().then_some(Message::TaskBoard(TaskBoardMessage::ToggleImportMode(false))))
            .padding([6, 12])
            .style(move |theme: &Theme, status| {
                settings_segment_button_style(theme, status, !app.task_board_is_import_mode)
            }),
        button(text(desktop_i18n::I18n::new(app.desktop_locale).__("批量导入")).size(13))
            .on_press_maybe(app.import.pending.is_none().then_some(Message::TaskBoard(TaskBoardMessage::ToggleImportMode(true))))
            .padding([6, 12])
            .style(move |theme: &Theme, status| {
                settings_segment_button_style(theme, status, app.task_board_is_import_mode)
            }),
    ]
    .spacing(8)
    .wrap()
    .into()
}

pub(super) fn build_clear_prompt_checkbox(app: PanelView<'_>) -> iced::Element<'_, Message> {
    checkbox(app.task_board_clear_prompt_after_create)
        .label(I18n::new(app.desktop_locale).__("创建后自动清空提示词"))
        .text_size(13)
        .on_toggle(|enabled| {
            Message::TaskBoard(TaskBoardMessage::ToggleClearPromptAfterCreate(enabled))
        })
        .style(settings_checkbox_style)
        .into()
}

pub(super) fn build_continue_creating_toggle(app: PanelView<'_>) -> iced::Element<'_, Message> {
    desktop_ui_controls::system_settings_common::settings_toggle(!app.task_board_close_after_create)
        .label(I18n::new(app.desktop_locale).__("继续创建"))
        .text_size(13)
        .width(Length::Shrink)
        .on_toggle(|enabled| {
            Message::TaskBoard(TaskBoardMessage::ToggleCloseAfterCreate(!enabled))
        })
        .into()
}

pub(super) fn build_close_after_edit_checkbox(app: PanelView<'_>) -> iced::Element<'_, Message> {
    row![
        checkbox(app.task_board_close_after_edit)
            .on_toggle(|enabled| {
                Message::TaskBoard(TaskBoardMessage::ToggleCloseAfterEdit(enabled))
            })
            .style(settings_checkbox_style),
        text(desktop_i18n::I18n::new(app.desktop_locale).__("编辑后关闭")).size(13),
    ]
    .spacing(8)
    .align_y(Alignment::Center)
    .into()
}

pub(super) fn build_create_options_row(app: PanelView<'_>) -> iced::Element<'_, Message> {
    row![build_continue_creating_toggle(app), build_clear_prompt_checkbox(app)]
        .spacing(16)
        .align_y(Alignment::Center)
        .wrap()
        .into()
}

pub(super) fn build_edit_options_row(app: PanelView<'_>) -> iced::Element<'_, Message> {
    section_block(
        app,
        "编辑行为",
        "保存成功后的面板处理策略。",
        row![build_close_after_edit_checkbox(app)].spacing(16).align_y(Alignment::Center),
    )
}

fn build_submit_button(app: PanelView<'_>, is_edit_mode: bool) -> iced::widget::Button<'static, Message> {
    let (submit_text, submit_msg) = if is_edit_mode {
        if app.task_board_edit_submit_success {
            ("保存成功", TaskBoardMessage::SaveEditingTask)
        } else {
            ("保存修改", TaskBoardMessage::SaveEditingTask)
        }
    } else if app.task_board_is_import_mode {
        (if app.import.pending.is_some() { "正在导入…" } else { "导入任务" }, TaskBoardMessage::ImportTasksSubmitted)
    } else if app.task_board_create_submit_success {
        ("保存成功", TaskBoardMessage::CreateTaskSubmitted)
    } else {
        ("创建任务", TaskBoardMessage::CreateTaskSubmitted)
    };
    let succeeded = if is_edit_mode {
        app.task_board_edit_submit_success
    } else {
        app.task_board_create_submit_success
    };
    let submit_style = if succeeded { button_style_success } else { primary_action_btn_style };
    let enabled = if !is_edit_mode && app.task_board_is_import_mode {
        app.import.pending.is_none() && !app.catalog.loading && !app.catalog.failed
            && !app.task_board_import_editor.is_empty()
    } else {
        is_edit_mode || !app.task_board_draft.description.trim().is_empty()
            || !app.task_board_draft.prompt.trim().is_empty()
    };
    button(text(I18n::new(app.desktop_locale).__(submit_text)).size(14))
        .on_press_maybe(enabled.then_some(Message::TaskBoard(submit_msg)))
        .padding([8, 14])
        .style(submit_style)
}

pub(super) fn build_action_buttons(app: PanelView<'_>, is_edit_mode: bool) -> iced::Element<'static, Message> {
    row![
        button(text(desktop_i18n::I18n::new(app.desktop_locale).__("取消")).size(14))
            .on_press_maybe(app.import.pending.is_none().then_some(Message::TaskBoard(if is_edit_mode {
                TaskBoardMessage::CloseTaskLogs
            } else {
                TaskBoardMessage::CreateTaskCancelled
            })))
            .padding([8, 14])
            .style(rounded_action_btn_style),
        if !is_edit_mode && app.task_board_is_import_mode {
            super::import::import_feedback(app)
        } else {
            Space::new().width(Length::Fill).into()
        },
        build_submit_button(app, is_edit_mode),
    ]
    .spacing(8)
    .align_y(Alignment::Center)
    .width(Length::Fill)
    .into()
}

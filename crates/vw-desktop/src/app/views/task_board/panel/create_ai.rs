use crate::app::components::system_settings_common::{
    SETTINGS_CONTROL_PADDING, SETTINGS_CONTROL_TEXT_SIZE, rounded_action_btn_style,
    settings_checkbox_style, settings_muted_text_style, settings_panel_style,
    settings_pick_list_menu_style, settings_pick_list_style, settings_text_editor,
    settings_text_input,
};
use crate::app::i18n::I18n;
use crate::app::message::TaskBoardMessage;
use crate::app::{App, Message};
use desktop_task_board::creation::{AiEvent, AiPreview, Event, MODEL_PICKER_ID, PREVIEW_TITLE_ID};
use iced::widget::{button, checkbox, column, container, pick_list, row, text};
use iced::{Alignment, Element, Length, Padding};

fn message(action: AiEvent) -> Message {
    TaskBoardMessage::Creation(Event::Ai(action)).into()
}

fn action<'a>(label: &str, value: AiEvent, enabled: bool) -> iced::widget::Button<'a, Message> {
    button(text(label.to_owned()).size(12))
        .padding([6, 10])
        .style(rounded_action_btn_style)
        .on_press_maybe(enabled.then(|| message(value)))
}

pub(super) fn controls(app: &App, i18n: I18n) -> Element<'_, Message> {
    let create = &app.task_board.create;
    let mode = action(
        i18n.__(if create.ai.is_some() { "切换到手动" } else { "切换到智能体" }),
        AiEvent::UseAgent(create.ai.is_none()),
        !create.submitting,
    );
    let controls = row![mode].align_y(Alignment::Center).spacing(8);
    let Some(ai) = &create.ai else {
        return controls.into();
    };
    if ai.preview.is_some() || ai.generation.is_some() {
        return controls
            .push(action(
                i18n.__(if ai.preview.is_some() { "返回起草" } else { "取消生成" }),
                AiEvent::CancelDraft,
                !create.submitting,
            ))
            .wrap()
            .into();
    }
    if create.project_path.is_none() {
        return controls.into();
    }
    let controls = if ai.directory_request.is_some() {
        controls.push(text(i18n.__("加载中…")).size(12).style(settings_muted_text_style))
    } else if let Some(directory) = &ai.directory {
        let mut controls = controls
            .push(
                pick_list(directory.agents.as_slice(), Some(&directory.selected), |agent| {
                    message(AiEvent::PickAgent(agent.id))
                })
                .padding(SETTINGS_CONTROL_PADDING)
                .text_size(SETTINGS_CONTROL_TEXT_SIZE)
                .style(settings_pick_list_style)
                .menu_style(settings_pick_list_menu_style),
            )
            .push(
                ai.model
                    .view(directory.model_context(), i18n, MODEL_PICKER_ID)
                    .map(|action| message(AiEvent::Model(action))),
            );
        if directory.models.is_none()
            || directory.acp_backend.is_some() && directory.acp_sources.is_none()
        {
            controls = controls.push(action(i18n.__("重试"), AiEvent::ReloadDirectory, true));
        }
        controls
    } else {
        controls.push(action(i18n.__("重试"), AiEvent::ReloadDirectory, true))
    };
    controls
        .push(
            checkbox(ai.use_plan_skill)
                .label(i18n.__("使用 @create task plans"))
                .style(settings_checkbox_style)
                .text_size(12)
                .on_toggle(|enabled| message(AiEvent::UsePlanSkill(enabled))),
        )
        .wrap()
        .into()
}

pub(super) fn preview<'a>(
    i18n: I18n,
    draft: &'a AiPreview,
    enabled: bool,
    title_color: Element<'a, Message>,
) -> Element<'a, Message> {
    node(i18n, draft, Vec::new(), enabled, Some(title_color))
}

fn node<'a>(
    i18n: I18n,
    draft: &'a AiPreview,
    path: Vec<usize>,
    enabled: bool,
    title_color: Option<Element<'a, Message>>,
) -> Element<'a, Message> {
    let heading = if path.is_empty() {
        i18n.__("主任务").to_owned()
    } else {
        let number = path.iter().map(|index| (index + 1).to_string()).collect::<Vec<_>>().join(".");
        match draft.phase {
            Some(phase) => format!("{} {number} · {} {phase}", i18n.__("子任务"), i18n.__("阶段")),
            None => format!("{} {number}", i18n.__("子任务")),
        }
    };
    let title_path = path.clone();
    let mut title = settings_text_input(i18n.__("任务名称"), &draft.title).on_input_maybe(
        enabled.then_some(move |value| message(AiEvent::EditTitle(title_path.clone(), value))),
    );
    if path.is_empty() {
        title = title.id(PREVIEW_TITLE_ID);
    }
    let title_row =
        row![title.width(Length::Fill)].extend(title_color).align_y(Alignment::Center).spacing(8);
    let body_path = path.clone();
    let editor = settings_text_editor(&draft.description).height(96);
    let editor = if enabled {
        editor.on_action(move |action| message(AiEvent::EditDescription(body_path.clone(), action)))
    } else {
        editor
    };
    let card = container(column![text(heading).size(13), title_row, editor].spacing(6))
        .padding(8)
        .width(Length::Fill)
        .style(settings_panel_style);
    column![card]
        .extend(draft.children.iter().enumerate().map(|(index, child)| {
            let mut child_path = path.clone();
            child_path.push(index);
            container(node(i18n, child, child_path, enabled, None))
                .padding(Padding::ZERO.left(9))
                .into()
        }))
        .spacing(8)
        .into()
}

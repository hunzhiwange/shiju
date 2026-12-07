use crate::app::components::system_settings_common::{
    SETTINGS_CONTROL_PADDING, SETTINGS_CONTROL_TEXT_SIZE, rounded_action_btn_style,
    settings_checkbox_style, settings_muted_text_style, settings_panel_style,
    settings_pick_list_menu_style, settings_pick_list_style, settings_segment_button_style,
    settings_text_editor,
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

pub(super) fn controls(app: &App, i18n: I18n, advanced: bool) -> Element<'_, Message> {
    let create = &app.task_board.create;
    let segment = |agent, label: &'static str| {
        let selected = create.ai.is_some() == agent;
        button(text(label).size(12))
            .padding([6, 10])
            .style(move |theme, status| settings_segment_button_style(theme, status, selected))
            .on_press_maybe(
                (!selected && !create.submitting).then(|| message(AiEvent::UseAgent(agent))),
            )
    };
    let controls = row![segment(false, i18n.__("手动创建")), segment(true, i18n.__("智能体起草"))]
        .align_y(Alignment::Center)
        .spacing(8);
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
    if !advanced && !ai.model.open {
        if ai.directory_request.is_some() {
            return controls
                .push(text(i18n.__("加载中…")).size(12).style(settings_muted_text_style))
                .wrap()
                .into();
        }
        let Some(directory) = &ai.directory else {
            return controls
                .push(action(i18n.__("重试"), AiEvent::ReloadDirectory, true))
                .wrap()
                .into();
        };
        let mut summary = vec![directory.selected.label.as_str()];
        let model = match ai.model.model.as_ref() {
            Some(selection)
                if selection.source
                    == vw_api_acp_model::acp_model_source::AcpModelSource::CliLocal =>
            {
                i18n.__("智能体原生模型")
            }
            Some(selection) => selection.model.as_deref().unwrap_or(i18n.__("选择模型")),
            None if directory.acp_backend.is_some() => i18n.__("选择模型"),
            None => directory.default_model.as_deref().unwrap_or(i18n.__("默认模型")),
        };
        summary.push(model);
        let effort = ai.model.reasoning_effort.map(|effort| {
            let level = desktop_chat_input::input_panel::reasoning_selector::localized_reasoning_effort_label(
                i18n, Some(effort),
            );
            format!("{} {level}", i18n.__("推理强度"))
        });
        summary.extend(effort.as_deref());
        if ai.use_plan_skill {
            summary.push(i18n.__("使用 @create task plans"));
        }
        let controls = controls.push(
            text(summary.join(" · "))
                .size(12)
                .wrapping(text::Wrapping::WordOrGlyph)
                .style(settings_muted_text_style),
        );
        return if ai.model.can_submit(directory.model_context()) {
            controls
        } else if directory.models.is_none()
            || directory.acp_backend.is_some() && directory.acp_sources.is_none()
        {
            controls.push(action(i18n.__("重试"), AiEvent::ReloadDirectory, true))
        } else {
            controls.push(
                text(i18n.__("请在高级模式中检查模型设置"))
                    .size(12)
                    .style(settings_muted_text_style),
            )
        }
        .wrap()
        .into();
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
    title_color: Option<Element<'a, Message>>,
) -> Element<'a, Message> {
    node(i18n, draft, Vec::new(), enabled, title_color)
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

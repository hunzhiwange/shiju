use crate::app::components::system_settings_common::{
    icon_svg, rounded_action_btn_style, settings_muted_text_style, settings_panel_style,
    settings_text_editor, settings_text_input,
};
use crate::app::i18n::I18n;
use crate::app::message::TaskBoardMessage;
use crate::app::{App, Message};
use desktop_assets::assets::Icon;
use desktop_chat_input::input_panel::{
    agent_models::Agents,
    composer::{Composer, Toolbar, focusable_trigger},
    execution_model_picker::Action as ModelAction,
    panel::{AgentPickerAction, composer_icon_toggle},
    surface_styles::BOTTOM_BAR_ICON_SIZE,
};
use desktop_chat_tools::state::SessionToolSelectorTab;
use desktop_task_board::creation::{AiEvent, AiPreview, Event, MODEL_PICKER_ID, PREVIEW_TITLE_ID};
use desktop_task_board::detail::reply::ReferenceKind;
use iced::widget::{button, column, container, row, text};
use iced::{Alignment, Element, Length, Padding};

pub(super) const PLAN_SKILL_TOGGLE_ID: &str = "task-create-plan-skill";

#[path = "create_references.rs"]
mod references;

fn message(action: AiEvent) -> Message {
    TaskBoardMessage::Creation(Event::Ai(action)).into()
}

fn action<'a>(label: &str, value: AiEvent, enabled: bool) -> iced::widget::Button<'a, Message> {
    button(text(label.to_owned()).size(12))
        .padding([6, 10])
        .style(rounded_action_btn_style)
        .on_press_maybe(enabled.then(|| message(value)))
}

pub(super) fn configure_composer<'a>(
    app: &'a App,
    i18n: I18n,
    composer: &mut Composer<'a, Message>,
) {
    let create = &app.task_board.create;
    let Some(ai) = &create.ai else { return };
    if ai.preview.is_some() || ai.generation.is_some() {
        let cancel = action(
            i18n.__(if ai.preview.is_some() { "返回起草" } else { "取消生成" }),
            AiEvent::CancelDraft,
            !create.submitting,
        );
        let summary = ai.directory.as_ref().and_then(|directory| {
            let selection = ai.model.model.as_ref()?;
            let label = if selection.source
                == vw_api_acp_model::acp_model_source::AcpModelSource::CliLocal
            {
                ai.model.native_summary(i18n).0
            } else {
                selection.model.clone()?
            };
            let label =
                format!("{} · {} · {label}", i18n.__("智能体起草"), directory.selected.label);
            Some(
                container(
                    desktop_ui_controls::single_line_label::SingleLineLabel::new(label, 12.0)
                        .shrink(),
                )
                .max_width(220)
                .into(),
            )
        });
        composer.toolbar = Toolbar::desktop(None, [cancel.into()], summary);
        return;
    }
    let has_project = create.project_path.is_some();
    let toggle_plan = (has_project && !create.submitting)
        .then(|| message(AiEvent::UsePlanSkill(!ai.use_plan_skill)));
    let plan = composer_icon_toggle(
        icon_svg(Icon::ClipboardCheck, BOTTOM_BAR_ICON_SIZE),
        i18n.__("使用计划技能创建"),
        ai.use_plan_skill,
        toggle_plan.clone(),
    );
    let plan = match toggle_plan {
        Some(toggle) => focusable_trigger(plan, PLAN_SKILL_TOGGLE_ID.into(), toggle),
        None => plan,
    };
    let mut model = None;
    let mut status = None;
    if ai.directory_request.is_some() && ai.model.open {
        model = Some(Agents::loading(
            i18n,
            MODEL_PICKER_ID,
            ai.selected_agent.clone().unwrap_or_default(),
            message(AiEvent::Model(ModelAction::Close)),
        ));
    } else if ai.directory_request.is_some() {
        status = Some(text(i18n.__("加载中…")).size(12).style(settings_muted_text_style).into());
    } else if let Some(directory) = &ai.directory {
        let agents = Agents::new(super::super::agent_choices(
            app,
            i18n,
            directory.agents.iter().cloned(),
            &directory.selected.id,
            |id| message(AiEvent::PickAgent(id)),
        ))
        .search(&ai.agent_picker.query, |query| {
            message(AiEvent::AgentPicker(AgentPickerAction::Search(query)))
        })
        .configure(super::super::configure_composer_agent(message(AiEvent::Model(
            ModelAction::Close,
        ))));
        model = Some(ai.model.view_with_agents(
            directory.model_context(),
            i18n,
            MODEL_PICKER_ID,
            Some(agents),
            |action| message(AiEvent::Model(action)),
        ));
        if directory.models.is_none()
            || directory.acp_backend.is_some() && directory.acp_sources.is_none()
            || !ai.references.catalog.unavailable.is_empty()
        {
            status = Some(action(i18n.__("重试"), AiEvent::ReloadDirectory, true).into());
        }
    } else if has_project {
        status = Some(action(i18n.__("重试"), AiEvent::ReloadDirectory, true).into());
    }
    let pickers = [
        (ReferenceKind::Tool, SessionToolSelectorTab::Tools),
        (ReferenceKind::Skill, SessionToolSelectorTab::Skills),
    ]
    .map(|(kind, tab)| references::direct(i18n, ai, has_project, kind, tab));
    let pick_attachment = (!cfg!(target_arch = "wasm32")
        && !create.submitting
        && create.attachment_request.is_none())
    .then(|| TaskBoardMessage::Creation(Event::PickAttachments).into());
    composer.toolbar = Toolbar::desktop(
        Some(references::add(i18n, ai, has_project, pick_attachment)),
        pickers.into_iter().chain(has_project.then_some(plan)).chain(status),
        model,
    );
    composer.context_card = references::context_card(i18n, ai, &composer.appearance.chrome);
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
    let editor = desktop_ui_controls::selectable_text::with_text_area_menu(
        i18n, &draft.description, editor,
    );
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

use desktop_chat_input::input_panel::{
    composer::{Composer, Toolbar},
    composer_icons::ComposerIcon,
    model_views::fixed_model,
    panel::composer_agent_button,
    send_controls::composer_action_button,
    surface_styles::BOTTOM_BAR_ICON_SIZE,
};
use desktop_ui_controls::system_settings_common::settings_muted_text_style;
use iced::{Element, widget::text};
use vw_api_types::cli_workbench::{
    AcpModelSource, CliWorkbenchTarget, MAX_WORKBENCH_MESSAGE_BYTES,
};

use super::{
    App, Message, Project, SessionKey, Tab, Workbench, composer_context, update::Action, view::View,
};
use crate::app::components::input_panel::{composer_appearance, fixed_project};

pub(super) fn client_model(i18n: desktop_i18n::I18n, tab: &Tab) -> Option<(&str, &'static str)> {
    if tab.session.acp_model_source != Some(AcpModelSource::SessionModel) {
        return None;
    }
    let model = tab.session.acp_model.as_deref().or_else(|| tab.conversation.model())?;
    let effort =
        desktop_chat_input::input_panel::reasoning_selector::localized_reasoning_effort_label(
            i18n,
            tab.session.reasoning_effort,
        );
    Some((model, effort))
}

pub(super) fn view<'a>(
    app: &'a App,
    ui: View,
    state: &Workbench,
    project: &'a Project,
    key: &SessionKey,
    tab: &'a Tab,
) -> Element<'a, Message> {
    let editable = !project.disconnected && tab.can_edit_reply();
    let appearance = composer_appearance(app);
    let placeholder = if tab.conversation.has_messages() || !tab.turns.is_empty() {
        "继续回复…"
    } else {
        "今天想做什么？@ 引用文件，/ 查找技能"
    };
    let parts = composer_context::parts(app, ui, key, tab, placeholder, editable, &appearance);
    #[cfg(not(target_arch = "wasm32"))]
    let (editor, microphone) = super::voice::controls(app, ui, key, tab, parts.editor, editable);
    #[cfg(target_arch = "wasm32")]
    let (editor, microphone) = (parts.editor, None::<Element<'_, Message>>);
    #[cfg(not(target_arch = "wasm32"))]
    let recording = super::voice::recording(app, tab);
    #[cfg(target_arch = "wasm32")]
    let recording = false;

    let draft = tab.reply_context.message_text(&tab.reply);
    let too_long = draft.len() > MAX_WORKBENCH_MESSAGE_BYTES;
    let send = (editable && tab.can_send() && !recording && !draft.is_empty() && !too_long)
        .then(|| ui.msg(Action::SendReply(key.clone())));
    let send = composer_action_button(
        ComposerIcon::Send.svg(BOTTOM_BAR_ICON_SIZE),
        ui.label("发送消息"),
        send,
    );
    let agent = match &tab.session.target {
        CliWorkbenchTarget::Acp { agent } => {
            let profile = state.agents.iter().find(|profile| &profile.key == agent);
            let label = profile.map_or(agent.as_str(), |profile| profile.label());
            let backend = profile
                .and_then(|profile| profile.matching_backend(None))
                .or_else(|| agent.strip_prefix("acp-"));
            Some(composer_agent_button(
                false,
                desktop_chat_tools::text_layout::truncate_chars(label, 25),
                backend,
                None,
                None,
            ))
        }
        _ => None,
    };
    let source = tab.session.acp_model_source;
    let i18n = crate::app::i18n::I18n::new(app.general_settings.desktop_locale);
    let client = client_model(i18n, tab);
    let model = client.map(|(model, _)| model).or_else(|| tab.conversation.model());
    let selected_model = (source.is_some() || model.is_some()).then(|| {
        fixed_model(
            i18n,
            &app.model_settings.providers,
            source == Some(AcpModelSource::CliLocal),
            model,
            client.map(|(_, effort)| effort),
        )
    });

    let selected_model = if let Some(backend) = super::native::backend(state, tab)
        && editable && (tab.can_send() || tab.native_picker.native_pending())
    {
        let key = key.clone();
        Some(tab.native_picker.view(
            super::native::context(backend), i18n, &super::native::control_id(tab),
        ).map(move |action| ui.msg(Action::SessionNative(key.clone(), action))))
    } else {
        selected_model
    };
    let mut composer = Composer::new(editor, appearance);
    composer.toolbar = Toolbar::desktop(
        parts.attachment,
        [agent, parts.skills].into_iter().flatten(),
        selected_model.into_iter().chain(microphone).chain([send]),
    );
    composer.attachment_strip = parts.attachment_strip;
    composer.file_refs = parts.file_refs;
    composer.context_card = parts.context_card;
    composer.context.push(fixed_project(app, &project.name, &project.directory));
    let notice = if tab.reply_pending() {
        Some("正在发送消息…")
    } else if !editable {
        Some("当前无法继续回复")
    } else if too_long {
        Some("工作台消息过长")
    } else {
        None
    };
    if let Some(notice) = notice {
        composer
            .context
            .push(text(ui.label(notice)).size(12).style(settings_muted_text_style).into());
    }
    composer.view().into()
}

pub(super) fn collaboration_editor<'a>(
    app: &App,
    ui: View,
    token: iced::widget::Id,
    content: &'a iced::widget::text_editor::Content,
    draft: &'a session_ui_types::CollaborationDraft,
) -> Element<'a, Message> {
    use desktop_chat_input::input_panel::{
        input_editor::ComposerEditor, slice_message::Message as Input,
    };

    let field = ComposerEditor::new(content);
    let editor = field
        .plain_field(&composer_appearance(app), false)
        .id(token.clone())
        .placeholder(ui.label("协作任务"))
        .on_action(Input::InputEditorAction);
    field
        .view_with_agents(editor.into(), draft)
        .map(move |event| composer_context::collaboration_input(ui, token.clone(), event))
}

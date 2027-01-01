use super::reasoning_selector::session_reasoning;
use crate::app::state::MAIN_AGENT_KEY;
use crate::app::{App, Message, message};
use desktop_chat_input::input_panel::acp_options::reasoning_effort_option;
use desktop_chat_input::input_panel::agent_models::{AgentBadge, Agents};
use desktop_chat_input::input_panel::execution_model_picker::{Action, Picker};
use desktop_chat_input::input_panel::model_popover::model_toggle_label;
use desktop_chat_input::input_panel::model_views as shared;
use desktop_chat_input::input_panel::reasoning_message;
use desktop_chat_input::input_panel::reasoning_selector::{
    reasoning_effort_control, selected_effort_label,
};
use desktop_chat_tools::tool_selector::{AgentChoice, AgentPresentation, agent_presentation};
use iced::Element;
use vw_api_acp_model::acp_model_source::AcpModelSource;

pub(super) fn native_picker(runtime: &crate::app::state::SessionRuntimeState) -> Picker {
    let options = &runtime.acp_options_state;
    Picker::for_chat(&options.native, &options.native_query)
}

pub(super) fn emit_native(action: Action) -> Message {
    match action {
        Action::Native(action) => Message::Chat(Box::new(message::ChatMessage::AcpNative(action))),
        Action::Search(query) => Message::Chat(Box::new(message::ChatMessage::AcpNativeSearch(query))),
        Action::Close => Message::View(Box::new(message::ViewMessage::CloseModelPopover)),
        _ => Message::None,
    }
}

fn emit(action: shared::Action) -> Message {
    match action {
        shared::Action::ToggleModelPopover => {
            Message::View(Box::new(message::ViewMessage::ToggleModelPopover))
        }
        shared::Action::ModelQueryChanged(value) => {
            Message::Settings(Box::new(message::SettingsMessage::ModelQueryChanged(value)))
        }
        shared::Action::ToggleInputModelProvider(value) => {
            Message::View(Box::new(message::ViewMessage::ToggleInputModelProvider(value)))
        }
        shared::Action::ModelSelected(value) => {
            Message::Chat(Box::new(message::ChatMessage::ModelSelected(value)))
        }
        shared::Action::OpenSystemSettingsModelDetail(provider, model) => Message::View(Box::new(
            model_settings_action(shared::ModelSettingsAction::Detail(provider, model)),
        )),
        shared::Action::ManageModels => {
            Message::View(Box::new(model_settings_action(shared::ModelSettingsAction::ManageModels)))
        }
        shared::Action::ConnectProvider => {
            Message::View(Box::new(model_settings_action(shared::ModelSettingsAction::ConnectProvider)))
        }
    }
}

pub(crate) fn model_settings_action(action: shared::ModelSettingsAction) -> message::ViewMessage {
    use crate::app::components::system_settings::SystemTab;
    use message::ViewMessage;

    match action {
        shared::ModelSettingsAction::Detail(provider, model) => {
            ViewMessage::OpenSystemSettingsModelDetail(provider, model)
        }
        shared::ModelSettingsAction::ManageModels => {
            ViewMessage::OpenSystemSettingsTab(SystemTab::Models)
        }
        shared::ModelSettingsAction::ConnectProvider => {
            ViewMessage::OpenSystemSettingsTab(SystemTab::Providers)
        }
    }
}
#[cfg(test)]
pub fn model_toggle_button(app: &App, model: &str, expanded: bool) -> Element<'static, Message> {
    model_button(app, super::ComposerPane::active(app), model, app.forced_draft_model().is_some(), expanded, false)
}

pub(super) fn model_button(
    app: &App,
    pane: super::ComposerPane<'_>,
    model: &str,
    forced: bool,
    expanded: bool,
    compact: bool,
) -> Element<'static, Message> {
    let i18n = crate::app::i18n::I18n::new(app.general_settings.desktop_locale);
    let runtime = pane.runtime;
    let key = runtime.and_then(|runtime| runtime.agent.as_deref()).unwrap_or(MAIN_AGENT_KEY);
    let profile = app.agents_settings.entries.iter().find(|entry| entry.key == key);
    let label = runtime.and_then(|runtime| runtime.employee_chat_label()).unwrap_or_else(|| {
        let label = runtime
            .and_then(|runtime| runtime.agent_label.as_deref())
            .or_else(|| profile.map(|entry| entry.label.as_str()))
            .unwrap_or_else(|| if key == MAIN_AGENT_KEY { "主智能体" } else { key });
        i18n.__(label).to_owned()
    });
    let icon = if let Some(portrait) = runtime.and_then(|runtime| runtime.employee_portrait.clone()) {
        iced::widget::image(portrait).width(18).height(18).into()
    } else {
        let backend = runtime.and_then(|runtime| runtime.acp_agent.clone());
        AgentPresentation {
            profile_icon: profile.and_then(|entry| entry.icon.clone()),
            backend_icon: backend
                .as_ref()
                .and_then(|backend| app.acp_settings.icons.get(backend).cloned()),
            backend,
            ..Default::default()
        }
        .icon(key)
    };
    if runtime.is_some_and(|runtime| runtime.is_employee_chat()) {
        return shared::composer_model_button(
            Some(label),
            icon,
            i18n.__("智能体原生模型").to_owned(),
            None,
            compact,
            expanded,
            emit(shared::Action::ToggleModelPopover),
        );
    }
    let acp = runtime.filter(|runtime| runtime.acp_agent.is_some());
    let cli_local = !forced
        && acp.is_some_and(|runtime| runtime.acp_model_source == AcpModelSource::CliLocal);
    if let Some(runtime) = acp.filter(|_| cli_local) {
        return shared::native_model_button(
            &native_picker(runtime),
            Some(AgentBadge { icon, label }),
            i18n,
            compact,
            expanded,
            emit(shared::Action::ToggleModelPopover),
        );
    }
    let reasoning_label = if let Some(state) = super::reasoning_selector::reasoning_for_runtime(app, model, runtime) {
        Some(selected_effort_label(i18n, &state.options, state.current))
    } else if let Some(runtime) = acp {
        pane.session
            .and_then(|_| reasoning_effort_option(&runtime.acp_options_state.options))
            .and_then(|option| option.choices.iter().find(|choice| choice.id == option.current))
            .map(|choice| choice.name.as_str())
    } else {
        None
    };
    let model_label = if model.is_empty() {
        i18n.__("选择模型").to_owned()
    } else {
        model_toggle_label(&app.model_settings.providers, model)
    };
    shared::composer_model_button(
        Some(label),
        icon,
        model_label,
        reasoning_label,
        compact,
        expanded,
        emit(shared::Action::ToggleModelPopover),
    )
}

pub fn model_popover_content<'a>(app: &'a App, model: &str) -> Element<'a, Message> {
    use message::{ChatMessage, ViewMessage};
    let runtime = app.current_session_runtime();
    let started = app.current_session_has_started();
    let i18n = crate::app::i18n::I18n::new(app.general_settings.desktop_locale);
    let key = runtime.agent.as_deref().unwrap_or(MAIN_AGENT_KEY);
    let choices = app
        .agents_settings
        .entries
        .iter()
        .filter(|entry| entry.visible_in_ui() && entry.can_start_session())
        .map(|entry| AgentChoice {
            key: entry.key.clone(),
            label: i18n.__(&entry.label).to_owned(),
            presentation: agent_presentation(
                i18n,
                entry,
                runtime.acp_agent.is_none(),
                &app.acp_settings.installed,
                &app.acp_settings.icons,
            ),
            selected: entry.key == key,
            on_pick: Some(Message::Chat(Box::new(ChatMessage::SessionAgentSelected(
                (entry.key != MAIN_AGENT_KEY).then(|| entry.key.clone()),
            )))),
        });
    let agents = Agents::new(choices)
        .locked(started)
        .search(runtime.tool_selector.query(), |query| {
            Message::Chat(Box::new(ChatMessage::SessionToolSelectorSearchChanged(query)))
        })
        .configure(Message::Batch(vec![
            Message::View(Box::new(ViewMessage::ClosePopovers)),
            Message::View(Box::new(ViewMessage::OpenAgentManagement(None))),
        ]));
    agents.panel(i18n, "chat", model_column(app, &runtime, model, started, i18n))
}

fn model_column<'a>(
    app: &'a App,
    runtime: &crate::app::state::SessionRuntimeState,
    model: &str,
    started: bool,
    i18n: crate::app::i18n::I18n,
) -> Element<'a, Message> {
    if runtime.is_employee_chat() {
        return iced::widget::container(iced::widget::text(i18n.__("智能体原生模型")).size(13))
            .padding(14)
            .into();
    }
    let forced = app.forced_draft_model();
    let model = forced.as_deref().unwrap_or(model);
    let options = super::acp_options::state(app, runtime);
    let can_select = shared::can_select_model(&options, started);
    let input = shared::ModelPopoverInput {
        settings: &app.model_settings,
        i18n,
        cli_local: runtime.acp_agent.is_some()
            && runtime.acp_model_source == AcpModelSource::CliLocal,
        started,
        can_select,
        is_acp: runtime.acp_agent.is_some(),
    };
    if input.cli_local && forced.is_none() {
        let permissions = desktop_chat_input::input_panel::acp_options::session_permissions(
            &options,
            super::acp_options::can_change_permissions(app, runtime),
            super::send_controls::map,
        );
        return native_picker(runtime).native_popover(
            i18n,
            "chat",
            can_select,
            Some(super::acp_options::source_switch(app, runtime)),
            Some(permissions),
            emit_native,
        );
    }
    let reasoning = session_reasoning(app, model)
        .map(|state| {
            reasoning_effort_control(
                i18n,
                app.session_state.active_session_id.as_deref(),
                model,
                &state.options,
                state.current,
            )
            .map(|reasoning_message::Message::Selected(value)| {
                Message::Chat(Box::new(message::ChatMessage::ReasoningEffortSelected(value)))
            })
        })
        .or_else(|| {
            if input.is_acp { super::acp_options::reasoning_control(app, runtime) } else { None }
        });
    if forced.is_some() {
        let (icon, label) =
            shared::model_toggle_content(i18n, &app.model_settings.providers, false, model);
        return iced::widget::container(
            iced::widget::column![
                reasoning,
                iced::widget::row![icon, iced::widget::text(label).size(14)]
                    .spacing(7)
                    .align_y(iced::Alignment::Center),
                iced::widget::text(i18n.__("当前模型由智能体配置固定"))
                    .size(12)
                    .style(super::super::system_settings_common::settings_muted_text_style),
            ]
            .spacing(10),
        )
        .padding(10)
        .width(iced::Length::Fill)
        .into();
    }
    shared::model_column(
        input,
        model,
        super::acp_options::source_switch(app, runtime),
        reasoning,
        emit,
    )
}

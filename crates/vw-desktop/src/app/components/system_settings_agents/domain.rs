use crate::app::message::settings::{
    AcpMessage, AgentConfigTabMessage, McpMessage, SettingsMessage,
};
use crate::app::state::AgentConfigTab;
use crate::app::{App, Message};
use desktop_settings_agents::{
    self as domain,
    message::{AcpMessage as LocalAcp, Event},
};

pub(in crate::app::components) fn event(event: Event) -> Message {
    match event {
        Event::OpenUrlExternal(url) => {
            Message::View(Box::new(crate::app::message::ViewMessage::OpenUrlExternal(url)))
        }
        Event::AppendText(text) => {
            Message::Chat(Box::new(crate::app::message::ChatMessage::AppendText(text)))
        }
        Event::CopyText(text) => Message::CopyCode(text),
        Event::ManageNativeCli(product) => super::super::system_settings_acp::cli::message(
            super::super::system_settings_acp::cli::Event::Open(product),
        ),
        Event::OpenThirdPartyAgents => {
            Message::View(Box::new(crate::app::message::ViewMessage::OpenThirdPartyAgents))
        }
        Event::OpenGatewaySettings => Message::View(Box::new(
            crate::app::message::ViewMessage::OpenSystemSettingsTarget(
                crate::app::components::system_settings_search::SystemSettingsSearchTarget::Gateway(
                    desktop_settings_network::state::GatewaySettingsTab::Config,
                ),
            ),
        )),
        Event::Selection(session, index, text_index, text) => desktop_ui_controls::selectable_text::markdown_selection::SelectionMessage::selection(session, index, text_index, text),
        Event::None => Message::None,
        Event::RefreshMcp => Message::Settings(Box::new(SettingsMessage::Mcp(McpMessage::InspectRefresh))),
        Event::OpenMcp => Message::Settings(Box::new(SettingsMessage::AgentConfigTab(
            AgentConfigTabMessage::Selected(AgentConfigTab::Mcp),
        ))),
        Event::Agents(value) => Message::Settings(Box::new(SettingsMessage::Agents(value))),
        Event::Acp(value) => Message::Settings(Box::new(SettingsMessage::Acp(match value {
            LocalAcp::Python(message) => AcpMessage::Python(message),
            LocalAcp::InstallFilterChanged(filter) => AcpMessage::InstallFilterChanged(filter),
            LocalAcp::CatalogQueryChanged(query) => AcpMessage::CatalogQueryChanged(query),
            LocalAcp::StartDiagnostic => AcpMessage::StartDiagnostic,
            LocalAcp::TestAgent(v0) => AcpMessage::TestAgent(v0),
            LocalAcp::InstallAgent(v0) => AcpMessage::InstallAgent(v0),
            LocalAcp::CancelInstall => AcpMessage::CancelInstall,
            LocalAcp::SelectAgent(agent) => AcpMessage::SelectAgent(agent),
            LocalAcp::ToggleNativeModelHelp(agent) => AcpMessage::ToggleNativeModelHelp(agent),
            LocalAcp::ToggleInstallDetails(agent) => AcpMessage::ToggleInstallDetails(agent),
            LocalAcp::CheckUpstream(agent) => AcpMessage::CheckUpstream(agent),
            LocalAcp::CancelDiagnostic => AcpMessage::CancelDiagnostic,
            LocalAcp::EditAgent(v0) => AcpMessage::EditAgent(v0),
            LocalAcp::CancelEditor => AcpMessage::CancelEditor,
            LocalAcp::IconPicker(open) => AcpMessage::IconPicker(open),
            LocalAcp::IconChanged(icon) => AcpMessage::IconChanged(icon),
            LocalAcp::RestoreDefaultArguments => AcpMessage::RestoreDefaultArguments,
            LocalAcp::RestoreDefaultEnvironment => AcpMessage::RestoreDefaultEnvironment,
            LocalAcp::ArgumentChanged(v0, v1) => AcpMessage::ArgumentChanged(v0, v1),
            LocalAcp::AddArgument => AcpMessage::AddArgument,
            LocalAcp::RemoveArgument(v0) => AcpMessage::RemoveArgument(v0),
            LocalAcp::EnvironmentChanged(v0, v1, v2) => AcpMessage::EnvironmentChanged(v0, v1, v2),
            LocalAcp::AddEnvironment => AcpMessage::AddEnvironment,
            LocalAcp::RemoveEnvironment(v0) => AcpMessage::RemoveEnvironment(v0),
            LocalAcp::Refresh => AcpMessage::Refresh,
            LocalAcp::NewAgentPanelToggled => AcpMessage::NewAgentPanelToggled,
            LocalAcp::NewAgentNameChanged(v0) => AcpMessage::NewAgentNameChanged(v0),
            LocalAcp::NewAgentCommandChanged(v0) => AcpMessage::NewAgentCommandChanged(v0),
            LocalAcp::AddAgent => AcpMessage::AddAgent,
            LocalAcp::CopyCommand { agent, command } => AcpMessage::CopyCommand { agent, command },
            LocalAcp::CopyInstallReport { agent, content } => {
                AcpMessage::CopyInstallReport { agent, content }
            }
            LocalAcp::SetEnabled { agent, enabled } => AcpMessage::SetEnabled { agent, enabled },
        }))),
    }
}

pub(in crate::app::components) fn defaults_input<'a>(
    app: &'a App,
    draft: &domain::state::DelegateAgentSettingsEntry,
) -> domain::defaults::Input<'a> {
    domain::defaults::catalog_input(
        &app.agents_settings,
        app.general_settings.desktop_locale,
        &app.appearance.app_theme,
        help,
        &draft.runtime,
        app.mcp_settings.inspect.as_ref(),
        app.mcp_settings.inspect_loading,
        app.mcp_settings.inspect_error.as_ref(),
    )
}

pub(in crate::app::components) fn catalog_input(app: &App) -> domain::catalog::Input<'_> {
    let state = &app.agents_settings;
    domain::catalog::Input {
        locale: app.general_settings.desktop_locale,
        entries: &state.entries,
        selected_agent: &state.selected_agent,
        catalog_filter: state.catalog_filter,
        catalog_query: &state.catalog_query,
        catalog_busy: state.catalog_busy,
        save_in_flight: state.save_in_flight,
        profile_saving: state.profile_saving,
        dirty: state.dirty,
        diagnostic_results: &app.acp_settings.diagnostic_results,
        new_session_creating: app.workspace_state.new_session_creating,
        acp_icons: &app.acp_settings.icons,
    }
}

pub(in crate::app::components) fn acp_input(app: &App) -> domain::acp_view::Input<'_> {
    domain::acp_view::Input {
        help,
        state: &app.acp_settings,
        locale: app.general_settings.desktop_locale,
        theme: &app.appearance.app_theme,
        frame: app.status_animation_frame,
        last_copied_code_hash: app.clipboard_state.last_copied_code_hash,
        employee_icon: app.agents_settings.entries.iter()
            .find(|entry| entry.key == domain::acp::EMPLOYEE_ACP_PROFILE)
            .and_then(|entry| entry.icon.as_deref()),
    }
}

pub(in crate::app::components) fn help<'a>(
    i18n: desktop_i18n::I18n,
    theme: Option<&iced::Theme>,
    title: &'a str,
    description: std::borrow::Cow<'a, str>,
) -> iced::Element<'a, Event> {
    crate::app::components::chat_panel::message_view::selectable_titled_text(
        title,
        description,
        theme.map(|theme| theme.palette().text),
        i18n,
    )
    .map(|message| match message {
        Message::CopyCode(text) => Event::CopyText(text),
        Message::None => Event::None,
        Message::View(view) => match *view {
            crate::app::message::ViewMessage::OpenUrlExternal(url) => Event::OpenUrlExternal(url),
            _ => unreachable!("plain selectable help emitted an unsupported action"),
        },
        Message::Chat(chat) => match *chat {
            crate::app::message::ChatMessage::AppendText(text) => Event::AppendText(text),
            _ => unreachable!("plain selectable help emitted an unsupported action"),
        },
        _ => unreachable!("plain selectable help emitted an unsupported action"),
    })
}

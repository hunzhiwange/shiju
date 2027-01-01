use crate::app::{App, Message};
use super::{AgentsMessage, SettingsMessage};
use iced::Task;
use desktop_settings_agents::{agents_update as domain, agents_update_message::{Message as Local, SettingsMessage as LocalSettings, Effect, ToastKind}};
fn event(message: Local) -> Message { match message {
 Local::Settings(LocalSettings::Agents(message)) => Message::Settings(Box::new(SettingsMessage::Agents(message))),
 Local::ConfigSaved { tag, result } => Message::Settings(Box::new(SettingsMessage::AgentConfigSaved { tag, result })),
} }
fn effects(app: &mut App, effects: Vec<Effect>, task: Task<Local>) -> Task<Message> {
 let endpoint = crate::app::config::gateway_client_endpoint();
 let mut tasks = vec![task.then(move |message| {
    if super::gateway_client::is_current_endpoint(&endpoint) {
        Task::done(event(message))
    } else {
        Task::none()
    }
 })];
 for effect in effects { tasks.push(match effect {
 Effect::Toast(kind, text, args) => app.show_localized_toast(match kind { ToastKind::Error => crate::app::state::ToastKind::Error, ToastKind::Success => crate::app::state::ToastKind::Success, ToastKind::Warning => crate::app::state::ToastKind::Warning }, text, args),
 Effect::StartupEdit => { #[cfg(not(target_arch="wasm32"))] app.note_startup_setting_edit("agents_settings"); Task::none() },
 Effect::EditAcp(backend) => {
     let open = super::open_agent_management(app, Some(desktop_ui_controls::settings_navigation::AgentManagementPage::Acp));
     let edit = super::acp::update(app, SettingsMessage::Acp(super::AcpMessage::EditAgent(backend)));
     Task::batch([open, edit])
 }
 Effect::RefreshAcp => super::open_agent_management(app, Some(desktop_ui_controls::settings_navigation::AgentManagementPage::Acp)),
 Effect::RefreshMcp => super::mcp::update(app, SettingsMessage::Mcp(super::McpMessage::InspectRefresh)),
 #[cfg(not(target_arch = "wasm32"))]
 Effect::OpenDigitalEmployees => {
 app.navigation_panels.show_system_settings = false;
 app.navigation_panels.show_settings = false;
 Task::done(Message::DigitalEmployees(Box::new(crate::app::digital_employees::Event::Open)))
 }
 #[cfg(target_arch = "wasm32")]
 Effect::OpenDigitalEmployees => Task::none(),
 Effect::Launch { project, key } => {
 let draft = crate::app::message::project::open_session_draft(app, project.clone(), project);
 let selection = crate::app::message::chat::session::update(app, crate::app::message::chat::ChatMessage::SessionAgentSelected(Some(key)));
 app.navigation_panels.show_system_settings = false; app.navigation_panels.show_settings = false; app.navigation_tabs.screen = crate::app::Screen::Project;
 Task::batch([draft, selection])
 }
 }); }
 Task::batch(tasks)
}
fn inputs(app: &mut App, validation_error: Option<String>) -> domain::Update<'_> {
 domain::Update { state: &mut app.agents_settings, access: crate::app::config::agent_config_access(), client: crate::app::config::gateway_client(), acp_agents: &app.session_state.acp_agents, acp_loading: app.acp_settings.loading, new_session_creating: app.workspace_state.new_session_creating, project_path: app.navigation_tabs.project_path.clone(), validation_error, effects: Vec::new() }
}
#[cfg(any(test, target_arch = "wasm32"))]
pub(super) fn config_task(project_path: Option<String>) -> Task<Message> {
    let endpoint = crate::app::config::gateway_client_endpoint();
    domain::config_task(crate::app::config::agent_config_access(), crate::app::config::gateway_client(), project_path)
        .then(move |message| {
            if super::gateway_client::is_current_endpoint(&endpoint) {
                Task::done(event(message))
            } else {
                Task::none()
            }
        })
}
pub fn update(app: &mut App, message: SettingsMessage) -> Task<Message> {
 let SettingsMessage::Agents(message) = message else { return Task::none(); };
 let validation = if matches!(message, AgentsMessage::ProfileSave) { app.agents_settings.profile_modal.as_ref().and_then(|draft| crate::app::components::system_settings_agents::defaults::validation_error(app, draft)) } else { None };
 let mut input = inputs(app, validation);
 let task = domain::update(&mut input, LocalSettings::Agents(message));
 let pending = std::mem::take(&mut input.effects); drop(input);
 effects(app, pending, task)
}
pub(super) fn handle_agents_config_saved(app: &mut App, result: Result<(), String>) -> Task<Message> {
 let saved = result.is_ok();
 let mut input = inputs(app, None); let task = domain::handle_agents_config_saved(&mut input, result);
 let pending = std::mem::take(&mut input.effects); drop(input);
 let model_catalog = if saved { super::models_refresh_task(app) } else { Task::none() };
 Task::batch([effects(app, pending, task), model_catalog])
}
#[cfg(test)] #[path="agents_tests.rs"] mod tests;

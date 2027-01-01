use crate::app::{App, Message, message};
use desktop_workspace::views::project::components::projects_list as domain;
fn map(event: domain::Message) -> Message {
 match event {
 domain::Message::OpenRecentPressed(path) => Message::Project(Box::new(message::ProjectMessage::OpenRecentPressed(path))),
 domain::Message::RecentHovered(path) => Message::Project(Box::new(message::ProjectMessage::RecentHovered(path))),
 domain::Message::CodeProjectsMenuChanged(open) => Message::Project(Box::new(message::ProjectMessage::CodeProjectsMenuChanged(open))),
 domain::Message::CodeProjectsSearchToggled => Message::Project(Box::new(message::ProjectMessage::CodeProjectsSearchToggled)),
 domain::Message::CodeProjectsSearchChanged(query) => Message::Project(Box::new(message::ProjectMessage::CodeProjectsSearchChanged(query))),
 domain::Message::OpenProjects => Message::View(Box::new(message::ViewMessage::OpenProjects)),
 domain::Message::OpenCron => Message::View(Box::new(message::ViewMessage::OpenCron)),
 domain::Message::OpenAgentManagement => Message::View(Box::new(message::ViewMessage::OpenAgentManagement(None))),
 domain::Message::OpenFolderPressed => Message::Project(Box::new(message::ProjectMessage::OpenFolderPressed)),
 #[cfg(not(target_arch = "wasm32"))]
 domain::Message::ExpertHub => Message::SkillHub(Box::new(message::SkillHubMessage::Open)),
 #[cfg(not(target_arch = "wasm32"))]
 domain::Message::ShijuSkills => Message::SkillHub(Box::new(message::SkillHubMessage::OpenShijuSkills)),
 #[cfg(not(target_arch = "wasm32"))]
 domain::Message::ShijuApps => Message::ShijuApps(Box::new(message::ShijuAppsMessage::Open)),
 #[cfg(not(target_arch = "wasm32"))]
 domain::Message::DigitalEmployees => Message::DigitalEmployees(Box::new(crate::app::digital_employees::Event::Open)),
 }
}
pub fn projects_list<'a>(app: &'a App, collapsed_hover_mode: bool) -> iced::Element<'a, Message> {
 let attention = |sessions: &[session_info::Info]| sessions.iter().any(|session| app.session_state.session_runtime_states.get(&session.id).is_some_and(|runtime| runtime.request_lifecycle.is_requesting || !runtime.request_lifecycle.queue.is_empty() || runtime.has_unseen_success));
 use crate::app::Screen;
 use domain::ProjectListAction;

 let selected_action = match app.navigation_tabs.screen {
     Screen::Projects => Some(ProjectListAction::Projects),
     Screen::Cron => Some(ProjectListAction::Cron),
     Screen::AgentManagement(_) => Some(ProjectListAction::AgentSettings),
     #[cfg(not(target_arch = "wasm32"))]
     Screen::ExpertHub => Some(ProjectListAction::ExpertHub),
     #[cfg(not(target_arch = "wasm32"))]
     Screen::ShijuSkills => Some(ProjectListAction::ShijuSkills),
     #[cfg(not(target_arch = "wasm32"))]
     Screen::ShijuApps => Some(ProjectListAction::ShijuApps),
     #[cfg(not(target_arch = "wasm32"))]
     Screen::DigitalEmployees => Some(ProjectListAction::DigitalEmployees),
     _ => None,
 };
 let input = domain::Input {
 selected_action,
 project_order: app.project_order.order(),
 recent_projects: &app.workspace_state.recent_projects, recent_projects_edits: &app.workspace_state.recent_projects_edits,
 recent_projects_meta: &app.workspace_state.recent_projects_meta, project_path: &app.navigation_tabs.project_path,
 hovered_recent_project: &app.workspace_state.hovered_recent_project, code_projects_menu_open: app.navigation_mode.code_projects_menu_open,
 code_projects_menu_search: app.navigation_mode.code_projects_menu_search.as_deref(),
 desktop_locale: app.general_settings.desktop_locale,
 project_attention: app.workspace_state.recent_projects_edits.iter().enumerate().map(|(index, _)| {
 let path = app.workspace_state.recent_projects.get(index).map(String::as_str).unwrap_or("");
 (path, app.workspace_state.project_sessions.get(path).map(|sessions| attention(sessions)).unwrap_or_else(|| app.navigation_tabs.project_path.as_deref() == Some(path) && attention(&app.session_state.sessions)))
 }).collect(),
 };
 #[cfg(target_arch = "wasm32")]
 return domain::projects_list(&input, collapsed_hover_mode).map(map);
 #[cfg(not(target_arch = "wasm32"))]
 domain::projects_list_with_picker(&input, collapsed_hover_mode, map, |trigger, _, open| {
     if open {
         crate::app::components::workbench_sidebar::rail_project_picker(app, trigger)
     } else {
         trigger
     }
 })
}
#[cfg(test)]
pub(super) fn title_tooltip<'a>(content: impl Into<iced::Element<'a, Message>>, title: impl Into<String>, position: iced::widget::tooltip::Position) -> iced::Element<'a, Message> {
 desktop_workspace::views::project::components::projects_list::title_tooltip(content, title, position)
}
#[cfg(all(test, not(target_arch = "wasm32")))]
pub(crate) use domain::project_list_action_order;
#[cfg(test)]
#[path = "projects_list_tests.rs"]
mod projects_list_tests;

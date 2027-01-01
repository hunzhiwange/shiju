mod common;

use crate::app::{App, Message, message, resource_tabs};
pub(in crate::app) use common::{parse_hex_color, project_avatar};

#[cfg(not(target_arch = "wasm32"))]
use crate::app::skill_hub::ExpertHubSection;

pub fn view(app: &App) -> iced::Element<'_, Message> {
    let state = desktop_navigation::views::home::recent::State {
        desktop_locale: app.general_settings.desktop_locale,
        window_width: app.window_size.0,
        recent_projects: &app.workspace_state.recent_projects,
        recent_projects_edits: &app.workspace_state.recent_projects_edits,
        recent_projects_meta: &app.workspace_state.recent_projects_meta,
        search_query: app.navigation_tabs.home_recent_project_search.as_deref(),
        project_menu: app.navigation_tabs.home_recent_project_menu.as_ref(),
        project_path: app.navigation_tabs.project_path.as_deref(),
        project_order: app.project_order.order(),
    };
    desktop_navigation::views::home::view_with_glass(
        &state,
        app.navigation_tabs.home_apps_bar_scroll_id.clone(),
        resource_tabs::home_search(app),
        Some(&app.appearance.glass_tokens),
        |event| {
            use desktop_navigation::views::home::{Message as Home, header, recent};
            match event {
                Home::Header(header::Message::OpenFolderPressed) => {
                    Message::Project(Box::new(message::ProjectMessage::OpenFolderPressed))
                }
                Home::Header(header::Message::OpenProjectPressed) => {
                    Message::Project(Box::new(message::ProjectMessage::OpenProjectPressed))
                }
                Home::Header(header::Message::OpenProjects) => {
                    Message::View(Box::new(message::ViewMessage::OpenProjects))
                }
                Home::Recent(recent::Message::OpenCron) => {
                    Message::View(Box::new(message::ViewMessage::OpenCron))
                }
                Home::Header(header::Message::OpenApps) => {
                    Message::View(Box::new(message::ViewMessage::OpenApps))
                }
                #[cfg(not(target_arch = "wasm32"))]
                Home::Header(header::Message::OpenFileEditor) => {
                    Message::View(Box::new(message::ViewMessage::OpenFileEditor))
                }
                #[cfg(not(target_arch = "wasm32"))]
                Home::Header(header::Message::OpenStickies) => {
                    resource_tabs::message(resource_tabs::Event::ShowStickies)
                }
                #[cfg(not(target_arch = "wasm32"))]
                Home::Header(header::Message::OpenMemos) => {
                    resource_tabs::message(resource_tabs::Event::ShowMemos)
                }
                Home::Recent(recent::Message::OpenThirdPartyAgents) => {
                    Message::View(Box::new(message::ViewMessage::OpenThirdPartyAgents))
                }
                Home::Recent(recent::Message::OpenAgentSettings) => {
                    Message::View(Box::new(message::ViewMessage::OpenAgentManagement(None)))
                }
                #[cfg(not(target_arch = "wasm32"))]
                Home::Recent(recent::Message::OpenTaskPool) => {
                    Message::TaskBoard(Box::new(message::TaskBoardMessage::OpenFromHome))
                }
                #[cfg(not(target_arch = "wasm32"))]
                Home::Recent(recent::Message::OpenCliWorkbench) => {
                    Message::CliWorkbench(Box::new(crate::app::cli_workbench::Event::Open {
                        backend: None,
                        native_app: None,
                    }))
                }
                #[cfg(not(target_arch = "wasm32"))]
                Home::Recent(recent::Message::OpenGitWorkbench) => {
                    Message::GitWorkbench(Box::new(crate::app::git_workbench::Event::Open(
                        crate::app::git_workbench::Tab::Combined,
                    )))
                }
                #[cfg(not(target_arch = "wasm32"))]
                Home::Recent(recent::Message::OpenShijuSkills) => {
                    Message::SkillHub(Box::new(message::SkillHubMessage::OpenShijuSkills))
                }
                #[cfg(not(target_arch = "wasm32"))]
                Home::Recent(recent::Message::OpenShijuApps) => {
                    Message::ShijuApps(Box::new(message::ShijuAppsMessage::Open))
                }
                #[cfg(not(target_arch = "wasm32"))]
                Home::Header(header::Message::OpenShijuKnowledge) => Message::SkillHub(Box::new(
                    message::SkillHubMessage::SelectSection(ExpertHubSection::Knowledge),
                )),
                #[cfg(not(target_arch = "wasm32"))]
                Home::Recent(recent::Message::OpenDigitalEmployees) => {
                    Message::DigitalEmployees(Box::new(crate::app::digital_employees::Event::Open))
                }
                #[cfg(not(target_arch = "wasm32"))]
                Home::Header(header::Message::OpenExperts) => Message::SkillHub(Box::new(
                    message::SkillHubMessage::SelectSection(ExpertHubSection::Experts),
                )),
                #[cfg(not(target_arch = "wasm32"))]
                Home::Header(header::Message::OpenSkills) => Message::SkillHub(Box::new(
                    message::SkillHubMessage::SelectSection(ExpertHubSection::Skills),
                )),
                #[cfg(not(target_arch = "wasm32"))]
                Home::Header(header::Message::OpenConnectors) => Message::SkillHub(Box::new(
                    message::SkillHubMessage::SelectSection(ExpertHubSection::Connectors),
                )),
                Home::Header(header::Message::HomeAppsBarScrollChanged(x)) => {
                    Message::View(Box::new(message::ViewMessage::HomeAppsBarScrollChanged(x)))
                }
                Home::Recent(recent::Message::OpenRecentPressed(path)) => {
                    Message::Project(Box::new(message::ProjectMessage::OpenRecentPressed(path)))
                }
                Home::Recent(recent::Message::SearchToggled) => {
                    Message::View(Box::new(message::ViewMessage::HomeRecentProjectSearchToggled))
                }
                Home::Recent(recent::Message::SearchChanged(query)) => {
                    Message::View(Box::new(message::ViewMessage::HomeRecentProjectSearchChanged(query)))
                }
                Home::Recent(recent::Message::ProjectMenu(event)) => {
                    Message::View(Box::new(message::ViewMessage::HomeRecentProjectMenu(event)))
                }
            }
        },
    )
}

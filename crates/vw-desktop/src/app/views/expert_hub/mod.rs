use crate::app::{App, Message, Screen};
use desktop_expert_hub::views::workspace as domain;
use iced::Element;
fn input(app: &App) -> domain::ViewInput<'_> {
    domain::ViewInput {
        expert_hub: &app.expert_hub,
        shiju_apps: &app.shiju_apps,
        status_animation_frame: app.status_animation_frame,
        desktop_locale: app.general_settings.desktop_locale,
        app_theme: &app.appearance.app_theme,
        last_copied_code_hash: app.clipboard_state.last_copied_code_hash,
        project_path: &app.navigation_tabs.project_path,
        recent_projects: &app.workspace_state.recent_projects,
        has_project_chat: crate::app::message::skill_hub::project_chat(app).is_some(),
        screen: match app.navigation_tabs.screen {
            Screen::ExpertHub => domain::Screen::ExpertHub,
            Screen::ShijuSkills => domain::Screen::ShijuSkills,
            Screen::ShijuApps => domain::Screen::ShijuApps,
            _ => domain::Screen::Other,
        },
    }
}
fn map(event: domain::Message) -> Message {
    match event {
        domain::Message::SkillHub(m) => {
            Message::SkillHub(Box::new(crate::app::message::skill_hub::map_domain(m)))
        }
        domain::Message::OpenSkillSettings => {
            Message::SkillHub(Box::new(crate::app::message::SkillHubMessage::OpenLocalSkills))
        }
        domain::Message::Connectors(m) => {
            Message::SkillHub(Box::new(crate::app::message::SkillHubMessage::Connectors(m)))
        }
        domain::Message::ShijuApps(m) => Message::ShijuApps(Box::new(m)),
        domain::Message::Account(domain::AccountMessage::StartBrowserLogin) => {
            Message::Account(Box::new(crate::app::message::AccountMessage::StartBrowserLogin))
        }
        domain::Message::View(domain::ViewMessage::OpenUrlExternal(url)) => {
            Message::View(Box::new(crate::app::message::ViewMessage::OpenUrlExternal(url)))
        }
        domain::Message::OpenMarkdownPath(path) => crate::app::message::preview::open_markdown_path(path),
        domain::Message::CopyCode(text) => Message::CopyCode(text),
        domain::Message::AppendToInput(text) => {
            crate::app::components::text_editor_context_menu::text_context_message(
                desktop_ui_controls::text_editor_context_menu::TextContextEffect::Append(text),
            )
        }
        domain::Message::Selection { session_id, message_idx, text_idx, text } => {
            Message::ChatMarkdownSelectionChanged {
                session_id: Box::new(session_id),
                message_idx,
                text_idx,
                text: text.map(Box::new),
            }
        }
        domain::Message::None => Message::None,
    }
}
pub(crate) fn standalone(app: &App, screen: domain::Screen) -> Element<'_, Message> {
    use std::convert::identity;
    let data = domain::ViewInput { screen, ..input(app) };
    match screen {
        domain::Screen::Skills(_) => domain::shiju_skills_view(&data, map, identity),
        domain::Screen::Apps(_) => domain::shiju_apps::view(&data, map, identity),
        _ => domain::view(&data, map, identity, || {
            crate::app::components::system_settings_skills::view(app)
        }),
    }
}

pub(crate) fn view(app: &App) -> Element<'_, Message> {
    domain::view(
        &input(app),
        map,
        |content| crate::app::views::project::with_session_sidebar(app, content),
        || crate::app::components::system_settings_skills::view(app),
    )
}
pub(crate) fn shiju_skills_view(app: &App) -> Element<'_, Message> {
    domain::shiju_skills_view(&input(app), map, |content| {
        crate::app::views::project::with_session_sidebar(app, content)
    })
}
pub(crate) mod shiju_apps {
    use super::*;
    pub(crate) fn view(app: &App) -> Element<'_, Message> {
        domain::shiju_apps::view(&input(app), map, |content| {
            crate::app::views::project::with_session_sidebar(app, content)
        })
    }
}

#[cfg(test)]
mod shiju_knowledge_reader_tests;
#[cfg(test)]
mod shiju_knowledge_view_tests;

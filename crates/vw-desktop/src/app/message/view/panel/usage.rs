use super::ViewMessage;
use crate::app::{App, Message};
use desktop_usage::panel as domain;
use iced::Task;
pub fn update(app: &mut App, message: ViewMessage) -> Task<Message> {
    let message = match message {
        ViewMessage::UsageCenter(event) => {
            let open_workspace = if matches!(&event, desktop_usage::center::event::Event::Load(_)) {
                if crate::app::resource_tabs::apps::content_screen(app) == crate::app::Screen::ThirdPartyAgents
                    && crate::app::views::usage::center::is_visible(app)
                {
                    return Task::none();
                }
                crate::app::components::third_party_settings::invalidate(app);
                if crate::app::resource_tabs::apps::content_screen(app) != crate::app::Screen::ThirdPartyAgents
                    || app.navigation_panels.show_system_settings
                {
                    super::apps::update(app, ViewMessage::OpenThirdPartyAgents)
                } else {
                    Task::none()
                }
            } else {
                Task::none()
            };
            return Task::batch([
                open_workspace,
                crate::app::views::usage::center::update(app, event),
            ]);
        }
        ViewMessage::UsageStepToggled(step_index) => domain::Message::UsageStepToggled(step_index),
        ViewMessage::UsageStepRawLoaded(session_id, step_index, result) => {
            domain::Message::UsageStepRawLoaded(session_id, step_index, result)
        }
        ViewMessage::UsageStepRawOpen(step_index) => domain::Message::UsageStepRawOpen(step_index),
        ViewMessage::UsageTurnStepToggled(_turn_id, step_index) => {
            domain::Message::UsageTurnStepToggled(_turn_id, step_index)
        }
        ViewMessage::UsageTurnStepRawLoaded(session_id, turn_id, step_index, result) => {
            domain::Message::UsageTurnStepRawLoaded(session_id, turn_id, step_index, result)
        }
        ViewMessage::UsageTurnStepRawOpen(turn_id, step_index) => {
            domain::Message::UsageTurnStepRawOpen(turn_id, step_index)
        }
        ViewMessage::UsageStepRawClose => domain::Message::UsageStepRawClose,
        _ => return Task::none(),
    };
    let effect = domain::update(
        &mut app.usage_panel,
        app.session_state.active_session_id.as_deref(),
        &app.chat_view.active_session_view_state.steps,
        &app.chat_view.active_session_view_state.step_llm_raw,
        message,
    );
    match effect {
        Some(domain::Effect::InsertRaw(key, raw)) => {
            app.insert_active_session_step_llm_raw(key, raw);
            Task::none()
        }
        Some(domain::Effect::LoadRaw((session_id, turn_id, step_index))) => {
            let directory = app
                .known_session_directory(&session_id)
                .or_else(|| app.navigation_tabs.project_path.clone());
            Task::perform(
                async move {
                    let result =
                        desktop_session::session_gateway::gateway_session_step_llm_raw_async(
                            crate::app::config::gateway_client_endpoint(),
                            &session_id,
                            &turn_id,
                            step_index,
                            directory.as_deref(),
                        )
                        .await;
                    (session_id, turn_id, step_index, result)
                },
                |(session_id, turn_id, step_index, result)| {
                    Message::View(Box::new(ViewMessage::UsageTurnStepRawLoaded(
                        session_id, turn_id, step_index, result,
                    )))
                },
            )
        }
        None => Task::none(),
    }
}
#[cfg(test)]
#[path = "usage_tests.rs"]
mod usage_tests;

//! Domain fixtures use actual reducers and explicit unavailable network boundaries.
use crate::{messages::*, state::*};
#[derive(Default)]
struct Fixture {
    worktree_settings: WorktreeSettingsState,
    navigation_generation: u64,
    project_path: Option<String>,
    project_worktree_enabled: std::collections::HashMap<String, bool>,
    desktop_locale: config_ui::DesktopLocale,
    effects: Vec<crate::lifecycle::Effect>,
}
fn identity(app: &Fixture) -> WorktreeSettingsIdentity {
    WorktreeSettingsIdentity::from_endpoint(
        &gateway_endpoint::GatewayEndpoint::new("127.0.0.1", 1),
        app.project_path.clone(),
    )
}
fn update_worktrees(
    app: &mut Fixture,
    event: WorktreeSettingsMessage,
) -> iced::Task<WorktreeSettingsMessage> {
    let current = identity(app);
    match event {
        WorktreeSettingsMessage::Managed(event) => crate::managed::update(
            &mut app.worktree_settings,
            event,
            current,
            0,
            Err("fixture unavailable".into()),
            &mut app.effects,
        ),
        _ => iced::Task::none(),
    }
}
mod cleanup;

mod managed;

mod project_events;

mod project_editor_ui;

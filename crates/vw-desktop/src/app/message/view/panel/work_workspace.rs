use super::ViewMessage;
use crate::app::state::{WorkResourceMode, WorkspaceMode};
use crate::app::{App, Message};
use desktop_navigation::panel::work_workspace as domain;
use iced::Task;

pub(super) fn update(app: &mut App, message: ViewMessage) -> Task<Message> {
    if app.navigation_mode.workspace_mode == WorkspaceMode::Code {
        match message {
            ViewMessage::WorkResourceModeSelected(mode) => {
                app.navigation_workspace.code_resource_mode = mode;
                if mode == WorkResourceMode::WorkspaceFiles {
                    app.file_manager.show_file_manager = true;
                    app.navigation_panels.show_diff = true;
                }
                if !crate::app::views::project::work_resources::code_resources_visible(app) {
                    app.navigation_panels.show_diff = true;
                }
                app.chat_interaction.chat_panel_fullscreen = false;
                app.chat_interaction.chat_panel_half_fullscreen = false;
                return crate::app::subagents::refresh_visible(app);
            }
            ViewMessage::WorkSplitRatioChanged(ratio) => {
                if ratio.is_finite() {
                    app.layout_drag.split_ratio = ratio.clamp(0.2, 0.8);
                }
                return Task::none();
            }
            ViewMessage::WorkResourceFullscreenToggled
            | ViewMessage::WorkResourceHalfFullscreenToggled => {
                let action = if matches!(message, ViewMessage::WorkResourceFullscreenToggled) {
                    crate::app::message::GitMessage::ToggleFullscreen
                } else {
                    crate::app::message::GitMessage::ToggleHalfFullscreen
                };
                return crate::app::message::git::update(app, action);
            }
            _ => {}
        }
    }
    let message = match message {
        ViewMessage::WorkResourceModeSelected(mode) => {
            domain::Message::WorkResourceModeSelected(mode)
        }
        ViewMessage::ToggleDiffPanel => domain::Message::ToggleDiffPanel,
        ViewMessage::FileManagerPanelVisible(visible) => {
            domain::Message::FileManagerPanelVisible(visible)
        }
        ViewMessage::WorkResourceFullscreenToggled => {
            domain::Message::WorkResourceFullscreenToggled
        }
        ViewMessage::WorkResourceHalfFullscreenToggled => {
            domain::Message::WorkResourceHalfFullscreenToggled
        }
        ViewMessage::WorkSpaceToggled(project_path) => {
            domain::Message::WorkSpaceToggled(project_path)
        }
        ViewMessage::WorkSplitRatioChanged(ratio) => domain::Message::WorkSplitRatioChanged(ratio),
        _ => return Task::none(),
    };
    let refresh_subagents = matches!(
        message,
        domain::Message::WorkResourceModeSelected(_)
            | domain::Message::ToggleDiffPanel
            | domain::Message::FileManagerPanelVisible(_)
    );
    domain::update(&mut app.navigation_workspace, message);
    if refresh_subagents { crate::app::subagents::refresh_visible(app) } else { Task::none() }
}

#[cfg(test)]
#[path = "work_workspace_tests.rs"]
mod work_workspace_tests;

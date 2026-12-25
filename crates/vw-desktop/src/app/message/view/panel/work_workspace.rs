use super::ViewMessage;
use crate::app::state::{WorkResourceMode, WorkspaceMode};
use crate::app::views::project::work_resources;
use crate::app::{App, Message};
use desktop_navigation::panel::work_workspace as domain;
use iced::Task;

fn reveal_code_resources(app: &mut App) {
    app.navigation_workspace.code_resources_hidden = false;
    if !work_resources::code_resources_visible(app) {
        app.navigation_panels.show_diff = true;
    }
    app.chat_interaction.chat_panel_fullscreen = false;
    app.chat_interaction.chat_panel_half_fullscreen = false;
}

pub(crate) fn update(app: &mut App, message: ViewMessage) -> Task<Message> {
    let mode = app.navigation_mode.workspace_mode;
    if matches!(message, ViewMessage::ToggleWorkspacePanel) {
        let visible = work_resources::panel_visible(app, mode);
        match mode {
            WorkspaceMode::Work => {
                domain::update(
                    &mut app.navigation_workspace,
                    domain::Message::ToggleWorkspacePanel,
                );
            }
            WorkspaceMode::Code if visible => {
                app.navigation_workspace.code_resources_hidden = true;
                app.git.git_diff_fullscreen = false;
                app.git.git_diff_half_fullscreen = false;
            }
            WorkspaceMode::Code => {
                app.navigation_workspace.code_resources_hidden = false;
                if !work_resources::panel_visible(app, mode) {
                    reveal_code_resources(app);
                }
            }
        }
        if visible {
            app.layout_drag.cancel_workspace_drag(mode);
        }
        return Task::none();
    }
    if mode == WorkspaceMode::Code {
        match message {
            ViewMessage::WorkResourceModeSelected(mode) => {
                app.navigation_workspace.code_resource_mode = mode;
                if mode == WorkResourceMode::WorkspaceFiles {
                    app.file_manager.show_file_manager = true;
                    app.navigation_panels.show_diff = true;
                }
                reveal_code_resources(app);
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
    let refresh_subagents = matches!(message, domain::Message::WorkResourceModeSelected(_));
    let save_expanded_spaces = matches!(message, domain::Message::WorkSpaceToggled(_));
    if matches!(message, domain::Message::WorkResourceModeSelected(WorkResourceMode::Dynamic(_))) {
        app.navigation_workspace.work_chat_fullscreen = false;
        app.navigation_workspace.work_chat_half_fullscreen = false;
    }
    domain::update(&mut app.navigation_workspace, message);
    if save_expanded_spaces {
        return app.save_desktop_preference(
            domain::WORK_EXPANDED_SPACES_PREF_KEY,
            app.navigation_workspace.expanded_spaces_json(),
        );
    }
    if refresh_subagents { crate::app::subagents::refresh_visible(app) } else { Task::none() }
}

#[cfg(test)]
#[path = "work_workspace_tests.rs"]
mod work_workspace_tests;

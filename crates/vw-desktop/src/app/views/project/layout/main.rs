use crate::app::state::WorkspaceMode;
use crate::app::{App, Message, message::ViewMessage};
use desktop_workspace::views::project::layout::main::{self, MainLayout};

use super::work_resources;

pub fn main_area(
    app: &App,
    spacing: f32,
    chat_pad: f32,
    radius: f32,
) -> iced::Element<'_, Message> {
    let half_chat = app.chat_interaction.chat_panel_half_fullscreen;
    let file_only = half_chat && app.file_manager.show_file_manager;
    let chat_fullscreen = app.chat_interaction.chat_panel_fullscreen;
    let resources = (!chat_fullscreen
        && (file_only || (!half_chat && work_resources::code_resources_visible(app))))
        .then(|| work_resources::view(app, WorkspaceMode::Code, file_only));
    main::main_area(
        MainLayout {
            chat_fullscreen,
            resources_expanded: !half_chat
                && (app.git.git_diff_fullscreen || app.git.git_diff_half_fullscreen),
            resources_width: file_only.then_some(app.layout_drag.file_manager_width),
            split_ratio: app.layout_drag.split_ratio,
        },
        super::chat::chat_area(app, radius, chat_pad),
        resources,
        Message::View(if file_only {
            ViewMessage::FileManagerDragStarted
        } else {
            ViewMessage::SplitDragStarted
        }),
        spacing,
    )
}

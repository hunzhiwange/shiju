use crate::app::{App, Message, message::ViewMessage};
use desktop_workspace::views::project::layout::work::{self, WorkLayout};
pub fn build_work_layout(
    app: &App,
    _width: f32,
    _rail: f32,
    _scale: f32,
    radius: f32,
    spacing: f32,
    chat_pad: f32,
) -> iced::Element<'_, Message> {
    if app.terminal.is_fullscreen {
        return super::bottom::fullscreen_terminal(app);
    }
    let terminal_visible = crate::app::terminal::dock_visible(app)
        && (app.terminal.is_resource_tab_visible()
            || !(app.navigation_workspace.work_chat_fullscreen
                || app.navigation_workspace.work_resource_fullscreen));
    let mode = crate::app::state::WorkspaceMode::Work;
    let floating = super::work_resources::float_over_chat(app, mode, false);
    let chat = super::chat::project_chat_area(app, radius, chat_pad);
    let resources = super::work_resources::view(app, mode, false);
    let (chat, resources) = if floating {
        (
            super::work_resources::float_files(app, mode, chat, resources),
            iced::widget::Space::new().into(),
        )
    } else {
        (chat, resources)
    };
    work::build_work_layout_with_backdrop(
        WorkLayout {
            work_resources_visible: app.navigation_workspace.work_resources_visible && !floating,
            work_chat_fullscreen: app.navigation_workspace.work_chat_fullscreen,
            work_chat_half_fullscreen: app.navigation_workspace.work_chat_half_fullscreen,
            work_resource_fullscreen: app.navigation_workspace.work_resource_fullscreen,
            work_resource_half_fullscreen: app.navigation_workspace.work_resource_half_fullscreen,
            work_split_ratio: app.navigation_workspace.work_split_ratio,
        },
        super::work_sidebar::view(app),
        chat,
        resources,
        app.main_tabs.active_chat.is_none()
            .then(|| crate::app::components::chat_panel::tool_dialog_overlay(app))
            .flatten().unwrap_or_else(|| {
                iced::widget::Space::new().width(iced::Length::Fill).height(iced::Length::Fill).into()
            }),
        terminal_visible.then(|| super::bottom::bottom_panel(app)),
        Message::View(Box::new(ViewMessage::WorkSplitDragStarted)),
        Message::View(Box::new(ViewMessage::WorkSidebarDragStarted)),
        radius,
        spacing,
        crate::app::components::top_bar::is_panoramic_theme(app),
    )
}

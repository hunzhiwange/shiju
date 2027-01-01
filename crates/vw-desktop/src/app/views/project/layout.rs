use iced::widget::Space;
use iced::{Element, Length};

use crate::app::components::chat_panel;
use crate::app::{App, Message};

mod bottom;
mod chat;
pub(super) use chat::chat_area;
pub(crate) use chat::chat_surface;
mod chrome;
mod drag;
mod main;
mod sessions_panel;
mod sidebar;
mod work;
pub(crate) mod work_resources;
#[cfg(test)]
#[path = "layout/work_resources_tests.rs"]
mod work_resources_tests;
mod work_sidebar;
pub(crate) use work_sidebar::WorkSidebarModel;
#[cfg(test)]
#[path = "layout/work_sidebar_tests.rs"]
mod work_sidebar_tests;
#[cfg(test)]
#[path = "layout/work_tests.rs"]
mod work_tests;

use bottom::bottom_panel;
#[cfg(not(target_arch = "wasm32"))]
pub(crate) use bottom::with_terminal_dock;
use main::main_area;
use sidebar::sidebar_group;
pub use work::build_work_layout;

pub(crate) fn with_session_sidebar<'a>(
    app: &'a App,
    content: Element<'a, Message>,
) -> Element<'a, Message> {
    use crate::app::message::ViewMessage;
    use desktop_workspace::views::project::badge_styles::content_panel_style;
    use desktop_workspace::views::project::handles::HResizeHandle;
    use iced::widget::{container, mouse_area, row};

    let is_work = app.navigation_mode.workspace_mode == crate::app::state::WorkspaceMode::Work;
    let content = if is_work {
        container(content)
            .width(Length::Fill)
            .height(Length::Fill)
            .clip(true)
            .style(content_panel_style)
            .into()
    } else {
        content
    };

    if is_work {
        let divider = mouse_area(HResizeHandle)
            .on_press(Message::View(Box::new(ViewMessage::WorkSidebarDragStarted)));
        row![work_sidebar::view(app), divider, content].height(Length::Fill).into()
    } else {
        let width = desktop_workspace::views::project::composition::settings_panel_width(
            app.layout_drag.settings_panel_width,
        );
        let (sidebar, divider) = sidebar_group(
            app,
            width,
            desktop_workspace::views::project::components::projects_list::CODE_LEFT_RAIL_WIDTH,
            0.6,
            12.0,
        );
        row![sidebar, divider, content].height(Length::Fill).into()
    }
}

#[cfg(test)]
const WORKSPACE_BOTTOM_GAP: f32 = desktop_workspace::views::project::layout::WORKSPACE_BOTTOM_GAP;

pub fn build_base_layout(
    app: &App,
    settings_panel_width: f32,
    left_rail_width: f32,
    session_panel_width_scale: f32,
    corner_radius: f32,
    spacing: f32,
    chat_content_pad: f32,
) -> Element<'_, Message> {
    if app.terminal.is_fullscreen {
        return bottom::fullscreen_terminal(app);
    }

    let (left_sidebar, left_resize_handle) = sidebar_group(
        app,
        settings_panel_width,
        left_rail_width,
        session_panel_width_scale,
        corner_radius,
    );

    let hover_panel = if left_resize_handle.is_none() {
        app.workspace_state.hovered_recent_project.clone().map(|path| {
            sessions_panel::project_sessions_panel_container(
                app,
                settings_panel_width,
                left_rail_width,
                session_panel_width_scale,
                corner_radius,
                Some(path),
            )
        })
    } else {
        None
    };
    desktop_workspace::views::project::layout::code_workspace_with_backdrop(
        left_sidebar,
        left_resize_handle,
        main_area(app, spacing, chat_content_pad, corner_radius),
        chat_panel::tool_dialog_overlay(app)
            .unwrap_or_else(|| Space::new().width(Length::Fill).height(Length::Fill).into()),
        hover_panel,
        Message::Project(Box::new(crate::app::message::ProjectMessage::RecentOverlayClosed)),
        if app.chat_interaction.chat_panel_fullscreen
            || app.git.git_diff_fullscreen
            || !crate::app::terminal::dock_visible(app)
        {
            None
        } else {
            Some(bottom_panel(app))
        },
        settings_panel_width,
        left_rail_width,
        session_panel_width_scale,
        corner_radius,
        spacing,
        crate::app::components::top_bar::is_panoramic_theme(app),
    )
}

pub fn drag_badge_layer(app: &App) -> Element<'_, Message> {
    drag::drag_badge_layer(app)
}
#[cfg(test)]
#[path = "layout_tests.rs"]
mod layout_tests;

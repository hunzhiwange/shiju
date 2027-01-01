use iced::Element;

use crate::app::state::WorkspaceMode;
use crate::app::{App, Message};

pub(crate) mod components;
#[cfg(all(test, not(target_arch = "wasm32")))]
pub(crate) use components::project_list_action_order;
mod handles;
pub(crate) use components::new_session_picker_layer;
mod layout;
pub(crate) use layout::{chat_surface, with_session_sidebar, work_resources};
#[cfg(not(target_arch = "wasm32"))]
pub(crate) use layout::with_terminal_dock;
pub(crate) use layout::WorkSidebarModel;
mod styles;
use layout::{build_base_layout, build_work_layout, drag_badge_layer};
use styles::{work_surface_style, workspace_background_style};
pub mod utils;
pub use utils::truncate_display_width;

pub(crate) fn chat_tab(app: &App) -> Element<'_, Message> {
    let chat = layout::chat_area(app, 12.0, 0.0);
    let chat = if let Some(dialog) = crate::app::components::chat_panel::tool_dialog_overlay(app) {
        iced::widget::stack![chat, dialog].into()
    } else {
        chat
    };
    let base = iced::widget::stack![chat, new_session_picker_layer(app)].into();
    crate::app::components::input_panel::acp_options::with_modal(app, base)
}

pub fn view(app: &App) -> Element<'_, Message> {
    let spacing = 0.0;
    let left_rail_width =
        desktop_workspace::views::project::components::projects_list::CODE_LEFT_RAIL_WIDTH;
    let session_panel_width_scale = 0.6;
    let corner_radius = 12.0;
    let chat_content_pad = 0.0;

    let settings_panel_width = desktop_workspace::views::project::composition::settings_panel_width(app.layout_drag.settings_panel_width);

    let work_layout = uses_work_layout(app);
    let base_layout = if work_layout {
        build_work_layout(
            app,
            settings_panel_width,
            left_rail_width,
            session_panel_width_scale,
            corner_radius,
            spacing,
            chat_content_pad,
        )
    } else {
        build_base_layout(
            app,
            settings_panel_width,
            left_rail_width,
            session_panel_width_scale,
            corner_radius,
            spacing,
            chat_content_pad,
        )
    };

    if app.main_tabs.active_chat.is_some() {
        return base_layout;
    }
    let drag_badge_layer = drag_badge_layer(app);

    let session_picker_layer = new_session_picker_layer(app);

    let base = desktop_workspace::views::project::composition::view(
        base_layout,
        drag_badge_layer,
        session_picker_layer,
        if crate::app::components::top_bar::is_panoramic_theme(app) {
            transparent_surface_style
        } else if work_layout {
            work_surface_style
        } else {
            workspace_background_style
        },
    );
    crate::app::components::input_panel::acp_options::with_modal(app, base)
}

fn transparent_surface_style(_theme: &iced::Theme) -> iced::widget::container::Style {
    iced::widget::container::Style::default()
}

fn uses_work_layout(app: &App) -> bool {
    app.navigation_mode.workspace_mode == WorkspaceMode::Work
}
#[cfg(test)]
#[path = "project_tests.rs"]
mod project_tests;

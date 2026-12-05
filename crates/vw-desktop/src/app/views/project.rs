//! 项目工作区视图组合。

use iced::Element;

use crate::app::state::WorkspaceMode;
use crate::app::{App, Message};

mod components;
#[cfg(all(test, not(target_arch = "wasm32")))]
pub(crate) use components::project_list_action_order;
mod handles;
pub(crate) use components::new_session_picker_layer;
mod layout;
pub(crate) use layout::with_session_sidebar;
#[cfg(not(target_arch = "wasm32"))]
pub(crate) use layout::with_terminal_dock;
pub(crate) use layout::WorkSidebarModel;
mod styles;
use layout::{build_base_layout, build_work_layout, drag_badge_layer};
use styles::{work_surface_style, workspace_background_style};
pub mod utils;
pub use utils::truncate_display_width;

pub fn view(app: &App) -> Element<'_, Message> {
    let spacing = 0.0;
    let content_pad = 6.0;
    let left_rail_width = 56.0;
    let session_panel_width_scale = 0.6;
    let corner_radius = 12.0;
    let chat_content_pad = 0.0;

    // 面板宽度归一化：有限值限制在 200–800px，非有限值回退为 370px。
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
            content_pad,
            chat_content_pad,
        )
    };

    let drag_badge_layer = drag_badge_layer(app);

    let session_picker_layer = new_session_picker_layer(app);

    // 堆栈顺序：base_layout（底层） -> drag_badge_layer -> session_picker_layer（顶层）
    let base = desktop_workspace::views::project::composition::view(
        base_layout, drag_badge_layer, session_picker_layer,
        if work_layout { work_surface_style } else { workspace_background_style },
    );
    crate::app::components::input_panel::acp_options::with_modal(app, base)
}

fn uses_work_layout(app: &App) -> bool {
    app.navigation_mode.workspace_mode == WorkspaceMode::Work
}
#[cfg(test)]
#[path = "project_tests.rs"]
mod project_tests;

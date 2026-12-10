//! 顶部菜单栏组件。

mod controls;
mod drag;
mod external;
mod gateway;
pub(super) mod mapping;
pub(crate) mod menu_actions;
pub(crate) mod menus;
mod workspace_mode;

use crate::app::{App, Message};
use iced::Element;

/// 顶部菜单栏的高度（像素）
pub use desktop_navigation::components::top_bar::TOP_BAR_HEIGHT;

pub(crate) fn height(_app: &App) -> f32 {
    #[cfg(windows)]
    {
        let caption = _app.windows_title_bar;
        caption.top + TOP_BAR_HEIGHT.max(caption.button_height)
    }
    #[cfg(not(windows))]
    TOP_BAR_HEIGHT
}

#[cfg(windows)]
pub(crate) fn windows_caption_insets(app: &App) -> iced::Padding {
    iced::Padding::new(0.0)
        .top(app.windows_title_bar.top)
        .right(app.windows_title_bar.right)
}

pub fn view(app: &App) -> Element<'_, Message> {
    let file_menu = menus::file_menu(app);
    let edit_menu = menus::edit_menu(app);
    let view_menu = menus::view_menu(app);
    let help_menu = menus::help_menu(app);
    let settings =
        controls::settings_button(crate::app::i18n::I18n::new(app.general_settings.desktop_locale));
    #[cfg(not(target_arch = "wasm32"))]
    let open_external_module = iced::widget::row![
        crate::app::views::mobile::phone_mode_button(
            crate::app::state::LayoutMode::Desktop,
            app.general_settings.desktop_locale
        ),
        external::open_external_module(app),
    ]
    .spacing(4)
    .align_y(iced::Alignment::Center)
    .into();
    #[cfg(target_arch = "wasm32")]
    let open_external_module = external::open_external_module(app);
    let gateway_services = gateway::gateway_services_module(app);
    let project_view_tools = controls::project_view_tools(app);
    let traffic_light_spacer = drag::traffic_light_spacer();
    let workspace_mode = workspace_mode::selector(app);
    #[cfg(windows)]
    let caption_insets = windows_caption_insets(app);
    #[cfg(not(windows))]
    let caption_insets = iced::Padding::ZERO;

    desktop_navigation::components::top_bar::toolbar(
        desktop_navigation::components::top_bar::Sections {
            traffic_light_spacer,
            workspace_mode,
            file_menu,
            edit_menu,
            view_menu,
            help_menu,
            left_drag_spacer: drag::drag_spacer(),
            page_history: crate::app::page_history::controls(app),
            right_drag_spacer: drag::drag_spacer(),
            open_external_module,
            gateway_services,
            project_view_tools,
            settings,
        },
        height(app),
        caption_insets,
    )
}

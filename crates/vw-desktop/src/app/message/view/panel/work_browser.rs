use super::ViewMessage;
use crate::app::state::{LayoutMode, WorkResourceMode, WorkspaceMode};
use crate::app::views::project::work_resources;
use crate::app::{App, Message, Screen};
use desktop_web_runtime::work_browser as domain;
use iced::{Element, Length, Task, widget::Space};
fn map(message: domain::Message) -> Message {
    Message::View(match message {
        domain::Message::WorkBrowserAddressChanged(address) => {
            ViewMessage::WorkBrowserAddressChanged(address)
        }
        domain::Message::WorkBrowserNavigate => ViewMessage::WorkBrowserNavigate,
        domain::Message::WorkBrowserBack => ViewMessage::WorkBrowserBack,
        domain::Message::WorkBrowserForward => ViewMessage::WorkBrowserForward,
        domain::Message::WorkBrowserReload => ViewMessage::WorkBrowserReload,
        domain::Message::WorkBrowserClose => ViewMessage::WorkBrowserClose,
        domain::Message::WorkBrowserRuntimeTick => ViewMessage::WorkBrowserRuntimeTick,
        domain::Message::WorkBrowserViewportChanged(bounds) => {
            ViewMessage::WorkBrowserViewportChanged(bounds)
        }
        domain::Message::OpenUrlExternal(url) => ViewMessage::OpenUrlExternal(url),
    })
}
pub(crate) fn is_selected(app: &App) -> bool {
    app.navigation_tabs.screen == Screen::Project
        && app.mobile_layout.mode() == LayoutMode::Desktop
        && work_resources::tab_visible(app, WorkResourceMode::Browser)
}

fn placement(app: &App) -> domain::Placement {
    let work_mode = app.navigation_mode.workspace_mode == WorkspaceMode::Work;
    let workspace = &app.navigation_workspace;
    #[cfg(not(target_arch = "wasm32"))]
    let obscured = crate::app::webview_runtime::overlay_obscures_webview(
        app,
        !work_mode || !workspace.work_resource_fullscreen,
    ) || app.chat_interaction.tool_detail_dialog.is_some()
        || app.workspace_state.new_session_picker_project.is_some()
        || app.navigation_panels.active_menu.is_some()
        || app
            .current_session_runtime_ref()
            .is_some_and(|runtime| runtime.acp_options_state.open && runtime.acp_agent.is_some());
    #[cfg(target_arch = "wasm32")]
    let obscured = false;
    domain::Placement {
        project_screen: app.navigation_tabs.screen == Screen::Project,
        work_mode,
        browser_resource: is_selected(app),
        resources_visible: !obscured,
        system_settings_open: app.navigation_panels.show_system_settings,
        chat_fullscreen: false,
        chat_half_fullscreen: false,
        window_position: app.window_position,
        window_size: app.window_size,
        sidebar_collapsed: app.navigation_sidebar.work_sidebar_collapsed,
        sidebar_width: app.layout_drag.work_sidebar_width,
        sidebar_rail_width: crate::app::state::WORK_SIDEBAR_RAIL_WIDTH,
        terminal_visible: app.terminal.is_visible,
        terminal_fullscreen: app.terminal.is_fullscreen,
        terminal_height: app.terminal.height,
        split_ratio: workspace.work_split_ratio,
        resource_fullscreen: workspace.work_resource_fullscreen,
        resource_half_fullscreen: workspace.work_resource_half_fullscreen,
        top_bar_height: crate::app::components::top_bar::TOP_BAR_HEIGHT,
        status_bar_height: crate::app::impls::STATUS_BAR_HEIGHT,
    }
}

#[cfg(not(target_arch = "wasm32"))]
pub(super) fn surface_visible(app: &App) -> bool {
    placement(app).surface_visible()
}

pub(crate) fn view(app: &App) -> Element<'_, Message> {
    let viewport = Space::new().width(Length::Fill).height(Length::Fill).into();
    #[cfg(not(target_arch = "wasm32"))]
    let viewport = if app.navigation_mode.workspace_mode == WorkspaceMode::Code {
        iced::widget::canvas(Viewport(app.work_browser.code_viewport))
            .width(Length::Fill)
            .height(Length::Fill)
            .into()
    } else {
        viewport
    };
    domain::view(&app.work_browser, app.general_settings.desktop_locale, viewport).map(map)
}

// The native window follows the Iced slot, including wrapped headers and sidebar resizing.
#[cfg(not(target_arch = "wasm32"))]
struct Viewport(Option<iced::Rectangle>);

#[cfg(not(target_arch = "wasm32"))]
impl iced::widget::canvas::Program<domain::Message> for Viewport {
    type State = ();

    fn update(
        &self,
        _: &mut Self::State,
        event: &iced::widget::canvas::Event,
        bounds: iced::Rectangle,
        _: iced::mouse::Cursor,
    ) -> Option<iced::widget::canvas::Action<domain::Message>> {
        if matches!(event, iced::Event::Window(iced::window::Event::RedrawRequested(_)))
            && self.0 != Some(bounds)
        {
            Some(iced::widget::canvas::Action::publish(
                domain::Message::WorkBrowserViewportChanged(bounds),
            ))
        } else {
            None
        }
    }

    fn draw(
        &self,
        _: &Self::State,
        _: &iced::Renderer,
        _: &iced::Theme,
        _: iced::Rectangle,
        _: iced::mouse::Cursor,
    ) -> Vec<iced::widget::canvas::Geometry> {
        Vec::new()
    }
}

fn finish(app: &mut App, error: Option<String>) -> Task<Message> {
    error.map(|error| app.show_error_toast(error)).unwrap_or_else(Task::none)
}
pub(super) fn update(app: &mut App, message: ViewMessage) -> Task<Message> {
    let message = match message {
        ViewMessage::WorkBrowserAddressChanged(address) => {
            domain::Message::WorkBrowserAddressChanged(address)
        }
        ViewMessage::WorkBrowserNavigate => domain::Message::WorkBrowserNavigate,
        ViewMessage::WorkBrowserBack => domain::Message::WorkBrowserBack,
        ViewMessage::WorkBrowserForward => domain::Message::WorkBrowserForward,
        ViewMessage::WorkBrowserReload => domain::Message::WorkBrowserReload,
        ViewMessage::WorkBrowserClose => domain::Message::WorkBrowserClose,
        ViewMessage::WorkBrowserRuntimeTick => domain::Message::WorkBrowserRuntimeTick,
        ViewMessage::WorkBrowserViewportChanged(bounds)
            if app.navigation_mode.workspace_mode == WorkspaceMode::Code && is_selected(app) =>
        {
            domain::Message::WorkBrowserViewportChanged(bounds)
        }
        ViewMessage::OpenUrlExternal(url) => domain::Message::OpenUrlExternal(url),
        _ => return Task::none(),
    };
    #[cfg(not(target_arch = "wasm32"))]
    if let Err(error) = app.work_browser_controller.set_locale(app.general_settings.desktop_locale)
    {
        return finish(app, Some(error));
    }
    let placement = placement(app);
    let error = domain::update(
        &mut app.work_browser,
        #[cfg(not(target_arch = "wasm32"))]
        &mut app.work_browser_controller,
        &placement,
        message,
    );
    finish(app, error)
}
pub(super) fn sync_lifecycle(app: &mut App) -> Task<Message> {
    let placement = placement(app);
    if placement.work_mode || !placement.browser_resource {
        app.work_browser.code_viewport = None;
    }
    #[cfg(not(target_arch = "wasm32"))]
    if placement.surface_visible()
        && let Err(error) =
            app.work_browser_controller.set_locale(app.general_settings.desktop_locale)
    {
        return finish(app, Some(error));
    }
    let error = domain::sync_lifecycle(
        &mut app.work_browser,
        #[cfg(not(target_arch = "wasm32"))]
        &mut app.work_browser_controller,
        &placement,
    );
    finish(app, error)
}
#[cfg(all(test, not(target_arch = "wasm32")))]
fn sync_lifecycle_result(app: &mut App) -> Result<bool, String> {
    let placement = placement(app);
    domain::sync_lifecycle_result(
        &mut app.work_browser,
        &mut app.work_browser_controller,
        &placement,
    )
}
#[cfg(test)]
const BROWSER_BOTTOM_INSET: f32 = crate::app::impls::STATUS_BAR_HEIGHT + domain::BROWSER_BOTTOM_GAP;
#[cfg(test)]
#[path = "work_browser_tests.rs"]
mod work_browser_controller_ui_tests;

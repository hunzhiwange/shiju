use super::ViewMessage;
use crate::app::resource_tabs;
use crate::app::state::{LayoutMode, WorkResourceMode, WorkspaceMode};
use crate::app::views::project::work_resources;
use crate::app::{App, Message, Screen};
use desktop_web_runtime::work_browser as domain;
use iced::{Element, Length, Task, widget::Space};

pub(crate) use domain::normalize_tab_address;

#[derive(Debug, Default)]
pub(crate) struct DynamicBrowser {
    pub(crate) state: desktop_web_runtime::state::WorkBrowserState,
    #[cfg(not(target_arch = "wasm32"))]
    controller: crate::app::webview_runtime::WorkBrowserController,
}

#[cfg(not(target_arch = "wasm32"))]
impl Drop for DynamicBrowser {
    fn drop(&mut self) {
        let _ = self.controller.close();
    }
}

fn map(message: domain::Message) -> Message {
    Message::View(match message {
        domain::Message::WorkBrowserAddressChanged(address) => {
            ViewMessage::WorkBrowserAddressChanged(address)
        }
        domain::Message::WorkBrowserNavigate => ViewMessage::WorkBrowserNavigate,
        domain::Message::WorkBrowserBack => ViewMessage::WorkBrowserBack,
        domain::Message::WorkBrowserForward => ViewMessage::WorkBrowserForward,
        domain::Message::WorkBrowserReload => ViewMessage::WorkBrowserReload,
        domain::Message::OpenDownloads => ViewMessage::OpenWebviewDownloads,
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
    placement_for(app, is_selected(app), false)
}

fn dynamic_placement(app: &App, id: u64) -> domain::Placement {
    let promoted = resource_tabs::active_promoted(app) == Some(id);
    let selected = resource_tabs::active_browser_tab_id(app) == Some(id);
    domain::Placement { work_mode: false, ..placement_for(app, selected, promoted) }
}

fn placement_for(app: &App, browser_resource: bool, promoted: bool) -> domain::Placement {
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
        project_screen: promoted || app.navigation_tabs.screen == Screen::Project,
        work_mode,
        browser_resource,
        resources_visible: !obscured,
        system_settings_open: app.navigation_panels.show_system_settings,
        chat_fullscreen: false,
        chat_half_fullscreen: false,
        window_position: app.window_position,
        window_size: app.window_size,
        sidebar_collapsed: app.navigation_sidebar.work_sidebar_collapsed,
        sidebar_width: app.layout_drag.work_sidebar_width,
        sidebar_rail_width: crate::app::state::WORK_SIDEBAR_RAIL_WIDTH,
        terminal_visible: crate::app::terminal::dock_visible(app),
        terminal_fullscreen: !promoted
            && crate::app::terminal::dock_visible(app)
            && app.terminal.is_fullscreen,
        terminal_height: app.terminal.height,
        split_ratio: workspace.work_split_ratio,
        resource_fullscreen: workspace.work_resource_fullscreen,
        resource_half_fullscreen: workspace.work_resource_half_fullscreen,
        top_bar_height: crate::app::components::top_bar::height(app),
        status_bar_height: crate::app::impls::STATUS_BAR_HEIGHT,
    }
}

#[cfg(not(target_arch = "wasm32"))]
#[derive(PartialEq, Eq)]
pub(crate) enum BrowserSurface {
    Fixed,
    Dynamic(u64),
}

#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn visible_surface(app: &App) -> Option<BrowserSurface> {
    if let Some(id) = resource_tabs::active_browser_tab_id(app) {
        return dynamic_placement(app, id).surface_visible().then_some(BrowserSurface::Dynamic(id));
    }
    if app.work_browser.closed && !app.work_browser_controller.is_visible() {
        return None;
    }
    placement(app).surface_visible().then_some(BrowserSurface::Fixed)
}

#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn needs_runtime_tick(app: &App) -> bool {
    !app.work_browser.closed || resource_tabs::browser_ids(app).next().is_some()
}

pub(crate) fn view(app: &App) -> Element<'_, Message> {
    domain::view(
        &app.work_browser,
        app.general_settings.desktop_locale,
        viewport(&app.work_browser),
    )
    .map(map)
}

pub(crate) fn view_dynamic(app: &App, id: u64) -> Element<'_, Message> {
    let Some(browser) = resource_tabs::dynamic_browser(app, id) else {
        return Space::new().width(Length::Fill).height(Length::Fill).into();
    };
    domain::tab_view(&browser.state, app.general_settings.desktop_locale, viewport(&browser.state))
        .map(move |message| match message {
            domain::Message::OpenUrlExternal(url) => {
                Message::View(ViewMessage::OpenUrlExternal(url))
            }
            domain::Message::OpenDownloads => Message::View(ViewMessage::OpenWebviewDownloads),
            _ => Message::View(ViewMessage::DynamicWorkBrowser(id, message)),
        })
}

fn viewport(state: &desktop_web_runtime::state::WorkBrowserState) -> Element<'_, domain::Message> {
    #[cfg(not(target_arch = "wasm32"))]
    return iced::widget::canvas(Viewport(state.code_viewport))
        .width(Length::Fill)
        .height(Length::Fill)
        .into();
    #[cfg(target_arch = "wasm32")]
    {
        let _ = state;
        Space::new().width(Length::Fill).height(Length::Fill).into()
    }
}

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
        ViewMessage::DynamicWorkBrowser(id, message) => return update_dynamic(app, id, message),
        #[cfg(not(target_arch = "wasm32"))]
        ViewMessage::OpenWebviewDownloads => {
            return crate::app::webview_runtime::open_downloads(app);
        }
        #[cfg(not(target_arch = "wasm32"))]
        ViewMessage::WorkBrowserRuntimeTick => {
            poll_runtimes(app);
            return Task::none();
        }
        ViewMessage::WorkBrowserAddressChanged(address) => {
            domain::Message::WorkBrowserAddressChanged(address)
        }
        ViewMessage::WorkBrowserNavigate => domain::Message::WorkBrowserNavigate,
        ViewMessage::WorkBrowserBack => domain::Message::WorkBrowserBack,
        ViewMessage::WorkBrowserForward => domain::Message::WorkBrowserForward,
        ViewMessage::WorkBrowserReload => domain::Message::WorkBrowserReload,
        ViewMessage::WorkBrowserClose => domain::Message::WorkBrowserClose,
        ViewMessage::WorkBrowserViewportChanged(bounds) if is_selected(app) => {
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
    #[cfg(not(target_arch = "wasm32"))]
    sync_webview_ownership(app);
    finish(app, error)
}

pub(crate) fn open_dynamic(app: &mut App, id: u64, address: String) -> Task<Message> {
    let Some(browser) = resource_tabs::dynamic_browser_mut(app, id) else { return Task::none() };
    browser.state.address = address;
    let open = update_dynamic(app, id, domain::Message::WorkBrowserNavigate);
    Task::batch([open, sync_lifecycle(app)])
}

fn update_dynamic(app: &mut App, id: u64, message: domain::Message) -> Task<Message> {
    if resource_tabs::active_browser_tab_id(app) != Some(id) {
        return Task::none();
    }
    let placement = dynamic_placement(app, id);
    let window_focused = app.work_browser.window_focused;
    #[cfg(not(target_arch = "wasm32"))]
    let locale = app.general_settings.desktop_locale;
    let Some(browser) = resource_tabs::dynamic_browser_mut(app, id) else { return Task::none() };
    let mut changed = false;
    if matches!(message, domain::Message::WorkBrowserNavigate) {
        let Some(address) = normalize_tab_address(&browser.state.address) else {
            return app.show_localized_toast(
                crate::app::state::ToastKind::Error,
                "请输入有效的网址",
                Vec::new(),
            );
        };
        changed = browser.state.navigation_url().is_some_and(|url| url != address);
        browser.state.address = address;
    }
    browser.state.window_focused = window_focused;
    #[cfg(not(target_arch = "wasm32"))]
    if let Err(error) = browser.controller.set_locale(locale) {
        return finish(app, Some(error));
    }
    let error = domain::update(
        &mut browser.state,
        #[cfg(not(target_arch = "wasm32"))]
        &mut browser.controller,
        &placement,
        message,
    );
    if changed {
        resource_tabs::mark_changed(app, id);
    }
    #[cfg(not(target_arch = "wasm32"))]
    sync_webview_ownership(app);
    finish(app, error)
}

#[cfg(not(target_arch = "wasm32"))]
fn poll_runtimes(app: &mut App) {
    domain::poll_runtime_events(&mut app.work_browser, &mut app.work_browser_controller);
    for id in resource_tabs::browser_ids(app).collect::<Vec<_>>() {
        if let Some(browser) = resource_tabs::dynamic_browser_mut(app, id)
            && domain::poll_runtime_events(&mut browser.state, &mut browser.controller)
        {
            resource_tabs::mark_changed(app, id);
        }
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn sync_webview_ownership(app: &App) {
    let active_window = crate::app::webview_runtime::active_main_window_id(app);
    if any_visible(app) {
        if let Some(window_id) = active_window {
            crate::app::webview_runtime::attach_webview_owner(window_id);
        }
    } else if let Some(window_id) = active_window {
        crate::app::webview_runtime::detach_webview_owner(window_id);
    } else {
        crate::app::webview_runtime::clear_webview_owner();
    }
}

pub(super) fn sync_lifecycle(app: &mut App) -> Task<Message> {
    #[cfg(not(target_arch = "wasm32"))]
    {
        let active_window = crate::app::webview_runtime::active_main_window_id(app);
        let detached_previous = if let Some(owner) = crate::app::webview_runtime::webview_owner()
            && Some(owner) != active_window
        {
            crate::app::webview_runtime::detach_webview_owner(owner);
            hide_all(app)
        } else {
            Task::none()
        };
        let active = resource_tabs::active_browser_tab_id(app);
        let hidden = hide_dynamic_browsers(app, active);
        let fixed = sync_fixed(app);
        let dynamic = active.map_or_else(Task::none, |id| sync_dynamic(app, id));
        sync_webview_ownership(app);
        Task::batch([detached_previous, hidden, fixed, dynamic])
    }
    #[cfg(target_arch = "wasm32")]
    sync_fixed(app)
}

fn sync_fixed(app: &mut App) -> Task<Message> {
    let placement = placement(app);
    if !placement.browser_resource {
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

#[cfg(not(target_arch = "wasm32"))]
fn sync_dynamic(app: &mut App, id: u64) -> Task<Message> {
    let placement = dynamic_placement(app, id);
    let window_focused = app.work_browser.window_focused;
    let locale = app.general_settings.desktop_locale;
    let Some(browser) = resource_tabs::dynamic_browser_mut(app, id) else { return Task::none() };
    browser.state.window_focused = window_focused;
    if placement.surface_visible()
        && let Err(error) = browser.controller.set_locale(locale)
    {
        return finish(app, Some(error));
    }
    let error = domain::sync_lifecycle(&mut browser.state, &mut browser.controller, &placement);
    finish(app, error)
}

#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn any_visible(app: &App) -> bool {
    app.work_browser_controller.is_visible()
        || resource_tabs::browser_ids(app).any(|id| {
            resource_tabs::dynamic_browser(app, id).is_some_and(|tab| tab.controller.is_visible())
        })
}

#[cfg(not(target_arch = "wasm32"))]
fn hide_dynamic_browsers(app: &mut App, active: Option<u64>) -> Task<Message> {
    let mut tasks = Vec::new();
    for id in resource_tabs::browser_ids(app).filter(|id| Some(*id) != active).collect::<Vec<_>>() {
        if let Some(browser) = resource_tabs::dynamic_browser_mut(app, id) {
            browser.state.code_viewport = None;
            let error = browser.controller.hide().err();
            if error.is_some() {
                tasks.push(finish(app, error));
            }
        }
    }
    Task::batch(tasks)
}

#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn hide_all(app: &mut App) -> Task<Message> {
    let dynamic = hide_dynamic_browsers(app, None);
    app.work_browser.code_viewport = None;
    let error = app.work_browser_controller.hide().err();
    Task::batch([dynamic, finish(app, error)])
}

#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn shutdown(app: &mut App) {
    crate::app::webview_runtime::clear_webview_owner();
    app.work_browser_controller.shutdown();
    app.work_browser.code_viewport = None;
    for id in resource_tabs::browser_ids(app).collect::<Vec<_>>() {
        if let Some(browser) = resource_tabs::dynamic_browser_mut(app, id) {
            browser.controller.shutdown();
            browser.state.code_viewport = None;
        }
    }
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

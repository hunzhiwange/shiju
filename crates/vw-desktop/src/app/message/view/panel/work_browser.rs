use super::ViewMessage;
use crate::app::resource_tabs;
use crate::app::state::{WorkResourceMode, WorkspaceMode};
use crate::app::resource_tabs::visible;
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
    Message::View(Box::new(match message {
        domain::Message::WorkBrowserAddressChanged(address) => {
            ViewMessage::WorkBrowserAddressChanged(address)
        }
        domain::Message::WorkBrowserNavigate => ViewMessage::WorkBrowserNavigate,
        domain::Message::WorkBrowserBack => ViewMessage::WorkBrowserBack,
        domain::Message::WorkBrowserForward => ViewMessage::WorkBrowserForward,
        domain::Message::WorkBrowserReload => ViewMessage::WorkBrowserReload,
        #[cfg(not(target_arch = "wasm32"))]
        domain::Message::Bookmark(url, title) => ViewMessage::WebviewDownloads(
            crate::app::webview_runtime::download_tab::Event::Bookmark(url, title),
        ),
        #[cfg(not(target_arch = "wasm32"))]
        domain::Message::OpenBookmarks => ViewMessage::WebviewDownloads(
            crate::app::webview_runtime::download_tab::Event::OpenBookmarks,
        ),
        #[cfg(not(target_arch = "wasm32"))]
        domain::Message::OpenPasswords => ViewMessage::WebviewDownloads(
            crate::app::webview_runtime::download_tab::Event::OpenPasswords,
        ),
        domain::Message::OpenDownloads => ViewMessage::OpenWebviewDownloads,
        domain::Message::WorkBrowserClose => ViewMessage::WorkBrowserClose,
        domain::Message::WorkBrowserRuntimeTick => ViewMessage::WorkBrowserRuntimeTick,
        domain::Message::WorkBrowserViewportChanged(bounds) => {
            ViewMessage::WorkBrowserViewportChanged(bounds)
        }
        domain::Message::OpenUrlExternal(url) => ViewMessage::OpenUrlExternal(url),
    }))
}

pub(crate) fn is_selected(app: &App) -> bool {
    visible::panel(app) == Some(WorkResourceMode::Browser)
}

fn placement(app: &App) -> domain::Placement {
    let mut placement = placement_for(app, is_selected(app), false);
    if app.navigation_tabs.active_group().is_some() {
        // The full-window estimate would cover adjacent panes before layout.
        placement.work_mode = false;
    }
    placement
}

fn dynamic_placement(app: &App, id: u64) -> domain::Placement {
    let selected = visible::resource(app, id);
    let promoted = selected && !resource_tabs::panel_owns(app, id);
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
    #[cfg(not(target_arch = "wasm32"))]
    let browser_group_focused = !app.work_browser.window_focused && group_focused(app);
    #[cfg(target_arch = "wasm32")]
    let browser_group_focused = false;
    domain::Placement {
        browser_group_focused,
        project_screen: browser_resource || app.navigation_tabs.screen == Screen::Project,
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
pub(crate) fn visible_surface(app: &App) -> Vec<BrowserSurface> {
    let mut surfaces = Vec::new();
    if (!app.work_browser.closed || app.work_browser_controller.is_visible())
        && placement(app).surface_visible()
    {
        surfaces.push(BrowserSurface::Fixed);
    }
    for id in selected_browsers(app) {
        if dynamic_placement(app, id).surface_visible() {
            surfaces.push(BrowserSurface::Dynamic(id));
        }
    }
    surfaces
}

#[cfg(not(target_arch = "wasm32"))]
fn selected_browsers(app: &App) -> impl Iterator<Item = u64> + '_ {
    visible::resources(app).filter(move |&id| resource_tabs::dynamic_browser(app, id).is_some())
}

#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn runtime_tick_interval(app: &App) -> Option<std::time::Duration> {
    // Visible helpers need the short interval even when the main window
    // loses focus. Hidden helpers still report navigation and downloads.
    if any_visible(app) {
        Some(std::time::Duration::from_millis(100))
    } else if !app.work_browser.closed || resource_tabs::browser_ids(app).next().is_some() {
        Some(std::time::Duration::from_millis(500))
    } else {
        None
    }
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
                Message::View(Box::new(ViewMessage::OpenUrlExternal(url)))
            }
            #[cfg(not(target_arch = "wasm32"))]
            event @ (domain::Message::OpenPasswords | domain::Message::OpenBookmarks | domain::Message::Bookmark(..)) => map(event),
            domain::Message::OpenDownloads => Message::View(Box::new(ViewMessage::OpenWebviewDownloads)),
            _ => Message::View(Box::new(ViewMessage::DynamicWorkBrowser(id, message))),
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
    let Some(error) = error else { return Task::none() };
    app.request_window_redraw();
    app.show_error_toast(error)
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
    #[cfg(target_os = "macos")]
    { app.work_browser_controller.gateway = Some(crate::app::config::gateway_client); }
    let error = domain::update(
        &mut app.work_browser,
        #[cfg(not(target_arch = "wasm32"))]
        &mut app.work_browser_controller,
        &placement,
        message,
    );
    finish_browser_update(app, error)
}

pub(crate) fn open_dynamic(app: &mut App, id: u64, address: String) -> Task<Message> {
    if !visible::resource(app, id) {
        return Task::none();
    }
    let Some(browser) = resource_tabs::dynamic_browser_mut(app, id) else { return Task::none() };
    browser.state.address = address;
    let open = apply_dynamic(app, id, domain::Message::WorkBrowserNavigate);
    Task::batch([open, sync_lifecycle(app)])
}

fn update_dynamic(app: &mut App, id: u64, message: domain::Message) -> Task<Message> {
    let accepts = match &message {
        domain::Message::WorkBrowserViewportChanged(_) => visible::resource(app, id),
        _ => resource_tabs::active_browser_tab_id(app) == Some(id),
    };
    if !accepts {
        return Task::none();
    }
    apply_dynamic(app, id, message)
}

fn apply_dynamic(app: &mut App, id: u64, message: domain::Message) -> Task<Message> {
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
    #[cfg(target_os = "macos")]
    { browser.controller.gateway = Some(crate::app::config::gateway_client); }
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
    finish_browser_update(app, error)
}

fn finish_browser_update(app: &mut App, error: Option<String>) -> Task<Message> {
    let task = finish(app, error);
    #[cfg(not(target_arch = "wasm32"))]
    let task = Task::batch([task, sync_webview_ownership(app)]);
    task
}

#[cfg(not(target_arch = "wasm32"))]
fn poll_runtimes(app: &mut App) {
    let mut needs_redraw =
        domain::poll_runtime_events(&mut app.work_browser, &mut app.work_browser_controller)
            .needs_redraw;
    let mut navigated = Vec::new();
    for (id, browser) in resource_tabs::browsers_mut(app) {
        let changes = domain::poll_runtime_events(&mut browser.state, &mut browser.controller);
        needs_redraw |= changes.needs_redraw;
        if changes.navigated {
            navigated.push(id);
        }
    }
    for id in navigated {
        resource_tabs::mark_changed(app, id);
    }
    if needs_redraw {
        app.request_window_redraw();
    }
}

#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn group_focused(app: &App) -> bool {
    (app.work_browser_controller.is_focused() && is_selected(app))
        || crate::app::shiju_apps::preview::focused(app)
        || resource_tabs::browsers(app)
            .any(|(id, browser)| browser.controller.is_focused() && visible::resource(app, id))
}

#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn sync_webview_ownership(app: &mut App) -> Task<Message> {
    let active_window = crate::app::webview_runtime::active_main_window_id(app);
    if any_visible(app) || crate::app::shiju_apps::preview::is_visible(app) {
        if let Some(window_id) = active_window {
            crate::app::webview_runtime::attach_webview_owner(window_id);
        }
    } else if let Some(window_id) = active_window {
        crate::app::webview_runtime::detach_webview_owner(window_id);
    } else {
        crate::app::webview_runtime::clear_webview_owner();
    }
    #[cfg(target_os = "macos")]
    return sync_browser_group(app);
    #[cfg(not(target_os = "macos"))]
    Task::none()
}

#[cfg(target_os = "macos")]
fn sync_browser_group(app: &mut App) -> Task<Message> {
    // Only helpers currently shown by this window may keep each other visible.
    // A stable order avoids sending the list again on every focus change.
    let mut pids: Vec<_> = app
        .work_browser_controller
        .visible_pid()
        .into_iter()
        .chain(app.shiju_app_preview.as_ref().and_then(|preview| preview.visible_pid()))
        .chain(resource_tabs::browsers(app).filter_map(|(_, b)| b.controller.visible_pid()))
        .collect();
    if pids.len() < 2 {
        pids.clear();
    }
    let mut error = app.work_browser_controller.sync_browser_group(&pids).err();
    for (_, browser) in resource_tabs::browsers_mut(app) {
        if let Err(reason) = browser.controller.sync_browser_group(&pids) {
            error.get_or_insert(reason);
        }
    }
    if let Some(preview) = app.shiju_app_preview.as_mut()
        && preview.sync_browser_group(&pids).is_err()
    {
        return crate::app::shiju_apps::preview::disconnected(app);
    }
    finish(app, error)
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
        let active: Vec<_> = selected_browsers(app).collect();
        let hidden = hide_dynamic_browsers(app, &active);
        let fixed = sync_fixed(app);
        let dynamic = Task::batch(active.into_iter().map(|id| sync_dynamic(app, id)));
        let ownership = sync_webview_ownership(app);
        Task::batch([detached_previous, hidden, fixed, dynamic, ownership])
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
    #[cfg(target_os = "macos")]
    { app.work_browser_controller.gateway = Some(crate::app::config::gateway_client); }
    let had_error = app.work_browser.error.is_some();
    let error = domain::sync_lifecycle(
        &mut app.work_browser,
        #[cfg(not(target_arch = "wasm32"))]
        &mut app.work_browser_controller,
        &placement,
    );
    if had_error && app.work_browser.error.is_none() {
        app.request_window_redraw();
    }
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
    #[cfg(target_os = "macos")]
    { browser.controller.gateway = Some(crate::app::config::gateway_client); }
    let had_error = browser.state.error.is_some();
    let error = domain::sync_lifecycle(&mut browser.state, &mut browser.controller, &placement);
    if had_error && browser.state.error.is_none() {
        app.request_window_redraw();
    }
    finish(app, error)
}

#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn any_visible(app: &App) -> bool {
    app.work_browser_controller.is_visible()
        || resource_tabs::browsers(app).any(|(_, tab)| tab.controller.is_visible())
}

#[cfg(not(target_arch = "wasm32"))]
fn hide_dynamic_browsers(app: &mut App, active: &[u64]) -> Task<Message> {
    let mut tasks = Vec::new();
    for id in resource_tabs::browser_ids(app).filter(|id| !active.contains(id)).collect::<Vec<_>>()
    {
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
    let dynamic = hide_dynamic_browsers(app, &[]);
    app.work_browser.code_viewport = None;
    let error = app.work_browser_controller.hide().err();
    Task::batch([dynamic, finish(app, error)])
}

#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn shutdown(app: &mut App) {
    crate::app::webview_runtime::clear_webview_owner();
    app.work_browser_controller.shutdown();
    app.work_browser.code_viewport = None;
    for (_, browser) in resource_tabs::browsers_mut(app) {
        browser.controller.shutdown();
        browser.state.code_viewport = None;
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

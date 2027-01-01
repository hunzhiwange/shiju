use iced::widget::svg;
use iced::widget::tooltip::{Position as TooltipPosition, Tooltip};
use iced::widget::{button, column, container, row, stack, text, text_input};
use iced::{Background, Border, Element, Length, Theme};


use desktop_assets::assets::{self, Icon};
use desktop_ui_controls::system_settings_common::{
    SETTINGS_CONTROL_PADDING, SETTINGS_CONTROL_TEXT_SIZE, settings_text_input_style,
};
use desktop_ui_controls::tooltip::tooltip_dark_style;
use crate::state::WorkBrowserState;

#[cfg(not(target_arch = "wasm32"))]
use crate::webview_runtime::{
    WorkBrowserLayout, WorkBrowserSurface, normalize_navigation_url, work_browser_bounds,
    work_browser_surface_visible,
};

#[cfg(not(target_arch = "wasm32"))]
const WORK_RESIZE_HANDLE_WIDTH: f32 = 6.0;
pub const RESOURCE_PANEL_HEADER_HEIGHT: f32 = 88.0;
pub const BROWSER_TOOLBAR_MAX_HEIGHT: f32 = 38.0;
pub const BROWSER_TOOLBAR_CONTENT_GAP: f32 = 8.0;
pub const BROWSER_CONTENT_TOP_INSET: f32 =
    RESOURCE_PANEL_HEADER_HEIGHT + BROWSER_TOOLBAR_MAX_HEIGHT + BROWSER_TOOLBAR_CONTENT_GAP;
#[cfg(not(target_arch = "wasm32"))]
const BROWSER_HORIZONTAL_INSET: f32 = 12.0;
pub const BROWSER_BOTTOM_GAP: f32 = 10.0;

pub fn toolbar_style(theme: &Theme) -> container::Style {
    let palette = theme.extended_palette();
    container::Style {
        background: Some(Background::Color(palette.background.weak.color.scale_alpha(0.46))),
        border: Border {
            width: 1.0,
            color: palette.background.strong.color.scale_alpha(0.56),
            radius: 8.0.into(),
        },
        ..Default::default()
    }
}

fn control_style(theme: &Theme, status: button::Status) -> button::Style {
    let palette = theme.extended_palette();
    let background = match status {
        button::Status::Hovered => Some(palette.background.strong.color.scale_alpha(0.28)),
        button::Status::Pressed => Some(palette.background.strong.color.scale_alpha(0.46)),
        _ => None,
    };
    button::Style {
        background: background.map(Background::Color),
        text_color: palette.background.base.text,
        border: Border { radius: 6.0.into(), ..Default::default() },
        ..Default::default()
    }
}

pub fn browser_icon(icon: Icon) -> svg::Svg<'static> {
    svg::Svg::new(assets::get_icon(icon))
        .width(Length::Fixed(16.0))
        .height(Length::Fixed(16.0))
        .style(|theme: &Theme, _status| svg::Style {
            color: Some(theme.palette().text.scale_alpha(0.88)),
        })
}

fn toolbar_icon_button(
    icon: Icon,
    label: &'static str,
    message: Option<Message>,
) -> Element<'static, Message> {
    let mut control = button(browser_icon(icon))
        .width(Length::Fixed(28.0))
        .height(Length::Fixed(28.0))
        .padding(6)
        .style(control_style);
    if let Some(message) = message {
        control = control.on_press(message);
    }

    Tooltip::new(
        control,
        container(text(label).size(12)).padding([6, 8]).style(tooltip_dark_style),
        TooltipPosition::Top,
    )
    .gap(6)
    .into()
}

#[cfg(not(target_arch = "wasm32"))]
pub fn external_browser_message(address: &str) -> Option<Message> {
    normalize_navigation_url(address)
        .ok()
        .map(Message::OpenUrlExternal)
}

#[cfg(target_arch = "wasm32")]
pub fn external_browser_message(_address: &str) -> Option<Message> {
    None
}

#[cfg(not(target_arch = "wasm32"))]
pub fn normalize_tab_address(address: &str) -> Option<String> {
    let address = address.trim().trim_matches(['`', '"', '\'']).trim();
    if address.contains('\\') || address.starts_with(['/', '.', '~', '?', '#']) {
        return None;
    }
    let explicit_scheme = address.split_once("://")
        .is_some_and(|(scheme, _)| !scheme.contains(['/', '?', '#']));
    let target = if explicit_scheme { address.to_owned() } else { format!("https://{address}") };
    let target = normalize_navigation_url(&target).ok()?;
    let url = reqwest::Url::parse(&target).ok()?;
    let host = url.host_str()?;
    if !url.username().is_empty() || url.password().is_some() {
        return None;
    }
    if !explicit_scheme {
        let authority = address.split(['/', '?', '#']).next()?;
        let raw_host = authority.split(':').next()?;
        let ipv4 = host.parse::<std::net::Ipv4Addr>().is_ok();
        if ipv4 && raw_host.parse::<std::net::Ipv4Addr>().is_err() {
            return None;
        }
        let local = host.eq_ignore_ascii_case("localhost") || host.starts_with('[') || ipv4;
        if local {
            return reqwest::Url::parse(&format!("http://{address}")).ok().map(String::from);
        } else if !host.trim_end_matches('.').contains('.') {
            return None;
        }
    }
    Some(url.into())
}

#[cfg(target_arch = "wasm32")]
pub fn normalize_tab_address(_address: &str) -> Option<String> {
    None
}

pub fn view<'a>(
    state: &'a WorkBrowserState,
    locale: config_ui::DesktopLocale,
    viewport: Element<'a, Message>,
) -> Element<'a, Message> {
    browser_view(state, locale, viewport, true)
}

pub fn tab_view<'a>(
    state: &'a WorkBrowserState,
    locale: config_ui::DesktopLocale,
    viewport: Element<'a, Message>,
) -> Element<'a, Message> {
    browser_view(state, locale, viewport, false)
}

fn browser_view<'a>(
    state: &'a WorkBrowserState,
    locale: config_ui::DesktopLocale,
    viewport: Element<'a, Message>,
    show_close: bool,
) -> Element<'a, Message> {
    let browser_active = !state.closed;
    let controls =
        row![
            toolbar_icon_button(
                Icon::ArrowLeft,
                desktop_i18n::I18n::new(locale).__("后退"),
                browser_active.then_some(Message::WorkBrowserBack)
            ),
            toolbar_icon_button(
                Icon::ArrowRight,
                desktop_i18n::I18n::new(locale).__("前进"),
                browser_active.then_some(Message::WorkBrowserForward)
            ),
            text_input(
                desktop_i18n::I18n::new(locale).__("输入网址"),
                &state.address
            )
            .on_input(Message::WorkBrowserAddressChanged)
            .on_submit(Message::WorkBrowserNavigate)
            .padding(SETTINGS_CONTROL_PADDING)
            .size(SETTINGS_CONTROL_TEXT_SIZE)
            .style(settings_text_input_style),
            toolbar_icon_button(
                Icon::ArrowClockwise,
                desktop_i18n::I18n::new(locale).__("刷新"),
                browser_active.then_some(Message::WorkBrowserReload)
            ),
            toolbar_icon_button(
                Icon::Globe,
                desktop_i18n::I18n::new(locale).__("在外部浏览器中打开"),
                external_browser_message(&state.address)
            ),
        ]
        .spacing(5)
        .align_y(iced::Alignment::Center);
    #[cfg(not(target_arch = "wasm32"))]
    let controls = {
        let i18n = desktop_i18n::I18n::new(locale);
        let controls = if let Some((success, _)) = state.download_feedback {
            controls.push(text(i18n.__(if success { "下载完成" } else { "文件下载失败" })).size(12))
        } else {
            controls
        };
        let bookmark = state.navigation_url().and_then(normalize_tab_address)
            .map(|url| Message::Bookmark(url, state.title.clone().or_else(|| state.page_host()).unwrap_or_default()));
        controls.push(toolbar_icon_button(Icon::Star, i18n.__("收藏当前网页"), bookmark))
            .push(toolbar_icon_button(Icon::FolderOpen, i18n.__("收藏夹"), Some(Message::OpenBookmarks)))
            .push(toolbar_icon_button(Icon::ShieldLock, i18n.__("密码和自动填充"), Some(Message::OpenPasswords)))
            .push(toolbar_icon_button(Icon::Download, i18n.__("下载记录"), Some(Message::OpenDownloads)))
    };
    let controls = if show_close {
        controls.push(toolbar_icon_button(
            Icon::X,
            desktop_i18n::I18n::new(locale).__("关闭当前浏览"),
            browser_active.then_some(Message::WorkBrowserClose),
        ))
    } else {
        controls
    };
    let toolbar = controls.width(Length::Fill);

    let surface: Element<'_, Message> = if let Some(error) = state.error.as_deref() {
        let notice = container(
            column![
                text(desktop_i18n::I18n::new(locale).__("内置浏览器不可用"))
                    .size(16),
                text(desktop_i18n::I18n::new(locale).__(error)).size(12).style(|theme: &Theme| text::Style {
                    color: Some(theme.extended_palette().danger.base.color),
                }),
                button(text(desktop_i18n::I18n::new(locale).__("重试")).size(12))
                    .on_press(Message::WorkBrowserNavigate)
                    .padding([6, 10])
                    .style(control_style),
            ]
            .spacing(8)
            .align_x(iced::Alignment::Center),
        )
        .width(Length::Fill)
        .height(Length::Fill)
        .center(Length::Fill);
        stack![viewport, notice].into()
    } else {
        viewport
    };

    column![toolbar, surface]
        .spacing(BROWSER_TOOLBAR_CONTENT_GAP)
        .width(Length::Fill)
        .height(Length::Fill)
        .into()
}

#[derive(Debug, Clone)]
pub enum Message {
    WorkBrowserAddressChanged(String), WorkBrowserNavigate, WorkBrowserBack,
    WorkBrowserForward, WorkBrowserReload, WorkBrowserClose, WorkBrowserRuntimeTick,
    WorkBrowserViewportChanged(iced::Rectangle),
    OpenUrlExternal(String),
    OpenDownloads,
    #[cfg(not(target_arch = "wasm32"))]
    OpenPasswords,
    #[cfg(not(target_arch = "wasm32"))]
    OpenBookmarks,
    #[cfg(not(target_arch = "wasm32"))]
    Bookmark(String, String),
}
pub struct Placement {
    pub browser_group_focused: bool,
    pub project_screen: bool, pub work_mode: bool, pub browser_resource: bool,
    pub resources_visible: bool, pub system_settings_open: bool,
    pub chat_fullscreen: bool, pub chat_half_fullscreen: bool,
    pub window_position: (f32, f32), pub window_size: (f32, f32),
    pub sidebar_collapsed: bool, pub sidebar_width: f32, pub sidebar_rail_width: f32,
    pub terminal_visible: bool, pub terminal_fullscreen: bool, pub terminal_height: f32,
    pub split_ratio: f32, pub resource_fullscreen: bool, pub resource_half_fullscreen: bool,
    pub top_bar_height: f32, pub status_bar_height: f32,
}
#[cfg(not(target_arch = "wasm32"))]
impl Placement {
    pub fn surface_visible(&self) -> bool {
        work_browser_surface_visible(self.surface())
    }

    fn surface(&self) -> WorkBrowserSurface { WorkBrowserSurface {
        project_screen: self.project_screen,
        browser_resource: self.browser_resource,
        resources_visible: self.resources_visible && !self.terminal_fullscreen,
        system_settings_open: self.system_settings_open,
        chat_fullscreen: self.chat_fullscreen, chat_half_fullscreen: self.chat_half_fullscreen,
    } }
    fn layout(&self) -> WorkBrowserLayout {
        let rail_width = if self.sidebar_collapsed { self.sidebar_rail_width } else { 0.0 };
        let dock_height = if self.terminal_visible && !self.resource_fullscreen { self.terminal_height.max(0.0) } else { 0.0 };
        WorkBrowserLayout {
            window_x: self.window_position.0, window_y: self.window_position.1,
            window_width: self.window_size.0, window_height: self.window_size.1,
            work_sidebar_width: self.sidebar_width + rail_width + WORK_RESIZE_HANDLE_WIDTH,
            work_divider_width: WORK_RESIZE_HANDLE_WIDTH, top_bar_height: self.top_bar_height,
            resource_header_height: BROWSER_CONTENT_TOP_INSET,
            horizontal_inset: BROWSER_HORIZONTAL_INSET,
            bottom_inset: self.status_bar_height + BROWSER_BOTTOM_GAP + dock_height,
            split_ratio: self.split_ratio, resource_fullscreen: self.resource_fullscreen,
            resource_half_fullscreen: self.resource_half_fullscreen,
        }
    }
}
pub fn update(state: &mut WorkBrowserState, #[cfg(not(target_arch = "wasm32"))] controller: &mut crate::webview_runtime::WorkBrowserController, placement: &Placement, message: Message) -> Option<String> {
    match message {
        Message::WorkBrowserAddressChanged(address) => {
            state.address = address;
            None
        }
        Message::WorkBrowserNavigate => navigate(state, #[cfg(not(target_arch = "wasm32"))] controller, placement),
        Message::WorkBrowserBack => control(state, #[cfg(not(target_arch = "wasm32"))] controller, placement, BrowserAction::Back),
        Message::WorkBrowserForward => control(state, #[cfg(not(target_arch = "wasm32"))] controller, placement, BrowserAction::Forward),
        Message::WorkBrowserReload => control(state, #[cfg(not(target_arch = "wasm32"))] controller, placement, BrowserAction::Reload),
        Message::WorkBrowserClose => close_current(state, #[cfg(not(target_arch = "wasm32"))] controller, placement),
        Message::WorkBrowserRuntimeTick => {
            #[cfg(not(target_arch = "wasm32"))]
            poll_runtime_events(state, controller);
            None
        }
        Message::WorkBrowserViewportChanged(bounds) => {
            state.code_viewport = Some(bounds);
            sync_lifecycle(state, #[cfg(not(target_arch = "wasm32"))] controller, placement)
        }
        _ => None,
    }
}

#[cfg(not(target_arch = "wasm32"))]
pub struct RuntimeChanges {
    pub navigated: bool,
    pub needs_redraw: bool,
}

#[cfg(not(target_arch = "wasm32"))]
pub fn poll_runtime_events(
    state: &mut WorkBrowserState,
    controller: &mut crate::webview_runtime::WorkBrowserController,
) -> RuntimeChanges {
    let page = controller.take_page_update();
    let navigated = page.address.is_some() && page.address != state.navigation_url;
    let mut needs_redraw = navigated;
    if let Some(address) = page.address {
        if state.navigation_url.as_ref().is_none_or(|loaded| loaded == &state.address) {
            state.address.clone_from(&address);
        }
        state.navigation_url = Some(address);
    }
    if let Some(title) = page.title {
        let title = (!title.is_empty()).then_some(title);
        needs_redraw |= state.title != title;
        state.title = title;
    }
    if let Some(success) = page.download_finished {
        needs_redraw |= state.download_feedback.is_none_or(|(previous, _)| previous != success);
        state.download_feedback = Some((success, std::time::Instant::now()));
    } else if state.download_feedback.is_some_and(|(_, started)| started.elapsed().as_millis() >= 4500) {
        state.download_feedback = None;
        needs_redraw = true;
    }
    RuntimeChanges { navigated, needs_redraw }
}

#[cfg(not(target_arch = "wasm32"))]
pub fn sync_lifecycle(state: &mut WorkBrowserState, #[cfg(not(target_arch = "wasm32"))] controller: &mut crate::webview_runtime::WorkBrowserController, placement: &Placement) -> Option<String> {
    let result = sync_lifecycle_result(state, #[cfg(not(target_arch = "wasm32"))] controller, placement).map(|_| ());
    finish_runtime_result(state, result)
}

#[cfg(target_arch = "wasm32")]
pub fn sync_lifecycle(_state: &mut WorkBrowserState, #[cfg(not(target_arch = "wasm32"))] controller: &mut crate::webview_runtime::WorkBrowserController, _placement: &Placement) -> Option<String> {
    None
}

#[derive(Debug, Clone, Copy)]
enum BrowserAction {
    Back,
    Forward,
    Reload,
}

#[cfg(not(target_arch = "wasm32"))]
fn navigate(state: &mut WorkBrowserState, #[cfg(not(target_arch = "wasm32"))] controller: &mut crate::webview_runtime::WorkBrowserController, placement: &Placement) -> Option<String> {
    let target = match normalize_navigation_url(&state.address) {
        Ok(target) => target,
        Err(error) => return finish_runtime_result(state, Err(error)),
    };
    if state.navigation_url.as_deref() != Some(target.as_str()) {
        state.title = None;
    }
    state.address.clone_from(&target);
    state.navigation_url = Some(target.clone());
    state.closed = false;
    let result = sync_lifecycle_result(state, #[cfg(not(target_arch = "wasm32"))] controller, placement).and_then(|started| {
        if !started && controller.has_running_child() { controller.navigate(&target) } else { Ok(()) }
    });
    finish_runtime_result(state, result)
}

#[cfg(target_arch = "wasm32")]
fn navigate(state: &mut WorkBrowserState, #[cfg(not(target_arch = "wasm32"))] controller: &mut crate::webview_runtime::WorkBrowserController, _placement: &Placement) -> Option<String> {
    finish_runtime_result(state, Err("当前平台不支持停靠浏览器".to_string()))
}

#[cfg(not(target_arch = "wasm32"))]
fn control(state: &mut WorkBrowserState, #[cfg(not(target_arch = "wasm32"))] controller: &mut crate::webview_runtime::WorkBrowserController, placement: &Placement, action: BrowserAction) -> Option<String> {
    let result = sync_lifecycle_result(state, #[cfg(not(target_arch = "wasm32"))] controller, placement).and_then(|_| match action {
        BrowserAction::Back => controller.back(),
        BrowserAction::Forward => controller.forward(),
        BrowserAction::Reload => controller.reload(),
    });
    finish_runtime_result(state, result)
}

#[cfg(target_arch = "wasm32")]
fn control(state: &mut WorkBrowserState, #[cfg(not(target_arch = "wasm32"))] controller: &mut crate::webview_runtime::WorkBrowserController, _placement: &Placement, _action: BrowserAction) -> Option<String> {
    finish_runtime_result(state, Err("当前平台不支持停靠浏览器".to_string()))
}

#[cfg(not(target_arch = "wasm32"))]
fn close_current(state: &mut WorkBrowserState, #[cfg(not(target_arch = "wasm32"))] controller: &mut crate::webview_runtime::WorkBrowserController, _placement: &Placement) -> Option<String> {
    let result = controller.close();
    state.address.clear();
    state.title = None;
    state.navigation_url = None;
    state.error = None;
    state.closed = true;

    result.err()
}

#[cfg(target_arch = "wasm32")]
fn close_current(state: &mut WorkBrowserState, #[cfg(not(target_arch = "wasm32"))] controller: &mut crate::webview_runtime::WorkBrowserController, _placement: &Placement) -> Option<String> {
    state.address.clear();
    state.title = None;
    state.navigation_url = None;
    state.error = None;
    state.closed = true;
    None
}

#[cfg(not(target_arch = "wasm32"))]
pub fn sync_lifecycle_result(state: &mut WorkBrowserState, #[cfg(not(target_arch = "wasm32"))] controller: &mut crate::webview_runtime::WorkBrowserController, placement: &Placement) -> Result<bool, String> {
    // Focus can move directly between native browser windows. Keep every
    // visible surface in the group, but grant activation only from the host.
    let foreground = state.window_focused || placement.browser_group_focused;
    if !placement.surface_visible() || !controller.can_show(foreground) {
        controller.hide()?;
        return Ok(false);
    }
    if state.closed {
        return Ok(false);
    }

    let bounds = if let Some(viewport) = state.code_viewport {
        (viewport.width >= 1.0 && viewport.height >= 1.0).then(|| crate::webview_runtime::WebviewBounds {
            x: (placement.window_position.0 + viewport.x).round() as i32,
            y: (placement.window_position.1 + viewport.y).round() as i32,
            width: viewport.width.round() as u32,
            height: viewport.height.round() as u32,
        })
    } else if placement.work_mode {
        work_browser_bounds(placement.layout())
    } else {
        controller.hide()?;
        return Ok(false);
    };
    let Some(bounds) = bounds else {
        controller.hide()?;
        return Err("当前窗口尺寸不足以停靠内置浏览器".into());
    };
    let target = state.navigation_url.as_deref().unwrap_or(&state.address);
    let started = controller.ensure_started(target, bounds)?;
    controller.sync_bounds(bounds)?;
    controller.set_always_on_top(foreground)?;
    controller.set_visible(true)?;
    #[cfg(target_os = "macos")]
    controller.activate_if_requested(state.window_focused);
    Ok(started)
}

fn finish_runtime_result(state: &mut WorkBrowserState, result: Result<(), String>) -> Option<String> {
    match result {
        Ok(()) => {
            state.error = None;
            None
        }
        Err(error) => {
            let should_toast = state.error.as_deref() != Some(error.as_str());
            state.error = Some(error.clone());
            if should_toast { Some(error) } else { None }
        }
    }
}

use std::io::{self, BufRead, BufReader, Write};
use std::process::Child;
use std::sync::mpsc::{self, Receiver, TryRecvError};
use std::time::{Duration, Instant};

use desktop_app_launch::{ShijuAppLaunchState, ShijuAppsLoadState};
use desktop_assets::assets::Icon;
use desktop_ui_controls::status_animation::activity_spinner;
use desktop_ui_controls::system_settings_common::rounded_action_btn_style;
use desktop_ui_controls::tooltip::tooltip_dark_style;
#[cfg(target_os = "macos")]
use desktop_web_runtime::webview_runtime::activate_webview;
use desktop_web_runtime::webview_runtime::{EmbeddedWebviewFocus, WebviewBounds};
use desktop_web_runtime::work_browser::{browser_icon, toolbar_style};
use desktop_workspace::views::project::badge_styles::content_panel_style;
use gateway_shiju_app::ShijuAppLaunchDto;
use iced::widget::{Space, button, canvas, column, container, row, stack, text, tooltip};
use iced::{Alignment, Element, Length, Rectangle, Task, Theme};

use super::ShijuAppWindowMode;
use crate::app::state::ToastKind;
use crate::app::{App, Message, Screen};

const TOOLBAR_ICON_SIZE: f32 = 14.0;
const TOOLBAR_BUTTON_PADDING: f32 = 10.0;
const TOOLBAR_BUTTON_SIZE: f32 = TOOLBAR_ICON_SIZE + TOOLBAR_BUTTON_PADDING * 2.0;
const TOOLBAR_HEIGHT: f32 = TOOLBAR_BUTTON_SIZE + 8.0;

#[derive(Debug, Clone)]
pub(crate) enum Event {
    BackToCenter,
    Refresh,
    Close,
    SetFullscreen(bool),
    OpenIndependent,
    OpenExternal,
    OpenDownloads,
    IndependentPrepared { generation: u64, result: Result<ShijuAppLaunchDto, String> },
    ViewportChanged { generation: u64, fullscreen: bool, bounds: Rectangle },
    CheckProcess,
}

pub(crate) struct Preview {
    process: PreviewProcess,
    generation: u64,
    installation_id: String,
    title: String,
    version: Option<String>,
    fullscreen: bool,
    opening_independent: bool,
    viewport: Option<Rectangle>,
    bounds: Option<WebviewBounds>,
    visible: bool,
    always_on_top: bool,
    focus: EmbeddedWebviewFocus,
    #[cfg(target_os = "macos")]
    browser_group: Vec<u32>,
    download_toast_id: Option<usize>,
}

enum PreviewProcess {
    WaitingForViewport(ShijuAppLaunchDto),
    Running { child: Child, events: Receiver<ProcessEvent>, loading_deadline: Option<Instant> },
}

enum ProcessEvent {
    Ready,
    Focused(bool),
    DownloadFinished(bool),
    #[cfg(target_os = "macos")]
    FocusRequested,
}

impl Drop for Preview {
    fn drop(&mut self) {
        if let PreviewProcess::Running { child, .. } = &mut self.process {
            let _ = child.kill();
            let _ = child.wait();
        }
    }
}

impl Preview {
    pub(crate) fn new(
        target: ShijuAppLaunchDto,
        generation: u64,
        installation_id: String,
        version: Option<String>,
    ) -> Self {
        let title = target.name.clone();
        Self {
            process: PreviewProcess::WaitingForViewport(target),
            generation,
            installation_id,
            title,
            version,
            fullscreen: true,
            opening_independent: false,
            viewport: None,
            bounds: None,
            visible: false,
            always_on_top: true,
            focus: EmbeddedWebviewFocus::default(),
            #[cfg(target_os = "macos")]
            browser_group: Vec::new(),
            download_toast_id: None,
        }
    }

    fn start(
        &mut self,
        bounds: WebviewBounds,
        locale: config_ui::DesktopLocale,
    ) -> Result<(), crate::app::skill_hub::SkillHubError> {
        let PreviewProcess::WaitingForViewport(target) = &self.process else { return Ok(()) };
        let mut child = super::launch_shiju_app(
            target,
            &self.installation_id,
            locale,
            ShijuAppWindowMode::Embedded {
                x: bounds.x,
                y: bounds.y,
                width: bounds.width,
                height: bounds.height,
            },
        )?;
        let (events_tx, events) = mpsc::channel();
        let reader =
            child.stdout.take().ok_or(io::ErrorKind::BrokenPipe.into()).and_then(|stdout| {
                std::thread::Builder::new().name("shiju-webview-events".into()).spawn(move || {
                    for line in BufReader::new(stdout).lines().map_while(Result::ok) {
                        let event = match line.as_str() {
                            "shiju-app-ready" => ProcessEvent::Ready,
                            "embedded-webview-focus true" => ProcessEvent::Focused(true),
                            "embedded-webview-focus false" => ProcessEvent::Focused(false),
                            "webview-download-finished true" => ProcessEvent::DownloadFinished(true),
                            "webview-download-finished false" => ProcessEvent::DownloadFinished(false),
                            #[cfg(target_os = "macos")]
                            "shiju-app-focus-requested" => ProcessEvent::FocusRequested,
                            _ => continue,
                        };
                        if events_tx.send(event).is_err() {
                            break;
                        }
                    }
                })
            });
        if let Err(error) = reader {
            let _ = child.kill();
            let _ = child.wait();
            return Err(error.to_string().into());
        }
        self.process = PreviewProcess::Running {
            child,
            events,
            loading_deadline: Some(Instant::now() + Duration::from_secs(35)),
        };
        self.bounds = Some(bounds);
        Ok(())
    }

    fn is_loading(&self) -> bool {
        !matches!(&self.process, PreviewProcess::Running { loading_deadline: None, .. })
    }

    fn owns_launch(&self, launch: &ShijuAppLaunchState) -> bool {
        matches!(launch, ShijuAppLaunchState::Preparing { generation, installation_id }
            if *generation == self.generation && installation_id == &self.installation_id)
    }

    fn poll_process(&mut self) -> Result<(bool, Option<bool>), ()> {
        let PreviewProcess::Running { child, events, loading_deadline } = &mut self.process else {
            return Ok((false, None));
        };
        if !matches!(child.try_wait(), Ok(None)) {
            return Err(());
        }
        let mut became_ready = false;
        let mut download_finished = None;
        loop {
            match events.try_recv() {
                Ok(ProcessEvent::Ready) => became_ready |= loading_deadline.take().is_some(),
                Ok(ProcessEvent::Focused(focused)) => self.focus.set_helper_focused(self.visible && focused),
                Ok(ProcessEvent::DownloadFinished(success)) => download_finished = Some(success),
                #[cfg(target_os = "macos")]
                Ok(ProcessEvent::FocusRequested) => {
                    if self.visible {
                        self.focus.request_activation();
                    }
                }
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => return Err(()),
            }
        }
        if loading_deadline.is_some_and(|deadline| Instant::now() >= deadline) {
            return Err(());
        }
        Ok((became_ready, download_finished))
    }

    fn send(&mut self, command: &str) -> io::Result<()> {
        let PreviewProcess::Running { child, .. } = &mut self.process else {
            return Err(io::ErrorKind::BrokenPipe.into());
        };
        let stdin = child.stdin.as_mut().ok_or(io::ErrorKind::BrokenPipe)?;
        stdin.write_all(command.as_bytes())?;
        stdin.write_all(b"\n")?;
        stdin.flush()
    }

    #[cfg(target_os = "macos")]
    pub(crate) fn visible_pid(&self) -> Option<u32> {
        let PreviewProcess::Running { child, .. } = &self.process else { return None };
        self.visible.then(|| child.id())
    }

    #[cfg(target_os = "macos")]
    pub(crate) fn sync_browser_group(&mut self, pids: &[u32]) -> io::Result<()> {
        if self.visible && self.browser_group != pids {
            self.send(&desktop_web_runtime::webview_runtime::browser_group_command(pids))?;
            self.browser_group = pids.to_vec();
        }
        Ok(())
    }

    fn place(&mut self, bounds: Option<WebviewBounds>, window_focused: bool, foreground: bool) -> io::Result<()> {
        if let Some(bounds) = bounds {
            if self.bounds != Some(bounds) {
                self.send(&format!("move {} {}", bounds.x, bounds.y))?;
                self.send(&format!("resize {} {}", bounds.width, bounds.height))?;
                self.bounds = Some(bounds);
            }
            if self.always_on_top != foreground {
                self.send(if foreground { "raise" } else { "lower" })?;
                self.always_on_top = foreground;
            }
        }

        let visible = bounds.is_some();
        if self.visible != visible {
            self.send(if visible { "show" } else { "hide" })?;
            self.visible = visible;
            if !visible {
                self.focus = EmbeddedWebviewFocus::default();
                #[cfg(target_os = "macos")]
                self.browser_group.clear();
            }
        }
        #[cfg(target_os = "macos")]
        if visible
            && self.focus.take_activation_request(window_focused)
            && let PreviewProcess::Running { child, .. } = &self.process
        {
            activate_webview(child.id());
        }
        Ok(())
    }
}

fn tab_visible(app: &App) -> bool {
    crate::app::resource_tabs::visible::main(app, crate::app::message::shiju_apps::SHIJU_APPS_TAB_ID)
}

pub(crate) fn focused(app: &App) -> bool {
    app.shiju_app_preview.as_ref().is_some_and(|preview| {
        preview.visible && preview.focus.helper_focused() && tab_visible(app)
    })
}

pub(crate) fn is_fullscreen(app: &App) -> bool {
    tab_visible(app)
        && app.shiju_app_preview.as_ref().is_some_and(|preview| preview.fullscreen)
}

pub(crate) fn shows_download_toast(app: &App) -> bool {
    app.navigation_tabs.screen == Screen::ShijuApps
        && app.toast_state.active_toast.as_ref().is_some_and(|toast| {
            app.shiju_app_preview.as_ref().and_then(|preview| preview.download_toast_id)
                == Some(toast.id)
        })
}

pub(crate) fn view(app: &App, preview: &Preview) -> Element<'static, Message> {
    let i18n = desktop_i18n::I18n::new(app.general_settings.desktop_locale);
    let opening = preview.is_loading();
    let mut title = row![
        text(preview.title.clone())
            .size(13)
            .wrapping(iced::widget::text::Wrapping::None)
            .font(iced::Font { weight: iced::font::Weight::Semibold, ..iced::Font::DEFAULT })
    ]
    .spacing(8)
    .align_y(Alignment::Center);
    if let Some(version) = &preview.version {
        title = title.push(
            text(version.clone()).size(11).wrapping(iced::widget::text::Wrapping::None).style(
                |theme: &Theme| text::Style { color: Some(theme.palette().text.scale_alpha(0.74)) },
            ),
        );
    }

    let (fullscreen_icon, fullscreen_label) = if preview.fullscreen {
        (Icon::FullscreenExit, i18n.__("退出全屏"))
    } else {
        (Icon::Fullscreen, i18n.__("全屏"))
    };
    let mut heading = row![container(title).width(Length::Fill).clip(true)]
        .spacing(8)
        .align_y(Alignment::Center);
    if shows_download_toast(app) {
        heading = heading.push(container(crate::app::components::toast::view(app)).clip(true));
    }
    let actions = row![
        action(Icon::Download, i18n.__("下载记录"), Some(Event::OpenDownloads)),
        action(fullscreen_icon, fullscreen_label, Some(Event::SetFullscreen(!preview.fullscreen))),
        action(
            Icon::LayoutTextWindow,
            i18n.__("新窗口打开"),
            (!opening && !preview.opening_independent).then_some(Event::OpenIndependent),
        ),
        action(
            Icon::Globe,
            i18n.__("在外部浏览器中打开"),
            (!opening).then_some(Event::OpenExternal),
        ),
        action(Icon::ArrowClockwise, i18n.__("刷新"), (!opening).then_some(Event::Refresh)),
        action(Icon::X, i18n.__("关闭"), Some(Event::Close)),
    ];
    let toolbar = container(
        row![
            action(Icon::ChevronLeft, i18n.__("返回"), Some(Event::BackToCenter)),
            heading.width(Length::Fill),
            actions.spacing(4).align_y(Alignment::Center),
        ]
        .spacing(8)
        .align_y(Alignment::Center),
    )
    .height(TOOLBAR_HEIGHT)
    .width(Length::Fill)
    .padding([0, 8])
    .align_y(Alignment::Center)
    .style(|theme| {
        let mut style = toolbar_style(theme);
        style.border.radius = 0.0.into();
        style
    });

    let loading: Element<'_, Message> = if opening {
        let indicator = row![
            activity_spinner(app.status_animation_frame, 16.0).style(|theme: &Theme, _| {
                iced::widget::svg::Style { color: Some(theme.palette().text) }
            }),
            text(i18n.__("打开中")).size(13),
        ]
        .spacing(8)
        .align_y(Alignment::Center);
        container(indicator).center(Length::Fill).into()
    } else {
        Space::new().width(Length::Fill).height(Length::Fill).into()
    };

    let viewport =
        canvas(Viewport { generation: preview.generation, fullscreen: preview.fullscreen })
            .width(Length::Fill)
            .height(Length::Fill);

    container(column![toolbar, stack![loading, viewport]])
        .width(Length::Fill)
        .height(Length::Fill)
        .style(|theme| container::Style {
            background: content_panel_style(theme).background,
            ..Default::default()
        })
        .into()
}

fn action(icon: Icon, label: &'static str, event: Option<Event>) -> Element<'static, Message> {
    let control = button(browser_icon(icon).width(TOOLBAR_ICON_SIZE).height(TOOLBAR_ICON_SIZE))
        .width(TOOLBAR_BUTTON_SIZE)
        .height(TOOLBAR_BUTTON_SIZE)
        .padding(TOOLBAR_BUTTON_PADDING)
        .style(toolbar_button_style)
        .on_press_maybe(event.map(|msg| Message::ShijuAppPreview(Box::new(msg))));
    let tip = container(text(label).size(11).line_height(iced::Pixels(14.0))).padding([2, 6]);
    tooltip(control, tip, tooltip::Position::Top)
        .gap(1)
        .padding(0)
        .delay(Duration::from_millis(250))
        .style(tooltip_dark_style)
        .into()
}

fn toolbar_button_style(theme: &Theme, status: button::Status) -> button::Style {
    let mut style = rounded_action_btn_style(theme, status);
    style.border.radius = (TOOLBAR_BUTTON_SIZE / 2.0).into();
    style
}

struct Viewport {
    generation: u64,
    fullscreen: bool,
}

impl canvas::Program<Message> for Viewport {
    type State = Option<(u64, bool, Rectangle)>;

    fn update(
        &self,
        state: &mut Self::State,
        event: &canvas::Event,
        bounds: Rectangle,
        _: iced::mouse::Cursor,
    ) -> Option<canvas::Action<Message>> {
        let layout = (self.generation, self.fullscreen, bounds);
        if !matches!(event, iced::Event::Window(iced::window::Event::RedrawRequested(_)))
            || *state == Some(layout)
        {
            return None;
        }
        *state = Some(layout);
        Some(canvas::Action::publish(Message::ShijuAppPreview(Box::new(Event::ViewportChanged {
            generation: self.generation,
            fullscreen: self.fullscreen,
            bounds,
        }))))
    }

    fn draw(
        &self,
        _: &Self::State,
        _: &iced::Renderer,
        _: &Theme,
        _: Rectangle,
        _: iced::mouse::Cursor,
    ) -> Vec<canvas::Geometry> {
        Vec::new()
    }
}

fn bounds(app: &App, preview: &Preview, viewport: Rectangle) -> Option<WebviewBounds> {
    if app.main_window_id.is_none()
        || !tab_visible(app)
        || app.terminal.is_fullscreen
        || !matches!(app.startup_state, crate::app::state::NativeStartupState::Ready)
        || crate::app::webview_runtime::overlay_obscures_webview(app, !preview.fullscreen)
    {
        return None;
    }

    (viewport.width >= 1.0 && viewport.height >= 1.0).then(|| WebviewBounds {
        x: (app.window_position.0 + viewport.x).round() as i32,
        y: (app.window_position.1 + viewport.y).round() as i32,
        width: viewport.width.round() as u32,
        height: viewport.height.round() as u32,
    })
}

pub(crate) fn sync(app: &mut App) -> Option<Task<Message>> {
    let preview = app.shiju_app_preview.as_ref()?;
    let center_is_open = app
        .navigation_tabs
        .open_tabs
        .iter()
        .any(|tab| tab.id == crate::app::message::shiju_apps::SHIJU_APPS_TAB_ID);
    if !center_is_open || app.main_window_id.is_none() || app.shutdown_requested {
        close(app);
        return None;
    }

    let bounds = preview.viewport.and_then(|viewport| bounds(app, preview, viewport));
    let shown = tab_visible(app);
    let window_focused = app.work_browser.window_focused;
    let foreground = window_focused || crate::app::message::view::panel::work_browser::group_focused(app);
    let preview = app.shiju_app_preview.as_mut()?;
    if !shown {
        preview.viewport = None;
    }
    let bounds = bounds.filter(|_| preview.focus.can_show(foreground, preview.visible));
    if let Some(bounds) = bounds
        && let Err(error) = preview.start(bounds, app.general_settings.desktop_locale)
    {
        let generation = preview.generation;
        let installation_id = preview.installation_id.clone();
        close(app);
        return Some(crate::app::message::shiju_apps::report_launch_error(
            app,
            generation,
            installation_id,
            error,
        ));
    }
    let bounds = bounds.filter(|_| !preview.is_loading());
    if preview.place(bounds, window_focused, foreground).is_err() {
        return Some(disconnected(app));
    }
    None
}

pub(crate) fn update(app: &mut App, event: Event) -> Task<Message> {
    let Some(preview) = app.shiju_app_preview.as_mut() else {
        return Task::none();
    };

    match event {
        Event::BackToCenter | Event::Close => close(app),
        Event::Refresh => {
            if !preview.is_loading() && preview.send("reload").is_err() {
                return disconnected(app);
            }
        }
        Event::SetFullscreen(fullscreen) => {
            if preview.fullscreen != fullscreen {
                preview.fullscreen = fullscreen;
                preview.viewport = None;
            }
        }
        Event::OpenIndependent => return prepare_independent(app),
        Event::OpenExternal => {
            if !preview.is_loading() && preview.send("open-external").is_err() {
                return disconnected(app);
            }
        }
        Event::OpenDownloads => return crate::app::webview_runtime::open_downloads(app),
        Event::IndependentPrepared { generation, result } => {
            return open_independent(app, generation, result);
        }
        Event::ViewportChanged { generation, fullscreen, bounds } => {
            if preview.generation == generation && preview.fullscreen == fullscreen {
                preview.viewport = Some(bounds);
            }
        }
        Event::CheckProcess => {
            let Ok((became_ready, download_finished)) = preview.poll_process() else {
                app.request_window_redraw();
                return disconnected(app);
            };
            if became_ready && preview.owns_launch(&app.shiju_apps.launch) {
                app.shiju_apps.launch = ShijuAppLaunchState::Idle;
                if let ShijuAppsLoadState::Loaded(mine) = &mut app.shiju_apps.mine
                    && let Some(item) = mine
                        .apps
                        .iter_mut()
                        .find(|item| item.installation_id == preview.installation_id)
                {
                    item.presentation.last_used_at = Some(chrono::Utc::now().to_rfc3339());
                }
            }
            if became_ready || download_finished.is_some() {
                app.request_window_redraw();
            }
            if let Some(success) = download_finished {
                let message = if success {
                    "下载完成"
                } else {
                    "文件下载失败"
                };
                return show_download_toast(app, success, message);
            }
        }
    }
    Task::none()
}

fn show_download_toast(app: &mut App, success: bool, message: &str) -> Task<Message> {
    let task = app.show_localized_toast(ToastKind::Summary { success }, message, vec![]);
    if let Some(preview) = &mut app.shiju_app_preview {
        preview.download_toast_id = app.toast_state.active_toast.as_ref().map(|toast| toast.id);
    }
    task
}

pub(crate) fn is_visible(app: &App) -> bool {
    app.shiju_app_preview.as_ref().is_some_and(|preview| preview.visible)
}

pub(crate) fn open_find(app: &mut App) -> Option<Task<Message>> {
    let preview = app.shiju_app_preview.as_ref()?;
    if !preview.visible || !app.work_browser.window_focused || app.navigation_tabs.screen != Screen::ShijuApps {
        return None;
    }
    bounds(app, preview, preview.viewport?)?;
    let preview = app.shiju_app_preview.as_mut()?;
    if preview.send("find").is_err() {
        return Some(disconnected(app));
    }
    #[cfg(target_os = "macos")]
    if let PreviewProcess::Running { child, .. } = &preview.process {
        activate_webview(child.id());
    }
    Some(Task::none())
}

pub(crate) fn hide(app: &mut App) -> Task<Message> {
    if let Some(preview) = app.shiju_app_preview.as_mut()
        && preview.place(None, false, false).is_err()
    {
        return disconnected(app);
    }
    Task::none()
}

fn prepare_independent(app: &mut App) -> Task<Message> {
    let Some(preview) = app.shiju_app_preview.as_mut() else {
        return Task::none();
    };
    if preview.is_loading() || preview.opening_independent {
        return Task::none();
    }
    let Some(account) = app.account.active_account() else {
        return app.show_localized_toast(
            crate::app::state::ToastKind::Error,
            "登录识矩账户后打开应用",
            vec![],
        );
    };
    let credential = account.skill_hub_credential();
    let endpoint = crate::app::config::gateway_client_endpoint();
    let generation = preview.generation;
    let installation_id = preview.installation_id.clone();
    preview.opening_independent = true;

    Task::perform(
        async move {
            let credential = credential.gateway_credential().map_err(|error| error.to_string())?;
            desktop_session::session_gateway::gateway_shiju_app_prepare_launch_async(
                endpoint,
                &credential,
                &installation_id,
            )
            .await
        },
        move |result| Message::ShijuAppPreview(Box::new(Event::IndependentPrepared { generation, result })),
    )
}

fn open_independent(
    app: &mut App,
    generation: u64,
    result: Result<ShijuAppLaunchDto, String>,
) -> Task<Message> {
    let Some(preview) = app.shiju_app_preview.as_mut() else {
        return Task::none();
    };
    if preview.generation != generation || !preview.opening_independent {
        return Task::none();
    }
    preview.opening_independent = false;
    let target = match result {
        Ok(target) => target,
        Err(error) => {
            return app.show_localized_toast(
                crate::app::state::ToastKind::Error,
                "识矩应用启动预检失败：%s",
                vec![error.into()],
            );
        }
    };

    match super::launch_shiju_app(
        &target,
        &preview.installation_id,
        app.general_settings.desktop_locale,
        ShijuAppWindowMode::Independent,
    ) {
        Ok(child) => {
            let children = &mut app.web_navigation.independent_webview_children;
            children.retain_mut(|child| !matches!(child.try_wait(), Ok(Some(_))));
            children.push(child);
            Task::none()
        }
        Err(error) => {
            let task = app.show_error_toast(error.to_string());
            if let Some(toast) = &mut app.toast_state.active_toast {
                toast.localized_message = Some(error.message());
            }
            task
        }
    }
}

pub(crate) fn close(app: &mut App) {
    if let Some(preview) = app.shiju_app_preview.take() {
        if preview.owns_launch(&app.shiju_apps.launch) {
            app.shiju_apps.launch = ShijuAppLaunchState::Idle;
        }
    }
}

pub(crate) fn close_all(app: &mut App) {
    close(app);
    for window in app.main_windows.inactive_mut() {
        if let Some(preview) = window.shiju_app_preview.take()
            && preview.owns_launch(&window.shiju_apps.launch)
        {
            window.shiju_apps.launch = ShijuAppLaunchState::Idle;
        }
    }
}

pub(crate) fn disconnected(app: &mut App) -> Task<Message> {
    close(app);
    app.show_localized_toast(
        crate::app::state::ToastKind::Error,
        "应用预览已停止，请重新打开应用",
        vec![],
    )
}

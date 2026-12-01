//! Places the authenticated app WebView below its in-app controls.

use std::io::{self, BufRead, BufReader, Write};
use std::process::Child;
use std::sync::mpsc::{self, Receiver, TryRecvError};
use std::time::{Duration, Instant};

use desktop_app_launch::{ShijuAppLaunchState, ShijuAppsLoadState};
use desktop_assets::assets::Icon;
use desktop_ui_controls::status_animation::activity_spinner;
use desktop_ui_controls::system_settings_common::rounded_action_btn_style;
use desktop_ui_controls::tooltip::tooltip_dark_style;
use desktop_web_runtime::webview_runtime::WebviewBounds;
use desktop_web_runtime::work_browser::{browser_icon, toolbar_style};
use desktop_workspace::views::project::badge_styles::content_panel_style;
use gateway_shiju_app::ShijuAppLaunchDto;
use iced::widget::{Space, button, canvas, column, container, row, stack, text, tooltip};
use iced::{Alignment, Element, Length, Rectangle, Task, Theme};

use super::ShijuAppWindowMode;
use crate::app::{App, Message, Screen};

const TOOLBAR_ICON_SIZE: f32 = 14.0;
const TOOLBAR_BUTTON_PADDING: f32 = 10.0;
const TOOLBAR_BUTTON_SIZE: f32 = TOOLBAR_ICON_SIZE + TOOLBAR_BUTTON_PADDING * 2.0;
const TOOLBAR_HEIGHT: f32 = TOOLBAR_BUTTON_SIZE + 8.0;
// Keep bottom tooltips above the separately positioned native WebView.
const TOOLBAR_CONTENT_GAP: f32 = 18.0;

#[derive(Debug, Clone)]
pub(crate) enum Event {
    BackToCenter,
    Refresh,
    Close,
    SetFullscreen(bool),
    OpenIndependent,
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
}

enum PreviewProcess {
    WaitingForViewport(ShijuAppLaunchDto),
    Running { child: Child, loading: Option<(Receiver<()>, Instant)> },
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
        let (ready_tx, ready_rx) = mpsc::channel();
        let reader =
            child.stdout.take().ok_or(io::ErrorKind::BrokenPipe.into()).and_then(|stdout| {
                std::thread::Builder::new().name("shiju-webview-ready".into()).spawn(move || {
                    if BufReader::new(stdout)
                        .lines()
                        .map_while(Result::ok)
                        .any(|line| line == "shiju-app-ready")
                    {
                        let _ = ready_tx.send(());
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
            loading: Some((ready_rx, Instant::now() + Duration::from_secs(35))),
        };
        self.bounds = Some(bounds);
        Ok(())
    }

    fn is_loading(&self) -> bool {
        !matches!(&self.process, PreviewProcess::Running { loading: None, .. })
    }

    fn owns_launch(&self, launch: &ShijuAppLaunchState) -> bool {
        matches!(launch, ShijuAppLaunchState::Preparing { generation, installation_id }
            if *generation == self.generation && installation_id == &self.installation_id)
    }

    fn poll_ready(&mut self) -> Result<bool, ()> {
        let PreviewProcess::Running { child, loading } = &mut self.process else {
            return Ok(false);
        };
        if !matches!(child.try_wait(), Ok(None)) {
            return Err(());
        }
        let Some((ready, deadline)) = loading else { return Ok(false) };
        match ready.try_recv() {
            Ok(()) => {
                *loading = None;
                Ok(true)
            }
            Err(TryRecvError::Empty) if Instant::now() < *deadline => Ok(false),
            Err(_) => Err(()),
        }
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

    fn place(&mut self, bounds: Option<WebviewBounds>, window_focused: bool) -> io::Result<()> {
        if let Some(bounds) = bounds {
            if self.bounds != Some(bounds) {
                self.send(&format!("move {} {}", bounds.x, bounds.y))?;
                self.send(&format!("resize {} {}", bounds.width, bounds.height))?;
                self.bounds = Some(bounds);
            }
            if self.always_on_top != window_focused {
                self.send(if window_focused { "raise" } else { "lower" })?;
                self.always_on_top = window_focused;
            }
        }

        let visible = bounds.is_some();
        if self.visible != visible {
            self.send(if visible { "show" } else { "hide" })?;
            self.visible = visible;
        }
        Ok(())
    }
}

pub(crate) fn is_fullscreen(app: &App) -> bool {
    app.navigation_tabs.screen == Screen::ShijuApps
        && app.shiju_app_preview.as_ref().is_some_and(|preview| preview.fullscreen)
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
    let toolbar = container(
        row![
            action(Icon::ChevronLeft, i18n.__("返回"), Some(Event::BackToCenter)),
            container(title).width(Length::Fill).clip(true),
            row![
                action(
                    fullscreen_icon,
                    fullscreen_label,
                    Some(Event::SetFullscreen(!preview.fullscreen)),
                ),
                action(
                    Icon::LayoutTextWindow,
                    i18n.__("新窗口打开"),
                    (!opening && !preview.opening_independent).then_some(Event::OpenIndependent),
                ),
                action(Icon::ArrowClockwise, i18n.__("刷新"), (!opening).then_some(Event::Refresh)),
                action(Icon::X, i18n.__("关闭"), Some(Event::Close)),
            ]
            .spacing(4)
            .align_y(Alignment::Center),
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

    container(column![toolbar, stack![loading, viewport]].spacing(TOOLBAR_CONTENT_GAP))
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
        .style(|theme, status| {
            let mut style = rounded_action_btn_style(theme, status);
            style.border.radius = (TOOLBAR_BUTTON_SIZE / 2.0).into();
            style
        })
        .on_press_maybe(event.map(Message::ShijuAppPreview));
    let tip = container(text(label).size(11).line_height(iced::Pixels(14.0))).padding([2, 6]);
    tooltip(control, tip, tooltip::Position::Bottom)
        .gap(1)
        .padding(0)
        .delay(Duration::from_millis(250))
        .style(tooltip_dark_style)
        .into()
}

// Use the actual Iced content slot so the native view follows the sidebar and toolbar.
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
        Some(canvas::Action::publish(Message::ShijuAppPreview(Event::ViewportChanged {
            generation: self.generation,
            fullscreen: self.fullscreen,
            bounds,
        })))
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
    let install_confirmation = app.update_panel.app_installer_confirmation_request
        == Some(app.desktop_update.request)
        && !app.desktop_update.busy
        && app.desktop_update.ready.is_some();
    let sidebar_popover = !preview.fullscreen
        && (app.navigation_sidebar.work_sidebar_more_open
            || app.navigation_sidebar.work_sidebar_filter_open
            || app.workspace_state.project_tools_menu_path.is_some()
            || app.workspace_state.session_menu_id.is_some());
    // The helper owns a native window, so Iced overlays must hide it explicitly.
    if app.main_window_id.is_none()
        || app.navigation_tabs.screen != Screen::ShijuApps
        || !matches!(app.startup_state, crate::app::state::NativeStartupState::Ready)
        || crate::app::digital_employees::is_fullscreen(app)
        || app.navigation_panels.show_system_settings
        || app.navigation_panels.show_about_modal
        || app.account.details_open
        || app.notification_state.notifications_expanded
        || sidebar_popover
        || app.update_panel.show_cli_install_modal
        || install_confirmation
        || app.web_install.visible
        || app.input_feedback.error_message.is_some()
        || app.search.show_search_overlay
        || app.voice.insertion.onboarding
        || (app.voice.local_conversation.is_none() && app.voice.conversation.is_some())
        || app.pet_state.task_pet_size_draft.is_some()
        || app.skills_settings.plugin_install.is_some()
        || app.file_tree_interaction.file_tree_pending_delete.is_some()
        || app.project_editor.project_edit_path.is_some()
        || app.workspace_state.recent_project_remove_confirm_path.is_some()
        || app.session_state.session_rename_id.is_some()
        || app
            .session_state
            .chat_reset_menu_idx
            .is_some_and(|index| index < app.chat_view.chat.len())
        || app.session_state.chat_fork_dialog.as_ref().is_some_and(|dialog| {
            crate::app::message::chat::fork_session_anchor_is_current(&dialog.anchor, app)
        })
        || app.session_state.question_modal_request.is_some()
        || app.session_state.permission_modal_request.is_some()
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
    let preview = app.shiju_app_preview.as_mut()?;
    if app.navigation_tabs.screen != Screen::ShijuApps || app.navigation_panels.show_system_settings
    {
        preview.viewport = None;
    }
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
    preview.place(bounds, app.work_browser.window_focused).err().map(|_| disconnected(app))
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
        Event::IndependentPrepared { generation, result } => {
            return open_independent(app, generation, result);
        }
        Event::ViewportChanged { generation, fullscreen, bounds } => {
            if preview.generation == generation && preview.fullscreen == fullscreen {
                preview.viewport = Some(bounds);
            }
        }
        Event::CheckProcess => match preview.poll_ready() {
            Ok(true) if preview.owns_launch(&app.shiju_apps.launch) => {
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
            Err(()) => return disconnected(app),
            Ok(_) => {}
        },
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
        move |result| Message::ShijuAppPreview(Event::IndependentPrepared { generation, result }),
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
        if let PreviewProcess::Running { mut child, .. } = preview.process {
            let _ = child.kill();
            let _ = child.wait();
        }
    }
}

fn disconnected(app: &mut App) -> Task<Message> {
    close(app);
    app.show_localized_toast(
        crate::app::state::ToastKind::Error,
        "应用预览已停止，请重新打开应用",
        vec![],
    )
}

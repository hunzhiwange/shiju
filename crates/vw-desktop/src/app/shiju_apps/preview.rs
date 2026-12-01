//! Places the authenticated app WebView below its in-app controls.

use std::io::{self, Write};
use std::process::Child;

use desktop_assets::assets::Icon;
use desktop_ui_controls::system_settings_common::rounded_action_btn_style;
use desktop_web_runtime::webview_runtime::{WebviewBounds, WorkBrowserLayout, work_browser_bounds};
use desktop_web_runtime::work_browser::{browser_icon, toolbar_style};
use desktop_workspace::views::project::badge_styles::content_panel_style;
use iced::widget::{button, column, container, row, text};
use iced::{Alignment, Element, Length, Task, Theme};

use crate::app::{App, Message, Screen};

const PANEL_INSET: f32 = 8.0;
const TOOLBAR_HEIGHT: f32 = 46.0;

#[derive(Debug, Clone, Copy)]
pub(crate) enum Event {
    BackToCenter,
    Refresh,
    OpenFullscreen,
    CheckProcess,
}

pub(crate) struct Preview {
    child: Child,
    title: String,
    version: Option<String>,
    bounds: Option<WebviewBounds>,
    visible: bool,
    always_on_top: bool,
}

impl Preview {
    pub(crate) fn new(child: Child, title: String, version: Option<String>) -> Self {
        Self { child, title, version, bounds: None, visible: false, always_on_top: true }
    }

    fn send(&mut self, command: &str) -> io::Result<()> {
        let stdin = self.child.stdin.as_mut().ok_or(io::ErrorKind::BrokenPipe)?;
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

pub(crate) fn view(app: &App, preview: &Preview) -> Element<'static, Message> {
    let i18n = desktop_i18n::I18n::new(app.general_settings.desktop_locale);
    let mut title = column![
        text(preview.title.clone())
            .size(14)
            .wrapping(iced::widget::text::Wrapping::None)
            .font(iced::Font { weight: iced::font::Weight::Semibold, ..iced::Font::DEFAULT })
    ]
    .spacing(2);
    if let Some(version) = &preview.version {
        title = title.push(text(version.clone()).size(11).style(|theme: &Theme| text::Style {
            color: Some(theme.palette().text.scale_alpha(0.74)),
        }));
    }

    let toolbar = container(
        row![
            action(Icon::ChevronLeft, i18n.__("返回应用中心"), Event::BackToCenter),
            container(title).width(Length::Fill).clip(true),
            action(Icon::Fullscreen, i18n.__("全屏打开"), Event::OpenFullscreen),
            action(Icon::ArrowClockwise, i18n.__("刷新"), Event::Refresh),
        ]
        .spacing(8)
        .align_y(Alignment::Center),
    )
    .height(TOOLBAR_HEIGHT)
    .width(Length::Fill)
    .padding([0, 8])
    .align_y(Alignment::Center)
    .style(toolbar_style);

    let loading_label = if preview.visible { i18n.__("正在加载…") } else { "" };
    let loading = container(text(loading_label).size(13).style(|theme: &Theme| text::Style {
        color: Some(theme.palette().text.scale_alpha(0.74)),
    }))
    .center(Length::Fill);

    container(column![toolbar, loading].spacing(PANEL_INSET))
        .padding(PANEL_INSET)
        .width(Length::Fill)
        .height(Length::Fill)
        .style(content_panel_style)
        .into()
}

fn action(icon: Icon, label: &'static str, event: Event) -> Element<'static, Message> {
    button(row![browser_icon(icon), text(label).size(13)].spacing(5).align_y(Alignment::Center))
        .height(32)
        .padding([0, 8])
        .style(move |theme, status| {
            let mut style = rounded_action_btn_style(theme, status);
            style.border.radius = 6.0.into();
            if matches!(event, Event::BackToCenter) {
                style.text_color = theme.palette().primary;
                if status == button::Status::Active {
                    style.background = None;
                }
            }
            style
        })
        .on_press(Message::ShijuAppPreview(event))
        .into()
}

fn bounds(app: &App) -> Option<WebviewBounds> {
    use crate::app::components::{tab_bar::TAB_BAR_HEIGHT, top_bar::TOP_BAR_HEIGHT};

    let install_confirmation = app.update_panel.app_installer_confirmation_request
        == Some(app.desktop_update.request)
        && !app.desktop_update.busy
        && app.desktop_update.ready.is_some();
    // The helper owns a native window, so Iced overlays must hide it explicitly.
    if app.main_window_id.is_none()
        || app.navigation_tabs.screen != Screen::ShijuApps
        || !matches!(app.startup_state, crate::app::state::NativeStartupState::Ready)
        || crate::app::digital_employees::is_fullscreen(app)
        || app.navigation_panels.show_system_settings
        || app.navigation_panels.show_about_modal
        || app.account.details_open
        || app.notification_state.notifications_expanded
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

    work_browser_bounds(WorkBrowserLayout {
        window_x: app.window_position.0,
        window_y: app.window_position.1,
        window_width: app.window_size.0,
        window_height: app.window_size.1,
        work_sidebar_width: 0.0,
        work_divider_width: 0.0,
        top_bar_height: TOP_BAR_HEIGHT + TAB_BAR_HEIGHT,
        resource_header_height: TOOLBAR_HEIGHT + PANEL_INSET * 2.0,
        horizontal_inset: PANEL_INSET,
        bottom_inset: crate::app::impls::STATUS_BAR_HEIGHT + PANEL_INSET,
        split_ratio: 0.0,
        resource_fullscreen: true,
        resource_half_fullscreen: false,
    })
}

pub(crate) fn sync(app: &mut App) -> Option<Task<Message>> {
    app.shiju_app_preview.as_ref()?;
    let center_is_open = app
        .navigation_tabs
        .open_tabs
        .iter()
        .any(|tab| tab.id == crate::app::message::shiju_apps::SHIJU_APPS_TAB_ID);
    if !center_is_open || app.main_window_id.is_none() || app.shutdown_requested {
        close(app);
        return None;
    }

    let bounds = bounds(app);
    let preview = app.shiju_app_preview.as_mut()?;
    preview.place(bounds, app.work_browser.window_focused).err().map(|_| disconnected(app))
}

pub(crate) fn update(app: &mut App, event: Event) -> Task<Message> {
    let Some(preview) = app.shiju_app_preview.as_mut() else {
        return Task::none();
    };

    match event {
        Event::BackToCenter => close(app),
        Event::Refresh => {
            if preview.send("reload").is_err() {
                return disconnected(app);
            }
        }
        Event::OpenFullscreen => {
            if preview.send("open-independent-fullscreen").is_err() {
                return disconnected(app);
            }
            if let Some(preview) = app.shiju_app_preview.take() {
                app.web_navigation.independent_webview_children.push(preview.child);
            }
        }
        Event::CheckProcess => {
            if !matches!(preview.child.try_wait(), Ok(None)) {
                return disconnected(app);
            }
        }
    }
    Task::none()
}

pub(crate) fn close(app: &mut App) {
    if let Some(mut preview) = app.shiju_app_preview.take() {
        let _ = preview.child.kill();
        let _ = preview.child.wait();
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

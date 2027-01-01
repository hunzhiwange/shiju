use std::path::Path;
use std::time::Duration;

use desktop_assets::assets::Icon;
use desktop_ui_controls::glass::{
    GlassElevation, GlassSurfaceConfig, ResolvedGlassTokens, VisualQualityMode,
    glass_container_style, glass_surface,
};
use desktop_ui_controls::system_settings_common::{
    icon_svg, rounded_action_btn_style, white_label_button_background,
};
use desktop_ui_controls::tooltip::tooltip_glass_style;
use iced::widget::{
    Space, Stack, button, canvas, container, mouse_area, opaque, pin, stack, text, tooltip,
};
use iced::{Background, Border, Color, Element, Length, Padding, Shadow, Theme, Vector};

use super::cli_workbench;
use super::i18n::I18n;
use super::message::{TaskBoardMessage, ViewMessage, task_board, terminal, view};
use super::state::{LayoutMode, ToastKind, WorkspaceMode};
use super::workbench_projects::Event;
use super::{App, Message, Screen};

mod orb;

const WIDTH: f32 = 286.0;
const HEIGHT: f32 = 144.0;
const ORB_SIZE: f32 = 28.0;
const TARGET_SIZE: f32 = 25.33;
const DOCK_WIDTH: f32 = 176.0;
const DOCK_HEIGHT: f32 = 88.0;
const DOCK_RADIUS: f32 = 24.0;

#[derive(Clone, Copy)]
pub(crate) enum Destination {
    Git,
    Workbench,
    WorkbenchFromDock,
    ProjectTerminal,
    TaskBoard,
}

impl Destination {
    fn screen(self) -> Option<Screen> {
        match self {
            Self::Git => Some(Screen::GitWorkbench),
            Self::Workbench | Self::WorkbenchFromDock => Some(Screen::CliWorkbench),
            Self::ProjectTerminal => None,
            Self::TaskBoard => Some(Screen::TaskBoard),
        }
    }
}

fn available(app: &App) -> bool {
    !app.navigation_panels.show_system_settings
        && app.input_feedback.error_message.is_none()
        && !task_board::history_navigation_blocked(app)
        && surface_idle(app)
}

pub(super) fn surface_idle(app: &App) -> bool {
    if cli_workbench::terminal_panel_visible(app)
        && (app.terminal_ssh.has_dialog()
            || app.terminal.group_rename.is_some()
            || app.terminal.tabs.iter().any(|tab| tab.edit_title.is_some()))
    {
        return false;
    }
    match app.navigation_tabs.screen {
        Screen::CliWorkbench => !app.cli_workbench.has_dialog(),
        Screen::Project => {
            app.workspace_state.new_session_picker_project.is_none()
                && !app.current_session_runtime_ref().is_some_and(|runtime| {
                    runtime.acp_options_state.open && runtime.acp_agent.is_some()
                })
        }
        _ => true,
    }
}

fn source_directory(app: &App) -> Option<&str> {
    match app.navigation_tabs.screen {
        Screen::Project | Screen::TaskBoard if app.navigation_tabs.project_path.is_some() => {
            app.navigation_tabs.project_path.as_deref()
        }
        Screen::GitWorkbench => app.git_workbench.switcher_project_directory(),
        Screen::CliWorkbench => app.cli_workbench.switcher_project_directory(),
        _ if cli_workbench::terminal_panel_visible(app) => app.terminal_project_path(),
        _ => None,
    }
    .filter(|directory| !directory.is_empty())
}

fn destination_directory(app: &App, target: Destination) -> Option<&str> {
    match target {
        Destination::WorkbenchFromDock => app.terminal_project_path(),
        Destination::Git | Destination::Workbench => {
            app.workbench_projects.linked_directory().or_else(|| source_directory(app))
        }
        _ => source_directory(app),
    }
}

fn expanded_in_window(app: &App) -> bool {
    app.workbench_projects.switcher_screen.is_some_and(|(id, screen)| {
        app.main_window_id == Some(id)
            && app.navigation_tabs.screen == screen
            && app.work_browser.window_focused
            && !app.main_windows.is_background_update()
    })
}

pub(super) fn close_if_hidden(app: &mut App) {
    if app.workbench_projects.switcher_screen.is_some()
        && !app.main_windows.is_background_update()
        && (!expanded_in_window(app) || !available(app))
    {
        app.workbench_projects.switcher_screen = None;
    }
}

pub(super) fn navigate(app: &mut App, source: Screen, target: Destination) -> iced::Task<Message> {
    app.workbench_projects.switcher_screen = None;
    if source != app.navigation_tabs.screen
        || (Some(source) == target.screen() && !matches!(target, Destination::WorkbenchFromDock))
    {
        return iced::Task::none();
    }
    if matches!(target, Destination::ProjectTerminal) {
        return if surface_idle(app) {
            open_current_project_terminal(app)
        } else {
            iced::Task::none()
        };
    }
    if !available(app) {
        return iced::Task::none();
    }
    let directory = destination_directory(app, target).map(str::to_owned);
    match (target, directory) {
        (Destination::Git, Some(directory)) => super::git_workbench::open_project(app, directory),
        (Destination::Workbench | Destination::WorkbenchFromDock, Some(directory))
            if source != Screen::CliWorkbench
                || source_directory(app) != Some(directory.as_str()) =>
        {
            app.update(Message::CliWorkbench(Box::new(cli_workbench::Event::OpenProject(directory))))
        }
        (Destination::TaskBoard, Some(directory)) => {
            task_board::update(app, TaskBoardMessage::OpenWorkProjectTasks(directory))
        }
        _ => iced::Task::none(),
    }
}

pub(super) fn project_terminal_active(app: &App) -> bool {
    if app.navigation_tabs.screen != Screen::Project
        || app.navigation_tabs.project_path.is_none()
        || app.navigation_tabs.project_path.as_deref() != app.terminal_project_path()
        || app.navigation_panels.show_system_settings
        || app.terminal.is_fullscreen
        || !cli_workbench::terminal_dock_visible(app)
    {
        return false;
    }
    if app.mobile_layout.mode() == LayoutMode::Mobile {
        return !app.mobile_layout.drawer_open && !app.mobile_layout.mine_open;
    }
    match app.navigation_mode.workspace_mode {
        WorkspaceMode::Code => {
            !app.git.git_diff_half_fullscreen || app.chat_interaction.chat_panel_half_fullscreen
        }
        WorkspaceMode::Work => {
            !app.navigation_workspace.work_chat_fullscreen
                && !app.navigation_workspace.work_resource_fullscreen
                && !(app.navigation_workspace.work_resource_half_fullscreen
                    && app.navigation_workspace.work_resources_visible
                    && !app.navigation_workspace.work_chat_half_fullscreen)
        }
    }
}

pub(super) fn terminal_entry_message(app: &App) -> Message {
    if project_terminal_active(app)
        || (cli_workbench::terminal_dock_visible(app)
            && app.terminal_project_path().is_none()
            && source_directory(app).is_none())
    {
        return Message::View(Box::new(ViewMessage::ToggleTerminalPanel));
    }
    Message::WorkbenchProjects(Box::new(Event::SwitchSurface(
        app.navigation_tabs.screen,
        Destination::ProjectTerminal,
    )))
}

pub(super) fn terminal_directory_available(app: &App, directory: &str) -> bool {
    let path = Path::new(directory);
    path.is_absolute()
        && path.is_dir()
        && !app
            .workbench_projects
            .active_removed()
            .is_some_and(|removed| removed.contains(directory))
}

fn open_current_project_terminal(app: &mut App) -> iced::Task<Message> {
    if !super::config::gateway_client_endpoint().is_loopback() {
        return app.show_localized_toast(ToastKind::Error, "远端终端只能通过网关 PTY 打开", vec![]);
    }
    let directory = if let Some(directory) =
        app.workbench_projects.linked_directory().or(app.navigation_tabs.project_path.as_deref())
    {
        if !terminal_directory_available(app, directory) {
            return app.show_localized_toast(ToastKind::Error, "项目目录不存在或不可访问", vec![]);
        }
        directory.to_owned()
    } else if let Some(directory) = app
        .terminal_project_path()
        .into_iter()
        .chain(source_directory(app))
        .find(|path| terminal_directory_available(app, path))
    {
        directory.to_owned()
    } else {
        return show_project_terminal_panel(app);
    };

    let (tab_id, _) = desktop_workspace::projects::project_tab(&directory);
    let open = if app.navigation_tabs.screen == Screen::Project
        && app.navigation_tabs.project_path.as_deref() == Some(directory.as_str())
    {
        iced::Task::none()
    } else if app.navigation_tabs.open_tabs.iter().any(|tab| tab.id == tab_id) {
        view::update(app, ViewMessage::TabSelected(tab_id))
    } else {
        app.open_project_and_index(directory.clone())
    };
    app.navigation_panels.show_system_settings = false;
    app.navigation_panels.close_menu();
    app.mobile_layout.drawer_open = false;
    app.mobile_layout.mine_open = false;
    app.select_terminal_project(directory);
    if app.terminal.is_fullscreen {
        app.terminal.set_fullscreen(false);
    }
    match app.navigation_mode.workspace_mode {
        WorkspaceMode::Code => {
            app.chat_interaction.chat_panel_fullscreen = false;
            app.git.git_diff_fullscreen = false;
            app.git.git_diff_half_fullscreen = false;
        }
        WorkspaceMode::Work => {
            app.navigation_workspace.work_chat_fullscreen = false;
            app.navigation_workspace.work_resource_fullscreen = false;
            app.navigation_workspace.work_resource_half_fullscreen = false;
        }
    }
    iced::Task::batch([open, show_project_terminal_panel(app)])
}

pub(super) fn show_project_terminal_panel(app: &mut App) -> iced::Task<Message> {
    let show = if cli_workbench::terminal_dock_visible(app) {
        let group = super::terminal::dock_group(app);
        super::terminal::activate_group(app, group);
        terminal::event::focus_active_terminal(app)
    } else {
        view::update(app, ViewMessage::ToggleTerminalPanel)
    };
    iced::Task::batch([show, terminal::reap_retired_task(app)])
}

pub(super) fn with_switcher<'a>(app: &App, base: Element<'a, Message>) -> Element<'a, Message> {
    let is_available = available(app);
    let expanded = is_available && expanded_in_window(app);
    let backdrop: Element<'_, Message> = if expanded {
        let close =
            Message::WorkbenchProjects(Box::new(Event::SwitcherExpanded(app.navigation_tabs.screen, false)));
        let style = switcher_backdrop_style(&app.appearance.glass_tokens);
        opaque(
            mouse_area(
                container(Space::new().width(Length::Fill).height(Length::Fill))
                    .style(move |_| style),
            )
            .on_press(close),
        )
    } else {
        Space::new().into()
    };
    let layer: Element<'_, Message> = if is_available {
        let bottom = (super::impls::STATUS_BAR_HEIGHT - ORB_SIZE) / 2.0;
        container(switcher(app))
            .width(Length::Fill)
            .height(Length::Fill)
            .align_x(iced::alignment::Horizontal::Center)
            .align_y(iced::alignment::Vertical::Bottom)
            .padding(Padding::default().bottom(bottom))
            .into()
    } else {
        Space::new().into()
    };
    stack![base, backdrop, layer].into()
}

fn switcher_backdrop_style(tokens: &ResolvedGlassTokens) -> container::Style {
    let background = if tokens.quality_mode == VisualQualityMode::ReducedTransparency {
        Color::TRANSPARENT
    } else {
        tokens.modal_backdrop.scale_alpha(0.24)
    };
    container::Style { background: Some(Background::Color(background)), ..Default::default() }
}

#[cfg(test)]
fn switcher_dock_style(tokens: &ResolvedGlassTokens) -> container::Style {
    glass_container_style(tokens, GlassElevation::Elevated, DOCK_RADIUS)
}

fn switcher(app: &App) -> Element<'static, Message> {
    let screen = app.navigation_tabs.screen;
    let expanded = expanded_in_window(app);
    let i18n = I18n::new(app.general_settings.desktop_locale);
    let tokens = app.appearance.glass_tokens.clone();
    let tip_style = tooltip_glass_style(&tokens);
    let open = Message::WorkbenchProjects(Box::new(Event::SwitcherExpanded(screen, true)));
    let close = Message::WorkbenchProjects(Box::new(Event::SwitcherExpanded(screen, false)));
    let center = button(canvas(orb::Orb { expanded }).width(ORB_SIZE).height(ORB_SIZE))
        .padding(0)
        .style(|_, _| button::Style::default())
        .on_press(open.clone());
    let center = tooltip(center, text(i18n.__("切换项目视图")).size(12), tooltip::Position::Top)
        .delay(Duration::from_millis(500))
        .padding(6)
        .style(move |_| tip_style);
    let center_x = WIDTH / 2.0;
    let center_y = HEIGHT - ORB_SIZE / 2.0;
    let mut menu = Stack::with_children([Space::new().width(WIDTH).height(HEIGHT).into()]);
    if expanded {
        let dock_config = GlassSurfaceConfig {
            elevation: GlassElevation::Elevated,
            radius: DOCK_RADIUS,
            show_top_specular: true,
            padding: Padding::ZERO,
            ..Default::default()
        };
        let dock = glass_surface(
            Space::new().width(DOCK_WIDTH).height(DOCK_HEIGHT).into(),
            &tokens,
            dock_config,
        );
        menu = menu.push(
            pin(opaque(container(dock).width(DOCK_WIDTH).height(DOCK_HEIGHT)))
                .x(center_x - DOCK_WIDTH / 2.0)
                .y(HEIGHT - DOCK_HEIGHT),
        );
    }
    menu = menu.push(
        pin(opaque(mouse_area(center).on_enter(open)))
            .x(center_x - ORB_SIZE / 2.0)
            .y(center_y - ORB_SIZE / 2.0),
    );
    for (target, icon, label, offset_x, offset_y) in [
        (Destination::Git, Icon::GitBranch, "Git 工作台", -54.0, -15.0),
        (Destination::Workbench, Icon::Grid1x2, "我的工作台", -20.0, -43.5),
        (Destination::TaskBoard, Icon::ClipboardCheck, "任务池", 20.0, -43.5),
        (Destination::ProjectTerminal, Icon::FolderClosed, "聊天终端", 54.0, -15.0),
    ]
    .into_iter()
    .filter(|_| expanded)
    {
        let enabled = matches!(target, Destination::ProjectTerminal)
            || destination_directory(app, target).is_some();
        let active = match target {
            Destination::ProjectTerminal => project_terminal_active(app),
            _ => Some(screen) == target.screen(),
        };
        let text_primary = tokens.text_primary;
        let text_subtle = tokens.text_subtle;
        let icon = icon_svg(icon, 11.33).style(move |_theme: &Theme, _| iced::widget::svg::Style {
            color: Some(if active {
                Color::WHITE
            } else if enabled {
                text_primary
            } else {
                text_subtle
            }),
        });
        let btn_tokens = tokens.clone();
        let control = button(container(icon).center_x(TARGET_SIZE).center_y(TARGET_SIZE))
            .padding(0)
            .on_press_maybe(
                enabled.then_some(Message::WorkbenchProjects(Box::new(Event::SwitchSurface(screen, target)))),
            )
            .style(move |theme, status| target_glass_style(&btn_tokens, theme, status, active));
        let control = tooltip(control, text(i18n.__(label)).size(12), tooltip::Position::Top)
            .padding(6)
            .gap(5)
            .style(move |_| tip_style);
        menu = menu.push(
            pin(control)
                .x(center_x + offset_x - TARGET_SIZE / 2.0)
                .y(center_y + offset_y - TARGET_SIZE / 2.0),
        );
    }
    let area = mouse_area(menu).on_exit(close);
    if expanded { opaque(area) } else { area.into() }
}

fn target_glass_style(
    tokens: &ResolvedGlassTokens,
    theme: &Theme,
    status: button::Status,
    active: bool,
) -> button::Style {
    let palette = theme.extended_palette();
    let hovered = matches!(status, button::Status::Hovered | button::Status::Pressed);
    let base = glass_container_style(tokens, GlassElevation::Elevated, TARGET_SIZE / 2.0);
    let mut style = rounded_action_btn_style(theme, status);
    style.background = if active {
        Some(white_label_button_background(palette.primary.strong.color).into())
    } else if hovered {
        Some(Background::Color(tokens.sidebar_hover_pill))
    } else {
        base.background
    };
    style.border = Border {
        color: if active {
            palette.primary.base.color
        } else if hovered {
            palette.primary.base.color.scale_alpha(0.72)
        } else {
            tokens.hairline
        },
        width: 1.0,
        radius: (TARGET_SIZE / 2.0).into(),
    };
    style.shadow = if active {
        Shadow {
            color: palette.primary.base.color.scale_alpha(0.40),
            offset: Vector::new(0.0, 2.0),
            blur_radius: 10.0,
        }
    } else if hovered {
        Shadow {
            color: tokens.shadow_elevated.color,
            offset: Vector::new(0.0, 3.0),
            blur_radius: 12.0,
        }
    } else {
        tokens.shadow_card
    };
    style.text_color = if active { Color::WHITE } else { tokens.text_primary };
    style
}

#[cfg(test)]
#[path = "project_switcher_tests.rs"]
mod tests;

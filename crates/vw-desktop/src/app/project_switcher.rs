use std::path::Path;
use std::time::Duration;

use desktop_assets::assets::Icon;
use desktop_ui_controls::system_settings_common::{
    icon_svg, rounded_action_btn_style, white_label_button_background,
};
use desktop_ui_controls::tooltip::tooltip_dark_style;
use iced::widget::{
    Space, Stack, button, canvas, container, mouse_area, opaque, pin, stack, text, tooltip,
};
use iced::{Element, Length, Theme};

use super::cli_workbench::{self, Surface};
use super::i18n::I18n;
use super::message::terminal;
use super::state::ToastKind;
use super::workbench_projects::Event;
use super::{App, Message, Screen};

mod orb;

const WIDTH: f32 = 286.0;
const HEIGHT: f32 = 144.0;
const ORB_SIZE: f32 = 28.0;
const TARGET_SIZE: f32 = 38.0;
pub(super) const TERMINAL_TAB_ID: &str = "project_terminal";

#[derive(Clone, Copy)]
pub(crate) enum Destination {
    Git,
    Workbench,
    AppTerminal,
    ProjectTerminal,
}

impl Destination {
    fn screen(self) -> Screen {
        match self {
            Self::Git => Screen::GitWorkbench,
            Self::Workbench => Screen::CliWorkbench,
            Self::AppTerminal => Screen::AppTerminal,
            Self::ProjectTerminal => Screen::ProjectTerminal,
        }
    }
}

fn available(app: &App) -> bool {
    !app.navigation_panels.show_system_settings
        && app.input_feedback.error_message.is_none()
        && surface_idle(app)
}

fn surface_idle(app: &App) -> bool {
    let terminal_idle = || {
        !app.terminal_ssh.has_dialog()
            && app.terminal.group_rename.is_none()
            && app.terminal.tabs.iter().all(|tab| tab.edit_title.is_none())
    };
    match app.navigation_tabs.screen {
        Screen::CliWorkbench => !app.cli_workbench.has_dialog(),
        Screen::AppTerminal => !app.app_terminal.has_dialog(),
        Screen::ProjectTerminal => terminal_idle(),
        Screen::Project => {
            app.workspace_state.new_session_picker_project.is_none()
                && !app.current_session_runtime_ref().is_some_and(|runtime| {
                    runtime.acp_options_state.open && runtime.acp_agent.is_some()
                })
                && (!cli_workbench::terminal_panel_visible(app) || terminal_idle())
        }
        _ => true,
    }
}

fn source_directory(app: &App) -> Option<&str> {
    match app.navigation_tabs.screen {
        Screen::GitWorkbench => app.git_workbench.switcher_project_directory(),
        Screen::CliWorkbench => app.cli_workbench.switcher_project_directory(),
        Screen::AppTerminal => app.app_terminal.switcher_project_directory(),
        Screen::ProjectTerminal => app.terminal_project_path(),
        Screen::Project if cli_workbench::terminal_panel_visible(app) => app.terminal_project_path(),
        _ => None,
    }
    .filter(|directory| !directory.is_empty())
}

pub(super) fn close_if_hidden(app: &mut App) {
    if let Some(screen) = app.workbench_projects.switcher_screen
        && (screen != app.navigation_tabs.screen || !available(app))
    {
        app.workbench_projects.switcher_screen = None;
    }
}

pub(super) fn navigate(app: &mut App, source: Screen, target: Destination) -> iced::Task<Message> {
    app.workbench_projects.switcher_screen = None;
    let settings = app.navigation_panels.show_system_settings;
    if source != app.navigation_tabs.screen || (source == target.screen() && !settings) {
        return iced::Task::none();
    }
    let permitted = if matches!(target, Destination::ProjectTerminal) {
        settings || surface_idle(app)
    } else {
        available(app)
    };
    if !permitted {
        return iced::Task::none();
    }
    let directory = source_directory(app).map(str::to_owned);
    match (target, directory) {
        (Destination::ProjectTerminal, directory) => {
            let candidates = [
                directory,
                app.workbench_projects.terminal_directory.clone(),
                app.navigation_tabs.project_path.clone(),
            ];
            open_project_terminal(app, candidates.into_iter().flatten())
        }
        (Destination::Git, Some(directory)) => super::git_workbench::open_project(app, directory),
        (Destination::Workbench | Destination::AppTerminal, Some(directory)) => {
            let surface = Surface::from_screen(target.screen()).expect("CLI workbench destination");
            let message = cli_workbench::Event::OpenProject(directory);
            app.update(surface.message(message))
        }
        (_, None) => iced::Task::none(),
    }
}

pub(super) fn terminal_entry_message(app: &App) -> Message {
    Message::WorkbenchProjects(Event::SwitchSurface(
        app.navigation_tabs.screen,
        Destination::ProjectTerminal,
    ))
}

fn terminal_directory_available(app: &App, directory: &str) -> bool {
    let path = Path::new(directory);
    path.is_absolute() && path.is_dir()
        && !app.workbench_projects.active_removed().is_some_and(|removed| removed.contains(directory))
}

pub(super) fn open_project_terminal(
    app: &mut App,
    candidates: impl IntoIterator<Item = String>,
) -> iced::Task<Message> {
    if !super::config::gateway_client_endpoint().is_loopback() {
        return app.show_localized_toast(ToastKind::Error, "远端终端只能通过网关 PTY 打开", vec![]);
    }
    let directory = candidates.into_iter().find(|path| terminal_directory_available(app, path));
    let tabs = &mut app.navigation_tabs;
    if !tabs.open_tabs.iter().any(|tab| tab.id == TERMINAL_TAB_ID) {
        tabs.open_tabs.push(desktop_navigation::components::top_bar::types::AppTab {
            id: TERMINAL_TAB_ID.into(),
            title: I18n::new(app.general_settings.desktop_locale).__("项目终端").into(),
            screen: Screen::ProjectTerminal,
            project_path: None,
        });
    }
    tabs.active_tab_id = Some(TERMINAL_TAB_ID.into());
    tabs.screen = Screen::ProjectTerminal;
    app.session_state.session_view_cache.navigation_generation += 1;
    app.navigation_panels.show_system_settings = false;
    app.navigation_panels.close_menu();
    activate_terminal(app, directory)
}

fn activate_terminal(app: &mut App, directory: Option<String>) -> iced::Task<Message> {
    let has_project = directory.is_some();
    app.show_project_terminal(directory);
    iced::Task::batch([
        super::workbench_projects::ensure_project_catalog(app),
        if has_project { terminal::event::focus_active_terminal(app) } else { iced::Task::none() },
        terminal::reap_retired_task(app),
    ])
}

pub(super) fn sync_terminal(app: &mut App) -> iced::Task<Message> {
    let active = app.navigation_tabs.screen == Screen::ProjectTerminal;
    if active == app.terminal.is_standalone() {
        return iced::Task::none();
    }
    if active {
        let directory = app.workbench_projects.terminal_directory.clone().filter(|path| {
            super::config::gateway_client_endpoint().is_loopback() && terminal_directory_available(app, path)
        });
        activate_terminal(app, directory)
    } else {
        app.leave_project_terminal();
        terminal::reap_retired_task(app)
    }
}

pub(super) fn with_switcher<'a>(app: &App, base: Element<'a, Message>) -> Element<'a, Message> {
    let layer: Element<'_, Message> = if available(app) {
        let bottom = super::impls::STATUS_BAR_HEIGHT - ORB_SIZE / 2.0;
        container(switcher(app))
            .width(Length::Fill)
            .height(Length::Fill)
            .align_x(iced::alignment::Horizontal::Center)
            .align_y(iced::alignment::Vertical::Bottom)
            .padding(iced::Padding::default().bottom(bottom))
            .into()
    } else {
        Space::new().into()
    };
    stack![base, layer].into()
}

fn switcher(app: &App) -> Element<'static, Message> {
    let screen = app.navigation_tabs.screen;
    let expanded = app.workbench_projects.switcher_screen == Some(screen);
    let has_project = source_directory(app).is_some();
    let i18n = I18n::new(app.general_settings.desktop_locale);
    let open = Message::WorkbenchProjects(Event::SwitcherExpanded(screen, true));
    let close = Message::WorkbenchProjects(Event::SwitcherExpanded(screen, false));
    let center = button(canvas(orb::Orb { expanded }).width(ORB_SIZE).height(ORB_SIZE))
        .padding(0)
        .style(|_, _| button::Style::default())
        .on_press(open.clone());
    let center = tooltip(center, text(i18n.__("切换项目视图")).size(12), tooltip::Position::Top)
        .delay(Duration::from_millis(500))
        .padding(6)
        .style(tooltip_dark_style);
    let mut menu = Stack::with_children([
        Space::new().width(WIDTH).height(HEIGHT).into(),
        pin(opaque(mouse_area(center).on_enter(open)))
            .x((WIDTH - ORB_SIZE) / 2.0)
            .y(HEIGHT - ORB_SIZE)
            .into(),
    ]);
    for (target, icon, label, x, y) in [
        (Destination::Git, Icon::GitBranch, "Git 工作台", 35.0, 86.0),
        (Destination::Workbench, Icon::Grid1x2, "我的工作台", 88.0, 29.0),
        (Destination::AppTerminal, Icon::Terminal, "应用终端", WIDTH - 88.0, 29.0),
        (Destination::ProjectTerminal, Icon::FolderClosed, "项目终端", WIDTH - 35.0, 86.0),
    ]
    .into_iter()
    .filter(|(target, ..)| expanded && (has_project || matches!(target, Destination::ProjectTerminal)))
    {
        let active = screen == target.screen();
        let icon = icon_svg(icon, 17.0).style(move |theme: &Theme, _| iced::widget::svg::Style {
            color: Some(if active {
                iced::Color::WHITE
            } else {
                theme.palette().text
            }),
        });
        let control = button(container(icon).center_x(TARGET_SIZE).center_y(TARGET_SIZE))
            .padding(0)
            .on_press(Message::WorkbenchProjects(Event::SwitchSurface(screen, target)))
            .style(move |theme, status| target_style(theme, status, active));
        let control = tooltip(control, text(i18n.__(label)).size(12), tooltip::Position::Top)
            .padding(6)
            .gap(5)
            .style(tooltip_dark_style);
        menu = menu.push(pin(control).x(x - TARGET_SIZE / 2.0).y(y - TARGET_SIZE / 2.0));
    }
    let area = mouse_area(menu).on_exit(close);
    if expanded { opaque(area) } else { area.into() }
}

fn target_style(theme: &Theme, status: button::Status, active: bool) -> button::Style {
    let palette = theme.extended_palette();
    let hovered = matches!(status, button::Status::Hovered | button::Status::Pressed);
    let mut style = rounded_action_btn_style(theme, status);
    style.background = Some(
        if active {
            white_label_button_background(palette.primary.strong.color)
        } else if hovered {
            palette.background.strong.color
        } else {
            palette.background.base.color
        }
        .into(),
    );
    style.border = iced::Border {
        color: if active || hovered {
            palette.primary.base.color
        } else {
            palette.secondary.weak.color
        },
        width: 1.0,
        radius: (TARGET_SIZE / 2.0).into(),
    };
    style.shadow = iced::Shadow {
        color: palette.primary.base.color.scale_alpha(if hovered || active { 0.45 } else { 0.2 }),
        offset: iced::Vector::new(0.0, 2.0),
        blur_radius: 10.0,
    };
    style
}

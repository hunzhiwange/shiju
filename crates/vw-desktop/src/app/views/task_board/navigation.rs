use crate::app::components::system_settings::task_settings;
use crate::app::components::system_settings_common::{icon_svg, settings_divider};
use crate::app::i18n::I18n;
use crate::app::message::{ProjectMessage, TaskBoardMessage, ViewMessage};
use crate::app::{App, Message};
use desktop_assets::assets::Icon;
use desktop_ui_controls::animated_switch::activity_orb;
use desktop_ui_controls::system_settings_common::settings_divider_style;
use desktop_ui_controls::tooltip::tooltip_dark_style;
use iced::widget::{Space, button, column, container, row, text, tooltip};
use iced::{Alignment, Element, Length};

const RAIL_WIDTH: f32 = 70.0;
const DIVIDER_WIDTH: f32 = 1.0;
pub(super) const WIDTH: f32 = RAIL_WIDTH + DIVIDER_WIDTH;

pub(in crate::app) fn view(app: &App, sidebar_visible: bool) -> Element<'_, Message> {
    let i18n = I18n::new(app.general_settings.desktop_locale);
    let board = &app.task_board;
    let configuring = task_settings::active_tab(app).is_some();
    let navigate = |message| {
        if configuring {
            Message::Batch(vec![Message::View(Box::new(ViewMessage::ToggleSystemSettings)), message])
        } else {
            message
        }
    };
    let detail_project = (board.task_board_viewing_logs.is_some()
        && board.work_log.is_none()
        && !board.task_board_worktree_pixel_office
        && !board.detail.project.is_empty())
    .then_some(board.detail.project.as_str());
    let project = if configuring {
        task_settings::project_path(app)
    } else {
        detail_project.or_else(|| super::project::selected_project_path(app))
    };
    let create_task = project.map(|path| TaskBoardMessage::CreateTaskInProject(path.to_owned()));
    let create_task = create_task.or_else(|| {
        (app.board_project().is_some()
            || !app.workspace_state.recent_projects.is_empty())
        .then_some(TaskBoardMessage::CreateTask)
    });
    let create = entry(
        Icon::Plus,
        i18n.__("新建"),
        create_task.map(|msg| Message::TaskBoard(Box::new(msg))).map(navigate),
        false,
        true,
    );
    let toggle = TaskBoardMessage::SetWorkSidebarVisible(!sidebar_visible).into();
    #[cfg(not(target_arch = "wasm32"))]
    let toggle = if configuring {
        Message::WorkbenchProjects(Box::new(crate::app::workbench_projects::Event::ToggleTaskSettingsSidebar))
    } else {
        toggle
    };
    let rail = column![
        create,
        entry(
            Icon::Search,
            i18n.__("搜索"),
            Some(navigate(TaskBoardMessage::SearchWorkTasks(Some(String::new())).into())),
            false,
            false,
        ),
        container(settings_divider()).padding([4, 5]),
        entry(
            Icon::Clipboard,
            i18n.__("工作"),
            Some(if configuring {
                Message::View(Box::new(ViewMessage::ToggleSystemSettings))
            } else if app.task_board.task_board_worktree_pixel_office {
                TaskBoardMessage::ToggleWorktreePixelOffice(false).into()
            } else if app.task_board.work_log.is_some() {
                TaskBoardMessage::WorkLog(desktop_task_board::work_log::Event::Close).into()
            } else if app.task_board.work_detail_inline {
                TaskBoardMessage::SelectDetailTab(crate::app::state::TaskBoardDetailTab::Basic)
                    .into()
            } else {
                TaskBoardMessage::CloseTaskLogs.into()
            }),
            !configuring,
            false,
        ),
        entry(Icon::ChatTextFill, i18n.__("聊天"), Some(navigate(open_chat(app))), false, false,),
        entry(
            Icon::Clock,
            i18n.__("自动化"),
            Some(navigate(Message::View(Box::new(ViewMessage::OpenCron)))),
            false,
            false,
        ),
        entry(
            Icon::Robot,
            i18n.__("团队"),
            Some(navigate(Message::View(Box::new(ViewMessage::OpenAgentManagement(None))))),
            false,
            false,
        ),
        entry(
            Icon::Gear,
            i18n.__("配置"),
            (!configuring).then_some(Message::View(Box::new(ViewMessage::OpenSystemSettingsTab(
                desktop_settings_shell::SystemTab::TaskWorkflow,
            )))),
            configuring,
            false,
        ),
        scheduler_status(
            i18n,
            board.scheduler_dispatch_enabled,
            board.scheduler_dispatch_request.is_some(),
            has_running_scheduler_tasks(board),
        ),
        Space::new().height(Length::Fill),
        sidebar_toggle(i18n, sidebar_visible, toggle),
    ]
    .spacing(4)
    .width(Length::Fill)
    .height(Length::Fill);
    row![
        container(rail)
            .width(RAIL_WIDTH)
            .height(Length::Fill)
            .padding([10, 5])
            .style(super::style::rail_surface),
        container(Space::new())
            .width(DIVIDER_WIDTH)
            .height(Length::Fill)
            .style(settings_divider_style),
    ]
    .into()
}

fn has_running_scheduler_tasks(board: &desktop_task_board::state::State) -> bool {
    !board.task_board_executor.running_tasks.is_empty()
        || board
            .task_board_tasks
            .iter()
            .any(|task| task.status == desktop_task_model::TaskStatus::Running)
        || board
            .execution_sessions
            .runs
            .iter()
            .any(desktop_task_board::execution_sessions::is_active)
}

fn scheduler_status(
    i18n: I18n,
    enabled: Option<bool>,
    pending: bool,
    has_running_tasks: bool,
) -> Element<'static, Message> {
    let (status, action, message) = match (enabled, pending) {
        (_, true) => ("正在同步全局任务调度", None, None),
        (Some(true), false) => {
            ("全局任务调度已启用", Some("暂停自动派发"), Some(TaskBoardMessage::StopExecution))
        }
        (Some(false), false) => {
            ("全局任务调度已暂停", Some("恢复自动派发"), Some(TaskBoardMessage::StartExecution))
        }
        (None, false) => ("无法获取全局任务调度状态", None, None),
    };
    let control = button(activity_orb(enabled == Some(true) && has_running_tasks))
        .padding(4)
        .style(|theme, status| {
            let mut style = super::style::quiet_action(theme, status);
            style.border.radius = 999.0.into();
            style
        })
        .on_press_maybe(message.map(Message::from));
    let mut label = column![text(i18n.__(status)).size(12)].spacing(3);
    if let Some(action) = action {
        label = label.push(text(i18n.__(action)).size(11));
    }
    let toggle = tooltip(control, label, tooltip::Position::Right)
        .gap(6)
        .padding(7)
        .style(tooltip_dark_style);
    container(toggle).center_x(Length::Fill).into()
}

fn sidebar_toggle(i18n: I18n, visible: bool, toggle: Message) -> Element<'static, Message> {
    let control = button(icon_svg(Icon::LayoutSidebar, 17.0).style(super::style::muted_icon))
        .padding(8)
        .style(move |theme, status| super::style::toolbar_icon_button(theme, status, visible))
        .on_press(toggle);
    let label = i18n.__(if visible { "收起侧边栏" } else { "展开侧边栏" });
    let toggle = tooltip(control, text(label).size(12), tooltip::Position::Right)
        .gap(6)
        .padding(7)
        .style(tooltip_dark_style);
    container(toggle).center_x(Length::Fill).into()
}

fn open_chat(app: &App) -> Message {
    let Some(path) = app.board_project().as_deref() else {
        return Message::View(Box::new(ViewMessage::GoHome));
    };
    let (tab_id, _) = desktop_workspace::projects::project_tab(path);
    if app.navigation_tabs.open_tabs.iter().any(|tab| tab.id == tab_id) {
        Message::View(Box::new(ViewMessage::TabSelected(tab_id)))
    } else {
        Message::Project(Box::new(ProjectMessage::OpenRecentPressed(path.to_owned())))
    }
}

fn entry(
    icon: Icon,
    label: &str,
    message: Option<Message>,
    selected: bool,
    primary: bool,
) -> Element<'_, Message> {
    let mut glyph = icon_svg(icon, 16.0);
    if primary {
        let enabled = message.is_some();
        glyph = glyph.style(move |theme, _| iced::widget::svg::Style {
            color: Some(if enabled {
                theme.palette().primary
            } else {
                super::style::create_button(theme, button::Status::Disabled).text_color
            }),
        });
    } else {
        glyph = glyph.style(super::style::muted_icon);
    }
    button(
        column![glyph, text(label).size(10)]
            .spacing(3)
            .width(Length::Fill)
            .align_x(Alignment::Center),
    )
    .width(Length::Fill)
    .height(44)
    .padding([6, 3])
    .style(move |theme, status| {
        if primary {
            super::style::create_button(theme, status)
        } else {
            super::style::navigation_button(theme, status, selected)
        }
    })
    .on_press_maybe(message)
    .into()
}

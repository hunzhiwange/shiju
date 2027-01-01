use desktop_assets::assets::Icon;
use desktop_terminal::terminal_panel::{TAB_HEIGHT, TAB_TOOLBAR_BUTTON_WIDTH, tab_context_menu};
use desktop_ui_controls::overlays::point_below::PointBelowOverlay;
use desktop_ui_controls::right_click_area::RightClickArea;
use desktop_ui_controls::single_line_label::SingleLineLabel;
use desktop_ui_controls::system_settings_common::icons::{icon_btn_style, icon_btn_svg_style};
use desktop_ui_controls::system_settings_common::theme::is_dark_theme;
use desktop_ui_controls::system_settings_common::*;
use desktop_ui_controls::tooltip::tooltip_dark_style;
use desktop_workspace::views::project::components::session_row::running_session_indicator;
use gateway_interaction::PendingPermissionReplyDto;
use iced::{
    Alignment, Border, Color, Element, Length, Theme,
    widget::{
        Column, Space, button, checkbox, column, container, pane_grid, responsive, row, svg, text,
        text::Wrapping, text_input, tooltip,
    },
    window,
};
use vw_api_types::cli_workbench::{
    AcpModelSource, CliWorkbenchAgentActivity, CliWorkbenchDraftAction,
    CliWorkbenchMessageState as Delivery, CliWorkbenchProcessState as Process,
    CliWorkbenchRecoveryReason as RecoveryReason, CliWorkbenchRecoveryStatus as RecoveryStatus,
    CliWorkbenchTarget,
};

use super::{
    AgentLaunch, App, Dialog, Message, Project, SessionKey, Surface, Tab, Workbench,
    WorkbenchTaskMode, conversation,
    update::{Action, Event, draft_text},
};
use crate::app::components::sidebar_divider::with_sidebar_divider;
use crate::app::components::terminal_panel::{group_strip, group_tab};
use crate::app::components::workbench_sidebar::{
    matches_project, project_avatar_row, project_header, project_query, sidebar_button,
    sidebar_header, sidebar_note, sidebar_section, sidebar_surface, vertical, with_project_menu,
};
use crate::app::i18n::I18n;

pub(super) const DIALOG_INPUT: &str = "cli-workbench-dialog-input";
pub(super) const SIDEBAR_AGENT_ICON_SIZE: f32 = 13.0;

const TOOLBAR_BUTTON_INSET: f32 = 3.0;

#[derive(Clone, Copy)]
pub(super) struct View {
    pub(super) window: window::Id,
    pub(super) i18n: I18n,
    locale: config_ui::DesktopLocale,
    pub(super) surface: Surface,
    status_animation_frame: usize,
}

impl View {
    pub(super) fn msg(self, action: Action) -> Message {
        self.surface.message(Event::Window(self.window, action))
    }

    pub(super) fn label(self, source: &'static str) -> &'static str {
        self.i18n.__(source)
    }
}

impl View {
    fn new(app: &App, window: window::Id, surface: Surface) -> Self {
        let locale = app.general_settings.desktop_locale;
        Self {
            window,
            i18n: I18n::new(locale),
            locale,
            surface,
            status_animation_frame: app.status_animation_frame,
        }
    }
}

pub(crate) fn terminal_launch_menu(
    app: &App,
    group: u64,
    local_pane: pane_grid::Pane,
) -> Element<'static, Message> {
    let state = &app.terminal_ssh;
    let i18n = I18n::new(app.general_settings.desktop_locale);
    let new_shell = move || {
        Message::Terminal(Box::new(desktop_terminal::message::TerminalMessage::AddToPane(local_pane)))
    };
    let gateway = state
        .terminal_ssh_project(app.terminal_project_path(), group)
        .filter(|(_, project)| !project.disconnected && !state.starting);
    let Some((window, (id, project))) = app.main_window_id.zip(gateway) else {
        return launch_menu(i18n, [LaunchChoice::shell(i18n)], false, move |_| new_shell());
    };
    let ui = View::new(app, window, Surface::Terminal);
    let project_id = id.to_owned();
    let gateway_pane =
        project.layout_panes(group).map_or(project.panes.focused, |panes| panes.focused);
    launch_menu(i18n, launch_choices(state, i18n), false, move |choice| match choice.target {
        CliWorkbenchTarget::Shell => new_shell(),
        target => ui.msg(Action::Start(project_id.clone(), group, target, gateway_pane)),
    })
}

pub(crate) fn terminal_gateway_view(
    app: &App,
    group: u64,
    resource_tab: bool,
) -> Option<Element<'_, Message>> {
    let state = &app.terminal_ssh;
    if !state.terminal_ssh_visible(app.terminal_project_path(), group) {
        return None;
    }
    let (id, project) = state.selected_project()?;
    let ui = View::new(app, app.main_window_id?, Surface::Terminal);
    let dock_fullscreen = (!resource_tab).then_some(app.terminal.is_fullscreen);
    Some(workspace(app, ui, state, id, project, group, None, dock_fullscreen))
}

pub(crate) fn terminal_gateway_tabs(app: &App, layout: u64) -> Option<Element<'_, Message>> {
    use desktop_terminal::terminal_panel::pane_header;

    let state = &app.terminal_ssh;
    let (project_id, project) = state.terminal_ssh_project(app.terminal_project_path(), layout)?;
    let panes = project.layout_panes(layout)?;
    let ui = View::new(app, app.main_window_id?, Surface::Terminal);
    let tabs: Vec<_> = panes
        .grid
        .iter()
        .flat_map(|(_, pane)| pane.tabs.iter())
        .filter_map(|&id| project.tab_for_view(id))
        .map(|tab| {
            let title = workbench_tab_title(ui.i18n, state, tab);
            (tab.view_id, title, move || tab_indicator(ui, project, tab))
        })
        .collect();
    if tabs.is_empty() {
        return None;
    }
    let menu_tab = project.tab_menu.filter(|_| project.active_layout == layout);
    let can_duplicate_menu_tab = menu_tab
        .and_then(|(id, _, _)| project.tab_for_view(id))
        .is_some_and(|tab| super::update::can_duplicate_tab(state, project, tab));
    let header = pane_header(
        &panes.instance,
        tabs,
        Some(0),
        can_duplicate_menu_tab,
        true,
        menu_tab.map(|(id, _, _)| id),
        menu_tab.map(|(_, x, y)| (x, y)),
        ui.locale,
        row![local_terminal_tab(ui, true)].align_y(Alignment::Center),
        Some(ui.msg(Action::NewLocalShell)),
        move |message| ui.msg(Action::Panel(project_id.into(), layout, message)),
    );
    Some(crate::app::components::terminal_panel::terminal_header_drop_target(app, header, layout))
}

fn tab_indicator(
    ui: View,
    project: &Project,
    tab: &Tab,
) -> Option<Element<'static, desktop_terminal::message::Message>> {
    match AgentStatus::for_tab(project, tab) {
        Some(AgentStatus::Working) => {
            Some(running_session_indicator(&tab.session.id, ui.status_animation_frame))
        }
        Some(AgentStatus::NeedsInput) => Some(agent_attention_dot()),
        _ => None,
    }
}

fn local_terminal_tab(ui: View, selected: bool) -> Element<'static, Message> {
    toolbar_icon(
        Icon::Terminal,
        ui.label("本地终端"),
        TOOLBAR_BUTTON_INSET,
        (!selected).then(|| ui.msg(Action::ShowLocalTerminal)),
    )
}

pub(crate) fn terminal_overlay<'a>(
    app: &'a App,
    base: Element<'a, Message>,
) -> Element<'a, Message> {
    let state = &app.terminal_ssh;
    if Surface::Terminal.dialog_visible(app)
        && !crate::app::digital_employees::chat_picker::is_open(app)
        && let Some(id) = app.main_window_id
    {
        return overlay(app, View::new(app, id, Surface::Terminal), state, base);
    }
    base
}

pub(crate) fn view(app: &App, id: window::Id) -> Element<'_, Message> {
    let ui = View::new(app, id, Surface::Workbench);
    let state = &app.cli_workbench;
    let mut project_tabs = app
        .navigation_tabs
        .open_tabs
        .iter()
        .rev()
        .filter(|tab| tab.screen == crate::app::Screen::Project);
    let current_project = app.navigation_tabs.project_path.as_ref();
    let return_to_project = project_tabs
        .clone()
        .find(|tab| tab.project_path.as_ref() == current_project)
        .or_else(|| project_tabs.next())
        .filter(|_| !crate::app::resource_tabs::apps::workbench_visible(app))
        .map(|tab| tab.id.as_str());
    responsive(move |size| {
        let selected = state
            .selected
            .as_ref()
            .and_then(|id| state.projects.get(id).map(|project| (id, project)));
        let main = || match selected {
            Some((id, project)) => workspace(
                app,
                ui,
                state,
                id,
                project,
                project.active_layout,
                return_to_project,
                None,
            ),
            None => {
                let label = if state.discovering { "加载中" } else { "请选择项目" };
                let prompt = container(text(ui.label(label)).size(16)).center(Length::Fill);
                column![
                    container(workbench_navigation(ui, state, return_to_project)).padding([5, 7]),
                    prompt,
                ]
                .into()
            }
        };
        let content: Element<'_, Message> = if state.sidebar_layout.collapsed() {
            container(main()).width(Length::Fill).height(Length::Fill).style(sidebar_surface).into()
        } else if size.width < 680.0 {
            let sidebar = sidebar(app, ui, state, tooltip::Position::Bottom);
            column![container(sidebar).height(146), main()].spacing(8).into()
        } else {
            let grid =
                pane_grid::PaneGrid::new(&state.sidebar_layout.workspace, |_, terminal, _| {
                    let body = if *terminal {
                        container(main())
                            .width(Length::Fill)
                            .height(Length::Fill)
                            .style(sidebar_surface)
                            .into()
                    } else {
                        sidebar(app, ui, state, tooltip::Position::Right)
                    };
                    pane_grid::Content::new(body)
                });
            let grid =
                with_sidebar_divider(grid, move |event| ui.msg(Action::ResizeSidebarWidth(event)));
            container(grid).style(settings_divider_style).into()
        };
        let error = state.error.or_else(|| {
            selected.and_then(|(_, project)| {
                project
                    .disconnected
                    .then_some("工作台与网关断开连接")
                    .or(project.approval_error.then_some("无法读取工作台审批"))
            })
        });
        let base = column![].spacing(6);
        let base = if let Some(error) = error {
            base.push(settings_error_banner(ui.label(error).to_owned()))
        } else {
            base
        };
        let base = container(base.push(content))
            .padding(10)
            .width(Length::Fill)
            .height(Length::Fill)
            .into();
        let base = with_project_menu(
            app,
            crate::app::project_order::ProjectList::Page(crate::app::Screen::CliWorkbench),
            base,
        );
        let base = with_agent_menu(ui, state, base);
        if crate::app::digital_employees::chat_picker::is_open(app) {
            base
        } else {
            overlay(app, ui, state, base)
        }
    })
    .into()
}

fn overlay<'a>(app: &App, ui: View, state: &'a Workbench, base: Element<'a, Message>) -> Element<'a, Message> {
    match &state.dialog {
        Some(Dialog::Collaboration(key, token)) => {
            super::collaboration::view(app, ui, state, key, token, base)
        }
        Some(Dialog::Ssh(panel)) => super::ssh::view(ui, base, state, panel),
        Some(Dialog::ReadDraft(key, request)) => draft_dialog(ui, base, state, key, request),
        Some(Dialog::LaunchAgent(dialog)) => agent_launch_dialog(ui, base, state, dialog),
        Some(dialog) => dialog_view(ui, base, dialog),
        None => base,
    }
}

pub(super) fn control<'a>(
    label: impl Into<String>,
    action: Option<Message>,
    primary: bool,
) -> button::Button<'a, Message> {
    button(text(label.into()).size(13).wrapping(Wrapping::Glyph))
        .padding([6, 9])
        .style(if primary { primary_action_btn_style } else { rounded_action_btn_style })
        .on_press_maybe(action)
}

fn sidebar<'a>(
    app: &'a App,
    ui: View,
    state: &'a Workbench,
    tooltip_position: tooltip::Position,
) -> Element<'a, Message> {
    let grid = pane_grid::PaneGrid::new(&state.sidebar_layout.sections, |_, agents, _| {
        pane_grid::Content::new(if *agents {
            sidebar_agents_section(ui, state, tooltip_position)
        } else {
            sidebar_projects(app, ui, state, tooltip_position)
        })
    });
    let grid =
        with_sidebar_divider(grid, move |event| ui.msg(Action::ResizeSidebarSections(event)));
    container(grid).style(settings_divider_style).into()
}

fn workbench_navigation(
    ui: View,
    state: &Workbench,
    return_to_project: Option<&str>,
) -> Element<'static, Message> {
    let back = return_to_project.map(|id| {
        toolbar_icon(
            Icon::ArrowLeft,
            ui.label("返回项目"),
            TOOLBAR_BUTTON_INSET,
            Some(Message::View(Box::new(crate::app::message::ViewMessage::TabSelected(id.to_owned())))),
        )
    });
    row![]
        .extend(back)
        .push(projects_sidebar_toggle(ui, state))
        .push(ssh_button(ui))
        .spacing(4)
        .into()
}

fn ssh_button(ui: View) -> Element<'static, Message> {
    toolbar_icon(
        Icon::Globe,
        ui.label("SSH 连接"),
        TOOLBAR_BUTTON_INSET,
        Some(ui.msg(Action::Ssh(super::ssh::Action::Open))),
    )
}

fn projects_sidebar_toggle(ui: View, state: &Workbench) -> Element<'static, Message> {
    let (icon, label) = if state.sidebar_layout.collapsed() {
        (Icon::LayoutSidebarReverse, "展开侧边栏")
    } else {
        (Icon::LayoutSidebar, "收起侧边栏")
    };
    toolbar_icon(
        icon,
        ui.label(label),
        TOOLBAR_BUTTON_INSET,
        Some(ui.msg(Action::ToggleProjectsSidebar)),
    )
}

fn sidebar_projects<'a>(
    app: &'a App,
    ui: View,
    state: &'a Workbench,
    tooltip_position: tooltip::Position,
) -> Element<'a, Message> {
    let list = crate::app::project_order::ProjectList::Page(crate::app::Screen::CliWorkbench);
    let projects_header =
        project_header(app, list, (!state.discovering).then_some(ui.msg(Action::Refresh)));
    let query = project_query(app, list);
    let mut matches: Vec<_> = state
        .projects
        .iter()
        .filter(|(_, project)| matches_project(&query, &project.name, &project.directory))
        .collect();
    app.project_order.sort(&mut matches, |(_, project)| &project.directory);
    let mut projects = column![].spacing(3);
    if matches.is_empty() {
        let label = match (state.discovering, state.surface, query.is_empty()) {
            (true, Surface::Workbench, _) => "正在读取工作台项目…",
            (true, _, _) => "正在读取项目…",
            (false, _, false) => "未找到匹配的项目",
            (false, _, true) => "暂无项目",
        };
        projects = projects.push(sidebar_note(ui.label(label)));
    }
    for (id, project) in matches {
        let selected = state.selected.as_ref() == Some(id);
        projects = projects.push(project_avatar_row(
            app,
            list,
            project.name.clone(),
            &project.directory,
            Some(id),
            selected,
            Some(ui.msg(Action::SelectProject(id.clone()))),
            tooltip_position,
        ));
    }
    if !query.is_empty() {
        return sidebar_section(projects_header, projects);
    }
    let mut drafts = state
        .projects
        .iter()
        .flat_map(|(project_id, project)| {
            project.tabs.iter().flat_map(move |(session, tab)| {
                tab.drafts.iter().map(move |draft| (project_id, project, session, tab, draft))
            })
        })
        .peekable();
    if drafts.peek().is_some() {
        projects = projects.push(sidebar_note(ui.label("待提交草稿")));
        for (project_id, project, session, tab, draft) in drafts {
            let key = SessionKey { project: project_id.clone(), session: session.clone() };
            projects = projects.push(
                control(
                    format!(
                        "{} · {} #{}",
                        project.name,
                        tab_label(state, tab),
                        id_suffix(&draft.id.request_id)
                    ),
                    Some(ui.msg(Action::ShowDraft(key, draft.id.request_id.clone()))),
                    false,
                )
                .width(Length::Fill),
            );
        }
    }

    sidebar_section(projects_header, projects)
}

fn sidebar_agents_section<'a>(
    ui: View,
    state: &'a Workbench,
    tooltip_position: tooltip::Position,
) -> Element<'a, Message> {
    let grouped = state.group_agents_by_project;
    let sort = settings_select([false, true], Some(grouped), move |grouped| {
        ui.msg(Action::GroupAgentsByProject(grouped))
    })
    .format_labels(move |grouped| {
        ui.label(if *grouped { "按项目分组" } else { "按优先级排序" }).into()
    })
    .menu_icon(if grouped { Icon::FolderClosed } else { Icon::Clock }, 176.0)
    .trigger_tooltip(ui.label("智能体排序"), tooltip::Position::Bottom)
    .width(30)
    .height(26.0);
    let refreshing = state.refreshing || state.discovering;
    let refresh = toolbar_icon(
        Icon::ArrowClockwise,
        ui.label(if refreshing { "刷新中…" } else { "刷新状态" }),
        TOOLBAR_BUTTON_INSET,
        (!refreshing).then_some(ui.msg(Action::RefreshAgentStatus)),
    );
    let mut actions = row![refresh, sort].spacing(3).align_y(Alignment::Center);
    if grouped && state.disconnected_agents().next().is_some() {
        actions =
            actions.push(clear_disconnected_agents_button(ui, Action::ClearDisconnectedAgents));
    }
    let agents_header = sidebar_header(ui.label("智能体"), actions.into());
    sidebar_section(agents_header, agent_sessions(ui, state, tooltip_position))
}

fn clear_disconnected_agents_button(ui: View, action: Action) -> Element<'static, Message> {
    toolbar_icon(Icon::Trash, ui.label("一键清理"), TOOLBAR_BUTTON_INSET, Some(ui.msg(action)))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum AgentStatus {
    NeedsInput,
    Working,
    Ready,
    Idle,
    Running,
    Stopping,
    Disconnected,
}

impl AgentStatus {
    pub(super) fn for_tab(project: &Project, tab: &Tab) -> Option<Self> {
        use CliWorkbenchAgentActivity as Activity;

        if tab.hidden || matches!(tab.session.target, CliWorkbenchTarget::Shell) {
            return None;
        }
        Some(match tab.session.state {
            Process::Exited => return None,
            _ if project.disconnected => Self::Disconnected,
            _ if tab.stopping => Self::Stopping,
            Process::WaitingForApproval => Self::NeedsInput,
            Process::Running => match tab.session.agent_activity {
                Some(Activity::NeedsInput) => Self::NeedsInput,
                Some(Activity::Working) => Self::Working,
                Some(Activity::Idle) => Self::Idle,
                None if matches!(tab.session.target, CliWorkbenchTarget::Acp { .. }) => {
                    Self::Working
                }
                None => Self::Running,
            },
            Process::Ready => Self::Ready,
            Process::Stopping => Self::Stopping,
            Process::Disconnected => Self::Disconnected,
        })
    }

    pub(super) fn show_attention_dot(self, grouped: bool) -> bool {
        grouped && self == Self::NeedsInput
    }

    fn label(self) -> &'static str {
        match self {
            Self::NeedsInput => "需要处理",
            Self::Working => "正在执行",
            Self::Ready => "就绪",
            Self::Idle => "空闲",
            Self::Running => "运行中",
            Self::Stopping => "正在停止",
            Self::Disconnected => "连接已断开",
        }
    }

    fn color(self, theme: &Theme) -> iced::Color {
        let palette = theme.extended_palette();
        match self {
            Self::NeedsInput => palette.danger.strong.color,
            Self::Working => palette.success.strong.color,
            _ => theme.palette().text.scale_alpha(0.7),
        }
    }
}

fn agent_attention_dot<M: 'static>() -> Element<'static, M> {
    container(Space::new())
        .width(8)
        .height(8)
        .style(|theme| {
            container::background(AgentStatus::NeedsInput.color(theme))
                .border(Border::default().rounded(4))
        })
        .into()
}

fn agent_status_heading(
    ui: View,
    status: AgentStatus,
    clear_project: Option<&str>,
) -> Element<'static, Message> {
    let label =
        text(ui.label(status.label())).size(14).width(Length::Fill).style(move |theme: &Theme| {
            text::Style {
                color: matches!(status, AgentStatus::NeedsInput | AgentStatus::Working)
                    .then(|| status.color(theme)),
            }
        });
    let mut heading =
        row![settings_heading_marker(13), label].spacing(8).align_y(Alignment::Center);
    if status == AgentStatus::Disconnected {
        let action = clear_project.map_or(Action::ClearDisconnectedAgents, |project| {
            Action::ClearProjectDisconnectedAgents(project.to_owned())
        });
        heading = heading.push(clear_disconnected_agents_button(ui, action));
    }
    column![container(heading).padding(iced::Padding::ZERO.top(4)), settings_divider(),]
        .spacing(4)
        .width(Length::Fill)
        .into()
}

pub(super) struct AgentStatusSection<'a> {
    pub(super) status: AgentStatus,
    pub(super) items: Vec<(&'a String, &'a Project, &'a Tab)>,
}

pub(super) struct ProjectAgentGroup<'a> {
    pub(super) project_id: &'a String,
    pub(super) project: &'a Project,
    pub(super) sections: Vec<AgentStatusSection<'a>>,
}

fn sidebar_agents_sorted(
    state: &Workbench,
    grouped: bool,
) -> Vec<(AgentStatus, &String, &Project, &Tab)> {
    let mut sessions = Vec::new();
    for (project_id, project) in &state.projects {
        for tab in project.tabs.values() {
            if let Some(status) = AgentStatus::for_tab(project, tab) {
                sessions.push((status, project_id, project, tab));
            }
        }
    }
    sessions.sort_by(|left, right| {
        if grouped {
            left.2.name.cmp(&right.2.name).then(left.1.cmp(right.1)).then(left.0.cmp(&right.0))
        } else {
            left.0.cmp(&right.0).then(left.2.name.cmp(&right.2.name))
        }
    });
    sessions
}

pub(super) fn sidebar_agents(state: &Workbench) -> Vec<(AgentStatus, &String, &Project, &Tab)> {
    sidebar_agents_sorted(state, state.group_agents_by_project)
}

pub(super) fn sidebar_status_sections(state: &Workbench) -> Vec<AgentStatusSection<'_>> {
    let mut sections: Vec<AgentStatusSection<'_>> = Vec::new();
    for (status, project_id, project, tab) in sidebar_agents_sorted(state, false) {
        if let Some(current) = sections.last_mut().filter(|section| section.status == status) {
            current.items.push((project_id, project, tab));
        } else {
            sections.push(AgentStatusSection { status, items: vec![(project_id, project, tab)] });
        }
    }
    sections
}

pub(super) fn sidebar_project_groups(state: &Workbench) -> Vec<ProjectAgentGroup<'_>> {
    let mut groups: Vec<ProjectAgentGroup<'_>> = Vec::new();
    for (status, project_id, project, tab) in sidebar_agents_sorted(state, true) {
        let group = match groups.last_mut() {
            Some(current) if current.project_id == project_id => current,
            _ => {
                groups.push(ProjectAgentGroup { project_id, project, sections: Vec::new() });
                groups.last_mut().expect("pushed project group")
            }
        };
        if let Some(current) = group.sections.last_mut().filter(|section| section.status == status)
        {
            current.items.push((project_id, project, tab));
        } else {
            group
                .sections
                .push(AgentStatusSection { status, items: vec![(project_id, project, tab)] });
        }
    }
    groups
}

fn agent_sessions<'a>(
    ui: View,
    state: &'a Workbench,
    tooltip_position: tooltip::Position,
) -> Column<'a, Message> {
    let mut list = column![].spacing(3);
    if state.group_agents_by_project {
        let groups = sidebar_project_groups(state);
        if groups.is_empty() {
            return list.push(sidebar_note(ui.label("暂无智能体")));
        }
        for (index, group) in groups.into_iter().enumerate() {
            let project_heading = container(SingleLineLabel::new(group.project.name.clone(), 12.0))
                .padding(iced::Padding::ZERO.top(if index == 0 { 4.0 } else { 10.0 }).right(6.0))
                .width(Length::Fill)
                .style(|theme| container::Style {
                    text_color: settings_muted_text_style(theme).color,
                    ..Default::default()
                });
            let mut project_items = column![].spacing(3);
            for section in group.sections {
                project_items = project_items.push(agent_status_heading(
                    ui,
                    section.status,
                    Some(group.project_id),
                ));
                for (project_id, project, tab) in section.items {
                    project_items = project_items.push(agent_session_item(
                        ui,
                        state,
                        true,
                        section.status,
                        project_id,
                        project,
                        tab,
                        tooltip_position,
                    ));
                }
            }
            list = list.push(project_heading).push(
                container(project_items).padding(iced::Padding::ZERO.left(6)).width(Length::Fill),
            );
        }
        return list;
    }

    let sections = sidebar_status_sections(state);
    if sections.is_empty() {
        return list.push(sidebar_note(ui.label("暂无智能体")));
    }
    for section in sections {
        list = list.push(agent_status_heading(ui, section.status, None));
        for (project_id, project, tab) in section.items {
            list = list.push(agent_session_item(
                ui,
                state,
                false,
                section.status,
                project_id,
                project,
                tab,
                tooltip_position,
            ));
        }
    }
    list
}

fn agent_session_item<'a>(
    ui: View,
    state: &'a Workbench,
    grouped: bool,
    status: AgentStatus,
    project_id: &'a String,
    project: &'a Project,
    tab: &'a Tab,
    tooltip_position: tooltip::Position,
) -> Element<'a, Message> {
    let selected = state.selected.as_ref() == Some(project_id)
        && project.active_tab().is_some_and(|active| active.view_id == tab.view_id);
    let disconnected = status == AgentStatus::Disconnected;
    let title = agent_title(ui.i18n, state, tab);
    let full_title = format!("{} · {title}", project.name);
    let label = if grouped { title } else { full_title.clone() };
    let (mode, mode_icon) = match session_mode(tab) {
        Some((mode, icon)) => (ui.label(mode), icon),
        None => ("SSH", Some(SessionModeIcon::Tui)),
    };
    const BADGE_GAP: f32 = 5.0;
    let badge_space = mode_icon.map_or(0.0, |_| SessionModeIcon::CIRCLE_SIZE + BADGE_GAP);
    let summary = responsive(move |size| {
        let title = container(SingleLineLabel::new(label.clone(), 13.0).shrink())
            .max_width((size.width - badge_space).max(0.0))
            .style(move |theme| container::Style {
                text_color: disconnected.then(|| status.color(theme)),
                ..Default::default()
            });
        row![title]
            .extend(mode_icon.map(SessionModeIcon::view))
            .spacing(BADGE_GAP)
            .align_y(Alignment::Center)
            .into()
    })
    .height(Length::Shrink);
    let mut icon = agent_icon(tab, SIDEBAR_AGENT_ICON_SIZE);
    if disconnected {
        icon = icon.style(move |theme, _| svg::Style { color: Some(status.color(theme)) });
    }
    let mut content = row![icon, summary].spacing(7).align_y(Alignment::Center);
    if status == AgentStatus::Working {
        content =
            content.push(running_session_indicator(&tab.session.id, ui.status_animation_frame));
    } else if status.show_attention_dot(grouped) {
        content = content.push(agent_attention_dot());
    }
    let key = SessionKey { project: project_id.clone(), session: tab.session.id.clone() };
    let button =
        sidebar_button(content, Some(ui.msg(Action::SelectSession(key.clone()))), selected);
    let details = agent_session_details(ui, tab, full_title, mode, status);
    let item =
        tooltip(button, details, tooltip_position).gap(8).padding(10).style(tooltip_dark_style);
    RightClickArea::new(
        item.into(),
        Box::new(move |point| ui.msg(Action::OpenAgentMenu(key.clone(), point))),
    )
    .use_global_position()
    .into()
}

fn agent_session_details<'a>(
    ui: View,
    tab: &'a Tab,
    title: String,
    mode: &'static str,
    status: AgentStatus,
) -> Element<'a, Message> {
    let mut details = column![
        text(title).size(13).shaping(text::Shaping::Advanced).wrapping(Wrapping::WordOrGlyph),
        text(format!("{mode} · {}", ui.label(status.label())))
            .size(12)
            .wrapping(Wrapping::WordOrGlyph),
    ]
    .spacing(4);
    let model = match &tab.session.target {
        CliWorkbenchTarget::ManagedCodex { model } => Some(model.as_str()),
        _ => tab.conversation.model(),
    };
    if let Some(model) = model {
        details = details.push(
            text(format!("{} · {model}", ui.label("模型")))
                .size(12)
                .shaping(text::Shaping::Advanced)
                .wrapping(Wrapping::WordOrGlyph),
        );
    }
    if !tab.session.directory.is_empty() {
        details = details.push(
            text(tab.session.directory.as_str())
                .size(12)
                .shaping(text::Shaping::Advanced)
                .wrapping(Wrapping::WordOrGlyph),
        );
    }
    container(details).max_width(280).into()
}

fn with_agent_menu<'a>(
    ui: View,
    state: &Workbench,
    base: Element<'a, Message>,
) -> Element<'a, Message> {
    let Some((key, point)) = &state.agent_menu else {
        return PointBelowOverlay::new(base, Space::new()).into();
    };
    let Some(project) = state.projects.get(&key.project) else {
        return PointBelowOverlay::new(base, Space::new()).into();
    };
    let Some(tab) = project.tabs.get(&key.session) else {
        return PointBelowOverlay::new(base, Space::new()).into();
    };
    let menu_item = |icon: Icon, label: &'static str, action: Option<Message>| {
        let enabled = action.is_some();
        let icon = icon_svg(icon, 15.0).style(move |theme: &Theme, status| {
            let mut style = icon_btn_svg_style(theme, status);
            if !enabled {
                style.color = Some(theme.palette().text.scale_alpha(0.4));
            }
            style
        });
        let label = text(label).size(13).style(move |theme: &Theme| text::Style {
            color: (!enabled).then(|| theme.palette().text.scale_alpha(0.4)),
        });
        sidebar_button(row![icon, label].spacing(9).align_y(Alignment::Center), action, false)
    };
    let can_duplicate = super::update::can_duplicate_agent(state, &key.project, project, tab);
    let can_clear_name = tab.name.is_some() && !super::update::employee_target(&tab.session.target);
    let can_stop = !project.disconnected
        && tab.can_stop()
        && (!tab.session.capabilities.terminal || state.pty_available(&tab.session.target));
    let has_directory = !tab.session.directory.is_empty();

    let mut items = column![menu_item(
        Icon::Pencil,
        ui.label("重命名"),
        Some(ui.msg(Action::RenameAgent(key.clone()))),
    ),]
    .spacing(3);
    if can_clear_name {
        items = items.push(menu_item(
            Icon::Eraser,
            ui.label("清除自定义名称"),
            Some(ui.msg(Action::ClearAgentName(key.clone()))),
        ));
    }
    items = items
        .push(menu_item(
            Icon::Copy,
            ui.label("复制"),
            can_duplicate.then(|| ui.msg(Action::DuplicateAgent(key.clone()))),
        ))
        .push(menu_item(
            Icon::Clipboard,
            ui.label("复制路径"),
            has_directory.then(|| ui.msg(Action::CopyAgentPath(key.clone()))),
        ));
    if can_stop {
        items = items.push(settings_divider()).push(menu_item(
            Icon::Square,
            ui.label("停止会话"),
            Some(ui.msg(Action::StopAgent(key.clone()))),
        ));
    }
    items = items.push(settings_divider()).push(menu_item(
        Icon::Trash,
        ui.label("关闭"),
        Some(ui.msg(Action::CloseAgent(key.clone()))),
    ));
    let menu = container(items).width(168).padding(5).style(settings_panel_style);
    PointBelowOverlay::new(base, menu)
        .show(true)
        .global_anchor(*point)
        .gap(3.0)
        .within_window()
        .context_menu()
        .on_close(ui.msg(Action::CloseAgentMenu))
        .into()
}

fn agent_title(i18n: I18n, state: &Workbench, tab: &Tab) -> String {
    if let Some(title) = &tab.name {
        return title.clone();
    }
    let name = match &tab.session.target {
        CliWorkbenchTarget::Acp { agent } => {
            state.agents.iter().find(|entry| entry.key == *agent).map(|entry| entry.label())
        }
        CliWorkbenchTarget::NativeCli { app_id }
            if app_id == vw_api_types::cli_workbench::SHIJU_CLI_APP_ID =>
        {
            Some(i18n.__("识矩 CLI"))
        }
        CliWorkbenchTarget::NativeCli { app_id } => state
            .native_apps
            .iter()
            .find(|entry| entry.id == *app_id)
            .map(|entry| entry.name.as_str()),
        CliWorkbenchTarget::ManagedCodex { .. }
        | CliWorkbenchTarget::Shell
        | CliWorkbenchTarget::Ssh { .. } => None,
    };
    name.map_or_else(|| tab_label(state, tab), str::to_owned)
}

fn agent_icon(tab: &Tab, size: f32) -> svg::Svg<'static> {
    let key = match &tab.session.target {
        CliWorkbenchTarget::Acp { agent } => agent.strip_prefix("acp-").unwrap_or(agent),
        CliWorkbenchTarget::NativeCli { app_id } => app_id,
        CliWorkbenchTarget::ManagedCodex { .. } => super::CODEX_APP_ID,
        CliWorkbenchTarget::Ssh { .. } => {
            return icon_svg(Icon::Globe, size).style(icon_btn_svg_style);
        }
        CliWorkbenchTarget::Shell => "",
    };
    let icon = match key {
        "claude" | "claude-code" => Icon::AppClaudeCode,
        "codex" => Icon::AppCodex,
        "gemini" | "gemini-cli" => Icon::AppGeminiCli,
        "opencode" => Icon::AppOpenCode,
        "openclaw" => Icon::AppOpenClaw,
        "hermes" => Icon::AppHermes,
        "pi" => Icon::AppPi,
        "kimi" => Icon::AppKimiCode,
        "agy" => Icon::AppAntigravity,
        _ => return icon_svg(Icon::Robot, size).style(icon_btn_svg_style),
    };
    icon_svg(icon, size)
}

#[derive(Clone, PartialEq)]
pub(super) struct LaunchChoice {
    pub(super) target: CliWorkbenchTarget,
    label: String,
}

impl LaunchChoice {
    fn shell(i18n: I18n) -> Self {
        Self { target: CliWorkbenchTarget::Shell, label: i18n.__("新建 Shell").into() }
    }
}

impl std::fmt::Display for LaunchChoice {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(&self.label)
    }
}

pub(super) fn launch_choices(state: &Workbench, i18n: I18n) -> Vec<LaunchChoice> {
    use super::update::{agent_launch_profile, launch_target_available, native_codex_target};

    let mut choices = Vec::new();
    if state.surface == Surface::Terminal || state.terminal_available {
        choices.push(LaunchChoice::shell(i18n));
    }
    if state.terminal_available {
        use vw_api_types::cli_workbench::SHIJU_CLI_APP_ID;

        if state.native_apps.iter().any(|app| app.id == SHIJU_CLI_APP_ID) {
            choices.push(LaunchChoice {
                target: CliWorkbenchTarget::NativeCli { app_id: SHIJU_CLI_APP_ID.into() },
                label: i18n.__("识矩 CLI").into(),
            });
        }
        let mut apps: Vec<_> = state
            .native_apps
            .iter()
            .filter(|app| app.id != SHIJU_CLI_APP_ID)
            .map(|app| {
                (CliWorkbenchTarget::NativeCli { app_id: app.id.clone() }, app.name.as_str())
            })
            .collect();
        let codex = native_codex_target();
        if launch_target_available(state, &codex)
            && !apps.iter().any(|(target, _)| *target == codex)
        {
            apps.push((codex, "Codex"));
        }
        apps.sort_by_key(|(target, _)| {
            !matches!(target, CliWorkbenchTarget::NativeCli { app_id } if Some(app_id.as_str()) == state.native_app.as_deref())
        });
        choices.extend(
            apps.into_iter()
                .filter(|(target, _)| agent_launch_profile(state, target).is_none())
                .map(|(target, name)| LaunchChoice { target, label: name.into() }),
        );
    }
    if let Some(catalog) = &state.ssh.catalog {
        choices.extend(catalog.saved.iter().map(|connection| LaunchChoice {
            target: CliWorkbenchTarget::Ssh { connection_id: connection.id.clone() },
            label: format!("SSH · {}", connection.fields.name),
        }));
    }
    choices.extend(
        state
            .agents
            .iter()
            .filter(|agent| {
                desktop_ui_controls::shiju_cloud_enabled()
                    || agent.key != desktop_session::session::agent::EMPLOYEE_CHAT_PROFILE
            })
            .map(|agent| LaunchChoice {
                target: CliWorkbenchTarget::Acp { agent: agent.key.clone() },
                label: agent.label().into(),
            }),
    );
    choices
}

fn launch_menu<'a>(
    i18n: I18n,
    choices: impl IntoIterator<Item = LaunchChoice>,
    disabled: bool,
    on_selected: impl Fn(LaunchChoice) -> Message + 'a,
) -> Element<'a, Message> {
    let launch = settings_select(choices, None, on_selected)
        .menu_icon(Icon::Plus, 220.0)
        .trigger_tooltip(i18n.__("新建会话"), tooltip::Position::Bottom)
        .width(TAB_TOOLBAR_BUTTON_WIDTH - 2.0 * TOOLBAR_BUTTON_INSET)
        .height(TAB_HEIGHT - 2.0 * TOOLBAR_BUTTON_INSET)
        .disabled(disabled);
    container(launch).center_x(TAB_TOOLBAR_BUTTON_WIDTH).center_y(TAB_HEIGHT).into()
}

fn workspace<'a>(
    app: &'a App,
    ui: View,
    state: &'a Workbench,
    project_id: &'a str,
    project: &'a Project,
    layout: u64,
    return_to_project: Option<&str>,
    dock_fullscreen: Option<bool>,
) -> Element<'a, Message> {
    let Some(panes) = project.layout_panes(layout) else { return Space::new().into() };
    let active = project.layout_active_tab(layout);
    let active_layout = layout == project.active_layout;
    let can_start = !state.starting && !project.disconnected;
    let mut choices = launch_choices(state, ui.i18n);
    if ui.surface == Surface::Terminal && !can_start {
        choices.retain(|choice| choice.target == CliWorkbenchTarget::Shell);
    }
    let empty_label = choices.is_empty().then(|| {
        if state.agents_loading {
            ui.label("正在读取 ACP 智能体…")
        } else {
            ui.label("此项目暂无可用的 ACP 智能体")
        }
    });
    use desktop_terminal::{
        message::{Message as Panel, TerminalMessage as Term},
        terminal_panel,
    };
    let on_panel = move |message| ui.msg(Action::Panel(project_id.into(), layout, message));
    let focus =
        active.and_then(|tab| tab.terminal.view.as_ref()).map(|view| view.terminal().widget_id());
    let grid = terminal_panel::shared_grid(
        panes,
        (active_layout && state.dialog.is_none()).then_some(focus).flatten(),
        move |event| on_panel(Panel::Terminal(event)),
        move |pane, pane_state, top_right| {
            let current = pane_state.active_id.and_then(|id| project.tab_for_view(id));
            let launch = launch_menu(
                ui.i18n,
                choices.iter().cloned(),
                ui.surface != Surface::Terminal && !can_start,
                move |choice| match choice.target {
                    CliWorkbenchTarget::Shell if ui.surface == Surface::Terminal => {
                        ui.msg(Action::NewLocalShell)
                    }
                    target => ui.msg(Action::Start(project_id.into(), layout, target, pane)),
                },
            );
            let mut controls = row![launch].align_y(Alignment::Center);
            if ui.surface == Surface::Workbench {
                let source = super::collaboration::Source::Gateway(
                    current.map(|tab| tab.session.id.clone()),
                );
                controls = controls.push(super::collaboration::entry(
                    ui, state, project_id, layout, source,
                ));
            }
            if super::update::split_target(state, current).is_some() {
                let split =
                    terminal_panel::split_control(panes, ui.locale, pane, TOOLBAR_BUTTON_INSET)
                        .map(on_panel);
                controls = controls.push(if panes.split_menu == Some(pane) {
                    split
                } else {
                    toolbar_tooltip(split, ui.label("分屏"))
                });
            }
            if let Some(tab) =
                current.filter(|tab| state.surface != Surface::Workbench || tab.is_agent())
            {
                let key =
                    SessionKey { project: project_id.into(), session: tab.session.id.clone() };
                let can_stop = !project.disconnected
                    && tab.can_stop()
                    && (!tab.session.capabilities.terminal
                        || state.pty_available(&tab.session.target));
                controls = controls.push(toolbar_icon(
                    Icon::Square,
                    ui.label("停止会话"),
                    TOOLBAR_BUTTON_INSET,
                    can_stop.then_some(ui.msg(Action::Stop(key))),
                ));
            }
            if top_right && state.surface == Surface::Terminal {
                controls = controls.push(local_terminal_tab(ui, false));
                if let Some(fullscreen) = dock_fullscreen {
                    let (icon, label) = if fullscreen {
                        (Icon::FullscreenExit, ui.label("退出全屏"))
                    } else {
                        (Icon::Fullscreen, ui.label("全屏"))
                    };
                    controls = controls
                        .push(toolbar_icon(
                            Icon::EyeSlash,
                            ui.label("隐藏终端面板"),
                            TOOLBAR_BUTTON_INSET,
                            Some(Message::View(Box::new(
                                crate::app::message::ViewMessage::ToggleTerminalPanel,
                            ))),
                        ))
                        .push(toolbar_icon(
                            icon,
                            label,
                            TOOLBAR_BUTTON_INSET,
                            Some(Message::Terminal(Box::new(Term::ToggleFullscreen))),
                        ));
                }
            }
            let new_shell = if state.surface == Surface::Terminal {
                Some(ui.msg(Action::NewLocalShell))
            } else {
                let target = CliWorkbenchTarget::Shell;
                (can_start && super::update::launch_target_available(state, &target))
                    .then(|| ui.msg(Action::Start(project_id.into(), layout, target, pane)))
            };
            let menu_tab = project.tab_menu.filter(|_| active_layout);
            let can_duplicate_menu_tab = menu_tab
                .and_then(|(id, _, _)| project.tab_for_view(id))
                .is_some_and(|tab| super::update::can_duplicate_tab(state, project, tab));
            let header = terminal_panel::pane_header(
                &panes.instance,
                pane_state.tabs.iter().filter_map(|&id| {
                    let tab = project.tab_for_view(id)?;
                    let title = workbench_tab_title(ui.i18n, state, tab);
                    Some((id, title, move || tab_indicator(ui, project, tab)))
                }),
                pane_state.active_id,
                can_duplicate_menu_tab,
                true,
                menu_tab.map(|(id, _, _)| id),
                menu_tab.map(|(_, x, y)| (x, y)),
                ui.locale,
                controls,
                new_shell,
                on_panel,
            );
            let header = if ui.surface == Surface::Terminal {
                crate::app::components::terminal_panel::terminal_header_drop_target(
                    app, header, layout,
                )
            } else {
                header
            };
            let body = if let Some(tab) = current {
                let key =
                    SessionKey { project: project_id.into(), session: tab.session.id.clone() };
                session_content(
                    app,
                    ui,
                    state,
                    project,
                    &key,
                    tab,
                    active_layout.then_some(project.content_menu).flatten(),
                    active_layout.then_some(project.content_menu_link.as_ref()).flatten(),
                    layout,
                    super::update::can_reopen(state, project, tab),
                    super::update::can_continue_conversation(state, project, tab),
                )
            } else {
                container(text(ui.label("暂无会话")).size(15)).center(Length::Fill).into()
            };
            (header, terminal_panel::pane_surface(body))
        },
    );
    let grid =
        container(grid).width(Length::Fill).height(Length::Fill).style(settings_divider_style);
    if state.surface == Surface::Terminal {
        return grid.into();
    }
    let mut workspace = column![
        layout_tabs(
            ui,
            project_id,
            project,
            can_start && state.dialog.is_none(),
            workbench_navigation(ui, state, return_to_project),
        ),
        settings_divider()
    ];
    if let Some(label) = empty_label {
        workspace = workspace.push(text(label).size(12).style(settings_muted_text_style));
    }
    workspace.push(grid).width(Length::Fill).height(Length::Fill).into()
}

fn layout_tabs<'a>(
    ui: View,
    project_id: &str,
    project: &Project,
    can_duplicate: bool,
    navigation: Element<'a, Message>,
) -> Element<'a, Message> {
    let layout_ids: Vec<_> = project.layout_ids().collect();
    let can_close = layout_ids.len() > 1;
    let tabs = layout_ids
        .iter()
        .map(|&id| {
            let selected = id == project.active_layout;
            let panes =
                if selected { Some(&project.panes) } else { project.parked_layouts.get(&id) };
            let mut working_session = None;
            let mut needs_input = false;
            for tab in panes
                .into_iter()
                .flat_map(|panes| panes.grid.iter().flat_map(|(_, pane)| pane.tabs.iter()))
                .filter_map(|&tab_id| project.tab_for_view(tab_id))
            {
                match AgentStatus::for_tab(project, tab) {
                    Some(AgentStatus::Working) => {
                        working_session.get_or_insert(tab.session.id.as_str());
                    }
                    Some(AgentStatus::NeedsInput) => needs_input = true,
                    _ => {}
                }
            }
            let working_session = working_session.map(str::to_owned);
            let project_key = project_id.to_owned();
            group_tab(
                layout_label(project, id),
                selected,
                ui.msg(Action::SelectLayout(project_id.into(), id)),
                can_close.then(|| ui.msg(Action::CloseLayout(project_id.into(), id))),
                ui.label("关闭分屏组"),
                move || {
                    working_session
                        .as_deref()
                        .map(|id| running_session_indicator(id, ui.status_animation_frame))
                        .into_iter()
                        .chain(needs_input.then(agent_attention_dot))
                        .collect()
                },
                move |point| ui.msg(Action::OpenLayoutMenu(project_key.clone(), id, point)),
            )
        })
        .collect();
    let key = project_id.to_owned();
    let new_group = ui.msg(Action::NewLayout(project_id.into()));
    let tabs = group_strip(
        &project.panes.instance,
        &layout_ids,
        tabs,
        ui.label("更多分屏组"),
        new_group.clone(),
        move |source, target| ui.msg(Action::MoveLayout(key.clone(), source, target)),
    );
    let controls = row![navigation]
        .push(tabs)
        .push(toolbar_icon(Icon::Plus, ui.label("新建分屏组"), 0.0, Some(new_group)))
        .spacing(8)
        .align_y(Alignment::Center);
    let strip =
        container(controls).padding([5, 7]).width(Length::Fill).style(|theme| container::Style {
            background: Some(theme.extended_palette().background.base.color.into()),
            ..Default::default()
        });
    let (menu, point) = match project.layout_menu {
        Some((id, point)) => (
            tab_context_menu(
                ui.locale,
                ui.msg(Action::RenameLayout(project_id.into(), id, layout_label(project, id))),
                can_duplicate.then(|| ui.msg(Action::DuplicateLayout(project_id.into(), id))),
                can_close.then(|| ui.msg(Action::CloseLayout(project_id.into(), id))),
                &layout_ids,
                id,
                Some(&|target| ui.msg(Action::MoveLayout(project_id.into(), id, target))),
                |scope| ui.msg(Action::CloseLayouts(project_id.into(), id, scope)),
            ),
            point,
        ),
        None => (Space::new().into(), iced::Point::ORIGIN),
    };
    PointBelowOverlay::new(strip, menu)
        .show(project.layout_menu.is_some())
        .global_anchor(point)
        .gap(2.0)
        .context_menu()
        .on_close(ui.msg(Action::CloseLayoutMenu(project_id.into())))
        .into()
}

fn layout_label(project: &Project, id: u64) -> String {
    if let Some(name) = project.layout_names.get(&id) {
        return name.clone();
    }
    project
        .directory
        .trim_end_matches(['/', '\\'])
        .rsplit(['/', '\\'])
        .next()
        .filter(|name| !name.trim().is_empty())
        .unwrap_or(&project.name)
        .to_owned()
}

#[allow(clippy::too_many_arguments)]
fn session_content<'a>(
    app: &'a App,
    ui: View,
    state: &Workbench,
    project: &'a Project,
    key: &SessionKey,
    tab: &'a Tab,
    content_menu: Option<(u64, iced::Point)>,
    content_menu_link: Option<&'a iced_term::ResolvedLink>,
    layout: u64,
    can_reopen: bool,
    can_continue: bool,
) -> Element<'a, Message> {
    let is_terminal = tab.session.capabilities.terminal;
    let disconnected =
        project.disconnected || (is_terminal && !state.pty_available(&tab.session.target));
    let recovery = tab.recovery.as_ref();
    let recovery_error = recovery
        .and_then(|record| record.reason)
        .map(|reason| settings_error_banner(ui.label(recovery_reason_label(reason))));
    let terminal_ready = is_terminal
        && !disconnected
        && tab.session.state == Process::Running
        && tab.terminal.has_live_output();
    let recovery_status = recovery
        .filter(|record| {
            record.reason.is_none()
                && !(terminal_ready && record.status == RecoveryStatus::Starting)
        })
        .and_then(|record| recovery_status_label(record.status, is_terminal))
        .map(|label| text(ui.label(label)).size(12).style(settings_muted_text_style).into());
    let interrupted = recovery
        .filter(|record| record.previous_turn_interrupted)
        .map(|_| text(ui.label("上一轮已中断")).size(12).style(settings_muted_text_style).into());
    let show_retry = super::update::has_recovery_action(project, tab, true);
    let show_disable = super::update::has_recovery_action(project, tab, false);
    let change_recovery = |retry| {
        (!project.recovery_pending).then(|| ui.msg(Action::ChangeRecovery(key.clone(), retry)))
    };
    let recovery_actions = row![]
        .extend(show_retry.then(|| {
            control(
                ui.label(if is_terminal { "重试恢复终端会话" } else { "恢复会话" }),
                change_recovery(true),
                false,
            )
            .into()
        }))
        .extend(
            show_disable
                .then(|| control(ui.label("关闭自动恢复"), change_recovery(false), false).into()),
        )
        .spacing(6);
    let reopen = || {
        let label = match &tab.session.target {
            CliWorkbenchTarget::Acp { .. } => "新建会话",
            CliWorkbenchTarget::Ssh { .. } => "重新连接",
            _ => "新建终端",
        };
        control(ui.label(label), Some(ui.msg(Action::Reopen(key.clone()))), false)
    };
    let reopen_controls = || -> Element<'a, Message> {
        if can_continue {
            row![
                control(
                    ui.label("恢复会话"),
                    Some(ui.msg(Action::ResumeConversation(key.clone()))),
                    true,
                ),
                reopen(),
            ]
            .spacing(6)
            .wrap()
            .into()
        } else {
            reopen().into()
        }
    };
    if is_terminal {
        let terminal = if let Some(view) = &tab.terminal.view {
            use desktop_terminal::message::{Message as Panel, TerminalMessage as Term};
            let key = key.clone();
            let content = desktop_terminal::terminal_panel::terminal_content(
                view.terminal(),
                tab.view_id,
                ui.locale,
                content_menu,
                content_menu_link,
                false,
            )
            .map({
                let key = key.clone();
                move |message| match message {
                    Panel::Terminal(Term::Event(event)) => {
                        ui.msg(Action::TerminalEvent(key.clone(), event))
                    }
                    message => ui.msg(Action::Panel(key.project.clone(), layout, message)),
                }
            });
            if ui.surface == Surface::Terminal
                && !disconnected
                && tab.session.state == Process::Running
            {
                let view_id = tab.view_id;
                crate::app::components::terminal_panel::file_drop_target(
                    app,
                    content,
                    move |paths| {
                        ui.msg(Action::Panel(
                            key.project.clone(),
                            layout,
                            Panel::Terminal(Term::PasteDroppedPaths(view_id, paths)),
                        ))
                    },
                )
            } else {
                content
            }
        } else {
            let label = if !disconnected && tab.session.state == Process::Running {
                "正在连接终端…"
            } else {
                "终端内容暂不可用"
            };
            container(text(ui.label(label)).size(13)).center(Length::Fill).into()
        };
        let mut notices: Vec<Element<'a, Message>> = Vec::new();
        let connection_error = disconnected
            || tab.session.state == Process::Disconnected
            || matches!(tab.terminal.error, Some("终端连接已断开" | "终端输出无效"));
        if connection_error && !(tab.missing && tab.recovery.is_some() && !disconnected) {
            let label = if tab.terminal.error == Some("终端输出无效") {
                "终端输出无效"
            } else {
                "终端连接已断开"
            };
            notices.push(settings_error_banner(ui.label(label)));
            if !tab.stopping
                && !tab.terminal.finished
                && (disconnected || (!tab.missing && tab.session.state != Process::Exited))
            {
                notices.push(
                    control(
                        ui.label("重新连接"),
                        Some(ui.msg(Action::ReconnectTerminal(key.clone()))),
                        false,
                    )
                    .into(),
                );
            }
        }
        if let Some(error) = tab.action_error.or(tab.terminal.error) {
            if !matches!(error, "终端连接已断开" | "终端输出无效") {
                notices.push(settings_error_banner(ui.label(error)));
            }
        }
        if tab.terminal.truncated {
            notices.push(
                text(ui.label("终端回放已截断")).size(12).style(settings_muted_text_style).into(),
            );
        }
        notices.extend(recovery_error);
        notices.extend(recovery_status);
        notices.extend(interrupted);
        if show_retry || show_disable {
            notices.push(recovery_actions.wrap().into());
        }
        if can_reopen {
            notices.push(reopen_controls());
        }
        if !tab.drafts.is_empty() {
            notices.push(
                control(
                    ui.label("查看待提交草稿"),
                    Some(
                        ui.msg(Action::ShowDraft(key.clone(), tab.drafts[0].id.request_id.clone())),
                    ),
                    false,
                )
                .into(),
            );
        }
        if let Some(turn) = tab.turns.last() {
            let status = turn
                .error
                .or_else(|| {
                    turn.snapshot.as_ref().and_then(|snapshot| {
                        snapshot
                            .error
                            .map(super::update::error_label)
                            .or(Some(delivery_label(snapshot.state)))
                    })
                })
                .unwrap_or("正在发送消息…");
            notices.push(text(ui.label(status)).size(12).style(settings_muted_text_style).into());
        }
        let notice_padding = if notices.is_empty() { 0 } else { 8 };
        let notices = container(column![].extend(notices).spacing(6)).padding(notice_padding);
        return column![notices, container(terminal).width(Length::Fill).height(Length::Fill)]
            .height(Length::Fill)
            .into();
    }
    use desktop_chat_view::panel::{CONVERSATION_GUTTER, conversation_reading_column};
    use desktop_workspace::views::project::layout::chat::conversation_layout;

    let model_info = super::composer::client_model(ui.i18n, tab).map(|(model, effort)| {
        let name = desktop_chat_input::input_panel::model_popover::model_toggle_label(
            &app.model_settings.providers,
            model,
        );
        let level = ui.label("推理强度：%s").replace("%s", effort);
        text(format!("{name} · {level}")).size(12).style(settings_muted_text_style)
    });
    let summary = column![
        row![
            SingleLineLabel::new(agent_title(ui.i18n, state, tab), 15.0)
                .font(iced::Font { weight: iced::font::Weight::Semibold, ..iced::Font::DEFAULT })
                .shrink(),
        ]
        .extend(model_info.map(Into::into))
        .spacing(10)
        .align_y(Alignment::Center)
        .wrap(),
        container(SingleLineLabel::new(tab.session.directory.clone(), 11.0).shrink()).style(
            |theme| container::Style {
                text_color: settings_muted_text_style(theme).color,
                ..Default::default()
            }
        ),
    ]
    .spacing(4);
    let identity = row![summary]
        .extend(recovery_status)
        .align_y(Alignment::Center)
        .spacing(10)
        .width(Length::Fill)
        .wrap();
    let actions = (show_retry || show_disable || can_reopen).then(|| {
        recovery_actions
            .extend(can_reopen.then(|| reopen().into()))
            .align_y(Alignment::Center)
            .wrap()
            .align_x(iced::alignment::Horizontal::Right)
            .into()
    });
    let header = row![
        agent_icon(tab, 48.0).height(Length::Fill),
        identity,
        text(ui.label(process_label(tab, disconnected))).size(12).style(settings_muted_text_style),
    ]
    .extend(actions)
    .height(Length::Shrink)
    .align_y(Alignment::Center)
    .spacing(10);
    let header =
        conversation_reading_column(container(header).padding([10, 0]), CONVERSATION_GUTTER);
    let mut content = column![].spacing(8).padding([8, 0]);
    if let Some(error) = tab.action_error {
        content = content.push(settings_error_banner(ui.label(error).to_owned()));
    }
    if let Some(banner) = recovery_error {
        content = content.push(container(banner).padding(iced::Padding::ZERO.left(8)));
    }
    content = content.extend(interrupted);
    if let Some(approval) = &tab.approval {
        let title = approval
            .metadata
            .get("title")
            .and_then(|value| value.as_str())
            .unwrap_or(&approval.permission);
        let arguments = approval
            .metadata
            .get("arguments")
            .map(|value| value.as_str().map(str::to_owned).unwrap_or_else(|| value.to_string()));
        let mut body = column![
            text(ui.label("等待审批")).size(13),
            text(title).size(13).wrapping(Wrapping::Glyph),
        ]
        .spacing(6);
        if let Some(arguments) = arguments {
            let details = vertical(column![text(arguments).size(12).wrapping(Wrapping::Glyph)]);
            body = body.push(container(details).max_height(128));
        }
        let active = !disconnected && tab.approving.is_none() && !tab.stopping;
        let buttons = row![
            control(
                ui.label("允许一次"),
                active.then_some(ui.msg(Action::Approve(
                    key.clone(),
                    approval.id.clone(),
                    PendingPermissionReplyDto::Once
                ))),
                true
            ),
            control(
                ui.label("拒绝"),
                active.then_some(ui.msg(Action::Approve(
                    key.clone(),
                    approval.id.clone(),
                    PendingPermissionReplyDto::Reject
                ))),
                false
            ),
        ]
        .spacing(6)
        .wrap();
        content = content.push(settings_panel(body.push(buttons)));
    }
    let transcript = conversation::view(app, ui, key, tab, content);
    let composer = conversation_reading_column(
        super::composer::view(app, ui, state, project, key, tab),
        CONVERSATION_GUTTER,
    );
    let body = conversation_layout(transcript, Some(composer.into()), 0.0, 12.0, false);
    column![header, settings_divider(), body].height(Length::Fill).into()
}

fn toolbar_icon(
    icon: Icon,
    label: &'static str,
    background_inset: f32,
    action: Option<Message>,
) -> Element<'static, Message> {
    let icon = container(icon_svg(icon, 14.0).style(icon_btn_svg_style))
        .center_x(TAB_TOOLBAR_BUTTON_WIDTH - 2.0 * background_inset)
        .center_y(TAB_HEIGHT - 2.0 * background_inset);
    let control = button(icon).padding(0).style(icon_btn_style).on_press_maybe(action);
    let slot = container(control).center_x(TAB_TOOLBAR_BUTTON_WIDTH).center_y(TAB_HEIGHT);
    toolbar_tooltip(slot.into(), label)
}

fn toolbar_tooltip<'a>(control: Element<'a, Message>, label: &'static str) -> Element<'a, Message> {
    tooltip(control, text(label).size(12), tooltip::Position::Bottom)
        .gap(6)
        .padding(7)
        .style(tooltip_dark_style)
        .into()
}

fn dialog_view<'a>(
    ui: View,
    base: Element<'a, Message>,
    dialog: &'a Dialog,
) -> Element<'a, Message> {
    let close = ui.msg(Action::Dismiss);
    let confirm = ui.msg(Action::Confirm);
    let draft = match dialog {
        Dialog::Rename(_, draft) | Dialog::RenameLayout(_, _, draft) => draft,
        Dialog::Collaboration(..) | Dialog::ReadDraft(..) | Dialog::LaunchAgent(..) | Dialog::Ssh(..) => return base,
    };
    let title = ui.label("重命名");
    let enabled = !draft.trim().is_empty();
    let input = text_input(title, draft)
        .id(DIALOG_INPUT)
        .padding(SETTINGS_CONTROL_PADDING)
        .size(SETTINGS_CONTROL_TEXT_SIZE)
        .style(settings_text_input_style)
        .on_input(move |value| ui.msg(Action::Draft(value)))
        .on_submit_maybe(enabled.then_some(confirm.clone()));
    let card = settings_modal_card(
        column![
            row![text(title).size(17).width(Length::Fill), settings_close_button(close.clone())]
                .align_y(Alignment::Center),
            input,
            row![
                Space::new().width(Length::Fill),
                control(ui.label("取消"), Some(close.clone()), false),
                control(ui.label("确认"), enabled.then_some(confirm), true),
            ]
            .spacing(6),
        ]
        .spacing(12),
    )
    .width(Length::Fill)
    .max_width(480);
    settings_modal_overlay_with_escape(base, close, card)
}

fn agent_launch_dialog<'a>(
    ui: View,
    base: Element<'a, Message>,
    state: &'a Workbench,
    dialog: &'a AgentLaunch,
) -> Element<'a, Message> {
    let agent = super::update::agent_launch_profile(state, &dialog.target);
    let title = ui.label("新建会话");
    let mut fields = column![].spacing(8);
    if dialog.is_employee() {
        let selected = dialog.employee.as_ref().map(|selection| {
            let kind = match selection.target.kind {
                desktop_session::session::agent::EmployeeKind::Private => ui.label("私有员工"),
                desktop_session::session::agent::EmployeeKind::Shared => ui.label("共享员工"),
            };
            format!("{kind} · {}", selection.name)
        });
        fields = fields.push(settings_field_label(ui.label("数字员工"))).push(
            control(
                selected.unwrap_or_else(|| ui.label("选择数字员工").into()),
                Some(ui.msg(Action::PickEmployee)),
                false,
            )
            .width(Length::Fill),
        );
    } else {
        let name = agent.map(|agent| agent.label()).or_else(|| match &dialog.target {
            CliWorkbenchTarget::NativeCli { app_id } => {
                Some(state.native_apps.iter().find(|app| &app.id == app_id).map_or_else(
                    || if app_id == super::CODEX_APP_ID { "Codex" } else { app_id.as_str() },
                    |app| app.name.as_str(),
                ))
            }
            _ => None,
        });
        if dialog.mode == WorkbenchTaskMode::Tui
            && let Some(name) = name
        {
            fields = fields.push(text(name).size(14).wrapping(Wrapping::Glyph));
        }
        let modes = super::update::agent_launch_modes(
            state,
            &dialog.target,
            dialog.replace_session.is_some(),
        );
        if modes.contains(&WorkbenchTaskMode::Tui) {
            let selected = modes.contains(&dialog.mode).then_some(dialog.mode);
            let mode = settings_select(modes.clone(), selected, move |mode| {
                ui.msg(Action::LaunchMode(mode))
            })
            .format_labels(move |mode| ui.label(mode.label()).into())
            .width(Length::Fill);
            fields = fields.push(settings_field_label(ui.label("运行方式"))).push(mode);
        }
        if let Some(source) = dialog.mode.model_source() {
            use desktop_chat_input::input_panel::{agent_models::Agents, execution_model_picker as models};
            use desktop_chat_tools::tool_selector::{AgentChoice, AgentPresentation};
            use vw_api_acp_model::acp_model_source::AcpModelSourceCapability;

            let choices = state
                .agents
                .iter()
                .filter(|profile| {
                    profile.key != desktop_session::session::agent::EMPLOYEE_CHAT_PROFILE
                        && (profile.supports(AcpModelSource::CliLocal)
                            || profile.supports(AcpModelSource::SessionModel))
                })
                .map(|profile| AgentChoice {
                    key: profile.key.clone(),
                    label: profile.label().into(),
                    presentation: AgentPresentation {
                        backend: profile.matching_backend(None).map(str::to_owned),
                        ..Default::default()
                    },
                    selected: agent.is_some_and(|agent| agent.key == profile.key),
                    on_pick: Some(ui.msg(Action::LaunchAgentSelected(profile.key.clone()))),
                });
            let agents = Agents::new(choices)
                .locked(dialog.replace_session.is_some())
                .search(&dialog.agent_query, move |query| ui.msg(Action::LaunchAgentQuery(query)));
            let sources = modes
                .iter()
                .filter_map(|mode| mode.model_source())
                .map(|source| AcpModelSourceCapability::Supported { source })
                .collect::<Vec<_>>();
            let context = models::Context {
                agent: models::Agent::Acp {
                    backend: agent
                        .and_then(|agent| agent.matching_backend(None))
                        .unwrap_or_default(),
                    sources: Some(&sources),
                },
                catalog: AgentLaunch::catalog(&dialog.models),
            };
            let picker = match source {
                AcpModelSource::CliLocal => &dialog.native_picker,
                AcpModelSource::SessionModel => &dialog.model_picker,
            };
            fields = fields.push(picker.view_with_agents(
                context,
                ui.i18n,
                AgentLaunch::MODEL_PICKER_ID,
                Some(agents),
                move |action| {
                    ui.msg(match action {
                        models::Action::Source(source) => {
                            Action::LaunchMode(WorkbenchTaskMode::Acp(source))
                        }
                        action => Action::LaunchModel(action),
                    })
                },
            ));
            if source == AcpModelSource::SessionModel {
                fields = match &dialog.models {
                    Some(Ok(models)) if models.is_empty() => {
                        fields.push(text(ui.label("此项目暂无可用的网关模型")).size(13))
                    }
                    Some(Err(())) => {
                        fields.push(settings_error_banner(ui.label("无法读取网关模型").to_owned()))
                    }
                    None => fields.push(text(ui.label("正在读取网关模型…")).size(13)),
                    _ => fields,
                };
            }
        }
    }
    let options = super::update::agent_launch_options(state, dialog);
    if options.as_ref().is_some_and(|(target, _)| dialog.supports_auto_resume(target)) {
        fields = fields.push(
            checkbox(dialog.auto_resume)
                .label(ui.label("重开应用时恢复此会话"))
                .text_size(13)
                .style(settings_checkbox_style)
                .on_toggle(move |enabled| ui.msg(Action::LaunchAutoResume(enabled))),
        );
    } else if dialog.recovery_targets.is_none() {
        fields = fields.push(text(ui.label("检查中…")).size(13).style(settings_muted_text_style));
    }
    let close = ui.msg(Action::Dismiss);
    let card = settings_modal_card(
        column![
            row![text(title).size(17).width(Length::Fill), settings_close_button(close.clone())]
                .align_y(Alignment::Center),
            fields,
            row![
                Space::new().width(Length::Fill),
                control(ui.label("取消"), Some(close.clone()), false),
                control(ui.label("启动"), options.is_some().then(|| ui.msg(Action::Confirm)), true),
            ]
            .spacing(6),
        ]
        .spacing(12),
    )
    .width(Length::Fill)
    .max_width(480);
    let dismiss = if dialog.model_picker.open || dialog.native_picker.open {
        ui.msg(Action::LaunchModel(super::launch_models::Action::Close))
    } else {
        close
    };
    settings_modal_overlay_with_escape(base, dismiss, card)
}

fn draft_dialog<'a>(
    ui: View,
    base: Element<'a, Message>,
    state: &'a Workbench,
    key: &SessionKey,
    request: &str,
) -> Element<'a, Message> {
    let close = ui.msg(Action::Dismiss);
    let Some(draft) = draft_text(state, key, request) else { return base };
    let enabled = state.terminal_available
        && state.projects.get(&key.project).is_some_and(|project| {
            !project.disconnected
                && project.tabs.get(&key.session).is_some_and(|tab| tab.resolving_draft.is_none())
        });
    let resolve =
        |action| enabled.then(|| ui.msg(Action::ResolveDraft(key.clone(), request.into(), action)));
    let card = settings_modal_card(
        column![
            row![
                text(ui.label("待提交草稿")).size(17).width(Length::Fill),
                settings_close_button(close.clone()),
            ]
            .align_y(Alignment::Center),
            text(ui.label("将草稿粘贴到目标终端，按 Enter 提交。"))
                .size(13)
                .wrapping(Wrapping::Glyph),
            container(
                vertical(column![text(draft).size(14).wrapping(Wrapping::Glyph)])
                    .height(Length::Shrink)
            )
            .max_height(280),
            row![
                control(
                    ui.label("复制草稿"),
                    Some(ui.msg(Action::CopyDraft(key.clone(), request.into()))),
                    false
                ),
                control(ui.label("撤销草稿"), resolve(CliWorkbenchDraftAction::Cancel), false),
                control(
                    ui.label("标记已手动提交"),
                    resolve(CliWorkbenchDraftAction::MarkSubmitted),
                    false
                ),
                control(
                    ui.label("粘贴到终端"),
                    (enabled && !state.legacy_projects && state.selected.as_ref() == Some(&key.project)
                        && state.projects.get(&key.project).and_then(|p| p.tabs.get(&key.session))
                            .is_some_and(super::collaboration::manual))
                        .then(|| ui.msg(Action::PasteDraft(key.clone(), request.into()))),
                    true
                ),
            ]
            .spacing(6)
            .wrap(),
        ]
        .spacing(12),
    )
    .width(Length::Fill)
    .max_width(560);
    settings_modal_overlay_with_escape(base, close, card)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum SessionModeIcon {
    AcpClient,
    AcpNative,
    Cli,
    Tui,
}

impl SessionModeIcon {
    pub(super) const HEIGHT: f32 = 12.0;
    pub(super) const CIRCLE_SIZE: f32 = 13.0;

    pub(super) fn colors(self, theme: &Theme) -> (Color, Color) {
        let dark = is_dark_theme(theme);
        match self {
            Self::AcpClient if dark => {
                (Color::from_rgba8(214, 174, 96, 0.72), Color::from_rgba8(214, 174, 96, 0.12))
            }
            Self::AcpClient => {
                (Color::from_rgba8(138, 90, 12, 0.78), Color::from_rgba8(180, 124, 24, 0.11))
            }
            Self::AcpNative if dark => {
                (Color::from_rgba8(110, 186, 146, 0.72), Color::from_rgba8(110, 186, 146, 0.12))
            }
            Self::AcpNative => {
                (Color::from_rgba8(20, 108, 68, 0.78), Color::from_rgba8(24, 136, 86, 0.11))
            }
            Self::Cli if dark => {
                (Color::from_rgba8(122, 172, 220, 0.72), Color::from_rgba8(122, 172, 220, 0.12))
            }
            Self::Cli => {
                (Color::from_rgba8(24, 92, 158, 0.78), Color::from_rgba8(36, 116, 196, 0.11))
            }
            Self::Tui => {
                let text = theme.palette().text;
                (
                    text.scale_alpha(if dark { 0.46 } else { 0.48 }),
                    text.scale_alpha(if dark { 0.08 } else { 0.06 }),
                )
            }
        }
    }

    fn view(self) -> Element<'static, Message> {
        const ACP: &[u8] = include_bytes!("acp_mode.svg");
        const CLI: &[u8] = include_bytes!("cli_mode.svg");
        const TUI: &[u8] = include_bytes!("tui_mode.svg");
        let glyph = match self {
            Self::AcpClient | Self::AcpNative => ACP,
            Self::Cli => CLI,
            Self::Tui => TUI,
        };
        let icon = svg::Svg::new(svg::Handle::from_memory(glyph))
            .width(Self::HEIGHT)
            .height(Self::HEIGHT)
            .style(move |theme, _| svg::Style { color: Some(self.colors(theme).0) });
        container(icon)
            .center_x(Self::CIRCLE_SIZE)
            .center_y(Self::CIRCLE_SIZE)
            .style(move |theme| {
                container::background(self.colors(theme).1)
                    .border(Border::default().rounded(Self::CIRCLE_SIZE / 2.0))
            })
            .into()
    }
}

pub(super) fn session_mode(tab: &Tab) -> Option<(&'static str, Option<SessionModeIcon>)> {
    match &tab.session.target {
        CliWorkbenchTarget::Acp { .. } => {
            let source = tab
                .session
                .acp_model_source
                .or_else(|| tab.recovery.as_ref().and_then(|record| record.acp_model_source));
            Some(match source {
                Some(AcpModelSource::SessionModel) => {
                    ("ACP 客户端模型", Some(SessionModeIcon::AcpClient))
                }
                Some(AcpModelSource::CliLocal) => {
                    ("ACP 原生模型", Some(SessionModeIcon::AcpNative))
                }
                None => ("ACP 来源未知", None),
            })
        }
        CliWorkbenchTarget::NativeCli { app_id }
            if app_id == vw_api_types::cli_workbench::SHIJU_CLI_APP_ID =>
        {
            Some(("原生 CLI", Some(SessionModeIcon::Cli)))
        }
        CliWorkbenchTarget::NativeCli { .. } => Some(("原生 TUI", Some(SessionModeIcon::Tui))),
        CliWorkbenchTarget::ManagedCodex { .. } => Some(("托管 TUI", Some(SessionModeIcon::Tui))),
        CliWorkbenchTarget::Shell | CliWorkbenchTarget::Ssh { .. } => None,
    }
}

pub(super) fn workbench_tab_title(i18n: I18n, state: &Workbench, tab: &Tab) -> String {
    match session_mode(tab) {
        Some((mode, _)) => format!("{} · {}", i18n.__(mode), agent_title(i18n, state, tab)),
        None => tab_label(state, tab),
    }
}

pub(super) fn tab_label(state: &Workbench, tab: &Tab) -> String {
    if let Some(name) = &tab.name {
        return name.clone();
    }
    if tab.missing && !tab.session.capabilities.available {
        return format!("#{}", id_suffix(&tab.session.id));
    }
    let name = match &tab.session.target {
        CliWorkbenchTarget::Acp { agent } => agent,
        CliWorkbenchTarget::NativeCli { app_id } if app_id == super::CODEX_APP_ID => "Codex",
        CliWorkbenchTarget::NativeCli { app_id }
            if app_id == vw_api_types::cli_workbench::SHIJU_CLI_APP_ID =>
        {
            state
                .native_apps
                .iter()
                .find(|entry| entry.id == *app_id)
                .map_or("ShiJu CLI", |entry| entry.name.as_str())
        }
        CliWorkbenchTarget::NativeCli { app_id } => app_id,
        CliWorkbenchTarget::ManagedCodex { model } => return format!("Codex · {model}"),
        CliWorkbenchTarget::Shell => "Shell",
        CliWorkbenchTarget::Ssh { connection_id } => {
            state.ssh.connection(connection_id).map_or("SSH", |entry| entry.fields.name.as_str())
        }
    };
    name.to_owned()
}

fn id_suffix(id: &str) -> &str {
    id.char_indices().rev().nth(5).map_or(id, |(start, _)| &id[start..])
}

fn recovery_status_label(status: RecoveryStatus, terminal: bool) -> Option<&'static str> {
    match (status, terminal) {
        (RecoveryStatus::Attached | RecoveryStatus::Reopened, _) => None,
        (RecoveryStatus::Ready, true) => Some("终端会话可以恢复"),
        (RecoveryStatus::Ready, false) => Some("会话可以恢复"),
        (RecoveryStatus::WaitingForProcess, true) => Some("正在等待原终端进程退出"),
        (RecoveryStatus::WaitingForProcess, false) => Some("正在等待原会话进程退出"),
        (RecoveryStatus::Starting, true) => Some("正在恢复终端会话…"),
        (RecoveryStatus::Starting, false) => Some("正在恢复会话"),
        (RecoveryStatus::Unavailable, true) => Some("终端会话暂时无法恢复"),
        (RecoveryStatus::Unavailable, false) => Some("会话暂时无法恢复"),
        (RecoveryStatus::Stopped, true) => Some("终端会话已停止"),
        (RecoveryStatus::Stopped, false) => Some("会话已停止"),
    }
}

fn recovery_reason_label(reason: RecoveryReason) -> &'static str {
    match reason {
        RecoveryReason::DifferentHost => "会话属于另一台主机",
        RecoveryReason::UnsupportedTarget => "此智能体暂不支持恢复",
        RecoveryReason::MissingReference => "未记录可恢复的原生会话",
        RecoveryReason::DirectoryUnavailable => "会话目录不可用",
        RecoveryReason::AuthorizationRequired => "恢复会话需要当前授权",
        RecoveryReason::MissingHistory => "找不到原生会话历史",
        RecoveryReason::HistoryUnavailable => "原生会话历史不可访问",
        RecoveryReason::HistoryMismatch => "原生会话历史与记录不一致",
        RecoveryReason::InstallationUnavailable => "原生智能体安装不可用",
        RecoveryReason::HookUnavailable => "原生会话恢复钩子不可用",
        RecoveryReason::ConfirmationUnavailable => "无法确认原生会话已恢复",
        RecoveryReason::Capacity => "终端会话已达上限",
        RecoveryReason::ReferenceInUse => "原生会话已在使用",
        RecoveryReason::LaunchFailed => "原生会话启动失败",
    }
}

fn process_label(tab: &Tab, disconnected: bool) -> &'static str {
    if disconnected {
        return "连接已断开";
    }
    if tab.stopping {
        return "正在停止";
    }
    match tab.session.state {
        Process::Ready => "就绪",
        Process::Running => "运行中",
        Process::WaitingForApproval => "等待审批",
        Process::Stopping => "正在停止",
        Process::Exited => "已退出",
        Process::Disconnected => "连接已断开",
    }
}

pub(super) fn delivery_label(state: Delivery) -> &'static str {
    match state {
        Delivery::Accepted => "已接受",
        Delivery::PendingSubmission => "待提交",
        Delivery::Submitted => "已提交",
        Delivery::WaitingForApproval => "等待审批",
        Delivery::Completed => "已完成",
        Delivery::Failed => "失败",
    }
}

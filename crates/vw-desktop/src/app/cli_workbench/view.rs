use desktop_assets::assets::Icon;
use desktop_terminal::terminal_panel::{TAB_HEIGHT, TAB_TOOLBAR_BUTTON_WIDTH, tab_context_menu};
use desktop_ui_controls::overlays::point_below::PointBelowOverlay;
use desktop_ui_controls::right_click_area::RightClickArea;
use desktop_ui_controls::system_settings_common::*;
use desktop_ui_controls::system_settings_common::icons::{icon_btn_style, icon_btn_svg_style};
use desktop_ui_controls::single_line_label::SingleLineLabel;
use desktop_workspace::views::project::components::session_row::running_session_indicator;
use gateway_interaction::PendingPermissionReplyDto;
use iced::{
    Alignment, Border, Element, Length, Theme,
    widget::{
        Column, Space, button, checkbox, column, container, pane_grid, responsive, row, scrollable, svg, text,
        text::Wrapping, text_input, tooltip,
    },
    window,
};
use vw_api_acp_model::acp_model_source::AcpModelSource;
use vw_api_types::cli_workbench::{
    CliWorkbenchAgentActivity, CliWorkbenchDraftAction, CliWorkbenchMessageState as Delivery,
    CliWorkbenchProcessState as Process, CliWorkbenchRecoveryReason as RecoveryReason,
    CliWorkbenchRecoveryStatus as RecoveryStatus, CliWorkbenchTarget,
};

use super::{
    App, AgentLaunch, Dialog, Message, Project, SessionKey, Surface, Tab, Workbench,
    update::{Action, Event, draft_text},
};
use crate::app::components::sidebar_divider::with_sidebar_divider;
use crate::app::components::terminal_panel::group_tab;
use crate::app::components::workbench_sidebar::{
    matches_project, project_avatar_row, project_header, project_query, sidebar_button,
    sidebar_header, sidebar_note, sidebar_section, sidebar_surface, vertical, with_project_menu,
};
use crate::app::i18n::I18n;

pub(super) const DIALOG_INPUT: &str = "cli-workbench-dialog-input";

const TOOLBAR_BUTTON_INSET: f32 = 3.0;

#[derive(Clone, Copy)]
pub(super) struct View {
    window: window::Id,
    i18n: I18n,
    locale: config_ui::DesktopLocale,
    surface: Surface,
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
        Message::Terminal(desktop_terminal::message::TerminalMessage::AddToPane(local_pane))
    };
    let gateway = state
        .terminal_ssh_project(app.terminal_project_path(), group)
        .filter(|(_, project)| !project.disconnected && !state.starting);
    let Some((window, (id, project))) = app.main_window_id.zip(gateway) else {
        return launch_menu(i18n, [LaunchChoice::shell(i18n)], false, 0.0, move |_| new_shell());
    };
    let ui = View::new(app, window, Surface::Terminal);
    let project_id = id.to_owned();
    let gateway_pane = project.layout_panes(group).map_or(project.panes.focused, |panes| panes.focused);
    launch_menu(i18n, launch_choices(state, i18n), false, 0.0, move |choice| match choice.target {
        CliWorkbenchTarget::Shell => new_shell(),
        target => ui.msg(Action::Start(project_id.clone(), group, target, gateway_pane)),
    })
}

pub(crate) fn terminal_gateway_view(app: &App, group: u64, resource_tab: bool) -> Option<Element<'_, Message>> {
    let state = &app.terminal_ssh;
    if !state.terminal_ssh_visible(app.terminal_project_path(), group) {
        return None;
    }
    let (id, project) = state.selected_project()?;
    let ui = View::new(app, app.main_window_id?, Surface::Terminal);
    let dock_fullscreen = (!resource_tab).then_some(app.terminal.is_fullscreen);
    Some(workspace(ui, state, id, project, group, None, dock_fullscreen))
}

pub(crate) fn terminal_gateway_tabs(app: &App, layout: u64) -> Option<Element<'_, Message>> {
    use desktop_terminal::terminal_panel::pane_header;

    let state = &app.terminal_ssh;
    let (project_id, project) = state.terminal_ssh_project(app.terminal_project_path(), layout)?;
    let panes = project.layout_panes(layout)?;
    let ui = View::new(app, app.main_window_id?, Surface::Terminal);
    let tabs: Vec<_> = panes.grid.iter().flat_map(|(_, pane)| pane.tabs.iter())
        .filter_map(|&id| project.tab_for_view(id))
        .map(|tab| (tab.view_id, tab_label(state, tab), tab_indicator(ui, project, tab)))
        .collect();
    if tabs.is_empty() {
        return None;
    }
    Some(pane_header(
        tabs,
        Some(0), // Workbench session view IDs start at 1. The local terminal is selected.
        true,
        project.tab_menu.filter(|_| project.active_layout == layout).map(|(id, _, _)| id),
        project.tab_menu.filter(|_| project.active_layout == layout).map(|(_, x, y)| (x, y)),
        ui.locale,
        row![local_terminal_tab(ui, true)].align_y(Alignment::Center),
        Some(ui.msg(Action::NewLocalShell)),
        move |message| ui.msg(Action::Panel(project_id.into(), layout, message)),
    ))
}

fn tab_indicator(
    ui: View,
    project: &Project,
    tab: &Tab,
) -> Option<Element<'static, desktop_terminal::message::Message>> {
    match AgentStatus::for_tab(project, tab) {
        Some(AgentStatus::Working) => Some(running_session_indicator(
            &tab.session.id,
            ui.status_animation_frame,
        )),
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

pub(crate) fn terminal_overlay<'a>(app: &'a App, base: Element<'a, Message>) -> Element<'a, Message> {
    let state = &app.terminal_ssh;
    if super::terminal_panel_visible(app)
        && state.terminal_directory.as_deref() == app.terminal_project_path()
        && let Some(id) = app.main_window_id
    {
        return overlay(View::new(app, id, Surface::Terminal), state, base);
    }
    base
}

pub(crate) fn view(app: &App, id: window::Id) -> Element<'_, Message> {
    let ui = View::new(app, id, Surface::Workbench);
    let state = &app.cli_workbench;
    let mut project_tabs = app.navigation_tabs.open_tabs.iter().rev()
        .filter(|tab| tab.screen == crate::app::Screen::Project);
    let current_project = app.navigation_tabs.project_path.as_ref();
    let return_to_project = project_tabs.clone()
        .find(|tab| tab.project_path.as_ref() == current_project)
        .or_else(|| project_tabs.next())
        .map(|tab| tab.id.as_str());
    responsive(move |size| {
        let selected = state
            .selected
            .as_ref()
            .and_then(|id| state.projects.get(id).map(|project| (id, project)));
        let main = || match selected {
            Some((id, project)) => workspace(ui, state, id, project, project.active_layout, return_to_project, None),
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
            container(main())
                .width(Length::Fill)
                .height(Length::Fill)
                .style(sidebar_surface)
                .into()
        } else if size.width < 680.0 {
            let sidebar = sidebar(app, ui, state, tooltip::Position::Bottom);
            column![container(sidebar).height(146), main()].spacing(8).into()
        } else {
            let grid = pane_grid::PaneGrid::new(&state.sidebar_layout.workspace, |_, terminal, _| {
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
            let grid = with_sidebar_divider(grid, move |event| {
                ui.msg(Action::ResizeSidebarWidth(event))
            });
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
        let base = with_project_menu(app, crate::app::project_order::ProjectList::Page(app.navigation_tabs.screen), base);
        let base = with_agent_menu(ui, state, base);
        overlay(ui, state, base)
    })
    .into()
}

fn overlay<'a>(ui: View, state: &'a Workbench, base: Element<'a, Message>) -> Element<'a, Message> {
    match &state.dialog {
        Some(Dialog::Ssh(panel)) => super::ssh::view(ui, base, state, panel),
        Some(Dialog::ReadDraft(key, request)) => draft_dialog(ui, base, state, key, request),
        Some(Dialog::LaunchAgent(dialog)) => agent_launch_dialog(ui, base, state, dialog),
        Some(dialog) => dialog_view(
            ui,
            base,
            dialog,
            state.selected_project().map(|(_, project)| project),
            state,
        ),
        None => base,
    }
}

fn control<'a>(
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
    project_tooltip_position: tooltip::Position,
) -> Element<'a, Message> {
    let grid = pane_grid::PaneGrid::new(&state.sidebar_layout.sections, |_, agents, _| {
        pane_grid::Content::new(if *agents {
            sidebar_agents(ui, state)
        } else {
            sidebar_projects(app, ui, state, project_tooltip_position)
        })
    });
    let grid = with_sidebar_divider(grid, move |event| {
        ui.msg(Action::ResizeSidebarSections(event))
    });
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
            Some(Message::View(crate::app::message::ViewMessage::TabSelected(id.to_owned()))),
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
    let list = crate::app::project_order::ProjectList::Page(app.navigation_tabs.screen);
    let projects_header = project_header(app, list, (!state.discovering).then_some(ui.msg(Action::Refresh)));
    let query = project_query(app, list);
    let mut matches: Vec<_> = state.projects.iter().filter(|(_, project)| {
        matches_project(&query, &project.name, &project.directory)
    }).collect();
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
    if let Some(project_id) = &state.selected
        && let Some(project) = state.projects.get(project_id)
        && project.tabs.values().any(|tab| tab.hidden)
    {
        projects = projects.push(sidebar_note(ui.label("已关闭的标签")));
        for (session, tab) in project.tabs.iter().filter(|(_, tab)| tab.hidden) {
            let key = SessionKey { project: project_id.clone(), session: session.clone() };
            projects = projects.push(
                control(tab_label(state, tab), Some(ui.msg(Action::SelectSession(key))), false)
                    .width(Length::Fill),
            );
        }
    }
    let mut drafts = state.projects.iter().flat_map(|(project_id, project)| {
        project.tabs.iter().flat_map(move |(session, tab)| {
            tab.drafts.iter().map(move |draft| (project_id, project, session, tab, draft))
        })
    }).peekable();
    if drafts.peek().is_some() {
        projects = projects.push(sidebar_note(ui.label("待提交草稿")));
        for (project_id, project, session, tab, draft) in drafts {
            let key = SessionKey { project: project_id.clone(), session: session.clone() };
            projects = projects.push(control(
                format!("{} · {} #{}", project.name, tab_label(state, tab), id_suffix(&draft.id.request_id)),
                Some(ui.msg(Action::ShowDraft(key, draft.id.request_id.clone()))),
                false,
            ).width(Length::Fill));
        }
    }

    sidebar_section(projects_header, projects)
}

fn sidebar_agents<'a>(ui: View, state: &'a Workbench) -> Element<'a, Message> {
    let grouped = state.group_agents_by_project;
    let sort = settings_select([false, true], Some(grouped), move |grouped| {
        ui.msg(Action::GroupAgentsByProject(grouped))
    })
    .format_labels(move |grouped| ui.label(if *grouped { "按项目分组" } else { "按优先级排序" }).into())
    .menu_icon(if grouped { Icon::FolderClosed } else { Icon::Clock }, 176.0)
    .width(30)
    .height(26.0);
    let agents_header = sidebar_header(
        ui.label("智能体"),
        toolbar_tooltip(sort.into(), ui.label("智能体排序")),
    );
    sidebar_section(agents_header, agent_sessions(ui, state))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum AgentStatus {
    NeedsInput,
    Working,
    Ready,
    Idle,
    Running,
    Stopping,
    Exited,
    Disconnected,
}

impl AgentStatus {
    pub(super) fn for_tab(project: &Project, tab: &Tab) -> Option<Self> {
        use CliWorkbenchAgentActivity as Activity;

        if matches!(tab.session.target, CliWorkbenchTarget::Shell) {
            return None;
        }
        if project.disconnected {
            return Some(Self::Disconnected);
        }
        if tab.stopping {
            return Some(Self::Stopping);
        }
        Some(match tab.session.state {
            Process::WaitingForApproval => Self::NeedsInput,
            Process::Running => match tab.session.agent_activity {
                Some(Activity::NeedsInput) => Self::NeedsInput,
                Some(Activity::Working) => Self::Working,
                Some(Activity::Idle) => Self::Idle,
                None if matches!(tab.session.target, CliWorkbenchTarget::Acp { .. }) => Self::Working,
                None => Self::Running,
            },
            Process::Ready => Self::Ready,
            Process::Stopping => Self::Stopping,
            Process::Exited => Self::Exited,
            Process::Disconnected => Self::Disconnected,
        })
    }

    fn label(self) -> &'static str {
        match self {
            Self::NeedsInput => "需要处理",
            Self::Working => "正在执行",
            Self::Ready => "就绪",
            Self::Idle => "空闲",
            Self::Running => "运行中",
            Self::Stopping => "正在停止",
            Self::Exited => "已退出",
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

fn agent_sessions<'a>(ui: View, state: &'a Workbench) -> Column<'a, Message> {
    let grouped = state.group_agents_by_project;
    let mut list = column![].spacing(3);
    let mut sessions = Vec::new();
    for (project_id, project) in &state.projects {
        for tab in project.tabs.values() {
            if let Some(status) = AgentStatus::for_tab(project, tab) {
                sessions.push((status, project_id, project, tab));
            }
        }
    }
    if sessions.is_empty() {
        return list.push(sidebar_note(ui.label("暂无智能体")));
    }
    sessions.sort_by(|left, right| {
        if grouped {
            left.2.name.cmp(&right.2.name).then(left.1.cmp(right.1)).then(left.0.cmp(&right.0))
        } else {
            left.0.cmp(&right.0).then(left.2.name.cmp(&right.2.name))
        }
    });
    let mut previous = None;
    for (status, project_id, project, tab) in sessions {
        let section = if grouped { project_id.as_str() } else { status.label() };
        if previous != Some(section) {
            let label = if grouped { &project.name } else { ui.label(status.label()) };
            let mut heading = sidebar_note(label);
            if !grouped && matches!(status, AgentStatus::NeedsInput | AgentStatus::Working) {
                heading = heading.style(move |theme: &Theme| text::Style {
                    color: Some(status.color(theme)),
                });
            }
            list = list.push(container(heading).padding([5, 6]));
            previous = Some(section);
        }
        let selected = state.selected.as_ref() == Some(project_id)
            && project.active_tab().is_some_and(|active| active.view_id == tab.view_id);
        let title = agent_title(state, tab);
        let label = if grouped { title } else { format!("{} · {title}", project.name) };
        let mut summary = column![SingleLineLabel::new(label, 13.0)].width(Length::Fill).spacing(3);
        let mut details = row![].spacing(6).align_y(Alignment::Center);
        let mode = session_mode_label(tab);
        if let Some(mode) = mode {
            details = details.push(
                container(text(ui.label(mode)).size(11))
                    .padding([2, 6])
                    .style(settings_value_badge_style),
            );
        }
        if grouped {
            details = details.push(
                text(ui.label(status.label())).size(10).style(move |theme: &Theme| text::Style {
                    color: Some(status.color(theme)),
                }),
            );
        }
        if mode.is_some() || grouped {
            summary = summary.push(details.wrap());
        }
        let mut content = row![agent_icon(tab), summary].spacing(7).align_y(Alignment::Center);
        if status == AgentStatus::Working {
            content = content.push(running_session_indicator(
                &tab.session.id,
                ui.status_animation_frame,
            ));
        }
        let key = SessionKey { project: project_id.clone(), session: tab.session.id.clone() };
        let button = sidebar_button(
            content,
            Some(ui.msg(Action::SelectSession(key.clone()))),
            selected,
        );
        let item: Element<'_, Message> = if status == AgentStatus::Disconnected {
            RightClickArea::new(
                button.into(),
                Box::new(move |point| ui.msg(Action::OpenAgentMenu(key.clone(), point))),
            )
            .use_global_position()
            .into()
        } else {
            button.into()
        };
        list = list.push(item);
    }
    list
}

fn with_agent_menu<'a>(
    ui: View,
    state: &Workbench,
    base: Element<'a, Message>,
) -> Element<'a, Message> {
    let Some((key, point)) = &state.agent_menu else {
        return PointBelowOverlay::new(base, Space::new()).into();
    };
    let icon = icon_svg(Icon::Trash, 15.0).style(icon_btn_svg_style);
    let delete = sidebar_button(
        row![icon, text(ui.label("删除")).size(13)].spacing(9).align_y(Alignment::Center),
        Some(ui.msg(Action::DeleteDisconnectedAgent(key.clone()))),
        false,
    );
    let menu = container(delete).width(140).padding(5).style(settings_panel_style);
    PointBelowOverlay::new(base, menu)
        .show(true)
        .global_anchor(*point)
        .gap(3.0)
        .within_window()
        .close_on_target_click(true)
        .capture_keyboard()
        .on_close(ui.msg(Action::CloseAgentMenu))
        .into()
}

fn agent_title(state: &Workbench, tab: &Tab) -> String {
    if let Some(title) = &tab.name {
        return title.clone();
    }
    let name = match &tab.session.target {
        CliWorkbenchTarget::Acp { agent } => state.agents.iter()
            .find(|entry| entry.key == *agent).map(|entry| entry.label()),
        CliWorkbenchTarget::NativeCli { app_id } => state.native_apps.iter()
            .find(|entry| entry.id == *app_id).map(|entry| entry.name.as_str()),
        CliWorkbenchTarget::ManagedCodex { .. } | CliWorkbenchTarget::Shell | CliWorkbenchTarget::Ssh { .. } => None,
    };
    name.map_or_else(|| tab_label(state, tab), str::to_owned)
}

fn agent_icon(tab: &Tab) -> svg::Svg<'static> {
    let key = match &tab.session.target {
        CliWorkbenchTarget::Acp { agent } => agent.strip_prefix("acp-").unwrap_or(agent),
        CliWorkbenchTarget::NativeCli { app_id } => app_id,
        CliWorkbenchTarget::ManagedCodex { .. } => super::CODEX_APP_ID,
        CliWorkbenchTarget::Ssh { .. } => return icon_svg(Icon::Globe, 17.0).style(icon_btn_svg_style),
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
        _ => return icon_svg(Icon::Robot, 17.0).style(icon_btn_svg_style),
    };
    icon_svg(icon, 17.0)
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
    let mut choices = Vec::new();
    if state.surface == Surface::Terminal || state.terminal_available {
        choices.push(LaunchChoice::shell(i18n));
    }
    if state.terminal_available {
        let mut apps: Vec<_> = state.native_apps.iter()
            .map(|app| (app.id.as_str(), app.name.as_str()))
            .collect();
        if state.surface == Surface::Workbench && !apps.iter().any(|(id, _)| *id == super::CODEX_APP_ID) {
            apps.push((super::CODEX_APP_ID, "Codex"));
        }
        apps.sort_by_key(|(id, _)| state.native_app.as_deref() != Some(*id));
        choices.extend(apps.into_iter().map(|(id, name)| LaunchChoice {
            target: CliWorkbenchTarget::NativeCli { app_id: id.into() },
            label: if state.surface == Surface::Workbench && id == super::CODEX_APP_ID {
                i18n.__("新建 Codex").into()
            } else {
                format!("{name} · {}", i18n.__("终端"))
            },
        }));
    }
    if let Some(catalog) = &state.ssh.catalog {
        choices.extend(catalog.saved.iter().map(|connection| LaunchChoice {
            target: CliWorkbenchTarget::Ssh { connection_id: connection.id.clone() },
            label: format!("SSH · {}", connection.fields.name),
        }));
    }
    if state.surface == Surface::Workbench {
        let codex = super::update::codex_agent(state);
        if !state.terminal_available && let Some(agent) = codex {
            choices.push(LaunchChoice {
                target: CliWorkbenchTarget::Acp { agent: agent.key.clone() },
                label: i18n.__("新建 Codex").into(),
            });
        }
        choices.extend(state.agents.iter()
            .filter(|agent| codex.is_none_or(|codex| agent.key != codex.key))
            .map(|agent| LaunchChoice {
                target: CliWorkbenchTarget::Acp { agent: agent.key.clone() },
                label: format!("{} · {}", agent.label(), i18n.__("ACP 对话")),
            }));
    }
    choices
}

fn launch_menu<'a>(
    i18n: I18n,
    choices: impl IntoIterator<Item = LaunchChoice>,
    disabled: bool,
    background_inset: f32,
    on_selected: impl Fn(LaunchChoice) -> Message + 'a,
) -> Element<'a, Message> {
    let launch = settings_select(choices, None, on_selected)
        .menu_icon(Icon::Plus, 220.0)
        .width(TAB_TOOLBAR_BUTTON_WIDTH - 2.0 * background_inset)
        .height(TAB_HEIGHT - 2.0 * background_inset)
        .disabled(disabled);
    let launch = container(launch).center_x(TAB_TOOLBAR_BUTTON_WIDTH).center_y(TAB_HEIGHT);
    toolbar_tooltip(launch.into(), i18n.__("新建会话"))
}

fn workspace<'a>(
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
    let sendable = |tab: &Tab| {
        tab.can_send()
            && !project.disconnected
            && (!tab.session.capabilities.terminal || state.terminal_available)
    };
    let active_target = active.filter(|tab| sendable(tab)).map(|tab| tab.session.id.clone());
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
    use desktop_terminal::{message::{Message as Panel, TerminalMessage as Term}, terminal_panel};
    let on_panel = move |message| ui.msg(Action::Panel(project_id.into(), layout, message));
    let focus = active.and_then(|tab| tab.terminal.view.as_ref()).map(|view| view.terminal().widget_id());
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
                TOOLBAR_BUTTON_INSET,
                move |choice| match choice.target {
                    CliWorkbenchTarget::Shell if ui.surface == Surface::Terminal => {
                        ui.msg(Action::NewLocalShell)
                    }
                    target => ui.msg(Action::Start(project_id.into(), layout, target, pane)),
                },
            );
            let mut controls = row![launch].align_y(Alignment::Center);
            if super::update::split_target(state, current).is_some() {
                let split = terminal_panel::split_control(
                    panes,
                    ui.locale,
                    pane,
                    TOOLBAR_BUTTON_INSET,
                )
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
                let key = SessionKey { project: project_id.into(), session: tab.session.id.clone() };
                let can_stop = !project.disconnected && tab.can_stop()
                    && (!tab.session.capabilities.terminal || state.pty_available(&tab.session.target));
                controls = controls.push(toolbar_icon(
                    Icon::Square,
                    ui.label("停止会话"),
                    TOOLBAR_BUTTON_INSET,
                    can_stop.then_some(ui.msg(Action::Stop(key))),
                ));
            }
            if top_right && state.surface != Surface::Terminal
                && (state.surface != Surface::Workbench || active.is_some_and(Tab::is_agent))
            {
                controls = controls.push(toolbar_icon(
                    Icon::ArrowUp,
                    ui.label("发送消息"),
                    TOOLBAR_BUTTON_INSET,
                    project.tabs.values().any(sendable)
                        .then(|| ui.msg(Action::Compose(active_target.clone()))),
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
                            Some(Message::View(crate::app::message::ViewMessage::ToggleTerminalPanel)),
                        ))
                        .push(toolbar_icon(
                            icon,
                            label,
                            TOOLBAR_BUTTON_INSET,
                            Some(Message::Terminal(Term::ToggleFullscreen)),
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
            let header = terminal_panel::pane_header(
                pane_state.tabs.iter().filter_map(|&id| {
                    let tab = project.tab_for_view(id)?;
                    let title = if state.surface == Surface::Workbench {
                        workbench_tab_title(ui.i18n, state, tab)
                    } else {
                        tab_label(state, tab)
                    };
                    Some((id, title, tab_indicator(ui, project, tab)))
                }),
                pane_state.active_id,
                true,
                project.tab_menu.filter(|_| active_layout).map(|(id, _, _)| id),
                project.tab_menu.filter(|_| active_layout).map(|(_, x, y)| (x, y)),
                ui.locale,
                controls,
                new_shell,
                on_panel,
            );
            let body = if let Some(tab) = current {
                let key = SessionKey { project: project_id.into(), session: tab.session.id.clone() };
                session_content(
                    ui, &key, tab,
                    project.disconnected || (tab.session.capabilities.terminal && !state.pty_available(&tab.session.target)),
                    active_layout.then_some(project.content_menu).flatten(),
                    layout,
                    super::update::can_reopen(state, project, tab),
                    super::update::can_change_recovery(project, tab, true),
                    super::update::can_change_recovery(project, tab, false),
                )
            } else {
                container(text(ui.label("暂无会话")).size(15)).center(Length::Fill).into()
            };
            (header, terminal_panel::pane_surface(body))
        },
    );
    let grid = container(grid)
        .width(Length::Fill)
        .height(Length::Fill)
        .style(settings_divider_style);
    if state.surface == Surface::Terminal {
        return grid.into();
    }
    let mut workspace = column![
        layout_tabs(ui, project_id, project, workbench_navigation(ui, state, return_to_project)),
        settings_divider()
    ];
    if let Some(label) = empty_label {
        workspace = workspace.push(text(label).size(12).style(settings_muted_text_style));
    }
    // The shared grid leaves a one-pixel gap between its opaque pane surfaces.
    workspace.push(grid)
        .width(Length::Fill)
        .height(Length::Fill)
        .into()
}

fn layout_tabs<'a>(
    ui: View,
    project_id: &str,
    project: &Project,
    navigation: Element<'a, Message>,
) -> Element<'a, Message> {
    let mut tabs = row![].spacing(4).align_y(Alignment::Center);
    let layout_ids: Vec<_> = project.layout_ids().collect();
    let can_close = layout_ids.len() > 1;
    for &id in &layout_ids {
        let selected = id == project.active_layout;
        let panes = if selected { Some(&project.panes) } else { project.parked_layouts.get(&id) };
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
        let indicators = working_session
            .map(|id| running_session_indicator(id, ui.status_animation_frame))
            .into_iter()
            .chain(needs_input.then(agent_attention_dot));
        let close = (selected && can_close).then(|| {
            toolbar_icon(
                Icon::X,
                ui.label("关闭分屏组"),
                0.0,
                Some(ui.msg(Action::CloseLayout(project_id.into(), id))),
            )
        });
        let tab = group_tab(
            layout_label(project, id),
            selected,
            Some(ui.msg(Action::SelectLayout(project_id.into(), id))),
            close,
            indicators,
        );
        let project_key = project_id.to_owned();
        tabs = tabs.push(Element::new(
            RightClickArea::new(
                tab,
                Box::new(move |point| ui.msg(Action::OpenLayoutMenu(project_key.clone(), id, point))),
            )
            .use_global_position(),
        ));
    }
    let tabs = scrollable(tabs)
        .direction(scrollable::Direction::Horizontal(
            scrollable::Scrollbar::new().width(4).scroller_width(4),
        ))
        .width(Length::Fill);
    let controls = row![navigation]
        .push(tabs)
        .push(toolbar_icon(
            Icon::Plus,
            ui.label("新建分屏组"),
            0.0,
            Some(ui.msg(Action::NewLayout(project_id.into()))),
        ))
        .spacing(8)
        .align_y(Alignment::Center);
    let strip = container(controls)
    .padding([5, 7])
    .width(Length::Fill)
    .style(|theme| container::Style {
        background: Some(theme.extended_palette().background.base.color.into()),
        ..Default::default()
    });
    let (menu, point) = match project.layout_menu {
        Some((id, point)) => (
            tab_context_menu(
                ui.locale,
                ui.msg(Action::RenameLayout(project_id.into(), id, layout_label(project, id))),
                can_close.then(|| ui.msg(Action::CloseLayout(project_id.into(), id))),
                &layout_ids,
                id,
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
        .close_on_target_click(true)
        .capture_keyboard()
        .on_close(ui.msg(Action::CloseLayoutMenu(project_id.into())))
        .into()
}

fn layout_label(project: &Project, id: u64) -> String {
    if let Some(name) = project.layout_names.get(&id) {
        return name.clone();
    }
    project.directory.trim_end_matches(['/', '\\'])
        .rsplit(['/', '\\'])
        .next()
        .filter(|name| !name.trim().is_empty())
        .unwrap_or(&project.name)
        .to_owned()
}

fn session_content<'a>(
    ui: View,
    key: &SessionKey,
    tab: &'a Tab,
    disconnected: bool,
    content_menu: Option<(u64, iced::Point)>,
    layout: u64,
    can_reopen: bool,
    can_retry: bool,
    can_disable: bool,
) -> Element<'a, Message> {
    let reopen = || {
        let label = match &tab.session.target {
            CliWorkbenchTarget::Acp { .. } => "新建会话",
            CliWorkbenchTarget::Ssh { .. } => "重新连接",
            _ => "新建终端",
        };
        control(ui.label(label), Some(ui.msg(Action::Reopen(key.clone()))), false)
    };
    if tab.session.capabilities.terminal {
        let terminal = if let Some(view) = &tab.terminal.view {
            use desktop_terminal::message::{Message as Panel, TerminalMessage as Term};
            let key = key.clone();
            desktop_terminal::terminal_panel::terminal_content(
                view.terminal(), tab.view_id, ui.locale, content_menu, false,
            ).map(move |message| match message {
                Panel::Terminal(Term::Event(event)) => ui.msg(Action::TerminalEvent(key.clone(), event)),
                message => ui.msg(Action::Panel(key.project.clone(), layout, message)),
            })
        } else {
            let label = if !disconnected && tab.session.state == Process::Running {
                "正在连接终端…"
            } else {
                "终端内容暂不可用"
            };
            container(text(ui.label(label)).size(13)).center(Length::Fill).into()
        };
        let mut content = column![].spacing(4);
        if (disconnected || tab.session.state == Process::Disconnected)
            && !(tab.missing && tab.recovery.is_some())
        {
            content = content.push(settings_error_banner(ui.label("终端连接已断开").to_owned()));
        }
        if let Some(error) = tab.action_error.or(tab.terminal.error) {
            if !disconnected || error != "终端连接已断开" {
                content = content.push(settings_error_banner(ui.label(error).to_owned()));
            }
        }
        if tab.terminal.truncated {
            content = content
                .push(text(ui.label("终端回放已截断")).size(12).style(settings_muted_text_style));
        }
        content = with_recovery_controls(ui, key, tab, can_retry, can_disable, content);
        if can_reopen {
            content = content.push(reopen());
        }
        if !tab.drafts.is_empty() {
            content = content.push(control(
                ui.label("查看待提交草稿"),
                Some(ui.msg(Action::ShowDraft(key.clone(), tab.drafts[0].id.request_id.clone()))),
                false,
            ));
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
            content =
                content.push(text(ui.label(status)).size(12).style(settings_muted_text_style));
        }
        return content
            .push(container(terminal).width(Length::Fill).height(Length::Fill))
            .height(Length::Fill)
            .into();
    }
    let mut content = column![
        text(&tab.session.directory)
            .size(12)
            .wrapping(Wrapping::Glyph)
            .style(settings_muted_text_style),
        text(ui.label(process_label(tab, disconnected))).size(13),
    ]
    .spacing(8);
    if let Some(error) = tab.action_error {
        content = content.push(settings_error_banner(ui.label(error).to_owned()));
    }
    content = with_recovery_controls(ui, key, tab, can_retry, can_disable, content);
    if can_reopen {
        content = content.push(reopen());
    }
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
            body = body.push(text(arguments).size(12).wrapping(Wrapping::Glyph));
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
    for turn in &tab.turns {
        let label = if turn.prompt.is_some() { "你" } else { "协作任务" };
        let mut message = column![text(ui.label(label)).size(12).style(settings_muted_text_style)]
            .spacing(5);
        if let Some(prompt) = &turn.prompt {
            message = message.push(text(prompt).size(14).wrapping(Wrapping::Glyph));
        }
        if let Some(snapshot) = &turn.snapshot {
            message = message.push(
                text(ui.label(delivery_label(snapshot.state)))
                    .size(12)
                    .style(settings_muted_text_style),
            );
            if !snapshot.output.is_empty() {
                message = message.push(text(&snapshot.output).size(14).wrapping(Wrapping::Glyph));
            }
            if snapshot.output_truncated {
                message = message
                    .push(text(ui.label("输出已截断")).size(12).style(settings_muted_text_style));
            }
            if let Some(error) = snapshot.error {
                message = message.push(text(ui.label(super::update::error_label(error))).size(12));
            }
        } else if turn.recover {
            let label = if turn.prompt.is_some() { "正在发送消息…" } else { "正在加载请求…" };
            message = message
                .push(text(ui.label(label)).size(12).style(settings_muted_text_style));
        }
        if let Some(error) = turn.error {
            message = message.push(text(ui.label(error)).size(12).wrapping(Wrapping::Glyph));
        }
        content = content.push(settings_panel(message));
    }
    vertical(content).width(Length::Fill).height(Length::Fill).into()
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
        .style(desktop_ui_controls::tooltip::tooltip_dark_style)
        .into()
}

fn dialog_view<'a>(
    ui: View,
    base: Element<'a, Message>,
    dialog: &'a Dialog,
    project: Option<&'a Project>,
    state: &'a Workbench,
) -> Element<'a, Message> {
    let close = ui.msg(Action::Dismiss);
    let confirm = ui.msg(Action::Confirm);
    let (title, draft, enabled, select) = match dialog {
        Dialog::Rename(_, draft) | Dialog::RenameLayout(_, _, draft) => {
            (ui.label("重命名"), draft, !draft.trim().is_empty(), None)
        }
        Dialog::ReadDraft(..) | Dialog::LaunchAgent(..) | Dialog::Ssh(..) => return base,
        Dialog::Compose { target, draft } => {
            let targets: Vec<_> = project
                .into_iter()
                .flat_map(|project| {
                    project.tabs.iter().filter(move |(_, tab)| {
                        !project.disconnected
                            && tab.can_send()
                            && (!tab.session.capabilities.terminal || state.terminal_available)
                    })
                })
                .map(|(id, _)| id.clone())
                .collect();
            let selected = target.as_ref().filter(|id| targets.contains(id)).cloned();
            let enabled = selected.is_some() && !draft.trim().is_empty();
            let select =
                settings_select(targets, selected, move |id| ui.msg(Action::Target(id)))
                    .format_labels(|id| {
                        project
                            .and_then(|project| project.tabs.get(id))
                            .map_or_else(|| id.clone(), |tab| tab_label(state, tab))
                    })
                    .placeholder(ui.label("选择目标会话"))
                    .width(Length::Fill);
            (ui.label("发送消息"), draft, enabled, Some(select))
        }
    };
    let input = text_input(title, draft)
        .id(DIALOG_INPUT)
        .padding(SETTINGS_CONTROL_PADDING)
        .size(SETTINGS_CONTROL_TEXT_SIZE)
        .style(settings_text_input_style)
        .on_input(move |value| ui.msg(Action::Draft(value)))
        .on_submit_maybe(enabled.then_some(confirm.clone()));
    let mut fields = column![].spacing(8);
    if let Some(select) = select {
        fields = fields.push(column![
            settings_field_label(ui.label("目标会话")),
            select,
        ].spacing(6));
    }
    let card = settings_modal_card(
        column![
            row![text(title).size(17).width(Length::Fill), settings_close_button(close.clone())]
                .align_y(Alignment::Center),
            fields.push(input),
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
    let agent = super::update::agent_launch_profile(state, dialog.acp_agent.as_deref());
    let managed_terminal = dialog.acp_agent.is_none() && super::update::managed_codex_available(state);
    let mut fields = column![].spacing(8);
    let title = if dialog.acp_agent.is_none() {
        let native = super::update::launch_target_available(state, &super::update::native_codex_target());
        let alternate = if state.terminal_available { managed_terminal } else { agent.is_some() };
        let modes = [false, true].into_iter().filter(|acp| if *acp { alternate } else { native });
        let mode = settings_select(modes, Some(dialog.use_acp), move |acp| ui.msg(Action::LaunchMode(acp)))
            .format_labels(move |acp| ui.label(match (*acp, managed_terminal) {
                (false, _) => "原生终端",
                (true, true) => "受控终端",
                (true, false) => "ACP 对话",
            }).into())
            .width(Length::Fill);
        if state.surface == Surface::Workbench {
            fields = fields.push(settings_field_label(ui.label("运行方式"))).push(mode);
        }
        ui.label("新建 Codex").to_owned()
    } else {
        agent.map_or_else(
            || ui.label("新建 ACP 会话").to_owned(),
            |profile| format!("{} · {}", profile.label(), ui.label("ACP 对话")),
        )
    };
    if dialog.use_acp {
        let sources = [false, true].into_iter().filter(|gateway| {
            let source = if *gateway { AcpModelSource::SessionModel } else { AcpModelSource::CliLocal };
            agent.is_some_and(|agent| agent.supports(source))
        });
        let gateway = dialog.source == AcpModelSource::SessionModel;
        if !managed_terminal {
            let source = settings_select(sources, Some(gateway), move |gateway| {
                ui.msg(Action::LaunchModelSource(if gateway { AcpModelSource::SessionModel } else { AcpModelSource::CliLocal }))
            })
            .format_labels(move |gateway| ui.label(if *gateway { "网关模型" } else { "CLI 本地模型" }).into())
            .width(Length::Fill);
            fields = fields.push(settings_field_label(ui.label("模型来源"))).push(source);
        }
        if gateway || managed_terminal {
            fields = fields.push(settings_field_label(ui.label(if managed_terminal { "网关模型" } else { "模型" })));
            let model: Element<'a, Message> = match &dialog.models {
                Some(Ok(models)) if !models.is_empty() => settings_select(
                    models.iter().cloned(), dialog.model.clone(), move |model| ui.msg(Action::LaunchModel(model)),
                )
                .placeholder(ui.label("选择网关模型"))
                .width(Length::Fill)
                .into(),
                Some(Ok(_)) => text(ui.label("此项目暂无可用的网关模型")).size(13).into(),
                Some(Err(())) => settings_error_banner(ui.label("无法读取网关模型").to_owned()).into(),
                None => text(ui.label("正在读取网关模型…")).size(13).into(),
            };
            fields = fields.push(model);
        }
    }
    let options = super::update::agent_launch_options(state, dialog);
    if options.as_ref().is_some_and(|(target, _)| dialog.supports_auto_resume(target)) {
        fields = fields.push(checkbox(dialog.auto_resume)
            .label(ui.label("重开应用时恢复此会话"))
            .text_size(13)
            .style(settings_checkbox_style)
            .on_toggle(move |enabled| ui.msg(Action::LaunchAutoResume(enabled))));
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
            ].spacing(6),
        ].spacing(12),
    ).width(Length::Fill).max_width(480);
    settings_modal_overlay_with_escape(base, close, card)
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
                    enabled.then(|| ui.msg(Action::PasteDraft(key.clone(), request.into()))),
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

fn session_mode_label(tab: &Tab) -> Option<&'static str> {
    match &tab.session.target {
        CliWorkbenchTarget::Acp { .. } => {
            let source = tab.session.acp_model_source
                .or_else(|| tab.recovery.as_ref().and_then(|record| record.acp_model_source));
            Some(match source {
                Some(AcpModelSource::SessionModel) => "ACP 客户端模型",
                Some(AcpModelSource::CliLocal) => "ACP 原生模型",
                None => "ACP 来源未知",
            })
        }
        CliWorkbenchTarget::NativeCli { .. } => Some("原生 TUI"),
        CliWorkbenchTarget::ManagedCodex { .. } => Some("托管 TUI"),
        CliWorkbenchTarget::Shell | CliWorkbenchTarget::Ssh { .. } => None,
    }
}

pub(super) fn workbench_tab_title(i18n: I18n, state: &Workbench, tab: &Tab) -> String {
    match session_mode_label(tab) {
        Some(mode) => format!("{} · {}", i18n.__(mode), agent_title(state, tab)),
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
        CliWorkbenchTarget::NativeCli { app_id } => app_id,
        CliWorkbenchTarget::ManagedCodex { model } => return format!("Codex · {model}"),
        CliWorkbenchTarget::Shell => "Shell",
        CliWorkbenchTarget::Ssh { connection_id } => state.ssh.connection(connection_id)
            .map_or("SSH", |entry| entry.fields.name.as_str()),
    };
    name.to_owned()
}

fn id_suffix(id: &str) -> &str {
    id.char_indices().rev().nth(5).map_or(id, |(start, _)| &id[start..])
}

fn with_recovery_controls<'a>(
    ui: View,
    key: &SessionKey,
    tab: &Tab,
    can_retry: bool,
    can_disable: bool,
    mut content: Column<'a, Message>,
) -> Column<'a, Message> {
    let Some(recovery) = &tab.recovery else { return content };
    let terminal = tab.session.capabilities.terminal;
    if let Some(reason) = recovery.reason {
        content = content.push(settings_error_banner(ui.label(recovery_reason_label(reason)).to_owned()));
    } else if let Some(label) = recovery_status_label(recovery.status, terminal) {
        content = content.push(text(ui.label(label)).size(12).style(settings_muted_text_style));
    }
    if recovery.previous_turn_interrupted {
        content = content.push(text(ui.label("上一轮已中断")).size(12).style(settings_muted_text_style));
    }
    if can_retry || can_disable {
        let mut actions = row![].spacing(6);
        if can_retry {
            actions = actions.push(control(
                ui.label(if terminal { "重试恢复终端会话" } else { "恢复会话" }),
                Some(ui.msg(Action::ChangeRecovery(key.clone(), true))),
                false,
            ));
        }
        if can_disable {
            actions = actions.push(control(
                ui.label("关闭自动恢复"),
                Some(ui.msg(Action::ChangeRecovery(key.clone(), false))),
                false,
            ));
        }
        content = content.push(actions);
    }
    content
}

fn recovery_status_label(status: RecoveryStatus, terminal: bool) -> Option<&'static str> {
    match (status, terminal) {
        (RecoveryStatus::Attached, _) => None,
        (RecoveryStatus::Ready, true) => Some("终端会话可以恢复"),
        (RecoveryStatus::Ready, false) => Some("会话可以恢复"),
        (RecoveryStatus::WaitingForProcess, true) => Some("正在等待原终端进程退出"),
        (RecoveryStatus::WaitingForProcess, false) => Some("正在等待原会话进程退出"),
        (RecoveryStatus::Starting, true) => Some("正在恢复终端会话…"),
        (RecoveryStatus::Starting, false) => Some("正在恢复会话"),
        (RecoveryStatus::Reopened, true) => Some("终端会话已恢复"),
        (RecoveryStatus::Reopened, false) => Some("会话已恢复"),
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

fn delivery_label(state: Delivery) -> &'static str {
    match state {
        Delivery::Accepted => "已接受",
        Delivery::PendingSubmission => "待提交",
        Delivery::Submitted => "已提交",
        Delivery::WaitingForApproval => "等待审批",
        Delivery::Completed => "已完成",
        Delivery::Failed => "失败",
    }
}

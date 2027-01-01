use super::*;
use vw_api_types::cli_workbench::{
    CliWorkbenchCapabilities, CliWorkbenchMessageId, CliWorkbenchMessageState,
    CliWorkbenchRecovery, CliWorkbenchRecoveryAction as RecoveryAction,
    CliWorkbenchRecoveryReason as Reason, CliWorkbenchRecoverySession as Record,
    CliWorkbenchRecoveryStatus as RecoveryStatus, CliWorkbenchTarget,
};

fn session(project: &str, id: &str, state: Process) -> CliWorkbenchSession {
    CliWorkbenchSession {
        id: id.into(),
        project_id: project.into(),
        directory: format!("/projects/{project}"),
        target: CliWorkbenchTarget::Acp { agent: "acp-codex".into() },
        acp_model_source: None,
        acp_model: None,
        acp_native_selection: None,
        reasoning_effort: None,
        state,
        agent_activity: None,
        ssh_surface: None,
        recent_request_ids: Vec::new(),
        capabilities: CliWorkbenchCapabilities {
            available: true,
            terminal: false,
            delivery: CliWorkbenchDeliveryCapability::Structured,
        },
    }
}

#[test]
fn workbench_tab_titles_keep_the_mode_when_renamed() {
    use vw_api_types::cli_workbench::AcpModelSource;

    let i18n = crate::app::i18n::I18n::new(config_ui::DesktopLocale::SimplifiedChinese);
    let state = Workbench::default();
    let mut tab = Tab::new(session("a", "agent", Process::Ready));
    tab.name = Some("复查".into());

    for (source, label) in [
        (Some(AcpModelSource::SessionModel), "ACP 客户端模型"),
        (Some(AcpModelSource::CliLocal), "ACP 原生模型"),
        (None, "ACP 来源未知"),
    ] {
        tab.session.acp_model_source = source;
        assert_eq!(view::workbench_tab_title(i18n, &state, &tab), format!("{label} · 复查"));
    }

    tab.session.target = update::native_codex_target();
    assert_eq!(view::workbench_tab_title(i18n, &state, &tab), "原生 TUI · 复查");
    assert_eq!(view::session_mode(&tab), Some(("原生 TUI", Some(view::SessionModeIcon::Tui))),);

    tab.session.target = CliWorkbenchTarget::NativeCli {
        app_id: vw_api_types::cli_workbench::SHIJU_CLI_APP_ID.into(),
    };
    assert_eq!(view::session_mode(&tab), Some(("原生 CLI", Some(view::SessionModeIcon::Cli))),);
    assert_eq!(view::workbench_tab_title(i18n, &state, &tab), "原生 CLI · 复查");

    tab.name = None;
    assert_eq!(view::workbench_tab_title(i18n, &state, &tab), "原生 CLI · 识矩 CLI");
    let en = crate::app::i18n::I18n::new(config_ui::DesktopLocale::English);
    assert_eq!(view::workbench_tab_title(en, &state, &tab), "Native CLI · ShiJu CLI");
    let zh_tw = crate::app::i18n::I18n::new(config_ui::DesktopLocale::TraditionalChinese);
    assert_eq!(view::workbench_tab_title(zh_tw, &state, &tab), "原生 CLI · 識矩 CLI");
    assert_eq!(view::tab_label(&state, &tab), "ShiJu CLI");

    tab.name = Some("复查".into());
    tab.session.target = CliWorkbenchTarget::Shell;
    assert_eq!(view::workbench_tab_title(i18n, &state, &tab), "复查");
}

fn project(id: &str, sessions: Vec<CliWorkbenchSession>) -> Project {
    let mut project = Project::new(id.into(), format!("/projects/{id}"));
    project.merge_sessions(sessions);
    project
}

fn key(project: &str, session: &str) -> SessionKey {
    SessionKey { project: project.into(), session: session.into() }
}

#[test]
fn workbench_session_poll_only_invalidates_changed_snapshots() {
    use vw_api_types::cli_workbench::{CliWorkbenchProject, CliWorkbenchProjects};

    let mut state = Workbench::default();
    let mut snapshot = CliWorkbenchProjects {
        projects: vec![CliWorkbenchProject {
            id: "a".into(),
            name: "A".into(),
            directory: "/projects/a".into(),
            sessions: vec![session("a", "agent", Process::Ready)],
        }],
        preferred_project: Some("a".into()),
        terminal_available: true,
    };
    let response = Event::Response(
        window::Id::unique(),
        state.scope_generation,
        Action::SessionsLoaded(state.epoch, state.projects_epoch, Ok(snapshot.clone())),
    );
    assert!(is_poll_event(&response));
    assert!(update::apply_projects(&mut state, snapshot.clone(), true));
    assert!(!update::apply_projects(&mut state, snapshot.clone(), true));
    snapshot.projects[0].sessions[0].state = Process::Running;
    assert!(update::apply_projects(&mut state, snapshot.clone(), true));
    snapshot.projects[0].sessions.clear();
    assert!(update::apply_projects(&mut state, snapshot.clone(), true));
    assert!(!update::apply_projects(&mut state, snapshot.clone(), true));
    snapshot.projects.clear();
    assert!(update::apply_projects(&mut state, snapshot, true));
}

#[test]
fn workbench_empty_terminal_poll_keeps_the_last_frame_after_connecting() {
    use desktop_terminal::attached::AttachedTerminal;
    use vw_api_types::cli_workbench::CliWorkbenchTerminalOutput;

    let mut state = Workbench::default();
    state.selected = Some("a".into());
    state.terminal_available = true;
    let mut current = project("a", vec![native_recovery_session()]);
    current.select("native");
    let view = AttachedTerminal::new("/projects/a".into(), &iced::Theme::Dark, true);
    let widget = view.widget_id();
    current.tabs.get_mut("native").unwrap().terminal.view = Some(view);
    state.projects.insert("a".into(), current);
    let mut output = Ok(CliWorkbenchTerminalOutput {
        bytes: vec![],
        start: 0,
        next: 0,
        truncated: false,
        finished: false,
    });
    let terminal = &state.projects["a"].tabs["native"].terminal;
    assert!(terminal.output_changes_view(&widget, 0, &output));
    let _ = terminal::output(
        &mut state,
        window::Id::unique(),
        key("a", "native"),
        widget.clone(),
        0,
        output.clone(),
        true,
    );
    let terminal = &state.projects["a"].tabs["native"].terminal;
    assert!(!terminal.output_changes_view(&widget, 0, &output));
    output.as_mut().unwrap().finished = true;
    assert!(terminal.output_changes_view(&widget, 0, &output));
}

#[test]
fn transient_session_refresh_preserves_attached_terminal_but_auth_failure_blocks_it() {
    use desktop_terminal::attached::AttachedTerminal;
    use vw_api_types::cli_workbench::CliWorkbenchErrorCode as Code;

    let mut state = Workbench::default();
    let mut native = session("a", "agy", Process::Running);
    native.target = CliWorkbenchTarget::NativeCli { app_id: "agy".into() };
    native.capabilities.terminal = true;
    let mut current = project("a", vec![native]);
    current.tabs.get_mut("agy").unwrap().terminal.view =
        Some(AttachedTerminal::new("/projects/a".into(), &iced::Theme::Dark, true));
    state.projects.insert("a".into(), current);
    let window = window::Id::unique();
    for code in [Code::TimedOut, Code::Disconnected, Code::Unauthorized] {
        let action = Action::SessionsLoaded(state.epoch, state.projects_epoch, Err(code));
        let _ = update::update_window(&mut state, window, action, false);
        assert_eq!(state.projects["a"].disconnected, code == Code::Unauthorized);
    }
}

#[test]
fn listed_exited_terminal_reopens_in_place_without_rediscovery() {
    let mut state = Workbench::default();
    state.selected = Some("a".into());
    state.terminal_available = true;
    state.legacy_native_catalog = true;
    let mut old = native_recovery_session();
    let mut current = project("a", vec![old.clone()]);
    let view = current.tabs["native"].view_id;
    assert!(!update::can_reopen(&state, &current, &current.tabs["native"]));
    old.state = Process::Exited;
    current.merge_sessions(vec![old.clone()]);
    assert!(update::can_reopen(&state, &current, &current.tabs["native"]));
    state.projects.insert("a".into(), current);
    let mut new = native_recovery_session();
    new.id = "replacement".into();
    let action = Action::Reopened(key("a", "native"), new.target.clone(), false, Ok(new.clone()));
    let _ = update::update_window(&mut state, window::Id::unique(), action, true);
    let current = state.projects.get_mut("a").unwrap();
    state.workspace.merge_sessions("a", current, vec![old, new]);
    assert!(!current.tabs.contains_key("native"));
    assert_eq!(current.tabs["replacement"].view_id, view);
}

#[test]
fn manual_terminal_reconnect_skips_backoff_and_keeps_attachment() {
    use desktop_terminal::attached::AttachedTerminal;
    use vw_api_types::cli_workbench::{CliWorkbenchErrorCode, CliWorkbenchTerminalOutput};

    let mut state = Workbench::default();
    state.selected = Some("a".into());
    state.terminal_available = true;
    let mut current = project("a", vec![native_recovery_session()]);
    current.select("native");
    let view = AttachedTerminal::new("/projects/a".into(), &iced::Theme::Dark, true);
    let widget = view.widget_id();
    current.tabs.get_mut("native").unwrap().terminal.view = Some(view);
    state.projects.insert("a".into(), current);
    let window = window::Id::unique();
    let key = key("a", "native");
    let _ = terminal::output(
        &mut state,
        window,
        key.clone(),
        widget.clone(),
        0,
        Err(CliWorkbenchError { code: CliWorkbenchErrorCode::TimedOut, message: String::new() }),
        true,
    );
    assert!(state.projects["a"].tabs["native"].terminal.waiting_to_retry());
    let task =
        update::update_window(&mut state, window, Action::ReconnectTerminal(key.clone()), true);
    assert!(task.units() > 0);
    assert!(!state.projects["a"].tabs["native"].terminal.waiting_to_retry());
    let _ = terminal::output(
        &mut state,
        window,
        key,
        widget,
        0,
        Ok(CliWorkbenchTerminalOutput {
            bytes: vec![b'x'],
            start: 0,
            next: 1,
            truncated: false,
            finished: false,
        }),
        true,
    );
    let terminal = &state.projects["a"].tabs["native"].terminal;
    assert_eq!(terminal.error, None);
    assert!(terminal.has_live_output());
}

#[test]
fn transient_terminal_write_error_and_session_heal_preserve_live_view_and_connection() {
    use desktop_terminal::attached::AttachedTerminal;
    use vw_api_types::cli_workbench::{CliWorkbenchErrorCode, CliWorkbenchTerminalOutput};

    let mut state = Workbench::default();
    state.selected = Some("a".into());
    state.terminal_available = true;
    let live = native_recovery_session();
    let mut current = project("a", vec![live.clone()]);
    current.select("native");
    let view = AttachedTerminal::new("/projects/a".into(), &iced::Theme::Dark, true);
    let widget = view.widget_id();
    current.tabs.get_mut("native").unwrap().terminal.view = Some(view);
    state.projects.insert("a".into(), current);
    let window = window::Id::unique();
    let key = key("a", "native");

    let _ = terminal::output(
        &mut state,
        window,
        key.clone(),
        widget.clone(),
        0,
        Ok(CliWorkbenchTerminalOutput {
            bytes: vec![b'>'],
            start: 0,
            next: 1,
            truncated: false,
            finished: false,
        }),
        true,
    );
    assert!(state.projects["a"].tabs["native"].terminal.has_live_output());

    // A transient write failure while connected must not tear down connection or freeze input.
    let _ = terminal::written(
        &mut state,
        window,
        key,
        widget.clone(),
        Err(CliWorkbenchError { code: CliWorkbenchErrorCode::TimedOut, message: String::new() }),
        true,
    );
    let terminal = &state.projects["a"].tabs["native"].terminal;
    assert!(terminal.has_live_output());
    assert_eq!(terminal.error, Some("终端连接已断开"));

    // When a non-missing session temporarily reports Disconnected and heals back to Running,
    // the existing AttachedTerminal view and cursor are preserved.
    let proj = state.projects.get_mut("a").unwrap();
    proj.merge_sessions(vec![CliWorkbenchSession { state: Process::Disconnected, ..live.clone() }]);
    assert_eq!(proj.tabs["native"].session.state, Process::Disconnected);
    proj.merge_sessions(vec![live]);
    let tab = &proj.tabs["native"];
    assert_eq!(tab.session.state, Process::Running);
    assert_eq!(tab.terminal.error, None);
    assert_eq!(tab.terminal.view.as_ref().map(AttachedTerminal::cursor), Some(1));
    assert_eq!(tab.terminal.view.as_ref().map(AttachedTerminal::widget_id), Some(widget));
}

#[test]
fn cli_workbench_sidebar_defaults_to_twenty_percent_and_clamps_to_ten() {
    use iced::widget::pane_grid::{Node, ResizeEvent};

    let mut sidebar = SidebarLayout::default();
    let Node::Split { id, ratio, .. } = sidebar.workspace.layout() else {
        panic!("expected a sidebar divider");
    };
    let (split, default) = (*id, *ratio);
    assert_eq!(default, 0.20);

    sidebar.resize_width(ResizeEvent { split, ratio: 0.0 });

    let Node::Split { ratio, .. } = sidebar.workspace.layout() else {
        panic!("expected a sidebar divider after resizing");
    };
    assert_eq!(*ratio, 0.10);
}

#[test]
fn cli_workbench_restores_sidebar_preference_and_keeps_resized_width() {
    use iced::widget::pane_grid::{Node, ResizeEvent};

    let mut workbench = Workbench::default();
    assert!(!workbench.sidebar_layout.collapsed());
    let Node::Split { id, .. } = workbench.sidebar_layout.workspace.layout() else {
        panic!("expected a project divider");
    };
    let split = *id;
    workbench.sidebar_layout.resize_width(ResizeEvent { split, ratio: 0.25 });

    workbench.restore_sidebar_preference(&serde_json::json!({
        "workbench_sidebar_collapsed": true
    }));
    assert!(workbench.sidebar_layout.collapsed());
    workbench.restore_sidebar_preference(&serde_json::json!({}));
    assert!(workbench.sidebar_layout.collapsed());

    workbench.restore_sidebar_preference(&serde_json::json!({
        "workbench_sidebar_collapsed": false
    }));
    assert!(!workbench.sidebar_layout.collapsed());
    let Node::Split { ratio, .. } = workbench.sidebar_layout.workspace.layout() else {
        panic!("expected the restored project divider");
    };
    assert_eq!(*ratio, 0.25);
}

#[test]
fn cli_workbench_sidebar_shows_new_and_untracked_agents() {
    use view::AgentStatus;
    use vw_api_types::cli_workbench::CliWorkbenchAgentActivity;

    let project = project("a", Vec::new());
    let mut tab = Tab::new(session("a", "agent", Process::Ready));
    assert_eq!(AgentStatus::for_tab(&project, &tab), Some(AgentStatus::Ready));

    tab.session.target = CliWorkbenchTarget::NativeCli { app_id: "codex".into() };
    tab.session.state = Process::Running;
    assert_eq!(AgentStatus::for_tab(&project, &tab), Some(AgentStatus::Running));

    tab.session.agent_activity = Some(CliWorkbenchAgentActivity::NeedsInput);
    assert_eq!(AgentStatus::for_tab(&project, &tab), Some(AgentStatus::NeedsInput));

    tab.session.agent_activity = Some(CliWorkbenchAgentActivity::Idle);
    assert_eq!(AgentStatus::for_tab(&project, &tab), Some(AgentStatus::Idle));

    tab.session.target = CliWorkbenchTarget::Shell;
    assert_eq!(AgentStatus::for_tab(&project, &tab), None);
}

#[test]
fn cli_workbench_sidebar_activity_follows_gateway_snapshots() {
    use update::Action;
    use view::AgentStatus as Status;
    use vw_api_types::cli_workbench::{
        CliWorkbenchAgentActivity as Activity, CliWorkbenchProject, CliWorkbenchProjects,
    };

    let native = |project: &str, app: &str, activity| {
        let mut live = session(project, app, Process::Running);
        live.target = CliWorkbenchTarget::NativeCli { app_id: app.into() };
        live.capabilities.terminal = true;
        live.capabilities.delivery = CliWorkbenchDeliveryCapability::Draft;
        live.agent_activity = activity;
        live
    };
    let mut shell = session("a", "shell", Process::Running);
    shell.target = CliWorkbenchTarget::Shell;
    shell.capabilities.terminal = true;
    let mut sessions = vec![
        shell,
        native("a", "opencode", Some(Activity::Idle)),
        native("a", "claude", Some(Activity::NeedsInput)),
        native("a", "codex", Some(Activity::Working)),
        native("a", "mcode", None),
        session("a", "acp", Process::Running),
    ];
    let snapshot = |selected: &str, sessions| CliWorkbenchProjects {
        preferred_project: Some(selected.into()),
        terminal_available: true,
        projects: vec![
            CliWorkbenchProject {
                id: "a".into(),
                name: "A".into(),
                directory: "/projects/a".into(),
                sessions,
            },
            CliWorkbenchProject {
                id: "b".into(),
                name: "B".into(),
                directory: "/projects/b".into(),
                sessions: vec![native("b", "codex", Some(Activity::Idle))],
            },
        ],
    };
    let mut state = Workbench::default();
    let window = window::Id::unique();
    let refresh = |state: &mut Workbench, result| {
        let action = Action::SessionsLoaded(state.epoch, state.projects_epoch, result);
        let _ = update::update_window(state, window, action, false);
    };
    let status = |state: &Workbench, project: &str, id: &str| {
        let project = &state.projects[project];
        Status::for_tab(project, &project.tabs[id])
    };
    state.group_agents_by_project = false;
    refresh(&mut state, Ok(snapshot("a", sessions.clone())));
    state.projects.get_mut("a").unwrap().select("shell");
    let view_id = state.projects["a"].tabs["codex"].view_id;
    let order = |state: &Workbench| {
        view::sidebar_agents(state)
            .into_iter()
            .map(|(status, project, _, tab)| (format!("{project}/{}", tab.session.id), status))
            .collect::<Vec<_>>()
    };
    assert_eq!(
        order(&state),
        vec![
            ("a/claude".into(), Status::NeedsInput),
            ("a/acp".into(), Status::Working),
            ("a/codex".into(), Status::Working),
            ("a/opencode".into(), Status::Idle),
            ("b/codex".into(), Status::Idle),
            ("a/mcode".into(), Status::Running),
        ]
    );
    assert!(!Status::NeedsInput.show_attention_dot(false));
    let flat_sections = view::sidebar_status_sections(&state)
        .into_iter()
        .map(|section| {
            let ids = section
                .items
                .into_iter()
                .map(|(project, _, tab)| format!("{project}/{}", tab.session.id))
                .collect::<Vec<_>>();
            (section.status, ids)
        })
        .collect::<Vec<_>>();
    assert_eq!(
        flat_sections,
        vec![
            (Status::NeedsInput, vec!["a/claude".into()]),
            (Status::Working, vec!["a/acp".into(), "a/codex".into()]),
            (Status::Idle, vec!["a/opencode".into(), "b/codex".into()]),
            (Status::Running, vec!["a/mcode".into()]),
        ]
    );
    let grouped_sections = view::sidebar_project_groups(&state)
        .into_iter()
        .map(|group| {
            let sections = group
                .sections
                .into_iter()
                .map(|section| {
                    let ids = section
                        .items
                        .into_iter()
                        .map(|(_, _, tab)| tab.session.id.clone())
                        .collect::<Vec<_>>();
                    (section.status, ids)
                })
                .collect::<Vec<_>>();
            (group.project_id.clone(), sections)
        })
        .collect::<Vec<_>>();
    assert_eq!(
        grouped_sections,
        vec![
            (
                "a".into(),
                vec![
                    (Status::NeedsInput, vec!["claude".into()]),
                    (Status::Working, vec!["acp".into(), "codex".into()]),
                    (Status::Idle, vec!["opencode".into()]),
                    (Status::Running, vec!["mcode".into()]),
                ],
            ),
            ("b".into(), vec![(Status::Idle, vec!["codex".into()])]),
        ]
    );
    state.group_agents_by_project = true;
    for (activity, expected, process, acp, dot) in [
        (Activity::Working, Status::Working, Process::Running, Status::Working, false),
        (
            Activity::NeedsInput,
            Status::NeedsInput,
            Process::WaitingForApproval,
            Status::NeedsInput,
            true,
        ),
        (Activity::Idle, Status::Idle, Process::Ready, Status::Ready, false),
    ] {
        sessions[2].agent_activity = None;
        sessions[3].agent_activity = Some(activity);
        sessions[5].state = process;
        refresh(&mut state, Ok(snapshot("b", sessions.clone())));
        assert_eq!(state.selected.as_deref(), Some("b"));
        assert_eq!(state.projects["a"].active_tab().unwrap().session.id, "shell");
        assert_eq!(status(&state, "b", "codex"), Some(Status::Idle));
        assert_eq!(order(&state).last().unwrap().0, "b/codex");
        for (id, group) in [("codex", expected), ("acp", acp)] {
            let actual = status(&state, "a", id).unwrap();
            assert_eq!(actual, group);
            assert_eq!(actual.show_attention_dot(state.group_agents_by_project), dot);
        }
        assert_eq!(state.has_working_agent(), expected == Status::Working);
    }

    refresh(&mut state, Err(vw_api_types::cli_workbench::CliWorkbenchErrorCode::Disconnected));
    assert_eq!(status(&state, "a", "codex"), Some(Status::Disconnected));
    sessions[3].agent_activity = Some(Activity::Working);
    let mut missing = sessions.clone();
    missing.retain(|session| session.id != "codex");
    refresh(&mut state, Ok(snapshot("a", missing)));
    assert!(state.projects["a"].tabs["codex"].missing);
    refresh(&mut state, Ok(snapshot("a", sessions.clone())));
    let project = &state.projects["a"];
    assert_eq!(project.tabs["codex"].view_id, view_id);
    assert!(!project.tabs["codex"].missing);
    assert_eq!(status(&state, "a", "codex"), Some(Status::Working));
    assert_eq!(order(&state)[0], ("a/codex".into(), Status::Working));

    let project = state.projects.get_mut("a").unwrap();
    project.tabs.get_mut("acp").unwrap().hidden = true;
    assert!(project.tabs.get_mut("codex").unwrap().begin_stop());
    refresh(&mut state, Ok(snapshot("a", sessions.clone())));
    assert_eq!(status(&state, "a", "acp"), None);
    assert_eq!(status(&state, "a", "codex"), Some(Status::Stopping));
    let stale = Action::SessionsLoaded(
        state.epoch,
        state.projects_epoch,
        Ok(snapshot("b", sessions.clone())),
    );
    let exited = CliWorkbenchSession { state: Process::Exited, ..sessions[3].clone() };
    let stopped = Action::Stopped(key("a", "codex"), Ok(exited));
    let _ = update::update_window(&mut state, window, stopped, false);
    let _ = update::update_window(&mut state, window, stale, false);
    assert_eq!(state.selected.as_deref(), Some("a"));
    assert_eq!(state.projects["a"].tabs["codex"].session.state, Process::Exited);
    assert_eq!(status(&state, "a", "codex"), None);
    assert!(!state.has_working_agent());
}

#[test]
fn cli_workbench_sidebar_hides_confirmed_exits_and_preserves_the_tab_and_history() {
    use view::AgentStatus;

    let mut agent = session("a", "agent", Process::Running);
    agent.recent_request_ids.push("req".into());
    let mut project = project("a", vec![agent.clone()]);
    project.select("agent");
    let tab = project.tabs.get_mut("agent").unwrap();
    let view_id = tab.view_id;
    tab.turns[0].snapshot = Some(message("agent", 1, "completed output"));

    project.disconnected = true;
    assert_eq!(
        AgentStatus::for_tab(&project, &project.tabs["agent"]),
        Some(AgentStatus::Disconnected),
    );
    project.disconnected = false;
    assert_eq!(AgentStatus::for_tab(&project, &project.tabs["agent"]), Some(AgentStatus::Working));

    project.merge_sessions(vec![CliWorkbenchSession { state: Process::Exited, ..agent.clone() }]);
    assert_eq!(AgentStatus::for_tab(&project, &project.tabs["agent"]), None);
    project.disconnected = true;
    assert_eq!(AgentStatus::for_tab(&project, &project.tabs["agent"]), None);
    project.disconnected = false;
    project.merge_sessions(vec![CliWorkbenchSession { state: Process::Disconnected, ..agent }]);
    assert_eq!(AgentStatus::for_tab(&project, &project.tabs["agent"]), None);
    project.merge_sessions(Vec::new());

    let tab = project.active_tab().unwrap();
    assert_eq!(AgentStatus::for_tab(&project, tab), None);
    assert_eq!(tab.view_id, view_id);
    assert_eq!(tab.session.state, Process::Exited);
    assert_eq!(tab.turns[0].snapshot.as_ref().unwrap().output, "completed output");
}

fn message(target: &str, revision: u64, output: &str) -> CliWorkbenchMessage {
    CliWorkbenchMessage {
        id: CliWorkbenchMessageId {
            request_id: "req".into(),
            sender_user_id: "user".into(),
            target_session_id: target.into(),
        },
        turn_id: "turn".into(),
        state: CliWorkbenchMessageState::Completed,
        manual_submission: false,
        revision,
        approval_request_id: None,
        approval_history: Vec::new(),
        assistant_message_id: None,
        output: output.into(),
        transcript: None,
        output_truncated: false,
        error: None,
    }
}

#[test]
fn cli_workbench_window_from_catalog_accepts_acp_profiles_across_apps() {
    let agents: Vec<update::Agent> = serde_json::from_value(serde_json::json!([
        {"key": "main"},
        {"key": "work-codex", "runtime": {"kind": "acp", "backend": "codex"}},
        {"key": "work-claude", "runtime": {"kind": "acp", "backend": "claude"}}
    ]))
    .unwrap();

    let matching_backends = |filter: Option<&str>| {
        agents.iter().filter_map(|agent| agent.matching_backend(filter)).collect::<Vec<_>>()
    };
    assert_eq!(matching_backends(None), ["codex", "claude"]);
    assert_eq!(matching_backends(Some("codex")), ["codex"]);
}

#[test]
fn cli_workbench_window_applies_newer_updates_to_a_background_tab() {
    let mut workbench = Workbench::default();
    workbench.projects.insert(
        "a".into(),
        project(
            "a",
            vec![session("a", "front", Process::Ready), session("a", "other", Process::Running)],
        ),
    );
    let visible = key("a", "front");
    let other = key("a", "other");
    assert!(workbench.locate(&visible));

    workbench.tab_mut(&other).unwrap().turns.push(Turn {
        request: "req".into(),
        prompt: Some("hello".into()),
        snapshot: None,
        error: None,
        recover: true,
        submitting: None,
        subscribing: false,
    });
    assert!(workbench.apply_turn(&other, "req", Ok(message("other", 3, "new result")), false));
    assert!(!workbench.apply_turn(&other, "req", Ok(message("other", 2, "old result")), false));
    assert!(!workbench.apply_turn(&other, "req", Ok(message("front", 4, "wrong target")), false));

    let project = &workbench.projects["a"];
    assert_eq!(project.active_tab().map(|tab| tab.session.id.as_str()), Some("front"));
    assert!(project.tabs["front"].turns.is_empty());
    assert_eq!(project.tabs["other"].turns[0].snapshot.as_ref().unwrap().output, "new result",);
}

#[test]
fn cli_workbench_window_discovers_cli_turns_without_duplicating_them() {
    let mut target = session("a", "other", Process::Ready);
    target.recent_request_ids = vec!["req".into()];
    let mut workbench = Workbench::default();
    workbench.projects.insert("a".into(), project("a", vec![target.clone()]));
    let other = key("a", "other");
    let first = &workbench.tab_mut(&other).unwrap().turns[0];
    assert!(first.recover);
    assert!(first.prompt.is_none());
    workbench.apply_turn(&other, "req", Ok(message("other", 3, "external result")), false);

    target.recent_request_ids.push("next".into());
    let project = workbench.projects.get_mut("a").unwrap();
    project.merge_sessions(vec![target]);
    let turns = &project.tabs["other"].turns;
    assert_eq!(turns.len(), 2);
    assert_eq!(turns[0].snapshot.as_ref().unwrap().output, "external result");
    assert!(!turns[0].recover);
    assert_eq!(turns[1].request, "next");
    assert!(turns[1].recover);
}

#[tokio::test]
async fn cli_workbench_acp_applies_live_updates_without_a_refresh_tick() {
    use iced::futures::StreamExt;
    use serde_json::json;

    let mut accepted = message("agent", 1, "");
    accepted.state = CliWorkbenchMessageState::Accepted;
    let mut partial = message("agent", 2, "partial");
    partial.state = CliWorkbenchMessageState::Submitted;
    let completed = message("agent", 3, "partial and complete");
    let mut ready = session("a", "agent", Process::Ready);
    ready.recent_request_ids.push("req".into());
    let (client, server) = workbench_recovery_desktop_gateway(vec![
        ("200 OK", json!(partial)),
        ("200 OK", json!(completed)),
        (
            "200 OK",
            json!({
                "projects": [{"id": "a", "name": "A", "directory": "/projects/a", "sessions": [ready]}],
                "preferred_project": null,
                "terminal_available": false,
            }),
        ),
    ]);

    let mut app = App::new().0;
    let main = window::Id::unique();
    app.register_window_ids(main, None);
    let state = &mut app.cli_workbench;
    update::bind_scope(state);
    state.client = Some(client);
    let mut agent = session("a", "agent", Process::Running);
    agent.recent_request_ids.push("req".into());
    state.projects.insert("a".into(), project("a", vec![agent]));
    let key = key("a", "agent");
    state.tab_mut(&key).unwrap().turns[0].submitting = Some(main);
    let generation = state.scope_generation;
    let mut task = app.update(update::response(
        main,
        generation,
        Action::Sent(key.clone(), "req".into(), Ok(accepted)),
    ));

    for (revision, output, subscribing) in
        [(2, "partial", true), (3, "partial and complete", false)]
    {
        let mut actions = iced_runtime::task::into_stream(task).expect("ACP subscription request");
        task = Task::none();
        while let Some(action) = actions.next().await {
            if let iced_runtime::Action::Output(message) = action {
                task = app.update(message);
            }
        }
        let turn = &app.cli_workbench.tab_mut(&key).unwrap().turns[0];
        let snapshot = turn.snapshot.as_ref().unwrap();
        assert_eq!(snapshot.revision, revision);
        assert_eq!(snapshot.output, output);
        assert_eq!(turn.subscribing, subscribing);
    }

    let mut actions = iced_runtime::task::into_stream(task).expect("agent status refresh");
    while let Some(action) = actions.next().await {
        if let iced_runtime::Action::Output(message) = action {
            let _ = app.update(message);
        }
    }
    assert_eq!(app.cli_workbench.tab_mut(&key).unwrap().session.state, Process::Ready);

    let requests = server.join().unwrap();
    assert_eq!(requests.len(), 3);
    for (index, (request, _)) in requests[..2].iter().enumerate() {
        assert_eq!(
            request,
            &format!(
                "GET /v1/projects/a/cli-workbench/sessions/agent/messages/req/events?after_revision={} HTTP/1.1\r\n",
                index + 1,
            )
        );
    }
    assert_eq!(requests[2].0, "GET /v1/cli-workbench/projects HTTP/1.1\r\n");
}

#[test]
fn cli_workbench_window_pending_navigation_switches_project_and_reopens_tab() {
    let mut workbench = Workbench::default();
    for (project_id, status) in [("a", Process::Ready), ("b", Process::WaitingForApproval)] {
        workbench.projects.insert(
            project_id.into(),
            project(project_id, vec![session(project_id, "matching-id", status)]),
        );
    }
    assert!(workbench.locate(&key("a", "matching-id")));
    workbench.projects.get_mut("b").unwrap().hide("matching-id");

    assert!(workbench.locate(&key("b", "matching-id")));
    assert_eq!(workbench.selected.as_deref(), Some("b"));
    let target = &workbench.projects["b"];
    assert!(!target.tabs["matching-id"].hidden);
    assert_eq!(target.active_tab().map(|tab| tab.session.id.as_str()), Some("matching-id"));
    assert_eq!(workbench.projects["a"].tabs["matching-id"].session.state, Process::Ready);
}

#[test]
fn cli_workbench_window_stop_is_independent_of_hiding_the_tab() {
    let mut project = project("a", vec![session("a", "session", Process::Ready)]);
    project.hide("session");
    let tab = project.tabs.get_mut("session").unwrap();
    assert!(tab.hidden);
    assert!(tab.can_send());
    assert_eq!(tab.session.state, Process::Ready);

    assert!(tab.begin_stop());
    assert!(!tab.begin_stop());
    assert!(!tab.can_send());

    tab.finish_stop(Ok(session("a", "session", Process::Exited)));
    assert_eq!(tab.session.state, Process::Exited);
    assert!(tab.hidden);
    assert!(!tab.stopping);
    assert!(!tab.begin_stop());
}

#[test]
fn cli_workbench_window_routes_terminal_drafts_only_to_native_cli() {
    let mut native = session("a", "native", Process::Running);
    native.target = CliWorkbenchTarget::NativeCli { app_id: "codex".into() };
    native.capabilities.terminal = true;
    native.capabilities.delivery = CliWorkbenchDeliveryCapability::Draft;
    let mut shell = native.clone();
    shell.id = "shell".into();
    shell.target = CliWorkbenchTarget::Shell;
    shell.capabilities.delivery = CliWorkbenchDeliveryCapability::Unavailable;
    let mut workbench = Workbench::default();
    workbench.projects.insert("a".into(), project("a", vec![native, shell]));
    let key = key("a", "native");
    let tab = workbench.tab_mut(&key).unwrap();
    assert!(tab.can_send());
    let mut snapshot = message("native", 1, "");
    snapshot.manual_submission = true;
    snapshot.state = CliWorkbenchMessageState::PendingSubmission;
    tab.turns.push(Turn {
        request: "req".into(),
        prompt: Some("review changes".into()),
        snapshot: Some(snapshot.clone()),
        error: None,
        recover: true,
        submitting: None,
        subscribing: false,
    });
    assert!(tab.can_send());
    snapshot.revision += 1;
    snapshot.state = CliWorkbenchMessageState::Submitted;
    workbench.apply_turn(&key, "req", Ok(snapshot), false);
    assert!(!workbench.tab_mut(&key).unwrap().turns[0].recover);
    assert!(!workbench.projects["a"].tabs["shell"].can_send());
}

#[test]
fn cli_workbench_catalog_uses_one_main_tab_and_preserves_sessions_when_closed() {
    use crate::app::{Screen, message::ViewMessage};

    let mut app = App::new().0;
    let main = window::Id::unique();
    app.register_window_ids(main, None);
    let open = Message::CliWorkbench(Box::new(Event::Open { backend: None, native_app: None }));
    let _ = app.update(open.clone());
    let _ = app.update(open.clone());

    let tab_id = app.navigation_tabs.active_tab_id.clone().unwrap();
    assert_eq!(tab_id, update::TAB_ID);
    assert_eq!(app.navigation_tabs.screen, Screen::CliWorkbench);
    assert_eq!(app.navigation_tabs.open_tabs.iter().filter(|tab| tab.id == tab_id).count(), 1);

    let target = key("a", "session");
    app.cli_workbench
        .projects
        .insert("a".into(), project("a", vec![session("a", "session", Process::Running)]));
    app.cli_workbench.tab_mut(&target).unwrap().name = Some("Build".into());

    let _ = app.update(Message::View(Box::new(ViewMessage::TabClosed(tab_id.clone()))));
    assert_ne!(app.navigation_tabs.screen, Screen::CliWorkbench);
    assert_eq!(app.main_window_id, Some(main));
    assert!(!app.shutdown_requested);

    let _ = app.update(open);
    let session = app.cli_workbench.tab_mut(&target).unwrap();
    assert_eq!(session.name.as_deref(), Some("Build"));
    assert_eq!(session.session.state, Process::Running);
}

#[test]
fn terminal_dock_opens_its_selected_project_in_the_workbench() {
    use crate::app::config::desktop_test_gateway::{set_gateway_port, temp_home};
    use crate::app::{Screen, project_switcher::Destination, workbench_projects};

    let (_lock, home, _environment) = temp_home();
    set_gateway_port(1);
    let chat = tempfile::tempdir_in(home.path()).unwrap();
    let dock = tempfile::tempdir_in(home.path()).unwrap();
    let chat_path = chat.path().to_str().unwrap();
    let dock_path = dock.path().to_str().unwrap();
    let (mut app, _) = App::new();
    app.register_window_ids(window::Id::unique(), None);
    let _ = app.open_project(chat_path.to_owned());
    assert!(app.select_terminal_project(dock_path.to_owned()));
    app.terminal.set_visible(true);

    let _ = app.update(Message::WorkbenchProjects(Box::new(workbench_projects::Event::SwitchSurface(
        Screen::Project,
        Destination::WorkbenchFromDock,
    ))));

    assert_eq!(app.navigation_tabs.screen, Screen::CliWorkbench);
    assert_eq!(app.cli_workbench.preferred_directory.as_deref(), Some(dock_path));
    assert_eq!(app.navigation_tabs.project_path.as_deref(), Some(chat_path));
}

#[test]
fn cli_workbench_keeps_late_shell_launch_in_its_original_group() {
    use crate::app::Screen;
    use vw_api_types::cli_workbench::{CliWorkbenchProject, CliWorkbenchProjects};

    let mut app = App::new().0;
    let main = window::Id::unique();
    app.register_window_ids(main, None);
    let open = Event::Open { backend: None, native_app: None };
    let _ = app.update(Surface::Workbench.message(open));
    assert_eq!(app.navigation_tabs.screen, Screen::CliWorkbench);

    let codex = CliWorkbenchTarget::NativeCli { app_id: "codex".into() };
    let mut first = session("a", "codex", Process::Running);
    first.target = codex;
    let mut second = session("a", "shell", Process::Running);
    second.target = CliWorkbenchTarget::Shell;
    update::apply_projects(
        &mut app.cli_workbench,
        CliWorkbenchProjects {
            preferred_project: Some("a".into()),
            terminal_available: true,
            projects: vec![CliWorkbenchProject {
                id: "a".into(),
                name: "A".into(),
                directory: "/projects/a".into(),
                sessions: vec![first, second],
            }],
        },
        true,
    );
    let project = app.cli_workbench.projects.get_mut("a").unwrap();
    assert_eq!(project.tabs.len(), 2);
    project.select("shell");
    let layout = project.active_layout;
    let action = |action| Surface::Workbench.message(Event::Window(main, action));
    assert_eq!(project.active_tab().unwrap().session.id, "shell");

    let _ = app.update(action(update::Action::NewLayout("a".into())));
    let project = &app.cli_workbench.projects["a"];
    assert_ne!(project.active_layout, layout);
    assert!(project.active_tab().is_none());
    assert!(app.cli_workbench.starting);
    let (new_layout, pane) = (project.active_layout, project.panes.focused);
    let generation = app.cli_workbench.scope_generation;

    let _ = app.update(action(update::Action::NewLayout("a".into())));
    let mut shell = session("a", "new-shell", Process::Running);
    shell.target = CliWorkbenchTarget::Shell;
    shell.capabilities.terminal = true;
    let _ = app.update(Surface::Workbench.message(Event::Response(
        main,
        generation,
        update::Action::Started(
            "a".into(),
            new_layout,
            CliWorkbenchTarget::Shell,
            pane,
            None,
            false,
            Ok(shell),
        ),
    )));
    let project = &app.cli_workbench.projects["a"];
    assert_eq!(project.layout_with_tab(project.tabs["new-shell"].view_id), Some(new_layout));
    assert!(project.panes.is_empty());
    assert!(app.cli_workbench.starting);
}

fn ssh_session(id: &str, surface: Option<SshSessionSurface>) -> CliWorkbenchSession {
    let mut session = session("a", id, Process::Running);
    session.target = CliWorkbenchTarget::Ssh { connection_id: "host".into() };
    session.ssh_surface = surface;
    session.capabilities.terminal = true;
    session.capabilities.delivery = CliWorkbenchDeliveryCapability::Unavailable;
    session
}

#[test]
fn workbench_recovery_project_terminal_preserves_ssh_surface_routing() {
    use vw_api_types::cli_workbench::{CliWorkbenchProject, CliWorkbenchProjects};

    let snapshot = CliWorkbenchProjects {
        preferred_project: Some("a".into()),
        terminal_available: false,
        projects: vec![CliWorkbenchProject {
            id: "a".into(),
            name: "A".into(),
            directory: "/projects/a".into(),
            sessions: vec![
                ssh_session("regular", Some(SshSessionSurface::Terminal)),
                ssh_session("workbench", Some(SshSessionSurface::Workbench)),
                ssh_session("unassigned", None),
            ],
        }],
    };

    for (mut state, expected) in
        [(Workbench::terminal_ssh(), vec!["regular"]), (Workbench::default(), vec!["workbench"])]
    {
        update::apply_projects(&mut state, snapshot.clone(), true);
        let tabs: Vec<_> = state.projects["a"].tabs.keys().map(String::as_str).collect();
        assert_eq!(tabs, expected);
    }
}

#[test]
fn workbench_recovery_project_terminal_ssh_stays_with_its_group() {
    use crate::app::Screen;
    use vw_api_types::cli_workbench::{CliWorkbenchProject, CliWorkbenchProjects};

    let mut app = App::new().0;
    let main = window::Id::unique();
    app.register_window_ids(main, None);
    app.navigation_tabs.screen = Screen::Project;
    app.navigation_tabs.project_path = Some("/projects/a".into());
    app.terminal.set_visible(true);
    assert!(app.terminal.new_group());
    let ssh_group = app.terminal.active_group();

    let _ = app.update(Surface::Terminal.message(Event::OpenSsh));
    assert_eq!(app.navigation_tabs.screen, Screen::Project);
    assert!(matches!(app.terminal_ssh.dialog, Some(Dialog::Ssh(_))));

    let state = &mut app.terminal_ssh;
    update::apply_projects(
        state,
        CliWorkbenchProjects {
            preferred_project: Some("a".into()),
            terminal_available: false,
            projects: vec![CliWorkbenchProject {
                id: "a".into(),
                name: "A".into(),
                directory: "/projects/a".into(),
                sessions: vec![],
            }],
        },
        true,
    );
    state.dialog = None;
    state.sync_terminal_group(Some("/projects/a"), &app.terminal, None);
    let project = &state.projects["a"];
    let session = ssh_session("new", Some(SshSessionSurface::Terminal));
    let started = Event::Response(
        main,
        state.scope_generation,
        Action::Started(
            "a".into(),
            project.active_layout,
            session.target.clone(),
            project.panes.focused,
            None,
            false,
            Ok(session),
        ),
    );
    assert!(app.terminal.select_group(1));
    app.terminal_ssh.sync_terminal_group(Some("/projects/a"), &app.terminal, None);
    let _ = app.update(Surface::Terminal.message(started));
    assert_eq!(app.navigation_tabs.screen, Screen::Project);
    assert!(!app.terminal_ssh.terminal_ssh_visible(app.terminal_project_path(), 1));

    assert!(app.terminal.select_group(ssh_group));
    app.terminal_ssh.sync_terminal_group(Some("/projects/a"), &app.terminal, None);
    assert!(app.terminal_ssh.terminal_ssh_visible(app.terminal_project_path(), ssh_group));
    assert_eq!(app.terminal_ssh.projects["a"].active_tab().unwrap().session.id, "new");
    assert!(app.cli_workbench.projects.is_empty());

    let select_session = Surface::Terminal.message(Event::Window(
        main,
        Action::Panel(
            "a".into(),
            ssh_group,
            desktop_terminal::message::Message::Terminal(
                desktop_terminal::message::TerminalMessage::Select(
                    app.terminal_ssh.projects["a"].tabs["new"].view_id,
                ),
            ),
        ),
    ));
    let _ = app.update(Surface::Terminal.message(Event::Window(main, Action::ShowLocalTerminal)));
    assert!(terminal_gateway_view(&app, app.terminal.active_group(), false).is_none());
    assert!(terminal_gateway_tabs(&app, app.terminal.active_group()).is_some());
    let _ = app.update(select_session);
    assert!(terminal_gateway_view(&app, app.terminal.active_group(), false).is_some());
    assert_eq!(app.terminal_ssh.projects["a"].panes.grid.len(), 1);

    app.navigation_tabs.project_path = Some("/projects/b".into());
    assert!(!app.terminal_ssh.terminal_ssh_visible(app.terminal_project_path(), ssh_group));

    assert!(app.terminal.close_group(ssh_group));
    app.terminal_ssh.sync_terminal_group(Some("/projects/a"), &app.terminal, Some(ssh_group));
    assert!(app.terminal_ssh.projects["a"].tabs["new"].hidden);
}

#[test]
fn empty_layouts_start_a_shell_on_open_and_after_closing_the_last_tab() {
    use vw_api_types::cli_workbench::{CliWorkbenchProject, CliWorkbenchProjects};

    let surface = Surface::Workbench;
    let mut app = App::new().0;
    let main = window::Id::unique();
    app.register_window_ids(main, None);
    app.navigation_tabs.project_path = Some("/projects/a".into());
    let _ = app.update(surface.message(Event::Open { backend: None, native_app: None }));
    let state = surface.state(&app);
    let (generation, projects_epoch, epoch) =
        (state.scope_generation, state.projects_epoch, state.epoch);
    let respond = |action| surface.message(Event::Response(main, generation, action));
    let select = |project: &str| {
        surface.message(Event::Window(main, update::Action::SelectProject(project.into())))
    };

    let mut shell = session("a", "shell", Process::Running);
    shell.target = CliWorkbenchTarget::Shell;
    shell.capabilities.terminal = true;
    shell.capabilities.delivery = CliWorkbenchDeliveryCapability::Unavailable;
    let snapshot = |sessions| CliWorkbenchProjects {
        preferred_project: Some("a".into()),
        terminal_available: true,
        projects: vec![CliWorkbenchProject {
            id: "a".into(),
            name: "A".into(),
            directory: "/projects/a".into(),
            sessions,
        }],
    };
    let _ = app.update(respond(update::Action::ProjectsLoaded(
        projects_epoch,
        epoch,
        Ok((snapshot(vec![]), false)),
    )));
    let state = surface.state(&app);
    assert!(state.starting);
    let project = &state.projects["a"];
    let (layout, pane) = (project.active_layout, project.panes.focused);
    let _ = app.update(respond(update::Action::Started(
        "a".into(),
        layout,
        CliWorkbenchTarget::Shell,
        pane,
        None,
        false,
        Ok(shell.clone()),
    )));
    let _ = app.update(select("a"));
    assert!(!surface.state(&app).starting);

    let close = update::Action::CloseTab(key("a", "shell"));
    let _ = app.update(surface.message(Event::Window(main, close)));
    assert!(surface.state(&app).starting);
    let _ = app.update(respond(update::Action::Started(
        "a".into(),
        layout,
        CliWorkbenchTarget::Shell,
        pane,
        None,
        false,
        Err(vw_api_types::cli_workbench::CliWorkbenchError {
            code: vw_api_types::cli_workbench::CliWorkbenchErrorCode::GatewayFailure,
            message: "launch failed".into(),
        }),
    )));
    let epoch = surface.state(&app).epoch;
    let _ = app.update(respond(update::Action::SessionsLoaded(
        epoch,
        projects_epoch,
        Ok(snapshot(vec![shell])),
    )));
    let state = surface.state(&app);
    assert!(!state.starting);
    assert!(!state.projects["a"].tabs.contains_key("shell"));
    assert!(state.projects["a"].active_tab().is_none());

    let _ = app.update(select("a"));
    assert!(surface.state(&app).starting);
}

#[test]
fn cli_workbench_native_launch_requires_the_selected_installed_app() {
    let mut workbench = Workbench {
        terminal_available: true,
        native_apps: vec![CliWorkbenchNativeApp {
            id: "codex".into(),
            name: "Codex".into(),
            supports_initial_prompt: true,
            supports_continue: true,
        }],
        ..Workbench::default()
    };
    let codex = CliWorkbenchTarget::NativeCli { app_id: "codex".into() };
    let claude = CliWorkbenchTarget::NativeCli { app_id: "claude".into() };
    assert!(update::launch_target_available(&workbench, &codex));
    assert!(!update::launch_target_available(&workbench, &claude));
    assert!(update::launch_target_available(&workbench, &CliWorkbenchTarget::Shell));

    workbench.terminal_available = false;
    assert!(!update::launch_target_available(&workbench, &codex));
    assert!(!update::launch_target_available(&workbench, &CliWorkbenchTarget::Shell));
}

#[test]
fn shiju_cli_follows_shell_even_when_another_native_app_is_preferred() {
    let locale = crate::app::i18n::I18n::new(Default::default());
    let shiju = CliWorkbenchTarget::NativeCli { app_id: "shiju".into() };
    for surface in [Surface::Workbench, Surface::Terminal] {
        let mut state = Workbench {
            surface,
            terminal_available: true,
            native_app: Some("codex".into()),
            native_apps: vec![CliWorkbenchNativeApp {
                id: "codex".into(),
                name: "Codex".into(),
                supports_initial_prompt: true,
                supports_continue: true,
            }],
            ..Workbench::default()
        };
        assert!(!view::launch_choices(&state, locale).iter().any(|item| item.target == shiju));
        state.native_apps.push(CliWorkbenchNativeApp {
            id: "shiju".into(),
            name: "ShiJu CLI".into(),
            supports_initial_prompt: false,
            supports_continue: false,
        });
        let choices = view::launch_choices(&state, locale);
        assert_eq!(choices[0].target, CliWorkbenchTarget::Shell);
        assert_eq!(choices[1].target, shiju);
        assert_eq!(choices[1].to_string(), locale.__("识矩 CLI"));
        assert_eq!(choices.iter().filter(|item| item.target == shiju).count(), 1);
        assert!(update::launch_target_available(&state, &shiju));
        state.agents = serde_json::from_value(serde_json::json!([
            {"key": "acp-shiju", "label": "ShiJu", "runtime": {"kind": "acp", "backend": "shiju"}},
            {"key": "acp-employee", "label": "Employee", "runtime": {"kind": "acp", "backend": "employee-acp"}}
        ])).unwrap();
        assert!(update::agent_launch_profile(&state, &shiju).is_none());
        assert!(update::agent_launch_modes(&state, &shiju, false).is_empty());
        assert!(update::agent_launch_modes(&state, &shiju, true).is_empty());
        assert!(
            !update::agent_launch_modes(
                &state,
                &CliWorkbenchTarget::Acp { agent: "acp-shiju".into() },
                false,
            )
            .contains(&WorkbenchTaskMode::Tui)
        );
    }
}

#[test]
fn cli_workbench_launch_menu_merges_acp_profiles_with_their_native_apps() {
    let mut workbench = Workbench {
        terminal_available: true,
        legacy_native_catalog: true,
        agents: serde_json::from_value(serde_json::json!([
            {"key": "acp-codex", "label": "Codex", "runtime": {"kind": "acp", "backend": "codex"}},
            {"key": "acp-claude", "runtime": {"kind": "acp", "backend": "claude"}}
        ]))
        .unwrap(),
        ..Workbench::default()
    };
    let locale = crate::app::i18n::I18n::new(Default::default());
    let codex = CliWorkbenchTarget::NativeCli { app_id: "codex".into() };
    let acp_codex = CliWorkbenchTarget::Acp { agent: "acp-codex".into() };
    let acp_claude = CliWorkbenchTarget::Acp { agent: "acp-claude".into() };
    let choices = view::launch_choices(&workbench, locale);
    assert_eq!(choices[0].target, CliWorkbenchTarget::Shell);
    let codex_choice = choices.iter().find(|choice| choice.target == acp_codex).unwrap();
    assert_eq!(codex_choice.to_string(), "Codex");
    assert!(update::launch_target_available(&workbench, &codex));
    assert!(!choices.iter().any(|choice| choice.target == codex));
    assert!(choices.iter().any(|choice| choice.target == acp_claude));

    workbench.legacy_native_catalog = false;
    assert!(!update::launch_target_available(&workbench, &codex));
    workbench.native_apps.push(CliWorkbenchNativeApp {
        id: "codex".into(),
        name: "Codex".into(),
        supports_initial_prompt: true,
        supports_continue: false,
    });
    assert!(update::launch_target_available(&workbench, &codex));
    let choices = view::launch_choices(&workbench, locale);
    assert!(!choices.iter().any(|choice| choice.target == codex));
    assert_eq!(choices.iter().filter(|choice| choice.target == acp_codex).count(), 1);

    workbench.terminal_available = false;
    assert!(view::launch_choices(&workbench, locale).iter().all(|choice| choice.target != codex));
    assert!(
        view::launch_choices(&workbench, locale)
            .iter()
            .any(|choice| { choice.target == acp_codex && choice.to_string() == "Codex" })
    );
    assert!(!update::launch_target_available(&workbench, &codex));
}

fn native_23_entry(level: &str) -> vw_api_acp_model::native_options::AcpNativeEntry {
    use vw_api_acp_model::native_options::*;
    AcpNativeEntry {
        address: AcpNativeAddress::Config("effort".into()),
        value: AcpNativeValue::Select(level.into()),
    }
}

fn native_23_catalog(level: &str) -> vw_api_acp_model::native_options::AcpNativeResponse {
    use vw_api_acp_model::native_options::*;
    let entry = native_23_entry(level);
    AcpNativeResponse::Catalog(AcpNativeCatalog {
        backend: "codex".into(),
        options: vec![AcpNativeOption {
            address: entry.address,
            category: Some("thought_level".into()),
            name: "Effort".into(),
            description: None,
            read_only: None,
            current: Some(entry.value),
            state: AcpNativeState::Confirmed,
            kind: AcpNativeKind::Select(
                ["low", "high"]
                    .into_iter()
                    .map(|id| AcpNativeChoice {
                        unavailable: false,
                        name: id.into(),
                        id: id.into(),
                        group: None,
                        description: None,
                    })
                    .collect(),
            ),
        }],
    })
}

fn native_23_setup(app: &mut App) -> window::Id {
    use vw_api_acp_model::acp_model_source::{AcpModelSource, AcpModelSourceCapability};
    let main = setup_agent_launch(app, Surface::Workbench);
    let state = &mut app.cli_workbench;
    state.agents = serde_json::from_value(serde_json::json!([
        {"key":"acp-codex","runtime":{"kind":"acp","backend":"codex"}},
        {"key":"bound","force_model_selection":true,"runtime":{"kind":"acp","backend":"codex"}}
    ]))
    .unwrap();
    for agent in &mut state.agents {
        agent.sources = vec![AcpModelSourceCapability::Supported {
            source: AcpModelSource::CliLocal,
        }];
    }
    main
}

#[tokio::test]
async fn acp_native_23_launch_preview_requires_confirmation_and_scopes_preferences() {
    use launch_models::{Action as Input, NativeAction};
    use vw_api_types::cli_workbench::{AcpModelSource, StartCliWorkbenchSession};
    let mut app = App::new().0;
    let main = native_23_setup(&mut app);
    let state = &mut app.cli_workbench;
    let mut started = session("a", "started", Process::Ready);
    started.acp_model_source = Some(AcpModelSource::CliLocal);
    let (client, server) =
        workbench_recovery_desktop_gateway(vec![("200 OK", serde_json::json!(started))]);
    state.client = Some(client);
    let bound = CliWorkbenchTarget::Acp {
        agent: "bound".into(),
    };
    assert!(
        !update::agent_launch_modes(state, &bound, false).contains(&WorkbenchTaskMode::NATIVE_ACP)
    );
    let project_a = &state.projects["a"];
    let pane = project_a.panes.focused;
    let start = Action::Start(
        "a".into(),
        project_a.active_layout,
        started.target.clone(),
        pane,
    );
    let _ = update::update_window(state, main, start, true);
    let Some(Dialog::LaunchAgent(dialog)) = &mut state.dialog else {
        panic!()
    };
    dialog.recovery_targets = Some(vec![]);
    let context = native::context("codex");
    let picker = &mut dialog.native_picker;
    let _ = picker.update::<Message>(context, "launch", Input::Open);
    let load = picker.take_native_request().unwrap();
    assert!(picker.apply_native_response(load.generation, native_23_catalog("low")));
    let _ = picker.update::<Message>(
        context,
        "launch",
        Input::Native(NativeAction::Select(native_23_entry("high"))),
    );
    let preview = picker.take_native_request().unwrap();
    assert!(!picker.can_submit(context));
    assert!(!picker.apply_native_response(load.generation, native_23_catalog("low")));
    assert!(picker.apply_native_response(preview.generation, native_23_catalog("high")));
    let _ = picker.update::<Message>(context, "launch", Input::Close);
    let Some(Dialog::LaunchAgent(dialog)) = &state.dialog else {
        panic!()
    };
    let pref = native::preference_key(state, dialog).unwrap();
    let (target, acp) = update::agent_launch_options(state, dialog).unwrap();
    state.projects.insert("b".into(), project("b", vec![]));
    let Some(Dialog::LaunchAgent(mut dialog)) = state.dialog.take() else {
        panic!()
    };
    dialog.project = "b".into();
    assert_ne!(native::preference_key(state, &dialog).unwrap(), pref);
    assert!(update::agent_launch_options(state, &dialog).is_none());
    let task = update::start(state, main, target, pane, None, acp, false);
    apply_launch_outputs(&mut app, task).await;
    let request: StartCliWorkbenchSession =
        serde_json::from_str(&server.join().unwrap()[0].1).unwrap();
    let options = request.acp.unwrap();
    assert_eq!(options.acp_native_selection, preview.acp_native_selection);
    assert!(options.model.is_none() && options.reasoning_effort.is_none());
}

#[tokio::test]
async fn acp_native_23_live_edit_is_per_tab_and_recovery_prefers_live_selection() {
    use launch_models::{Action as Input, NativeAction};
    use vw_api_types::cli_workbench::{AcpModelSource, AcpNativeSelection};
    let mut app = App::new().0;
    let main = native_23_setup(&mut app);
    let low = AcpNativeSelection {
        backend: "codex".into(),
        values: vec![native_23_entry("low")],
    };
    let high = AcpNativeSelection {
        backend: "codex".into(),
        values: vec![native_23_entry("high")],
    };
    let mut first = session("a", "one", Process::Ready);
    first.acp_model_source = Some(AcpModelSource::CliLocal);
    first.acp_native_selection = Some(low.clone());
    let mut second = first.clone();
    second.id = "two".into();
    app.cli_workbench
        .projects
        .insert("a".into(), project("a", vec![first.clone(), second]));
    let (client, server) = workbench_recovery_desktop_gateway(vec![
        ("200 OK", serde_json::json!(native_23_catalog("low"))),
        ("200 OK", serde_json::json!(native_23_catalog("high"))),
    ]);
    app.cli_workbench.client = Some(client);
    for action in [
        Input::Open,
        Input::Native(NativeAction::Select(native_23_entry("high"))),
    ] {
        let task = update::update_window(
            &mut app.cli_workbench,
            main,
            Action::SessionNative(key("a", "one"), action),
            true,
        );
        assert!(!app.cli_workbench.projects["a"].tabs["one"].can_send());
        apply_launch_outputs(&mut app, task).await;
    }
    let requests = server.join().unwrap();
    assert!(
        requests[0]
            .0
            .starts_with("GET /v1/projects/a/cli-workbench/sessions/one/acp-native-options ")
    );
    assert!(
        requests[1]
            .0
            .starts_with("PUT /v1/projects/a/cli-workbench/sessions/one/acp-native-options ")
    );
    let tabs = &app.cli_workbench.projects["a"].tabs;
    assert_eq!(
        tabs["one"].session.acp_native_selection.as_ref(),
        Some(&high)
    );
    assert_eq!(
        tabs["two"].session.acp_native_selection.as_ref(),
        Some(&low)
    );
    assert!(tabs["one"].can_send());
    let mut saved = recovery_record(RecoveryStatus::Reopened);
    saved.id = first.id.clone();
    saved.target = first.target.clone();
    saved.acp_model_source = first.acp_model_source;
    saved.acp_native_selection = Some(low);
    first.acp_native_selection = Some(high.clone());
    let mut restored = project("a", vec![]);
    restored.merge_recovery(&saved, Some(&first), false);
    assert_eq!(
        restored.tabs["one"].native_picker.acp_native_selection(),
        Some(&high)
    );
}

#[test]
fn acp_native_23_reopen_rechecks_saved_selection_and_excludes_ssh_and_tui() {
    use vw_api_types::cli_workbench::{AcpModelSource, AcpNativeSelection};
    let mut app = App::new().0;
    let main = native_23_setup(&mut app);
    let state = &mut app.cli_workbench;
    let mut saved = session("a", "saved", Process::Ready);
    saved.acp_model_source = Some(AcpModelSource::CliLocal);
    saved.acp_native_selection = Some(AcpNativeSelection {
        backend: "codex".into(),
        values: vec![native_23_entry("high")],
    });
    let mut restored = project("a", vec![saved.clone()]);
    restored.merge_sessions(vec![]);
    state.projects.insert("a".into(), restored);
    let _ = update::update_window(state, main, Action::Reopen(key("a", "saved")), true);
    let Some(Dialog::LaunchAgent(dialog)) = &state.dialog else { panic!() };
    assert_eq!(dialog.native_picker.acp_native_selection(), saved.acp_native_selection.as_ref());
    assert!(dialog.native_picker.native_pending());
    assert!(!dialog.native_picker.can_submit(native::context("codex")));
    for target in [
        update::native_codex_target(),
        CliWorkbenchTarget::Ssh { connection_id: "remote".into() },
    ] {
        saved.target = target;
        assert!(native::backend(state, &Tab::new(saved.clone())).is_none());
    }
}

fn launch_catalog(reference: &str) -> Vec<ProviderModelsSummary> {
    let (provider, model) = reference.split_once('/').unwrap();
    vec![ProviderModelsSummary {
        id: provider.into(),
        name: provider.into(),
        models: vec![desktop_settings_providers::state::ModelSummary {
            id: model.into(),
            name: model.into(),
            enabled: true,
            toolcall: true,
            attachment: false,
            context_limit: 0,
            detail: serde_json::json!({"capabilities": {
                "reasoning": true,
                "reasoning_options": [{"type": "effort", "values": ["high"]}]
            }}),
        }],
    }]
}

#[test]
fn cli_workbench_agent_launch_uses_the_selected_profiles_model_source_capabilities() {
    use vw_api_acp_model::acp_model_source::{AcpModelSource as Source, AcpModelSourceCapability};

    let project = project("a", vec![]);
    let model = "deepseek/deepseek-flash".to_owned();
    let codex = CliWorkbenchTarget::Acp { agent: "acp-codex".into() };
    let claude = CliWorkbenchTarget::Acp { agent: "acp-claude".into() };
    let mut dialog = AgentLaunch {
        agent_query: String::new(),
        target: codex.clone(),
        project: "a".into(),
        layout: project.active_layout,
        pane: project.panes.focused,
        direction: None,
        replace_session: None,
        epoch: 1,
        mode: WorkbenchTaskMode::Tui,
        mode_edited: false,
        recovery_targets: Some(vec![]),
        auto_resume: true,
        employee: None,
        models: Some(Ok(launch_catalog(&model))),
        native_picker: native::picker(None),
        native_key: None,
        model_picker: Default::default(),
        model_edited: false,
    };
    let mut workbench = Workbench {
        terminal_available: true,
        native_apps: vec![CliWorkbenchNativeApp {
            id: "codex".into(),
            name: "Codex".into(),
            supports_initial_prompt: true,
            supports_continue: true,
        }],
        selected: Some("a".into()),
        projects: BTreeMap::from([("a".into(), project)]),
        agents: serde_json::from_value(serde_json::json!([
            {"key": "acp-codex", "runtime": {"kind": "acp", "backend": "codex"}},
            {"key": "acp-claude", "runtime": {"kind": "acp", "backend": "claude"}}
        ]))
        .unwrap(),
        ..Workbench::default()
    };
    workbench.agents[0].sources = vec![
        AcpModelSourceCapability::Supported { source: Source::CliLocal },
        AcpModelSourceCapability::Supported { source: Source::SessionModel },
    ];
    assert!(update::agent_launch_modes(&workbench, &codex, false) == WorkbenchTaskMode::ALL);
    assert_eq!(
        update::agent_launch_options(&workbench, &dialog),
        Some((update::native_codex_target(), None))
    );

    dialog.mode = WorkbenchTaskMode::CLIENT_ACP;
    assert!(update::agent_launch_options(&workbench, &dialog).is_none());
    let _ = dialog.model_picker.update::<Message>(
        AgentLaunch::model_context(dialog.models.as_ref().unwrap().as_ref().unwrap(), "codex"),
        AgentLaunch::MODEL_PICKER_ID,
        launch_models::Action::Model {
            provider_id: "deepseek".into(),
            model: "deepseek-flash".into(),
        },
    );
    let _ = dialog.model_picker.update::<Message>(
        AgentLaunch::model_context(dialog.models.as_ref().unwrap().as_ref().unwrap(), "codex"),
        AgentLaunch::MODEL_PICKER_ID,
        launch_models::Action::Reasoning(Some(vw_api_types::ReasoningEffortDto::High)),
    );
    let (target, acp) = update::agent_launch_options(&workbench, &dialog).unwrap();
    assert_eq!(target, codex);
    let acp = acp.unwrap();
    assert_eq!(acp.model_source, Source::SessionModel);
    assert_eq!(acp.model.as_ref(), Some(&model));
    assert_eq!(acp.reasoning_effort, Some(vw_api_types::ReasoningEffortDto::High));

    dialog.mode = WorkbenchTaskMode::NATIVE_ACP;
    let acp = update::agent_launch_options(&workbench, &dialog).unwrap().1.unwrap();
    assert_eq!(acp.model_source, Source::CliLocal);
    assert!(acp.model.is_none());
    assert!(acp.reasoning_effort.is_none());

    dialog.target = claude.clone();
    workbench.agents[1].sources =
        vec![AcpModelSourceCapability::Supported { source: Source::SessionModel }];
    assert!(update::agent_launch_options(&workbench, &dialog).is_none());
    dialog.mode = WorkbenchTaskMode::CLIENT_ACP;
    let (target, acp) = update::agent_launch_options(&workbench, &dialog).unwrap();
    assert_eq!(target, claude);
    assert_eq!(acp.unwrap().model, Some(model));

    workbench.agents[1]
        .sources
        .push(AcpModelSourceCapability::Supported { source: Source::CliLocal });
    dialog.mode = WorkbenchTaskMode::NATIVE_ACP;
    let (target, acp) = update::agent_launch_options(&workbench, &dialog).unwrap();
    assert_eq!(target, claude);
    let acp = acp.unwrap();
    assert_eq!(acp.model_source, Source::CliLocal);
    assert!(acp.model.is_none());
    assert!(acp.reasoning_effort.is_none());

    workbench.selected = Some("other".into());
    assert!(update::agent_launch_options(&workbench, &dialog).is_none());

    workbench.selected = Some("a".into());
    workbench.agents[0].sources.retain(|source| {
        matches!(source, AcpModelSourceCapability::Supported { source: Source::SessionModel })
    });
    dialog.native_picker.open = true;
    workbench.dialog = Some(Dialog::LaunchAgent(dialog));
    let _ = update::update_window(
        &mut workbench,
        window::Id::unique(),
        update::Action::LaunchAgentSelected("acp-codex".into()),
        true,
    );
    let Some(Dialog::LaunchAgent(dialog)) = &workbench.dialog else {
        panic!("selecting another agent must keep the launch dialog open");
    };
    assert_eq!(dialog.target, codex);
    assert_eq!(dialog.mode, WorkbenchTaskMode::CLIENT_ACP);
    assert!(dialog.model_picker.open);
    assert!(!dialog.native_picker.open);
    assert!(dialog.model_picker.model.is_none());
    assert!(dialog.model_picker.reasoning_effort.is_none());
}

fn setup_agent_launch(app: &mut App, surface: Surface) -> window::Id {
    let main = window::Id::unique();
    app.register_window_ids(main, None);
    match surface {
        Surface::Workbench => app.navigation_tabs.screen = crate::app::Screen::CliWorkbench,
        Surface::Terminal => {
            app.navigation_tabs.screen = crate::app::Screen::Project;
            app.navigation_tabs.project_path = Some("/projects/a".into());
            app.terminal.set_visible(true);
        }
    }
    let state = surface.state_mut(app);
    update::bind_scope(state);
    state.workspace = workspace::Store::default();
    if surface == Surface::Terminal {
        state.terminal_directory = Some("/projects/a".into());
    }
    state.selected = Some("a".into());
    state.projects.insert("a".into(), project("a", vec![]));
    main
}

pub(in crate::app) fn open_employee_launch(app: &mut App, surface: Surface) -> window::Id {
    let main = setup_agent_launch(app, surface);
    let state = surface.state_mut(app);
    let project = &state.projects["a"];
    let pane = project.panes.focused;
    let layout = project.active_layout;
    state.agents = serde_json::from_value(serde_json::json!([{
        "key": "acp-employee-acp", "runtime": {"kind": "acp", "backend": "employee-acp"}
    }]))
    .unwrap();
    let event = move |action| surface.message(Event::Window(main, action));
    let target = CliWorkbenchTarget::Acp { agent: "acp-employee-acp".into() };
    let _ = app.update(event(Action::Start("a".into(), layout, target, pane)));
    let Some(Dialog::LaunchAgent(dialog)) = &surface.state(app).dialog else {
        panic!("expected employee launch");
    };
    assert!(!dialog.auto_resume);
    assert!(update::agent_launch_options(surface.state(app), dialog).is_none());
    assert_eq!(app.update(event(Action::Confirm)).units(), 0);
    main
}

#[test]
fn cli_workbench_uses_shared_panes_for_terminal_tabs() {
    use iced::widget::pane_grid::Direction;

    let mut project = project(
        "a",
        vec![session("a", "one", Process::Ready), session("a", "two", Process::Ready)],
    );
    let first_pane = project.panes.focused;
    project.select("one");
    let new_pane = project.panes.split(first_pane, Direction::Down).unwrap();
    let new_tab = Tab::new(session("a", "three", Process::Ready));
    project.panes.add(new_pane, new_tab.view_id);
    project.tabs.insert("three".into(), new_tab);

    assert_eq!(project.active_tab().unwrap().session.id, "three");
    assert_eq!(project.panes.grid.get(first_pane).unwrap().tabs.len(), 2);
    project.panes.grid.maximize(new_pane);
    project.select("two");
    assert!(project.panes.grid.maximized().is_none());
    assert_eq!(project.active_tab().unwrap().session.id, "two");

    project.hide("three");
    assert_eq!(project.panes.grid.len(), 1);
    assert!(project.tabs["three"].hidden);
}

#[test]
fn cli_workbench_split_moves_a_session_observed_before_start_reply() {
    use iced::widget::pane_grid::Direction;

    let old = session("a", "original", Process::Ready);
    let started = session("a", "started", Process::Running);
    let mut project = project("a", vec![old.clone()]);
    let original_pane = project.panes.focused;
    project.merge_sessions(vec![old, started.clone()]);
    let started_view = project.tabs["started"].view_id;
    assert!(project.panes.grid.get(original_pane).unwrap().tabs.contains(&started_view));

    project.place_started(started, project.active_layout, original_pane, Some(Direction::Down));

    let split_pane = project.panes.focused;
    assert_ne!(split_pane, original_pane);
    assert_eq!(project.active_tab().unwrap().session.id, "started");
    assert_eq!(
        project.panes.grid.get(original_pane).unwrap().tabs,
        [project.tabs["original"].view_id]
    );
    assert_eq!(project.panes.grid.get(split_pane).unwrap().tabs, [started_view]);
}

#[test]
fn cli_workbench_layout_tabs_keep_independent_splits_and_reopen_hidden_sessions() {
    use iced::widget::pane_grid::Direction;

    let a = session("a", "original", Process::Running);
    let mut project = project("a", vec![a.clone()]);
    let first = project.active_layout;
    let first_pane = project.panes.focused;
    project.place_started(
        session("a", "split", Process::Running),
        first,
        first_pane,
        Some(Direction::Right),
    );
    assert_eq!(project.panes.grid.len(), 2);

    project.new_layout();
    let second = project.active_layout;
    let second_pane = project.panes.focused;
    assert_eq!(project.layout_ids().collect::<Vec<_>>(), [first, second]);
    assert!(project.active_tab().is_none());
    project.place_started(session("a", "another", Process::Running), second, second_pane, None);

    project.select("original");
    assert_eq!(project.active_layout, first);
    assert_eq!(project.panes.grid.len(), 2);
    project.select("another");
    assert_eq!(project.active_layout, second);
    assert_eq!(project.panes.grid.len(), 1);

    assert!(project.close_layout(second));
    assert!(!project.close_layout(first));
    assert!(project.tabs["another"].hidden);
    assert_eq!(project.tabs["another"].session.state, Process::Running);
    assert_eq!(view::AgentStatus::for_tab(&project, &project.tabs["another"]), None);
    project.select("another");
    assert_eq!(project.active_layout, first);
    assert_eq!(project.active_tab().unwrap().session.id, "another");
}

#[test]
fn workbench_group_moves_preserve_sessions_and_use_display_order_after_restore() {
    let temp = tempfile::tempdir().unwrap();
    let path = temp.path().join("workbench.json");
    let mut state = Workbench {
        workspace: workspace::Store::load(path.clone(), Surface::Workbench),
        ..Default::default()
    };
    let mut original = Project::new("A".into(), "/projects/a".into());
    let running = session("a", "running", Process::Running);
    state.workspace.merge_sessions("a", &mut original, vec![running.clone()]);
    assert!(original.new_layout());
    assert!(original.new_layout());
    original.select("running");
    let instance = original.panes.instance.clone();
    original.layout_menu = Some((3, iced::Point::ORIGIN));
    assert!(original.move_layout(3, 1));
    assert_eq!(original.layout_menu, None);
    assert_eq!(original.layout_order, [3, 1, 2]);
    assert_eq!(original.panes.instance, instance);
    assert_eq!(original.active_tab().unwrap().session.id, "running");
    state.projects.insert("a".into(), original);
    state.checkpoint_layout();

    let mut restored = Project::new("A".into(), "/projects/a".into());
    workspace::Store::load(path, Surface::Workbench).merge_sessions(
        "a",
        &mut restored,
        vec![running],
    );
    assert_eq!(restored.layout_order, [3, 1, 2]);
    assert_eq!(restored.active_layout, 1);
    assert!(restored.close_layouts(1, TabCloseScope::Right));
    assert_eq!(restored.layout_order, [3, 1]);
    assert_eq!(restored.active_tab().unwrap().session.id, "running");
    assert!(restored.close_layout(1));
    assert_eq!(restored.active_layout, 3);
}

#[test]
fn cli_workbench_bulk_close_layouts_hides_sessions_and_keeps_one_group() {
    let mut project = project("a", vec![session("a", "first", Process::Running)]);
    let first = project.active_layout;
    assert!(project.new_layout());
    let anchor = project.active_layout;
    let pane = project.panes.focused;
    project.place_started(session("a", "second", Process::Running), anchor, pane, None);
    assert!(project.new_layout());
    let last = project.active_layout;
    let pane = project.panes.focused;
    project.place_started(session("a", "last", Process::Running), last, pane, None);

    assert!(project.close_layouts(anchor, TabCloseScope::Right));
    assert_eq!(project.layout_ids().collect::<Vec<_>>(), [first, anchor]);
    assert_eq!(project.active_layout, anchor);
    assert!(project.tabs["last"].hidden);
    assert!(!project.tabs["second"].hidden);

    assert!(project.close_layouts(anchor, TabCloseScope::All));
    assert_eq!(project.layout_ids().collect::<Vec<_>>(), [project.active_layout]);
    assert_ne!(project.active_layout, anchor);
    assert!(project.panes.is_empty());
    assert!(project.tabs.values().all(|tab| tab.hidden));
    assert!(project.tabs.values().all(|tab| view::AgentStatus::for_tab(&project, tab).is_none()));
}

#[test]
fn cli_workbench_layout_switch_restores_nested_split_geometry_and_focus() {
    use desktop_terminal::panes::PANE_SPACING;
    use iced::{
        Size,
        widget::pane_grid::{Direction, Node},
    };

    let mut project = project("a", vec![session("a", "left", Process::Running)]);
    let first = project.active_layout;
    let left = project.panes.focused;
    project.place_started(
        session("a", "top", Process::Running),
        first,
        left,
        Some(Direction::Right),
    );
    let top = project.panes.focused;
    project.place_started(
        session("a", "bottom", Process::Running),
        first,
        top,
        Some(Direction::Down),
    );
    let bottom = project.panes.focused;
    let Node::Split { id, b, .. } = project.panes.grid.layout() else {
        panic!("expected a left/right split");
    };
    let Node::Split { id: nested, .. } = b.as_ref() else {
        panic!("expected the right pane to be split vertically");
    };
    let (root, nested) = (*id, *nested);
    project.panes.grid.resize(root, 0.37);
    project.panes.grid.resize(nested, 0.61);
    let size = Size::new(800.0, 600.0);
    let regions = project.panes.grid.layout().pane_regions(PANE_SPACING, 0.0, size);
    assert_eq!(regions.len(), 3);
    assert_eq!(regions[&top].x, regions[&bottom].x);
    assert!(regions[&left].x < regions[&top].x && regions[&top].y < regions[&bottom].y);

    project.new_layout();
    assert_eq!(project.panes.grid.len(), 1);
    assert!(project.select_layout(first));

    assert_eq!(project.panes.grid.layout().pane_regions(PANE_SPACING, 0.0, size), regions);
    assert_eq!(project.panes.focused, bottom);
    assert_eq!(project.active_tab().unwrap().session.id, "bottom");
}

#[test]
fn workbench_restores_docked_sessions_and_split_ratios_from_disk() {
    use iced::widget::pane_grid::{Axis, Edge, Node, Target};
    use vw_api_types::cli_workbench::{CliWorkbenchProject, CliWorkbenchProjects};

    let temp = tempfile::tempdir().unwrap();
    for (filename, shell) in [("acp.json", false), ("shell.json", true)] {
        let mut state = Workbench::default();
        let path = temp.path().join(filename);
        state.workspace = workspace::Store::load(path.clone(), Surface::Workbench);
        let snapshot = |preferred: Option<&str>, ids: &[&str]| CliWorkbenchProjects {
            preferred_project: preferred.map(str::to_owned),
            terminal_available: true,
            projects: vec![CliWorkbenchProject {
                id: "a".into(),
                name: "A".into(),
                directory: "/projects/a".into(),
                sessions: ids
                    .iter()
                    .map(|id| {
                        let mut session = session("a", id, Process::Running);
                        if shell {
                            session.target = CliWorkbenchTarget::Shell;
                        }
                        session
                    })
                    .collect(),
            }],
        };
        update::apply_projects(
            &mut state,
            snapshot(Some("a"), &["top", "bottom", "hidden", "right"]),
            true,
        );
        let project = state.projects.get_mut("a").unwrap();
        // Simulate a legacy workbench layout with a closed tab.
        project.hide("hidden");
        let first_layout = project.active_layout;
        let top = project.panes.focused;
        let bottom_tab = project.tabs["bottom"].view_id;
        assert!(project.panes.dock_tab(top, bottom_tab, Target::Edge(Edge::Bottom)));
        assert!(project.panes.dock_tab(
            top,
            project.tabs["right"].view_id,
            Target::Edge(Edge::Right)
        ));
        let Node::Split { id: root, a, .. } = project.panes.grid.layout() else {
            panic!("expected the full-height right pane");
        };
        let Node::Split { id: nested, .. } = a.as_ref() else {
            panic!("expected top and bottom panes");
        };
        let (root, nested) = (*root, *nested);
        project.panes.grid.resize(root, 0.42);
        project.panes.grid.resize(nested, 0.63);
        project.select("bottom");
        project.panes.grid.maximize(project.panes.focused);
        project.layout_names.insert(first_layout, "Build".into());
        project.new_layout();
        let second_layout = project.active_layout;
        state.checkpoint_layout();

        let mut restored = Workbench {
            workspace: workspace::Store::load(path, Surface::Workbench),
            ..Default::default()
        };
        update::apply_projects(
            &mut restored,
            snapshot(None, &["right", "hidden", "bottom", "top", "new"]),
            true,
        );
        assert_eq!(restored.selected.as_deref(), Some("a"));
        let project = restored.projects.get_mut("a").unwrap();
        assert_ne!(project.tabs["bottom"].view_id, bottom_tab);
        assert_eq!(project.active_layout, second_layout);
        assert_eq!(project.layout_names[&first_layout], "Build");
        assert!(!project.tabs.contains_key("hidden"));
        assert!(project.select_layout(first_layout));
        assert_eq!(project.active_tab().unwrap().session.id, "bottom");
        assert_eq!(project.panes.grid.maximized(), Some(project.panes.focused));

        let grid = &project.panes.grid;
        let Node::Split { axis: Axis::Vertical, ratio, a, b, .. } = grid.layout() else {
            panic!("expected a left and right split");
        };
        assert_eq!(*ratio, 0.42);
        let Node::Split { axis: Axis::Horizontal, ratio, a: top, b: bottom, .. } = a.as_ref()
        else {
            panic!("expected a top and bottom split");
        };
        assert_eq!(*ratio, 0.63);
        let (Node::Pane(top), Node::Pane(bottom), Node::Pane(right)) =
            (top.as_ref(), bottom.as_ref(), b.as_ref())
        else {
            panic!("expected three terminal panes");
        };
        assert_eq!(grid.get(*top).unwrap().tabs, [project.tabs["top"].view_id]);
        assert_eq!(
            grid.get(*bottom).unwrap().tabs,
            [project.tabs["bottom"].view_id, project.tabs["new"].view_id]
        );
        assert_eq!(grid.get(*right).unwrap().tabs, [project.tabs["right"].view_id]);
    }
}

#[test]
fn workbench_keeps_absent_sessions_in_their_saved_panes() {
    use iced::widget::pane_grid::{Edge, Node, Target};
    use vw_api_types::cli_workbench::AcpModelSource;

    let temp = tempfile::tempdir().unwrap();
    let path = temp.path().join("workbench.json");
    let shell = |id| CliWorkbenchSession {
        target: CliWorkbenchTarget::Shell,
        capabilities: CliWorkbenchCapabilities {
            available: true,
            terminal: true,
            delivery: CliWorkbenchDeliveryCapability::Unavailable,
        },
        ..session("a", id, Process::Running)
    };
    let mut state = Workbench::default();
    state.workspace = workspace::Store::load(path.clone(), Surface::Workbench);
    let mut original = Project::new("A".into(), "/projects/a".into());
    let mut acp = session("a", "left", Process::Ready);
    acp.acp_model_source = Some(AcpModelSource::CliLocal);
    state.workspace.merge_sessions("a", &mut original, vec![acp, shell("right")]);
    let pane = original.panes.focused;
    assert!(original.panes.dock_tab(
        pane,
        original.tabs["right"].view_id,
        Target::Edge(Edge::Right)
    ));
    let Node::Split { id, .. } = original.panes.grid.layout() else { panic!("expected split") };
    original.panes.grid.resize(*id, 0.42);
    original.select("right");
    original.layout_names.insert(1, "Build".into());
    state.projects.insert("a".into(), original);
    state.checkpoint_layout();

    let restore = || Project::new("A".into(), "/projects/a".into());
    let mut state = Workbench::default();
    state.workspace = workspace::Store::load(path.clone(), Surface::Workbench);
    let mut restored = restore();
    state.workspace.merge_sessions("a", &mut restored, vec![]);
    assert_eq!(restored.panes.grid.len(), 2);
    assert_eq!(restored.active_tab().unwrap().session.id, "right");
    assert_eq!(restored.layout_names[&1], "Build");
    assert!(restored.tabs.values().all(|tab| tab.session.state == Process::Disconnected));
    assert_eq!(restored.tabs["left"].session.acp_model_source, Some(AcpModelSource::CliLocal));
    assert!(restored.tabs["right"].session.capabilities.terminal);
    state.projects.insert("a".into(), restored);
    state.checkpoint_layout();

    let mut restored = restore();
    workspace::Store::load(path, Surface::Workbench).merge_sessions(
        "a",
        &mut restored,
        vec![shell("left")],
    );
    assert_eq!(restored.panes.grid.len(), 2);
    assert_eq!(restored.tabs["left"].session.state, Process::Running);
    let old_position = restored.tabs["right"].view_id;
    assert!(restored.replace_missing_tab("right", shell("replacement")));
    assert_eq!(restored.active_tab().unwrap().view_id, old_position);
    assert_eq!(restored.active_tab().unwrap().session.id, "replacement");
    let Node::Split { ratio, .. } = restored.panes.grid.layout() else { panic!("expected split") };
    assert_eq!(*ratio, 0.42);
}

#[test]
fn workbench_sidebar_restores_both_dividers() {
    use iced::widget::pane_grid::{Node, ResizeEvent};

    let temp = tempfile::tempdir().unwrap();
    let path = temp.path().join("workbench.json");
    let mut state = Workbench::default();
    state.workspace = workspace::Store::load(path.clone(), Surface::Workbench);
    let Node::Split { id, .. } = state.sidebar_layout.workspace.layout() else {
        panic!("expected sidebar divider")
    };
    state.sidebar_layout.resize_width(ResizeEvent { split: *id, ratio: 0.37 });
    let Node::Split { id, .. } = state.sidebar_layout.sections.layout() else {
        panic!("expected sections divider")
    };
    state.sidebar_layout.resize_sections(ResizeEvent { split: *id, ratio: 0.64 });
    state.checkpoint_layout();

    let mut sidebar = SidebarLayout::default();
    workspace::Store::load(path, Surface::Workbench).restore_sidebar(&mut sidebar);
    assert!(matches!(sidebar.workspace.layout(), Node::Split { ratio, .. } if *ratio == 0.37));
    assert!(matches!(sidebar.sections.layout(), Node::Split { ratio, .. } if *ratio == 0.64));
}

#[test]
fn workbench_recovery_project_terminal_restores_legacy_ssh_layout() {
    use desktop_terminal::workspace::{read_json, write_json};

    let temp = tempfile::tempdir().unwrap();
    let path = temp.path().join("terminal-ssh.json");
    let ssh = CliWorkbenchSession {
        target: CliWorkbenchTarget::Ssh { connection_id: "ssh-profile".into() },
        ssh_surface: Some(SshSessionSurface::Terminal),
        capabilities: CliWorkbenchCapabilities {
            available: true,
            terminal: true,
            delivery: CliWorkbenchDeliveryCapability::Unavailable,
        },
        ..session("a", "ssh", Process::Running)
    };
    let mut state = Workbench::terminal_ssh();
    state.workspace = workspace::Store::load(path.clone(), Surface::Terminal);
    let mut original = Project::new("A".into(), "/projects/a".into());
    state.workspace.merge_sessions("a", &mut original, vec![ssh.clone()]);
    original.selected_gateway_layouts.insert(1);
    state.projects.insert("a".into(), original);
    state.checkpoint_layout();

    let mut disk: serde_json::Value = read_json(&path).unwrap().unwrap();
    disk["projects"]["a"].as_object_mut().unwrap().remove("tabs");
    write_json(&path, &disk).unwrap();
    let store = workspace::Store::load(path, Surface::Terminal);
    let mut restored = Project::new("A".into(), "/projects/a".into());
    store.merge_sessions("a", &mut restored, vec![]);
    let tab = restored.active_tab().unwrap();
    assert!(tab.missing);
    let view_id = tab.view_id;
    assert!(restored.selected_gateway_layouts.contains(&1));
    store.merge_sessions("a", &mut restored, vec![ssh]);
    let tab = restored.active_tab().unwrap();
    assert!(!tab.missing);
    assert_eq!(tab.view_id, view_id);
    assert_eq!(tab.session.state, Process::Running);
}

#[test]
fn cli_workbench_late_launch_reply_stays_with_its_original_layout() {
    let original = session("a", "original", Process::Running);
    let started = session("a", "late", Process::Running);
    let mut project = project("a", vec![original.clone()]);
    project.new_layout();
    let requested_layout = project.active_layout;
    let requested_pane = project.panes.focused;
    project.select_layout(1);
    project.merge_sessions(vec![original, started.clone()]);
    assert_eq!(project.layout_with_tab(project.tabs["late"].view_id), Some(1));

    project.place_started(started, requested_layout, requested_pane, None);

    assert_eq!(project.active_layout, 1);
    assert_eq!(project.layout_with_tab(project.tabs["late"].view_id), Some(requested_layout));
    assert_eq!(project.active_tab().unwrap().session.id, "original");
    project.select_layout(requested_layout);
    assert_eq!(project.active_tab().unwrap().session.id, "late");
}

#[test]
fn cli_workbench_hide_clears_context_menus_before_reattaching() {
    let mut project = project("a", vec![session("a", "session", Process::Running)]);
    let view_id = project.tabs["session"].view_id;
    project.tab_menu = Some((view_id, 10.0, 10.0));
    project.content_menu = Some((view_id, iced::Point::ORIGIN));

    project.hide("session");
    project.select("session");

    assert!(project.tab_menu.is_none());
    assert!(project.content_menu.is_none());
    assert_eq!(project.active_tab().unwrap().view_id, view_id);
}

#[test]
fn cli_workbench_snapshot_populates_project_and_pending_session_together() {
    use vw_api_types::cli_workbench::{CliWorkbenchProject, CliWorkbenchProjects};

    let snapshot = CliWorkbenchProjects {
        projects: vec![CliWorkbenchProject {
            id: "a".into(),
            name: "Project A".into(),
            directory: "/projects/a".into(),
            sessions: vec![session("a", "pending", Process::WaitingForApproval)],
        }],
        preferred_project: Some("a".into()),
        terminal_available: true,
    };
    let mut workbench = Workbench::default();
    update::apply_projects(&mut workbench, snapshot.clone(), true);
    assert_eq!(workbench.selected.as_deref(), Some("a"));
    assert!(workbench.terminal_available);
    let target = key("a", "pending");
    assert_eq!(workbench.tab_mut(&target).unwrap().session.state, Process::WaitingForApproval);

    workbench.tab_mut(&target).unwrap().session.state = Process::Running;
    update::apply_projects(&mut workbench, snapshot, false);
    assert_eq!(workbench.tab_mut(&target).unwrap().session.state, Process::Running);
}

#[test]
fn cli_workbench_legacy_auto_refresh_rotates_projects_and_manual_refresh_covers_all() {
    let mut workbench = Workbench::default();
    assert!(update::legacy_refresh_targets(&mut workbench, false).is_empty());
    assert!(update::legacy_refresh_targets(&mut workbench, true).is_empty());

    for number in 0..=10 {
        let id = format!("p{number:02}");
        workbench.projects.insert(id.clone(), project(&id, Vec::new()));
    }
    workbench.selected = Some("p05".into());
    let first = update::legacy_refresh_targets(&mut workbench, false);
    let manual = update::legacy_refresh_targets(&mut workbench, true);
    let second = update::legacy_refresh_targets(&mut workbench, false);
    assert_eq!(first, ["p05", "p00", "p01", "p02", "p03", "p04"]);
    assert_eq!(second, ["p05", "p06", "p07", "p08", "p09", "p10"]);
    assert_eq!(manual, workbench.projects.keys().cloned().collect::<Vec<_>>());
    assert_eq!(update::legacy_refresh_targets(&mut workbench, false), first);
}

fn recovery_record(status: RecoveryStatus) -> Record {
    Record {
        id: "native".into(),
        project_id: "a".into(),
        directory: "/projects/a".into(),
        target: update::native_codex_target(),
        acp_model_source: None,
        acp_model: None,
        acp_native_selection: None,
        reasoning_effort: None,
        auto_resume: true,
        automatic_attempts_exhausted: false,
        status,
        previous_turn_interrupted: status == RecoveryStatus::Reopened,
        reason: None,
    }
}

fn native_recovery_session() -> CliWorkbenchSession {
    let mut tab = session("a", "native", Process::Running);
    tab.target = update::native_codex_target();
    tab.capabilities.terminal = true;
    tab
}

fn recovery_snapshot(record: Record, live: Vec<CliWorkbenchSession>) -> recovery::Snapshot {
    recovery::Snapshot {
        recovery: Some(CliWorkbenchRecovery {
            supported_targets: vec![update::native_codex_target()],
            sessions: vec![record],
        }),
        live,
        error: None,
        retry_discovery: None,
    }
}

#[test]
fn agent_menu_closes_running_and_disconnected_agents_and_survives_rediscovery() {
    let temp = tempfile::tempdir().unwrap();
    for (index, (disconnected, hidden)) in
        [(false, false), (true, false), (true, true)].into_iter().enumerate()
    {
        let mut app = App::new().0;
        let main = window::Id::unique();
        app.register_window_ids(main, None);
        let _ =
            app.update(Surface::Workbench.message(Event::Open { backend: None, native_app: None }));
        let action = |action| Surface::Workbench.message(Event::Window(main, action));
        let native = native_recovery_session();
        let other = session("a", "other", Process::Ready);
        let mut shell = session("a", "shell", Process::Running);
        shell.target = CliWorkbenchTarget::Shell;
        let mut exited = session("a", "exited", Process::Exited);
        exited.target = update::native_codex_target();
        let path = temp.path().join(format!("{index}.json"));
        let state = &mut app.cli_workbench;
        state.workspace = workspace::Store::load(path.clone(), Surface::Workbench);
        let mut project = Project::new("A".into(), "/projects/a".into());
        state.workspace.merge_sessions(
            "a",
            &mut project,
            vec![native.clone(), other.clone(), shell, exited],
        );
        project.select("native");
        let original_tab = project.tabs["native"].view_id;
        state.projects.insert("a".into(), project);
        state.selected = Some("a".into());

        for non_visible in ["shell", "exited"] {
            let _ = app
                .update(action(Action::OpenAgentMenu(key("a", non_visible), iced::Point::ORIGIN)));
            assert!(app.cli_workbench.agent_menu.is_none());
        }

        let open_menu = || action(Action::OpenAgentMenu(key("a", "native"), iced::Point::ORIGIN));
        if disconnected {
            let project = app.cli_workbench.projects.get_mut("a").unwrap();
            project.merge_sessions(vec![other.clone()]);
        }
        if hidden {
            let project = app.cli_workbench.projects.get_mut("a").unwrap();
            project.hide("native");
            let _ = app.update(open_menu());
            assert!(app.cli_workbench.agent_menu.is_none());
            let _ = app.update(action(Action::SelectSession(key("a", "native"))));
        }
        let _ = app.update(open_menu());
        assert!(app.cli_workbench.agent_menu.is_some());
        let _ = app.update(action(Action::CloseAgent(key("a", "native"))));
        let project = &app.cli_workbench.projects["a"];
        assert!(!project.tabs.contains_key("native"));
        assert!(project.layout_with_tab(original_tab).is_none());
        assert_eq!(project.active_tab().unwrap().session.id, "other");
        assert!(app.cli_workbench.agent_menu.is_none());

        let mut restored = Workbench {
            workspace: workspace::Store::load(path, Surface::Workbench),
            ..Default::default()
        };
        let mut project = Project::new("A".into(), "/projects/a".into());
        restored.workspace.merge_sessions("a", &mut project, vec![native.clone(), other]);
        assert!(!project.tabs.contains_key("native"));
        restored.projects.insert("a".into(), project);
        recovery::apply_snapshot(
            &mut restored,
            "a",
            &recovery_snapshot(recovery_record(RecoveryStatus::Reopened), vec![native]),
        );
        assert!(!restored.projects["a"].tabs.contains_key("native"));
    }
}

#[test]
fn workbench_tab_swap_uses_the_current_grid_and_restores_the_new_order() {
    use desktop_terminal::message::{Message as Panel, TerminalMessage as Term};

    let temp = tempfile::tempdir().unwrap();
    let path = temp.path().join("workbench.json");
    let mut app = App::new().0;
    let main = window::Id::unique();
    app.register_window_ids(main, None);
    let _ = app.update(Surface::Workbench.message(Event::Open { backend: None, native_app: None }));
    app.cli_workbench.workspace = workspace::Store::load(path.clone(), Surface::Workbench);
    let sessions =
        || ["a", "b", "c"].into_iter().map(|id| session("a", id, Process::Running)).collect();
    let mut project = Project::new("A".into(), "/projects/a".into());
    app.cli_workbench.workspace.merge_sessions("a", &mut project, sessions());
    let instance = project.panes.instance.clone();
    let layout = project.active_layout;
    let first = project.tabs["a"].view_id;
    let last = project.tabs["c"].view_id;
    project.tab_menu = Some((last, 200.0, 12.0));
    app.cli_workbench.projects.insert("a".into(), project);
    app.cli_workbench.selected = Some("a".into());
    let swap = |grid| {
        let event = Panel::Terminal(Term::SwapTabs(grid, last, first));
        Surface::Workbench.message(Event::Window(main, Action::Panel("a".into(), layout, event)))
    };
    let order = |project: &Project| {
        project.layout_tabs().map(|tab| tab.session.id.clone()).collect::<Vec<_>>()
    };

    let _ = app.update(swap(iced::widget::Id::unique()));
    assert_eq!(order(&app.cli_workbench.projects["a"]), ["a", "b", "c"]);
    let _ = app.update(swap(instance));
    let project = &app.cli_workbench.projects["a"];
    assert_eq!(order(project), ["c", "b", "a"]);
    assert!(project.tab_menu.is_none());
    assert_eq!(project.active_tab().unwrap().view_id, last);

    let mut reopened = Project::new("A".into(), "/projects/a".into());
    workspace::Store::load(path, Surface::Workbench).merge_sessions("a", &mut reopened, sessions());
    assert_eq!(order(&reopened), ["c", "b", "a"]);
    assert_eq!(reopened.panes.grid.len(), 1);
}

#[test]
fn workbench_closing_tabs_and_clearing_disconnected_agents_stay_in_sync() {
    use desktop_terminal::message::{Message as Panel, TerminalMessage as Term};

    let mut app = App::new().0;
    let main = window::Id::unique();
    app.register_window_ids(main, None);
    let _ = app.update(Surface::Workbench.message(Event::Open { backend: None, native_app: None }));
    let action = |action| Surface::Workbench.message(Event::Window(main, action));
    let mut first = project(
        "a",
        vec![
            session("a", "single", Process::Running),
            session("a", "batch-first", Process::Ready),
            session("a", "batch-second", Process::Disconnected),
            session("a", "connected", Process::Ready),
            session("a", "disconnected", Process::Disconnected),
        ],
    );
    let layout = first.active_layout;
    let panel = |event| action(Action::Panel("a".into(), layout, Panel::Terminal(event)));
    let single = first.tabs["single"].view_id;
    let anchor = first.tabs["connected"].view_id;
    let disconnected = first.tabs["disconnected"].view_id;
    assert!(first.new_layout());
    let parked_layout = first.active_layout;
    first.place_started(
        session("a", "parked", Process::Disconnected),
        parked_layout,
        first.panes.focused,
        None,
    );
    let parked = first.tabs["parked"].view_id;
    first.select("connected");
    let second = project("b", vec![session("b", "disconnected", Process::Disconnected)]);
    let second_view = second.tabs["disconnected"].view_id;
    app.cli_workbench.projects.insert("a".into(), first);
    app.cli_workbench.projects.insert("b".into(), second);
    app.cli_workbench.selected = Some("a".into());

    let _ = app.update(panel(Term::Close(single)));
    let _ = app.update(panel(Term::CloseTabs(anchor, TabCloseScope::Left)));
    let first = &app.cli_workbench.projects["a"];
    for id in ["single", "batch-first", "batch-second"] {
        assert!(!first.tabs.contains_key(id));
        assert!(app.cli_workbench.workspace.is_dismissed("a", id));
    }
    let _ = app.update(action(Action::SelectSession(key("a", "single"))));
    let first = &app.cli_workbench.projects["a"];
    assert_eq!(first.active_tab().map(|tab| tab.view_id), Some(anchor));

    let _ = app.update(action(Action::ClearProjectDisconnectedAgents("a".into())));
    let state = &app.cli_workbench;
    let first = &state.projects["a"];
    assert!(first.layout_with_tab(disconnected).is_none());
    assert!(first.layout_with_tab(parked).is_none());
    assert!(first.layout_panes(parked_layout).unwrap().is_empty());
    assert_eq!(first.layout_with_tab(anchor), Some(layout));
    assert!(state.projects["b"].layout_with_tab(second_view).is_some());
    assert!(state.projects["b"].tabs.contains_key("disconnected"));

    let _ = app.update(action(Action::ClearDisconnectedAgents));
    let state = &app.cli_workbench;
    assert!(state.projects["b"].layout_with_tab(second_view).is_none());
    assert!(state.disconnected_agents().next().is_none());
    for (project, id) in [("a", "disconnected"), ("a", "parked"), ("b", "disconnected")] {
        assert!(!state.projects[project].tabs.contains_key(id));
        assert!(state.workspace.is_dismissed(project, id));
    }
}

#[test]
fn workbench_recovery_desktop_reattaches_native_tabs_in_their_saved_panes() {
    use iced::widget::pane_grid::{Edge, Node, Target};

    let live = native_recovery_session();
    let temp = tempfile::tempdir().unwrap();
    let mut state = Workbench::default();
    let path = temp.path().join("workbench.json");
    state.workspace = workspace::Store::load(path.clone(), Surface::Workbench);
    let mut saved = Project::new("A".into(), "/projects/a".into());
    let mut shell = live.clone();
    shell.id = "shell".into();
    shell.target = CliWorkbenchTarget::Shell;
    state.workspace.merge_sessions("a", &mut saved, vec![shell, live.clone()]);
    saved.tabs.get_mut("native").unwrap().name = Some("Build".into());
    let pane = saved.panes.focused;
    assert!(saved.panes.dock_tab(pane, saved.tabs["native"].view_id, Target::Edge(Edge::Right)));
    let Node::Split { id, .. } = saved.panes.grid.layout() else { panic!("expected split") };
    saved.panes.grid.resize(*id, 0.42);
    saved.select("native");
    state.projects.insert("a".into(), saved);
    state.checkpoint_layout();

    state.workspace = workspace::Store::load(path, Surface::Workbench);
    let mut restored = Project::new("A".into(), "/projects/a".into());
    state.workspace.merge_sessions("a", &mut restored, vec![]);
    let tab = restored.active_tab().unwrap();
    assert_eq!(tab.name.as_deref(), Some("Build"));
    assert_eq!(tab.session.state, Process::Disconnected);
    let view_id = tab.view_id;
    let focused = restored.panes.focused;
    state.projects.insert("a".into(), restored);
    recovery::apply_snapshot(
        &mut state,
        "a",
        &recovery_snapshot(recovery_record(RecoveryStatus::Reopened), vec![live.clone()]),
    );

    let restored = &state.projects["a"];
    let tab = restored.active_tab().unwrap();
    assert_eq!(tab.session, live);
    assert!(!tab.missing);
    assert_eq!(tab.view_id, view_id);
    assert_eq!(tab.name.as_deref(), Some("Build"));
    assert_eq!(restored.tabs.len(), 2);
    assert_eq!(restored.panes.focused, focused);
    assert!(matches!(restored.panes.grid.layout(), Node::Split { ratio, .. } if *ratio == 0.42));
    assert!(tab.terminal.suppress_initial_focus);
    assert!(tab.recovery.as_ref().unwrap().previous_turn_interrupted);
}

#[test]
fn workbench_recovery_desktop_restores_acp_and_managed_codex_in_workbench() {
    let acp = session("a", "acp", Process::Ready);
    let mut managed = native_recovery_session();
    managed.id = "managed".into();
    managed.target = CliWorkbenchTarget::ManagedCodex { model: "provider/model".into() };

    for live in [acp, managed] {
        let mut record = recovery_record(RecoveryStatus::Ready);
        record.id.clone_from(&live.id);
        record.target.clone_from(&live.target);
        let pending = recovery_snapshot(record.clone(), vec![]);
        let mut workbench = Workbench::default();
        workbench.projects.insert("a".into(), project("a", vec![]));
        recovery::apply_snapshot(&mut workbench, "a", &pending);
        let restored = &workbench.projects["a"];
        let tab = &restored.tabs[&live.id];
        assert_eq!(tab.session.capabilities.terminal, live.capabilities.terminal);
        assert!(update::can_change_recovery(restored, tab, true));
        assert!(update::can_change_recovery(restored, tab, false));

        record.status = RecoveryStatus::Reopened;
        let reopened = recovery_snapshot(record, vec![live.clone()]);
        recovery::apply_snapshot(&mut workbench, "a", &reopened);
        assert_eq!(workbench.projects["a"].tabs[&live.id].session, live);

        let mut terminal = Workbench::terminal_ssh();
        terminal.projects.insert("a".into(), project("a", vec![]));
        recovery::apply_snapshot(&mut terminal, "a", &reopened);
        assert!(!terminal.projects["a"].tabs.contains_key(&live.id));
        if matches!(&live.target, CliWorkbenchTarget::Acp { .. }) {
            let project = terminal.projects.get_mut("a").unwrap();
            project.place_started(live.clone(), project.active_layout, project.panes.focused, None);
            let view = project.tabs[&live.id].view_id;
            project.merge_sessions(vec![]);
            recovery::apply_snapshot(&mut terminal, "a", &reopened);
            let restored = terminal.projects["a"].active_tab().unwrap();
            assert_eq!(restored.view_id, view);
            assert_eq!(restored.session, live);
            assert!(!restored.missing);
        }
    }
}

#[test]
fn workbench_recovery_desktop_failure_supports_retry_and_disable_until_closed() {
    let mut state = Workbench::default();
    let mut project = project("a", vec![native_recovery_session()]);
    project.merge_sessions(vec![]);
    project.tabs.get_mut("native").unwrap().name = Some("Build".into());
    let view_id = project.tabs["native"].view_id;
    state.projects.insert("a".into(), project);

    let mut record = recovery_record(RecoveryStatus::Unavailable);
    record.reason = Some(Reason::DirectoryUnavailable);
    recovery::apply_snapshot(&mut state, "a", &recovery_snapshot(record.clone(), vec![]));
    let project = state.projects.get_mut("a").unwrap();
    let tab = &project.tabs["native"];
    assert_eq!(tab.view_id, view_id);
    assert_eq!(tab.name.as_deref(), Some("Build"));
    assert_eq!(tab.recovery.as_ref().unwrap().reason, Some(Reason::DirectoryUnavailable));
    assert!(update::can_change_recovery(project, tab, true));
    assert!(update::can_change_recovery(project, tab, false));
    project.hide("native");
    state.finish_tab_close("a");
    record.auto_resume = false;
    recovery::apply_snapshot(&mut state, "a", &recovery_snapshot(record, vec![]));
    let project = &state.projects["a"];
    assert!(!project.tabs.contains_key("native"));
    assert!(project.active_tab().is_none());
}

#[test]
fn workbench_recovery_desktop_hides_disable_after_readiness_or_attempt_limit() {
    let live = session("a", "agent", Process::Ready);
    let mut record = recovery_record(RecoveryStatus::Starting);
    record.id.clone_from(&live.id);
    record.target.clone_from(&live.target);
    let mut state = Workbench::default();
    state.projects.insert("a".into(), project("a", vec![]));

    let starting = recovery_snapshot(record.clone(), vec![]);
    assert!(recovery::apply_snapshot(&mut state, "a", &starting));
    let project = &state.projects["a"];
    assert!(update::has_recovery_action(project, &project.tabs["agent"], false));

    let ready = recovery_snapshot(record.clone(), vec![live]);
    assert!(!recovery::apply_snapshot(&mut state, "a", &ready));
    let project = state.projects.get_mut("a").unwrap();
    assert!(!update::has_recovery_action(project, &project.tabs["agent"], false));
    project.merge_sessions(vec![]);

    record.status = RecoveryStatus::Ready;
    record.automatic_attempts_exhausted = true;
    let exhausted = recovery_snapshot(record, vec![]);
    assert!(!recovery::apply_snapshot(&mut state, "a", &exhausted));
    let project = &state.projects["a"];
    assert!(!update::has_recovery_action(project, &project.tabs["agent"], false));
    assert!(update::has_recovery_action(project, &project.tabs["agent"], true));
}

#[test]
fn workbench_recovery_desktop_pending_round_leaves_default_shell_pending() {
    let mut state = Workbench::default();
    let mut project = project("a", vec![]);
    project.layout_loaded = true;
    project.recovery_pending = true;
    state.default_shell_pending = true;
    state.selected = Some("a".into());
    state.projects.insert("a".into(), project);
    assert_eq!(update::start_default_shell(&mut state, window::Id::unique(), true).units(), 0);
    assert!(state.default_shell_pending);
    recovery::apply_snapshot(
        &mut state,
        "a",
        &recovery_snapshot(recovery_record(RecoveryStatus::Starting), vec![]),
    );
    assert_eq!(update::start_default_shell(&mut state, window::Id::unique(), true).units(), 0);
    assert!(!state.default_shell_pending);
    assert_eq!(state.projects["a"].active_tab().unwrap().session.id, "native");
}

#[test]
fn workbench_recovery_desktop_catalog_claim_is_background_once_and_fences_account_switches() {
    use gateway_endpoint::GatewayEndpoint;

    let current = update::Scope(GatewayEndpoint::new("localhost", 42617));
    let other = update::Scope(
        GatewayEndpoint::new("localhost", 42617)
            .with_user_id(vw_api_transport::id::UserId::new("another-user").unwrap()),
    );
    let mut app = App::new().0;
    let round = &mut app.cli_workbench.recovery_round;
    round.bind(current.clone());
    assert!(!round.begin_catalog());
    round.account_ready = true;
    assert!(round.begin_catalog());
    let original = round.generation;
    assert!(!round.begin_catalog());
    assert!(!round.accepts(&other, original));
    round.bind(other.clone());
    assert!(round.begin_catalog());
    assert!(!round.accepts(&current, original));
    round.bind(current.clone());
    assert!(round.begin_catalog());
    assert!(!round.accepts(&current, original));
    assert!(Surface::from_screen(app.navigation_tabs.screen).is_none());
}

fn workbench_recovery_desktop_gateway(
    responses: Vec<(&'static str, serde_json::Value)>,
) -> (vw_gateway_client::GatewayClient, std::thread::JoinHandle<Vec<(String, String)>>) {
    use std::io::{BufRead, BufReader, Read, Write};
    use std::net::TcpListener;
    use std::time::{Duration, Instant};

    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    listener.set_nonblocking(true).unwrap();
    let port = listener.local_addr().unwrap().port();
    let handle = std::thread::spawn(move || {
        responses.into_iter().map(|(status, response)| {
            let limit = Instant::now() + Duration::from_secs(5);
            let (mut stream, _) = loop {
                match listener.accept() {
                    Ok(connection) => break connection,
                    Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {
                        assert!(Instant::now() < limit, "expected workbench request");
                        std::thread::sleep(Duration::from_millis(5));
                    }
                    Err(error) => panic!("{error}"),
                }
            };
            stream.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
            let mut reader = BufReader::new(&mut stream);
            let mut request = String::new();
            reader.read_line(&mut request).unwrap();
            let mut length = 0;
            loop {
                let mut line = String::new();
                reader.read_line(&mut line).unwrap();
                if line == "\r\n" || line.is_empty() {
                    break;
                }
                if let Some(value) = line.to_ascii_lowercase().strip_prefix("content-length:") {
                    length = value.trim().parse().unwrap();
                }
            }
            let mut body = vec![0; length];
            reader.read_exact(&mut body).unwrap();
            let response = response.to_string();
            write!(stream,
                "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{response}",
                response.len()).unwrap();
            (request, String::from_utf8(body).unwrap())
        }).collect()
    });
    let client = vw_gateway_client::GatewayClient::new(gateway_endpoint::GatewayEndpoint::new(
        "127.0.0.1",
        port,
    ))
    .unwrap();
    (client, handle)
}

#[tokio::test]
async fn workbench_recovery_desktop_old_gateway_keeps_manual_reopen() {
    let (client, server) =
        workbench_recovery_desktop_gateway(vec![("404 Not Found", serde_json::Value::Null)]);
    let snapshot = recovery::load(&client, "a", Some(RecoveryAction::Automatic)).await;
    assert!(snapshot.recovery.is_none());
    assert_eq!(snapshot.retry_discovery, Some(false));
    assert_eq!(
        server.join().unwrap()[0].0,
        "GET /v1/cli-workbench/recovery?project=a HTTP/1.1\r\n"
    );

    let mut state = Workbench::default();
    state.terminal_available = true;
    let mut project = project("a", vec![native_recovery_session()]);
    project.merge_sessions(vec![]);
    state.projects.insert("a".into(), project);
    recovery::apply_snapshot(&mut state, "a", &snapshot);
    let project = &state.projects["a"];
    assert!(update::can_reopen(&state, project, &project.tabs["native"]));
}

#[tokio::test]
async fn workbench_recovery_desktop_automatic_uses_one_post_then_attaches_live_id() {
    use serde_json::json;
    let target = update::native_codex_target();
    let (client, server) = workbench_recovery_desktop_gateway(vec![
        (
            "200 OK",
            json!({"supported_targets": [target], "sessions": [recovery_record(RecoveryStatus::Ready)]}),
        ),
        (
            "200 OK",
            json!({"supported_targets": [target], "sessions": [recovery_record(RecoveryStatus::Attached)]}),
        ),
        ("200 OK", json!([native_recovery_session()])),
    ]);
    let snapshot = recovery::load(&client, "a", Some(RecoveryAction::Automatic)).await;
    assert_eq!(snapshot.live, vec![native_recovery_session()]);
    let requests = server.join().unwrap();
    assert_eq!(requests.iter().filter(|(request, _)| request.starts_with("POST ")).count(), 1);
    assert_eq!(
        serde_json::from_str::<serde_json::Value>(&requests[1].1).unwrap(),
        json!({"action": "automatic"})
    );
    assert_eq!(requests[2].0, "GET /v1/projects/a/cli-workbench/sessions HTTP/1.1\r\n");
}

#[tokio::test]
async fn workbench_recovery_desktop_attaches_ready_acp_without_another_post() {
    use serde_json::json;

    let live = session("a", "agent", Process::Ready);
    let mut record = recovery_record(RecoveryStatus::Reopened);
    record.id.clone_from(&live.id);
    record.target.clone_from(&live.target);
    let (client, server) = workbench_recovery_desktop_gateway(vec![
        ("200 OK", json!({"supported_targets": [&live.target], "sessions": [record]})),
        ("200 OK", json!([&live])),
    ]);

    let snapshot = recovery::load(&client, "a", Some(RecoveryAction::Automatic)).await;
    assert_eq!(snapshot.live, vec![live]);
    let requests = server.join().unwrap();
    assert_eq!(requests[0].0, "GET /v1/cli-workbench/recovery?project=a HTTP/1.1\r\n");
    assert_eq!(requests[1].0, "GET /v1/projects/a/cli-workbench/sessions HTTP/1.1\r\n");
}

#[test]
fn workbench_recovery_desktop_background_response_updates_workbench_without_navigation() {
    use vw_api_types::cli_workbench::CliWorkbenchProject;

    let mut app = App::new().0;
    let scope = update::Scope(crate::app::config::gateway_client_endpoint());
    let round = &mut app.cli_workbench.recovery_round;
    round.bind(scope.clone());
    round.account_ready = true;
    assert!(round.begin_catalog());
    let generation = round.generation;
    let screen = app.navigation_tabs.screen;
    let active_tab = app.navigation_tabs.active_tab_id.clone();
    let _ = recovery::update(
        &mut app,
        recovery::Event::Catalog(
            generation,
            Ok(vec![CliWorkbenchProject {
                id: "a".into(),
                name: "A".into(),
                directory: "/projects/a".into(),
                sessions: vec![],
            }]),
        ),
    );
    let snapshot = recovery_snapshot(
        recovery_record(RecoveryStatus::Attached),
        vec![native_recovery_session()],
    );
    let _ = recovery::update(
        &mut app,
        recovery::Event::Snapshot(generation.wrapping_sub(1), "a".into(), snapshot.clone()),
    );
    assert!(app.cli_workbench.projects["a"].tabs.is_empty());
    app.shutdown_requested = true;
    let _ = recovery::update(
        &mut app,
        recovery::Event::Snapshot(generation, "a".into(), snapshot.clone()),
    );
    assert!(app.cli_workbench.projects["a"].tabs.is_empty());
    app.shutdown_requested = false;

    let _ = recovery::update(&mut app, recovery::Event::Snapshot(generation, "a".into(), snapshot));
    assert_eq!(app.cli_workbench.projects["a"].tabs["native"].session, native_recovery_session());
    assert!(app.cli_workbench.selected.is_none());
    let _ = terminal::output(
        &mut app.cli_workbench,
        window::Id::unique(),
        key("a", "native"),
        iced::widget::Id::unique(),
        0,
        Err(CliWorkbenchError {
            code: vw_api_types::cli_workbench::CliWorkbenchErrorCode::NotFound,
            message: "old terminal attachment".into(),
        }),
        false,
    );
    assert_eq!(app.cli_workbench.projects["a"].tabs["native"].session.state, Process::Running);
    assert!(screen == app.navigation_tabs.screen);
    assert_eq!(active_tab, app.navigation_tabs.active_tab_id);
}

#[test]
fn workbench_recovery_desktop_late_live_snapshot_does_not_undo_stop() {
    let live = native_recovery_session();
    let mut state = Workbench::default();
    state.projects.insert("a".into(), project("a", vec![live.clone()]));
    let attached = recovery_snapshot(recovery_record(RecoveryStatus::Attached), vec![live.clone()]);
    recovery::apply_snapshot(&mut state, "a", &attached);
    let tab = state.projects.get_mut("a").unwrap().tabs.get_mut("native").unwrap();
    assert!(tab.begin_stop());
    tab.finish_stop(Ok(CliWorkbenchSession { state: Process::Exited, ..live }));
    recovery::apply_snapshot(&mut state, "a", &attached);
    let project = state.projects.get_mut("a").unwrap();
    project.merge_sessions(vec![]);
    let tab = &project.tabs["native"];
    assert_eq!(tab.session.state, Process::Exited);
    assert_eq!(tab.recovery.as_ref().unwrap().status, RecoveryStatus::Stopped);
    assert!(!tab.hidden);
    assert!(!update::can_change_recovery(project, tab, true));
    assert!(!update::can_change_recovery(project, tab, false));
}

async fn apply_launch_outputs(app: &mut App, task: Task<Message>) {
    use iced::futures::StreamExt;

    let mut actions = iced_runtime::task::into_stream(task).expect("launch request");
    while let Some(action) = actions.next().await {
        if let iced_runtime::Action::Output(message) = action {
            let _ = app.update(message);
        }
    }
}

#[tokio::test]
async fn dock_and_resource_terminals_share_agent_launch_and_keep_separate_acp_drafts() {
    use crate::app::resource_tabs::{self, Event as Resource};
    use crate::app::state::{LayoutPreference, WorkResourceMode, WorkspaceMode};
    use desktop_chat_input::input_panel::slice_message::Message as Input;
    use serde_json::json;
    use vw_api_acp_model::acp_model_source::{AcpModelSource as Source, AcpModelSourceCapability};
    use vw_api_types::cli_workbench::StartCliWorkbenchSession;

    let (_lock, home, _guard) = crate::app::config::desktop_test_gateway::temp_home();
    let mut app = App::new().0;
    let main = setup_agent_launch(&mut app, Surface::Terminal);
    app.navigation_mode.workspace_mode = WorkspaceMode::Work;
    app.mobile_layout.select(LayoutPreference::Desktop);
    let directory = home.path().to_string_lossy().into_owned();
    app.navigation_tabs.project_path = Some(directory.clone());
    app.terminal_ssh.terminal_directory = Some(directory.clone());
    app.terminal_ssh.projects.get_mut("a").unwrap().directory = directory.clone();
    let dock = app.terminal.active_group();
    let _ = app.update(resource_tabs::message(Resource::New));
    let WorkResourceMode::Dynamic(id) = app.navigation_workspace.work_resource_mode else {
        panic!("expected a new resource tab");
    };
    let _ = app.update(resource_tabs::message(Resource::OpenTerminal(id)));
    let resource = app.terminal.resource_group().unwrap();
    assert_ne!(dock, resource);

    let state = &mut app.terminal_ssh;
    state.terminal_available = true;
    state.native_apps.push(CliWorkbenchNativeApp {
        id: CODEX_APP_ID.into(),
        name: "Codex".into(),
        supports_initial_prompt: true,
        supports_continue: false,
    });
    state.agents = serde_json::from_value(json!([{
        "key": "acp-codex", "label": "Codex", "runtime": {"kind": "acp", "backend": "codex"}
    }]))
    .unwrap();
    state.agents[0].sources = [Source::CliLocal, Source::SessionModel]
        .map(|source| AcpModelSourceCapability::Supported { source })
        .into();
    let choices = view::launch_choices(state, crate::app::i18n::I18n::new(Default::default()));
    assert_eq!(choices.len(), 2);
    let target = choices[1].target.clone();
    assert_eq!(target, CliWorkbenchTarget::Acp { agent: "acp-codex".into() });
    assert_eq!(update::agent_launch_modes(state, &target, false), WorkbenchTaskMode::ALL);
    let generation = state.scope_generation;
    let event = |action| Surface::Terminal.message(Event::Window(main, action));
    let response = |action| Surface::Terminal.message(Event::Response(main, generation, action));
    let model = "provider/family/model";
    for (group, session_id, source, letter) in
        [(dock, "dock", Source::CliLocal, 'd'), (resource, "resource", Source::SessionModel, 'r')]
    {
        let mut live = session("a", session_id, Process::Ready);
        live.directory.clone_from(&directory);
        live.acp_model_source = Some(source);
        if source == Source::SessionModel {
            live.acp_model = Some(model.into());
            live.reasoning_effort = Some(vw_api_types::ReasoningEffortDto::High);
        }
        let (client, server) = workbench_recovery_desktop_gateway(vec![("200 OK", json!(live))]);
        app.terminal_ssh.client = Some(client);
        let pane = app.terminal_ssh.projects["a"].layout_panes(group).unwrap().focused;
        let in_group = |action| Message::TerminalGroup(group, Box::new(event(action)));
        let _ = app.update(in_group(Action::Start("a".into(), group, target.clone(), pane)));
        let epoch = app.terminal_ssh.agent_launch_epoch;
        let _ = app.update(response(Action::LaunchRecoveryTargets(epoch, vec![])));
        let _ = app.update(event(Action::LaunchMode(WorkbenchTaskMode::Acp(source))));
        if source == Source::SessionModel {
            use launch_models::Action as Picker;
            let _ =
                app.update(response(Action::LaunchModelsLoaded(epoch, Ok(launch_catalog(model)))));
            let pick = |action| event(Action::LaunchModel(action));
            let _ = app.update(pick(Picker::Open));
            let _ = app.update(pick(Picker::Search("family".into())));
            let _ = app.update(pick(Picker::Model {
                provider_id: "unknown".into(),
                model: "family/model".into(),
            }));
            assert_eq!(app.update(event(Action::Confirm)).units(), 0);
            let _ = app.update(pick(Picker::Model {
                provider_id: "provider".into(),
                model: "family/model".into(),
            }));
            let _ =
                app.update(pick(Picker::Reasoning(Some(vw_api_types::ReasoningEffortDto::High))));
            let _ = app.update(pick(Picker::Close));
        }
        let start = app.update(event(Action::Confirm));
        apply_launch_outputs(&mut app, start).await;
        let requests = server.join().unwrap();
        let request: StartCliWorkbenchSession = serde_json::from_str(&requests[0].1).unwrap();
        assert_eq!(request.target, target);
        let options = request.acp.unwrap();
        assert_eq!(options.model_source, source);
        assert_eq!(
            options.reasoning_effort,
            (source == Source::SessionModel).then_some(vw_api_types::ReasoningEffortDto::High)
        );
        assert_eq!(options.model.as_deref(), (source == Source::SessionModel).then_some(model));
        let tab = &app.terminal_ssh.projects["a"].tabs[session_id];
        let i18n = desktop_i18n::I18n::new(config_ui::DesktopLocale::SimplifiedChinese);
        assert_eq!(
            composer::client_model(i18n, tab),
            (source == Source::SessionModel).then_some((model, "高"))
        );
        assert!(terminal_gateway_view(&app, group, group == resource).is_some());
        let edit = text_editor::Action::Edit(text_editor::Edit::Insert(letter));
        let input = composer_context::Action::Input(Input::InputEditorAction(edit));
        let _ = app.update(in_group(Action::ReplyInput(key("a", session_id), input)));
    }
    let project = &app.terminal_ssh.projects["a"];
    assert_eq!(project.layout_active_tab(dock).unwrap().reply.text(), "d");
    assert_eq!(project.layout_active_tab(resource).unwrap().reply.text(), "r");
    assert!(!Surface::Terminal.has_visible_terminal(&app));
}

#[tokio::test]
async fn workbench_recovery_project_terminal_launches_from_local_shell() {
    use serde_json::json;
    use vw_api_types::cli_workbench::StartCliWorkbenchSession;

    let codex = update::native_codex_target();
    let claude = CliWorkbenchTarget::NativeCli { app_id: "claude-code".into() };
    let claude_session = CliWorkbenchSession {
        id: "claude".into(),
        target: claude.clone(),
        ..native_recovery_session()
    };
    let (client, server) = workbench_recovery_desktop_gateway(vec![
        ("200 OK", json!({"supported_targets": [&codex], "sessions": []})),
        ("200 OK", json!(native_recovery_session())),
        ("200 OK", json!({"supported_targets": [&codex], "sessions": []})),
        ("200 OK", json!(claude_session)),
    ]);

    let mut app = App::new().0;
    let main = setup_agent_launch(&mut app, Surface::Terminal);
    let state = &mut app.terminal_ssh;
    state.client = Some(client);
    state.terminal_available = true;
    state.projects.get_mut("a").unwrap().layout_loaded = true;
    assert!(app.terminal.new_group());
    let group = app.terminal.active_group();
    app.terminal_ssh.sync_terminal_group(Some("/projects/a"), &app.terminal, None);
    assert!(!app.terminal_ssh.terminal_ssh_visible(Some("/projects/a"), group));
    let i18n = crate::app::i18n::I18n::new(app.general_settings.desktop_locale);
    let choices = view::launch_choices(&app.terminal_ssh, i18n);
    assert_eq!(choices.len(), 1);
    assert_eq!(choices[0].target, CliWorkbenchTarget::Shell);

    app.terminal_ssh.native_apps = vec![
        CliWorkbenchNativeApp {
            id: CODEX_APP_ID.into(),
            name: "Codex".into(),
            supports_initial_prompt: true,
            supports_continue: true,
        },
        CliWorkbenchNativeApp {
            id: "claude-code".into(),
            name: "Claude".into(),
            supports_initial_prompt: true,
            supports_continue: false,
        },
    ];
    let choices = view::launch_choices(&app.terminal_ssh, i18n);
    let pane = app.terminal_ssh.projects["a"].panes.focused;
    let event = |action| Surface::Terminal.message(Event::Window(main, action));
    let select = |target: &CliWorkbenchTarget| {
        let choice = choices.iter().find(|choice| &choice.target == target).unwrap();
        event(Action::Start("a".into(), group, choice.target.clone(), pane))
    };
    let launch = app.update(select(&codex));
    assert_eq!(app.update(event(Action::Confirm)).units(), 0);
    apply_launch_outputs(&mut app, launch).await;
    assert!(matches!(
        &app.terminal_ssh.dialog,
        Some(Dialog::LaunchAgent(dialog))
            if dialog.project == "a" && dialog.layout == group
                && dialog.auto_resume && dialog.supports_auto_resume(&codex)
    ));
    let start = app.update(event(Action::Confirm));

    assert!(app.terminal.select_group(1));
    app.terminal_ssh.sync_terminal_group(Some("/projects/a"), &app.terminal, None);
    apply_launch_outputs(&mut app, start).await;
    assert!(terminal_gateway_view(&app, app.terminal.active_group(), false).is_none());

    assert!(app.terminal.select_group(group));
    app.terminal_ssh.sync_terminal_group(Some("/projects/a"), &app.terminal, None);
    assert_eq!(app.terminal_ssh.projects["a"].active_tab().unwrap().session.id, "native");
    assert!(terminal_gateway_view(&app, app.terminal.active_group(), false).is_some());
    let _ = app.update(Surface::Terminal.message(Event::Window(main, Action::ShowLocalTerminal)));
    assert!(terminal_gateway_view(&app, app.terminal.active_group(), false).is_none());
    assert!(terminal_gateway_tabs(&app, app.terminal.active_group()).is_some());

    let launch = app.update(select(&claude));
    apply_launch_outputs(&mut app, launch).await;
    assert!(matches!(&app.terminal_ssh.dialog, Some(Dialog::LaunchAgent(dialog))
        if dialog.target == claude && dialog.mode == WorkbenchTaskMode::Tui));
    let start = app.update(event(Action::Confirm));
    apply_launch_outputs(&mut app, start).await;
    let requests = server.join().unwrap();
    assert_eq!(requests[0].0, "GET /v1/cli-workbench/recovery?project=a HTTP/1.1\r\n");
    assert_eq!(requests[2].0, requests[0].0);
    for (request, target, auto_resume) in
        [(&requests[1], codex, true), (&requests[3], claude, false)]
    {
        assert_eq!(request.0, "POST /v1/projects/a/cli-workbench/sessions HTTP/1.1\r\n");
        let body: StartCliWorkbenchSession = serde_json::from_str(&request.1).unwrap();
        assert_eq!(body.target, target);
        assert_eq!(body.auto_resume, auto_resume);
    }
    assert_eq!(app.terminal_ssh.projects["a"].active_tab().unwrap().session.id, "claude");

    assert!(app.terminal.close_group(group));
    app.terminal_ssh.sync_terminal_group(Some("/projects/a"), &app.terminal, Some(group));
    let detached = &app.terminal_ssh.projects["a"].tabs["native"];
    assert!(detached.hidden);
    assert_eq!(detached.session.state, Process::Running);
}

#[test]
fn workbench_recovery_project_terminal_preserves_stable_id_and_project_layout() {
    use vw_api_types::cli_workbench::{CliWorkbenchProject, CliWorkbenchProjects};

    let temp = tempfile::tempdir().unwrap();
    let path = temp.path().join("terminal-ssh.json");
    let mut state = Workbench::terminal_ssh();
    state.workspace = workspace::Store::load(path.clone(), Surface::Terminal);
    let live = native_recovery_session();
    let mut saved = Project::new("A".into(), "/projects/a".into());
    state.workspace.restore_project("a", &mut saved);
    saved.new_layout();
    let group = saved.active_layout;
    let pane = saved.panes.focused;
    assert!(saved.place_started(live.clone(), group, pane, None));
    saved.tabs.get_mut("native").unwrap().name = Some("Build".into());
    saved.selected_gateway_layouts.insert(group);
    state.projects.insert("a".into(), saved);
    state.checkpoint_layout();

    state = Workbench::terminal_ssh();
    state.workspace = workspace::Store::load(path, Surface::Terminal);
    let mut other_agent = live.clone();
    other_agent.id = "elsewhere".into();
    let snapshot = |selected: &str, a_sessions: Vec<CliWorkbenchSession>| CliWorkbenchProjects {
        preferred_project: Some(selected.into()),
        terminal_available: true,
        projects: vec![
            CliWorkbenchProject {
                id: "a".into(),
                name: "A".into(),
                directory: "/projects/a".into(),
                sessions: a_sessions,
            },
            CliWorkbenchProject {
                id: "b".into(),
                name: "B".into(),
                directory: "/projects/b".into(),
                sessions: vec![CliWorkbenchSession {
                    project_id: "b".into(),
                    directory: "/projects/b".into(),
                    ..ssh_session("ssh", Some(SshSessionSurface::Terminal))
                }],
            },
        ],
    };
    update::apply_projects(&mut state, snapshot("b", vec![other_agent.clone()]), true);
    assert_eq!(state.selected.as_deref(), Some("b"));
    assert!(state.projects["b"].tabs.contains_key("ssh"));
    let placeholder = state.projects["a"].active_tab().unwrap();
    let view_id = placeholder.view_id;
    assert!(placeholder.missing);
    assert_eq!(placeholder.session.id, "native");
    assert!(!state.projects["a"].tabs.contains_key("elsewhere"));

    let mut failure = recovery_record(RecoveryStatus::Unavailable);
    failure.reason = Some(Reason::MissingReference);
    recovery::apply_snapshot(&mut state, "a", &recovery_snapshot(failure, vec![]));
    let tab = state.projects["a"].active_tab().unwrap();
    assert_eq!(tab.view_id, view_id);
    assert_eq!(tab.recovery.as_ref().unwrap().reason, Some(Reason::MissingReference));
    assert_eq!(state.selected.as_deref(), Some("b"));

    recovery::apply_snapshot(
        &mut state,
        "a",
        &recovery_snapshot(recovery_record(RecoveryStatus::Reopened), vec![live.clone()]),
    );
    update::apply_projects(&mut state, snapshot("a", vec![live, other_agent]), true);
    let project = &state.projects["a"];
    assert_eq!(state.selected.as_deref(), Some("a"));
    assert_eq!(project.active_layout, group);
    assert!(project.selected_gateway_layouts.contains(&group));
    let tab = project.active_tab().unwrap();
    assert_eq!(tab.view_id, view_id);
    assert_eq!(tab.session.id, "native");
    assert_eq!(tab.session.state, Process::Running);
    assert_eq!(tab.name.as_deref(), Some("Build"));
    assert!(!tab.missing);
    assert_eq!(project.tabs.len(), 1);
}

#[tokio::test]
async fn cli_workbench_agent_launch_remembers_mode_and_client_model_across_agents_and_bootstrap() {
    use gateway_desktop_settings::WORKBENCH_AGENT_LAUNCH_PREF_KEY;
    use launch_models::Action as Picker;
    use serde_json::json;
    use vw_api_acp_model::acp_model_source::{AcpModelSource as Source, AcpModelSourceCapability};
    use vw_api_types::cli_workbench::StartCliWorkbenchSession;

    let configure_catalog = |state: &mut Workbench| {
        state.terminal_available = true;
        state.native_apps = vec![
            CliWorkbenchNativeApp {
                id: "codex".into(),
                name: "Codex".into(),
                supports_initial_prompt: true,
                supports_continue: true,
            },
            CliWorkbenchNativeApp {
                id: "claude".into(),
                name: "Claude".into(),
                supports_initial_prompt: true,
                supports_continue: true,
            },
        ];
        state.agents = serde_json::from_value(json!([
            {"key": "acp-codex", "label": "Codex", "runtime": {"kind": "acp", "backend": "codex"}},
            {"key": "acp-claude", "label": "Claude", "runtime": {"kind": "acp", "backend": "claude-code"}}
        ]))
        .unwrap();
        let capabilities: Vec<_> = [Source::CliLocal, Source::SessionModel]
            .into_iter()
            .map(|source| AcpModelSourceCapability::Supported { source })
            .collect();
        state.agents[0].sources.clone_from(&capabilities);
        state.agents[1].sources = capabilities;
    };

    let mut app = App::new().0;
    let main = setup_agent_launch(&mut app, Surface::Workbench);
    configure_catalog(&mut app.cli_workbench);
    let generation = app.cli_workbench.scope_generation;
    let layout = app.cli_workbench.projects["a"].active_layout;
    let pane = app.cli_workbench.projects["a"].panes.focused;
    let codex = CliWorkbenchTarget::Acp { agent: "acp-codex".into() };
    let claude = CliWorkbenchTarget::Acp { agent: "acp-claude".into() };
    let model = "deepseek/deepseek-flash";
    let event = |action| Surface::Workbench.message(Event::Window(main, action));
    let response = |action| Surface::Workbench.message(Event::Response(main, generation, action));

    let mut codex_client_session = session("a", "codex-client", Process::Ready);
    codex_client_session.acp_model_source = Some(Source::SessionModel);
    codex_client_session.acp_model = Some(model.into());
    codex_client_session.reasoning_effort = Some(vw_api_types::ReasoningEffortDto::High);
    let mut codex_tui_session = session("a", "codex-tui", Process::Running);
    codex_tui_session.target = update::native_codex_target();
    codex_tui_session.capabilities.terminal = true;
    let mut claude_native_acp = session("a", "claude-acp", Process::Ready);
    claude_native_acp.target = claude.clone();
    claude_native_acp.acp_model_source = Some(Source::CliLocal);

    let (client, server) = workbench_recovery_desktop_gateway(vec![
        ("200 OK", json!(codex_client_session)),
        ("200 OK", json!(codex_tui_session)),
        ("200 OK", json!(claude_native_acp)),
    ]);
    app.cli_workbench.client = Some(client);

    // 1. Launch Codex with CLIENT_ACP + client model + High reasoning effort.
    let _ = app.update(event(Action::Start("a".into(), layout, codex.clone(), pane)));
    let epoch = app.cli_workbench.agent_launch_epoch;
    let _ = app.update(response(Action::LaunchRecoveryTargets(epoch, vec![])));
    let _ = app.update(response(Action::LaunchModelsLoaded(epoch, Ok(launch_catalog(model)))));
    let _ = app.update(event(Action::LaunchModel(Picker::Open)));
    let _ = app.update(event(Action::LaunchModel(Picker::Model {
        provider_id: "deepseek".into(),
        model: "deepseek-flash".into(),
    })));
    let _ = app.update(event(Action::LaunchModel(Picker::Reasoning(Some(
        vw_api_types::ReasoningEffortDto::High,
    )))));
    let _ = app.update(event(Action::LaunchModel(Picker::Close)));
    let start = app.update(event(Action::Confirm));
    apply_launch_outputs(&mut app, start).await;

    // 2. Open Codex again: mode & client model are remembered; cancelling does not overwrite.
    let _ = app.update(event(Action::Start("a".into(), layout, codex.clone(), pane)));
    let epoch = app.cli_workbench.agent_launch_epoch;
    let _ = app.update(response(Action::LaunchRecoveryTargets(epoch, vec![])));
    let _ = app.update(response(Action::LaunchModelsLoaded(epoch, Ok(launch_catalog(model)))));
    let Some(Dialog::LaunchAgent(dialog)) = &app.cli_workbench.dialog else {
        panic!("expected launch dialog");
    };
    assert_eq!(dialog.mode, WorkbenchTaskMode::CLIENT_ACP);
    let (resolved_target, resolved_acp) =
        update::agent_launch_options(&app.cli_workbench, dialog).unwrap();
    assert_eq!(resolved_target, codex);
    let resolved_acp = resolved_acp.unwrap();
    assert_eq!(resolved_acp.model_source, Source::SessionModel);
    assert_eq!(resolved_acp.model.as_deref(), Some(model));
    assert_eq!(resolved_acp.reasoning_effort, Some(vw_api_types::ReasoningEffortDto::High));
    let _ = app.update(event(Action::LaunchMode(WorkbenchTaskMode::NATIVE_ACP)));
    let _ = app.update(event(Action::Dismiss));

    // 3. Reopen Codex: still remembers CLIENT_ACP; switch to TUI and confirm.
    let _ = app.update(event(Action::Start("a".into(), layout, codex.clone(), pane)));
    let epoch = app.cli_workbench.agent_launch_epoch;
    let _ = app.update(response(Action::LaunchRecoveryTargets(epoch, vec![])));
    let _ = app.update(response(Action::LaunchModelsLoaded(epoch, Ok(launch_catalog(model)))));
    assert!(matches!(
        &app.cli_workbench.dialog,
        Some(Dialog::LaunchAgent(dialog)) if dialog.mode == WorkbenchTaskMode::CLIENT_ACP
    ));
    let _ = app.update(event(Action::LaunchMode(WorkbenchTaskMode::Tui)));
    let start = app.update(event(Action::Confirm));
    apply_launch_outputs(&mut app, start).await;

    // 4. Reopen Codex: remembers TUI, and switching back to CLIENT_ACP still remembers client model.
    let _ = app.update(event(Action::Start("a".into(), layout, codex.clone(), pane)));
    let epoch = app.cli_workbench.agent_launch_epoch;
    let _ = app.update(response(Action::LaunchRecoveryTargets(epoch, vec![])));
    let _ = app.update(response(Action::LaunchModelsLoaded(epoch, Ok(launch_catalog(model)))));
    assert!(matches!(
        &app.cli_workbench.dialog,
        Some(Dialog::LaunchAgent(dialog)) if dialog.mode == WorkbenchTaskMode::Tui
    ));
    let _ = app.update(event(Action::LaunchMode(WorkbenchTaskMode::CLIENT_ACP)));
    let Some(Dialog::LaunchAgent(dialog)) = &app.cli_workbench.dialog else {
        panic!("expected launch dialog");
    };
    let (_, resolved_acp) = update::agent_launch_options(&app.cli_workbench, dialog).unwrap();
    assert_eq!(resolved_acp.unwrap().model.as_deref(), Some(model));
    let _ = app.update(event(Action::Dismiss));

    // 5. Open Claude for the first time: falls back to last mode (TUI), then save NATIVE_ACP for Claude.
    let _ = app.update(event(Action::Start("a".into(), layout, claude.clone(), pane)));
    let epoch = app.cli_workbench.agent_launch_epoch;
    let _ = app.update(response(Action::LaunchRecoveryTargets(epoch, vec![])));
    let _ = app.update(response(Action::LaunchModelsLoaded(epoch, Ok(launch_catalog(model)))));
    assert!(matches!(
        &app.cli_workbench.dialog,
        Some(Dialog::LaunchAgent(dialog)) if dialog.mode == WorkbenchTaskMode::Tui
    ));
    let _ = app.update(event(Action::LaunchMode(WorkbenchTaskMode::NATIVE_ACP)));
    let start = app.update(event(Action::Confirm));
    apply_launch_outputs(&mut app, start).await;

    let requests = server.join().unwrap();
    assert_eq!(requests.len(), 3);
    let first_req: StartCliWorkbenchSession = serde_json::from_str(&requests[0].1).unwrap();
    assert_eq!(first_req.target, codex);
    assert_eq!(first_req.acp.as_ref().unwrap().model.as_deref(), Some(model));
    let second_req: StartCliWorkbenchSession = serde_json::from_str(&requests[1].1).unwrap();
    assert_eq!(second_req.target, update::native_codex_target());
    let third_req: StartCliWorkbenchSession = serde_json::from_str(&requests[2].1).unwrap();
    assert_eq!(third_req.target, claude);
    assert_eq!(third_req.acp.as_ref().unwrap().model_source, Source::CliLocal);

    // 6. Codex keeps TUI while Claude keeps NATIVE_ACP, and bootstrap config restores both.
    let scope =
        crate::app::config::preferences_scope(&crate::app::config::gateway_client_endpoint());
    let saved = serde_json::to_value(&app.cli_workbench.launch_preferences[&scope]).unwrap();

    let mut restored = App::new().0;
    restored.apply_bootstrap_app_config(json!({ (WORKBENCH_AGENT_LAUNCH_PREF_KEY): saved }));
    let restored_main = setup_agent_launch(&mut restored, Surface::Workbench);
    configure_catalog(&mut restored.cli_workbench);
    let restored_gen = restored.cli_workbench.scope_generation;
    let restored_event = |action| Surface::Workbench.message(Event::Window(restored_main, action));
    let restored_resp =
        |action| Surface::Workbench.message(Event::Response(restored_main, restored_gen, action));

    let _ = restored.update(restored_event(Action::Start("a".into(), layout, codex.clone(), pane)));
    let epoch = restored.cli_workbench.agent_launch_epoch;
    let _ = restored.update(restored_resp(Action::LaunchRecoveryTargets(epoch, vec![])));
    let _ = restored
        .update(restored_resp(Action::LaunchModelsLoaded(epoch, Ok(launch_catalog(model)))));
    assert!(matches!(
        &restored.cli_workbench.dialog,
        Some(Dialog::LaunchAgent(dialog)) if dialog.mode == WorkbenchTaskMode::Tui
    ));
    let _ = restored.update(restored_event(Action::LaunchMode(WorkbenchTaskMode::CLIENT_ACP)));
    let Some(Dialog::LaunchAgent(dialog)) = &restored.cli_workbench.dialog else {
        panic!("expected restored codex dialog");
    };
    let (_, acp) = update::agent_launch_options(&restored.cli_workbench, dialog).unwrap();
    assert_eq!(acp.unwrap().model.as_deref(), Some(model));
    let _ = restored.update(restored_event(Action::Dismiss));

    let _ = restored.update(restored_event(Action::Start("a".into(), layout, claude, pane)));
    assert!(matches!(
        &restored.cli_workbench.dialog,
        Some(Dialog::LaunchAgent(dialog)) if dialog.mode == WorkbenchTaskMode::NATIVE_ACP
    ));
}

#[tokio::test]
async fn duplicate_tab_and_layout_clone_configs_without_dialog_and_insert_adjacently() {
    use desktop_terminal::message::{Message as Panel, TerminalMessage as Term};
    use iced::widget::pane_grid::Direction;
    use serde_json::json;
    use vw_api_acp_model::acp_model_source::{AcpModelSource as Source, AcpModelSourceCapability};
    use vw_api_types::cli_workbench::{CliWorkbenchRecovery, StartCliWorkbenchSession};

    let mut app = App::new().0;
    let main = setup_agent_launch(&mut app, Surface::Workbench);
    app.cli_workbench.terminal_available = true;
    app.cli_workbench.native_apps = vec![CliWorkbenchNativeApp {
        id: "agy".into(),
        name: "Antigravity".into(),
        supports_initial_prompt: false,
        supports_continue: true,
    }];
    app.cli_workbench.agents = serde_json::from_value(json!([
        {"key": "acp-codex", "label": "Codex", "runtime": {"kind": "acp", "backend": "codex"}}
    ]))
    .unwrap();
    app.cli_workbench.agents[0].sources = [Source::CliLocal, Source::SessionModel]
        .into_iter()
        .map(|source| AcpModelSourceCapability::Supported { source })
        .collect();

    let generation = app.cli_workbench.scope_generation;
    let event = |action| Surface::Workbench.message(Event::Window(main, action));
    let model = "deepseek/deepseek-flash";

    let mut shell_orig = session("a", "shell-1", Process::Running);
    shell_orig.target = CliWorkbenchTarget::Shell;
    shell_orig.capabilities.terminal = true;

    let mut agy_orig = session("a", "agy-1", Process::Running);
    agy_orig.target = CliWorkbenchTarget::NativeCli { app_id: "agy".into() };
    agy_orig.capabilities.terminal = true;

    let mut codex_orig = session("a", "codex-1", Process::Ready);
    codex_orig.target = CliWorkbenchTarget::Acp { agent: "acp-codex".into() };
    codex_orig.acp_model_source = Some(Source::SessionModel);
    codex_orig.acp_model = Some(model.into());
    codex_orig.reasoning_effort = Some(vw_api_types::ReasoningEffortDto::High);

    let (shell_view, agy_view, left_pane) = {
        let project = app.cli_workbench.projects.get_mut("a").unwrap();
        let left_pane = project.panes.focused;
        project.place_started(shell_orig.clone(), 1, left_pane, None);
        project.tabs.get_mut("shell-1").unwrap().name = Some("后端终端".into());
        project.place_started(agy_orig.clone(), 1, left_pane, None);
        project.place_started(codex_orig.clone(), 1, left_pane, Some(Direction::Right));
        project.layout_names.insert(1, "主分屏组".into());
        assert!(project.new_layout());
        assert!(project.select_layout(1));
        (project.tabs["shell-1"].view_id, project.tabs["agy-1"].view_id, left_pane)
    };

    let mut shell_dup = shell_orig.clone();
    shell_dup.id = "shell-dup".into();

    let mut layout_shell = shell_orig.clone();
    layout_shell.id = "layout-shell-1".into();
    let mut layout_shell_2 = shell_orig.clone();
    layout_shell_2.id = "layout-shell-2".into();
    let mut layout_agy = agy_orig.clone();
    layout_agy.id = "layout-agy".into();
    let mut layout_codex = codex_orig.clone();
    layout_codex.id = "layout-codex".into();

    let (client, server) = workbench_recovery_desktop_gateway(vec![
        ("200 OK", json!(shell_dup)),
        (
            "200 OK",
            json!(CliWorkbenchRecovery {
                supported_targets: vec![codex_orig.target.clone()],
                sessions: vec![],
            }),
        ),
        ("200 OK", json!(layout_shell)),
        ("200 OK", json!(layout_shell_2)),
        ("200 OK", json!(layout_agy)),
        ("200 OK", json!(layout_codex)),
    ]);
    app.cli_workbench.client = Some(client);

    let dup_tab_task = app.update(event(Action::Panel(
        "a".into(),
        1,
        Panel::Terminal(Term::Duplicate(shell_view)),
    )));
    assert!(app.cli_workbench.dialog.is_none());
    apply_launch_outputs(&mut app, dup_tab_task).await;

    {
        let project = &app.cli_workbench.projects["a"];
        let shell_dup_view = project.tabs["shell-dup"].view_id;
        assert_eq!(
            project.panes.grid.get(left_pane).unwrap().tabs,
            vec![shell_view, shell_dup_view, agy_view]
        );
        assert_eq!(project.panes.grid.get(left_pane).unwrap().active_id, Some(shell_dup_view));
        assert_eq!(project.tabs["shell-dup"].name.as_deref(), Some("后端终端"));
    }

    let dup_layout_task = app.update(event(Action::DuplicateLayout("a".into(), 1)));
    assert!(app.cli_workbench.dialog.is_none());
    {
        let project = &app.cli_workbench.projects["a"];
        assert_eq!(project.layout_order, vec![1, 3, 2]);
        assert_eq!(project.active_layout, 3);
        assert_eq!(project.layout_names.get(&3).map(String::as_str), Some("主分屏组"));
    }
    apply_launch_outputs(&mut app, dup_layout_task).await;

    {
        let project = &app.cli_workbench.projects["a"];
        assert_eq!(project.active_layout, 3);
        assert_eq!(project.panes.grid.len(), 2);
        assert_eq!(project.tabs["layout-shell-1"].name.as_deref(), Some("后端终端"));
        assert_eq!(project.tabs["layout-shell-2"].name.as_deref(), Some("后端终端"));
    }

    let requests = server.join().unwrap();
    assert_eq!(requests.len(), 6);
    let first_req: StartCliWorkbenchSession = serde_json::from_str(&requests[0].1).unwrap();
    assert_eq!(first_req.target, CliWorkbenchTarget::Shell);
    let agy_req: StartCliWorkbenchSession = serde_json::from_str(&requests[4].1).unwrap();
    assert_eq!(agy_req.target, CliWorkbenchTarget::NativeCli { app_id: "agy".into() });
    let codex_req: StartCliWorkbenchSession = serde_json::from_str(&requests[5].1).unwrap();
    assert_eq!(codex_req.target, codex_orig.target);
    assert!(codex_req.auto_resume);
    assert_eq!(codex_req.acp.as_ref().unwrap().model_source, Source::SessionModel);
    assert_eq!(codex_req.acp.as_ref().unwrap().model.as_deref(), Some(model));
    assert_eq!(
        codex_req.acp.as_ref().unwrap().reasoning_effort,
        Some(vw_api_types::ReasoningEffortDto::High)
    );
    let _ = generation;
}

#[tokio::test]
async fn agent_menu_close_stops_running_agent_sessions_across_projects() {
    use iced::futures::StreamExt;
    use serde_json::json;

    let mut app = App::new().0;
    let main = setup_agent_launch(&mut app, Surface::Workbench);
    app.cli_workbench.terminal_available = true;
    let event = |action| Surface::Workbench.message(Event::Window(main, action));

    let running_native = native_recovery_session();
    let keep = session("a", "keep", Process::Ready);
    let mut other_running = session("b", "acp-running", Process::Running);
    other_running.project_id = "b".into();
    other_running.directory = "/projects/b".into();

    app.cli_workbench.workspace.merge_sessions(
        "a",
        app.cli_workbench.projects.get_mut("a").unwrap(),
        vec![running_native.clone(), keep],
    );
    let mut project_b = Project::new("B".into(), "/projects/b".into());
    app.cli_workbench.workspace.merge_sessions("b", &mut project_b, vec![other_running.clone()]);
    app.cli_workbench.projects.insert("b".into(), project_b);

    let (client, server) = workbench_recovery_desktop_gateway(vec![
        ("200 OK", json!(CliWorkbenchSession { state: Process::Stopping, ..running_native })),
        ("200 OK", json!(CliWorkbenchSession { state: Process::Stopping, ..other_running })),
    ]);
    app.cli_workbench.client = Some(client);

    let _ = app.update(event(Action::OpenAgentMenu(key("a", "native"), iced::Point::ORIGIN)));
    assert!(app.cli_workbench.agent_menu.is_some());
    let close_a = app.update(event(Action::CloseAgent(key("a", "native"))));
    if let Some(mut stream) = iced_runtime::task::into_stream(close_a) {
        while stream.next().await.is_some() {}
    }

    let _ = app.update(event(Action::OpenAgentMenu(key("b", "acp-running"), iced::Point::ORIGIN)));
    assert!(app.cli_workbench.agent_menu.is_some());
    let close_b = app.update(event(Action::CloseAgent(key("b", "acp-running"))));
    if let Some(mut stream) = iced_runtime::task::into_stream(close_b) {
        while stream.next().await.is_some() {}
    }

    assert!(!app.cli_workbench.projects["a"].tabs.contains_key("native"));
    assert!(!app.cli_workbench.projects["b"].tabs.contains_key("acp-running"));
    assert_eq!(app.cli_workbench.selected.as_deref(), Some("a"));

    let requests: Vec<_> = server.join().unwrap().into_iter().map(|(req, _)| req).collect();
    assert_eq!(
        requests,
        [
            "POST /v1/projects/a/cli-workbench/sessions/native/stop HTTP/1.1\r\n",
            "POST /v1/projects/b/cli-workbench/sessions/acp-running/stop HTTP/1.1\r\n",
        ]
    );
}

#[tokio::test]
async fn agent_menu_supports_rename_clear_name_duplicate_copy_path_and_stop() {
    use serde_json::json;
    use vw_api_types::cli_workbench::{CliWorkbenchNativeApp, StartCliWorkbenchSession};

    let mut app = App::new().0;
    let main = setup_agent_launch(&mut app, Surface::Workbench);
    app.cli_workbench.terminal_available = true;
    app.cli_workbench.native_apps = vec![CliWorkbenchNativeApp {
        id: "agy".into(),
        name: "Antigravity".into(),
        supports_initial_prompt: false,
        supports_continue: true,
    }];
    let event = |action| Surface::Workbench.message(Event::Window(main, action));

    let mut agy = session("a", "agy-1", Process::Running);
    agy.target = CliWorkbenchTarget::NativeCli { app_id: "agy".into() };
    agy.capabilities.terminal = true;
    agy.directory = "/projects/a".into();
    app.cli_workbench.workspace.merge_sessions(
        "a",
        app.cli_workbench.projects.get_mut("a").unwrap(),
        vec![agy.clone()],
    );

    let mut agy_dup = agy.clone();
    agy_dup.id = "agy-dup".into();
    let (client, server) = workbench_recovery_desktop_gateway(vec![
        ("200 OK", json!({"supported_targets": [], "sessions": []})),
        ("200 OK", json!(agy_dup)),
        ("200 OK", json!(CliWorkbenchSession { state: Process::Stopping, ..agy })),
    ]);
    app.cli_workbench.client = Some(client);

    // 1. RenameAgent -> Draft -> Confirm
    let _ = app.update(event(Action::OpenAgentMenu(key("a", "agy-1"), iced::Point::ORIGIN)));
    assert!(app.cli_workbench.agent_menu.is_some());
    let _ = app.update(event(Action::RenameAgent(key("a", "agy-1"))));
    assert!(app.cli_workbench.agent_menu.is_none());
    assert!(matches!(
        &app.cli_workbench.dialog,
        Some(Dialog::Rename(target, _)) if target == &key("a", "agy-1")
    ));
    let _ = app.update(event(Action::Draft("自定义智能体".into())));
    let _ = app.update(event(Action::Confirm));
    assert!(app.cli_workbench.dialog.is_none());
    assert_eq!(app.cli_workbench.projects["a"].tabs["agy-1"].name.as_deref(), Some("自定义智能体"));

    // 2. DuplicateAgent preserves custom name
    let _ = app.update(event(Action::OpenAgentMenu(key("a", "agy-1"), iced::Point::ORIGIN)));
    let dup_task = app.update(event(Action::DuplicateAgent(key("a", "agy-1"))));
    assert!(app.cli_workbench.agent_menu.is_none());
    apply_launch_outputs(&mut app, dup_task).await;
    assert_eq!(
        app.cli_workbench.projects["a"].tabs["agy-dup"].name.as_deref(),
        Some("自定义智能体")
    );

    // 3. ClearAgentName
    let _ = app.update(event(Action::OpenAgentMenu(key("a", "agy-1"), iced::Point::ORIGIN)));
    let _ = app.update(event(Action::ClearAgentName(key("a", "agy-1"))));
    assert!(app.cli_workbench.agent_menu.is_none());
    assert!(app.cli_workbench.projects["a"].tabs["agy-1"].name.is_none());

    // 4. CopyAgentPath closes menu and emits clipboard task
    let _ = app.update(event(Action::OpenAgentMenu(key("a", "agy-1"), iced::Point::ORIGIN)));
    let copy_task = app.update(event(Action::CopyAgentPath(key("a", "agy-1"))));
    assert!(app.cli_workbench.agent_menu.is_none());
    assert_eq!(copy_task.units(), 1);

    // 5. StopAgent stops session without removing tab
    let _ = app.update(event(Action::OpenAgentMenu(key("a", "agy-1"), iced::Point::ORIGIN)));
    let stop_task = app.update(event(Action::StopAgent(key("a", "agy-1"))));
    assert!(app.cli_workbench.agent_menu.is_none());
    apply_launch_outputs(&mut app, stop_task).await;
    assert!(app.cli_workbench.projects["a"].tabs.contains_key("agy-1"));
    assert_eq!(app.cli_workbench.projects["a"].tabs["agy-1"].session.state, Process::Stopping);

    let requests = server.join().unwrap();
    assert_eq!(requests.len(), 3);
    let start_req: StartCliWorkbenchSession = serde_json::from_str(&requests[1].1).unwrap();
    assert_eq!(start_req.target, CliWorkbenchTarget::NativeCli { app_id: "agy".into() });
    assert_eq!(requests[2].0, "POST /v1/projects/a/cli-workbench/sessions/agy-1/stop HTTP/1.1\r\n");
}

#[tokio::test]
async fn disconnected_native_agy_tab_supports_resume_conversation_and_enrolls_recovery() {
    use serde_json::json;
    use vw_api_types::cli_workbench::{CliWorkbenchNativeApp, StartCliWorkbenchSession};

    let agy_target = CliWorkbenchTarget::NativeCli { app_id: "agy".into() };
    let mut disconnected_agy = session("a", "agy-old", Process::Running);
    disconnected_agy.target = agy_target.clone();
    disconnected_agy.capabilities.terminal = true;
    disconnected_agy.directory = "/projects/a".into();

    let mut resumed_agy = disconnected_agy.clone();
    resumed_agy.id = "agy-resumed".into();

    let mut app = App::new().0;
    let main = setup_agent_launch(&mut app, Surface::Workbench);
    app.cli_workbench.terminal_available = true;
    app.cli_workbench.native_apps = vec![CliWorkbenchNativeApp {
        id: "agy".into(),
        name: "Antigravity".into(),
        supports_initial_prompt: false,
        supports_continue: true,
    }];
    {
        let project = app.cli_workbench.projects.get_mut("a").unwrap();
        let pane = project.panes.focused;
        project.place_started(disconnected_agy, 1, pane, None);
        project.merge_sessions(vec![]);
    }
    {
        let project = &app.cli_workbench.projects["a"];
        let tab = &project.tabs["agy-old"];
        assert!(tab.missing);
        assert!(update::can_reopen(&app.cli_workbench, project, tab));
        assert!(update::can_continue_conversation(&app.cli_workbench, project, tab));
    }

    let (client, server) = workbench_recovery_desktop_gateway(vec![
        ("200 OK", json!({"supported_targets": [&agy_target], "sessions": []})),
        ("200 OK", json!(resumed_agy)),
    ]);
    app.cli_workbench.client = Some(client);

    let event = |action| Surface::Workbench.message(Event::Window(main, action));
    let resume_task = app.update(event(Action::ResumeConversation(key("a", "agy-old"))));
    apply_launch_outputs(&mut app, resume_task).await;

    let project = &app.cli_workbench.projects["a"];
    assert!(!project.tabs.contains_key("agy-old"));
    let resumed_tab = &project.tabs["agy-resumed"];
    assert!(!resumed_tab.missing);
    assert_eq!(resumed_tab.session.state, Process::Running);
    assert!(!resumed_tab.terminal.suppress_initial_focus);

    let requests = server.join().unwrap();
    assert_eq!(requests.len(), 2);
    let start_req: StartCliWorkbenchSession = serde_json::from_str(&requests[1].1).unwrap();
    assert_eq!(start_req.target, agy_target);
    assert!(start_req.continue_latest);
    assert!(start_req.auto_resume);
}

#[cfg(target_os = "macos")]
#[test]
fn live_gateway_restart_triggers_automatic_recovery_and_restores_focusable_view() {
    use desktop_terminal::attached::AttachedTerminal;
    use vw_api_types::cli_workbench::CliWorkbenchProjects;

    let agy_target = CliWorkbenchTarget::NativeCli { app_id: "agy".into() };
    let mut live_agy = session("a", "agy-live", Process::Running);
    live_agy.target = agy_target.clone();
    live_agy.capabilities.terminal = true;

    let mut record = recovery_record(RecoveryStatus::Attached);
    record.id = "agy-live".into();
    record.target = agy_target;

    let mut app = App::new().0;
    let main = setup_agent_launch(&mut app, Surface::Workbench);
    let endpoint = crate::app::config::gateway_client_endpoint();
    app.cli_workbench.client = vw_gateway_client::GatewayClient::new(endpoint).ok();
    app.cli_workbench.terminal_available = true;
    {
        let theme = app.theme();
        let project = app.cli_workbench.projects.get_mut("a").unwrap();
        let pane = project.panes.focused;
        project.place_started(live_agy.clone(), 1, pane, None);
        project.tabs.get_mut("agy-live").unwrap().terminal.view =
            Some(AttachedTerminal::new("/projects/a".into(), &theme, true));
    }
    let initial_snapshot = recovery_snapshot(record.clone(), vec![live_agy.clone()]);
    recovery::apply_snapshot(&mut app.cli_workbench, "a", &initial_snapshot);

    // Gateway restarts and initially reports zero live sessions.
    let epoch = app.cli_workbench.epoch;
    let projects_epoch = app.cli_workbench.projects_epoch;
    let generation = app.cli_workbench.scope_generation;
    app.cli_workbench.refreshing = true;
    let sync_task = update::update(
        &mut app,
        Event::Response(
            main,
            generation,
            Action::SessionsLoaded(
                epoch,
                projects_epoch,
                Ok(CliWorkbenchProjects {
                    projects: vec![vw_api_types::cli_workbench::CliWorkbenchProject {
                        id: "a".into(),
                        name: "A".into(),
                        directory: "/projects/a".into(),
                        sessions: vec![],
                    }],
                    preferred_project: None,
                    terminal_available: true,
                }),
            ),
        ),
    );
    assert!(app.cli_workbench.projects["a"].tabs["agy-live"].missing);
    assert!(sync_task.units() >= 1);

    // When automatic recovery snapshot arrives with the reopened live session, the previously
    // rendered terminal resets without suppressing initial focus so typing works immediately.
    let mut reopened = record;
    reopened.status = RecoveryStatus::Reopened;
    let recovered_snapshot = recovery_snapshot(reopened, vec![live_agy]);
    recovery::apply_snapshot(&mut app.cli_workbench, "a", &recovered_snapshot);
    let tab = &app.cli_workbench.projects["a"].tabs["agy-live"];
    assert!(!tab.missing);
    assert_eq!(tab.session.state, Process::Running);
    assert!(tab.terminal.view.is_none());
    assert!(!tab.terminal.suppress_initial_focus);
}

#[test]
fn recoverable_extra_native_clis_preserve_hidden_disconnected_tabs_and_support_continue() {
    use vw_api_types::cli_workbench::CliWorkbenchNativeApp;

    let mut state = Workbench::default();
    state.terminal_available = true;
    state.native_apps = ["claude", "gemini", "opencode", "grokbuild", "kimi", "pi"]
        .into_iter()
        .map(|id| CliWorkbenchNativeApp {
            id: id.into(),
            name: id.to_uppercase(),
            supports_initial_prompt: id != "kimi",
            supports_continue: true,
        })
        .collect();

    let mut project = Project::new("A".into(), "/projects/a".into());
    for app_id in ["claude", "gemini", "opencode", "grokbuild", "kimi", "pi"] {
        let mut live = session("a", app_id, Process::Running);
        live.target = CliWorkbenchTarget::NativeCli { app_id: app_id.into() };
        live.capabilities.terminal = true;
        project.merge_sessions(vec![live]);
        assert!(project.tabs[app_id].terminal.suppress_initial_focus, "{app_id}");
    }

    project.merge_sessions(Vec::new());
    for app_id in ["claude", "gemini", "opencode", "grokbuild", "kimi", "pi"] {
        let tab = &project.tabs[app_id];
        assert!(tab.missing, "{app_id}");
        assert!(!tab.discard_when_hidden(false), "{app_id}");
        assert!(update::can_continue_conversation(&state, &project, tab), "{app_id}");
    }
}

#[test]
fn session_mode_badges_use_single_letters_and_adapt_muted_colors_to_dark_theme() {
    use iced::Theme;
    use view::SessionModeIcon;

    assert_eq!(view::SIDEBAR_AGENT_ICON_SIZE, 13.0);
    assert_eq!(SessionModeIcon::HEIGHT, 12.0);
    assert_eq!(SessionModeIcon::CIRCLE_SIZE, 13.0);

    let acp_svg = include_str!("cli_workbench/acp_mode.svg");
    assert!(acp_svg.contains(r#"viewBox="0 0 12 12""#));
    assert_eq!(acp_svg.matches('M').count(), 2);

    let cli_svg = include_str!("cli_workbench/cli_mode.svg");
    assert!(cli_svg.contains(r#"viewBox="0 0 12 12""#));
    assert_eq!(cli_svg.matches('M').count(), 1);

    let tui_svg = include_str!("cli_workbench/tui_mode.svg");
    assert!(tui_svg.contains(r#"viewBox="0 0 12 12""#));
    assert_eq!(tui_svg.matches('M').count(), 2);

    for icon in [
        SessionModeIcon::AcpClient,
        SessionModeIcon::AcpNative,
        SessionModeIcon::Cli,
        SessionModeIcon::Tui,
    ] {
        let (dark_fg, dark_bg) = icon.colors(&Theme::Dark);
        let (light_fg, light_bg) = icon.colors(&Theme::Light);
        assert_ne!((dark_fg, dark_bg), (light_fg, light_bg));
        assert!(dark_bg.a <= 0.15 && light_bg.a <= 0.15);
        assert!(dark_fg.a < 0.80 && light_fg.a < 0.80);
    }

    let (tui_dark_fg, _) = SessionModeIcon::Tui.colors(&Theme::Dark);
    let (tui_light_fg, _) = SessionModeIcon::Tui.colors(&Theme::Light);
    assert!(tui_dark_fg.a <= 0.50 && tui_light_fg.a <= 0.50);
}

fn collab_editor_key(
    state: &Workbench,
    window: window::Id,
    source: collaboration::Source,
) -> collaboration::Key {
    let (id, project) = state.selected_project().unwrap();
    collaboration::Key {
        window,
        surface: state.surface,
        project: id.into(),
        directory: project.directory.clone(),
        layout: project.active_layout,
        source,
        scope: state.scope_generation,
    }
}

fn open_collab_editor(state: &mut Workbench, key: &collaboration::Key) -> iced::widget::Id {
    let _ = update::update_window(
        state,
        key.window,
        Action::Collaboration(collaboration::Action::Open(key.clone())),
        true,
    );
    let Some(Dialog::Collaboration(current, id)) = &state.dialog else { panic!("missing editor") };
    assert!(current == key);
    id.clone()
}

fn type_collab(state: &mut Workbench, window: window::Id, id: iced::widget::Id, c: char) {
    let edit = desktop_chat_input::input_panel::input_editor::AgentEdit::Action(
        text_editor::Action::Edit(text_editor::Edit::Insert(c)),
    );
    let _ = update::update_window(
        state,
        window,
        Action::Collaboration(collaboration::Action::Edit(id, edit)),
        true,
    );
}

#[test]
fn collab_26_two_windows_projects_surfaces_and_local_tabs_restore_without_shell() {
    use collaboration::Source;
    let first = window::Id::unique();
    let second = window::Id::unique();
    let mut state = Workbench::default();
    for id in ["a", "b"] {
        state.projects.insert(id.into(), project(id, vec![]));
    }
    for (window, project, surface, source, c) in [
        (first, "a", Surface::Workbench, Source::Gateway(None), '甲'),
        (first, "b", Surface::Workbench, Source::Gateway(None), '乙'),
        (second, "a", Surface::Workbench, Source::Gateway(None), '丙'),
        (first, "a", Surface::Terminal, Source::Gateway(None), '丁'),
        (first, "a", Surface::Terminal, Source::Local(Some(2)), '戊'),
        (first, "a", Surface::Terminal, Source::Local(Some(3)), '己'),
    ] {
        state.surface = surface;
        state.selected = Some(project.into());
        let key = collab_editor_key(&state, window, source);
        let token = open_collab_editor(&mut state, &key);
        assert!(state.collaboration[&key].draft.body().is_empty());
        type_collab(&mut state, window, token, c);
        let _ = update::update_window(&mut state, window, Action::Dismiss, true);
        assert!(!state.starting && state.projects[project].tabs.is_empty());
    }
    state.surface = Surface::Workbench;
    let key = collab_editor_key(&state, first, Source::Gateway(None));
    let token = open_collab_editor(&mut state, &key);
    type_collab(&mut state, second, token.clone(), 'x');
    assert_eq!(state.collaboration[&key].content.text(), "甲");
    assert_eq!(state.collaboration.len(), 6);
    state.invalidate_employees();
    type_collab(&mut state, first, token, 'x');
    assert!(state.collaboration.is_empty() && state.dialog.is_none());
}

#[test]
fn collab_26_split_focus_and_late_catalog_preserve_reply_and_model() {
    use collaboration::{Action as Edit, Source};
    use vw_api_session::{
        CollaborationAgent, CollaborationCatalog, CollaborationError, CollaborationMode,
        CollaborationModelSource,
    };
    let mut app = App::new().0;
    let window = setup_agent_launch(&mut app, Surface::Workbench);
    let state = &mut app.cli_workbench;
    let mut original = session("a", "one", Process::Ready);
    original.acp_model = Some("original".into());
    let mut p = project("a", vec![original]);
    let pane = p.panes.focused;
    p.place_started(
        session("a", "two", Process::Ready),
        p.active_layout,
        pane,
        Some(pane_grid::Direction::Down),
    );
    p.tabs.get_mut("one").unwrap().reply = text_editor::Content::with_text("reply");
    state.projects.insert("a".into(), p);
    let key = collab_editor_key(state, window, Source::Gateway(Some("one".into())));
    let old = open_collab_editor(state, &key);
    type_collab(state, window, old.clone(), '@');
    let _ = update::update_window(state, window, Action::Dismiss, true);
    assert_eq!(state.projects["a"].panes.focused, pane);
    let other = collab_editor_key(state, window, Source::Gateway(Some("two".into())));
    let _ = open_collab_editor(state, &other);
    assert!(state.collaboration[&other].draft.body().is_empty());
    let _ = update::update_window(state, window, Action::Dismiss, true);
    let token = open_collab_editor(state, &key);
    let agent = CollaborationAgent {
        key: "review-x".into(),
        display_name: "复查".into(),
        runtime: "native".into(),
        effective_model: None,
        model_source: CollaborationModelSource::Inherited,
        unavailable_reason: None,
    };
    let mut blocked = agent.clone();
    blocked.key = "blocked".into();
    blocked.unavailable_reason = Some(CollaborationError::Denied);
    let catalog = CollaborationCatalog {
        agents: vec![agent, blocked],
        modes: vec![CollaborationMode::Direct],
        actions: vec![],
    };
    assert_eq!(
        collaboration::disabled(&catalog, &catalog.agents[1]),
        Some(CollaborationError::Denied)
    );
    let mut pty = catalog.agents[0].clone();
    pty.runtime = "pty".into();
    assert_eq!(
        collaboration::disabled(&catalog, &pty),
        Some(CollaborationError::InsufficientCapability)
    );
    let apply = |state: &mut Workbench, action| {
        let _ = update::update_window(state, window, Action::Collaboration(action), true);
    };
    apply(state, Edit::Loaded(old, Ok(catalog.clone())));
    assert!(state.collaboration[&key].catalog.is_none());
    apply(state, Edit::Loaded(token.clone(), Ok(catalog)));
    apply(state, Edit::Choose(token.clone(), "blocked".into()));
    assert_eq!(state.collaboration[&key].draft.body(), "@");
    apply(state, Edit::Choose(token, "review-x".into()));
    assert_eq!(state.collaboration[&key].draft.mentions()[0].key, "review-x");
    assert_eq!(state.collaboration[&key].content.text(), "@复查");
    let _ = update::update_window(state, window, Action::Dismiss, true);
    let p = &state.projects["a"];
    assert_eq!(p.panes.focused, pane);
    let tab = p.active_tab().unwrap();
    assert_eq!(tab.reply.text(), "reply");
    assert_eq!(tab.session.acp_model.as_deref(), Some("original"));
    assert!(tab.turns.is_empty());
}

#[test]
fn collab_26_native_draft_requires_manual_confirmation_and_shell_ssh_are_unsupported() {
    let mut native = session("a", "native", Process::Running);
    native.capabilities.delivery = CliWorkbenchDeliveryCapability::Draft;
    native.capabilities.terminal = true;
    native.target = update::native_codex_target();
    let mut state = Workbench::default();
    state.selected = Some("a".into());
    let mut p = project("a", vec![native]);
    p.select("native");
    let tab = p.tabs.get_mut("native").unwrap();
    for (target, manual) in [
        (CliWorkbenchTarget::Shell, false),
        (CliWorkbenchTarget::Ssh { connection_id: "host".into() }, false),
        (CliWorkbenchTarget::ManagedCodex { model: "configured".into() }, true),
        (update::native_codex_target(), true),
    ] {
        tab.session.target = target;
        assert_eq!(collaboration::manual(tab), manual);
    }
    tab.drafts.push(CliWorkbenchDraft { id: message("native", 1, "").id, text: "pending".into() });
    state.projects.insert("a".into(), p);
    let window = window::Id::unique();
    let source =
        collab_editor_key(&state, window, collaboration::Source::Gateway(Some("native".into())));
    let token = open_collab_editor(&mut state, &source);
    type_collab(&mut state, window, token, 'x');
    let _ = update::update_window(
        &mut state,
        window,
        Action::ShowDraft(key("a", "native"), "req".into()),
        true,
    );
    assert!(matches!(state.dialog, Some(Dialog::ReadDraft(..))));
    let tab = &state.projects["a"].tabs["native"];
    assert!(tab.turns.is_empty() && tab.terminal.view.is_none() && tab.resolving_draft.is_none());
    assert_eq!(tab.drafts[0].text, "pending");
    assert_eq!(state.collaboration[&source].draft.body(), "x");
}

#[test]
fn collab_26_dock_group_change_closes_menu_and_restores_only_source_draft() {
    let mut app = App::new().0;
    let window = setup_agent_launch(&mut app, Surface::Terminal);
    let dock = app.terminal.active_group();
    let state = &mut app.terminal_ssh;
    let sync = |state: &mut Workbench, terminal: &super::super::TerminalState| {
        state.sync_terminal_group(Some("/projects/a"), terminal, []);
    };
    sync(state, &app.terminal);
    let first = collab_editor_key(state, window, collaboration::Source::Local(None));
    let old = open_collab_editor(state, &first);
    type_collab(state, window, old.clone(), 'a');
    assert!(app.terminal.new_group());
    sync(state, &app.terminal);
    assert!(state.dialog.is_none());
    let other = collab_editor_key(state, window, collaboration::Source::Local(None));
    let _ = open_collab_editor(state, &other);
    type_collab(state, window, old, 'x');
    assert!(state.collaboration[&other].draft.body().is_empty());
    assert!(app.terminal.select_group(dock));
    sync(state, &app.terminal);
    let _ = open_collab_editor(state, &first);
    assert_eq!(state.collaboration[&first].content.text(), "a");
}

#[test]
fn collab_33_sdk_identity_projection_and_hidden_replay_are_separate_from_reply() {
    use collaboration::{Action as Edit, Source};
    use vw_api_session::{
        CollaborationAgent, CollaborationCatalog, CollaborationMode, CollaborationModelSource,
        CollaborationRun, CollaborationSnapshot, CollaborationStatus,
    };
    let mut app = App::new().0;
    let window = setup_agent_launch(&mut app, Surface::Workbench);
    let state = &mut app.cli_workbench;
    let mut p = project("a", vec![session("a", "reply", Process::Ready)]);
    p.select("reply");
    p.tabs.get_mut("reply").unwrap().reply = text_editor::Content::with_text("ordinary");
    state.projects.insert("a".into(), p);
    let key = collab_editor_key(state, window, Source::Gateway(Some("reply".into())));
    let token = open_collab_editor(state, &key);
    let catalog = CollaborationCatalog {
        agents: vec![CollaborationAgent {
            key: "custom".into(),
            display_name: "复核".into(),
            runtime: "acp".into(),
            effective_model: None,
            model_source: CollaborationModelSource::Inherited,
            unavailable_reason: None,
        }],
        modes: vec![CollaborationMode::Direct],
        actions: vec![],
    };
    let apply = |state: &mut Workbench, action, visible| {
        let _ = update::update_window(state, window, Action::Collaboration(action), visible);
    };
    apply(state, Edit::Loaded(token.clone(), Ok(catalog)), true);
    type_collab(state, window, token.clone(), '审');
    apply(state, Edit::Choose(token.clone(), "custom".into()), true);
    assert!(state.collaboration[&key].run.is_none());
    apply(state, Edit::Submit(token.clone()), true);
    let run = state.collaboration[&key].run.as_ref().unwrap();
    let intent = run.body.collaboration().unwrap().unwrap();
    assert_eq!(intent.body, "审@复核");
    assert_eq!(run.body.agent.as_deref(), Some("main"));
    assert!(run.body.session_id.is_none());
    assert!(
        matches!(intent.selection, Some(vw_api_session::CollaborationSelection::Mentions(m)) if m[0].key == "custom" && m[0].start == 3)
    );
    let request = run.request.clone();
    let ticket = run.ticket.clone();
    apply(state, Edit::Submit(token), true);
    assert_eq!(
        state.collaboration[&key].run.as_ref().unwrap().ticket,
        ticket
    );
    let _ = update::update_window(state, window, Action::Dismiss, true);
    state.selected = None;
    let mut snapshot = CollaborationSnapshot {
        run: CollaborationRun {
            parent_session_id: "parent".into(),
            parent_message_id: "user".into(),
            request_id: request.clone(),
            run_id: "run".into(),
            seq: 1,
            plan_version: 1,
            status: CollaborationStatus::Running,
            created_at_ms: 1,
            updated_at_ms: 1,
            finished_at_ms: None,
            summary: String::new(),
            actions: vec![],
            error: None,
        },
        attempts: vec![],
    };
    apply(
        state,
        Edit::Progress(key.clone(), ticket.clone(), Some(snapshot.clone()), true),
        false,
    );
    state.selected = Some("a".into());
    let token = open_collab_editor(state, &key);
    apply(state, Edit::Retry(token.clone()), true);
    let run = state.collaboration[&key].run.as_ref().unwrap();
    assert_eq!(run.request, request);
    assert_ne!(run.ticket, ticket);
    let current = run.ticket.clone();
    type_collab(state, window, token, '改');
    snapshot.run.run_id = "different".into();
    snapshot.run.seq = 2;
    apply(
        state,
        Edit::Progress(key.clone(), current, Some(snapshot), false),
        true,
    );
    apply(state, Edit::Progress(key.clone(), ticket, None, true), true);
    let editor = &state.collaboration[&key];
    let run = editor.run.as_ref().unwrap();
    assert!(run.pending && editor.draft.body().contains('改'));
    assert_eq!(run.view.snapshot().unwrap().run.run_id, "run");
    let tab = &state.projects["a"].tabs["reply"];
    assert!(tab.turns.is_empty());
    assert_eq!(tab.reply.text(), "ordinary");
}

#[tokio::test]
async fn collab_33_editor_requires_input_and_posts_only_to_collaboration_sdk() {
    use collaboration::{Action as Edit, Source};
    use serde_json::json;
    let mut app = App::new().0;
    let window = setup_agent_launch(&mut app, Surface::Workbench);
    let state = &mut app.cli_workbench;
    let key = collab_editor_key(state, window, Source::Gateway(None));
    let (client, server) = workbench_recovery_desktop_gateway(vec![
        (
            "200 OK",
            json!({"projects":[],"preferred_project":"a","terminal_available":false}),
        ),
        ("403 Forbidden", json!({"error":"denied"})),
    ]);
    state.client = Some(client);
    let token = open_collab_editor(state, &key);
    let submit = |state: &mut Workbench, action| {
        update::update_window(state, window, Action::Collaboration(action), true)
    };
    let catalog = serde_json::from_value(json!({
        "modes":["plan"],"actions":[],"agents":[{"key":"review","display_name":"A","runtime":"native","model_source":"inherited"}]
    })).unwrap();
    let _ = submit(state, Edit::Loaded(token.clone(), Ok(catalog)));
    assert_eq!(submit(state, Edit::Submit(token.clone())).units(), 0);
    assert!(state.collaboration[&key].draft.body().is_empty());
    for c in "visible".chars() {
        type_collab(state, window, token.clone(), c);
    }
    let task = submit(state, Edit::Submit(token));
    apply_launch_outputs(&mut app, task).await;
    let requests = server.join().unwrap();
    assert!(
        requests[0]
            .0
            .starts_with("GET /v1/cli-workbench/projects?catalog_only=true")
    );
    assert!(
        requests[1]
            .0
            .starts_with("POST /v1/chat/collaboration/stream?directory=%2Fprojects%2Fa ")
    );
    let body: vw_gateway_client::GatewayChatStreamRequest =
        serde_json::from_str(&requests[1].1).unwrap();
    assert_eq!(body.collaboration().unwrap().unwrap().body, "visible");
    assert!(body.session_id.is_none());
    let editor = &app.cli_workbench.collaboration[&key];
    assert!(editor.run.as_ref().unwrap().view.snapshot().is_none());
    assert_eq!(editor.draft.body(), "visible");
}

#[tokio::test]
async fn collab_33_native_abandon_denial_and_duplicate_confirmation_never_type() {
    use collaboration::{Action as Edit, Source};
    use desktop_terminal::attached::AttachedTerminal;
    use serde_json::json;
    let mut app = App::new().0;
    let window = setup_agent_launch(&mut app, Surface::Workbench);
    let state = &mut app.cli_workbench;
    let mut native = session("a", "native", Process::Running);
    native.target = update::native_codex_target();
    native.capabilities.delivery = CliWorkbenchDeliveryCapability::Draft;
    native.capabilities.terminal = true;
    let mut p = project("a", vec![native.clone()]);
    p.select("native");
    p.tabs.get_mut("native").unwrap().terminal.view = Some(AttachedTerminal::new(
        "/projects/a".into(),
        &iced::Theme::Dark,
        true,
    ));
    state.projects.insert("a".into(), p);
    state.terminal_available = true;
    let (client, server) = workbench_recovery_desktop_gateway(vec![
        (
            "200 OK",
            json!({"projects":[],"preferred_project":"a","terminal_available":true}),
        ),
        ("200 OK", json!([native])),
        ("403 Forbidden", json!({"error":"denied"})),
    ]);
    state.client = Some(client);
    let key = collab_editor_key(state, window, Source::Gateway(Some("native".into())));
    let token = open_collab_editor(state, &key);
    type_collab(state, window, token.clone(), '稿');
    let send = |state: &mut Workbench, action| {
        update::update_window(state, window, Action::Collaboration(action), true)
    };
    let input_count = |state: &mut Workbench| {
        state
            .projects
            .get_mut("a")
            .unwrap()
            .tabs
            .get_mut("native")
            .unwrap()
            .terminal
            .view
            .as_mut()
            .unwrap()
            .take_input()
            .0
            .len()
    };
    let _ = send(state, Edit::Preview(token.clone()));
    let preview = state.collaboration[&key]
        .preview
        .as_ref()
        .unwrap()
        .id
        .clone();
    let _ = send(state, Edit::Abandon(token.clone(), preview.clone()));
    assert_eq!(
        send(state, Edit::Confirm(token.clone(), preview)).units(),
        0
    );
    assert_eq!(input_count(state), 0);
    let _ = send(state, Edit::Preview(token.clone()));
    let preview = state.collaboration[&key]
        .preview
        .as_ref()
        .unwrap()
        .id
        .clone();
    let confirm = Edit::Confirm(token, preview);
    let task = send(state, confirm.clone());
    assert_eq!(send(state, confirm).units(), 0);
    assert_eq!(input_count(state), 0);
    apply_launch_outputs(&mut app, task).await;
    let requests = server.join().unwrap();
    assert_eq!(
        requests
            .iter()
            .filter(|(r, _)| r.starts_with("POST "))
            .count(),
        1
    );
    assert!(requests[2].0.contains("/messages "));
    assert_eq!(input_count(&mut app.cli_workbench), 0);
    let tab = &app.cli_workbench.projects["a"].tabs["native"];
    assert!(tab.drafts.is_empty() && tab.turns.is_empty());
    assert!(app.cli_workbench.collaboration[&key].run.is_none());
}

#[test]
fn collab_33_created_draft_still_requires_a_separate_manual_paste() {
    use collaboration::{Action as Edit, Source};
    let mut app = App::new().0;
    let window = setup_agent_launch(&mut app, Surface::Workbench);
    let state = &mut app.cli_workbench;
    let mut native = session("a", "managed", Process::Running);
    native.target = CliWorkbenchTarget::ManagedCodex {
        model: "configured".into(),
    };
    native.capabilities.delivery = CliWorkbenchDeliveryCapability::Draft;
    native.capabilities.terminal = true;
    let mut p = project("a", vec![native]);
    p.select("managed");
    state.projects.insert("a".into(), p);
    state.terminal_available = true;
    let key = collab_editor_key(state, window, Source::Gateway(Some("managed".into())));
    let token = open_collab_editor(state, &key);
    type_collab(state, window, token.clone(), 'x');
    let apply = |state: &mut Workbench, a| {
        update::update_window(state, window, Action::Collaboration(a), true)
    };
    let _ = apply(state, Edit::Preview(token.clone()));
    let preview = state.collaboration[&key].preview.as_ref().unwrap();
    let ticket = preview.id.clone();
    let request_id = preview.request.clone();
    let _ = apply(state, Edit::Confirm(token.clone(), ticket.clone()));
    let draft = CliWorkbenchDraft {
        id: CliWorkbenchMessageId {
            request_id: request_id.clone(),
            sender_user_id: "user".into(),
            target_session_id: "managed".into(),
        },
        text: "x".into(),
    };
    let _ = apply(
        state,
        Edit::Created(key.clone(), ticket.clone(), Some(draft)),
    );
    assert!(matches!(&state.dialog,Some(Dialog::ReadDraft(_,id)) if id == &request_id));
    assert_eq!(apply(state, Edit::Confirm(token, ticket)).units(), 0);
    let tab = &state.projects["a"].tabs["managed"];
    assert_eq!(tab.drafts.len(), 1);
    assert!(tab.turns.is_empty() && state.collaboration[&key].run.is_none());
}

fn collab_38_snapshot(id: &str, seq: u64) -> vw_api_session::CollaborationSnapshot {
    serde_json::from_value(serde_json::json!({
        "parent_session_id":"parent","parent_message_id":format!("message-{id}"),
        "request_id":format!("request-{id}"),"run_id":id,"seq":seq,"plan_version":1,
        "status":"running","created_at_ms":1,"updated_at_ms":seq,
        "summary":"","actions":["stop"],"attempts":[]
    }))
    .unwrap()
}

#[tokio::test]
async fn collab_38_command_history_restart_reads_only_selected_run_without_creation() {
    use collaboration::{Action as Edit, Source};
    use serde_json::json;
    let first = collab_38_snapshot("command-a", 1);
    let second = collab_38_snapshot("command-b", 2);
    for _ in 0..2 {
        let mut app = App::new().0;
        let window = setup_agent_launch(&mut app, Surface::Workbench);
        let key = collab_editor_key(&app.cli_workbench, window, Source::Gateway(None));
        let (client, server) = workbench_recovery_desktop_gateway(vec![
            ("200 OK", json!({"runs":[first.run],"next_cursor":"page2"})),
            ("200 OK", json!({"runs":[second.run],"next_cursor":null})),
            ("200 OK", json!(second)),
            ("200 OK", json!(second)),
        ]);
        app.cli_workbench.client = Some(client);
        let token = open_collab_editor(&mut app.cli_workbench, &key);
        let send = |app: &mut App, action| {
            update::update_window(
                &mut app.cli_workbench,
                window,
                Action::Collaboration(action),
                true,
            )
        };
        let _ = send(
            &mut app,
            Edit::Loaded(
                token.clone(),
                Ok(serde_json::from_value(json!({"modes":[],"agents":[],"actions":[]})).unwrap()),
            ),
        );
        for event in [
            Edit::History(token.clone(), false),
            Edit::History(token.clone(), true),
            Edit::Select(token.clone(), second.run.clone()),
        ] {
            let task = send(&mut app, event);
            apply_launch_outputs(&mut app, task).await;
        }
        let editor = &app.cli_workbench.collaboration[&key];
        assert_eq!(editor.selected_view().unwrap().snapshot().unwrap(), &second);
        assert!(editor.run.is_none());
        let history = history::HistoryPage::current(&app, Surface::Workbench);
        let _ = update::update_window(&mut app.cli_workbench, window, Action::Dismiss, true);
        assert!(history.available(&app));
        let _ = history.restore(&mut app);
        let Some(Dialog::Collaboration(_, restored)) = &app.cli_workbench.dialog else {
            panic!("missing restored editor")
        };
        let restored = restored.clone();
        assert_ne!(restored, token);
        let task = send(
            &mut app,
            Edit::Loaded(
                restored,
                Ok(serde_json::from_value(json!({"modes":[],"agents":[],"actions":[]})).unwrap()),
            ),
        );
        apply_launch_outputs(&mut app, task).await;
        assert_eq!(
            app.cli_workbench.collaboration[&key]
                .selected_view()
                .unwrap()
                .snapshot(),
            Some(&second)
        );
        let _ = recovery::account_updated(&mut app, Some(false), false);
        assert!(!history.available(&app));
        assert!(app.cli_workbench.collaboration.is_empty());
        let requests = server.join().unwrap();
        assert_eq!(requests.len(), 4);
        assert_eq!(requests[2].0, requests[3].0);
        assert!(requests.iter().all(|(line, _)| line.starts_with("GET ")));
        assert!(
            requests[0]
                .0
                .starts_with("GET /v1/chat/collaboration/runs?")
        );
        assert!(requests[1].0.contains("cursor=page2"));
        assert!(
            requests[2]
                .0
                .starts_with("GET /v1/session/parent/collaborations/command-b?")
        );
    }
}

#[tokio::test]
async fn collab_38_dock_background_selection_stale_stop_and_failure_preserve_draft() {
    use collaboration::{Action as Edit, Source};
    use desktop_chat_view::collaboration::{GraphAction, Target};
    use serde_json::json;
    let mut app = App::new().0;
    let window = setup_agent_launch(&mut app, Surface::Terminal);
    let state = &mut app.terminal_ssh;
    let key = collab_editor_key(state, window, Source::Local(None));
    let first = collab_38_snapshot("first", 1);
    let second = collab_38_snapshot("second", 3);
    let mut failure = second.clone();
    failure.run.seq = 4;
    failure.run.status = vw_api_session::CollaborationStatus::Failed;
    failure.run.finished_at_ms = Some(4);
    failure.run.actions.clear();
    let (client, server) = workbench_recovery_desktop_gateway(vec![
        (
            "200 OK",
            json!({"runs":[first.run,second.run],"next_cursor":null}),
        ),
        ("200 OK", json!(second)),
        ("200 OK", json!(failure)),
    ]);
    state.client = Some(client);
    let token = open_collab_editor(state, &key);
    type_collab(state, window, token.clone(), '稿');
    let send = |state: &mut Workbench, action| {
        update::update_window(state, window, Action::Collaboration(action), true)
    };
    let _ = send(
        state,
        Edit::Loaded(
            token.clone(),
            Ok(serde_json::from_value(json!({"modes":[],"agents":[],"actions":[]})).unwrap()),
        ),
    );
    let page = send(state, Edit::History(token.clone(), false));
    apply_launch_outputs(&mut app, page.map(|m| Surface::Terminal.route_message(m))).await;
    let state = &mut app.terminal_ssh;
    let _old = send(state, Edit::Select(token.clone(), first.run.clone()));
    let task = send(state, Edit::Select(token.clone(), second.run.clone()));
    state.selected = None;
    apply_launch_outputs(&mut app, task.map(|m| Surface::Terminal.route_message(m))).await;
    let state = &mut app.terminal_ssh;
    state.selected = Some("a".into());
    let stop = |id: &str, seq| {
        Edit::Graph(
            token.clone(),
            "parent".into(),
            seq,
            GraphAction {
                run_id: id.into(),
                target: Target::Stop,
            },
        )
    };
    assert_eq!(send(state, stop("first", 1)).units(), 0);
    assert_eq!(send(state, stop("second", 2)).units(), 0);
    assert_eq!(
        update::update_window(
            state,
            window::Id::unique(),
            Action::Collaboration(stop("second", 3)),
            true
        )
        .units(),
        0
    );
    let task = send(state, stop("second", 3));
    assert_eq!(send(state, stop("second", 3)).units(), 0);
    let _ = update::update_window(state, window, Action::Dismiss, true);
    apply_launch_outputs(&mut app, task.map(|m| Surface::Terminal.route_message(m))).await;
    let editor = &app.terminal_ssh.collaboration[&key];
    assert_eq!(
        editor.selected_view().unwrap().snapshot().unwrap(),
        &failure
    );
    assert_eq!(editor.draft.body(), "稿");
    assert!(app.terminal_ssh.dialog.is_none());
    let requests = server.join().unwrap();
    assert_eq!(requests[2].1, r#"{"expected_seq":3}"#);
    assert!(
        requests[2]
            .0
            .starts_with("POST /v1/session/parent/collaborations/second/stop?")
    );
}

#[tokio::test]
async fn collab_38_native_delivery_and_duplicate_reads_do_not_complete_a_run() {
    use collaboration::{Action as Edit, Source};
    use serde_json::json;
    let mut app = App::new().0;
    let window = setup_agent_launch(&mut app, Surface::Workbench);
    let state = &mut app.cli_workbench;
    let mut native = session("a", "managed", Process::Running);
    native.target = CliWorkbenchTarget::ManagedCodex {
        model: "configured".into(),
    };
    native.capabilities.delivery = CliWorkbenchDeliveryCapability::Draft;
    native.capabilities.terminal = true;
    let mut p = project("a", vec![native]);
    p.select("managed");
    let draft = CliWorkbenchDraft {
        id: CliWorkbenchMessageId {
            request_id: "delivery".into(),
            sender_user_id: "user".into(),
            target_session_id: "managed".into(),
        },
        text: "manual".into(),
    };
    p.tabs
        .get_mut("managed")
        .unwrap()
        .drafts
        .push(draft.clone());
    state.projects.insert("a".into(), p);
    let key = collab_editor_key(state, window, Source::Gateway(Some("managed".into())));
    let snapshot = collab_38_snapshot("independent", 5);
    let (client, server) = workbench_recovery_desktop_gateway(vec![
        ("200 OK", json!({"runs":[snapshot.run],"next_cursor":null})),
        ("200 OK", json!(snapshot)),
        ("200 OK", json!(snapshot)),
        ("403 Forbidden", json!({"error":"denied"})),
    ]);
    state.client = Some(client);
    let token = open_collab_editor(state, &key);
    let send = |state: &mut Workbench, action| {
        update::update_window(state, window, Action::Collaboration(action), true)
    };
    let _ = send(
        state,
        Edit::Loaded(
            token.clone(),
            Ok(serde_json::from_value(json!({"modes":[],"agents":[],"actions":[]})).unwrap()),
        ),
    );
    for action in [
        Edit::History(token.clone(), false),
        Edit::Select(token.clone(), snapshot.run.clone()),
        Edit::Refresh(token.clone()),
    ] {
        let task = send(&mut app.cli_workbench, action);
        apply_launch_outputs(&mut app, task).await;
    }
    let view = app.cli_workbench.collaboration[&key]
        .selected_view()
        .unwrap();
    assert_eq!(view.seq(), 5);
    assert!(view.terminal().is_none());
    let task = send(&mut app.cli_workbench, Edit::Refresh(token.clone()));
    apply_launch_outputs(&mut app, task).await;
    let stop = Edit::Graph(
        token,
        "parent".into(),
        5,
        desktop_chat_view::collaboration::GraphAction {
            run_id: "independent".into(),
            target: desktop_chat_view::collaboration::Target::Stop,
        },
    );
    assert_eq!(send(&mut app.cli_workbench, stop).units(), 0);
    let tab = &app.cli_workbench.projects["a"].tabs["managed"];
    assert_eq!(tab.drafts.len(), 1);
    assert_eq!(tab.drafts[0].id, draft.id);
    assert!(tab.turns.is_empty());
    assert!(
        server
            .join()
            .unwrap()
            .iter()
            .all(|(line, _)| line.starts_with("GET "))
    );
}

#[path = "cli_workbench/collaboration_render_tests.rs"]
pub(in crate::app) mod collaboration_render_tests;

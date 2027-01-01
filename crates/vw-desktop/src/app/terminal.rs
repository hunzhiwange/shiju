pub use desktop_terminal::{
    TerminalTheme, build_palette, truncate_string_to_limit, truncate_terminal_content,
};
pub type TerminalState = desktop_terminal::TerminalState<Shell>;

pub use desktop_terminal::Shell;

pub(crate) fn dock_visible(app: &super::App) -> bool {
    app.terminal.is_visible
}

#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn dock_group(app: &super::App) -> u64 {
    app.terminal.dock_group.unwrap_or_else(|| app.terminal.active_group())
}

#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn activate_group(app: &mut super::App, group: u64) -> bool {
    if app.terminal.active_group() == group {
        return true;
    }
    if !app.terminal.select_group(group) {
        return false;
    }
    let directory = app.terminal_project_path().map(str::to_owned);
    app.terminal_ssh.sync_terminal_group(directory.as_deref(), &app.terminal, []);
    true
}

#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn is_resize(message: &super::Message) -> bool {
    matches!(
        message,
        super::Message::Terminal(terminal)
            if matches!(
                terminal.as_ref(),
                super::message::terminal::TerminalMessage::Event(
                    iced_term::Event::BackendCall(_, iced_term::BackendCommand::Resize(..))
                )
            )
    )
}

#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn update_group(
    app: &mut super::App,
    group: u64,
    message: super::Message,
) -> iced::Task<super::Message> {
    use super::{Message, cli_workbench, message::terminal};

    if let Message::Batch(messages) = message {
        return iced::Task::batch(messages.into_iter().map(|message| update_group(app, group, message)));
    }
    let dock = cli_workbench::terminal_dock_visible(app) && dock_group(app) == group;
    let resource = !app.terminal.is_fullscreen && app.terminal.resource_group() == Some(group);
    match message {
        Message::Terminal(message)
            if matches!(
                message.as_ref(),
                terminal::TerminalMessage::Event(iced_term::Event::BackendCall(
                    _,
                    iced_term::BackendCommand::Resize(..),
                ))
            ) =>
        {
            let message = *message;
            let terminal::TerminalMessage::Event(iced_term::Event::BackendCall(id, _)) = &message
            else {
                unreachable!()
            };
            let id = *id;
            let shown = dock
                || resource
                || super::resource_tabs::visible::terminal_groups(app).any(|id| id == group);
            if shown && app.terminal.group_panes(group).is_some_and(|panes| panes.is_visible_tab(id)) {
                terminal::update(app, message)
            } else {
                iced::Task::none()
            }
        }
        _ if !dock && !resource => iced::Task::none(),
        _ if !activate_group(app, group) => iced::Task::none(),
        Message::Terminal(message) => {
            let task = terminal::update(app, *message);
            let active = app.terminal.active_group();
            if dock && app.terminal.dock_group.is_some() {
                app.terminal.dock_group = Some(active);
            }
            if resource && active != group
                && let Some((tab, _)) = super::resource_tabs::active_terminal(app)
            {
                app.terminal.set_resource_group(Some(active));
                super::resource_tabs::bind_terminal_group(app, tab, active);
            }
            task
        }
        Message::CliWorkbench(event) => cli_workbench::update(app, *event),
        Message::View(message) => super::message::view::update(app, *message),
        Message::WorkbenchProjects(event) => super::workbench_projects::update(app, *event),
        _ => iced::Task::none(),
    }
}

#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn prepare_resource_group(
    app: &mut super::App,
    tab_id: u64,
    project: &str,
    binding: Option<u64>,
) -> Result<u64, &'static str> {
    app.select_terminal_project(project.to_owned());
    if app.terminal.resume_workspace() {
        app.terminal.apply_app_theme(&app.appearance.app_theme);
    }
    let dock = dock_group(app);
    let previous = app.terminal.active_group();
    let existing = binding.is_some_and(|id| {
        app.terminal.group_resource(id) == Some(tab_id)
            && (previous == id || app.terminal.select_group(id))
    });
    if !existing && !app.terminal.new_group() {
        return Err("无法启动拆分终端");
    }
    let group = app.terminal.active_group();
    let needs_shell = app.terminal.panes.is_empty()
        && super::config::gateway_client_endpoint().is_loopback();
    let started = !needs_shell || app.terminal.ensure_default_terminal(Some(project.into()));
    if !started && !existing && super::resource_tabs::active_launcher(app) == Some(tab_id) {
        // Undo the empty group while it still has its original owner. Keep the launcher for retry.
        app.terminal.select_group(previous);
        app.terminal.close_group(group);
        return Err("无法启动终端");
    }
    if needs_shell && started {
        app.terminal.apply_app_theme(&app.appearance.app_theme);
    }
    if !existing {
        app.terminal.bind_active_group_to_resource(tab_id);
    }
    app.terminal.set_resource_group(Some(group));
    app.terminal.dock_group = Some(dock);
    app.terminal_ssh.sync_terminal_group(Some(project), &app.terminal, []);
    // A restored tab keeps its toolbar so the user can retry without an automatic spawn loop.
    if started { Ok(group) } else { Err("无法启动终端") }
}

#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn sync_resource_tab(app: &mut super::App, relocated: bool) -> iced::Task<super::Message> {
    use super::{message::terminal, resource_tabs};
    use iced::Task;

    let active = if app.shutdown_requested { None } else { resource_tabs::active_terminal(app) };
    let previous_group = app.terminal.resource_group();
    let Some((tab_id, group)) = active else {
        if let Some(group) = previous_group {
            let resource_focused = group == app.terminal.active_group();
            app.terminal.set_resource_group(None);
            if let Some(group) = app.terminal.dock_group.take() {
                activate_group(app, group);
            }
            if resource_focused && app.focus_area == super::FocusArea::Terminal {
                app.focus_area = super::FocusArea::None;
            }
        }
        return Task::none();
    };

    let Some(project) = app.navigation_tabs.project_path.as_deref() else {
        return Task::none();
    };
    let ready = previous_group.is_some()
        && previous_group == group
        && app.terminal_project_path() == Some(project);
    if ready && !relocated {
        return Task::none();
    }
    if !ready || group != Some(app.terminal.active_group()) {
        let project = project.to_owned();
        match prepare_resource_group(app, tab_id, &project, group) {
            Ok(id) => resource_tabs::bind_terminal_group(app, tab_id, id),
            Err(error) => {
                return app.show_localized_toast(super::state::ToastKind::Error, error, vec![]);
            }
        }
    }
    if app.main_windows.is_background_update() {
        return terminal::reap_retired_task(app);
    }
    let focus = if app.terminal_ssh.terminal_ssh_visible(
        app.terminal_project_path(),
        app.terminal.active_group(),
    ) {
        app.terminal_ssh.focus_terminal_ssh()
    } else {
        terminal::event::focus_active_terminal(app)
    };
    Task::batch([focus, terminal::reap_retired_task(app)])
}

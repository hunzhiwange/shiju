//! Desktop Shell selection and local terminal authorization adapter.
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
    if !dock && !resource {
        return iced::Task::none();
    }
    match message {
        Message::Terminal(message @ terminal::TerminalMessage::Event(
            iced_term::Event::BackendCall(_, iced_term::BackendCommand::Resize(..)),
        )) => terminal::update(app, message),
        _ if !activate_group(app, group) => iced::Task::none(),
        Message::Terminal(message) => {
            let new_resource_group = resource && matches!(message, terminal::TerminalMessage::NewGroup);
            let task = terminal::update(app, message);
            if dock && app.terminal.dock_group.is_some() {
                app.terminal.dock_group = Some(app.terminal.active_group());
            }
            if new_resource_group
                && let Some((tab, _)) = super::resource_tabs::active_terminal(app)
            {
                let group = app.terminal.active_group();
                app.terminal.set_resource_group(Some(group));
                super::resource_tabs::bind_terminal_group(app, tab, group);
            }
            task
        }
        Message::CliWorkbench(event) => cli_workbench::update(app, event),
        Message::View(message) => super::message::view::update(app, message),
        Message::WorkbenchProjects(event) => super::workbench_projects::update(app, event),
        _ => iced::Task::none(),
    }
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
    if previous_group.is_some() && !relocated && app.terminal_project_path() == Some(project) {
        return Task::none();
    }
    let project = project.to_owned();
    app.select_terminal_project(project.clone());

    let dock = dock_group(app);
    if !group.is_some_and(|id| app.terminal.active_group() == id || app.terminal.select_group(id)) {
        if !app.terminal.new_group() {
            return app.show_localized_toast(
                super::state::ToastKind::Error,
                "无法启动拆分终端",
                Vec::new(),
            );
        }
        let group = app.terminal.active_group();
        resource_tabs::bind_terminal_group(app, tab_id, group);
    }
    let resource = app.terminal.active_group();
    app.terminal.set_resource_group(Some(resource));
    if dock == resource {
        let other = app.terminal.groups().find_map(|(id, selected)| (!selected).then_some(id));
        app.terminal.dock_group = other.or_else(|| {
            if app.terminal.new_group() {
                let dock = app.terminal.active_group();
                app.terminal.select_group(resource);
                Some(dock)
            } else {
                None
            }
        });
    } else {
        app.terminal.dock_group = Some(dock);
    }
    app.terminal_ssh.sync_terminal_group(Some(&project), &app.terminal, []);
    if super::config::gateway_client_endpoint().is_loopback()
        && app.terminal.ensure_default_terminal(Some(project.into()))
    {
        app.terminal.apply_app_theme(&app.appearance.app_theme);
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


/// Open a local directory without interpreting it as shell code or an `open` option.
#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn open_local_directory(path: &str) -> std::io::Result<()> {
    if !crate::app::config::gateway_client_endpoint().is_loopback() {
        return Err(std::io::Error::new(
            std::io::ErrorKind::PermissionDenied,
            "远端终端只能通过网关 PTY 打开，不能启动本机终端",
        ));
    }
    desktop_terminal::local::open_local_directory(path)
}

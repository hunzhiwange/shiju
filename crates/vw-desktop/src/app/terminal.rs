//! Desktop Shell selection and local terminal authorization adapter.
pub use desktop_terminal::{
    TerminalTheme, build_palette, truncate_string_to_limit, truncate_terminal_content,
};
pub type TerminalState = desktop_terminal::TerminalState<Shell>;

pub use desktop_terminal::Shell;

pub(crate) fn dock_visible(app: &super::App) -> bool {
    app.terminal.is_visible && !app.terminal.is_resource_tab_visible()
}

#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn sync_resource_tab(app: &mut super::App, relocated: bool) -> iced::Task<super::Message> {
    use super::{message::terminal, resource_tabs};
    use iced::Task;

    let active = if app.shutdown_requested { None } else { resource_tabs::active_terminal(app) };
    let was_visible = app.terminal.is_resource_tab_visible();
    let Some((tab_id, group)) = active else {
        if was_visible {
            app.terminal.set_resource_tab_visible(false);
            if app.focus_area == super::FocusArea::Terminal {
                app.focus_area = super::FocusArea::None;
            }
        }
        return Task::none();
    };

    let Some(project) = app.navigation_tabs.project_path.as_deref() else {
        return Task::none();
    };
    if was_visible && !relocated && app.terminal_project_path() == Some(project) {
        return Task::none();
    }
    let project = project.to_owned();
    app.select_terminal_project(project.clone());

    app.terminal.set_fullscreen(false);
    app.terminal.set_resource_tab_visible(true);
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

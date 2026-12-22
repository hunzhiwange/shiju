use crate::app::{App, FocusArea, Message};
#[cfg(not(target_arch = "wasm32"))]
pub use desktop_terminal::message::ContentAction;
pub use desktop_terminal::message::TerminalMessage;
use iced::Task;
pub mod config;
#[cfg(not(target_arch = "wasm32"))]
mod drop_paths;
pub mod event;
pub mod tabs;
#[cfg(not(target_arch = "wasm32"))]
pub(crate) mod workspace;
pub(crate) use tabs::reap_retired_task;

pub(crate) fn save_panel_visibility(app: &mut App) -> Task<Message> {
    #[cfg(not(target_arch = "wasm32"))]
    if app.terminal_project_path().is_some() {
        workspace::checkpoint(app);
        return Task::none();
    }
    app.save_desktop_preference("show_terminal", app.terminal.is_visible.into())
}

pub fn update(app: &mut App, message: TerminalMessage) -> Task<Message> {
    #[cfg(not(target_arch = "wasm32"))]
    if matches!(message, TerminalMessage::CheckpointWorkspace) {
        if !app.shutdown_requested {
            workspace::checkpoint(app);
        }
        return Task::none();
    }

    #[cfg(not(target_arch = "wasm32"))]
    if matches!(
        &message,
        TerminalMessage::Add
            | TerminalMessage::Duplicate(_)
            | TerminalMessage::AddToPane(_)
            | TerminalMessage::NewGroup
            | TerminalMessage::DuplicateGroup(_)
            | TerminalMessage::Split(..)
            | TerminalMessage::ContentMenuAction(_, ContentAction::NewTerminal | ContentAction::Split(_))
    ) && !crate::app::config::gateway_client_endpoint().is_loopback()
    {
        return app.show_localized_toast(
            crate::app::state::ToastKind::Error,
            "远端终端只能通过网关 PTY 打开",
            vec![],
        );
    }

    #[cfg(not(target_arch = "wasm32"))]
    match &message {
        TerminalMessage::OpenDroppedPaths(instance, pane, paths) => {
            return drop_paths::open(app, instance, *pane, paths);
        }
        TerminalMessage::PasteDroppedPaths(..) => app.file_tree_interaction.clear_drag(),
        TerminalMessage::ToggleProjects => {
            app.terminal_projects_collapsed = !app.terminal_projects_collapsed;
            let save = app.save_desktop_preference(
                "terminal_projects_collapsed",
                app.terminal_projects_collapsed.into(),
            );
            return Task::batch([save, crate::app::workbench_projects::ensure_project_catalog(app)]);
        }
        TerminalMessage::SelectProject(path) => {
            let directory = std::path::Path::new(path);
            if !app.terminal.is_displayed()
                || !crate::app::config::gateway_client_endpoint().is_loopback()
                || !app.workbench_projects.catalog().is_some_and(|projects| projects.contains_key(path))
                || app.workbench_projects.active_removed().is_some_and(|removed| removed.contains(path))
            {
                return Task::none();
            }
            if !directory.is_absolute() || !directory.is_dir() {
                return app.show_localized_toast(
                    crate::app::state::ToastKind::Error,
                    "项目目录不存在或不可访问",
                    vec![],
                );
            }
            return crate::app::workbench_projects::select_project_from_terminal(app, path);
        }
        _ => {}
    }

    let project_path = app.terminal_project_path().map(str::to_owned);
    #[cfg(not(target_arch = "wasm32"))]
    let checkpoint = matches!(
        message,
        TerminalMessage::Duplicate(_)
            | TerminalMessage::DuplicateGroup(_)
            | TerminalMessage::DockTab(..)
            | TerminalMessage::SwapTabs(..)
            | TerminalMessage::CloseTabs(..)
            | TerminalMessage::CloseGroups(..)
            | TerminalMessage::MoveGroup(..)
    );
    #[cfg(not(target_arch = "wasm32"))]
    let duplicate_source = match &message {
        TerminalMessage::DuplicateGroup(id) => Some(*id),
        _ => None,
    };
    #[cfg(not(target_arch = "wasm32"))]
    let group_change = match &message {
        TerminalMessage::NewGroup
        | TerminalMessage::DuplicateGroup(_)
        | TerminalMessage::SelectGroup(_) => Some(Vec::new()),
        TerminalMessage::CloseGroup(id) => Some(vec![*id]),
        TerminalMessage::CloseGroups(..) => Some(app.terminal.groups().map(|(id, _)| id).collect()),
        _ => None,
    };
    let fullscreen = app.terminal.is_fullscreen;
    #[cfg(not(target_arch = "wasm32"))]
    let visible = app.terminal.is_visible;
    let mut focused = app.focus_area == FocusArea::Terminal;
    let mut effects = Vec::new();
    let task = desktop_terminal::updates::update(
        &mut app.terminal,
        &mut app.terminal_config_persistence,
        &app.appearance.app_theme,
        project_path.as_deref(),
        app.general_settings.desktop_locale,
        app.cursor_position.y,
        &mut focused,
        &mut effects,
        message,
    )
    .map(Message::Terminal);
    #[cfg(not(target_arch = "wasm32"))]
    if (checkpoint || visible != app.terminal.is_visible) && !app.shutdown_requested {
        workspace::checkpoint(app);
    }
    if focused {
        app.focus_area = FocusArea::Terminal;
    } else if app.focus_area == FocusArea::Terminal {
        app.focus_area = FocusArea::None;
    }
    let mut tasks = vec![task];
    #[cfg(not(target_arch = "wasm32"))]
    if let Some(closed) = group_change {
        let directory = app.terminal_project_path().map(str::to_owned);
        if !closed.is_empty() {
            crate::app::resource_tabs::clear_closed_terminal_groups(
                app,
                directory.as_deref(),
                &closed,
            );
        }
        app.terminal_ssh.sync_terminal_group(
            directory.as_deref(),
            &app.terminal,
            closed,
        );
        if let Some(source_group) = duplicate_source
            && app.terminal.active_group() != source_group
        {
            tasks.push(app.terminal_ssh.duplicate_synced_terminal_group(
                app.main_window_id,
                directory.as_deref(),
                source_group,
                app.terminal.active_group(),
                crate::app::cli_workbench::terminal_panel_visible(app),
            ));
        }
        if app.terminal_ssh.terminal_ssh_visible(directory.as_deref(), app.terminal.active_group()) {
            tasks.push(app.terminal_ssh.focus_terminal_ssh());
        }
    }
    for effect in effects {
        use desktop_terminal::updates::Effect;
        tasks.push(match effect {
            #[cfg(not(target_arch = "wasm32"))]
            Effect::Focus => {
                for tab in crate::app::message::preview::tab::all_documents_mut(&mut app.navigation_tabs) {
                    tab.editor.lose_focus();
                }
                Task::none()
            }
            #[cfg(not(target_arch = "wasm32"))]
            Effect::OpenPath { path, directory } => {
                if crate::app::config::gateway_client_endpoint().is_loopback() {
                    open_path(&path, directory.as_deref())
                } else {
                    Task::none()
                }
            }
            Effect::Delay(duration, message) => super::after(duration, Message::Terminal(message)),
            Effect::SaveConfig(patch) => {
                let client = crate::app::config::gateway_client();
                Task::perform(
                    async move {
                        gateway_desktop_settings::GatewayDesktopSettingsClient::new(
                            client?.transport().clone(),
                        )
                        .desktop_system_settings_patch(&patch)
                        .await
                    },
                    |result| Message::Terminal(TerminalMessage::ConfigSaved(result)),
                )
            }
            Effect::Error(error) => app.show_message_toast(crate::app::state::ToastKind::Error, desktop_i18n::input::feedback(&(error))),
            Effect::LocalizedError { source, arguments } => app.show_localized_toast(crate::app::state::ToastKind::Error, source, arguments),
            Effect::SettingEdited(key) => {
                #[cfg(not(target_arch = "wasm32"))]
                app.note_startup_setting_edit(key);
                #[cfg(target_arch = "wasm32")]
                let _ = key;
                Task::none()
            }
            Effect::SplitFailed => app.show_localized_toast(
                crate::app::state::ToastKind::Error,
                "无法启动拆分终端",
                vec![],
            ),
            Effect::AppendChat(text) if app.navigation_tabs.screen == crate::app::Screen::Project => {
                let append = super::chat::update(app, super::ChatMessage::AppendText(text));
                Task::batch([append, iced::widget::operation::focus(app.session_state.input_editor_id.clone())])
            }
            Effect::AppendChat(_) => Task::none(),
        });
    }
    #[cfg(not(target_arch = "wasm32"))]
    if fullscreen != app.terminal.is_fullscreen {
        tasks.push(super::view::panel::sync_work_browser(app));
    }
    #[cfg(target_arch = "wasm32")]
    let _ = fullscreen;
    Task::batch(tasks)
}

#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn open_path(path: &str, directory: Option<&std::path::Path>) -> Task<Message> {
    use super::ViewMessage;
    use desktop_chat_view::message_view::workspace_links::{LinkEffect, LinkTarget, link_click_message};

    let target = if path.get(..7).is_some_and(|prefix| prefix.eq_ignore_ascii_case("file://")) {
        LinkTarget::parse(path)
    } else {
        LinkTarget::local_path(path)
    };
    let directory = directory.and_then(std::path::Path::to_str);
    match target.map(|target| link_click_message(target, directory)) {
        Some(LinkEffect::OpenChatPath(path)) => {
            Task::done(Message::View(ViewMessage::OpenChatPath(path)))
        }
        Some(LinkEffect::Unresolved(path)) => {
            Task::done(Message::View(ViewMessage::ChatPathKindResolved {
                path,
                result: Err("无法确定本地路径的绝对位置".to_owned()),
            }))
        }
        _ => Task::none(),
    }
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod focus_tests;

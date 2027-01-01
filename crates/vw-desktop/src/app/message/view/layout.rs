use super::ViewMessage;
use crate::app::{App, FocusArea, Message};
use iced::Task;

pub(crate) use desktop_navigation::window_lifecycle::{WindowClosedOutcome, mark_window_closed};

pub fn update(app: &mut App, message: ViewMessage) -> Task<Message> {
    if let Some(local) = mobile_message(&message) {
        return update_mobile(app, local);
    }
    match message {
        ViewMessage::WindowMoved(window_id, x, y) => {
            if app.main_windows.contains(window_id) {
                let _ = app.with_window_context(window_id, |app| {
                    app.window_position = (x, y);
                });
            } else if app.main_window_id == Some(window_id) {
                app.window_position = (x, y);
            } else if app.task_pet_window_id == Some(window_id) {
                app.move_task_pet_window_to(x, y);
            }
            Task::none()
        }
        ViewMessage::WindowClosed(window_id) => {
            if let Some(index) = app.released_main_windows.iter().position(|id| *id == window_id) {
                app.released_main_windows.swap_remove(index);
                return Task::none();
            }
            let outcome = if !app.main_windows.is_empty() {
                let mut main_ids = app.main_windows.ordered_ids().to_vec();
                let outcome = desktop_navigation::window_lifecycle::mark_main_window_closed(
                    &mut main_ids,
                    &mut app.task_pet_window_id,
                    window_id,
                );
                #[cfg(not(target_arch = "wasm32"))]
                let hide_webviews = if outcome == WindowClosedOutcome::Continue
                    && crate::app::webview_runtime::is_webview_attached_to(window_id)
                {
                    crate::app::webview_runtime::hide_embedded_webviews_for_window(app, window_id)
                } else {
                    Task::none()
                };
                let _ = app.remove_main_window(window_id);
                if outcome == WindowClosedOutcome::Exit {
                    #[cfg(not(target_arch = "wasm32"))]
                    {
                        super::panel::work_browser::shutdown(app);
                    }
                } else {
                    #[cfg(not(target_arch = "wasm32"))]
                    if hide_webviews.units() > 0 {
                        return hide_webviews;
                    }
                }
                outcome
            } else {
                if app.main_window_id == Some(window_id) {
                    #[cfg(not(target_arch = "wasm32"))]
                    {
                        super::panel::work_browser::shutdown(app);
                    }
                }
                mark_window_closed(&mut app.main_window_id, &mut app.task_pet_window_id, window_id)
            };
            if outcome == WindowClosedOutcome::Exit
                && !(app.lifecycle.close_to_tray
                    && app.main_window_id.is_none()
                    && !app.shutdown_requested)
            {
                #[cfg(not(target_arch = "wasm32"))]
                {
                    for child in app.web_navigation.independent_webview_children.iter_mut() {
                        let child: &mut std::process::Child = child;
                        let _ = child.kill();
                    }
                    app.web_navigation.independent_webview_children.clear();
                }
                return iced::exit();
            }
            Task::none()
        }
        ViewMessage::WindowFocused(window_id) => {
            let previous_window = app.main_windows.active_id().or(app.main_window_id);
            let switched = app.main_windows.contains(window_id)
                && app.main_windows.active_id() != Some(window_id);
            #[cfg(not(target_arch = "wasm32"))]
            let hide_previous_webviews = if switched {
                let mut tasks = Vec::new();
                if let Some(prev) = previous_window {
                    tasks.push(crate::app::webview_runtime::hide_embedded_webviews_for_window(
                        app, prev,
                    ));
                }
                if let Some(owner) = crate::app::webview_runtime::webview_owner()
                    && owner != window_id
                {
                    tasks.push(crate::app::webview_runtime::hide_embedded_webviews_for_window(
                        app, owner,
                    ));
                }
                Task::batch(tasks)
            } else {
                Task::none()
            };
            if switched {
                app.work_browser.window_focused = false;
                app.store_active_session_chat();
                app.swap_in_window(window_id);
                app.sync_active_window_session_cache();
                app.prune_inactive_session_chat_cache();
            }
            if app.main_windows.active_id().or(app.main_window_id) == Some(window_id) {
                app.work_browser.window_focused = true;
                app.main_window_focused = true;
                let prefs = if switched
                    && app.session_state.model.is_empty()
                    && app.navigation_tabs.project_path.is_some()
                {
                    app.reload_project_chat_preferences(true)
                } else {
                    Task::none()
                };
                #[cfg(not(target_arch = "wasm32"))]
                {
                    let sync_browser =
                        if switched { super::panel::sync_work_browser(app) } else { Task::none() };
                    let refresh = crate::app::message::settings::voice::update(
                        app,
                        crate::app::message::settings::voice::Event::RefreshLocal,
                    );
                    #[cfg(windows)]
                    let refresh = Task::batch([
                        refresh,
                        crate::app::desktop_lifecycle::windows_title_bar_insets(window_id),
                    ]);
                    return Task::batch([
                        hide_previous_webviews,
                        sync_browser,
                        prefs,
                        refresh,
                        crate::app::git_workbench::refresh_visible_changes(app),
                    ]);
                }
                #[cfg(target_arch = "wasm32")]
                return prefs;
            }
            #[cfg(not(target_arch = "wasm32"))]
            if switched {
                return hide_previous_webviews;
            }
            Task::none()
        }
        ViewMessage::WindowUnfocused(window_id) => {
            let is_active = app.main_windows.active_id() == Some(window_id)
                || (app.main_windows.is_empty() && app.main_window_id == Some(window_id));
            if is_active {
                app.main_window_focused = false;
                app.ambient_glow_phase = 0.0;
            }
            let unfocus = |app: &mut App| {
                app.work_browser.window_focused = false;
                app.layout_drag.horizontal_pane_drag = None;
                let preview = super::super::preview::tab::window_unfocused(app);
                if is_active {
                    Task::batch([
                        preview,
                        #[cfg(not(target_arch = "wasm32"))]
                        crate::app::git_workbench::window_unfocused(app),
                        #[cfg(not(target_arch = "wasm32"))]
                        crate::app::git_workbench::finish_diff_drag(app),
                    ])
                } else {
                    preview
                }
            };
            if app.main_windows.contains(window_id) {
                return app.with_window_context(window_id, unfocus).unwrap_or_else(Task::none);
            }
            if app.main_window_id == Some(window_id) {
                return unfocus(app);
            }
            Task::none()
        }
        ViewMessage::ToggleWorkspaceFilesFloating => {
            app.layout_drag.workspace_files_floating = !app.layout_drag.workspace_files_floating;
            Task::none()
        }
        ViewMessage::ToggleGitFilesFloating => {
            app.layout_drag.git_files_floating = !app.layout_drag.git_files_floating;
            Task::none()
        }
        message @ (ViewMessage::SplitDragStarted
        | ViewMessage::WorkSidebarDragStarted
        | ViewMessage::WorkSplitDragStarted
        | ViewMessage::HorizontalPaneDragStarted { .. }
        | ViewMessage::SettingsDragStarted
        | ViewMessage::FileManagerDragStarted
        | ViewMessage::PointerMoved(_, _)) => {
            use desktop_navigation::view_layout::drag as domain;
            let local = match message {
                ViewMessage::SplitDragStarted => domain::Message::SplitDragStarted,
                ViewMessage::WorkSidebarDragStarted => domain::Message::WorkSidebarDragStarted,
                ViewMessage::WorkSplitDragStarted => domain::Message::WorkSplitDragStarted,
                ViewMessage::HorizontalPaneDragStarted { pane, width, min_width, max_width } => {
                    domain::Message::HorizontalPaneDragStarted {
                        pane,
                        cursor_x: if app.needs_global_pointer_move() {
                            app.cursor_position.x
                        } else {
                            f32::NAN
                        },
                        width,
                        min_width,
                        max_width,
                    }
                }
                ViewMessage::SettingsDragStarted => domain::Message::SettingsDragStarted,
                ViewMessage::FileManagerDragStarted => domain::Message::FileManagerDragStarted,
                ViewMessage::PointerMoved(x, y) => {
                    app.cursor_position = iced::Point::new(x, y);
                    domain::Message::PointerMoved(x, y)
                }
                _ => unreachable!(),
            };
            if !domain::update(
                &mut app.layout_drag,
                &mut app.navigation_workspace,
                app.navigation_sidebar.work_sidebar_collapsed,
                app.window_size.0,
                local,
            ) {
                return Task::none();
            }
            let domain::Message::PointerMoved(x, y) = local else {
                return Task::none();
            };
            if app.pet_state.task_pet_dragging {
                app.drag_task_pet_to(x, y);
            }
            if app.terminal.is_dragging && !app.terminal.pointer_resize(y, app.window_size.1) {
                return Task::none();
            }
            desktop_task_board::drag::promote_pending_drag(
                &mut app.task_board.task_board_drag_pending,
                &mut app.task_board.task_board_dragging,
                app.cursor_position,
            );
            Task::none()
        }
        ViewMessage::WindowResized(window_id, w, h) => {
            let apply_resize = |app: &mut App| {
                app.mobile_layout.update_size(w, h);
                let blocked = app.fullscreen_layout_settling
                    || app.is_chat_fullscreen()
                    || app.is_chat_half_fullscreen()
                    || app.git.git_diff_fullscreen
                    || app.git.git_diff_half_fullscreen;
                let resize = desktop_navigation::window_lifecycle::resize_main_window(
                    app.main_window_id,
                    window_id,
                    &mut app.window_size,
                    &mut app.startup_resize_checked,
                    blocked,
                    w,
                    h,
                )
                .map_or_else(Task::none, |size| iced::window::resize(window_id, size));
                #[cfg(windows)]
                let resize = resize
                    .chain(crate::app::desktop_lifecycle::windows_title_bar_insets(window_id));
                resize
            };
            if app.main_windows.contains(window_id) {
                return app.with_window_context(window_id, apply_resize).unwrap_or_else(Task::none);
            }
            if app.main_window_id != Some(window_id) {
                return Task::none();
            }
            apply_resize(app)
        }
        ViewMessage::HoveredFilePath(path) => {
            app.file_tree_interaction.hover_external_file(path);
            Task::none()
        }
        ViewMessage::DroppedFilePath(path) => {
            if app.file_tree_interaction.input_drop_hovered {
                app.file_tree_interaction.drop_external_file(path);
                return crate::app::message::chat::update(
                    app,
                    crate::app::message::ChatMessage::InputAreaDragDrop,
                );
            }
            if app.knowledge.file_drop_hovered {
                app.file_tree_interaction.drop_external_file(path);
                return crate::app::message::knowledge_tool::update(
                    app,
                    crate::app::message::knowledge_tool::KnowledgeToolMessage::ImportDroppedFiles,
                );
            }
            #[cfg(not(target_arch = "wasm32"))]
            if let Some(open) = crate::app::workbench_projects::open_dropped_directory(app, &path) {
                return open;
            }
            app.file_tree_interaction.clear_drag();
            app.navigation_panels.show_system_settings = false;
            crate::app::message::preview::tab::open_standalone(app, path, None, None, None)
        }
        ViewMessage::HoveredFilesLeft => {
            app.file_tree_interaction.leave_external_files();
            Task::none()
        }
        ViewMessage::FullscreenLayoutSettled => {
            desktop_navigation::window_lifecycle::settle_fullscreen_layout(
                &mut app.fullscreen_layout_settling,
            );
            Task::none()
        }
        ViewMessage::WindowDragPressed => {
            if let Some(window_id) = app.main_windows.active_id().or(app.main_window_id) {
                iced::window::drag(window_id)
            } else {
                Task::none()
            }
        }
        ViewMessage::GlobalMouseReleased => {
            desktop_task_board::drag::clear_pending_drag(
                &mut app.task_board.task_board_drag_pending,
                &mut app.task_board.task_board_dragging,
            );
            let save = desktop_navigation::view_layout::drag::finish(
                &mut app.layout_drag,
                &mut app.navigation_workspace,
            )
            .map(|width| {
                app.save_desktop_preference("file_manager_width", serde_json::json!(width))
            })
            .unwrap_or_else(Task::none);
            if app.pet_state.task_pet_dragging {
                app.finish_task_pet_drag();
            }
            #[cfg(not(target_arch = "wasm32"))]
            let terminal_checkpoint = if app.terminal.is_dragging && !app.shutdown_requested {
                crate::app::message::terminal::workspace::checkpoint_task(app)
            } else {
                Task::none()
            };
            app.terminal.finish_pointer_resize();
            #[cfg(not(target_arch = "wasm32"))]
            let save = Task::batch([
                save,
                terminal_checkpoint,
                crate::app::git_workbench::finish_diff_drag(app),
            ]);
            if app.git.git_diff_dragging {
                return Task::batch([
                    save,
                    Task::done(Message::Git(Box::new(
                        crate::app::message::git::GitMessage::DiffDragSelectEnd,
                    ))),
                ]);
            }
            if app.file_tree_interaction.file_tree_drag_source.is_some()
                && app.file_tree_interaction.file_tree_drop_target.is_some()
            {
                return Task::batch([
                    save,
                    crate::app::message::project::file_tree::release_tree_drop(app),
                ]);
            }
            if app.file_tree_interaction.release_chat_drop() {
                app.focus_area = FocusArea::None;
                return Task::batch([
                    save,
                    Task::done(Message::Chat(Box::new(
                        crate::app::message::chat::ChatMessage::InputAreaDragDrop,
                    ))),
                ]);
            }

            save
        }
        ViewMessage::GlobalCursorLeft => {
            app.layout_drag.horizontal_pane_drag = None;
            if app.file_tree_interaction.file_tree_drag_source.is_some() {
                let _ = crate::app::message::project::update(
                    app,
                    crate::app::message::ProjectMessage::FileTreeDragCancel,
                );
            }
            #[cfg(not(target_arch = "wasm32"))]
            if app.preview_state.lsp_overlay.hover_visible {
                app.preview_state.lsp_overlay.hover_interactive = false;
                app.preview_state.lsp_hover_hide_deadline =
                    Some(std::time::Instant::now() + std::time::Duration::from_millis(400));
            }
            Task::none()
        }
        _ => Task::none(),
    }
}
#[cfg(test)]
#[path = "layout_tests.rs"]
mod layout_tests;

fn mobile_message(message: &ViewMessage) -> Option<desktop_navigation::mobile_layout::Message> {
    use desktop_navigation::mobile_layout::Message as Local;
    Some(match message {
        ViewMessage::LayoutSelected(preference) => Local::Selected(*preference),
        ViewMessage::MobileDrawerToggled => Local::DrawerToggled,
        ViewMessage::MobileBack => Local::Back,
        ViewMessage::MobileChat => Local::Chat,
        ViewMessage::MobileSettings => Local::Settings,
        ViewMessage::MobileMine => Local::Mine,
        ViewMessage::MobileSettingsTab(tab) => Local::SettingsTab(*tab),
        ViewMessage::MobileProjectSelected(path) => Local::ProjectSelected(path.clone()),
        ViewMessage::MobileSessionSelected(path, id) => {
            Local::SessionSelected(path.clone(), id.clone())
        }
        ViewMessage::MobileNewSession(path) => Local::NewSession(path.clone()),
        _ => return None,
    })
}
fn update_mobile(
    app: &mut App,
    message: desktop_navigation::mobile_layout::Message,
) -> Task<Message> {
    use desktop_navigation::mobile_layout as domain;
    if let domain::Message::Selected(preference) = &message {
        app.mobile_layout.select(*preference);
        #[cfg(not(target_arch = "wasm32"))]
        if let Some(window) = app.main_windows.active_id().or(app.main_window_id)
            && let Some((width, height)) = layout_window_size(app, *preference)
        {
            let resize = iced::window::resize(window, iced::Size::new(width, height));
            return if *preference == crate::app::state::LayoutPreference::Mobile {
                iced::window::maximize(window, false).chain(resize)
            } else {
                resize
            };
        }
        return Task::none();
    }

    let blocked = app.session_state.question_modal_request.is_some()
        || app.session_state.permission_modal_request.is_some()
        || app.workspace_state.new_session_picker_project.is_some();
    let effect = domain::update(
        domain::Context {
            mobile: &mut app.mobile_layout,
            panels: &mut app.navigation_panels,
            tabs: &mut app.navigation_tabs,
            notifications_expanded: &mut app.notification_state.notifications_expanded,
        },
        blocked,
        message,
    );
    match effect {
        None if app.mobile_layout.drawer_open && app.navigation_tabs.project_path.is_none() => {
            if let Some(path) = app.workspace_state.recent_projects.first().cloned() {
                update_mobile(app, domain::Message::ProjectSelected(path))
            } else {
                Task::none()
            }
        }
        None => Task::none(),
        Some(domain::Effect::OpenSettingsTab(tab)) => {
            super::update(app, ViewMessage::OpenSystemSettingsTab(tab))
        }
        Some(domain::Effect::OpenProject(path)) => Task::batch([
            crate::app::message::project::update(
                app,
                crate::app::message::ProjectMessage::OpenRecentPressed(path.clone()),
            ),
            Task::done(Message::Project(Box::new(crate::app::message::ProjectMessage::ProjectLoadSessions(
                path,
            )))),
        ]),
        Some(domain::Effect::OpenSession(path, id)) => crate::app::message::project::update(
            app,
            crate::app::message::ProjectMessage::OpenProjectSessionPressed(path, id),
        ),
        Some(domain::Effect::CreateSession(path)) => crate::app::message::project::update(
            app,
            crate::app::message::ProjectMessage::ProjectCreateSession(path),
        ),
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn layout_window_size(
    app: &mut App,
    preference: crate::app::state::LayoutPreference,
) -> Option<(f32, f32)> {
    use crate::app::state::LayoutPreference;
    match preference {
        LayoutPreference::Mobile => {
            if app.desktop_layout_window_size.is_none() {
                app.desktop_layout_window_size = Some(app.window_size);
            }
            Some((app.window_size.0.min(430.0), app.window_size.1.min(932.0)))
        }
        LayoutPreference::Desktop | LayoutPreference::Auto => app.desktop_layout_window_size.take(),
    }
}

use iced::Subscription;
use std::sync::Arc;

use super::agent_stream::agent_stream;
use super::message;
use super::{App, Message, Screen};
use crate::app::components::status_animation::ACTIVITY_ANIMATION_INTERVAL_MS;
use crate::apps::workflow::state::WorkflowRunSubscriptionRequest;

pub(crate) const AMBIENT_GLOW_TICK_INTERVAL_MS: u64 = 42;
pub(crate) const AMBIENT_GLOW_PHASE_STEP: f32 = 0.005;

impl App {
    pub const fn ambient_glow_tick_interval() -> std::time::Duration {
        std::time::Duration::from_millis(AMBIENT_GLOW_TICK_INTERVAL_MS)
    }

    pub fn should_animate_ambient_glow(&self) -> bool {
        self.main_window_focused
            && self.appearance.visual_quality_mode == config_ui::VisualQualityMode::Ultra
            && self.appearance.ambient_glow_enabled
            && self.appearance.glass_tokens.quality_mode == config_ui::VisualQualityMode::Ultra
            && self.appearance.glass_tokens.effective_ambient_glow
                != desktop_theme::AmbientGlowStyle::None
    }

    pub fn effective_ambient_glow_phase(&self) -> f32 {
        if self.should_animate_ambient_glow() { self.ambient_glow_phase } else { 0.0 }
    }

    pub(crate) fn needs_global_pointer_move(&self) -> bool {
        let terminal_dragging = {
            #[cfg(not(target_arch = "wasm32"))]
            {
                self.terminal.is_dragging
            }
            #[cfg(target_arch = "wasm32")]
            {
                false
            }
        };
        self.layout_drag.any_dragging()
            || self.navigation_workspace.dragging_work_split
            || terminal_dragging
            || self.pet_state.task_pet_dragging
            || self.task_board.task_board_drag_pending.is_some()
            || self.task_board.task_board_dragging.is_some()
            || self.file_tree_interaction.file_tree_drag_source.is_some()
            || !self.file_tree_interaction.dragging_file_paths.is_empty()
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn terminal_subscription(
    owner: Option<iced::window::Id>,
    terminal: &crate::app::TerminalState,
    checkpoint: bool,
) -> Subscription<Message> {
    let tabs = terminal.tabs.iter().map(|tab| desktop_terminal::local::subscription(&tab.term));
    let timer = (checkpoint && terminal.needs_workspace_checkpoint()).then(|| {
        iced::time::every(std::time::Duration::from_secs(10))
            .map(|_| message::TerminalMessage::CheckpointWorkspace)
    });
    Subscription::batch(tabs.chain(timer)).with(owner).map(|(owner, event)| {
        let message = Message::Terminal(Box::new(event));
        match owner {
            Some(id) => super::wrap_for_window(id, message),
            None => message,
        }
    })
}

#[cfg(target_arch = "wasm32")]
fn browser_layout_stream() -> impl iced::futures::Stream<Item = Message> {
    use crate::app::state::LayoutPreference;
    use desktop_navigation::mobile_layout::MOBILE_BREAKPOINT;
    use iced::futures::{SinkExt, StreamExt, channel::mpsc};
    use wasm_bindgen::{JsCast, closure::Closure};
    use web_sys::{Event, MediaQueryList};

    struct Listener {
        query: MediaQueryList,
        callback: Closure<dyn FnMut(Event)>,
    }

    impl Drop for Listener {
        fn drop(&mut self) {
            let _ = self.query.remove_event_listener_with_callback(
                "change",
                self.callback.as_ref().unchecked_ref(),
            );
        }
    }

    iced::stream::channel(1, async |mut output| {
        let media = format!("(width < {MOBILE_BREAKPOINT}px), (hover: none) and (pointer: coarse)");
        let Some(query) =
            web_sys::window().and_then(|window| window.match_media(&media).ok().flatten())
        else {
            return;
        };
        let (changes, mut events) = mpsc::unbounded();
        let _ = changes.unbounded_send(query.matches());
        let current = query.clone();
        let callback = Closure::<dyn FnMut(Event)>::new(move |_| {
            let _ = changes.unbounded_send(current.matches());
        });
        if query
            .add_event_listener_with_callback("change", callback.as_ref().unchecked_ref())
            .is_err()
        {
            return;
        }
        let _listener = Listener { query, callback };
        while let Some(mobile) = events.next().await {
            let preference =
                if mobile { LayoutPreference::Mobile } else { LayoutPreference::Desktop };
            let message = Message::View(Box::new(message::ViewMessage::LayoutSelected(preference)));
            if output.send(message).await.is_err() {
                break;
            }
        }
    })
}

fn cron_history_subscription(app: &App) -> Subscription<Message> {
    use crate::app::message::settings::cron_history;
    desktop_settings_cron::update::history::subscription(
        cron_history::visible(app),
        app.cron_settings.history.generation,
    )
    .map(|event| Message::Settings(Box::new(message::SettingsMessage::CronHistory(event))))
}

fn needs_activity_animation_tick(app: &App, startup_transition_active: bool) -> bool {
    use crate::app::components::{system_settings::SystemTab, system_settings_agents};
    use desktop_ui_controls::settings_navigation::AgentManagementPage;

    let companion_visible =
        app.companion_navigation.task_pet_visible && app.task_pet_window_id.is_some();
    let companion_animating = app.pet_state.task_pet_avatar_kind
        != crate::app::state::TaskPetAvatarKind::None
        || app
            .pet_state
            .task_pet_items
            .iter()
            .any(|item| item.status == desktop_task_board::pet_state::TaskPetStatus::Running);
    #[cfg(not(target_arch = "wasm32"))]
    if !app.work_browser.window_focused {
        return companion_visible && companion_animating;
    }

    #[cfg(not(target_arch = "wasm32"))]
    if crate::app::resource_tabs::apps::content_screen(app) == Screen::ShijuApps
        && app.shiju_apps.launch.is_opening()
    {
        return true;
    }

    let loading_page = if app.navigation_panels.show_system_settings
        && app.navigation_panels.system_settings_tab == SystemTab::Agents
    {
        message::settings::management_page(app.agents_settings.active_config_tab)
    } else {
        system_settings_agents::visible_page(app)
    };
    let configuration_loading = match loading_page {
        Some(AgentManagementPage::Agents) => {
            app.agents_settings.loading && !app.agents_settings.has_catalog_for_display()
        }
        Some(AgentManagementPage::Acp) => app.acp_settings.show_catalog_loading(),
        _ => false,
    };
    if configuration_loading {
        return true;
    }

    if crate::app::views::usage::center::is_visible(app) && app.usage_center.scan.is_syncing() {
        return true;
    }
    if crate::app::subagents::execution::active_runs_visible(app)
        || crate::app::subagents::execution::is_streaming(app)
    {
        return true;
    }
    if app.task_board_active()
        && app.task_board.task_board_viewing_logs.is_some()
        && app.task_board.detail.has_active_replies()
        && matches!(
            app.task_board.detail.activity_tab,
            desktop_task_board::detail::ActivityTab::All
                | desktop_task_board::detail::ActivityTab::Notes
                | desktop_task_board::detail::ActivityTab::Activity
        )
    {
        return true;
    }

    #[cfg(not(target_arch = "wasm32"))]
    if app.main_window_id.is_some()
        && ((crate::app::cli_workbench::Surface::Terminal.on_screen(app)
            && app.terminal_ssh.has_working_agent())
            || (crate::app::cli_workbench::Surface::Workbench.on_screen(app)
                && app.cli_workbench.has_working_agent()))
    {
        return true;
    }

    #[cfg(not(target_arch = "wasm32"))]
    if app.preview_state.installing_lsp.is_some()
        && (app.navigation_panels.show_settings
            || app.navigation_panels.show_system_settings
            || app.preview_state.show_preview_settings)
    {
        return true;
    }
    desktop_platform::subscriptions::Activity {
        startup_transition_active,
        update_busy: app.update_panel.show_cli_install_modal
            && app.update_panel.cli_install_modal_use_app_update_action
            && app.desktop_update.busy,
        conversation_requesting: app.navigation_tabs.screen == Screen::Project
            && (app.any_session_requesting()
                || crate::app::subagents::is_streaming(app)
                || crate::app::subagents::is_roster_active(app)),
        explore_animating: app.has_active_explore_summary_animation(),
        companion_visible,
        companion_animating,
        diagnostic_active: (app.navigation_panels.show_settings
            || app.navigation_panels.show_system_settings)
            && app.acp_settings.diagnostic_id.is_some(),
    }
    .needs_tick()
}

#[cfg(not(target_arch = "wasm32"))]
fn preview_lsp_interval(app: &App) -> Option<std::time::Duration> {
    use message::preview::tab;

    if app.preview_state.lsp_disabled {
        return None;
    }
    let document = tab::active_document(app)?;
    let attached = document.editor.has_lsp_attached();
    if !attached
        && !app.lsp_manager.as_ref().is_some_and(|manager| manager.has_services())
        && app.preview_state.lsp_hover_pending.is_none()
        && app.preview_state.lsp_hover_hide_deadline.is_none()
    {
        return None;
    }
    // Polling only drains replies. The handler marks a window when its content changes.
    let interactive =
        app.work_browser.window_focused && attached && tab::visible_editor(app).is_some();
    Some(std::time::Duration::from_millis(if interactive { 33 } else { 250 }))
}

#[cfg(not(target_arch = "wasm32"))]
fn lsp_installation_status_stream() -> impl iced::futures::Stream<Item = Message> {
    use iced::futures::{StreamExt, stream};
    stream::once(async {
        let servers = desktop_lsp::install::detect_installed().await;
        Message::Editor(Box::new(message::EditorMessage::LspInstallationStatus(servers)))
    })
    .chain(stream::pending())
}

#[cfg(not(target_arch = "wasm32"))]
fn lsp_installation_status_subscription(app: &App) -> Subscription<Message> {
    use crate::app::components::system_settings::SystemTab;
    use crate::app::state::GeneralSettingsTab;
    let editor_settings_open = app.navigation_panels.show_system_settings
        && (app.navigation_panels.system_settings_tab == SystemTab::Editor
            || (app.navigation_panels.system_settings_tab == SystemTab::General
                && app.general_settings.general_settings_tab == GeneralSettingsTab::Editor));
    if (editor_settings_open || app.preview_state.show_preview_settings)
        && app.preview_state.installing_lsp.is_none()
    {
        Subscription::run(lsp_installation_status_stream)
    } else {
        Subscription::none()
    }
}

#[cfg(not(target_arch = "wasm32"))]
type WorkflowRunBoxStream<T> = iced::futures::stream::BoxStream<'static, T>;
#[cfg(target_arch = "wasm32")]
type WorkflowRunBoxStream<T> = iced::futures::stream::LocalBoxStream<'static, T>;

fn map_global_event_with_pointer(
    event: iced::Event,
    status: iced::event::Status,
    id: iced::window::Id,
    track_pointer_move: bool,
) -> Option<Message> {
    #[cfg(windows)]
    if matches!(event, iced::Event::Window(iced::window::Event::Rescaled(_))) {
        return Some(Message::View(Box::new(message::ViewMessage::WindowsTitleBarRescaled(id))));
    }
    #[cfg(not(target_os = "macos"))]
    if let Some(direction) = crate::app::page_history::shortcut(&event, status) {
        return Some(Message::View(Box::new(message::ViewMessage::NavigateHistory(direction, Some(id)))));
    }
    if status == iced::event::Status::Ignored
        && let iced::Event::Keyboard(iced::keyboard::Event::KeyPressed {
            key: iced::keyboard::Key::Character(key),
            modifiers,
            repeat: false,
            ..
        }) = &event
        && modifiers.is_empty()
        && key.eq_ignore_ascii_case("c")
    {
        return Some(Message::View(Box::new(message::ViewMessage::CreateProjectTaskShortcut(id))));
    }
    let event = desktop_navigation::global_events::map_global_event_with_options(
        event,
        status,
        id,
        track_pointer_move,
    )?;
    Some(adapt_global_event(id, event))
}

fn map_global_event(
    event: iced::Event,
    status: iced::event::Status,
    id: iced::window::Id,
) -> Option<Message> {
    map_global_event_with_pointer(event, status, id, false)
}

fn map_global_event_tracking_pointer(
    event: iced::Event,
    status: iced::event::Status,
    id: iced::window::Id,
) -> Option<Message> {
    map_global_event_with_pointer(event, status, id, true)
}

#[cfg(not(target_arch = "wasm32"))]
fn map_close_during_hotkey_recording(
    event: iced::Event,
    status: iced::event::Status,
    id: iced::window::Id,
) -> Option<Message> {
    match event {
        iced::Event::Window(iced::window::Event::CloseRequested | iced::window::Event::Closed) => {
            map_global_event(event, status, id)
        }
        _ => None,
    }
}

pub(super) fn adapt_global_event(
    window_id: iced::window::Id,
    event: desktop_navigation::global_events::Message,
) -> Message {
    use desktop_navigation::global_events::Message as Event;
    let raw = match event {
        Event::HoveredFilePath(path) => Message::View(Box::new(message::ViewMessage::HoveredFilePath(path))),
        Event::PointerMoved(x, y) => Message::View(Box::new(message::ViewMessage::PointerMoved(x, y))),
        Event::DroppedFilePath(path) => Message::View(Box::new(message::ViewMessage::DroppedFilePath(path))),
        Event::HoveredFilesLeft => Message::View(Box::new(message::ViewMessage::HoveredFilesLeft)),
        Event::GlobalMouseReleased => Message::View(Box::new(message::ViewMessage::GlobalMouseReleased)),
        Event::GlobalCursorLeft => Message::View(Box::new(message::ViewMessage::GlobalCursorLeft)),
        Event::WindowResized(id, w, h) => {
            Message::View(Box::new(message::ViewMessage::WindowResized(id, w, h)))
        }
        Event::WindowMoved(id, x, y) => Message::View(Box::new(message::ViewMessage::WindowMoved(id, x, y))),
        Event::CloseRequested(id) => Message::View(Box::new(message::ViewMessage::CloseRequested(id))),
        Event::WindowClosed(id) => Message::View(Box::new(message::ViewMessage::WindowClosed(id))),
        Event::WindowFocused(id) => Message::View(Box::new(message::ViewMessage::WindowFocused(id))),
        Event::FileTreeDragCancel => Message::Project(Box::new(message::ProjectMessage::FileTreeDragCancel)),
        Event::WindowUnfocused(id) => Message::View(Box::new(message::ViewMessage::WindowUnfocused(id))),
        Event::GlobalKeyPressed(key, modifiers) => {
            Message::View(Box::new(message::ViewMessage::GlobalKeyPressed(key, modifiers)))
        }
        Event::ContextMenuClosed => {
            Message::TaskBoard(Box::new(message::TaskBoardMessage::ContextMenuClosed))
        }
        Event::FileTreeRenameCancel => {
            Message::Project(Box::new(message::ProjectMessage::FileTreeRenameCancel))
        }
        Event::CloseSearch => Message::Editor(Box::new(message::EditorMessage::CloseSearch)),
        #[cfg(not(target_arch = "wasm32"))]
        Event::LspCompletionClosed => {
            Message::Preview(Box::new(message::PreviewMessage::LspCompletionClosed))
        }
        Event::OpenReplace => Message::Editor(Box::new(message::EditorMessage::OpenReplace)),
        Event::OpenSearch => Message::Editor(Box::new(message::EditorMessage::OpenSearch)),
        Event::TraverseFormFocus(id, backwards) => {
            Message::View(Box::new(message::ViewMessage::TraverseFormFocus(id, backwards)))
        }
        #[cfg(not(target_arch = "wasm32"))]
        Event::VoiceChatInterrupt => Message::Voice(Box::new(message::voice::Event::ChatInterrupt)),
        Event::FileTreeFindCaseSensitiveShortcut => {
            Message::Project(Box::new(message::ProjectMessage::FileTreeFindCaseSensitiveShortcut))
        }
        Event::FileTreeFindWholeWordShortcut => {
            Message::Project(Box::new(message::ProjectMessage::FileTreeFindWholeWordShortcut))
        }
        Event::FileTreeFindRegexShortcut => {
            Message::Project(Box::new(message::ProjectMessage::FileTreeFindRegexShortcut))
        }
        Event::Batch(events) => Message::Batch(
            events.into_iter().map(|event| adapt_global_event(window_id, event)).collect(),
        ),
    };
    super::app_update::wrap_for_window(window_id, raw)
}

impl App {
    pub fn subscription(&self) -> Subscription<Message> {
        let agent = self.agent_stream_subscription();

        let workflow_run = workflow_run_subscription_request(self)
            .map(|req| Subscription::run_with(req, workflow_run_stream))
            .unwrap_or_else(Subscription::none);

        #[cfg(not(target_arch = "wasm32"))]
        let workbench_subs = {
            use crate::app::cli_workbench::{Event, Surface};
            let page = Surface::Workbench.on_screen(self).then_some(Surface::Workbench);
            let terminal_visible = Surface::Terminal.on_screen(self);
            let project = self.terminal_project_path();
            let refresh_terminal =
                terminal_visible && self.terminal_ssh.terminal_needs_refresh(project);

            let refresh = page.into_iter().chain(refresh_terminal.then_some(Surface::Terminal));
            let terminals = page
                .filter(|_| {
                    !self.navigation_panels.show_system_settings && !self.terminal.is_fullscreen
                })
                .into_iter()
                .chain(terminal_visible.then_some(Surface::Terminal))
                .filter(|surface| surface.has_visible_terminal(self));
            Subscription::batch(
                refresh
                    .map(|surface| {
                        if surface == Surface::Terminal
                            && self.main_window_id.is_some()
                            && self.terminal_ssh.terminal_project_changed(project)
                        {
                            return Subscription::run(|| {
                                iced::futures::stream::once(async {
                                    Surface::Terminal.message(Event::Tick)
                                })
                            });
                        }
                        let state = surface.state(self);
                        let fast_refresh = if self.work_browser.window_focused {
                            state.has_visible_agent()
                        } else {
                            state.has_working_agent()
                        };
                        let seconds = if fast_refresh { 1 } else { 3 };
                        iced::time::every(std::time::Duration::from_secs(seconds))
                            .with(surface)
                            .map(|(surface, _)| surface.message(Event::Tick))
                    })
                    .chain(terminals.map(|surface| {
                        let interval = surface.terminal_poll_interval(self);
                        iced::time::every(interval)
                            .with(surface)
                            .map(|(surface, _)| surface.message(Event::TerminalTick))
                    })),
            )
        };

        let events = Subscription::batch([
            desktop_ui_controls::text_editor_context_menu::note_requests().map(|request| {
                use crate::app::resource_tabs::{Event, message};
                message(Event::AddNote(request))
            }),
            #[cfg(target_arch = "wasm32")]
            Subscription::run(browser_layout_stream),
            #[cfg(not(target_arch = "wasm32"))]
            workbench_subs,
            #[cfg(target_os = "macos")]
            crate::app::chat_video::subscription(self),
            {
                let global_events = if self.needs_global_pointer_move() {
                    iced::event::listen_with(map_global_event_tracking_pointer)
                } else {
                    iced::event::listen_with(map_global_event)
                };
                #[cfg(not(target_arch = "wasm32"))]
                if self.voice.settings.recording_hotkey.is_some() {
                    Subscription::batch([
                        crate::app::voice::hotkeys::record_subscription(),
                        iced::event::listen_with(map_close_during_hotkey_recording),
                    ])
                } else {
                    global_events
                }
                #[cfg(target_arch = "wasm32")]
                global_events
            },
            crate::app::project_order::subscription(self),
            if self.navigation_sidebar.custom_section_drag.is_some() {
                desktop_workspace::project_order::view::subscription(self.main_window_id).map(
                    |event| Message::View(Box::new(message::ViewMessage::CustomSectionFinishDrag(event))),
                )
            } else {
                Subscription::none()
            },
        ]);

        #[cfg(not(target_arch = "wasm32"))]
        let terminal_subs = {
            let active = terminal_subscription(
                self.main_windows.active_id(),
                &self.terminal,
                !self.shutdown_requested && self.terminal_project_path().is_some(),
            );
            let background = self.main_windows.ordered_ids().iter().filter_map(|&id| {
                let state = self.main_windows.inactive_state(id)?;
                let has_project = state.terminal_project_override.is_some()
                    || state.navigation_tabs.project_path.is_some();
                Some(terminal_subscription(
                    Some(id),
                    &state.terminal,
                    !self.shutdown_requested && has_project,
                ))
            });
            Subscription::batch(std::iter::once(active).chain(background))
        };
        #[cfg(target_arch = "wasm32")]
        let terminal_subs = { Subscription::none() };

        let question_poll = if self.any_session_requesting()
            || self.session_state.question_modal_request_id.is_some()
            || !self.session_state.question_modal_requests.is_empty()
        {
            iced::time::every(std::time::Duration::from_secs(10))
                .map(|_| Message::Chat(Box::new(message::ChatMessage::QuestionPollTick)))
        } else {
            Subscription::none()
        };

        let permission_poll = if self.any_session_requesting()
            || self.session_state.permission_modal_request_id.is_some()
            || !self.session_state.permission_modal_requests.is_empty()
        {
            iced::time::every(std::time::Duration::from_secs(10))
                .map(|_| Message::Chat(Box::new(message::ChatMessage::PermissionPollTick)))
        } else {
            Subscription::none()
        };

        let todo_poll = if self.current_session_is_requesting() {
            iced::time::every(std::time::Duration::from_secs(10))
                .map(|_| Message::Chat(Box::new(message::ChatMessage::TodoPollTick)))
        } else {
            Subscription::none()
        };

        #[cfg(not(target_arch = "wasm32"))]
        let startup_transition_active =
            self.startup_state == crate::app::state::NativeStartupState::Starting;
        #[cfg(target_arch = "wasm32")]
        let startup_transition_active = false;

        let activity_animation_tick =
            if needs_activity_animation_tick(self, startup_transition_active) {
                iced::time::every(std::time::Duration::from_millis(ACTIVITY_ANIMATION_INTERVAL_MS))
                    .map(|_| Message::View(Box::new(message::ViewMessage::ActivityAnimationTick)))
            } else {
                Subscription::none()
            };

        let ambient_glow_tick = if self.should_animate_ambient_glow() {
            iced::time::every(Self::ambient_glow_tick_interval()).map(|_| Message::AmbientGlowTick)
        } else {
            Subscription::none()
        };

        let task_pet_motion = if self.task_pet_window_id.is_some()
            && self.pet_state.controls.animating(iced::time::Instant::now())
        {
            iced::time::every(iced::time::Duration::from_millis(16))
                .map(|_| Message::View(Box::new(message::ViewMessage::TaskPetMotionTick)))
        } else {
            Subscription::none()
        };

        let task_board_ui_tick = if self.task_board_active() {
            iced::time::every(std::time::Duration::from_secs(1))
                .map(|_| Message::TaskBoard(Box::new(message::TaskBoardMessage::UiTick)))
        } else {
            Subscription::none()
        };

        #[cfg(not(target_arch = "wasm32"))]
        let preview_lsp_tick = if let Some(interval) = preview_lsp_interval(self) {
            iced::time::every(interval).map(|_| Message::PreviewLspTick)
        } else {
            Subscription::none()
        };
        #[cfg(target_arch = "wasm32")]
        let preview_lsp_tick = Subscription::none();

        let design_generation_stream_tick = Subscription::none();

        let provider_models_sync_tick =
            if self.navigation_panels.show_settings && self.provider_settings.models_syncing {
                iced::time::every(std::time::Duration::from_millis(120))
                    .map(|_| Message::Settings(Box::new(message::SettingsMessage::ProviderModelsSyncTick)))
            } else {
                Subscription::none()
            };

        #[cfg(not(target_arch = "wasm32"))]
        let web_install_progress_tick = if self.web_install.progress_rx.is_some() {
            iced::time::every(std::time::Duration::from_millis(50)).map(|_| {
                Message::View(Box::new(message::ViewMessage::WebInstall(
                    crate::app::web_install::Event::ProgressTick,
                )))
            })
        } else {
            Subscription::none()
        };

        let app_update_progress_tick = if self.update_panel.app_update_progress_rx.is_some() {
            iced::time::every(std::time::Duration::from_millis(50))
                .map(|_| Message::View(Box::new(message::ViewMessage::AppUpdateProgressTick)))
        } else {
            Subscription::none()
        };

        #[cfg(not(target_arch = "wasm32"))]
        let work_browser_runtime_tick = if let Some(interval) =
            message::view::panel::work_browser::runtime_tick_interval(self)
        {
            iced::time::every(interval)
                .map(|_| Message::View(Box::new(message::ViewMessage::WorkBrowserRuntimeTick)))
        } else {
            Subscription::none()
        };
        #[cfg(target_arch = "wasm32")]
        let work_browser_runtime_tick = Subscription::none();

        let selected_gateway_is_healthy = self
            .gateway_client_settings
            .servers
            .iter()
            .find(|server| server.id == self.gateway_client_settings.selected_server_id)
            .and_then(crate::app::message::gateway_health::server_health_key)
            .and_then(|key| self.gateway_client_settings.health.get(&key))
            .copied()
            .unwrap_or(false);
        let gateway_health_interval = if selected_gateway_is_healthy {
            std::time::Duration::from_secs(60)
        } else {
            std::time::Duration::from_secs(2)
        };
        let gateway_health_tick =
            iced::time::every(gateway_health_interval).map(|_| Message::GatewayHealthTick);

        let usage_center_tick = if crate::app::views::usage::center::is_visible(self) {
            iced::time::every(std::time::Duration::from_secs(5)).map(|_| {
                Message::View(Box::new(message::ViewMessage::UsageCenter(
                    crate::app::views::usage::center::Event::Tick,
                )))
            })
        } else {
            Subscription::none()
        };
        Subscription::batch(vec![
            #[cfg(not(target_arch = "wasm32"))]
            crate::app::digital_employees::subscription(self),
            Subscription::run(message::view::theme::system_appearance),
            usage_center_tick,
            crate::app::resource_tabs::stickies::reminder_subscription(self),
            cron_history_subscription(self),
            #[cfg(not(target_arch = "wasm32"))]
            lsp_installation_status_subscription(self),
            #[cfg(not(target_arch = "wasm32"))]
            {
                let interval = if self.voice.hotkeys.registered_config().is_some()
                    || self.voice.settings.has_endpoint()
                    || self.startup_state == crate::app::state::NativeStartupState::Starting
                {
                    self.voice.hotkeys.interval()
                } else {
                    std::time::Duration::from_secs(2)
                };
                iced::time::every(interval)
                    .map(|_| Message::Voice(Box::new(message::voice::Event::HotkeyTick)))
            },
            #[cfg(not(target_arch = "wasm32"))]
            if self.voice.chat_active() {
                iced::time::every(std::time::Duration::from_millis(50))
                    .map(|_| Message::Voice(Box::new(message::voice::Event::ChatTick)))
            } else {
                Subscription::none()
            },
            agent,
            #[cfg(not(target_arch = "wasm32"))]
            if self
                .session_state
                .session_runtime_states
                .values()
                .any(|runtime| !runtime.mcp_app_panels.is_empty())
            {
                iced::time::every(std::time::Duration::from_millis(250))
                    .map(|_| Message::Chat(Box::new(message::ChatMessage::McpAppPanelTick)))
            } else {
                Subscription::none()
            },
            #[cfg(not(target_arch = "wasm32"))]
            iced::time::every(crate::app::desktop_update::UPDATE_CHECK_INTERVAL)
                .map(|_| Message::View(Box::new(message::ViewMessage::AutoCheckAppUpdate))),
            #[cfg(target_os = "macos")]
            crate::app::native_menu::subscription(),
            #[cfg(any(unix, windows))]
            {
                let instance_interval =
                    if self.startup_state == crate::app::state::NativeStartupState::Starting {
                        std::time::Duration::from_millis(250)
                    } else {
                        std::time::Duration::from_secs(1)
                    };
                iced::time::every(instance_interval).map(|_| {
                    Message::Settings(Box::new(message::SettingsMessage::General(
                        message::GeneralSettingsMessage::InstanceTick,
                    )))
                })
            },
            if self.lifecycle.close_to_tray {
                iced::time::every(std::time::Duration::from_millis(500)).map(|_| {
                    Message::Settings(Box::new(message::SettingsMessage::General(
                        message::GeneralSettingsMessage::TrayTick,
                    )))
                })
            } else {
                Subscription::none()
            },
            events,
            terminal_subs,
            question_poll,
            permission_poll,
            todo_poll,
            if crate::app::subagents::should_poll(self) {
                iced::time::every(std::time::Duration::from_secs(3))
                    .map(|_| crate::app::subagents::message(crate::app::subagents::Event::Tick))
            } else {
                Subscription::none()
            },
            activity_animation_tick,
            ambient_glow_tick,
            #[cfg(not(target_arch = "wasm32"))]
            crate::app::components::top_bar::clock_subscription(self),
            task_pet_motion,
            task_board_ui_tick,
            if crate::app::subagents::execution::active_runs_visible(self) {
                iced::time::every(std::time::Duration::from_secs(3)).map(|_| {
                    use desktop_task_board::execution_sessions::Event;
                    message::TaskBoardMessage::ExecutionSessions(Event::Poll).into()
                })
            } else {
                Subscription::none()
            },
            preview_lsp_tick,
            design_generation_stream_tick,
            provider_models_sync_tick,
            app_update_progress_tick,
            #[cfg(not(target_arch = "wasm32"))]
            if self.desktop_update.download_policy.enabled {
                iced::time::every(std::time::Duration::from_secs(30)).map(|_| {
                    use chrono::Timelike;
                    Message::View(Box::new(message::ViewMessage::AppUpdateAutomation(
                        desktop_update::panel::PanelMessage::AutomaticDownloadTick(
                            chrono::Local::now().hour(),
                        ),
                    )))
                })
            } else {
                Subscription::none()
            },
            #[cfg(not(target_arch = "wasm32"))]
            web_install_progress_tick,
            work_browser_runtime_tick,
            #[cfg(not(target_arch = "wasm32"))]
            crate::app::webview_runtime::download_tab::subscription(self),
            #[cfg(not(target_arch = "wasm32"))]
            if self.shiju_app_preview.is_some() {
                iced::time::every(std::time::Duration::from_millis(250)).map(|_| {
                    Message::ShijuAppPreview(Box::new(crate::app::shiju_apps::preview::Event::CheckProcess))
                })
            } else {
                Subscription::none()
            },
            workflow_run,
            gateway_health_tick,
            crate::app::session_actions::subscription(self),
            if self.account.active_account().is_some() {
                iced::time::every(std::time::Duration::from_secs(60))
                    .map(|_| Message::Account(Box::new(message::AccountMessage::RefreshMonthlyQuota)))
            } else {
                Subscription::none()
            },
        ])
    }
}

fn collect_agent_subscription_requests(app: &App) -> Vec<Arc<crate::app::AgentRequest>> {
    desktop_session::session::agent::collect_agent_subscription_requests(
        &app.session_state.active_session_id,
        &app.session_state.session_runtime_states,
    )
}

pub(super) fn workflow_run_subscription_request(
    app: &App,
) -> Option<WorkflowRunSubscriptionRequest> {
    app.workflow_state.saved_app_run_subscription_request()
}

fn workflow_run_stream(req: &WorkflowRunSubscriptionRequest) -> WorkflowRunBoxStream<Message> {
    Box::pin(iced::futures::StreamExt::map(
        desktop_workflow_ui::message::workflow_run_stream(req, || {
            crate::app::config::gateway_client().map(|client| {
                gateway_workflow::GatewayWorkflowClient::new(client.transport().clone())
            })
        }),
        |msg| Message::WorkflowTool(Box::new(msg)),
    ))
}

#[cfg(test)]
#[path = "app_subscription_tests.rs"]
mod app_subscription_tests;

impl App {
    pub(crate) fn agent_stream_subscription(&self) -> Subscription<Message> {
        let agent_reqs = collect_agent_subscription_requests(self);

        if agent_reqs.is_empty() {
            Subscription::none()
        } else {
            let subs = agent_reqs
                .into_iter()
                .map(|req| {
                    #[cfg(not(target_arch = "wasm32"))]
                    if req.agent.as_deref()
                        == Some(desktop_session::session::agent::EMPLOYEE_CHAT_PROFILE)
                    {
                        let endpoint = crate::app::config::gateway_client_endpoint();
                        let Some(credential) =
                            crate::app::digital_employees::chat::credential(self, &endpoint)
                        else {
                            return Subscription::none();
                        };
                        let target = self
                            .session_state
                            .session_runtime_states
                            .get(&req.session)
                            .and_then(|runtime| runtime.employee_target.clone());
                        return Subscription::run_with(
                            super::agent_stream::EmployeeStream {
                                request: req,
                                endpoint,
                                credential,
                                target,
                            },
                            super::agent_stream::employee_stream,
                        );
                    }
                    Subscription::run_with(req, |req: &Arc<crate::app::AgentRequest>| {
                        agent_stream(req)
                    })
                })
                .collect::<Vec<_>>();
            Subscription::batch(subs)
        }
    }
}

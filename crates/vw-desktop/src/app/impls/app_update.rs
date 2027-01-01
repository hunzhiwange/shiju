use iced::Task;

#[cfg(not(target_arch = "wasm32"))]
use crate::app::digital_employees;

use super::message;
use super::{App, Message, Screen};
use crate::app::ui_types::ClipboardShortcutKind;

#[cfg(not(target_arch = "wasm32"))]
#[path = "app_redraw.rs"]
mod redraw;

#[cfg(test)]
use desktop_settings_network::bootstrap::selected_gateway_became_healthy;

pub(in crate::app) fn task_board_paste_shortcut(app: &App) -> Option<Task<Message>> {
    use crate::app::state::TaskBoardDetailTab;
    use desktop_task_board::creation::Event as CreationEvent;
    use desktop_task_board::detail::{
        AttachmentPasteTarget, Event as DetailEvent, FORM_PROMPT_EDITOR_ID, PromptToolbarMenu,
    };

    if !app.task_board_active()
        || app.navigation_panels.show_system_settings
        || app.task_board.task_board_settings_modal_open
        || app.task_board.create.editing_handoff
        || app.task_board.work_search.is_some()
        || app.task_board.work_log.is_some()
        || crate::app::views::task_board::project_access_open(app)
    {
        return None;
    }

    if app.task_board.task_board_create_modal_open {
        if app.task_board.task_board_is_import_mode || app.task_board.create.submitting {
            return Some(Task::none());
        }
        let prompt_id = iced::widget::Id::new(FORM_PROMPT_EDITOR_ID);
        let text_inputs = [
            iced::widget::Id::new(desktop_task_board::panel::CREATE_TITLE_INPUT_ID),
            iced::widget::Id::new(desktop_task_board::creation::INPUT_ID),
            iced::widget::Id::new(desktop_task_board::creation::REFERENCE_SEARCH_ID),
            iced::widget::Id::new(desktop_task_board::creation::PREVIEW_TITLE_ID),
        ];
        return Some(iced::widget::operation::is_focused(prompt_id).collect().then(
            move |focused| {
                if focused.contains(&true) {
                    return Task::done(Message::TaskBoard(Box::new(
                        message::TaskBoardMessage::Creation(CreationEvent::Paste),
                    )));
                }
                Task::batch(text_inputs.iter().cloned().map(iced::widget::operation::is_focused))
                    .collect()
                    .then(|focused| {
                        if focused.into_iter().any(std::convert::identity) {
                            Task::none()
                        } else {
                            Task::done(Message::TaskBoard(Box::new(
                                message::TaskBoardMessage::Creation(
                                    CreationEvent::PasteAttachmentsOnly,
                                ),
                            )))
                        }
                    })
            },
        ));
    }

    let board = &app.task_board;
    if board.task_board_worktree_pixel_office
        || board.task_board_detail_tab == TaskBoardDetailTab::Logs
    {
        return None;
    }
    let task = board.task_board_viewing_logs.as_ref()?;
    let state = &board.detail;
    if task.archived
        || task.deleted
        || state.task_id != task.id
        || app.board_project().as_deref() != Some(state.project.as_str())
        || state.data.is_none()
        || state.load_failed
        || state.deleting_comment.is_some()
        || state.subtasks.menu == Some(desktop_task_board::detail::subtasks::Menu::Delete)
        || state.issue_link_draft.is_some()
        || state.deleting_work_log.is_some()
        || state.time_tracking_editor.is_some()
        || state.editor.is_some()
    {
        return None;
    }

    if let Some(draft) = &state.prompt_draft {
        if draft.preview.is_none() && draft.toolbar_menu != Some(PromptToolbarMenu::TextColor) {
            return Some(Task::done(Message::TaskBoard(Box::new(
                message::TaskBoardMessage::Detail(DetailEvent::PasteIntoTarget(
                    AttachmentPasteTarget::PromptModal,
                )),
            ))));
        }
        return Some(Task::none());
    }

    Some(crate::app::views::task_board::paste_detail(app))
}

fn route_clipboard_shortcut(app: &App, kind: ClipboardShortcutKind) -> Task<Message> {
    // In a split workspace, route to the focused terminal or chat editor first.
    if kind == ClipboardShortcutKind::Paste
        && (app.navigation_tabs.screen == Screen::TaskBoard
            || app.task_board.task_board_create_modal_open
            || app.task_board.detail.prompt_draft.is_some())
        && let Some(task) = task_board_paste_shortcut(app)
    {
        return task;
    }
    let input_id = app.session_state.input_editor_id.clone();
    let fallback = move || {
        iced::widget::operation::is_focused(input_id.clone())
            .map(move |input_focused| Message::ClipboardShortcutRouted { kind, input_focused })
    };
    #[cfg(not(target_arch = "wasm32"))]
    {
        let shortcuts = terminal_clipboard_shortcuts(app, kind);
        if !shortcuts.is_empty() {
            return Task::batch(shortcuts.into_iter().map(|(widget_id, message)| {
                iced::widget::operation::is_focused(widget_id)
                    .map(move |focused| focused.then(|| message.clone()))
            }))
            .collect()
            .then(move |messages| match messages.into_iter().flatten().next() {
                Some(message) => Task::done(message),
                None => fallback(),
            });
        }
    }
    fallback()
}

#[cfg(not(target_arch = "wasm32"))]
fn terminal_clipboard_shortcuts(
    app: &App,
    kind: ClipboardShortcutKind,
) -> Vec<(iced::widget::Id, Message)> {
    use crate::app::cli_workbench::{Surface, terminal_panel_visible};
    use desktop_terminal::message::{ContentAction, TerminalMessage};

    let action = match kind {
        ClipboardShortcutKind::Copy => ContentAction::Copy,
        ClipboardShortcutKind::Paste => ContentAction::PasteText,
        ClipboardShortcutKind::Cut => return Vec::new(),
    };
    let mut shortcuts = Vec::new();
    if !app.terminal.is_fullscreen
        && !app.navigation_panels.show_system_settings
        && let Some(surface) = Surface::from_screen(app.navigation_tabs.screen)
    {
        shortcuts.extend(surface.clipboard_shortcut(app, action));
    }
    if !terminal_panel_visible(app) {
        return shortcuts;
    }
    if app
        .terminal_ssh
        .terminal_ssh_visible(app.terminal_project_path(), app.terminal.active_group())
        && let Some(shortcut) = Surface::Terminal.clipboard_shortcut(app, action)
    {
        shortcuts.push(shortcut);
    }
    if let Some(tab) = app.terminal.tabs.iter().find(|tab| {
        app.terminal.active_id == Some(tab.id)
            && app.terminal.panes.is_visible_tab(tab.id)
            && tab.edit_title.is_none()
    }) {
        let widget_id = tab.term.widget_id().clone();
        let message = Message::Terminal(Box::new(TerminalMessage::ClipboardShortcut(
            widget_id.clone(),
            action,
        )));
        shortcuts.push((widget_id, message));
    }
    shortcuts
}

fn copy_shortcut_without_input(app: &mut App) -> Task<Message> {
    if app.navigation_tabs.screen == Screen::Project && app.git.show_git_copy_modal {
        if app.git.git_copy_modal_use_color {
            message::git::update(
                app,
                message::GitMessage::CopyModalCodeEditorEvent(iced_code_editor::Message::Copy),
            )
        } else {
            Task::done(Message::CopyCode(app.git.git_copy_modal_editor.text()))
        }
    } else if app.navigation_tabs.screen == Screen::Preview {
        message::editor::update(app, message::EditorMessage::Copy)
    } else if app.navigation_tabs.screen == Screen::Project
        && crate::app::views::project::work_resources::preview_visible(app)
        && !app.git.git_diff_selected_lines.is_empty()
    {
        message::git::update(app, message::GitMessage::CopyDiffSelection)
    } else if let Some(selection) = crate::app::subagents::selected_text(app) {
        Task::done(Message::CopyCode(selection.to_owned()))
    } else if app.navigation_tabs.screen == Screen::Project
        && let Some(selection) = &app.chat_interaction.chat_markdown_selection
        && app.session_state.active_session_id.as_deref() == Some(selection.session_id.as_str())
    {
        Task::done(Message::CopyCode(selection.text.clone()))
    } else {
        message::editor::update(app, message::EditorMessage::Copy)
    }
}

pub(crate) fn copy_chat_message(
    app: &mut App,
    session_id: String,
    message_idx: usize,
) -> Task<Message> {
    if app.session_state.active_session_id.as_deref() != Some(session_id.as_str()) {
        return Task::none();
    }
    let Some(text) = crate::app::components::chat_panel::message_view::chat_message_action_text(
        app,
        message_idx,
        false,
    ) else {
        return Task::none();
    };
    copy_code(app, text)
}

const COPY_FEEDBACK_DURATION: std::time::Duration = std::time::Duration::from_secs(2);

fn copy_code(app: &mut App, text: String) -> Task<Message> {
    let hash = app.clipboard_state.copied(&text);

    Task::batch(vec![
        copy_text_task(text, hash),
        message::after(COPY_FEEDBACK_DURATION, Message::CopyFeedbackExpired(hash)),
    ])
}

fn copy_text_task(text: String, hash: u64) -> Task<Message> {
    #[cfg(not(target_arch = "wasm32"))]
    {
        message::write_native_clipboard(text)
            .map(move |result| Message::ClipboardCopyFinished { hash, result })
    }
    #[cfg(target_arch = "wasm32")]
    {
        let _ = hash;
        iced::clipboard::write(text).map(|_: ()| Message::CopyDone)
    }
}

fn is_window_scoped_view_message(msg: &message::ViewMessage) -> bool {
    use message::ViewMessage;
    match msg {
        ViewMessage::WindowFocused(_)
        | ViewMessage::WindowUnfocused(_)
        | ViewMessage::WindowResized(..)
        | ViewMessage::WindowMoved(..)
        | ViewMessage::CloseRequested(_)
        | ViewMessage::WindowClosed(_)
        | ViewMessage::CreateProjectTaskShortcut(_)
        | ViewMessage::TraverseFormFocus(..)
        | ViewMessage::NavigateHistory(_, Some(_))
        | ViewMessage::ActivityAnimationTick
        | ViewMessage::TaskPetMotionTick
        | ViewMessage::WorkBrowserRuntimeTick
        | ViewMessage::AutoCheckAppUpdate
        | ViewMessage::AutoCheckAppUpdateFinished(..)
        | ViewMessage::CheckAppUpdateFinished(..)
        | ViewMessage::AppUpdateAutomation(..)
        | ViewMessage::AppUpdateProgressTick
        | ViewMessage::AppUpdateFinished(..)
        | ViewMessage::AppUpdateSourceSaved(..)
        | ViewMessage::SkipAppUpdateSaved(..)
        | ViewMessage::CheckCliToolUpdateFinished(..)
        | ViewMessage::InstallCliToolFinished(..)
        | ViewMessage::RestartAppFinished(..)
        | ViewMessage::ShutdownFinished
        | ViewMessage::AppThemeSelected(_)
        | ViewMessage::SystemThemeChanged(_)
        | ViewMessage::TaskPetSizeSaved(..) => false,
        #[cfg(not(target_arch = "wasm32"))]
        ViewMessage::WebInstall(..)
        | ViewMessage::AppUpdatePrepared(..)
        | ViewMessage::AppUpdateDownloadPrepared(..) => false,
        #[cfg(windows)]
        ViewMessage::WindowsTitleBar(..) | ViewMessage::WindowsTitleBarRescaled(_) => false,
        _ => true,
    }
}

fn is_window_scoped_chat_message(msg: &message::ChatMessage) -> bool {
    use message::ChatMessage;
    !matches!(
        msg,
        ChatMessage::AgentStreamDelta(..)
            | ChatMessage::AgentToolLifecycle(..)
            | ChatMessage::McpAppPanelTick
            | ChatMessage::AgentCollaboration(..)
            | ChatMessage::AgentKnowledge(..)
            | ChatMessage::AgentCompactionStatus(..)
            | ChatMessage::AgentTodoContinuation(..)
            | ChatMessage::AgentModelRecovery(..)
            | ChatMessage::VisibleTaskSessionLoaded(..)
            | ChatMessage::AgentStreamDeltaFlush(..)
            | ChatMessage::AgentStreamSessionSaveFlush(..)
            | ChatMessage::AgentStreamSessionDeltaSaved { .. }
            | ChatMessage::AgentContextLoaded(..)
            | ChatMessage::AgentWorkflowNodeUpdate(..)
            | ChatMessage::PlanRunSessionStarted { .. }
            | ChatMessage::PlanRunSessionDelta { .. }
            | ChatMessage::PlanRunSessionWaiting(..)
            | ChatMessage::PlanRunSessionFinished(..)
            | ChatMessage::PlanRunSessionCancelled(..)
            | ChatMessage::AgentStepStart(..)
            | ChatMessage::AgentStepFinish(..)
            | ChatMessage::AgentStepCostLoaded(..)
            | ChatMessage::AgentPostToolRound(..)
            | ChatMessage::SessionChangesLoaded(..)
            | ChatMessage::AgentChangesUpdated(..)
            | ChatMessage::AgentChangesReconnected(..)
            | ChatMessage::AgentSessionDiffSummary(..)
            | ChatMessage::SessionSummaryReloaded(..)
            | ChatMessage::SessionSaveAck
            | ChatMessage::SessionSaveFailed(..)
            | ChatMessage::AgentStreamDone(..)
            | ChatMessage::AgentStreamCancelled(..)
            | ChatMessage::AgentStreamStopFinished(..)
            | ChatMessage::AgentStreamError(..)
            | ChatMessage::AgentStreamTurnFailed { .. }
            | ChatMessage::DraftResponseReloaded { .. }
            | ChatMessage::DraftPublicationRefreshed { .. }
            | ChatMessage::DraftReplayChecked { .. }
            | ChatMessage::PublishedSessionTitleLoaded(..)
            | ChatMessage::QuestionPollTick
            | ChatMessage::PermissionPollTick
            | ChatMessage::LoadInputPanelTodos
            | ChatMessage::TodoPollTick
            | ChatMessage::QuestionListLoaded(..)
            | ChatMessage::PermissionListLoaded(..)
            | ChatMessage::InputPanelTodosLoaded(..)
            | ChatMessage::QuestionReplySubmitted(..)
            | ChatMessage::QuestionRejected(..)
            | ChatMessage::PermissionReplySubmitted(..)
            | ChatMessage::QuestionOptionToggled(..)
            | ChatMessage::QuestionCustomChanged(..)
            | ChatMessage::QuestionSubmit
            | ChatMessage::QuestionReject
            | ChatMessage::PermissionApproveOnce
            | ChatMessage::PermissionApproveAlways
            | ChatMessage::PermissionApproveAllAlways
            | ChatMessage::PermissionReject
            | ChatMessage::PermissionSelectRequest(..)
            | ChatMessage::TodoAnimTick
            | ChatMessage::AgentInstallationStatusesLoaded(..)
            | ChatMessage::SessionMcpToolsLoaded(..)
            | ChatMessage::StopPlanRunFinished { .. }
    )
}

#[cfg(not(target_arch = "wasm32"))]
fn is_window_scoped_workbench_projects_event(
    event: &crate::app::workbench_projects::Event,
) -> bool {
    use crate::app::project_order::ProjectList;
    use crate::app::workbench_projects::Event;
    matches!(
        event,
        Event::WorkspacePickerChanged(_)
            | Event::InlineProjectPickerChanged(_)
            | Event::WorkspaceProjectSelected(_)
            | Event::RefreshWorkspace
            | Event::OpenMenu(ProjectList::WorkspacePicker, ..)
            | Event::SearchOpened(ProjectList::WorkspacePicker)
            | Event::SearchChanged(ProjectList::WorkspacePicker, ..)
            | Event::SearchClosed(ProjectList::WorkspacePicker)
            | Event::SwitcherExpanded(..)
            | Event::SwitchSurface(..)
    )
}

pub(crate) fn is_window_scoped_message(message: &Message) -> bool {
    match message {
        Message::Project(_)
        | Message::ForPane(..)
        | Message::ForTaskBoard(..)
        | Message::Preview(_)
        | Message::PreviewIoFinished { .. }
        | Message::PreviewAutoSaveDue { .. }
        | Message::PreviewEditorUnfocused { .. }
        | Message::Editor(_)
        | Message::Search(_)
        | Message::Git(_)
        | Message::ProjectChatPreferencesLoaded(..)
        | Message::ProjectChatPreferencesSaved(..)
        | Message::SessionDetailsHovered { .. }
        | Message::SessionDetailsLoaded(..)
        | Message::CopyShortcut
        | Message::CutShortcut
        | Message::PasteShortcut
        | Message::ClipboardShortcutRouted { .. }
        | Message::SampleScreenColor(_)
        | Message::CopyCode(_)
        | Message::ChatMarkdownSelectionChanged { .. }
        | Message::CopyChatMessage { .. }
        | Message::CopyFile(_)
        | Message::CopyFileLoaded(_)
        | Message::ClipboardCopyFinished { .. }
        | Message::CopyDone
        | Message::CopyFeedbackExpired(_)
        | Message::CloseError => true,
        Message::Terminal(msg) => !matches!(
            msg.as_ref(),
            message::TerminalMessage::ConfigSaveDue(_) | message::TerminalMessage::ConfigSaved(_)
        ),
        #[cfg(not(target_arch = "wasm32"))]
        Message::PreviewLspTick
        | Message::GitWorkbench(_)
        | Message::TerminalGroup(..)
        | Message::CliWorkbench(_) => true,
        #[cfg(target_os = "macos")]
        Message::ChatVideo(event) => !matches!(event.as_ref(), crate::app::chat_video::Event::Tick),
        Message::View(view_msg) => is_window_scoped_view_message(view_msg),
        Message::Chat(chat_msg) => is_window_scoped_chat_message(chat_msg),
        #[cfg(not(target_arch = "wasm32"))]
        Message::WorkbenchProjects(event) => is_window_scoped_workbench_projects_event(event),
        _ => false,
    }
}

pub(crate) fn wrap_for_window(window: iced::window::Id, message: Message) -> Message {
    match message {
        Message::None | Message::ForWindow(_, _) => message,
        Message::Batch(items) => {
            Message::Batch(items.into_iter().map(|item| wrap_for_window(window, item)).collect())
        }
        other if is_window_scoped_message(&other) => Message::ForWindow(window, Box::new(other)),
        other => other,
    }
}

struct BackgroundUpdateGuard<'a> {
    app: &'a mut App,
    active: bool,
}

impl<'a> BackgroundUpdateGuard<'a> {
    fn new(app: &'a mut App, active: bool) -> Self {
        if active {
            app.main_windows.enter_background_update();
        }
        Self { app, active }
    }
}

impl std::ops::Deref for BackgroundUpdateGuard<'_> {
    type Target = App;

    fn deref(&self) -> &Self::Target {
        self.app
    }
}

impl std::ops::DerefMut for BackgroundUpdateGuard<'_> {
    fn deref_mut(&mut self) -> &mut Self::Target {
        self.app
    }
}

impl Drop for BackgroundUpdateGuard<'_> {
    fn drop(&mut self) {
        if self.active {
            self.app.main_windows.leave_background_update();
        }
    }
}

impl App {
    pub(crate) fn update_for_window(
        &mut self,
        target_id: iced::window::Id,
        inner: Message,
    ) -> Task<Message> {
        let inner = match inner {
            Message::None => return Task::none(),
            Message::ForWindow(nested_id, nested_inner) => {
                return self.update_for_window(nested_id, *nested_inner);
            }
            Message::Batch(items) => {
                let tasks: Vec<Task<Message>> = items
                    .into_iter()
                    .map(|item| {
                        let routed = wrap_for_window(target_id, item);
                        self.update(routed)
                    })
                    .filter(|task| task.units() > 0)
                    .collect();
                return if tasks.is_empty() { Task::none() } else { Task::batch(tasks) };
            }
            other if !is_window_scoped_message(&other) => return self.update(other),
            other => other,
        };
        if !self.main_windows.contains(target_id) {
            return Task::none();
        }
        let previous = self.main_windows.active_id();
        let background = previous.is_some_and(|prev| prev != target_id);
        if background
            && matches!(
                &inner,
                Message::View(view)
                    if matches!(
                        view.as_ref(),
                        message::ViewMessage::PointerMoved(..)
                            | message::ViewMessage::GlobalCursorLeft
                            | message::ViewMessage::GlobalMouseReleased
                    )
            )
        {
            return Task::none();
        }
        let mut app = BackgroundUpdateGuard::new(self, background);
        app.swap_in_window(target_id);
        let raw_task = app.update(inner);
        let task_owner =
            if background { target_id } else { app.main_windows.active_id().unwrap_or(target_id) };
        let task = raw_task.map(move |msg| wrap_for_window(task_owner, msg));
        if let Some(prev) = previous
            && prev != target_id
            && app.main_windows.contains(prev)
            && app.main_windows.active_id() == Some(target_id)
        {
            app.swap_in_window(prev);
        }
        drop(app);
        task
    }

    pub fn update(&mut self, message: Message) -> Task<Message> {
        #[cfg(not(target_arch = "wasm32"))]
        if let Message::CliWorkbench(event) = &message {
            use crate::app::cli_workbench::Event;
            let event = match event.as_ref() {
                Event::Terminal(inner) => inner.as_ref(),
                event => event,
            };
            if let Event::Response(owner, ..) = event
                && self.main_window_id != Some(*owner)
            {
                return self.update_for_window(*owner, message);
            }
        }
        if let Message::ForWindow(target_id, inner) = message {
            return self.update_for_window(target_id, *inner);
        }
        let message = match message {
            Message::ForPane(instance, tab, inner) => {
                let nav = &self.navigation_tabs;
                if nav.active_tab_id.as_deref() != Some(tab.as_str())
                    || !nav.active_group().is_some_and(|group| group.panes.instance == *instance)
                {
                    return Task::none();
                }
                *inner
            }
            Message::ForTaskBoard(token, inner) => {
                let Some(event) =
                    crate::app::resource_tabs::board::runtime::receive(self, token, *inner)
                else {
                    return Task::none();
                };
                event
            }
            other => other,
        };
        #[cfg(target_os = "macos")]
        if let Message::ChatVideo(event) = &message
            && matches!(event.as_ref(), crate::app::chat_video::Event::Tick)
        {
            return crate::app::chat_video::update(self, crate::app::chat_video::Event::Tick);
        }
        if matches!(
            &message,
            Message::View(view) if matches!(view.as_ref(), message::ViewMessage::TaskPetMotionTick)
        ) {
            return self.refresh_task_pet_window();
        }
        if let Message::View(view) = &message
            && let message::ViewMessage::PointerMoved(x, y) = view.as_ref()
            && !self.needs_global_pointer_move()
        {
            self.cursor_position = iced::Point::new(*x, *y);
            return Task::none();
        }
        #[cfg(not(target_arch = "wasm32"))]
        let idle_poll = self.can_preserve_idle_frame(&message);
        #[cfg(target_arch = "wasm32")]
        let idle_poll = false;
        if !idle_poll
            && let Some(window_id) = self.main_windows.active_id().or(self.main_window_id)
            && let Some(pos) = desktop_navigation::global_events::last_cursor_position(window_id)
        {
            self.cursor_position = pos;
        }
        #[cfg(not(target_arch = "wasm32"))]
        redraw::record(self, &message);
        crate::app::page_history::initialize(self);
        let local_skills_visible = crate::app::components::system_settings_skills::is_visible(self);
        #[cfg(not(target_arch = "wasm32"))]
        let board_was_fullscreen = digital_employees::is_fullscreen(self);
        #[cfg(not(target_arch = "wasm32"))]
        let browser_surface = message::view::panel::work_browser::visible_surface(self);
        #[cfg(not(target_arch = "wasm32"))]
        let preview_was_visible = crate::app::shiju_apps::preview::is_visible(self);
        #[cfg(not(target_arch = "wasm32"))]
        let check_webview_window = matches!(
            &message,
            Message::View(view) if matches!(view.as_ref(), message::ViewMessage::WorkBrowserRuntimeTick)
        ) || matches!(
            &message,
            Message::ShijuAppPreview(event)
                if matches!(event.as_ref(), crate::app::shiju_apps::preview::Event::CheckProcess)
        );
        let preview_editor = match &message {
            Message::PreviewEditorUnfocused { .. } => None,
            _ => message::preview::tab::focused_context(self),
        };
        let resource_file = crate::app::resource_tabs::active_file_path(self).map(str::to_owned);
        #[cfg(not(target_arch = "wasm32"))]
        let workbench_editor = crate::app::git_workbench::visible_editor(self);
        #[cfg(not(target_arch = "wasm32"))]
        let terminal_location = (
            self.navigation_mode.workspace_mode,
            message::view::panel::tabs::active_work_resource_tab(self),
            crate::app::resource_tabs::active_terminal(self).map(|(id, _)| id),
        );
        let task = self.dispatch(message);
        #[cfg(target_os = "macos")]
        if !self.main_windows.is_background_update() {
            crate::app::chat_video::close_if_stale(self);
        }
        #[cfg(not(target_arch = "wasm32"))]
        let skip_idle_sync =
            idle_poll && !self.main_windows.has_redraw_requests() && task.units() == 0;
        #[cfg(target_arch = "wasm32")]
        let skip_idle_sync = false;
        if skip_idle_sync {
            #[cfg(not(target_arch = "wasm32"))]
            let task = if !self.main_windows.is_background_update() && check_webview_window {
                Task::batch([task, crate::app::webview_runtime::check_main_window(self)])
            } else {
                task
            };
            return crate::app::resource_tabs::board::runtime::scope(self, task);
        }
        let task = if self.main_windows.is_background_update() {
            task
        } else {
            let task = Task::batch([
                task,
                message::chat::knowledge::restore(self),
                self.sync_tab_preferences(),
                crate::app::resource_tabs::sync_file_editor(self, resource_file.as_deref()),
            ]);
            #[cfg(not(target_arch = "wasm32"))]
            let task = {
                let relocated = terminal_location
                    != (
                        self.navigation_mode.workspace_mode,
                        message::view::panel::tabs::active_work_resource_tab(self),
                        crate::app::resource_tabs::active_terminal(self).map(|(id, _)| id),
                    );
                Task::batch([task, crate::app::terminal::sync_resource_tab(self, relocated)])
            };
            #[cfg(not(target_arch = "wasm32"))]
            {
                crate::app::workbench_projects::close_hidden_pickers(self);
                crate::app::chat_image_preview::close_if_stale(self);
            }
            task
        };
        let background_update = self.main_windows.is_background_update();
        let task = if background_update {
            task
        } else {
            let task = Task::batch([
                task,
                message::preview::tab::focus_context_changed(self, preview_editor),
                #[cfg(not(target_arch = "wasm32"))]
                crate::app::git_workbench::focus_context_changed(self, workbench_editor),
            ]);
            #[cfg(not(target_arch = "wasm32"))]
            let task = if board_was_fullscreen && !digital_employees::is_fullscreen(self) {
                Task::batch([task, digital_employees::exit_fullscreen(self)])
            } else {
                task
            };
            if local_skills_visible
                && !crate::app::components::system_settings_skills::is_visible(self)
            {
                crate::app::components::system_settings_skills::invalidate(self);
            }
            let task = if let Some(history) = crate::app::page_history::after_update(self) {
                Task::batch([task, history])
            } else {
                task
            };
            #[cfg(not(target_arch = "wasm32"))]
            let task = if !self.shutdown_requested
                && browser_surface != message::view::panel::work_browser::visible_surface(self)
            {
                Task::batch([task, message::view::panel::sync_work_browser(self)])
            } else {
                task
            };
            #[cfg(not(target_arch = "wasm32"))]
            let task = if check_webview_window {
                Task::batch([task, crate::app::webview_runtime::check_main_window(self)])
            } else {
                task
            };
            #[cfg(not(target_arch = "wasm32"))]
            let task = {
                use crate::app::shiju_apps::preview;
                let preview_task = preview::sync(self);
                // Dispatch may have closed or replaced the helper before sync.
                let ownership = (preview_was_visible != preview::is_visible(self))
                    .then(|| message::view::panel::work_browser::sync_webview_ownership(self));
                match (preview_task, ownership) {
                    (None, None) => task,
                    (preview, ownership) => {
                        Task::batch(std::iter::once(task).chain(preview).chain(ownership))
                    }
                }
            };
            task
        };
        crate::app::resource_tabs::board::runtime::scope(self, task)
    }

    pub(in crate::app) fn dispatch(&mut self, message: Message) -> Task<Message> {
        #[cfg(not(target_arch = "wasm32"))]
        if let Some(task) = crate::app::chat_image_preview::intercept(self, &message) {
            return task;
        }
        #[cfg(not(target_arch = "wasm32"))]
        let message = match message {
            Message::CliWorkbench(event) => {
                let task = crate::app::cli_workbench::update(self, *event);
                crate::app::project_switcher::close_if_hidden(self);
                return task;
            }
            message => message,
        };
        if let Message::View(view) = &message
            && let message::ViewMessage::NavigateHistory(direction, window) = view.as_ref()
            && !crate::app::page_history::can_navigate(self, *direction, *window)
        {
            return Task::none();
        }
        if crate::app::message::app_providers::leave::intercept(self, &message) {
            return Task::none();
        }
        #[cfg(not(target_arch = "wasm32"))]
        if !self.main_windows.is_background_update() {
            message::voice::invalidate(self);
            let cancel_voice = match &message {
                Message::View(view) => match view.as_ref() {
                    message::ViewMessage::CloseRequested(window_id)
                    | message::ViewMessage::WindowClosed(window_id) => {
                        self.main_windows.len() <= 1
                            || self.main_windows.active_id() == Some(*window_id)
                    }
                    message::ViewMessage::GlobalKeyPressed(
                        iced::keyboard::Key::Named(iced::keyboard::key::Named::Escape),
                        _,
                    ) => true,
                    _ => false,
                },
                _ => false,
            };
            if cancel_voice {
                message::voice::cancel(self);
            }
        }
        let project_management_was_visible = self.navigation_tabs.screen == Screen::Projects;
        let usage_was_visible = crate::app::views::usage::center::is_visible(self);
        let refresh_pins = self.prepare_session_ui_projection(&message);
        #[cfg(not(target_arch = "wasm32"))]
        let idle_poll = self.can_preserve_idle_frame(&message);
        let wake = crate::app::session_actions::wake_for_event(self, &message);
        let task = match message {
            #[cfg(target_os = "macos")]
            Message::ChatVideo(event) => crate::app::chat_video::update(self, *event),
            #[cfg(not(target_arch = "wasm32"))]
            Message::ChatImagePreview(event) => {
                crate::app::chat_image_preview::update(self, *event)
            }
            #[cfg(not(target_arch = "wasm32"))]
            Message::WorkbenchProjects(event) => {
                crate::app::workbench_projects::update(self, *event)
            }
            Message::ProjectOrdering(event) => crate::app::project_order::update(self, *event),
            #[cfg(not(target_arch = "wasm32"))]
            message @ Message::CliWorkbench(_) => {
                return self.update(message);
            }
            Message::SessionDetailsHovered { session_id, project_id, directory } => {
                self.load_session_hover_details(*session_id, *project_id, *directory)
            }
            Message::SessionDetailsLoaded(id, details) => {
                self.session_ui_projection.hover_details_loading.remove(&id);
                self.session_ui_projection.hover_details.insert(id, *details);
                Task::none()
            }
            Message::SessionPinsLoaded(generation, result) => {
                self.apply_session_pins(generation, result.map(|pins| *pins));
                Task::none()
            }
            #[cfg(not(target_arch = "wasm32"))]
            message @ (Message::StartupCliServiceBootstrapped(_)
            | Message::StartupFastPathReady
            | Message::StartupGatewaySnapshotLoaded(..)
            | Message::StartupSessionsLoaded(..)) => {
                match super::app_init::dispatch::update(self, message) {
                    super::app_init::dispatch::Update::Continue(task) => task,
                    super::app_init::dispatch::Update::Return(task) => return task,
                }
            }
            Message::ScopedBootstrapAppConfig(payload) => {
                let (scope, result) = *payload;
                if scope
                    != crate::app::config::preferences_scope(
                        &crate::app::config::gateway_client_endpoint(),
                    )
                {
                    return Task::none();
                }
                #[cfg(target_arch = "wasm32")]
                return self.update(Message::BootstrapAppConfig(result.map(Box::new)));
                #[cfg(not(target_arch = "wasm32"))]
                {
                    if let Ok(cfg) = result {
                        self.restore_main_tabs(&cfg);
                        crate::app::resource_tabs::restore(self, &cfg);
                        self.restore_workbench_preferences(&cfg);
                        self.restore_task_comment_preferences(&cfg);
                    }
                    Task::none()
                }
            }
            message @ (Message::StartupAppConfigLoaded(_)
            | Message::BootstrapAppConfig(_)
            | Message::StartupSystemSettingsLoaded(_)
            | Message::BootstrapSystemSettings(_)
            | Message::StartupAgentConfigLoaded(_)
            | Message::StartupBrowserConfigLoaded(_)
            | Message::BootstrapBrowserConfig(_)
            | Message::BootstrapAcpAgentsLoaded(_)
            | Message::BootstrapArchivedSessions(_)
            | Message::ExternalAppsLoaded(_)) => {
                match super::app_init::dispatch::update(self, message) {
                    super::app_init::dispatch::Update::Continue(task) => task,
                    super::app_init::dispatch::Update::Return(task) => return task,
                }
            }
            Message::SessionPreviewsLoaded(result) => {
                match result {
                    Ok(previews) => {
                        self.session_state
                            .session_previews
                            .extend(crate::app::session::build_session_previews(previews));
                    }
                    Err(error) => {
                        self.push_notification(format!(
                            "Failed to load session previews: {}",
                            error
                        ));
                    }
                }
                Task::none()
            }
            Message::ProjectChatPreferencesLoaded(payload) => {
                let (scope, revision, result) = *payload;
                self.project_chat_preferences_loaded(scope, revision, result)
            }
            Message::ProjectChatPreferencesSaved(scope, result) => {
                self.project_chat_preferences_saved(*scope, result)
            }
            Message::DesktopPreferencesSaved(scope, result) => {
                self.desktop_preferences_saved(*scope, result)
            }
            Message::SystemSettingsSaved(scope, section, result) => {
                self.system_settings_saved(*scope, section, result)
            }
            message @ (Message::GatewayHealthTick | Message::GatewayHealthChecked(_)) => {
                match super::app_init::dispatch::update(self, message) {
                    super::app_init::dispatch::Update::Continue(task) => task,
                    super::app_init::dispatch::Update::Return(task) => return task,
                }
            }
            Message::Account(msg) => {
                #[cfg(not(target_arch = "wasm32"))]
                let repository_loaded = match msg.as_ref() {
                    message::account::AccountMessage::RepositoryLoaded(result) => {
                        Some(result.is_ok())
                    }
                    _ => None,
                };
                #[cfg(not(target_arch = "wasm32"))]
                let previous_account = matches!(
                    msg.as_ref(),
                    message::account::AccountMessage::RepositoryLoaded(_)
                        | message::account::AccountMessage::RepositoryPersisted { .. }
                )
                .then(|| self.account.repository().active_account_id().map(str::to_owned));
                let account = message::account::update(self, *msg);
                #[cfg(not(target_arch = "wasm32"))]
                let account = {
                    let identity_changed = previous_account.is_some_and(|previous| {
                        previous.as_deref() != self.account.repository().active_account_id()
                    });
                    if repository_loaded.is_some() || identity_changed {
                        Task::batch([
                            account,
                            crate::app::cli_workbench::recovery::account_updated(
                                self,
                                repository_loaded,
                                identity_changed,
                            ),
                        ])
                    } else {
                        account
                    }
                };
                account
            }
            #[cfg(not(target_arch = "wasm32"))]
            Message::DigitalEmployees(event) => {
                crate::app::digital_employees::update(self, *event)
            }
            #[cfg(not(target_arch = "wasm32"))]
            Message::ShijuApps(msg) => message::shiju_apps::update(self, *msg),
            #[cfg(not(target_arch = "wasm32"))]
            Message::ShijuAppPreview(event) => {
                crate::app::shiju_apps::preview::update(self, *event)
            }
            #[cfg(not(target_arch = "wasm32"))]
            Message::EmbeddedWebviewMainWindowUnavailable(id) => {
                if self.main_window_id == Some(id) && !self.work_browser.window_focused {
                    crate::app::webview_runtime::hide_embedded_webviews(self)
                } else {
                    Task::none()
                }
            }
            #[cfg(not(target_arch = "wasm32"))]
            Message::SkillHub(msg) => message::skill_hub::update(self, *msg),
            Message::Project(msg) => message::project::update(self, *msg),

            Message::View(msg) => message::view::update(self, *msg),

            Message::Git(msg) => message::git::update(self, *msg),
            #[cfg(not(target_arch = "wasm32"))]
            Message::GitWorkbench(event) => crate::app::git_workbench::update(self, *event),

            #[cfg(not(target_arch = "wasm32"))]
            Message::Voice(event) => message::voice::update(self, *event),
            Message::Chat(msg) => message::chat::update(self, *msg),

            Message::Search(msg) => message::search::update(self, msg),

            Message::Settings(msg) => message::settings::update(self, *msg),
            Message::ProjectWorktrees(event) => message::project_worktrees::update(self, *event),
            Message::TaskSettingsProjectSelected(path) => {
                crate::app::components::system_settings::task_settings::select_project(self, path)
            }
            Message::TaskPropertySettings(event) => {
                crate::app::components::system_settings::task_settings::properties::update(
                    self, *event,
                )
            }
            Message::TaskLabelSettings(event) => {
                crate::app::components::system_settings::task_settings::labels::update(self, *event)
            }

            Message::TaskReleaseSettings(event) => {
                crate::app::components::system_settings::task_settings::releases::update(
                    self, *event,
                )
            }
            Message::TaskModuleSettings(event) => {
                crate::app::components::system_settings::task_settings::modules::update(
                    self, *event,
                )
            }

            #[cfg(not(target_arch = "wasm32"))]
            Message::Terminal(msg)
                if matches!(
                    msg.as_ref(),
                    message::TerminalMessage::ClipboardShortcut(..)
                        | message::TerminalMessage::PasteResolved(..)
                ) && !crate::app::cli_workbench::terminal_panel_visible(self) =>
            {
                Task::none()
            }
            Message::Terminal(msg) => message::terminal::update(self, *msg),
            #[cfg(not(target_arch = "wasm32"))]
            Message::TerminalGroup(group, message) => {
                crate::app::terminal::update_group(self, group, *message)
            }

            Message::Preview(msg) => message::preview::update(self, *msg),
            Message::PreviewIoFinished { project_path, load_tab_id, message } => {
                message::preview::tab::finish_io(
                    self,
                    project_path.as_deref(),
                    load_tab_id.as_deref(),
                    *message,
                )
            }
            Message::PreviewAutoSaveDue { project_path, tab_id, revision } => {
                message::preview::tab::auto_save_due(
                    self,
                    project_path.as_deref(),
                    *tab_id,
                    revision,
                )
            }
            Message::PreviewEditorUnfocused { project_path, tab_id } => {
                message::preview::tab::editor_unfocused(self, project_path.as_deref(), *tab_id)
            }

            Message::Editor(msg) if matches!(msg.as_ref(), message::EditorMessage::OpenSearch) => {
                #[cfg(not(target_arch = "wasm32"))]
                let preview = crate::app::shiju_apps::preview::open_find(self);
                #[cfg(target_arch = "wasm32")]
                let preview = None;
                preview
                    .or_else(|| crate::app::session_actions::find::shortcut(self))
                    .unwrap_or_else(|| {
                        message::editor::update(self, message::EditorMessage::OpenSearch)
                    })
            }
            Message::Editor(msg) => message::editor::update(self, *msg),

            Message::Knowledge(msg) => message::knowledge_tool::update(self, *msg),

            Message::WorkflowTool(msg) => crate::apps::workflow::update(self, *msg),

            Message::WorkflowManager(msg) => {
                crate::app::views::workflow_manager::update_app(self, *msg)
            }

            Message::Notification(msg) => message::notification::update(self, *msg),

            Message::TaskBoard(msg) => message::task_board::update(self, *msg),
            #[cfg(not(target_arch = "wasm32"))]
            Message::TaskQuickActions(msg) => message::task_quick_actions::update(self, *msg),

            #[cfg(not(target_arch = "wasm32"))]
            Message::PreviewLspTick => message::preview::tick_lsp(self),

            Message::CopyShortcut => route_clipboard_shortcut(self, ClipboardShortcutKind::Copy),
            Message::CutShortcut => route_clipboard_shortcut(self, ClipboardShortcutKind::Cut),
            Message::PasteShortcut => route_clipboard_shortcut(self, ClipboardShortcutKind::Paste),
            Message::ClipboardShortcutRouted { kind, input_focused } => match (kind, input_focused)
            {
                (ClipboardShortcutKind::Copy, true) => {
                    self.update(Message::Chat(Box::new(message::ChatMessage::CopyInputSelection)))
                }
                (ClipboardShortcutKind::Cut, true) => {
                    self.update(Message::Chat(Box::new(message::ChatMessage::CutInputSelection)))
                }
                (ClipboardShortcutKind::Paste, true) => {
                    self.update(Message::Chat(Box::new(message::ChatMessage::PasteIntoInput)))
                }
                #[cfg(not(target_arch = "wasm32"))]
                (kind, false) if self.navigation_tabs.screen == Screen::GitWorkbench => {
                    crate::app::git_workbench::clipboard_shortcut(self, kind)
                }
                (ClipboardShortcutKind::Copy, false) => copy_shortcut_without_input(self),
                (ClipboardShortcutKind::Cut, false) => {
                    message::editor::update(self, message::EditorMessage::Cut)
                }
                (ClipboardShortcutKind::Paste, false) => task_board_paste_shortcut(self)
                    .unwrap_or_else(|| {
                        message::editor::update(self, message::EditorMessage::Paste)
                    }),
            },

            Message::SampleScreenColor(action) => {
                crate::app::components::color_picker::sample_screen_color(move |hex| action.apply(hex))
            }
            Message::CopyCode(s) => copy_code(self, s),
            Message::ChatMarkdownSelectionChanged { session_id, message_idx, text_idx, text } => {
                desktop_chat_view::chat_ui::update_markdown_selection(
                    &mut self.chat_interaction.chat_markdown_selection,
                    self.session_state.active_session_id.as_deref(),
                    *session_id,
                    message_idx,
                    text_idx,
                    text.map(|value| *value),
                );
                Task::none()
            }

            Message::CopyChatMessage { session_id, message_idx } => {
                copy_chat_message(self, session_id, message_idx)
            }

            Message::CopyFile(path) => {
                #[cfg(not(target_arch = "wasm32"))]
                {
                    Task::perform(
                        async move {
                            tokio::task::spawn_blocking(move || {
                                std::fs::read_to_string(path).map_err(|_| ())
                            })
                            .await
                            .unwrap_or(Err(()))
                        },
                        Message::CopyFileLoaded,
                    )
                }
                #[cfg(target_arch = "wasm32")]
                match std::fs::read_to_string(path) {
                    Ok(content) => copy_code(self, content),
                    Err(_) => self.show_localized_toast(
                        crate::app::state::ToastKind::Error,
                        "读取文件失败，未修改剪贴板",
                        vec![],
                    ),
                }
            }

            Message::CopyFileLoaded(result) => match result {
                Ok(content) => copy_code(self, content),
                Err(()) => self.show_localized_toast(
                    crate::app::state::ToastKind::Error,
                    "读取文件失败，未修改剪贴板",
                    vec![],
                ),
            },

            Message::ClipboardCopyFinished { hash, result } => {
                if result.is_err() {
                    self.clipboard_state.clear(hash);
                    self.show_localized_toast(
                        crate::app::state::ToastKind::Error,
                        "复制失败：系统剪贴板不可用或访问被拒绝",
                        vec![],
                    )
                } else {
                    Task::none()
                }
            }

            Message::CopyDone => Task::none(),

            Message::CopyFeedbackExpired(hash) => {
                let copy_is_recent = self
                    .clipboard_state
                    .last_copy_time
                    .and_then(|copied_at| copied_at.elapsed().ok())
                    .is_some_and(|elapsed| elapsed < COPY_FEEDBACK_DURATION);
                if !copy_is_recent {
                    self.clipboard_state.clear(hash);
                }
                Task::none()
            }

            Message::CloseError => {
                self.input_feedback.error_message = None;
                Task::none()
            }

            Message::FrostedWallpaperReady { key, handle } => {
                if self.appearance.set_frosted_wallpaper_ready(*key, *handle) {
                    self.main_windows.request_all_redraws();
                }
                Task::none()
            }

            Message::AmbientGlowTick => {
                if self.should_animate_ambient_glow() {
                    self.ambient_glow_phase = (self.ambient_glow_phase
                        + super::app_subscription::AMBIENT_GLOW_PHASE_STEP)
                        .rem_euclid(1.0);
                    self.request_window_redraw();
                } else {
                    self.ambient_glow_phase = 0.0;
                }
                Task::none()
            }

            Message::None => Task::none(),

            Message::Batch(messages) => {
                let tasks: Vec<Task<Message>> =
                    messages.into_iter().map(|msg| self.update(msg)).collect();
                Task::batch(tasks)
            }

            Message::ForWindow(window, inner) => return self.update_for_window(window, *inner),
            message @ (Message::ForTaskBoard(..) | Message::ForPane(..)) => {
                return self.update(message);
            }

            #[cfg(target_os = "macos")]
            Message::NativeMenu(action) => {
                match crate::app::native_menu::resolve_native_menu_action(self, action) {
                    Some(resolved) => self.update(resolved),
                    None => Task::none(),
                }
            }
        };

        let task = if let Some(wake) = wake { Task::batch([task, wake]) } else { task };
        if self.main_windows.is_background_update() {
            return task;
        }
        #[cfg(not(target_arch = "wasm32"))]
        if idle_poll
            && !self.main_windows.has_redraw_requests()
            && task.units() == 0
            && !refresh_pins
        {
            return task;
        }

        if project_management_was_visible && self.navigation_tabs.screen != Screen::Projects {
            message::project_worktrees::deactivate(self);
        }

        #[cfg(not(target_arch = "wasm32"))]
        crate::app::project_switcher::close_if_hidden(self);

        #[cfg(target_os = "macos")]
        if !idle_poll || self.main_windows.has_redraw_requests() {
            crate::app::native_menu::install_or_sync(crate::app::native_menu::snapshot(self));
        }

        message::agent_apps_diagnostics::model::invalidate(self);
        #[cfg(not(target_arch = "wasm32"))]
        message::voice::invalidate(self);
        crate::app::subagents::invalidate_tool_detail(self);
        crate::app::components::system_settings_mcp::reconcile(self);
        let cron_history = message::settings::cron_history::reconcile(self);
        let leave = crate::app::message::app_providers::leave::resume(self);
        let usage_is_visible = crate::app::views::usage::center::is_visible(self);
        let usage_activity = if usage_was_visible && !usage_is_visible {
            crate::app::views::usage::center::update(
                self,
                crate::app::views::usage::center::Event::ActivityChanged,
            )
        } else {
            Task::none()
        };
        let model_catalog = if matches!(
            self.navigation_tabs.screen,
            Screen::Home | Screen::Project | Screen::Usage
        ) && self.model_settings.catalog_directory
            != message::settings::model_catalog_directory(self)
        {
            message::settings::models_refresh_task(self)
        } else {
            Task::none()
        };
        let companion = self.refresh_task_pet_window();
        let task =
            Task::batch([task, cron_history, leave, usage_activity, model_catalog, companion]);
        if refresh_pins { Task::batch([task, self.refresh_session_pins_task()]) } else { task }
    }
}
#[cfg(test)]
#[path = "app_update_tests.rs"]
mod app_update_tests;

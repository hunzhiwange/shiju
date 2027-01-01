use std::collections::HashSet;
#[cfg(test)]
use std::sync::Arc;

use super::AgentChildSession;
use crate::app::message::{ChatMessage, ProjectMessage, ViewMessage};
use crate::app::{App, Message};
use iced::Task;

pub(crate) type SessionUiProjection = desktop_session::session::ui_projection::SessionUiProjection<
    AgentChildSession,
    crate::app::views::project::WorkSidebarModel,
>;
use desktop_session::session::ui_projection::{load_pins, write_pin};

fn preserves_projection(message: &Message) -> bool {
    use crate::app::message::{GeneralSettingsMessage, SettingsMessage};
    match message {
        Message::Settings(settings) => match settings.as_ref() {
            #[cfg(any(unix, windows))]
            SettingsMessage::General(GeneralSettingsMessage::InstanceTick) => true,
            SettingsMessage::General(GeneralSettingsMessage::TrayTick) => true,
            _ => false,
        },
        #[cfg(not(target_arch = "wasm32"))]
        Message::Voice(event) => {
            matches!(event.as_ref(), crate::app::message::voice::Event::HotkeyTick)
        }
        Message::Terminal(msg) => match msg.as_ref() {
            #[cfg(not(target_arch = "wasm32"))]
            crate::app::message::TerminalMessage::CheckpointWorkspace
            | crate::app::message::TerminalMessage::PtyEvent(..) => true,
            crate::app::message::TerminalMessage::Event(_) => true,
            _ => false,
        },
        #[cfg(not(target_arch = "wasm32"))]
        Message::GitWorkbench(_)
        | Message::ShijuAppPreview(_)
        | Message::EmbeddedWebviewMainWindowUnavailable(_)
        | Message::PreviewLspTick => true,
        Message::GatewayHealthTick
        | Message::None
        | Message::AmbientGlowTick
        | Message::FrostedWallpaperReady { .. }
        | Message::CopyDone
        | Message::Batch(_)
        | Message::ProjectOrdering(_)
        | Message::SessionPinsLoaded(..)
        | Message::SessionDetailsHovered { .. }
        | Message::SessionDetailsLoaded(..)
        | Message::Preview(_)
        | Message::Editor(_)
        | Message::ChatMarkdownSelectionChanged { .. } => true,
        Message::Chat(event) => {
            crate::app::message::chat::input::is_composer_event(event)
                || matches!(
                    event.as_ref(),
                    ChatMessage::SubmitTick
                        | ChatMessage::SessionSaveAck
                        | ChatMessage::QuestionPollTick
                        | ChatMessage::PermissionPollTick
                        | ChatMessage::TodoPollTick
                        | ChatMessage::LoadInputPanelTodos
                        | ChatMessage::QuestionListLoaded(_)
                        | ChatMessage::PermissionListLoaded(_)
                        | ChatMessage::InputPanelTodosLoaded(..)
                        | ChatMessage::AgentStreamDelta(..)
                        | ChatMessage::AgentStreamDeltaFlush(_)
                        | ChatMessage::AgentStreamSessionSaveFlush(_)
                        | ChatMessage::AgentStreamSessionDeltaSaved { .. }
                        | ChatMessage::ScrollChanged { .. }
                        | ChatMessage::VisibleMessageMeasurements(_)
                        | ChatMessage::ScrollToBottom
                        | ChatMessage::TodoAnimTick
                        | ChatMessage::ThinkHover(..)
                        | ChatMessage::ThinkHoverLeave
                        | ChatMessage::ToolHover(..)
                        | ChatMessage::ToolHoverLeave
                        | ChatMessage::ToolFileHover(_)
                        | ChatMessage::ToolFileHoverLeave
                        | ChatMessage::FullscreenOverlayEntered
                        | ChatMessage::FullscreenOverlayExited
                        | ChatMessage::InputAreaDragHoverChanged(_)
                        | ChatMessage::FileReferenceHoverChanged(_)
                        | ChatMessage::InputChanged(_)
                        | ChatMessage::Mention(_)
                        | ChatMessage::InputEditorAction(_)
                        | ChatMessage::FileSearchInputChanged(_)
                        | ChatMessage::FileSearchRefreshDue
                        | ChatMessage::FileSearchNavigateUp
                        | ChatMessage::FileSearchNavigateDown
                        | ChatMessage::FileSearchSelectCurrent
                        | ChatMessage::FileSearchSelect(_)
                        | ChatMessage::MessageEditorAction(..)
                        | ChatMessage::SpecialTextEditorAction(..)
                        | ChatMessage::ToolTextEditorAction(..)
                        | ChatMessage::MarkdownBlockEditorAction(..)
                        | ChatMessage::ThinkEditorAction(..)
                )
        }
        Message::View(view) => match view.as_ref() {
            ViewMessage::SessionAction(action) => {
                use desktop_workspace::views::project::components::session_actions::Action;
                matches!(
                    action,
                    Action::Check
                        | Action::Query(_)
                        | Action::Next(_)
                        | Action::Earlier
                        | Action::CloseFind
                        | Action::Edit(_)
                )
            }
            ViewMessage::WorkBrowserRuntimeTick
            | ViewMessage::WorkBrowserViewportChanged(_)
            | ViewMessage::DynamicWorkBrowser(..)
            | ViewMessage::PointerMoved(..)
            | ViewMessage::ActivityAnimationTick
            | ViewMessage::Subagents(_)
            | ViewMessage::GlobalCursorLeft
            | ViewMessage::GlobalMouseReleased
            | ViewMessage::WindowResized(..)
            | ViewMessage::WindowMoved(..)
            | ViewMessage::WindowFocused(_)
            | ViewMessage::WindowUnfocused(_)
            | ViewMessage::FullscreenLayoutSettled
            | ViewMessage::TabHovered(_)
            | ViewMessage::WorkSidebarProjectNavHovered(_)
            | ViewMessage::WorkSidebarFilterToggled
            | ViewMessage::WorkSidebarFilterClosed
            | ViewMessage::WorkSidebarMoreOpened
            | ViewMessage::WorkSidebarMoreClosed
            | ViewMessage::CustomSectionMenuToggled(_)
            | ViewMessage::CustomSectionMenuClosed
            | ViewMessage::CustomSectionDrag {
                event:
                    desktop_workspace::project_order::view::DragEvent::Start(_)
                    | desktop_workspace::project_order::view::DragEvent::Hover(_)
                    | desktop_workspace::project_order::view::DragEvent::Leave(_)
                    | desktop_workspace::project_order::view::DragEvent::Cancel,
                ..
            }
            | ViewMessage::CustomSectionFinishDrag(
                desktop_workspace::project_order::view::DragEvent::Cancel,
            )
            | ViewMessage::OpenCreateCustomSectionModal(_)
            | ViewMessage::OpenRenameCustomSectionModal(_)
            | ViewMessage::ArchiveCustomSectionChats { .. }
            | ViewMessage::CustomSectionModalNameChanged(_)
            | ViewMessage::CustomSectionModalCancelled
            | ViewMessage::OpenCreateProjectModal
            | ViewMessage::CreateProjectNameChanged(_)
            | ViewMessage::CreateProjectParentChanged(_)
            | ViewMessage::CreateProjectBrowseParent
            | ViewMessage::CreateProjectParentPicked(_)
            | ViewMessage::CreateProjectInitGitToggled(_)
            | ViewMessage::CreateProjectCancelled => true,
            _ => false,
        },
        Message::Project(project) => {
            matches!(project.as_ref(), ProjectMessage::SessionUiPrepared { .. })
        }
        #[cfg(not(target_arch = "wasm32"))]
        Message::WorkbenchProjects(event) => matches!(
            event.as_ref(),
            crate::app::workbench_projects::Event::SearchOpened(_)
                | crate::app::workbench_projects::Event::SearchChanged(..)
                | crate::app::workbench_projects::Event::SearchClosed(_)
        ),
        _ => false,
    }
}

impl App {
    pub(crate) fn set_session_pin(
        &mut self,
        project_id: String,
        id: String,
        pinned: bool,
    ) -> Task<Message> {
        let key = (project_id, id);
        if !self.session_ui_projection.begin_pin(key.clone()) {
            return Task::none();
        }
        let (project_id, id) = key.clone();
        Task::perform(
            async move {
                crate::app::message::spawn_blocking_opt(move || {
                    Some(write_pin(&project_id, &id, pinned))
                })
                .await
                .unwrap_or_else(|| Err("pin write task failed".to_owned()))
            },
            move |result| {
                Message::Project(Box::new(ProjectMessage::SessionPinSaved(key.clone(), result)))
            },
        )
    }

    pub(crate) fn apply_session_pin(
        &mut self,
        key: (String, String),
        result: Result<bool, String>,
    ) -> Task<Message> {
        self.session_ui_projection.pending_pins.remove(&key);
        match result {
            Ok(pinned) => {
                self.session_ui_projection.apply_pin(key, pinned);
                self.main_windows.bump_shared_projection_revision();
                self.refresh_session_pins_task()
            }
            Err(error) => self.show_localized_toast(
                crate::app::state::ToastKind::Error,
                "保存会话置顶状态失败：%s",
                vec![error.into()],
            ),
        }
    }

    pub(crate) fn prepare_session_ui_projection(&mut self, message: &Message) -> bool {
        use desktop_session::session::ui_projection::ProjectionChange;
        let change = if preserves_projection(message) {
            ProjectionChange::Preserve
        } else if matches!(
            message,
            Message::Chat(chat)
                if matches!(
                    chat.as_ref(),
                    ChatMessage::AgentToolLifecycle(..)
                        | ChatMessage::AgentWorkflowNodeUpdate(..)
                        | ChatMessage::AgentTodoContinuation(..)
                        | ChatMessage::AgentCollaboration(..)
                        | ChatMessage::AgentKnowledge(..)
                        | ChatMessage::KnowledgeDisplay(_)
                        | ChatMessage::AgentCompactionStatus(..)
                        | ChatMessage::AgentContextLoaded(..)
                )
        ) {
            ProjectionChange::Agent
        } else {
            ProjectionChange::All
        };
        if change == ProjectionChange::All {
            self.main_windows.bump_shared_projection_revision();
        }
        if self.session_ui_projection.prepare(change) {
            match message {
                Message::Chat(event) => {
                    tracing::debug!(target: "vw_desktop::session_ui", family = "chat", event = ?std::mem::discriminant(event.as_ref()), "sidebar invalidated")
                }
                Message::View(event) => {
                    tracing::debug!(target: "vw_desktop::session_ui", family = "view", event = ?std::mem::discriminant(event.as_ref()), "sidebar invalidated")
                }
                Message::Project(event) => {
                    tracing::debug!(target: "vw_desktop::session_ui", family = "project", event = ?std::mem::discriminant(event.as_ref()), "sidebar invalidated")
                }
                _ => {
                    tracing::debug!(target: "vw_desktop::session_ui", family = "app", event = ?std::mem::discriminant(message), "sidebar invalidated")
                }
            }
        }
        match message {
            Message::Project(project) => matches!(
                project.as_ref(),
                ProjectMessage::SessionsLoaded(_)
                    | ProjectMessage::SessionBootstrapLoaded { .. }
                    | ProjectMessage::ProjectSessionsLoaded(..)
                    | ProjectMessage::RecentProjectsLoaded(_)
            ),
            Message::GatewayHealthTick => true,
            Message::Chat(chat) => matches!(
                chat.as_ref(),
                ChatMessage::AgentPostToolRound(..) | ChatMessage::AgentStreamDone(..)
            ),
            _ => false,
        }
    }

    pub(crate) fn refresh_session_pins_task(&mut self) -> Task<Message> {
        let generation = self.session_ui_projection.begin_pins_refresh();
        let projects: HashSet<String> = self
            .session_state
            .sessions
            .iter()
            .chain(self.workspace_state.project_sessions.values().flatten())
            .map(|session| session.project_id.clone())
            .collect();
        Task::perform(
            async move {
                crate::app::message::spawn_blocking_opt(move || Some(load_pins(projects)))
                    .await
                    .unwrap_or_else(|| Err("读取置顶会话任务失败".to_string()))
            },
            move |result| Message::SessionPinsLoaded(generation, result.map(Box::new)),
        )
    }

    pub(crate) fn apply_session_pins(
        &mut self,
        generation: u64,
        result: Result<HashSet<(String, String)>, String>,
    ) {
        let changed = generation == self.session_ui_projection.pins_generation
            && result.as_ref().is_ok_and(|pins| *pins != self.session_ui_projection.pinned);
        self.session_ui_projection.apply_pins(generation, result);
        if changed {
            self.main_windows.bump_shared_projection_revision();
        }
    }
}

#[cfg(test)]
#[path = "ui_projection_tests.rs"]
mod tests;

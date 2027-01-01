use super::events::ChatMessage;
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Route {
    AcpOptions,
    Input,
    Trajectory,
    Stream,
    Context,
    Session,
}
impl<M, P, V, D, T, G, Media> ChatMessage<M, P, V, D, T, G, Media> {
    pub fn route(&self) -> Route {
        match self {
            ChatMessage::AcpModelInputDraftChanged(_)
            | ChatMessage::AcpNative(_)
            | ChatMessage::AcpNativeSearch(_)
            | ChatMessage::AcpNativeLoaded(_)
            | ChatMessage::AcpSourceRefresh
            | ChatMessage::AcpSourceLoaded { .. }
            | ChatMessage::AcpModelSourceSaved { .. }
            | ChatMessage::AcpOptionsOpen
            | ChatMessage::AcpOptionsClose
            | ChatMessage::AcpOptionSelected(_)
            | ChatMessage::AcpSessionRead { .. }
            | ChatMessage::AcpOptionsLoaded { .. } => Route::AcpOptions,
            #[cfg(not(target_arch = "wasm32"))]
            ChatMessage::SelectComputerControl
            | ChatMessage::SelectMemoCreate
            | ChatMessage::SelectStickyCreate
            | ChatMessage::CreateTaskPlan
            | ChatMessage::RunTaskPlan
            | ChatMessage::GitCommitChinese
            | ChatMessage::GitCommitEnglish => Route::Input,
            ChatMessage::InputChanged(_)
            | ChatMessage::ShortcutSearchChanged(_)
            | ChatMessage::QuickMessageSelected(_)
            | ChatMessage::QuickMessageGroupChanged(_)
            | ChatMessage::EmployeeCommandMenuChanged(_)
            | ChatMessage::EmployeeCommandSelected { .. }
            | ChatMessage::RecommendedPromptMenuChanged(_)
            | ChatMessage::ToggleShijuSkillMenu
            | ChatMessage::SelectShijuSkill(_)
            | ChatMessage::Mention(_)
            | ChatMessage::InputEditorAction(_)
            | ChatMessage::Media(_)
            | ChatMessage::MediaShortcutMenuChanged(_)
            | ChatMessage::WorkbenchTaskSchedulerPageChanged(_)
            | ChatMessage::WorkbenchTaskAgentsLoaded(_, _)
            | ChatMessage::WorkbenchTaskNative(_)
            | ChatMessage::WorkbenchTaskModelSelected(_)
            | ChatMessage::WorkbenchTaskTuiSelected(_)
            | ChatMessage::MediaPromptSelected(_)
            | ChatMessage::SelectVideoEditorSkill
            | ChatMessage::SelectKnowledgeBaseSkill
            | ChatMessage::SelectAppDevelopmentSkill
            | ChatMessage::SelectAppManagementSkill
            | ChatMessage::SelectSkillDevelopmentSkill
            | ChatMessage::SelectSkillManagementSkill
            | ChatMessage::OpenInputContextMenu { .. }
            | ChatMessage::CloseInputContextMenu
            | ChatMessage::CopyInputSelection
            | ChatMessage::CutInputSelection
            | ChatMessage::PasteIntoInput
            | ChatMessage::ClipboardPasteResolved(_)
            | ChatMessage::SelectAllInput
            | ChatMessage::MessageEditorAction(_, _)
            | ChatMessage::SpecialTextEditorAction(_, _, _)
            | ChatMessage::ToolTextEditorAction(_, _, _, _)
            | ChatMessage::MarkdownBlockEditorAction(_, _, _, _)
            | ChatMessage::ThinkEditorAction(_, _, _)
            | ChatMessage::ToggleUserMessage(_)
            | ChatMessage::ToggleThreads(_)
            | ChatMessage::ToggleThink(_, _, _)
            | ChatMessage::ThinkHover(_, _)
            | ChatMessage::ThinkHoverLeave
            | ChatMessage::ToggleToolFile(_, _, _)
            | ChatMessage::ToggleTool(_, _)
            | ChatMessage::ToolFileHover(_)
            | ChatMessage::ToolFileHoverLeave
            | ChatMessage::ToolHover(_, _)
            | ChatMessage::ToolHoverLeave
            | ChatMessage::ToggleExploreSummary(_, _)
            | ChatMessage::ToggleTodoPanel
            | ChatMessage::TodoAnimTick
            | ChatMessage::ScrollChanged { .. }
            | ChatMessage::VisibleMessageMeasurements(_)
            | ChatMessage::ScrollToBottom
            | ChatMessage::FollowupScrollToBottom { .. }
            | ChatMessage::LocateChatMessage(_)
            | ChatMessage::LocateChatMessageIndex(_)
            | ChatMessage::ToggleHalfFullscreen
            | ChatMessage::ToggleFullscreen
            | ChatMessage::FullscreenOverlayEntered
            | ChatMessage::FullscreenOverlayExited
            | ChatMessage::OpenFileMenu(_)
            | ChatMessage::FileMenuAction(_)
            | ChatMessage::FileMenuFinished(..)
            | ChatMessage::OpenMessageContextMenu { .. }
            | ChatMessage::OpenChatMessageContextMenu { .. }
            | ChatMessage::CloseMessageContextMenu
            | ChatMessage::CopyContextMenuText
            | ChatMessage::AppendContextMenuText
            | ChatMessage::AddContextMenuTextToMemos
            | ChatMessage::AddContextMenuTextToStickies
            | ChatMessage::SearchContextMenuWithBaidu
            | ChatMessage::SearchContextMenuWithGoogle
            | ChatMessage::SearchContextMenuWithBing
            | ChatMessage::FileSearchInputChanged(_)
            | ChatMessage::FileSearchRefreshDue
            | ChatMessage::FileSearchSelect(_)
            | ChatMessage::FileSearchNavigateUp
            | ChatMessage::FileSearchNavigateDown
            | ChatMessage::FileSearchSelectCurrent
            | ChatMessage::SlashPaletteClosed
            | ChatMessage::SlashPaletteNavigateUp
            | ChatMessage::SlashPaletteNavigateDown
            | ChatMessage::SlashPaletteSelectCurrent
            | ChatMessage::SlashPaletteSelect { .. }
            | ChatMessage::SlashPaletteExpandKind(_)
            | ChatMessage::InputAreaDragDrop
            | ChatMessage::InputAreaDragHoverChanged(_)
            | ChatMessage::ToolFilesFilterChanged(_)
            | ChatMessage::OpenToolDetail(_, _, _)
            | ChatMessage::CopyToolDetail(_)
            | ChatMessage::ToolDetailCopyFinished(_, _)
            | ChatMessage::ToolDetailCopyExpired(_)
            | ChatMessage::ToolDetailEditorAction(_)
            | ChatMessage::ToolDetailUndo
            | ChatMessage::ToolDetailRedo
            | ChatMessage::ToolDetailOpenContextMenu { .. }
            | ChatMessage::ToolDetailCloseContextMenu
            | ChatMessage::ToolDetailContextMenuCopy
            | ChatMessage::ToolDetailContextMenuCut
            | ChatMessage::ToolDetailContextMenuPaste
            | ChatMessage::ToolDetailContextMenuDelete
            | ChatMessage::ToolDetailEditorWheelScrolled { .. }
            | ChatMessage::ToolDetailScrollbarChanged { .. }
            | ChatMessage::CloseToolDetail
            | ChatMessage::RemoveFileReference(_)
            | ChatMessage::FileReferenceHoverChanged(_)
            | ChatMessage::TaskModeToggled(_)
            | ChatMessage::WorkflowModeToggled(_)
            | ChatMessage::GoalModeToggled(_)
            | ChatMessage::TaskModePriorityChanged(_)
            | ChatMessage::TaskModeExecutorChanged(_)
            | ChatMessage::TaskModeReasoningEffortChanged(_)
            | ChatMessage::TaskModeModelChanged(_)
            | ChatMessage::OpenForkSessionDialog(_)
            | ChatMessage::CloseForkSessionDialog
            | ChatMessage::ToggleResetMenu(_)
            | ChatMessage::CloseResetMenu
            | ChatMessage::SetTodoPanelPlacement(_)
            | ChatMessage::StopPlanRun(_)
            | ChatMessage::StopPlanRunFinished { .. } => Route::Input,

            ChatMessage::ChatPanelModeSelected(_)
            | ChatMessage::TrajectorySearchChanged(_)
            | ChatMessage::TrajectoryDurationToggled
            | ChatMessage::TrajectoryTurnsToggled
            | ChatMessage::TrajectoryCallsToggled
            | ChatMessage::TrajectoryTurnToggled(_)
            | ChatMessage::TrajectoryToolStepToggled(_)
            | ChatMessage::TrajectoryRecordSelected(_)
            | ChatMessage::TrajectoryDetailsTabSelected(_)
            | ChatMessage::TrajectoryDetailsClosed
            | ChatMessage::TrajectoryDetailsEditorAction(_, _)
            | ChatMessage::TrajectoryDetailsContextMenuOpened { .. }
            | ChatMessage::TrajectoryDetailsContextMenuClosed
            | ChatMessage::TrajectoryDetailsContextMenuCopy
            | ChatMessage::TrajectoryDetailsJsonToggled(_)
            | ChatMessage::TrajectoryDetailsJsonCopied(_)
            | ChatMessage::TrajectoryRawRetry { .. }
            | ChatMessage::TrajectoryRawLoaded { .. }
            | ChatMessage::TrajectorySnapshotLoaded { .. } => Route::Trajectory,

            ChatMessage::AgentStreamDelta(_, _)
            | ChatMessage::AgentToolLifecycle(_, _)
            | ChatMessage::McpAppPanelTick
            | ChatMessage::AgentTodoContinuation(_)
            | ChatMessage::AgentCollaboration(..)
            | ChatMessage::AgentKnowledge(..)
            | ChatMessage::KnowledgeDisplay(_)
            | ChatMessage::AgentCompactionStatus(_, _)
            | ChatMessage::AgentModelRecovery(_, _)
            | ChatMessage::VisibleTaskSessionLoaded(_)
            | ChatMessage::AgentStreamDeltaFlush(_)
            | ChatMessage::AgentStreamSessionSaveFlush(_)
            | ChatMessage::AgentStreamSessionDeltaSaved { .. }
            | ChatMessage::AgentContextLoaded(_, _)
            | ChatMessage::AgentWorkflowNodeUpdate(_, _)
            | ChatMessage::PlanRunSessionStarted { .. }
            | ChatMessage::PlanRunSessionDelta { .. }
            | ChatMessage::PlanRunSessionWaiting(_)
            | ChatMessage::PlanRunSessionFinished(_)
            | ChatMessage::PlanRunSessionCancelled(_)
            | ChatMessage::AgentStepStart(_, _, _, _, _)
            | ChatMessage::AgentStepFinish(_, _, _, _, _, _, _)
            | ChatMessage::AgentStepCostLoaded(_, _, _, _, _)
            | ChatMessage::AgentPostToolRound(_, _, _)
            | ChatMessage::AgentChangesUpdated(..)
            | ChatMessage::AgentChangesReconnected(..)
            | ChatMessage::ChangeCard(_)
            | ChatMessage::SessionChangesLoaded(_)
            | ChatMessage::AgentSessionDiffSummary(_, _, _)
            | ChatMessage::SessionSummaryReloaded(_)
            | ChatMessage::SessionSaveAck
            | ChatMessage::SessionSaveFailed(_)
            | ChatMessage::AgentStreamDone(_, _, _, _)
            | ChatMessage::AgentStreamCancelled(..)
            | ChatMessage::AgentStreamStopFinished(_, _)
            | ChatMessage::AgentStreamError(_, _)
            | ChatMessage::AgentStreamTurnFailed { .. }
            | ChatMessage::DraftResponseReloaded { .. }
            | ChatMessage::DraftPublicationRefreshed { .. }
            | ChatMessage::DraftReplayChecked { .. }
            | ChatMessage::PublishedSessionTitleLoaded(_)
            | ChatMessage::QuestionPollTick
            | ChatMessage::PermissionPollTick
            | ChatMessage::LoadInputPanelTodos
            | ChatMessage::TodoPollTick
            | ChatMessage::QuestionListLoaded(_)
            | ChatMessage::PermissionListLoaded(_)
            | ChatMessage::InputPanelTodosLoaded(_, _)
            | ChatMessage::QuestionOptionToggled(_, _)
            | ChatMessage::QuestionCustomChanged(_, _)
            | ChatMessage::QuestionSubmit
            | ChatMessage::QuestionReject
            | ChatMessage::QuestionReplySubmitted(_)
            | ChatMessage::QuestionRejected(_)
            | ChatMessage::PermissionApproveOnce
            | ChatMessage::PermissionApproveAlways
            | ChatMessage::PermissionApproveAllAlways
            | ChatMessage::PermissionReject
            | ChatMessage::PermissionSelectRequest(_)
            | ChatMessage::ToggleFullAccessPermission
            | ChatMessage::SessionFullAccessLoaded { .. }
            | ChatMessage::SessionFullAccessSaved { .. }
            | ChatMessage::PermissionReplySubmitted(_) => Route::Stream,

            ChatMessage::InsertPosition(_, _, _)
            | ChatMessage::InsertActiveMatch
            | ChatMessage::InsertSelectionRange
            | ChatMessage::InsertSelectionPositions
            | ChatMessage::InsertSelected
            | ChatMessage::AppendText(_) => Route::Context,

            ChatMessage::SendPressed
            | ChatMessage::CollaborationChecked { .. }
            | ChatMessage::NewSessionProjectResolved { .. }
            | ChatMessage::SendToSession { .. }
            | ChatMessage::SessionSendHistoryLoaded { .. }
            | ChatMessage::CompactSessionRequested { .. }
            | ChatMessage::CompactSessionConfirmationResolved { .. }
            | ChatMessage::CompactSessionFinished { .. }
            | ChatMessage::GenerateGitCommitMessage { .. }
            | ChatMessage::CancelPressed
            | ChatMessage::AcpModelSourceSelected(_)
            | ChatMessage::ReasoningEffortSelected(_)
            | ChatMessage::AgentInstallationStatusesLoaded(_)
            | ChatMessage::AgentRecommendedPromptSelected(_)
            | ChatMessage::ComposerSceneSelected(_)
            | ChatMessage::ComposerCategoryMenuChanged(_)
            | ChatMessage::ComposerCategorySelected(..)
            | ChatMessage::ComposerPromptSelected(..)
            | ChatMessage::AgentInstallationChecked { .. }
            | ChatMessage::SessionAgentSelected(_)
            | ChatMessage::AcpHistoryModeSelected(_)
            | ChatMessage::AcpHistoryRecentCountChanged(_)
            | ChatMessage::ModelSelected(_)
            | ChatMessage::ModelInputChanged(_)
            | ChatMessage::SessionToolBucketToggled(_)
            | ChatMessage::SessionToolSelectorTabSelected(_)
            | ChatMessage::SessionMcpToolsLoaded(_, _)
            | ChatMessage::OpenSessionToolSelectorTab(_)
            | ChatMessage::SessionToolSelectorSearchChanged(_)
            | ChatMessage::SessionToolSelectorSkillDirectoryScopeChanged(_)
            | ChatMessage::SessionToolGroupCollapsedToggled(_)
            | ChatMessage::SessionToolGroupToolsToggled(_)
            | ChatMessage::SessionToolSelectorSelectAll
            | ChatMessage::SessionToolSelectorInvert
            | ChatMessage::SessionToolToggled(_)
            | ChatMessage::SessionManualToolSelected(_)
            | ChatMessage::SessionSkillSelected(_)
            | ChatMessage::SessionManualContextRemoved(_)
            | ChatMessage::SessionManualContextCleared
            | ChatMessage::SessionKnowledge(_)
            | ChatMessage::SessionToolSelectorReset
            | ChatMessage::QueueRemove(_)
            | ChatMessage::QueueEdit(_)
            | ChatMessage::QueueGuide(_)
            | ChatMessage::QueueUp(_)
            | ChatMessage::QueueDown(_)
            | ChatMessage::QueueCopy(_)
            | ChatMessage::SubmitTick
            | ChatMessage::ForkSessionAt { .. }
            | ChatMessage::ResetMessageIdsRecovered { .. }
            | ChatMessage::ForkSessionFinished { .. }
            | ChatMessage::ResetSessionToMessage { .. }
            | ChatMessage::ResetSessionFinished { .. } => Route::Session,
        }
    }
}

impl<M, P, V, D, T, G, Media> ChatMessage<M, P, V, D, T, G, Media> {
    pub fn tracks_stream_thinking(&self) -> bool {
        matches!(
            self,
            ChatMessage::AgentStreamDelta(_, _)
                | ChatMessage::AgentToolLifecycle(_, _)
                | ChatMessage::McpAppPanelTick
                | ChatMessage::AgentTodoContinuation(_)
                | ChatMessage::AgentCompactionStatus(_, _)
                | ChatMessage::AgentModelRecovery(_, _)
                | ChatMessage::VisibleTaskSessionLoaded(_)
                | ChatMessage::AgentStreamDeltaFlush(_)
        )
    }
}

use desktop_chat_tools::tools::detail_input::CopyKind;
use iced::widget::text_editor;
use super::fork::ForkSessionAnchor;
use super::input::clipboard::ClipboardPastePayload;
use super::input::popovers::{ComposerScene, WorkbenchTaskAgent, WorkbenchTaskSchedulerPage};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ForkSessionTarget {
    Local,
    NewWorktree,
}

#[derive(Debug, Clone)]
pub struct ForkSessionLoaded<PreparedOpen> {
    pub info: session_info::Info,
    pub project_path: String,
    pub prepared: PreparedOpen,
}

#[derive(Debug, Clone)]
pub enum ChatMessage<Measurement, PreparedOpen, PanelMode, DetailsTab, TodoPlacement, GitAction, Media = ()> {
    Mention(super::input::popovers::MentionEvent),
    InputChanged(String),
    Media(Media),
    MediaShortcutMenuChanged(bool),
    #[cfg(not(target_arch = "wasm32"))]
    SelectComputerControl,
    #[cfg(not(target_arch = "wasm32"))]
    SelectMemoCreate,
    #[cfg(not(target_arch = "wasm32"))]
    SelectStickyCreate,
    #[cfg(not(target_arch = "wasm32"))]
    CreateTaskPlan,
    #[cfg(not(target_arch = "wasm32"))]
    RunTaskPlan,
    #[cfg(not(target_arch = "wasm32"))]
    GitCommitChinese,
    #[cfg(not(target_arch = "wasm32"))]
    GitCommitEnglish,
    WorkbenchTaskSchedulerPageChanged(Option<WorkbenchTaskSchedulerPage>),
    WorkbenchTaskAgentsLoaded(iced::widget::Id, Result<Vec<WorkbenchTaskAgent>, ()>),
    WorkbenchTaskNative(super::input::popovers::WorkbenchNativeEvent),
    WorkbenchTaskModelSelected(Option<String>),
    WorkbenchTaskTuiSelected(String),
    MediaPromptSelected(String),
    SelectVideoEditorSkill,
    SelectKnowledgeBaseSkill,
    SelectAppDevelopmentSkill,
    SelectAppManagementSkill,
    SelectSkillDevelopmentSkill,
    SelectSkillManagementSkill,

    SendPressed,
    CollaborationChecked {
        scope: super::input::popovers::MentionRequest,
        draft: session_ui_types::CollaborationDraftSnapshot,
        files: Vec<String>,
        result: Result<(), &'static str>,
    },

    ShortcutSearchChanged(Option<String>),
    QuickMessageSelected(usize),

    QuickMessageGroupChanged(Option<config_ui::QuickMessageGroup>),
    EmployeeCommandMenuChanged(bool),
    EmployeeCommandSelected { input: &'static str, needs_argument: bool },

    ToggleShijuSkillMenu,
    RecommendedPromptMenuChanged(bool),

    SelectShijuSkill(u64),

    CompactSessionRequested {
        session_id: String,
        project_path: String,
    },

    CompactSessionConfirmationResolved {
        session_id: String,
        project_path: String,
        confirmed: bool,
    },

    CompactSessionFinished {
        session_id: String,
        project_path: String,
        result: Result<bool, String>,
    },

    GenerateGitCommitMessage {
        project_path: String,
        action: GitAction,
    },

    SendToSession {
        session_id: String,
        input: String,
    },

    SessionSendHistoryLoaded {
        session_id: String,
        input: String,
        result: Result<Box<session_ui_types::ChatSession>, String>,
    },

    NewSessionProjectResolved {
        project_path: String,
        stream_id: u64,
        pending: Box<super::session::PendingSessionSend>,
        result: Result<String, String>,
    },

    CancelPressed,

    AcpModelSourceSelected(vw_api_acp_model::acp_model_source::AcpModelSource),
    AcpModelSourceSaved {
        session_id: String,
        request_id: u64,
        project_path: Option<String>,
        update: vw_api_acp_model::acp_model_source::AcpModelSourceUpdate,
        result: Result<vw_api_acp_model::acp_session::AcpSessionOptions, String>,
    },
    AcpModelInputDraftChanged(String),
    AcpNative(super::native::NativeAction),
    AcpNativeSearch(String),
    AcpNativeLoaded(super::native::NativeReply),
    AcpSourceRefresh,
    AcpSourceLoaded {
        session_id: String,
        request_id: u64,
        agent: String,
        result: Result<vw_api_acp_model::acp_session::AcpSessionOptions, String>,
    },
    AcpOptionsOpen,
    AcpOptionsClose,
    AcpOptionSelected(vw_api_acp_model::acp_session::AcpSessionSelection),
    AcpSessionRead {
        session_id: String,
        request_id: u64,
        result: Result<vw_api_acp_model::acp_session::AcpSessionOptions, String>,
    },
    AcpOptionsLoaded {
        session_id: String,
        result: Result<vw_api_acp_model::acp_session::AcpSessionOptions, String>,
    },
    ReasoningEffortSelected(Option<vw_api_chat_identity::ReasoningEffortDto>),
    SessionAgentSelected(Option<String>),
    AgentRecommendedPromptSelected(usize),
    ComposerSceneSelected(ComposerScene),
    ComposerCategoryMenuChanged(bool),
    ComposerCategorySelected(ComposerScene, Option<usize>),
    ComposerPromptSelected(ComposerScene, Option<usize>, usize),
    AgentInstallationStatusesLoaded(Result<std::collections::BTreeMap<String, bool>, String>),
    AgentInstallationChecked {
        session_id: Option<String>,
        agent: Option<String>,
        backend: String,
        query: Option<String>,
        result: Result<std::collections::BTreeMap<String, bool>, String>,
    },
    AcpHistoryModeSelected(super::request::AcpHistoryReplayMode),
    AcpHistoryRecentCountChanged(String),
    StopPlanRun(String),
    StopPlanRunFinished {
        task_id: String,
        result: Result<vw_api_task::TaskPlanRunStatusResponse, String>,
    },

    ModelSelected(String),

    ModelInputChanged(String),

    SessionToolBucketToggled(desktop_chat_tools::state::SessionToolBucket),

    SessionToolSelectorTabSelected(desktop_chat_tools::state::SessionToolSelectorTab),

    SessionMcpToolsLoaded(
        std::sync::Arc<gateway_interaction::SessionMcpToolsQuery>,
        Result<Vec<gateway_interaction::SessionMcpTool>, String>,
    ),

    OpenSessionToolSelectorTab(desktop_chat_tools::state::SessionToolSelectorTab),

    SessionToolSelectorSearchChanged(String),

    SessionToolSelectorSkillDirectoryScopeChanged(desktop_settings_skills::types::SkillsDirectoryScope),

    SessionToolGroupCollapsedToggled(desktop_chat_tools::state::SessionToolGroup),

    SessionToolGroupToolsToggled(desktop_chat_tools::state::SessionToolGroup),

    SessionToolSelectorSelectAll,

    SessionToolSelectorInvert,

    SessionToolToggled(String),

    SessionManualToolSelected(String),

    SessionSkillSelected(String),

    SessionManualContextRemoved(desktop_chat_tools::state::ManualContextItem),

    SessionManualContextCleared,

    SessionKnowledge(super::selection::KnowledgeMessage),
    SessionToolSelectorReset,

    TaskModeToggled(bool),

    WorkflowModeToggled(bool),

    GoalModeToggled(bool),

    TaskModePriorityChanged(String),

    TaskModeExecutorChanged(Option<String>),

    TaskModeReasoningEffortChanged(Option<vw_api_chat_identity::ReasoningEffortDto>),

    TaskModeModelChanged(String),


    QueueRemove(usize),

    QueueEdit(usize),

    QueueGuide(usize),

    QueueUp(usize),

    QueueDown(usize),

    QueueCopy(usize),

    SubmitTick,

    AgentStreamDelta(u64, String),

    AgentToolLifecycle(u64, gateway_chat_stream::GatewayChatToolEvent),
    McpAppPanelTick,

    KnowledgeDisplay(crate::knowledge::Action),
    AgentCollaboration(u64, std::sync::Arc<vw_api_session::CollaborationSnapshot>),
    AgentKnowledge(u64, crate::knowledge::Event),
    AgentCompactionStatus(u64, bool),
    AgentTodoContinuation(u64),
    AgentModelRecovery(u64, gateway_chat_stream::GatewayModelRecoveryEvent),

    VisibleTaskSessionLoaded(Result<session_info::Info, String>),

    AgentStreamDeltaFlush(String),

    AgentStreamSessionSaveFlush(String),

    AgentStreamSessionDeltaSaved {
        session_id: String,
        generation: u64,
        revision: u64,
        updated_ms: u64,
        result: Result<(), crate::session_gateway::SessionMessageDeltaSaveError>,
    },

    AgentContextLoaded(u64, Vec<String>),

    AgentWorkflowNodeUpdate(u64, String),

    PlanRunSessionStarted {
        title_feedback: Option<desktop_i18n::input::Feedback>,
        parent_request_id: u64,
        parent_session_id: String,
        session_id: String,
        title: String,
        directory: String,
        query: String,
    },

    PlanRunSessionDelta {
        session_id: String,
        delta: String,
    },

    PlanRunSessionWaiting(String),

    PlanRunSessionFinished(String),

    PlanRunSessionCancelled(String),

    ChatPanelModeSelected(PanelMode),

    TrajectorySearchChanged(String),

    TrajectoryDurationToggled,

    TrajectoryTurnsToggled,

    TrajectoryCallsToggled,

    TrajectoryTurnToggled(u32),

    TrajectoryToolStepToggled(u32),

    TrajectoryRecordSelected(String),

    TrajectoryDetailsTabSelected(DetailsTab),

    TrajectoryDetailsClosed,

    TrajectoryDetailsEditorAction(usize, text_editor::Action),

    TrajectoryDetailsContextMenuOpened {
        index: usize,
        x: f32,
        y: f32,
    },

    TrajectoryDetailsContextMenuClosed,

    TrajectoryDetailsContextMenuCopy,

    TrajectoryDetailsJsonToggled(String),

    TrajectoryDetailsJsonCopied(serde_json::Value),

    TrajectoryRawRetry {
        session_id: String,
        turn_id: String,
        step_index: u32,
        attempt: u8,
    },

    TrajectoryRawLoaded {
        session_id: String,
        turn_id: String,
        step_index: u32,
        attempt: u8,
        result: Result<Option<serde_json::Value>, String>,
    },

    TrajectorySnapshotLoaded {
        session_id: String,
        result: Result<Option<gateway_session::SessionUiLoadResult>, String>,
    },

    AgentStepStart(u64, String, u32, u64, Option<String>),

    AgentStepFinish(u64, String, u32, u64, session_ui_types::TokenUsage, Option<String>, Option<String>),

    AgentStepCostLoaded(u64, String, u32, Option<String>, Option<f64>),

    AgentPostToolRound(u64, String, u32),
    ChangeCard(crate::session_gateway::changes::CardAction),
    SessionChangesLoaded(crate::session_gateway::changes::ChangeReply),
    AgentChangesUpdated(u64, vw_api_session::SessionChangeUpdated),
    AgentChangesReconnected(u64, String),
    AgentSessionDiffSummary(u64, String, session_info::Summary),
    SessionSummaryReloaded(Result<session_info::Info, String>),

    SessionSaveAck,

    SessionSaveFailed(String),

    AgentStreamDone(u64, session_ui_types::TokenUsage, Option<String>, Option<String>),

    AgentStreamCancelled(u64, Option<(String, String)>),
    AgentStreamStopFinished(u64, Result<bool, String>),

    AgentStreamError(u64, String),
    AgentStreamTurnFailed {
        id: u64,
        error: String,
        assistant_id: String,
        user_id: String,
    },

    DraftResponseReloaded {
        id: u64,
        usage: session_ui_types::TokenUsage,
        assistant_message_id: Option<String>,
        parent_message_id: Option<String>,
        publication: Option<Box<super::stream::draft::DraftPublication>>,
    },
    DraftPublicationRefreshed {
        gateway_user_generation: u64,
        session_id: String,
        publication: Box<super::stream::draft::DraftPublication>,
    },

    DraftReplayChecked {
        id: u64,
        error: String,
        recovered: Option<Box<super::stream::draft::RecoveredDraft>>,
    },
    PublishedSessionTitleLoaded(session_info::Info),

    QuestionPollTick,

    PermissionPollTick,

    LoadInputPanelTodos,

    TodoPollTick,

    QuestionListLoaded(Result<Vec<question_types::Request>, String>),

    PermissionListLoaded(Result<Vec<gateway_interaction::PendingPermissionRequestDto>, String>),

    InputPanelTodosLoaded(String, Result<Vec<todo_types::Todo>, String>),

    QuestionReplySubmitted(Result<(), String>),

    QuestionRejected(Result<(), String>),

    PermissionReplySubmitted(Result<(), String>),

    QuestionOptionToggled(usize, String),

    QuestionCustomChanged(usize, String),

    QuestionSubmit,

    QuestionReject,

    PermissionApproveOnce,

    PermissionApproveAlways,

    PermissionApproveAllAlways,

    PermissionReject,

    PermissionSelectRequest(String),

    ToggleFullAccessPermission,
    SessionFullAccessLoaded {
        session_id: String,
        full_access: bool,
    },
    SessionFullAccessSaved {
        session_id: String,
        previous: bool,
        result: Result<bool, String>,
    },

    InputEditorAction(text_editor::Action),

    OpenInputContextMenu {
        x: f32,
        y: f32,
    },

    CloseInputContextMenu,

    CopyInputSelection,

    CutInputSelection,

    PasteIntoInput,

    ClipboardPasteResolved(ClipboardPastePayload),

    SelectAllInput,

    MessageEditorAction(usize, text_editor::Action),

    SpecialTextEditorAction(usize, usize, text_editor::Action),

    ToolTextEditorAction(usize, usize, usize, text_editor::Action),

    MarkdownBlockEditorAction(usize, usize, usize, text_editor::Action),

    ThinkEditorAction(usize, usize, text_editor::Action),

    ToggleThink(usize, usize, bool),

    ToggleUserMessage(usize),
    ToggleThreads(usize),

    ThinkHover(usize, usize),

    ThinkHoverLeave,

    ToggleToolFile(usize, usize, String),
    ToggleTool(usize, usize),

    ToolFileHover(String),

    ToolFileHoverLeave,

    ToolHover(usize, usize),

    ToolHoverLeave,
    ToggleExploreSummary(usize, usize),
    OpenToolDetail(usize, usize, String),
    CopyToolDetail(CopyKind),
    ToolDetailCopyFinished(iced::widget::Id, bool),
    ToolDetailCopyExpired(iced::widget::Id),
    ToolDetailEditorAction(text_editor::Action),
    ToolDetailUndo,
    ToolDetailRedo,
    ToolDetailOpenContextMenu {
        x: f32,
        y: f32,
    },
    ToolDetailCloseContextMenu,
    ToolDetailContextMenuCopy,
    ToolDetailContextMenuCut,
    ToolDetailContextMenuPaste,
    ToolDetailContextMenuDelete,
    ToolDetailEditorWheelScrolled {
        delta: iced::mouse::ScrollDelta,
        viewport_height: f32,
    },
    ToolDetailScrollbarChanged {
        top_line: f32,
        viewport_height: f32,
    },
    CloseToolDetail,

    ToggleTodoPanel,

    SetTodoPanelPlacement(TodoPlacement),

    TodoAnimTick,

    ScrollChanged {
        offset_y: f32,
        absolute_offset_y: f32,
        viewport_h: f32,
    },

    VisibleMessageMeasurements(Vec<Measurement>),

    ScrollToBottom,
    FollowupScrollToBottom {
        session_id: Option<String>,
        generation: u64,
    },

    LocateChatMessage(String),

    LocateChatMessageIndex(usize),

    ToggleFullscreen,

    ToggleHalfFullscreen,

    FullscreenOverlayEntered,

    FullscreenOverlayExited,

    OpenFileMenu(desktop_chat_tools::card_input::FileMenuRequest),
    FileMenuAction(super::input::context_menus::FileMenuAction),
    FileMenuFinished(u64, super::input::context_menus::FileMenuResult),

    OpenMessageContextMenu {
        target: u64,
        x: f32,
        y: f32,
        text: String,
    },

    OpenChatMessageContextMenu {
        target: u64,
        x: f32,
        y: f32,
        session_id: String,
        message_idx: usize,
    },

    CloseMessageContextMenu,

    CopyContextMenuText,

    AppendContextMenuText,

    AddContextMenuTextToMemos,

    AddContextMenuTextToStickies,

    SearchContextMenuWithBaidu,

    SearchContextMenuWithGoogle,

    SearchContextMenuWithBing,

    ToggleResetMenu(usize),

    CloseResetMenu,

    OpenForkSessionDialog(Option<ForkSessionAnchor>),

    CloseForkSessionDialog,

    ForkSessionAt {
        anchor: ForkSessionAnchor,
        target: ForkSessionTarget,
    },

    ResetMessageIdsRecovered {
        session_id: String,
        msg_idx: usize,
        result: Result<Vec<Option<String>>, String>,
    },

    ForkSessionFinished {
        anchor: ForkSessionAnchor,
        target: ForkSessionTarget,
        result: Result<Box<ForkSessionLoaded<PreparedOpen>>, String>,
    },

    ResetSessionToMessage {
        msg_idx: usize,
    },

    ResetSessionFinished {
        result: Result<session_info::Info, String>,
        session_id: String,
        retained_chat: Vec<session_ui_types::ChatMessage>,
        retained_message_ids: Vec<Option<String>>,
        seq_base: u64,
        gateway_user_generation: u64,
    },

    InsertPosition(String, usize, usize),

    InsertActiveMatch,

    InsertSelectionRange,

    InsertSelectionPositions,

    InsertSelected,

    AppendText(String),

    FileSearchInputChanged(String),

    FileSearchRefreshDue,

    FileSearchSelect(String),

    FileSearchNavigateUp,

    FileSearchNavigateDown,

    FileSearchSelectCurrent,

    SlashPaletteClosed,

    SlashPaletteNavigateUp,

    SlashPaletteNavigateDown,

    SlashPaletteSelectCurrent,

    SlashPaletteSelect {
        kind: super::input::slash_palette::SlashPaletteKind,
        id: String,
    },

    SlashPaletteExpandKind(super::input::slash_palette::SlashPaletteKind),

    InputAreaDragDrop,

    InputAreaDragHoverChanged(bool),

    ToolFilesFilterChanged(String),

    RemoveFileReference(String),

    FileReferenceHoverChanged(Option<usize>),
}

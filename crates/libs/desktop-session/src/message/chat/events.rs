//! 聊天局部消息；视图与跨域操作载荷由装配壳指定。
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

/// 聊天消息枚举
///
/// 定义了聊天界面中所有可能的消息类型，用于在不同组件间传递状态变化和用户操作。
/// 这些消息会被路由到对应的子模块处理函数进行状态更新和副作用执行。
#[derive(Debug, Clone)]
pub enum ChatMessage<Measurement, PreparedOpen, PanelMode, DetailsTab, TodoPlacement, GitAction, Media = ()> {
    /// 输入内容变化
    ///
    /// 当用户在输入框中输入、删除或修改文本时触发
    InputChanged(String),
    Media(Media),
    MediaShortcutMenuChanged(bool),
    #[cfg(not(target_arch = "wasm32"))]
    SelectComputerControl,
    WorkbenchTaskSchedulerPageChanged(Option<WorkbenchTaskSchedulerPage>),
    WorkbenchTaskAgentsLoaded(iced::widget::Id, Result<Vec<WorkbenchTaskAgent>, ()>),
    WorkbenchTaskModelSelected(Option<String>),
    #[cfg(not(target_arch = "wasm32"))]
    WorkbenchNativeTaskEdited(iced::widget::text_editor::Action),
    #[cfg(not(target_arch = "wasm32"))]
    PublishWorkbenchNativeTask,
    MediaPromptSelected(String),
    SelectVideoEditorSkill,
    SelectAppDevelopmentSkill,
    SelectAppManagementSkill,
    SelectSkillDevelopmentSkill,
    SelectSkillManagementSkill,

    /// 发送按钮按下
    ///
    /// 用户点击发送按钮或按下回车键时触发，开始处理用户消息
    SendPressed,

    /// 点击输入框上方的快捷消息或动作
    QuickMessageSelected(usize),

    /// 点击切换或关闭输入框上方的快捷消息分组菜单
    QuickMessageGroupChanged(Option<config_ui::QuickMessageGroup>),
    EmployeeCommandMenuChanged(bool),
    EmployeeCommandSelected { input: &'static str, needs_argument: bool },

    /// 切换输入框上方的识矩技能菜单
    ToggleShijuSkillMenu,
    RecommendedPromptMenuChanged(bool),

    /// 选择或取消当前会话的识矩技能
    SelectShijuSkill(u64),

    /// 请求确认压缩指定会话。
    CompactSessionRequested {
        session_id: String,
        project_path: String,
    },

    /// 用户完成压缩确认。
    CompactSessionConfirmationResolved {
        session_id: String,
        project_path: String,
        confirmed: bool,
    },

    /// Gateway 压缩请求完成。
    CompactSessionFinished {
        session_id: String,
        project_path: String,
        result: Result<bool, String>,
    },

    /// 请求当前会话生成 Git 提交标题与摘要，完成后执行对应提交动作
    GenerateGitCommitMessage {
        project_path: String,
        action: GitAction,
    },

    /// 将输入追加到指定的已有会话
    SendToSession {
        session_id: String,
        input: String,
    },

    /// 给未缓存会话续聊前加载完整历史。
    SessionSendHistoryLoaded {
        session_id: String,
        input: String,
        result: Result<Box<session_ui_types::ChatSession>, String>,
    },

    /// 首次发送前异步解析项目身份，回包仅用于原始项目与发送请求。
    NewSessionProjectResolved {
        project_path: String,
        stream_id: u64,
        pending: Box<super::session::PendingSessionSend>,
        result: Result<String, String>,
    },

    /// 取消按钮按下
    ///
    /// 用户点击取消按钮时触发，用于中断正在进行的 Agent 响应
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
    /// 请求停止子会话所属的真实 plan-run。
    StopPlanRun(String),
    /// plan-run 停止请求完成；实时状态仍由 SSE cancelled 事件收敛。
    StopPlanRunFinished {
        task_id: String,
        result: Result<vw_api_task::TaskPlanRunStatusResponse, String>,
    },

    /// 模型被选择
    ///
    /// 用户手动选择特定的 AI 模型
    ModelSelected(String),

    /// 模型输入框内容变化
    ///
    /// 用于手工填写列表外的模型标识符
    ModelInputChanged(String),

    /// 切换会话级工具分桶
    SessionToolBucketToggled(desktop_chat_tools::state::SessionToolBucket),

    /// 切换会话工具弹窗标签
    SessionToolSelectorTabSelected(desktop_chat_tools::state::SessionToolSelectorTab),

    SessionMcpToolsLoaded(
        std::sync::Arc<gateway_interaction::SessionMcpToolsQuery>,
        Result<Vec<gateway_interaction::SessionMcpTool>, String>,
    ),

    /// 从底部栏打开会话工具弹窗并选中指定 TAB；同一 TAB 再点则关闭。
    OpenSessionToolSelectorTab(desktop_chat_tools::state::SessionToolSelectorTab),

    /// 修改会话工具弹窗搜索关键词
    SessionToolSelectorSearchChanged(String),

    /// 切换会话技能目录筛选
    SessionToolSelectorSkillDirectoryScopeChanged(desktop_settings_skills::types::SkillsDirectoryScope),

    /// 切换会话工具分组折叠状态
    SessionToolGroupCollapsedToggled(desktop_chat_tools::state::SessionToolGroup),

    /// 切换会话工具分组的整组启用状态
    SessionToolGroupToolsToggled(desktop_chat_tools::state::SessionToolGroup),

    /// 当前会话工具全选
    SessionToolSelectorSelectAll,

    /// 当前会话工具反选
    SessionToolSelectorInvert,

    /// 切换单个会话工具
    SessionToolToggled(String),

    /// 切换手动工具上下文选中状态
    SessionManualToolSelected(String),

    /// 切换技能上下文选中状态
    SessionSkillSelected(String),

    /// 清除本轮手动选择的工具与技能
    SessionManualContextCleared,

    /// 重置会话级工具分桶
    SessionToolSelectorReset,

    /// 任务模式开关切换
    ///
    /// 启用/禁用任务模式（Task Mode），任务模式用于复杂的多步骤任务
    TaskModeToggled(bool),

    /// 工作流模式开关切换
    ///
    /// 启用后，本轮聊天会先生成临时 Dify 工作流，再通过 workflow 流式执行。
    WorkflowModeToggled(bool),

    /// 目标模式已固定开启；消息保留仅为兼容，处理端会忽略关闭请求。
    GoalModeToggled(bool),

    /// 任务优先级变化
    ///
    /// 修改当前任务的优先级
    TaskModePriorityChanged(String),

    /// 任务 ACP 智能体变化
    ///
    /// 切换任务模式使用的 ACP 智能体
    TaskModeExecutorChanged(Option<String>),

    /// 切换任务模式使用的推理强度
    TaskModeReasoningEffortChanged(Option<vw_api_chat_identity::ReasoningEffortDto>),

    /// 任务模式模型变化
    ///
    /// 支持手工填写任务模式使用的模型标识符
    TaskModeModelChanged(String),


    /// 从队列中移除消息
    ///
    /// 删除待发送队列中指定索引的消息
    QueueRemove(usize),

    /// 再次编辑队列消息
    ///
    /// 从待发送队列移除指定消息，并仅将文字回填到输入框
    QueueEdit(usize),

    /// 将队列消息提升为引导
    ///
    /// 把指定消息移至队首，并在当前请求的最近安全交接点优先应用
    QueueGuide(usize),

    /// 队列消息上移
    ///
    /// 将待发送队列中的消息向上移动
    QueueUp(usize),

    /// 队列消息下移
    ///
    /// 将待发送队列中的消息向下移动
    QueueDown(usize),

    /// 复制队列消息内容
    ///
    /// 将待发送队列中指定消息的完整内容写入剪贴板
    QueueCopy(usize),

    /// 提交时钟滴答
    ///
    /// 定时触发消息提交检查
    SubmitTick,

    /// Agent 流式响应增量更新
    ///
    /// 接收 Agent 响应的增量文本内容
    AgentStreamDelta(u64, String),

    /// Agent 工具调用的类型化生命周期事件。
    AgentToolLifecycle(u64, gateway_chat_stream::GatewayChatToolEvent),
    McpAppPanelTick,

    /// 自动压缩生命周期状态；`completed` 为真时表示安全替换已经完成。
    AgentCompactionStatus(u64, bool),
    /// 未完成待办触发的自动续推状态。
    AgentTodoContinuation(u64),
    AgentModelRecovery(u64, gateway_chat_stream::GatewayModelRecoveryEvent),

    /// SessionTool 创建完成后，从网关读取到的权威可见任务会话元信息。
    VisibleTaskSessionLoaded(Result<session_info::Info, String>),

    /// 合并一小段时间内的 Agent 流式增量，降低 UI 重绘和会话保存频率。
    AgentStreamDeltaFlush(String),

    /// 保存流式会话的最新消息增量。
    AgentStreamSessionSaveFlush(String),

    /// 流式消息增量的异步回执。
    AgentStreamSessionDeltaSaved {
        session_id: String,
        generation: u64,
        revision: u64,
        updated_ms: u64,
        result: Result<(), crate::session_gateway::SessionMessageDeltaSaveError>,
    },

    /// 系统提示词实际加载的协议文件。
    AgentContextLoaded(u64, Vec<String>),

    /// Workflow 节点卡片更新
    ///
    /// 接收 workflow 流式执行中的节点状态卡片。
    AgentWorkflowNodeUpdate(u64, String),

    /// plan-run 已创建规划或执行子会话，桌面应在后台登记它。
    PlanRunSessionStarted {
        title_feedback: Option<desktop_i18n::input::Feedback>,
        parent_request_id: u64,
        parent_session_id: String,
        session_id: String,
        title: String,
        directory: String,
        query: String,
    },

    /// plan-run 规划或执行子会话的普通聊天增量。
    PlanRunSessionDelta {
        session_id: String,
        delta: String,
    },

    /// plan-run 子会话正在等待递归后代完成，实时态应保持活跃。
    PlanRunSessionWaiting(String),

    /// plan-run 规划或执行子会话已结束实时输出。
    PlanRunSessionFinished(String),

    /// plan-run 规划或执行子会话已被取消。
    PlanRunSessionCancelled(String),

    /// 切换聊天面板的对话／轨迹主体。
    ChatPanelModeSelected(PanelMode),

    /// 更新轨迹账本搜索文本。
    TrajectorySearchChanged(String),

    /// 在真实耗时与等宽时间线间切换。
    TrajectoryDurationToggled,

    /// 按全局规则展开或折叠所有轮次。
    TrajectoryTurnsToggled,

    /// 按全局规则展开或折叠所有工具调用步骤。
    TrajectoryCallsToggled,

    /// 独立展开或折叠一个轮次。
    TrajectoryTurnToggled(u32),

    /// 独立展开或折叠一个工具调用步骤。
    TrajectoryToolStepToggled(u32),

    /// 选中一条稳定轨迹记录。
    TrajectoryRecordSelected(String),

    /// 切换轨迹详情标签。
    TrajectoryDetailsTabSelected(DetailsTab),

    /// 关闭轨迹详情。
    TrajectoryDetailsClosed,

    /// 在只读轨迹详情中移动光标或更新选区。
    TrajectoryDetailsEditorAction(usize, text_editor::Action),

    /// 在指定详情字段上打开右键复制菜单。
    TrajectoryDetailsContextMenuOpened {
        index: usize,
        x: f32,
        y: f32,
    },

    /// 关闭轨迹详情的右键菜单。
    TrajectoryDetailsContextMenuClosed,

    /// 复制轨迹详情的当前选区，未选中时复制整个字段。
    TrajectoryDetailsContextMenuCopy,

    /// 展开或折叠当前详情标签中的 JSON 路径。
    TrajectoryDetailsJsonToggled(String),

    /// 复制 JSON 树节点或完整树。
    TrajectoryDetailsJsonCopied(serde_json::Value),

    /// 延迟后重试补载某一步骤的原始 LLM 载荷。
    TrajectoryRawRetry {
        session_id: String,
        turn_id: String,
        step_index: u32,
        attempt: u8,
    },

    /// 某一步骤的原始 LLM 载荷补载完成。
    TrajectoryRawLoaded {
        session_id: String,
        turn_id: String,
        step_index: u32,
        attempt: u8,
        result: Result<Option<serde_json::Value>, String>,
    },

    /// 进入轨迹模式时主动刷新的会话 UI 快照。
    TrajectorySnapshotLoaded {
        session_id: String,
        result: Result<Option<gateway_session::SessionUiLoadResult>, String>,
    },

    /// Agent 步骤开始
    ///
    /// 标记 Agent 处理流程中的一个步骤开始执行
    AgentStepStart(u64, String, u32, u64, Option<String>),

    /// Agent 步骤完成
    ///
    /// 标记 Agent 处理流程中的一个步骤执行完成，包含 Token 使用统计
    AgentStepFinish(u64, String, u32, u64, session_ui_types::TokenUsage, Option<String>, Option<String>),

    /// Agent 步骤成本加载完成
    ///
    /// 异步加载的步骤成本信息已就绪
    AgentStepCostLoaded(u64, String, u32, Option<String>, Option<f64>),

    /// Agent 工具轮次执行完成
    ///
    /// 标记本轮工具执行已结束，下一轮模型请求尚未开始。
    AgentPostToolRound(u64, String, u32),
    AgentSessionDiffSummary(u64, String, session_info::Summary),
    SessionSummaryReloaded(Result<session_info::Info, String>),

    /// 会话保存完成
    ///
    /// 用于接收 WASM 端异步保存的回执，不触发额外状态更新。
    SessionSaveAck,

    /// 会话保存永久失败
    ///
    /// 通过现有 toast 组件向用户暴露无法自动恢复的保存错误。
    SessionSaveFailed(String),

    /// Agent 流式响应完成
    ///
    /// Agent 的完整响应已接收完毕
    AgentStreamDone(u64, session_ui_types::TokenUsage, Option<String>, Option<String>),

    /// plan-run 的父请求已被取消，不应按成功或错误收尾。
    AgentStreamCancelled(u64, Option<(String, String)>),
    /// 用户显式停止请求的 Gateway 确认。
    AgentStreamStopFinished(u64, Result<bool, String>),

    /// Agent 流式响应错误
    ///
    /// Agent 响应过程中发生错误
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

    /// 问题轮询时钟滴答
    ///
    /// 定时检查问题对话框状态
    QuestionPollTick,

    /// 权限轮询时钟滴答
    ///
    /// 定时检查待处理的权限批准请求
    PermissionPollTick,

    /// 触发输入面板 Todo 列表加载
    ///
    /// 从当前活跃会话异步加载 Todo 列表并写回应用状态。
    LoadInputPanelTodos,

    /// Todo 轮询时钟滴答
    ///
    /// 定时刷新当前活跃会话的 Todo 列表
    TodoPollTick,

    /// 问题列表加载完成
    QuestionListLoaded(Result<Vec<question_types::Request>, String>),

    /// 权限列表加载完成
    PermissionListLoaded(Result<Vec<gateway_interaction::PendingPermissionRequestDto>, String>),

    /// 输入面板 Todo 列表加载完成
    InputPanelTodosLoaded(String, Result<Vec<todo_types::Todo>, String>),

    /// 问题回复提交完成
    QuestionReplySubmitted(Result<(), String>),

    /// 问题拒绝提交完成
    QuestionRejected(Result<(), String>),

    /// 权限回复提交完成
    PermissionReplySubmitted(Result<(), String>),

    /// 问题选项切换
    ///
    /// 用户切换问题选项的选中状态
    QuestionOptionToggled(usize, String),

    /// 问题自定义回答内容变化
    ///
    /// 用户修改自定义回答输入框的内容
    QuestionCustomChanged(usize, String),

    /// 提交问题答案
    ///
    /// 用户确认提交对 Agent 提问的回答
    QuestionSubmit,

    /// 拒绝回答问题
    ///
    /// 用户拒绝回答 Agent 的提问
    QuestionReject,

    /// 仅本次批准权限请求
    PermissionApproveOnce,

    /// 永久批准权限请求
    PermissionApproveAlways,

    /// 永久批准当前所有待处理权限请求
    PermissionApproveAllAlways,

    /// 拒绝权限请求
    PermissionReject,

    /// 切换当前显示的权限请求
    PermissionSelectRequest(String),

    /// 切换完全访问权限自动批准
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

    /// 输入编辑器动作
    ///
    /// 对主输入框文本编辑器执行的操作
    InputEditorAction(text_editor::Action),

    /// 打开输入框右键菜单
    OpenInputContextMenu {
        /// 菜单锚点 X 坐标
        x: f32,
        /// 菜单锚点 Y 坐标
        y: f32,
    },

    /// 关闭输入框右键菜单
    CloseInputContextMenu,

    /// 复制输入框选中文本
    CopyInputSelection,

    /// 剪切输入框选中文本
    CutInputSelection,

    /// 粘贴到输入框
    PasteIntoInput,

    /// 智能粘贴结果已就绪
    ClipboardPasteResolved(ClipboardPastePayload),

    /// 全选输入框文本
    SelectAllInput,

    /// 消息编辑器动作
    ///
    /// 对历史消息进行编辑时的编辑器操作
    MessageEditorAction(usize, text_editor::Action),

    /// 特殊消息文本编辑器动作
    ///
    /// 对带思考块或工具块消息中的普通文本片段执行只读编辑器操作
    SpecialTextEditorAction(usize, usize, text_editor::Action),

    /// 工具卡片文本编辑器动作
    ///
    /// 对工具卡片内部的文本片段执行只读编辑器操作
    ToolTextEditorAction(usize, usize, usize, text_editor::Action),

    /// Markdown 块编辑器动作
    ///
    /// 对助手正文 Markdown 块（消息索引 + 文本块索引 + 块索引）执行只读编辑器操作
    MarkdownBlockEditorAction(usize, usize, usize, text_editor::Action),

    /// 思考块编辑器动作
    ///
    /// 对消息中思考块内容进行编辑时的编辑器操作
    ThinkEditorAction(usize, usize, text_editor::Action),

    /// 切换思考块展开/折叠状态
    ///
    /// 展开或折叠指定消息中的思考块
    ToggleThink(usize, usize, bool),

    /// 切换长用户消息的全文展示。
    ToggleUserMessage(usize),

    /// 思考块悬停进入
    ///
    /// 鼠标进入思考块区域
    ThinkHover(usize, usize),

    /// 思考块悬停离开
    ///
    /// 鼠标离开思考块区域
    ThinkHoverLeave,

    /// 切换工具卡片内文件项的展开状态
    ToggleToolFile(usize, usize, String),
    ToggleTool(usize, usize),

    /// 工具内文件项悬停进入
    ToolFileHover(String),

    /// 工具内文件项悬停离开
    ToolFileHoverLeave,

    /// 工具调用悬停进入
    ///
    /// 鼠标进入工具调用区域
    ToolHover(usize, usize),

    /// 工具调用悬停离开
    ///
    /// 鼠标离开工具调用区域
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

    /// 切换待办事项面板
    ///
    /// 显示或隐藏待办事项面板
    ToggleTodoPanel,

    /// 设置待办事项面板显示位置。
    SetTodoPanelPlacement(TodoPlacement),

    /// 待办事项动画时钟滴答
    ///
    /// 驱动待办事项面板展开/折叠动画
    TodoAnimTick,

    /// 滚动位置变化
    ///
    /// 聊天消息列表的滚动位置发生改变
    ScrollChanged {
        /// 垂直相对偏移量
        offset_y: f32,
        /// 垂直绝对偏移量（像素）
        absolute_offset_y: f32,
        /// 视口高度
        viewport_h: f32,
    },

    /// 已渲染聊天消息的真实布局测量结果
    VisibleMessageMeasurements(Vec<Measurement>),

    /// 滚动到底部
    ///
    /// 将聊天消息列表滚动到最底部（最新消息）
    ScrollToBottom,
    FollowupScrollToBottom {
        session_id: Option<String>,
        generation: u64,
    },

    /// 根据消息 ID 定位到聊天中的目标消息
    LocateChatMessage(String),

    /// 根据消息索引定位到聊天中的目标消息
    LocateChatMessageIndex(usize),

    /// 切换聊天面板全屏状态
    ToggleFullscreen,

    /// 切换聊天面板半全屏状态
    ToggleHalfFullscreen,

    /// 鼠标进入聊天右上角全屏控件区域
    FullscreenOverlayEntered,

    /// 鼠标离开聊天右上角全屏控件区域
    FullscreenOverlayExited,

    /// 打开聊天消息右键菜单
    ///
    /// 记录目标消息与菜单位置，用于展示文本操作菜单
    OpenMessageContextMenu {
        /// 目标元素键
        target: u64,
        /// 菜单锚点 X 坐标
        x: f32,
        /// 菜单锚点 Y 坐标
        y: f32,
        /// 当前消息的可操作文本
        text: String,
    },

    /// 打开聊天消息右键菜单；操作发生时再解析消息文本。
    OpenChatMessageContextMenu {
        target: u64,
        x: f32,
        y: f32,
        session_id: String,
        message_idx: usize,
    },

    /// 关闭聊天消息右键菜单
    CloseMessageContextMenu,

    /// 复制右键菜单文本
    CopyContextMenuText,

    /// 将右键菜单文本添加到输入框
    AppendContextMenuText,

    /// 使用百度搜索右键菜单文本
    SearchContextMenuWithBaidu,

    /// 使用 Google 搜索右键菜单文本
    SearchContextMenuWithGoogle,

    /// 使用 Bing 搜索右键菜单文本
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

    /// 插入位置选择
    ///
    /// 用户选择了插入文件引用的位置
    InsertPosition(String, usize, usize),

    /// 插入当前匹配项
    ///
    /// 插入当前高亮的匹配项
    InsertActiveMatch,

    /// 插入选中范围
    ///
    /// 插入选中的文本范围
    InsertSelectionRange,

    /// 插入选中位置列表
    ///
    /// 插入多个选中的位置
    InsertSelectionPositions,

    /// 确认插入选择
    ///
    /// 确认并执行插入操作
    InsertSelected,

    /// 追加文本
    ///
    /// 在输入框末尾追加文本内容
    AppendText(String),

    /// 文件搜索输入变化
    ///
    /// 用户修改文件搜索框的输入内容
    FileSearchInputChanged(String),

    /// 执行节流后最新的文件查询。
    FileSearchRefreshDue,

    /// 文件搜索选择
    ///
    /// 用户从搜索结果中选择一个文件
    FileSearchSelect(String),

    /// 文件搜索导航上移
    ///
    /// 在文件搜索结果中向上移动光标
    FileSearchNavigateUp,

    /// 文件搜索导航下移
    ///
    /// 在文件搜索结果中向下移动光标
    FileSearchNavigateDown,

    /// 文件搜索选择当前项
    ///
    /// 选择当前高亮的文件搜索结果
    FileSearchSelectCurrent,

    /// Slash 面板关闭
    SlashPaletteClosed,

    /// Slash 面板向上导航
    SlashPaletteNavigateUp,

    /// Slash 面板向下导航
    SlashPaletteNavigateDown,

    /// Slash 面板选择当前高亮项
    SlashPaletteSelectCurrent,

    /// Slash 面板选择指定条目
    SlashPaletteSelect {
        kind: super::input::slash_palette::SlashPaletteKind,
        id: String,
    },

    /// Slash 面板展开某个类别
    SlashPaletteExpandKind(super::input::slash_palette::SlashPaletteKind),

    /// 输入区域拖放
    ///
    /// 文件被拖放到输入区域
    InputAreaDragDrop,

    /// 输入区域拖拽悬停状态变化
    ///
    /// 文件被拖入或拖出输入区域
    InputAreaDragHoverChanged(bool),

    /// 工具文件过滤器变化
    ///
    /// 修改工具调用结果中文件列表的过滤条件
    ToolFilesFilterChanged(String),

    /// 移除文件引用
    ///
    /// 从输入中移除指定的文件引用
    RemoveFileReference(String),

    /// 文件引用悬停状态变化
    ///
    /// 鼠标进入或离开文件引用标记
    FileReferenceHoverChanged(Option<usize>),
}

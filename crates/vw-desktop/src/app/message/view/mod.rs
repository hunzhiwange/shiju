//! 视图消息入口，协调面板、布局、主题及伙伴窗口交互。

use crate::app::{
    App, Message,
    state::{
        ChatSendBehavior, ExternalOpenApp, ModelPopoverHover, TopBarGatewayTab,
        WorkResourceMode, WorkSidebarFilterScope, WorkSidebarFilterStatus, WorkSidebarFilterTime,
        WorkSidebarTab, WorkspaceMode,
    },
};
use iced::{Task, Theme};

pub use crate::app::page_history::HistoryDirection;

mod companion;
pub mod layout;
pub mod panel;
pub mod theme;

#[cfg(not(target_arch = "wasm32"))]
use desktop_task_board::task_pet::window::task_pet_window_settings;

/// 仅由加载和显式显示操作同步窗口；保存响应不改变窗口生命周期。
pub(crate) fn sync_task_pet_window(app: &mut App) -> Task<Message> {
    #[cfg(target_arch = "wasm32")]
    {
        let _ = app;
        Task::none()
    }
    #[cfg(not(target_arch = "wasm32"))]
    match (app.companion_navigation.task_pet_visible, app.task_pet_window_id) {
        (true, None) => {
            let size = app.task_pet_window_size();
            let (id, open) = iced::window::open(task_pet_window_settings(
                size, app.pet_state.task_pet_position,
            ));
            app.pet_state.controls.native_size = Some(size);
            app.task_pet_window_id = Some(id);
            open.map(|_| Message::None)
        }
        (false, Some(id)) => iced::window::close(id),
        _ => Task::none(),
    }
}

fn open_task_pet_session(app: &mut App, session_id: String) -> Task<Message> {
    if app.session_state.active_session_id.as_deref() == Some(session_id.as_str()) {
        return Task::none();
    }

    let path = app.known_session_directory(&session_id).unwrap_or_default();
    Task::done(Message::Project(
        crate::app::message::project::ProjectMessage::OpenProjectSessionPressed(path, session_id),
    ))
}

pub use desktop_navigation::components::top_bar::menus::MenuType;

/// 由 [`update`] 分发的界面交互与异步结果。
#[derive(Debug, Clone)]
pub enum ViewMessage {
    NavigateHistory(HistoryDirection, Option<iced::window::Id>),
    LayoutSelected(crate::app::state::LayoutPreference),
    MobileDrawerToggled,
    MobileBack,
    MobileChat,
    MobileSettings,
    MobileMine,
    MobileSettingsTab(crate::app::components::system_settings::SystemTab),
    MobileProjectSelected(String),
    MobileSessionSelected(String, String),
    MobileNewSession(String),
    /// 切换设置面板的显示/隐藏状态
    ToggleSettingsPanel,
    /// 创建新的会话
    ProjectFileNewSession,
    NewSessionWorkspaceResolved {
        gateway_user_generation: u64,
        navigation_generation: u64,
        screen: crate::app::Screen,
        result: Result<String, String>,
    },
    /// 创建新的项目
    ProjectFileNewProject,
    /// 显示会话列表
    ProjectFileShowSessions,
    /// 显示项目列表
    ProjectFileShowProjects,
    /// 保存所有打开的文件
    ProjectFileSaveAll,
    /// 切换系统设置面板
    ToggleSystemSettings,
    /// 打开 ACP 设置。
    OpenAcpSettings,
    OpenAgentManagement(Option<desktop_ui_controls::settings_navigation::AgentManagementPage>),
    OpenCron,
    OpenProjects,
    OpenSystemSettingsTab(crate::app::components::system_settings::SystemTab),
    OpenSystemSettingsTarget(desktop_settings_shell::search::SystemSettingsSearchTarget),
    /// 打开系统设置中的模型详情页
    ///
    /// # 参数
    /// - 第一个 String: 模型提供商标识
    /// - 第二个 String: 模型标识
    OpenSystemSettingsModelDetail(String, String),
    /// 切换"关于"弹窗的显示/隐藏状态
    ToggleAboutModal,
    /// 请求重启应用程序
    RestartApp,
    /// 应用程序重启完成
    ///
    /// # 参数
    /// - `Ok(())`: 重启成功
    /// - `Err(String)`: 重启失败，包含错误信息
    RestartAppFinished(Result<(), String>),
    /// 请求安装 CLI 工具
    InstallCliTool,
    #[cfg(not(target_arch = "wasm32"))]
    WebInstall(crate::app::web_install::Event),
    RunInstallCliTool,
    CheckCliToolUpdate,
    CliCommandsTabSelected(crate::app::components::cli_command_help::CliCommandsTab),
    CheckCliToolUpdateFinished(u64, desktop_release::UpdateSource, Result<String, String>),
    OpenAppUpdateModal,
    AppUpdateAutomation(desktop_update::panel::PanelMessage),
    CheckAppUpdate,
    AutoCheckAppUpdate,
    AutoCheckAppUpdateFinished(
        u64,
        desktop_release::UpdateSource,
        Result<desktop_release::DesktopRelease, String>,
    ),
    SkipAppUpdate,
    SkipAppUpdateSaved(crate::app::desktop_update::SkippedRelease, Result<(), String>),
    CheckAppUpdateFinished(
        u64,
        desktop_release::UpdateSource,
        Result<desktop_release::DesktopRelease, String>,
    ),
    AppUpdateSourceSelected(desktop_release::UpdateSource),
    AppUpdateSourceSaved(Result<(), String>),
    #[cfg(not(target_arch = "wasm32"))]
    AppUpdatePrepared(Result<crate::app::installer_update::PreparedDesktopUpdate, String>),
    #[cfg(not(target_arch = "wasm32"))]
    AppUpdateDownloadPrepared(u64, Result<crate::app::installer_update::PreparedDesktopUpdate, String>),
    CancelAppUpdate,
    OpenAppInstaller,
    OpenAppInstallerDirectory,
    AppInstallerDirectoryOpened(Result<(), String>),
    RunAppUpdate,
    AppUpdateProgressTick,
    AppUpdateFinished(Result<String, String>),
    /// CLI 工具安装完成
    ///
    /// # 参数
    /// - `Ok(String)`: 安装成功，包含安装路径
    /// - `Err(String)`: 安装失败，包含错误信息
    InstallCliToolFinished(Result<desktop_i18n::format::Message, desktop_update::cli_install::InstallError>),
    /// 关闭 CLI 安装弹窗
    CloseInstallCliModal,
    /// 打开使用量统计视图
    OpenUsage,
    /// 推进通用状态动画帧
    ActivityAnimationTick,
    TaskPetMotionTick,
    /// 开启或关闭独立小宠物窗口
    TaskPetToggleWindow,
    /// 幂等显示或隐藏 Mini；关闭回调前保留窗口 ID。
    TaskPetShowWindow,
    TaskPetHideWindow,
    /// 聚焦主窗口当前会话输入，不创建会话或发送内容。
    TaskPetWriteMessage,
    TaskPetDockHover(bool),
    TaskPetComposerChanged(String),
    TaskPetComposerSubmit,
    TaskPetComposerClose,
    TaskPetProjectMenuToggle,
    TaskPetProjectMenuClose,
    TaskPetProjectQueryChanged(String),
    TaskPetProjectSelected(String),
    TaskPetStartVoice,
    TaskPetVoiceMic,
    TaskPetVoiceOrb(desktop_task_board::pet_view::VoiceOrbAction),
    TaskPetToggleReminders,
    TaskPetExpandReminders,
    TaskPetOpenReminder(u64),
    /// 打开小宠物右键菜单
    TaskPetContextMenuOpened(f32, f32),
    /// 关闭小宠物右键菜单
    TaskPetContextMenuClosed,
    /// 切换小宠物任务面板收起状态
    TaskPetToggleCollapsed,
    /// 开始拖拽小宠物任务面板
    TaskPetDragStarted,
    /// 小宠物本体悬停状态改变
    TaskPetRobotHover(bool),
    /// 切换小宠物形态
    TaskPetAvatarCycle,
    /// 从 Mini 打开常规设置中的伙伴页面。
    TaskPetOpenSettings,
    /// 选择伙伴头像，不改变 Mini 显示偏好。
    TaskPetAvatarSelected(crate::app::state::TaskPetAvatarKind),
    /// 更新并保存伙伴比例。
    TaskPetScaleChanged(f32),
    TaskPetSizeOpen,
    TaskPetSizePreview(f32),
    TaskPetSizeReset,
    TaskPetSizeCancel,
    TaskPetSizeSave,
    TaskPetSizeSaved(crate::app::config::PreferencesScope, Result<(), String>),
    /// 点击小宠物任务条目
    TaskPetItemClicked(u64),
    /// 主动删除小宠物任务条目
    TaskPetRemove(u64),
    TaskPetStop(u64),
    TaskPetRestoreReminder,
    /// 小宠物任务条目悬停状态改变
    TaskPetHover(Option<u64>),
    TaskPetHoverExited(u64),
    /// 展开小宠物任务回复输入
    TaskPetReplyPressed(u64),
    /// 小宠物任务回复输入变化
    TaskPetReplyInputChanged(String),
    /// 提交小宠物任务回复
    TaskPetReplySubmit,
    TaskPetReplyClose,
    /// 切换指定菜单的展开/折叠状态
    ///
    /// # 参数
    /// - `Some(MenuType)`: 展开指定菜单
    /// - `None`: 关闭所有菜单
    ToggleMenu(Option<MenuType>),
    /// 执行菜单项对应的操作
    ///
    /// # 参数
    /// - 内部消息，封装了具体要执行的操作
    MenuAction(Box<Message>),
    /// 切换模型选择弹窗
    ToggleModelPopover,
    /// 切换输入面板模型提供商分组的折叠状态。
    ToggleInputModelProvider(String),
    /// 切换模式选择弹窗
    ToggleModePopover,
    /// 切换代码/工作界面模式弹窗
    ToggleWorkspaceModePopover,
    /// 关闭代码/工作界面模式弹窗
    CloseWorkspaceModePopover,
    /// 选择代码/工作界面模式
    WorkspaceModeSelected(WorkspaceMode),
    /// 选择工作模式右侧资源区的呈现模式
    WorkResourceModeSelected(WorkResourceMode),
    ResourceTab(crate::app::resource_tabs::Event),
    Subagents(crate::app::subagents::Event),
    /// 隐藏或展示工作模式右侧工作空间模块
    /// 收起或展开工作模式左栏
    WorkSidebarToggled,
    /// 返回当前项目的工作模式起始页。
    WorkProjectHome,
    /// 打开或关闭工作模式左栏过滤弹层
    WorkSidebarFilterToggled,
    /// 关闭工作模式左栏过滤弹层
    WorkSidebarFilterClosed,
    /// 打开工作模式左栏“更多”应用菜单
    WorkSidebarMoreOpened,
    /// 关闭工作模式左栏“更多”应用菜单
    WorkSidebarMoreClosed,
    /// 悬停或离开工作模式左栏“项目”导航项
    WorkSidebarProjectNavHovered(bool),
    /// 选择工作模式左栏的项目范围过滤
    WorkSidebarFilterScopeSelected(WorkSidebarFilterScope),
    /// 选择工作模式左栏的会话运行状态过滤
    WorkSidebarFilterStatusSelected(WorkSidebarFilterStatus),
    /// 选择工作模式左栏的更新时间过滤
    WorkSidebarFilterTimeSelected(WorkSidebarFilterTime),
    /// 重置工作模式左栏过滤条件
    WorkSidebarFilterReset,
    /// 切换工作模式左栏的任务/空间标签
    WorkSidebarTabSelected(WorkSidebarTab),
    /// 为当前工作模式左栏标签加载更多项目
    WorkSidebarLoadMorePressed,
    /// 为指定空间加载更多任务
    WorkSidebarSpaceTasksLoadMorePressed(String),
    /// 打开或关闭输入区空间选择器
    WorkSpacePickerToggled,
    /// 关闭输入区空间选择器
    WorkSpacePickerClosed,
    WorkSpacePickerQueryChanged(String),
    /// 更新工作模式对话区占可用内容宽度的比例
    WorkSplitRatioChanged(f32),
    /// 开始拖动工作模式左栏宽度
    WorkSidebarDragStarted,
    /// 开始拖动工作模式聊天/资源分割条
    WorkSplitDragStarted,
    /// 开始横向拖动分隔线
    HorizontalPaneDragStarted {
        pane: desktop_navigation::view_layout::drag::HorizontalPane,
        width: f32,
        min_width: f32,
        max_width: f32,
    },
    /// 切换工作模式资源区全屏
    WorkResourceFullscreenToggled,
    /// 切换工作模式资源区半屏
    WorkResourceHalfFullscreenToggled,
    /// 按真实项目路径切换工作模式空间展开状态
    WorkSpaceToggled(String),
    /// 更新停靠浏览器地址输入
    WorkBrowserAddressChanged(String),
    /// 导航停靠浏览器到当前地址
    WorkBrowserNavigate,
    /// 停靠浏览器后退
    WorkBrowserBack,
    /// 停靠浏览器前进
    WorkBrowserForward,
    /// 刷新停靠浏览器
    WorkBrowserReload,
    OpenWebviewDownloads,
    #[cfg(not(target_arch = "wasm32"))]
    WebviewDownloads(crate::app::webview_runtime::download_tab::Event),
    /// 关闭当前停靠浏览并进入空白态
    WorkBrowserClose,
    /// 接收停靠 WebView 回传的最新导航地址
    WorkBrowserRuntimeTick,
    WorkBrowserViewportChanged(iced::Rectangle),
    DynamicWorkBrowser(u64, desktop_web_runtime::work_browser::Message),
    /// 切换发送模式弹窗
    ToggleSendModePopover,
    /// 切换文件选择弹窗
    ToggleFilePopover,
    SelectFileMenuSection(Option<desktop_chat_input::popovers::FileMenuSection>),
    /// 切换 ACP 选择弹窗
    ToggleAcpPopover,
    /// 切换使用量详情弹窗
    ToggleUsagePopover,
    /// 切换会话操作弹窗
    ToggleSessionActionsPopover,
    /// 切换执行器选择弹窗
    ToggleExecutorPopover,
    /// 关闭所有弹窗
    ClosePopovers,
    /// 关闭模型选择弹窗
    CloseModelPopover,
    /// 关闭模式选择弹窗
    CloseModePopover,
    /// 关闭发送模式弹窗
    CloseSendModePopover,
    /// 关闭文件选择弹窗
    CloseFilePopover,
    /// 关闭 ACP 选择弹窗
    CloseAcpPopover,
    /// 关闭使用量详情弹窗
    CloseUsagePopover,
    /// 关闭执行器选择弹窗
    CloseExecutorPopover,
    /// 模型选择弹窗中的悬停状态改变
    ///
    /// # 参数
    /// - 当前悬停的模型项，None 表示无悬停
    ModelPopoverHoverChanged(Option<ModelPopoverHover>),
    /// 选择发送模式
    SelectChatSendBehavior(ChatSendBehavior),
    /// 切换右侧工作空间的显示/隐藏
    ToggleWorkspacePanel,
    /// 切换 Git 差异摘要面板的显示/隐藏
    ToggleGitDiffSummary,
    /// 切换终端面板的显示/隐藏
    ToggleTerminalPanel,
    /// 首页应用栏滚动位置改变
    ///
    /// # 参数
    /// - 新的滚动偏移量
    HomeAppsBarScrollChanged(f32),
    HomeRecentProjectSearchToggled,
    HomeRecentProjectSearchChanged(String),
    HomeRecentProjectMenu(desktop_navigation::views::home::recent::ProjectMenuMessage),
    /// 首页应用栏向左滚动（上一页）
    HomeAppsBarPrev,
    /// 首页应用栏向右滚动（下一页）
    HomeAppsBarNext,
    /// 自动最大化设置切换
    ///
    /// # 参数
    /// - 新的自动最大化状态
    AutoMaxToggled(bool),
    /// 全局鼠标释放事件（用于结束拖拽操作）
    GlobalMouseReleased,
    /// 鼠标光标离开窗口区域
    GlobalCursorLeft,
    /// 设置面板拖拽开始
    SettingsDragStarted,
    /// 文件管理器面板拖拽开始
    FileManagerDragStarted,
    /// 分割条拖拽开始
    SplitDragStarted,
    /// 鼠标指针移动
    ///
    /// # 参数
    /// - x 坐标
    /// - y 坐标
    PointerMoved(f32, f32),
    /// 系统拖入的文件悬停在窗口内
    HoveredFilePath(String),
    /// 未由文件树消费的原生投递。
    DroppedFilePath(String),
    /// 系统拖入的文件离开窗口
    HoveredFilesLeft,
    /// 窗口大小改变
    ///
    /// # 参数
    /// - 新的宽度
    /// - 新的高度
    WindowResized(iced::window::Id, f32, f32),
    #[cfg(windows)]
    WindowsTitleBar(iced::window::Id, desktop_platform::windows_title_bar::Insets),
    #[cfg(windows)]
    WindowsTitleBarRescaled(iced::window::Id),
    /// 窗口关闭完成
    WindowClosed(iced::window::Id),
    /// 窗口获得焦点
    WindowFocused(iced::window::Id),
    /// 窗口失去焦点
    WindowUnfocused(iced::window::Id),
    /// 全屏布局稳定完成
    FullscreenLayoutSettled,
    /// 窗口位置移动
    ///
    /// # 参数
    /// - 新的 x 坐标
    /// - 新的 y 坐标
    WindowMoved(iced::window::Id, f32, f32),
    /// 全局未捕获键盘按下事件
    GlobalKeyPressed(iced::keyboard::Key, iced::keyboard::Modifiers),
    CreateProjectTaskShortcut(iced::window::Id),
    TraverseFormFocus(iced::window::Id, bool),
    /// 返回首页
    GoHome,
    /// 选择应用主题
    ///
    /// # 参数
    /// - 选中的主题实例
    AppThemeSelected(Theme),
    /// 打开终端按钮按下
    OpenTerminalPressed,
    /// 窗口拖拽区域按下（用于自定义标题栏拖拽）
    WindowDragPressed,
    /// 选中指定标签页
    ///
    /// # 参数
    /// - 标签页标识
    TabSelected(String),
    /// 关闭指定标签页
    ///
    /// # 参数
    /// - 标签页标识
    TabClosed(String),
    CloseTabs(String, desktop_navigation::panel::tabs::TabCloseScope),
    MoveTab(String, String),
    RenameTab(crate::app::main_tabs::Rename),
    MoveResourceTabToPanel(u64),
    TabContextMenu(Option<(String, iced::Point)>),
    /// 菜单项悬停
    ///
    /// # 参数
    /// - 悬停的菜单类型
    MenuHovered(MenuType),
    /// 标签页悬停状态改变
    ///
    /// # 参数
    /// - 悬停的标签页标识，None 表示无悬停
    TabHovered(Option<String>),
    /// 打开应用中心
    OpenApps,
    #[cfg(not(target_arch = "wasm32"))]
    OpenFileEditor,
    /// 打开知识库工作台
    OpenKnowledge,
    /// 打开 Dify 工作流无限画布工具
    OpenWorkflowTool,
    /// 打开任务工作流管理面板
    OpenWorkflowManager,
    OpenThirdPartyAgents,
    /// 打开最近使用的应用
    AppsOpenMostRecent,
    /// 应用中心搜索内容改变
    ///
    /// # 参数
    /// - 新的搜索关键词
    AppsSearchChanged(String),
    /// 在 Web 视图中打开指定 URL
    ///
    /// # 参数
    /// - 要打开的 URL
    OpenWebUrl(String),
    /// 在 Web 视图中打开指定 URL 并设置标题
    ///
    /// # 参数
    /// - URL
    /// - 页面标题
    OpenWebUrlWithTitle(String, String),
    /// 在外部浏览器中打开指定 URL
    ///
    /// # 参数
    /// - 要打开的 URL
    OpenUrlExternal(String),
    /// 切换 Web 链接菜单的显示/隐藏
    ToggleWebLinksMenu,
    /// 选择顶栏网关服务弹窗标签页
    GatewayServicesTabSelected(TopBarGatewayTab),
    /// Web 书签标题输入改变
    ///
    /// # 参数
    /// - 新的标题内容
    WebBookmarkTitleChanged(String),
    /// Web 书签 URL 输入改变
    ///
    /// # 参数
    /// - 新的 URL 内容
    WebBookmarkUrlChanged(String),
    /// Web 书签宽度输入改变
    ///
    /// # 参数
    /// - 新的宽度值（字符串形式）
    WebBookmarkWidthChanged(String),
    /// Web 书签高度输入改变
    ///
    /// # 参数
    /// - 新的高度值（字符串形式）
    WebBookmarkHeightChanged(String),
    /// 保存新增的 Web 书签
    WebBookmarkAddSave,
    /// 取消新增 Web 书签
    WebBookmarkAddCancel,
    /// 开始编辑指定索引的 Web 书签
    ///
    /// # 参数
    /// - 书签在列表中的索引
    WebBookmarkEditStart(usize),
    /// 编辑中的 Web 书签标题改变
    ///
    /// # 参数
    /// - 新的标题内容
    WebBookmarkEditTitleChanged(String),
    /// 编辑中的 Web 书签 URL 改变
    ///
    /// # 参数
    /// - 新的 URL 内容
    WebBookmarkEditUrlChanged(String),
    /// 编辑中的 Web 书签宽度改变
    ///
    /// # 参数
    /// - 新的宽度值（字符串形式）
    WebBookmarkEditWidthChanged(String),
    /// 编辑中的 Web 书签高度改变
    ///
    /// # 参数
    /// - 新的高度值（字符串形式）
    WebBookmarkEditHeightChanged(String),
    /// 编辑中的 Web 书签 Cookie 配置改变
    ///
    /// # 参数
    /// - 文本编辑器的操作动作
    WebBookmarkEditCookieConfigsChanged(iced::widget::text_editor::Action),
    /// 向编辑中的 Web 书签 Cookie 配置编辑器插入示例内容
    WebBookmarkEditCookieConfigsInsertExample,
    /// 保存编辑中的 Web 书签
    WebBookmarkEditSave,
    /// 取消编辑 Web 书签
    WebBookmarkEditCancel,
    /// 删除指定索引的 Web 书签
    ///
    /// # 参数
    /// - 书签在列表中的索引
    WebBookmarkRemove(usize),
    /// 在 Web 视图中打开 URL，并设置标题和窗口尺寸
    ///
    /// # 参数
    /// - URL
    /// - 页面标题
    /// - 可选的窗口宽度
    /// - 可选的窗口高度
    OpenWebUrlWithTitleAndSize(String, String, Option<i32>, Option<i32>),
    /// 窗口关闭请求（用户点击关闭按钮）
    CloseRequested(iced::window::Id),
    /// 有界关机清理已经完成或超时
    ShutdownFinished,
    /// 使用量统计中的模型信息加载完成
    ///
    /// # 参数
    /// - 加载的模型信息，None 表示加载失败或无数据
    /// 使用量步骤展开/折叠切换
    ///
    /// # 参数
    /// - 步骤索引
    UsageStepToggled(u32),
    /// 按稳定 turn 身份展开或折叠使用量步骤。
    UsageTurnStepToggled(String, u32),
    /// 使用量步骤原始 LLM 载荷加载完成
    ///
    /// # 参数
    /// - 会话 ID
    /// - 步骤索引
    /// - 原始载荷读取结果
    UsageStepRawLoaded(String, u32, Result<Option<serde_json::Value>, String>),
    /// 按稳定 turn 身份完成原始 LLM 载荷加载。
    UsageTurnStepRawLoaded(String, String, u32, Result<Option<serde_json::Value>, String>),
    /// 打开使用量步骤原始记录弹窗
    ///
    /// # 参数
    /// - 步骤索引
    UsageStepRawOpen(u32),
    /// 按稳定 turn 身份打开使用量步骤原始记录弹窗。
    UsageTurnStepRawOpen(String, u32),
    /// 关闭使用量步骤原始记录弹窗
    UsageStepRawClose,
    UsageCenter(crate::app::views::usage::center::Event),
    /// 打开聊天中点击的绝对路径。
    OpenChatPath(String),
    ChatPathKindResolved {
        path: String,
        result: Result<vw_api_file::file::FileNodeKind, String>,
    },
    /// 在系统文件管理器中打开指定路径
    ///
    /// # 参数
    /// - 要打开的文件系统路径
    OpenPathInFinder(String),
    /// 数据网关完成文件管理器定位。
    PathRevealFinished {
        path: String,
        result: Result<(), String>,
    },
    /// 使用首选外部应用打开项目
    OpenProjectInExternalPreferred,
    /// 使用指定外部应用打开项目
    ///
    /// # 参数
    /// - 外部应用标识
    OpenProjectInExternalWith(ExternalOpenApp),
    /// 复制项目路径到剪贴板
    CopyProjectPath,
    /// 从快照重放会话
    ///
    /// # 参数
    /// - 快照文件路径
    ReplaySessionFromSnapshot(String),
}

/// 处理视图交互，并将面板、布局和主题消息分发到对应子模块。
pub fn update(app: &mut App, message: ViewMessage) -> Task<Message> {
    if matches!(&message, ViewMessage::WindowResized(id, _, _) | ViewMessage::WindowUnfocused(id)
        if app.main_window_id == Some(*id))
    {
        app.navigation_panels.tab_context_menu = None;
    }
    if matches!(&message,
        ViewMessage::WorkspaceModeSelected(_) | ViewMessage::WorkProjectHome
        | ViewMessage::ToggleSystemSettings | ViewMessage::TaskPetOpenSettings
        | ViewMessage::OpenAcpSettings | ViewMessage::OpenAgentManagement(_) | ViewMessage::OpenCron | ViewMessage::OpenProjects | ViewMessage::OpenSystemSettingsTab(_)
        | ViewMessage::OpenSystemSettingsTarget(_)
        | ViewMessage::OpenSystemSettingsModelDetail(_, _)
        | ViewMessage::GoHome | ViewMessage::TabSelected(_) | ViewMessage::TabClosed(_)
        | ViewMessage::CloseTabs(..) | ViewMessage::MoveResourceTabToPanel(_)) {
        app.usage_center.close();
        app.apps_catalog.external_sessions.cancel_reader();
        app.navigation_tabs.home_recent_project_menu = None;
    }

    if app.pet_state.task_pet_size_draft.is_some()
        && matches!(
            &message,
            ViewMessage::TaskPetAvatarSelected(_)
                | ViewMessage::TaskPetAvatarCycle
                | ViewMessage::TaskPetScaleChanged(_)
                | ViewMessage::TaskPetDragStarted
                | ViewMessage::TaskPetShowWindow
                | ViewMessage::TaskPetHideWindow
                | ViewMessage::TaskPetToggleWindow
                | ViewMessage::TaskPetWriteMessage
                | ViewMessage::TaskPetComposerSubmit
                | ViewMessage::TaskPetProjectMenuToggle
                | ViewMessage::TaskPetProjectSelected(_)
                | ViewMessage::TaskPetStartVoice
                | ViewMessage::TaskPetToggleReminders
                | ViewMessage::TaskPetExpandReminders
                | ViewMessage::TaskPetOpenReminder(_)
                | ViewMessage::TaskPetToggleCollapsed
                | ViewMessage::TaskPetContextMenuOpened(_, _)
                | ViewMessage::TaskPetReplyPressed(_)
                | ViewMessage::TaskPetReplySubmit
                | ViewMessage::TaskPetItemClicked(_)
                | ViewMessage::TaskPetRemove(_)
                | ViewMessage::TaskPetStop(_)
                | ViewMessage::TaskPetRestoreReminder
                | ViewMessage::TaskPetReplyClose
        )
    {
        return Task::none();
    }

    let sync_work_browser = matches!(
        &message,
        ViewMessage::WorkspaceModeSelected(_)
            | ViewMessage::WorkResourceModeSelected(_)
            | ViewMessage::ResourceTab(crate::app::resource_tabs::Event::Promote(_))
            | ViewMessage::Subagents(crate::app::subagents::Event::Open(_) | crate::app::subagents::Event::OpenRoster)
            | ViewMessage::ToggleWorkspacePanel
            | ViewMessage::WorkSidebarToggled
            | ViewMessage::WorkProjectHome
            | ViewMessage::WorkSplitRatioChanged(_)
            | ViewMessage::WorkResourceFullscreenToggled
            | ViewMessage::WorkResourceHalfFullscreenToggled
            | ViewMessage::ToggleSystemSettings
            | ViewMessage::TaskPetOpenSettings
            | ViewMessage::OpenAcpSettings
            | ViewMessage::OpenAgentManagement(_)
            | ViewMessage::OpenCron
            | ViewMessage::OpenProjects
            | ViewMessage::OpenSystemSettingsTab(_)
            | ViewMessage::OpenSystemSettingsTarget(_)
            | ViewMessage::OpenSystemSettingsModelDetail(_, _)
            | ViewMessage::GoHome
            | ViewMessage::TabSelected(_)
            | ViewMessage::TabClosed(_)
            | ViewMessage::CloseTabs(..)
            | ViewMessage::MoveResourceTabToPanel(_)
            | ViewMessage::OpenUsage
            | ViewMessage::WindowResized(_, _, _)
            | ViewMessage::WindowMoved(_, _, _)
            | ViewMessage::WindowFocused(_)
            | ViewMessage::WindowUnfocused(_)
            | ViewMessage::FullscreenLayoutSettled
            | ViewMessage::WorkBrowserRuntimeTick
    ) || matches!(
        &message,
        ViewMessage::ToggleTerminalPanel if app.navigation_mode.workspace_mode == crate::app::state::WorkspaceMode::Work
    ) || matches!(
        &message,
        ViewMessage::PointerMoved(_, _)
            if app.layout_drag.dragging_work_sidebar || app.navigation_workspace.dragging_work_split
    ) || matches!(
        &message,
        ViewMessage::LayoutSelected(_)
        | ViewMessage::MobileDrawerToggled
        | ViewMessage::MobileBack
        | ViewMessage::MobileChat
        | ViewMessage::MobileSettings
        | ViewMessage::MobileMine
        | ViewMessage::MobileSettingsTab(_)
        | ViewMessage::MobileProjectSelected(_)
        | ViewMessage::MobileSessionSelected(_, _)
        | ViewMessage::MobileNewSession(_)
        | ViewMessage::GlobalMouseReleased
            if app.layout_drag.dragging_work_sidebar || app.navigation_workspace.dragging_work_split
    );
    let task = match message {
        ViewMessage::Subagents(event) => crate::app::subagents::update(app, event),
        ViewMessage::MobileBack
            if app.navigation_tabs.screen == crate::app::Screen::Project
                && !app.mobile_layout.drawer_open
                && !app.mobile_layout.mine_open
                && !app.navigation_panels.show_system_settings
                && crate::app::subagents::separate_visible(app) =>
        {
            crate::app::subagents::update(app, crate::app::subagents::Event::Close)
        }
        ViewMessage::HomeRecentProjectSearchToggled => {
            app.navigation_tabs.home_recent_project_menu = None;
            let search = &mut app.navigation_tabs.home_recent_project_search;
            if search.take().is_some() {
                Task::none()
            } else {
                *search = Some(String::new());
                iced::widget::operation::focus(
                    desktop_navigation::views::home::recent::SEARCH_INPUT_ID,
                )
            }
        }
        ViewMessage::HomeRecentProjectSearchChanged(query) => {
            app.navigation_tabs.home_recent_project_menu = None;
            if let Some(search) = &mut app.navigation_tabs.home_recent_project_search {
                *search = query;
            }
            Task::none()
        }
        ViewMessage::HomeRecentProjectMenu(event) => {
            use desktop_navigation::views::home::recent::{ProjectMenuAction, ProjectMenuMessage};

            let menu = &mut app.navigation_tabs.home_recent_project_menu;
            match event {
                ProjectMenuMessage::Open(path, point) => {
                    *menu = Some((path, point));
                    Task::none()
                }
                ProjectMenuMessage::Close => {
                    *menu = None;
                    Task::none()
                }
                ProjectMenuMessage::Action(action) => {
                    let Some((path, _)) = menu.take() else {
                        return Task::none();
                    };
                    if !app.workspace_state.recent_projects.contains(&path) {
                        return Task::none();
                    }
                    let message = match action {
                        ProjectMenuAction::Edit => super::ProjectMessage::ProjectEditOpened(path),
                        ProjectMenuAction::CopyPath => {
                            super::ProjectMessage::ProjectCopyPathPressed(path)
                        }
                        ProjectMenuAction::OpenDirectory => {
                            super::ProjectMessage::RecentRevealPressed(path)
                        }
                        ProjectMenuAction::Delete => super::ProjectMessage::RecentRemovePressed(path),
                        ProjectMenuAction::TogglePin => {
                            use crate::app::project_order::{self, ProjectList};
                            return project_order::toggle_pin(
                                app,
                                ProjectList::Page(crate::app::Screen::Home),
                                &path,
                            );
                        }
                    };
                    super::project::update(app, message)
                }
            }
        }
        #[cfg(not(target_arch = "wasm32"))]
        msg @ ViewMessage::WebInstall(_) => panel::update(app, msg),
        #[cfg(not(target_arch = "wasm32"))]
        msg @ ViewMessage::AppUpdatePrepared(_) => panel::update(app, msg),
        #[cfg(not(target_arch = "wasm32"))]
        msg @ ViewMessage::AppUpdateDownloadPrepared(_, _) => panel::update(app, msg),
        ViewMessage::GlobalKeyPressed(key, modifiers) => handle_global_key(app, key, modifiers),
        ViewMessage::CreateProjectTaskShortcut(window) => create_project_task_shortcut(app, window),
        ViewMessage::NavigateHistory(direction, _) => crate::app::page_history::navigate(app, direction),
        ViewMessage::TraverseFormFocus(window, reverse) => {
            #[cfg(not(target_arch = "wasm32"))]
            if app.navigation_tabs.screen == crate::app::Screen::GitWorkbench
                && !app.navigation_panels.show_system_settings
            {
                return if app.main_window_id == Some(window) && app.git_workbench.commit_form_visible() {
                    crate::app::components::git_panel::traverse_commit_focus(reverse)
                } else {
                    Task::none()
                };
            }
            if app.task_pet_window_id == Some(window)
                || app.main_window_id.is_some_and(|id| id != window)
            {
                Task::none()
            } else if app.navigation_panels.show_system_settings {
                crate::app::components::system_settings::traverse_select_focus(reverse)
            } else if app.file_manager.file_manager_show_changes
                && app.git.show_git_diff_summary
                && !app.git.show_git_filter_help_modal
                && !app.git.show_git_custom_diff_modal
                && !app.git.show_git_copy_modal
                && app.git.file_to_discard.is_none()
            {
                crate::app::components::git_panel::traverse_commit_focus(reverse)
            } else {
                Task::none()
            }
        }
        ViewMessage::ActivityAnimationTick => {
            app.advance_status_animation_frame();
            Task::none()
        }
        ViewMessage::TaskPetMotionTick => app.refresh_task_pet_window(),
        ViewMessage::TaskPetToggleWindow => {
            let intent = if app.companion_navigation.task_pet_visible {
                ViewMessage::TaskPetHideWindow
            } else {
                ViewMessage::TaskPetShowWindow
            };
            update(app, intent)
        }
        ViewMessage::TaskPetShowWindow => {
            #[cfg(target_arch = "wasm32")]
            {
                return app.show_localized_toast(crate::app::state::ToastKind::Error, "当前平台不支持独立伙伴窗口", vec![]);
            }
            #[cfg(not(target_arch = "wasm32"))]
            {
                desktop_navigation::panel::companion::update(&mut app.companion_navigation, desktop_navigation::panel::companion::Message::Show);
                let open = sync_task_pet_window(app);
                let focus =
                    app.task_pet_window_id.map_or_else(Task::none, iced::window::gain_focus);
                Task::batch([open.chain(focus), app.save_task_pet_preferences()])
            }
        }
        ViewMessage::TaskPetHideWindow => {
            desktop_navigation::panel::companion::update(&mut app.companion_navigation, desktop_navigation::panel::companion::Message::Hide);
            let stop = companion::hide(app);
            Task::batch([stop, sync_task_pet_window(app), app.save_task_pet_preferences()])
        }
        ViewMessage::CloseRequested(id) if app.task_pet_window_id == Some(id) => {
            update(app, ViewMessage::TaskPetHideWindow)
        }
        ViewMessage::WindowClosed(id) if app.task_pet_window_id == Some(id) => {
            app.task_pet_window_id = None;
            let stop = companion::hide(app);
            Task::batch([stop, sync_task_pet_window(app)])
        }
        message @ (ViewMessage::TaskPetWriteMessage
        | ViewMessage::TaskPetDockHover(_)
        | ViewMessage::TaskPetComposerChanged(_)
        | ViewMessage::TaskPetComposerSubmit
        | ViewMessage::TaskPetComposerClose
        | ViewMessage::TaskPetProjectMenuToggle
        | ViewMessage::TaskPetProjectMenuClose
        | ViewMessage::TaskPetProjectQueryChanged(_)
        | ViewMessage::TaskPetProjectSelected(_)
        | ViewMessage::TaskPetStartVoice
        | ViewMessage::TaskPetVoiceMic
        | ViewMessage::TaskPetVoiceOrb(_)
        | ViewMessage::TaskPetToggleReminders
        | ViewMessage::TaskPetExpandReminders
        | ViewMessage::TaskPetOpenReminder(_)) => companion::update(app, message),
        ViewMessage::WindowUnfocused(id) if app.task_pet_window_id == Some(id) => {
            companion::blur(app);
            Task::none()
        }
        ViewMessage::TaskPetContextMenuOpened(x, y) => {
            desktop_navigation::panel::companion::update(&mut app.companion_navigation, desktop_navigation::panel::companion::Message::OpenContext(x, y));
            Task::none()
        }
        ViewMessage::TaskPetContextMenuClosed => {
            desktop_navigation::panel::companion::update(&mut app.companion_navigation, desktop_navigation::panel::companion::Message::CloseContext);
            Task::none()
        }
        ViewMessage::TaskPetToggleCollapsed => {
            desktop_navigation::panel::companion::update(&mut app.companion_navigation, desktop_navigation::panel::companion::Message::CloseContext);
            app.toggle_task_pet_collapsed();
            app.pet_state.controls.reminders_open = !app.pet_state.task_pet_collapsed;
            Task::none()
        }
        ViewMessage::TaskPetDragStarted => {
            app.pet_state.controls.close_composer();
            if let Some(window_id) = app.task_pet_window_id {
                app.pulse_task_pet_motion();
                iced::window::drag(window_id)
            } else {
                app.start_task_pet_drag();
                Task::none()
            }
        }
        ViewMessage::TaskPetRobotHover(hovered) => {
            app.set_task_pet_robot_hovered(hovered);
            Task::none()
        }
        ViewMessage::TaskPetOpenSettings => {
            desktop_navigation::panel::companion::update(&mut app.companion_navigation, desktop_navigation::panel::companion::Message::CloseContext);
            app.general_settings.general_settings_tab = crate::app::state::GeneralSettingsTab::Companion;
            app.navigation_panels.prepare_companion_settings();
            let open = update(
                app,
                ViewMessage::OpenSystemSettingsTab(
                    crate::app::components::system_settings::SystemTab::General,
                ),
            );
            let focus = app.main_window_id.map_or_else(Task::none, |id| {
                iced::window::set_mode(id, iced::window::Mode::Windowed)
                    .chain(iced::window::gain_focus(id))
            });
            Task::batch([open, focus])
        }
        ViewMessage::TaskPetSizeOpen => {
            if !desktop_task_board::task_pet::window::open_size(
                &mut app.pet_state.task_pet_size_draft, &mut app.pet_state.task_pet_dragging, app.pet_state.task_pet_scale,
            ) { return Task::none(); }
            update(app, ViewMessage::TaskPetOpenSettings)
        }
        ViewMessage::TaskPetSizePreview(scale) => {
            match desktop_task_board::task_pet::window::preview_size(
                &mut app.pet_state.task_pet_size_draft, app.task_pet_size_pending.is_some(),
                app.pet_state.task_pet_avatar_kind, scale,
            ) {
                Ok(true) => app.refresh_task_pet_window(),
                Ok(false) => Task::none(),
                Err(error) => app.show_error_toast(error),
            }
        }
        ViewMessage::TaskPetSizeReset => update(app, ViewMessage::TaskPetSizePreview(1.0)),
        ViewMessage::TaskPetSizeCancel => {
            if !desktop_task_board::task_pet::window::cancel_size(
                &mut app.pet_state.task_pet_size_draft, app.task_pet_size_pending.is_some(),
            ) { return Task::none(); }
            app.refresh_task_pet_window()
        }
        ViewMessage::TaskPetSizeSave => {
            use desktop_task_board::task_pet::window::{size_save, SizeSave};
            match size_save(app.pet_state.task_pet_size_draft, app.task_pet_size_pending.is_some(), app.pet_state.task_pet_scale) {
                SizeSave::Idle => Task::none(),
                SizeSave::Cancel => update(app, ViewMessage::TaskPetSizeCancel),
                SizeSave::Save(scale) => app.save_task_pet_size(scale),
            }
        }
        ViewMessage::TaskPetSizeSaved(scope, result) => {
            if app.task_pet_size_pending.as_ref() == Some(&scope) {
                app.task_pet_size_pending = None;
                desktop_task_board::task_pet::window::commit_size(&mut app.pet_state.task_pet_size_draft, &mut app.pet_state.task_pet_scale, result.is_ok());
            }
            app.desktop_preferences_saved(scope, result)
        }
        ViewMessage::TaskPetAvatarCycle => {
            app.cycle_task_pet_avatar();
            app.save_task_pet_preferences()
        }
        ViewMessage::TaskPetAvatarSelected(avatar) => {
            app.pet_state.task_pet_avatar_kind = avatar;
            app.save_task_pet_preferences()
        }
        ViewMessage::TaskPetScaleChanged(scale) => match app.set_task_pet_scale(scale) {
            Ok(()) => app.save_task_pet_preferences(),
            Err(error) => app.show_error_toast(error),
        },
        ViewMessage::TaskPetItemClicked(request_id) => {
            if let Some(session_id) = app.task_pet_item_clicked(request_id) {
                open_task_pet_session(app, session_id)
            } else {
                Task::none()
            }
        }
        ViewMessage::TaskPetRemove(request_id) => {
            app.dismiss_task_pet_item(request_id);
            Task::none()
        }
        ViewMessage::TaskPetStop(request_id) => {
            let Some(session_id) = app.find_session_by_request_id(request_id) else {
                return Task::none();
            };
            if !app.get_session_runtime(&session_id).request_lifecycle.is_requesting {
                return Task::none();
            }
            crate::app::message::chat::stream::stop_agent_stream(app, &session_id)
        }
        ViewMessage::TaskPetRestoreReminder => {
            app.companion_navigation.task_pet_context_menu_pos = None;
            app.restore_task_pet_reminder();
            Task::none()
        }
        ViewMessage::TaskPetHover(request_id) => {
            app.set_task_pet_hovered(request_id);
            Task::none()
        }
        ViewMessage::TaskPetHoverExited(request_id) => {
            if app.pet_state.task_pet_hovered_request_id == Some(request_id) {
                app.set_task_pet_hovered(None);
            }
            Task::none()
        }
        ViewMessage::TaskPetReplyPressed(request_id) => {
            app.pet_state.controls.close_composer();
            app.open_task_pet_reply(request_id);
            iced::widget::operation::focus(desktop_task_board::task_pet::reply_id())
        }
        ViewMessage::TaskPetReplyInputChanged(value) => {
            app.update_task_pet_reply_input(value);
            Task::none()
        }
        ViewMessage::TaskPetReplyClose => {
            app.pet_state.task_pet_reply_request_id = None;
            app.pet_state.task_pet_reply_input.clear();
            Task::none()
        }
        ViewMessage::TaskPetReplySubmit => {
            let Some((session_id, input)) = app.take_task_pet_reply() else {
                return Task::none();
            };
            Task::done(Message::Chat(crate::app::message::ChatMessage::SendToSession {
                session_id,
                input,
            }))
        }
        ViewMessage::OpenProjects => {
            use crate::app::{AppTab, Screen};

            const TAB_ID: &str = "projects";
            if !app.navigation_tabs.open_tabs.iter().any(|tab| tab.id == TAB_ID) {
                let i18n = desktop_i18n::I18n::new(app.general_settings.desktop_locale);
                app.navigation_tabs.open_tabs.push(AppTab {
                    id: TAB_ID.into(),
                    title: i18n.__("项目管理").into(),
                    screen: Screen::Projects,
                    project_path: None,
                });
            }
            app.navigation_tabs.active_tab_id = Some(TAB_ID.into());
            app.navigation_tabs.screen = Screen::Projects;
            app.navigation_panels.show_system_settings = false;
            app.mobile_layout.drawer_open = false;
            app.mobile_layout.mine_open = false;
            Task::batch([
                crate::app::message::project_worktrees::activate(app),
                #[cfg(not(target_arch = "wasm32"))]
                crate::app::workbench_projects::refresh_catalog(app, true),
            ])
        }
        ViewMessage::OpenCron => crate::app::message::settings::open_cron_page(app),
        ViewMessage::OpenAgentManagement(page) =>
            crate::app::message::settings::open_agent_management(app, page),
        ViewMessage::OpenAcpSettings =>
            crate::app::message::settings::open_agent_management(
                app,
                Some(desktop_ui_controls::settings_navigation::AgentManagementPage::Acp),
            ),
        ViewMessage::ToggleSettingsPanel
        | ViewMessage::ProjectFileNewSession
        | ViewMessage::NewSessionWorkspaceResolved { .. }
        | ViewMessage::ProjectFileNewProject
        | ViewMessage::ProjectFileShowSessions
        | ViewMessage::ProjectFileShowProjects
        | ViewMessage::ProjectFileSaveAll
        | ViewMessage::ToggleSystemSettings
        | ViewMessage::OpenSystemSettingsTab(_)
        | ViewMessage::OpenSystemSettingsTarget(_)
        | ViewMessage::OpenSystemSettingsModelDetail(_, _)
        | ViewMessage::ToggleAboutModal
        | ViewMessage::RestartApp
        | ViewMessage::RestartAppFinished(_)
        | ViewMessage::InstallCliTool
        | ViewMessage::RunInstallCliTool
        | ViewMessage::CheckCliToolUpdate
        | ViewMessage::CliCommandsTabSelected(_)
        | ViewMessage::CheckCliToolUpdateFinished(..)
        | ViewMessage::OpenAppUpdateModal
        | ViewMessage::AppUpdateAutomation(_)
        | ViewMessage::CheckAppUpdate
        | ViewMessage::AutoCheckAppUpdate
        | ViewMessage::AutoCheckAppUpdateFinished(..)
        | ViewMessage::SkipAppUpdate
        | ViewMessage::SkipAppUpdateSaved(..)
        | ViewMessage::CheckAppUpdateFinished(..)
        | ViewMessage::AppUpdateSourceSelected(_)
        | ViewMessage::AppUpdateSourceSaved(_)
        | ViewMessage::OpenAppInstaller
        | ViewMessage::OpenAppInstallerDirectory
        | ViewMessage::AppInstallerDirectoryOpened(_)
        | ViewMessage::CancelAppUpdate
        | ViewMessage::RunAppUpdate
        | ViewMessage::AppUpdateProgressTick
        | ViewMessage::AppUpdateFinished(_)
        | ViewMessage::InstallCliToolFinished(_)
        | ViewMessage::CloseInstallCliModal
        | ViewMessage::OpenUsage
        | ViewMessage::ToggleMenu(_)
        | ViewMessage::MenuAction(_)
        | ViewMessage::ToggleModelPopover
        | ViewMessage::ToggleInputModelProvider(_)
        | ViewMessage::ToggleModePopover
        | ViewMessage::ToggleWorkspaceModePopover
        | ViewMessage::CloseWorkspaceModePopover
        | ViewMessage::WorkspaceModeSelected(_)
        | ViewMessage::ToggleFilePopover
        | ViewMessage::SelectFileMenuSection(_)
        | ViewMessage::ToggleAcpPopover
        | ViewMessage::ToggleUsagePopover
        | ViewMessage::ToggleSendModePopover
        | ViewMessage::ToggleSessionActionsPopover
        | ViewMessage::ToggleExecutorPopover
        | ViewMessage::ClosePopovers
        | ViewMessage::CloseModelPopover
        | ViewMessage::CloseModePopover
        | ViewMessage::CloseFilePopover
        | ViewMessage::CloseAcpPopover
        | ViewMessage::CloseUsagePopover
        | ViewMessage::CloseSendModePopover
        | ViewMessage::CloseExecutorPopover
        | ViewMessage::ModelPopoverHoverChanged(_)
        | ViewMessage::GoHome
        | ViewMessage::AutoMaxToggled(_)
        | ViewMessage::WorkResourceModeSelected(_)
        | ViewMessage::ResourceTab(_)
        | ViewMessage::WorkSidebarToggled
        | ViewMessage::WorkProjectHome
        | ViewMessage::WorkSidebarFilterToggled
        | ViewMessage::WorkSidebarFilterClosed
        | ViewMessage::WorkSidebarMoreOpened
        | ViewMessage::WorkSidebarMoreClosed
        | ViewMessage::WorkSidebarProjectNavHovered(_)
        | ViewMessage::WorkSidebarFilterScopeSelected(_)
        | ViewMessage::WorkSidebarFilterStatusSelected(_)
        | ViewMessage::WorkSidebarFilterTimeSelected(_)
        | ViewMessage::WorkSidebarFilterReset
        | ViewMessage::WorkSidebarTabSelected(_)
        | ViewMessage::WorkSidebarLoadMorePressed
        | ViewMessage::WorkSidebarSpaceTasksLoadMorePressed(_)
        | ViewMessage::WorkSpacePickerToggled
        | ViewMessage::WorkSpacePickerClosed
        | ViewMessage::WorkSpacePickerQueryChanged(_)
        | ViewMessage::WorkSplitRatioChanged(_)
        | ViewMessage::WorkResourceFullscreenToggled
        | ViewMessage::WorkResourceHalfFullscreenToggled
        | ViewMessage::WorkSpaceToggled(_)
        | ViewMessage::WorkBrowserAddressChanged(_)
        | ViewMessage::WorkBrowserNavigate
        | ViewMessage::WorkBrowserBack
        | ViewMessage::WorkBrowserForward
        | ViewMessage::WorkBrowserReload
        | ViewMessage::OpenWebviewDownloads
        | ViewMessage::WorkBrowserClose
        | ViewMessage::WorkBrowserRuntimeTick
        | ViewMessage::WorkBrowserViewportChanged(_)
        | ViewMessage::DynamicWorkBrowser(..)
        | ViewMessage::SelectChatSendBehavior(_) => panel::update(app, message),
        #[cfg(not(target_arch = "wasm32"))]
        ViewMessage::WebviewDownloads(event) => {
            crate::app::webview_runtime::download_tab::update(app, event)
        }
        #[cfg(not(target_arch = "wasm32"))]
        ViewMessage::OpenFileEditor => panel::update(app, message),
        ViewMessage::ToggleWorkspacePanel
        | ViewMessage::ToggleGitDiffSummary
        | ViewMessage::ToggleTerminalPanel
        | ViewMessage::HomeAppsBarScrollChanged(_)
        | ViewMessage::HomeAppsBarPrev
        | ViewMessage::HomeAppsBarNext
        | ViewMessage::OpenTerminalPressed
        | ViewMessage::TabSelected(_)
        | ViewMessage::TabClosed(_)
        | ViewMessage::CloseTabs(..)
        | ViewMessage::MoveTab(..)
        | ViewMessage::RenameTab(_)
        | ViewMessage::MoveResourceTabToPanel(_)
        | ViewMessage::TabContextMenu(_)
        | ViewMessage::MenuHovered(_)
        | ViewMessage::TabHovered(_)
        | ViewMessage::OpenApps
        | ViewMessage::OpenKnowledge
        | ViewMessage::OpenWorkflowTool
        | ViewMessage::OpenThirdPartyAgents
        | ViewMessage::OpenWorkflowManager
        | ViewMessage::AppsOpenMostRecent
        | ViewMessage::AppsSearchChanged(_)
        | ViewMessage::OpenWebUrl(_)
        | ViewMessage::OpenWebUrlWithTitle(_, _)
        | ViewMessage::OpenWebUrlWithTitleAndSize(_, _, _, _)
        | ViewMessage::OpenUrlExternal(_)
        | ViewMessage::UsageStepToggled(_)
        | ViewMessage::UsageTurnStepToggled(_, _)
        | ViewMessage::UsageStepRawLoaded(_, _, _)
        | ViewMessage::UsageTurnStepRawLoaded(_, _, _, _)
        | ViewMessage::UsageStepRawOpen(_)
        | ViewMessage::UsageTurnStepRawOpen(_, _)
        | ViewMessage::UsageStepRawClose
        | ViewMessage::UsageCenter(_)
        | ViewMessage::OpenChatPath(_)
        | ViewMessage::ChatPathKindResolved { .. }
        | ViewMessage::OpenPathInFinder(_)
        | ViewMessage::PathRevealFinished { .. }
        | ViewMessage::OpenProjectInExternalPreferred
        | ViewMessage::OpenProjectInExternalWith(_)
        | ViewMessage::CopyProjectPath
        | ViewMessage::ReplaySessionFromSnapshot(_)
        | ViewMessage::ToggleWebLinksMenu
        | ViewMessage::GatewayServicesTabSelected(_)
        | ViewMessage::WebBookmarkTitleChanged(_)
        | ViewMessage::WebBookmarkUrlChanged(_)
        | ViewMessage::WebBookmarkWidthChanged(_)
        | ViewMessage::WebBookmarkHeightChanged(_)
        | ViewMessage::WebBookmarkAddSave
        | ViewMessage::WebBookmarkAddCancel
        | ViewMessage::WebBookmarkEditStart(_)
        | ViewMessage::WebBookmarkEditTitleChanged(_)
        | ViewMessage::WebBookmarkEditUrlChanged(_)
        | ViewMessage::WebBookmarkEditWidthChanged(_)
        | ViewMessage::WebBookmarkEditHeightChanged(_)
        | ViewMessage::WebBookmarkEditCookieConfigsChanged(_)
        | ViewMessage::WebBookmarkEditCookieConfigsInsertExample
        | ViewMessage::WebBookmarkEditSave
        | ViewMessage::WebBookmarkEditCancel
        | ViewMessage::WebBookmarkRemove(_)
        | ViewMessage::CloseRequested(_)
        | ViewMessage::ShutdownFinished => panel::update(app, message),

        ViewMessage::LayoutSelected(_)
        | ViewMessage::MobileDrawerToggled
        | ViewMessage::MobileBack
        | ViewMessage::MobileChat
        | ViewMessage::MobileSettings
        | ViewMessage::MobileMine
        | ViewMessage::MobileSettingsTab(_)
        | ViewMessage::MobileProjectSelected(_)
        | ViewMessage::MobileSessionSelected(_, _)
        | ViewMessage::MobileNewSession(_)
        | ViewMessage::GlobalMouseReleased
        | ViewMessage::GlobalCursorLeft
        | ViewMessage::SettingsDragStarted
        | ViewMessage::FileManagerDragStarted
        | ViewMessage::SplitDragStarted
        | ViewMessage::WorkSidebarDragStarted
        | ViewMessage::WorkSplitDragStarted
        | ViewMessage::HorizontalPaneDragStarted { .. }
        | ViewMessage::PointerMoved(_, _)
        | ViewMessage::DroppedFilePath(_)
        | ViewMessage::HoveredFilePath(_)
        | ViewMessage::HoveredFilesLeft
        | ViewMessage::WindowResized(_, _, _)
        | ViewMessage::WindowClosed(_)
        | ViewMessage::WindowFocused(_)
        | ViewMessage::WindowUnfocused(_)
        | ViewMessage::FullscreenLayoutSettled
        | ViewMessage::WindowMoved(_, _, _)
        | ViewMessage::WindowDragPressed => layout::update(app, message),

        #[cfg(windows)]
        ViewMessage::WindowsTitleBarRescaled(window) => {
            if app.main_window_id == Some(window) {
                crate::app::desktop_lifecycle::windows_title_bar_insets(window)
            } else {
                Task::none()
            }
        }
        #[cfg(windows)]
        ViewMessage::WindowsTitleBar(window, insets) => {
            if app.main_window_id == Some(window) && app.windows_title_bar != insets {
                app.windows_title_bar = insets;
                panel::sync_work_browser(app)
            } else {
                Task::none()
            }
        }
        ViewMessage::AppThemeSelected(_) => theme::update(app, message),
    };

    if sync_work_browser { Task::batch(vec![task, panel::sync_work_browser(app)]) } else { task }
}

fn create_project_task_shortcut(app: &mut App, window: iced::window::Id) -> Task<Message> {
    use desktop_task_board::work_views::WorkProjectTab;

    let board = &app.task_board;
    if app.navigation_tabs.screen != crate::app::Screen::TaskBoard
        || crate::app::views::workflow_manager::active_drawer_path(app).is_some()
        || crate::app::views::task_board::project_access_open(app)
        || app.task_pet_window_id == Some(window)
        || app.main_window_id.is_some_and(|main| main != window)
        || !board.work_project.as_ref().is_some_and(|project| project.tab == WorkProjectTab::Tasks)
        || board.task_board_viewing_logs.is_some() && !board.work_detail_inline
        || board.work_log.is_some()
        || board.task_board_worktree_pixel_office
        || board.task_board_create_modal_open
        || board.task_board_settings_modal_open
        || board.work_view_name_editing
        || board.work_toolbar_menu.is_some()
        || board.work_sidebar_menu.is_some()
        || board.work_search.is_some()
        || board.detail.editor.is_some()
        || board.detail.prompt_draft.is_some()
        || board.detail.deleting_comment.is_some()
        || board.detail.issue_link_draft.is_some()
        || board.detail.has_time_tracking_dialog()
        || board.detail.subtasks.menu == Some(desktop_task_board::detail::subtasks::Menu::Delete)
        || board.task_board_context_menu.is_some()
        || board.bulk_catalog_open.is_some()
        || app.navigation_panels.show_system_settings
        || app.navigation_panels.show_about_modal
        || app.navigation_panels.active_menu.is_some()
        || app.account.menu_open
        || app.account.details_open
        || app.search.show_search_overlay
        || app.project_editor.project_edit_path.is_some()
        || app.session_state.question_modal_request.is_some()
        || app.session_state.permission_modal_request.is_some()
    {
        return Task::none();
    }
    #[cfg(not(target_arch = "wasm32"))]
    if crate::app::webview_runtime::overlay_obscures_webview(app, false)
        || crate::app::cli_workbench::terminal_panel_visible(app)
        || app.workbench_projects.has_remove_confirmation()
        || app.workbench_projects.new_project.is_some()
    {
        return Task::none();
    }
    #[cfg(target_arch = "wasm32")]
    if app.notification_state.notifications_expanded
        || app.pet_state.task_pet_size_draft.is_some()
        || app.skills_settings.plugin_install.is_some()
        || app.workspace_state.recent_project_remove_confirm_path.is_some()
        || app.file_tree_interaction.file_tree_pending_delete.is_some()
        || app.session_state.session_rename_id.is_some()
        || app.main_tabs.rename.is_some()
    {
        return Task::none();
    }
    let Some(path) = app.navigation_tabs.project_path.clone() else {
        return Task::none();
    };
    crate::app::message::task_board::update(
        app,
        crate::app::message::TaskBoardMessage::CreateTaskInProject(path),
    )
}

fn handle_global_key(
    app: &mut App,
    key: iced::keyboard::Key,
    modifiers: iced::keyboard::Modifiers,
) -> Task<Message> {
    if key == iced::keyboard::Key::Named(iced::keyboard::key::Named::Escape)
        && app.pet_state.controls.composer
    {
        if app.pet_state.controls.project_query.is_some() {
            return companion::update(app, ViewMessage::TaskPetProjectMenuClose);
        }
        companion::blur(app);
        return Task::none();
    }
    if app.pet_state.task_pet_size_draft.is_some() {
        return if key == iced::keyboard::Key::Named(iced::keyboard::key::Named::Escape) {
            update(app, ViewMessage::TaskPetSizeCancel)
        } else {
            Task::none()
        };
    }
    #[cfg(not(target_arch = "wasm32"))]
    if key == iced::keyboard::Key::Named(iced::keyboard::key::Named::Escape)
        && crate::app::digital_employees::is_fullscreen(app)
    {
        return crate::app::digital_employees::exit_fullscreen(app);
    }
    if app.navigation_tabs.screen == crate::app::Screen::WorkflowTool {
        if let Some(workflow_message) =
            workflow_key_message(&key, modifiers, app.workflow_state.selected_node_id.is_some())
        {
            return crate::apps::workflow::update(app, workflow_message);
        }
    }

    #[cfg(not(target_arch = "wasm32"))]
    if let Some(message) = crate::app::resource_tabs::shortcut(app, &key, modifiers) {
        return Task::done(message);
    }

    if modifiers == iced::keyboard::Modifiers::CTRL
        && matches!(&key, iced::keyboard::Key::Character(c) if c.eq_ignore_ascii_case("p"))
    {
        use crate::app::Screen;
        #[cfg(not(target_arch = "wasm32"))]
        if app.navigation_tabs.screen == Screen::GitWorkbench
            && let Some(message) = app.git_workbench.file_picker_message()
        {
            return Task::done(message);
        }
        if app.navigation_tabs.screen == Screen::Preview
            || (app.navigation_tabs.screen == Screen::Project
                && crate::app::views::project::work_resources::preview_visible(app))
        {
            return crate::app::message::search::update(
                app,
                crate::app::message::SearchMessage::OpenFiles(desktop_search::FileTarget::Preview),
            );
        }
    }

    if let Some(message) = global_command_message(&key, modifiers) {
        if matches!(message, Message::Search(crate::app::message::SearchMessage::Open)) {
            if crate::app::views::workflow_manager::active_drawer_path(app).is_some()
                || crate::app::views::task_board::project_access_open(app)
            {
                return Task::none();
            }
            #[cfg(not(target_arch = "wasm32"))]
            if app.workbench_projects.new_project.is_some()
                && crate::app::project_order::ProjectList::Page(crate::app::Screen::TaskBoard).is_visible(app)
            {
                return Task::none();
            }
        }
        return Task::done(message);
    }

    Task::none()
}

use desktop_workflow_ui::shortcuts::workflow_key_message;

fn global_command_message(
    key: &iced::keyboard::Key,
    modifiers: iced::keyboard::Modifiers,
) -> Option<Message> {
    use desktop_navigation::view_layout::{GlobalCommand, global_command};
    global_command(key, modifiers).map(|command| match command {
        GlobalCommand::Search => Message::Search(crate::app::message::SearchMessage::Open),
        GlobalCommand::Copy => Message::CopyShortcut,
    })
}

#[cfg(test)]
mod tests;

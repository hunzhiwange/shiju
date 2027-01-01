use crate::app::{
    App, Message,
    state::{
        ChatSendBehavior, CustomSectionTarget, ExternalOpenApp, ModelPopoverHover, TaskStatusGroup,
        TopBarGatewayTab, WorkResourceMode, WorkSidebarFilterScope, WorkSidebarFilterStatus,
        WorkSidebarFilterTime, WorkSidebarTab, WorkspaceMode,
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
            let (id, open) =
                iced::window::open(task_pet_window_settings(size, app.pet_state.task_pet_position));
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
        app.navigation_tabs.show_project();
        app.navigation_panels.focus_chat();
        return Task::none();
    }

    let path = app.known_session_directory(&session_id).unwrap_or_default();
    Task::done(Message::Project(Box::new(
        crate::app::message::project::ProjectMessage::OpenProjectSessionPressed(path, session_id),
    )))
}

pub use desktop_navigation::components::top_bar::menus::MenuType;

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
    ToggleSettingsPanel,
    ProjectFileNewSession,
    NewSessionWorkspaceResolved {
        gateway_user_generation: u64,
        navigation_generation: u64,
        screen: crate::app::Screen,
        result: Result<String, String>,
    },
    ProjectFileNewProject,
    ProjectFileShowSessions,
    ProjectFileShowProjects,
    ProjectFileSaveAll,
    ToggleSystemSettings,
    OpenAcpSettings,
    OpenAgentManagement(Option<desktop_ui_controls::settings_navigation::AgentManagementPage>),
    OpenCron,
    OpenProjects,
    OpenSystemSettingsTab(crate::app::components::system_settings::SystemTab),
    OpenSystemSettingsTarget(desktop_settings_shell::search::SystemSettingsSearchTarget),
    OpenSystemSettingsModelDetail(String, String),
    ToggleAboutModal,
    RestartApp,
    RestartAppFinished(Result<(), String>),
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
    AppUpdateDownloadPrepared(
        u64,
        Result<crate::app::installer_update::PreparedDesktopUpdate, String>,
    ),
    CancelAppUpdate,
    OpenAppInstaller,
    OpenAppInstallerDirectory,
    AppInstallerDirectoryOpened(Result<(), String>),
    RunAppUpdate,
    AppUpdateProgressTick,
    AppUpdateFinished(Result<String, String>),
    InstallCliToolFinished(
        Result<desktop_i18n::format::Message, desktop_update::cli_install::InstallError>,
    ),
    CloseInstallCliModal,
    OpenUsage,
    ActivityAnimationTick,
    TaskPetMotionTick,
    TaskPetToggleWindow,
    TaskPetShowWindow,
    TaskPetHideWindow,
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
    TaskPetContextMenuOpened(f32, f32),
    TaskPetContextMenuClosed,
    TaskPetToggleCollapsed,
    TaskPetDragStarted,
    TaskPetRobotHover(bool),
    TaskPetAvatarCycle,
    TaskPetOpenSettings,
    TaskPetAvatarSelected(crate::app::state::TaskPetAvatarKind),
    TaskPetScaleChanged(f32),
    TaskPetSizeOpen,
    TaskPetSizePreview(f32),
    TaskPetSizeReset,
    TaskPetSizeCancel,
    TaskPetSizeSave,
    TaskPetSizeSaved(crate::app::config::PreferencesScope, Result<(), String>),
    TaskPetItemClicked(u64),
    TaskPetRemove(u64),
    TaskPetStop(u64),
    TaskPetRestoreReminder,
    TaskPetHover(Option<u64>),
    TaskPetHoverExited(u64),
    TaskPetReplyPressed(u64),
    TaskPetReplyInputChanged(String),
    TaskPetReplySubmit,
    TaskPetReplyClose,
    ToggleMenu(Option<MenuType>),
    MenuAction(Box<Message>),
    ToggleModelPopover,
    ToggleInputModelProvider(String),
    ToggleModePopover,
    ToggleWorkspaceModePopover,
    CloseWorkspaceModePopover,
    WorkspaceModeSelected(WorkspaceMode),
    WorkResourceModeSelected(WorkResourceMode),
    ResourceTab(crate::app::resource_tabs::Event),
    Subagents(crate::app::subagents::Event),
    WorkSidebarToggled,
    WorkProjectHome,
    WorkSidebarFilterToggled,
    WorkSidebarFilterClosed,
    WorkSidebarMoreOpened,
    WorkSidebarMoreClosed,
    WorkSidebarProjectNavHovered(bool),
    WorkSidebarFilterScopeSelected(WorkSidebarFilterScope),
    WorkSidebarFilterStatusSelected(WorkSidebarFilterStatus),
    WorkSidebarFilterTimeSelected(WorkSidebarFilterTime),
    WorkSidebarFilterReset,
    WorkSidebarTabSelected(WorkSidebarTab),
    WorkSidebarLoadMorePressed,
    WorkSidebarSpaceTasksLoadMorePressed(String),
    WorkSpacePickerToggled,
    WorkSpacePickerClosed,
    WorkSpacePickerQueryChanged(String),
    WorkSplitRatioChanged(f32),
    WorkSidebarDragStarted,
    WorkSplitDragStarted,
    HorizontalPaneDragStarted {
        pane: desktop_navigation::view_layout::drag::HorizontalPane,
        width: f32,
        min_width: f32,
        max_width: f32,
    },
    WorkResourceFullscreenToggled,
    WorkResourceHalfFullscreenToggled,
    WorkSpaceToggled(String),
    WorkTaskGroupToggled(TaskStatusGroup),
    WorkSpaceTaskGroupToggled(String, TaskStatusGroup),
    CodeTaskGroupToggled(TaskStatusGroup),
    WorkCustomSectionToggled(String),
    CodeCustomSectionToggled(String),
    WorkSpaceSectionToggled(String),
    WorkSpaceInnerCustomSectionToggled(String, String),
    CustomSectionMenuToggled(crate::app::state::CustomSectionMenuKey),
    CustomSectionMenuClosed,
    OpenCreateCustomSectionModal(Option<CustomSectionTarget>),
    OpenRenameCustomSectionModal(String),
    CustomSectionModalNameChanged(String),
    CustomSectionModalCancelled,
    CustomSectionModalSubmitted,
    DeleteCustomSection(String),
    SetCustomSectionSortMode(String, crate::app::state::CustomSectionSortMode),
    MarkCustomSectionAllRead {
        section_id: String,
        project_path: Option<String>,
    },
    ArchiveCustomSectionChats {
        section_id: String,
        project_path: Option<String>,
    },
    CreateNewChatInSection {
        placement: crate::app::state::NewSessionPlacement,
        project_path: Option<String>,
    },
    CustomSectionDrag {
        scope: String,
        section_id: String,
        kind: crate::app::state::CustomSectionItemKind,
        visible: Vec<String>,
        event: desktop_workspace::project_order::view::DragEvent,
    },
    CustomSectionFinishDrag(desktop_workspace::project_order::view::DragEvent),
    AssignSessionCustomSection {
        project_id: String,
        session_id: String,
        section_id: Option<String>,
    },
    AssignProjectCustomSection {
        path: String,
        section_id: Option<String>,
    },
    OpenNewWindow,
    OpenSessionInNewWindow {
        session_id: String,
        directory: String,
    },
    ShareSession {
        session_id: String,
        directory: String,
    },
    SessionShareFinished(Result<bool, String>),
    CopySessionMarkdown {
        session_id: String,
        directory: String,
    },
    SessionMarkdownCopyLoaded(Result<String, String>),
    SessionAction(desktop_workspace::views::project::components::session_actions::Action),
    CopySessionDirectory(String),
    ToggleSessionUnread {
        session_id: String,
        unread: bool,
    },
    MoveSessionToProject {
        session_id: String,
        source_directory: String,
        target_directory: String,
    },
    SessionMovedToProjectFinished {
        session_id: String,
        old_project_id: String,
        target_directory: String,
        result: Result<session_info::Info, String>,
    },
    ForkSessionFromMenu {
        session_id: String,
        directory: String,
        mode: desktop_workspace::views::project::components::sessions_panel::SessionForkMode,
    },
    SessionForkFromMenuFinished {
        owner_project_path: String,
        result: Result<session_info::Info, String>,
    },
    OpenCreateProjectModal,
    CreateProjectNameChanged(String),
    CreateProjectParentChanged(String),
    CreateProjectBrowseParent,
    CreateProjectParentPicked(Option<String>),
    CreateProjectInitGitToggled(bool),
    CreateProjectOpenExistingFolder,
    CreateProjectCancelled,
    CreateProjectSubmitted,
    CreateProjectFinished(Result<String, String>),
    WorkBrowserAddressChanged(String),
    WorkBrowserNavigate,
    WorkBrowserBack,
    WorkBrowserForward,
    WorkBrowserReload,
    OpenWebviewDownloads,
    #[cfg(not(target_arch = "wasm32"))]
    WebviewDownloads(crate::app::webview_runtime::download_tab::Event),
    WorkBrowserClose,
    WorkBrowserRuntimeTick,
    WorkBrowserViewportChanged(iced::Rectangle),
    DynamicWorkBrowser(u64, desktop_web_runtime::work_browser::Message),
    ToggleSendModePopover,
    ToggleFilePopover,
    SelectFileMenuSection(Option<desktop_chat_input::popovers::FileMenuSection>),
    ToggleAcpPopover,
    ToggleUsagePopover,
    ToggleSessionActionsPopover,
    ToggleExecutorPopover,
    ClosePopovers,
    CloseModelPopover,
    CloseModePopover,
    CloseSendModePopover,
    CloseFilePopover,
    CloseAcpPopover,
    CloseUsagePopover,
    CloseExecutorPopover,
    ModelPopoverHoverChanged(Option<ModelPopoverHover>),
    SelectChatSendBehavior(ChatSendBehavior),
    ToggleWorkspacePanel,
    ToggleGitDiffSummary,
    ToggleTerminalPanel,
    HomeAppsBarScrollChanged(f32),
    HomeRecentProjectSearchToggled,
    HomeRecentProjectSearchChanged(String),
    HomeRecentProjectMenu(desktop_navigation::views::home::recent::ProjectMenuMessage),
    HomeAppsBarPrev,
    HomeAppsBarNext,
    AutoMaxToggled(bool),
    GlobalMouseReleased,
    GlobalCursorLeft,
    SettingsDragStarted,
    ToggleWorkspaceFilesFloating,
    ToggleGitFilesFloating,
    FileManagerDragStarted,
    SplitDragStarted,
    PointerMoved(f32, f32),
    HoveredFilePath(String),
    DroppedFilePath(String),
    HoveredFilesLeft,
    WindowResized(iced::window::Id, f32, f32),
    #[cfg(windows)]
    WindowsTitleBar(iced::window::Id, desktop_platform::windows_title_bar::Insets),
    #[cfg(windows)]
    WindowsTitleBarRescaled(iced::window::Id),
    WindowClosed(iced::window::Id),
    WindowFocused(iced::window::Id),
    WindowUnfocused(iced::window::Id),
    FullscreenLayoutSettled,
    WindowMoved(iced::window::Id, f32, f32),
    GlobalKeyPressed(iced::keyboard::Key, iced::keyboard::Modifiers),
    CreateProjectTaskShortcut(iced::window::Id),
    TraverseFormFocus(iced::window::Id, bool),
    GoHome,
    AppThemeSelected(Theme),
    SystemThemeChanged(iced::theme::Mode),
    OpenTerminalPressed,
    ExternalTerminalOpened(Result<(), String>),
    SkillDirectoryOpened(Result<(), String>),
    WindowDragPressed,
    TabSelected(String),
    TabClosed(String),
    CloseTabs(String, desktop_navigation::panel::tabs::TabCloseScope),
    MoveTab(String, String),
    RenameTab(crate::app::main_tabs::Rename),
    MoveResourceTabToPanel(u64),
    TabContextMenu(Option<(String, iced::Point)>),
    MenuHovered(MenuType),
    TabHovered(Option<String>),
    OpenApps,
    #[cfg(not(target_arch = "wasm32"))]
    OpenFileEditor,
    OpenKnowledge,
    OpenWorkflowTool,
    OpenWorkflowManager,
    OpenThirdPartyAgents,
    AppsOpenMostRecent,
    AppsSearchChanged(String),
    OpenWebUrl(String),
    OpenWebUrlWithTitle(String, String),
    OpenUrlExternal(String),
    ToggleWebLinksMenu,
    GatewayServicesTabSelected(TopBarGatewayTab),
    WebBookmarkTitleChanged(String),
    WebBookmarkUrlChanged(String),
    WebBookmarkWidthChanged(String),
    WebBookmarkHeightChanged(String),
    WebBookmarkAddSave,
    WebBookmarkAddCancel,
    WebBookmarkEditStart(usize),
    WebBookmarkEditTitleChanged(String),
    WebBookmarkEditUrlChanged(String),
    WebBookmarkEditWidthChanged(String),
    WebBookmarkEditHeightChanged(String),
    WebBookmarkEditCookieConfigsChanged(iced::widget::text_editor::Action),
    WebBookmarkEditCookieConfigsInsertExample,
    WebBookmarkEditSave,
    WebBookmarkEditCancel,
    WebBookmarkRemove(usize),
    OpenWebUrlWithTitleAndSize(String, String, Option<i32>, Option<i32>),
    CloseRequested(iced::window::Id),
    ShutdownFinished,
    UsageStepToggled(u32),
    UsageTurnStepToggled(String, u32),
    UsageStepRawLoaded(String, u32, Result<Option<serde_json::Value>, String>),
    UsageTurnStepRawLoaded(String, String, u32, Result<Option<serde_json::Value>, String>),
    UsageStepRawOpen(u32),
    UsageTurnStepRawOpen(String, u32),
    UsageStepRawClose,
    UsageCenter(crate::app::views::usage::center::Event),
    OpenChatPath(String),
    ChatPathKindResolved {
        path: String,
        result: Result<vw_api_file::file::FileNodeKind, String>,
    },
    OpenGatewayDirectory(String),
    OpenPathInFinder(String),
    PathRevealFinished {
        path: String,
        result: Result<(), String>,
    },
    OpenProjectInExternalPreferred,
    OpenProjectInExternalWith(ExternalOpenApp),
    CopyProjectPath,
    ReplaySessionFromSnapshot(String),
}

pub fn update(app: &mut App, message: ViewMessage) -> Task<Message> {
    let active_window_id = app.main_windows.active_id().or(app.main_window_id);
    if matches!(&message, ViewMessage::WindowResized(id, _, _) | ViewMessage::WindowUnfocused(id)
        if active_window_id == Some(*id))
    {
        app.navigation_panels.tab_context_menu = None;
    }
    if matches!(
        &message,
        ViewMessage::WorkspaceModeSelected(_)
            | ViewMessage::WorkProjectHome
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
    ) {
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
            | ViewMessage::Subagents(
                crate::app::subagents::Event::Open(_) | crate::app::subagents::Event::OpenRoster
            )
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
                        ProjectMenuAction::Delete => {
                            super::ProjectMessage::RecentRemovePressed(path)
                        }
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
        ViewMessage::NavigateHistory(direction, window) => {
            if crate::app::page_history::can_navigate(app, direction, window) {
                crate::app::page_history::navigate(app, direction)
            } else {
                Task::none()
            }
        }
        ViewMessage::TraverseFormFocus(window, reverse) => {
            let active_window_id = app.main_windows.active_id().or(app.main_window_id);
            #[cfg(not(target_arch = "wasm32"))]
            if app.navigation_tabs.screen == crate::app::Screen::GitWorkbench
                && !app.navigation_panels.show_system_settings
            {
                return if active_window_id == Some(window)
                    && app.git_workbench.commit_form_visible()
                {
                    crate::app::components::git_panel::traverse_commit_focus(reverse)
                } else {
                    Task::none()
                };
            }
            if app.task_pet_window_id == Some(window)
                || active_window_id.is_some_and(|id| id != window)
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
                return app.show_localized_toast(
                    crate::app::state::ToastKind::Error,
                    "当前平台不支持独立伙伴窗口",
                    vec![],
                );
            }
            #[cfg(not(target_arch = "wasm32"))]
            {
                desktop_navigation::panel::companion::update(
                    &mut app.companion_navigation,
                    desktop_navigation::panel::companion::Message::Show,
                );
                let open = sync_task_pet_window(app);
                let focus =
                    app.task_pet_window_id.map_or_else(Task::none, iced::window::gain_focus);
                Task::batch([open.chain(focus), app.save_task_pet_preferences()])
            }
        }
        ViewMessage::TaskPetHideWindow => {
            desktop_navigation::panel::companion::update(
                &mut app.companion_navigation,
                desktop_navigation::panel::companion::Message::Hide,
            );
            let stop = companion::hide(app);
            Task::batch([stop, sync_task_pet_window(app), app.save_task_pet_preferences()])
        }
        ViewMessage::CloseRequested(id)
            if crate::app::resource_tabs::memos::owns_window(app, id)
                || crate::app::resource_tabs::stickies::owns_window(app, id) => {
            iced::window::close(id)
        }
        ViewMessage::WindowClosed(id) if crate::app::resource_tabs::memos::owns_window(app, id) => {
            crate::app::resource_tabs::memos::window_closed(app, id)
        }
        ViewMessage::WindowClosed(id) if crate::app::resource_tabs::stickies::owns_window(app, id) => {
            crate::app::resource_tabs::stickies::window_closed(app, id)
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
            desktop_navigation::panel::companion::update(
                &mut app.companion_navigation,
                desktop_navigation::panel::companion::Message::OpenContext(x, y),
            );
            Task::none()
        }
        ViewMessage::TaskPetContextMenuClosed => {
            desktop_navigation::panel::companion::update(
                &mut app.companion_navigation,
                desktop_navigation::panel::companion::Message::CloseContext,
            );
            Task::none()
        }
        ViewMessage::TaskPetToggleCollapsed => {
            desktop_navigation::panel::companion::update(
                &mut app.companion_navigation,
                desktop_navigation::panel::companion::Message::CloseContext,
            );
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
            desktop_navigation::panel::companion::update(
                &mut app.companion_navigation,
                desktop_navigation::panel::companion::Message::CloseContext,
            );
            app.general_settings.general_settings_tab =
                crate::app::state::GeneralSettingsTab::Companion;
            app.navigation_panels.prepare_companion_settings();
            let open = update(
                app,
                ViewMessage::OpenSystemSettingsTab(
                    crate::app::components::system_settings::SystemTab::General,
                ),
            );
            let focus =
                app.main_windows.active_id().or(app.main_window_id).map_or_else(Task::none, |id| {
                    iced::window::set_mode(id, iced::window::Mode::Windowed)
                        .chain(iced::window::gain_focus(id))
                });
            Task::batch([open, focus])
        }
        ViewMessage::TaskPetSizeOpen => {
            if !desktop_task_board::task_pet::window::open_size(
                &mut app.pet_state.task_pet_size_draft,
                &mut app.pet_state.task_pet_dragging,
                app.pet_state.task_pet_scale,
            ) {
                return Task::none();
            }
            update(app, ViewMessage::TaskPetOpenSettings)
        }
        ViewMessage::TaskPetSizePreview(scale) => {
            match desktop_task_board::task_pet::window::preview_size(
                &mut app.pet_state.task_pet_size_draft,
                app.task_pet_size_pending.is_some(),
                app.pet_state.task_pet_avatar_kind,
                scale,
            ) {
                Ok(true) => app.refresh_task_pet_window(),
                Ok(false) => Task::none(),
                Err(error) => app.show_error_toast(error),
            }
        }
        ViewMessage::TaskPetSizeReset => update(app, ViewMessage::TaskPetSizePreview(1.0)),
        ViewMessage::TaskPetSizeCancel => {
            if !desktop_task_board::task_pet::window::cancel_size(
                &mut app.pet_state.task_pet_size_draft,
                app.task_pet_size_pending.is_some(),
            ) {
                return Task::none();
            }
            app.refresh_task_pet_window()
        }
        ViewMessage::TaskPetSizeSave => {
            use desktop_task_board::task_pet::window::{SizeSave, size_save};
            match size_save(
                app.pet_state.task_pet_size_draft,
                app.task_pet_size_pending.is_some(),
                app.pet_state.task_pet_scale,
            ) {
                SizeSave::Idle => Task::none(),
                SizeSave::Cancel => update(app, ViewMessage::TaskPetSizeCancel),
                SizeSave::Save(scale) => app.save_task_pet_size(scale),
            }
        }
        ViewMessage::TaskPetSizeSaved(scope, result) => {
            if app.task_pet_size_pending.as_ref() == Some(&scope) {
                app.task_pet_size_pending = None;
                desktop_task_board::task_pet::window::commit_size(
                    &mut app.pet_state.task_pet_size_draft,
                    &mut app.pet_state.task_pet_scale,
                    result.is_ok(),
                );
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
            Task::done(Message::Chat(Box::new(crate::app::message::ChatMessage::SendToSession {
                session_id,
                input,
            })))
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
        ViewMessage::OpenAgentManagement(page) => {
            crate::app::message::settings::open_agent_management(app, page)
        }
        ViewMessage::OpenAcpSettings => crate::app::message::settings::open_agent_management(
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
        | ViewMessage::WorkTaskGroupToggled(_)
        | ViewMessage::WorkSpaceTaskGroupToggled(..)
        | ViewMessage::CodeTaskGroupToggled(_)
        | ViewMessage::WorkCustomSectionToggled(_)
        | ViewMessage::CodeCustomSectionToggled(_)
        | ViewMessage::WorkSpaceSectionToggled(_)
        | ViewMessage::WorkSpaceInnerCustomSectionToggled(..)
        | ViewMessage::CustomSectionMenuToggled(_)
        | ViewMessage::CustomSectionMenuClosed
        | ViewMessage::OpenCreateCustomSectionModal(_)
        | ViewMessage::OpenRenameCustomSectionModal(_)
        | ViewMessage::CustomSectionModalNameChanged(_)
        | ViewMessage::CustomSectionModalCancelled
        | ViewMessage::CustomSectionModalSubmitted
        | ViewMessage::DeleteCustomSection(_)
        | ViewMessage::SetCustomSectionSortMode(..)
        | ViewMessage::MarkCustomSectionAllRead { .. }
        | ViewMessage::ArchiveCustomSectionChats { .. }
        | ViewMessage::CreateNewChatInSection { .. }
        | ViewMessage::CustomSectionDrag { .. }
        | ViewMessage::CustomSectionFinishDrag(_)
        | ViewMessage::AssignSessionCustomSection { .. }
        | ViewMessage::AssignProjectCustomSection { .. }
        | ViewMessage::OpenNewWindow
        | ViewMessage::OpenSessionInNewWindow { .. }
        | ViewMessage::ShareSession { .. }
        | ViewMessage::SessionShareFinished(_)
        | ViewMessage::CopySessionMarkdown { .. }
        | ViewMessage::SessionMarkdownCopyLoaded(_)
        | ViewMessage::SessionAction(_)
        | ViewMessage::CopySessionDirectory(_)
        | ViewMessage::ToggleSessionUnread { .. }
        | ViewMessage::MoveSessionToProject { .. }
        | ViewMessage::SessionMovedToProjectFinished { .. }
        | ViewMessage::ForkSessionFromMenu { .. }
        | ViewMessage::SessionForkFromMenuFinished { .. }
        | ViewMessage::OpenCreateProjectModal
        | ViewMessage::CreateProjectNameChanged(_)
        | ViewMessage::CreateProjectParentChanged(_)
        | ViewMessage::CreateProjectBrowseParent
        | ViewMessage::CreateProjectParentPicked(_)
        | ViewMessage::CreateProjectInitGitToggled(_)
        | ViewMessage::CreateProjectOpenExistingFolder
        | ViewMessage::CreateProjectCancelled
        | ViewMessage::CreateProjectSubmitted
        | ViewMessage::CreateProjectFinished(_)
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
        | ViewMessage::ExternalTerminalOpened(_)
        | ViewMessage::SkillDirectoryOpened(_)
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
        | ViewMessage::OpenGatewayDirectory(_)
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
        | ViewMessage::ToggleWorkspaceFilesFloating
        | ViewMessage::ToggleGitFilesFloating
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
            if app.main_windows.contains(window) || app.main_window_id == Some(window) {
                crate::app::desktop_lifecycle::windows_title_bar_insets(window)
            } else {
                Task::none()
            }
        }
        #[cfg(windows)]
        ViewMessage::WindowsTitleBar(window, insets) => {
            if app.main_windows.contains(window) {
                let is_active = app.main_windows.active_id() == Some(window);
                let changed = app
                    .with_window_context(window, |app| {
                        if app.windows_title_bar != insets {
                            app.windows_title_bar = insets;
                            true
                        } else {
                            false
                        }
                    })
                    .unwrap_or(false);
                if changed && is_active {
                    panel::sync_work_browser(app)
                } else {
                    Task::none()
                }
            } else if app.main_window_id == Some(window) && app.windows_title_bar != insets {
                app.windows_title_bar = insets;
                panel::sync_work_browser(app)
            } else {
                Task::none()
            }
        }
        ViewMessage::AppThemeSelected(_) | ViewMessage::SystemThemeChanged(_) => {
            theme::update(app, message)
        }
    };

    if sync_work_browser { Task::batch(vec![task, panel::sync_work_browser(app)]) } else { task }
}

fn create_project_task_shortcut(app: &mut App, window: iced::window::Id) -> Task<Message> {
    use desktop_task_board::work_views::WorkProjectTab;

    let active_window_id = app.main_windows.active_id().or(app.main_window_id);
    let board = &app.task_board;
    if !app.task_board_active()
        || crate::app::views::workflow_manager::active_drawer_path(app).is_some()
        || crate::app::views::task_board::project_access_open(app)
        || app.task_pet_window_id == Some(window)
        || active_window_id.is_some_and(|main| main != window)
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
    let Some(path) = app.board_project().clone() else {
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
    if key == iced::keyboard::Key::Named(iced::keyboard::key::Named::Escape)
        && app.navigation_tabs.screen == crate::app::Screen::Project
        && app.navigation_sidebar.snooze_modal.is_none()
        && app.navigation_sidebar.session_find.take().is_some()
    {
        return Task::none();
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

    if (modifiers.command() || modifiers.control())
        && !modifiers.alt()
        && !modifiers.shift()
        && matches!(&key, iced::keyboard::Key::Character(c) if c.eq_ignore_ascii_case("v"))
        && let Some(task) = crate::app::impls::task_board_paste_shortcut(app)
    {
        return task;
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
                && crate::app::project_order::ProjectList::Page(crate::app::Screen::TaskBoard)
                    .is_visible(app)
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

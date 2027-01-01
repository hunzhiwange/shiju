use std::collections::{BTreeMap, HashMap};

use iced::Point;
use iced::widget::Id;

use crate::app::FocusArea;
use crate::app::state::{
    ActiveSessionViewState, App, ChatPanelMode, MobileLayoutState, WorkBrowserState,
};

#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn terminal_projects_layout() -> iced::widget::pane_grid::State<bool> {
    use iced::widget::pane_grid::{Axis, Configuration, State};
    State::with_configuration(Configuration::Split {
        axis: Axis::Vertical,
        ratio: 0.10,
        a: Box::new(Configuration::Pane(false)),
        b: Box::new(Configuration::Pane(true)),
    })
}

pub(crate) struct MainWindowState {
    pub(crate) window_size: (f32, f32),
    pub(crate) window_position: (f32, f32),
    pub(crate) mobile_layout: MobileLayoutState,
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) desktop_layout_window_size: Option<(f32, f32)>,
    pub(crate) fullscreen_layout_settling: bool,
    pub(crate) startup_resize_checked: bool,
    pub(crate) focus_area: FocusArea,
    pub(crate) cursor_position: Point,
    #[cfg(windows)]
    pub(crate) windows_title_bar: desktop_platform::windows_title_bar::Insets,

    pub(crate) navigation_tabs: desktop_navigation::panel::tabs::State,
    project_id: Option<String>,
    project_is_git_repo: bool,
    project_updated_at_ms: Option<u64>,
    pub(crate) navigation_mode: desktop_navigation::panel::workspace_mode::State,
    pub(crate) navigation_workspace: desktop_navigation::panel::work_workspace::State,
    pub(crate) navigation_sidebar: desktop_navigation::panel::work_sidebar::State,
    pub(crate) sidebar_projection: std::cell::RefCell<
        Option<std::sync::Arc<crate::app::views::project::WorkSidebarModel>>,
    >,
    pub(crate) agent_sessions_projection: std::cell::RefCell<
        Option<std::sync::Arc<Vec<crate::app::session::AgentChildSession>>>,
    >,
    pub(crate) agent_session_key_projection: std::cell::RefCell<(Option<String>, usize)>,
    pub(crate) projection_revision: u64,
    pub(crate) navigation_panels: desktop_navigation::panel::settings::State,
    pub(crate) main_tabs: crate::app::main_tabs::State,
    pub(crate) page_history: crate::app::page_history::State,
    pub(crate) layout_drag: desktop_navigation::view_layout::drag::State,
    pub(crate) popover_visibility: desktop_chat_input::popovers::Visibility,

    pub(crate) active_session_id: Option<String>,
    pub(crate) model: String,
    pub(crate) reasoning_effort: Option<vw_api_chat_identity::ReasoningEffortDto>,
    pub(crate) acp_agent: Option<String>,
    navigation_generation: u64,
    pub(crate) parked_project_tab_sessions: HashMap<String, String>,
    pub(crate) session_rename_id: Option<String>,
    pub(crate) session_rename_value: String,
    pub(crate) input_text: String,
    pub(crate) input_editor: iced::widget::text_editor::Content,
    pub(crate) files: Vec<String>,
    pub(crate) paged_chat_timeline: Option<desktop_session::session::chat_timeline::PagedChatTimeline>,
    pub(crate) chat_context_menu:
        desktop_session::message::chat::input::context_menus::MessageContextMenuState,
    pub(crate) input_context_menu:
        desktop_session::message::chat::input::context_menus::InputContextMenuState,
    pub(crate) chat_reset_menu_idx: Option<usize>,
    pub(crate) chat_fork_dialog: Option<desktop_session::message::chat::fork::ForkSessionDialog>,
    pub(crate) input_popovers: desktop_session::message::chat::input::popovers::InputPopoverState,
    pub(crate) input_editor_id: Id,
    pub(crate) chat_view: desktop_chat_view::view_snapshot::SessionViewSnapshot<
        ActiveSessionViewState,
        ChatPanelMode,
    >,
    pub(crate) chat_interaction: desktop_chat_view::interaction::State,
    pub(crate) todo_state: desktop_chat_view::todo::State,
    pub(crate) input_suggestions: desktop_chat_input::input_panel::suggestions::State,
    pub(crate) file_search_scroll_id: Id,
    pub(crate) slash_palette_scroll_id: Id,

    pub(crate) project_input: desktop_workspace::basic::InputState,
    pub(crate) project_find: desktop_workspace::project_message::find::FindState,
    pub(crate) project_editor: desktop_workspace::project_message::edit::Editor,
    pub(crate) file_manager: desktop_workspace::file_manager::FileManagerState,
    pub(crate) file_tree_interaction: desktop_workspace::interaction::InteractionState,
    pub(crate) preview_state: desktop_editor::preview::state::State,
    pub(crate) search: desktop_search::State,
    pub(crate) work_browser: WorkBrowserState,
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) shiju_apps: crate::app::shiju_apps::ShijuAppsState,
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) shiju_app_preview: Option<crate::app::shiju_apps::preview::Preview>,
    pub(crate) git: desktop_git_ui::state::State,
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) git_workbench: crate::app::git_workbench::Workbench,
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) terminal: crate::app::TerminalState,
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) terminals_by_project: HashMap<String, crate::app::TerminalState>,
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) terminal_project_override: Option<String>,
    #[cfg(not(target_arch = "wasm32"))]
    linked_directory: Option<String>,
    #[cfg(not(target_arch = "wasm32"))]
    terminal_projects_collapsed: bool,
    #[cfg(not(target_arch = "wasm32"))]
    terminal_projects_layout: iced::widget::pane_grid::State<bool>,
    #[cfg(not(target_arch = "wasm32"))]
    terminal_ssh: crate::app::cli_workbench::Workbench,
    #[cfg(not(target_arch = "wasm32"))]
    cli_workbench: crate::app::cli_workbench::Workbench,
}

impl Default for MainWindowState {
    fn default() -> Self {
        Self::new_default()
    }
}

impl MainWindowState {
    pub(crate) fn new_default() -> Self {
        let cfg = serde_json::json!({});
        let system_settings_cfg = config_ui::AppSystemSettingsConfig::default();
        Self {
            window_size: (1200.0, 800.0),
            window_position: (0.0, 0.0),
            #[cfg(target_arch = "wasm32")]
            mobile_layout: MobileLayoutState::new(1200.0, 800.0),
            #[cfg(not(target_arch = "wasm32"))]
            mobile_layout: {
                let mut layout = MobileLayoutState::default();
                layout.select(crate::app::state::LayoutPreference::Desktop);
                layout
            },
            #[cfg(not(target_arch = "wasm32"))]
            desktop_layout_window_size: None,
            fullscreen_layout_settling: false,
            startup_resize_checked: false,
            focus_area: FocusArea::None,
            cursor_position: Point::ORIGIN,
            #[cfg(windows)]
            windows_title_bar: Default::default(),

            navigation_tabs: desktop_navigation::app_init::tabs(),
            project_id: None,
            project_is_git_repo: false,
            project_updated_at_ms: None,
            navigation_mode: desktop_navigation::app_init::workspace_mode(&cfg),
            navigation_workspace: desktop_navigation::app_init::work_workspace_from_config(&cfg),
            navigation_sidebar: desktop_navigation::app_init::sidebar(&cfg),
            sidebar_projection: Default::default(),
            agent_sessions_projection: Default::default(),
            agent_session_key_projection: Default::default(),
            projection_revision: 0,
            navigation_panels: desktop_navigation::app_init::panels(&cfg),
            main_tabs: Default::default(),
            page_history: Default::default(),
            layout_drag: desktop_navigation::app_init::layout_drag(&cfg),
            popover_visibility: Default::default(),

            active_session_id: None,
            model: String::new(),
            reasoning_effort: None,
            acp_agent: None,
            navigation_generation: 0,
            parked_project_tab_sessions: HashMap::new(),
            session_rename_id: None,
            session_rename_value: String::new(),
            input_text: String::new(),
            input_editor: iced::widget::text_editor::Content::new(),
            files: Vec::new(),
            paged_chat_timeline: None,
            chat_context_menu: Default::default(),
            input_context_menu: Default::default(),
            chat_reset_menu_idx: None,
            chat_fork_dialog: None,
            input_popovers: Default::default(),
            input_editor_id: Id::unique(),
            chat_view: desktop_chat_view::view_snapshot::SessionViewSnapshot::initial(),
            chat_interaction: desktop_chat_view::interaction::State::new(),
            todo_state: desktop_chat_view::todo::State::new(),
            input_suggestions: Default::default(),
            file_search_scroll_id: Id::unique(),
            slash_palette_scroll_id: Id::unique(),

            project_input: Default::default(),
            project_find: Default::default(),
            project_editor: Default::default(),
            file_manager: desktop_workspace::file_manager::FileManagerState::from_config(&cfg),
            file_tree_interaction: Default::default(),
            preview_state: desktop_editor::preview::state::State::new(&system_settings_cfg),
            search: desktop_search::State::default(),
            work_browser: WorkBrowserState::default(),
            #[cfg(not(target_arch = "wasm32"))]
            shiju_apps: Default::default(),
            #[cfg(not(target_arch = "wasm32"))]
            shiju_app_preview: None,
            git: desktop_git_ui::state::State::new(true, true),
            #[cfg(not(target_arch = "wasm32"))]
            git_workbench: Default::default(),
            #[cfg(not(target_arch = "wasm32"))]
            terminal: crate::app::TerminalState::with_system_settings(false, &system_settings_cfg),
            #[cfg(not(target_arch = "wasm32"))]
            terminals_by_project: HashMap::new(),
            #[cfg(not(target_arch = "wasm32"))]
            terminal_project_override: None,
            #[cfg(not(target_arch = "wasm32"))]
            linked_directory: None,
            #[cfg(not(target_arch = "wasm32"))]
            terminal_projects_collapsed: false,
            #[cfg(not(target_arch = "wasm32"))]
            terminal_projects_layout: terminal_projects_layout(),
            #[cfg(not(target_arch = "wasm32"))]
            terminal_ssh: crate::app::cli_workbench::Workbench::terminal_ssh(),
            #[cfg(not(target_arch = "wasm32"))]
            cli_workbench: Default::default(),
        }
    }

    pub(crate) fn for_new_window(app: &App) -> Self {
        let mut state = Self::new_default();
        state.navigation_mode.workspace_mode = app.navigation_mode.workspace_mode;
        state.navigation_sidebar.custom_sections = app.navigation_sidebar.custom_sections.clone();
        state.navigation_sidebar.work_sidebar_collapsed =
            app.navigation_sidebar.work_sidebar_collapsed;
        state.layout_drag.file_manager_width = app.layout_drag.file_manager_width;
        state.navigation_workspace.work_expanded_spaces =
            app.navigation_workspace.work_expanded_spaces.clone();
        state.file_manager.file_manager_show_changes = app.file_manager.file_manager_show_changes;
        state.git.show_git_diff_summary = app.git.show_git_diff_summary;
        state.git.show_git_diff_highlight = app.git.show_git_diff_highlight;
        #[cfg(not(target_arch = "wasm32"))]
        {
            let terminal = &app.terminal;
            state.terminal_projects_collapsed = app.terminal_projects_collapsed;
            state.terminal = crate::app::TerminalState::blank_with_settings(
                false, terminal.shell, terminal.theme, terminal.font_family.clone(),
                terminal.font_size, terminal.height,
            );
        }
        state.model = app.session_state.model.clone();
        state.reasoning_effort = app.session_state.reasoning_effort;
        state.acp_agent = app.session_state.acp_agent.clone();
        state
    }

    pub(crate) fn swap_with_app(&mut self, app: &mut App) {
        std::mem::swap(&mut self.window_size, &mut app.window_size);
        std::mem::swap(&mut self.window_position, &mut app.window_position);
        std::mem::swap(&mut self.mobile_layout, &mut app.mobile_layout);
        #[cfg(not(target_arch = "wasm32"))]
        std::mem::swap(
            &mut self.desktop_layout_window_size,
            &mut app.desktop_layout_window_size,
        );
        std::mem::swap(&mut self.fullscreen_layout_settling, &mut app.fullscreen_layout_settling);
        std::mem::swap(&mut self.startup_resize_checked, &mut app.startup_resize_checked);
        std::mem::swap(&mut self.focus_area, &mut app.focus_area);
        std::mem::swap(&mut self.cursor_position, &mut app.cursor_position);
        #[cfg(windows)]
        std::mem::swap(&mut self.windows_title_bar, &mut app.windows_title_bar);

        crate::app::resource_tabs::board::runtime::leave(app);
        std::mem::swap(&mut self.navigation_tabs, &mut app.navigation_tabs);
        std::mem::swap(&mut self.project_id, &mut app.workspace_state.project_id);
        std::mem::swap(&mut self.project_is_git_repo, &mut app.workspace_state.project_is_git_repo);
        std::mem::swap(
            &mut self.project_updated_at_ms,
            &mut app.workspace_state.project_updated_at_ms,
        );
        std::mem::swap(&mut self.navigation_mode, &mut app.navigation_mode);
        std::mem::swap(&mut self.navigation_workspace, &mut app.navigation_workspace);
        std::mem::swap(&mut self.navigation_sidebar, &mut app.navigation_sidebar);
        std::mem::swap(&mut self.sidebar_projection, &mut app.session_ui_projection.sidebar);
        std::mem::swap(
            &mut self.agent_sessions_projection,
            &mut app.session_ui_projection.agent_sessions,
        );
        std::mem::swap(
            &mut self.agent_session_key_projection,
            &mut app.session_ui_projection.agent_session_key,
        );
        std::mem::swap(
            &mut self.projection_revision,
            &mut app.main_windows.active_projection_revision,
        );
        std::mem::swap(&mut self.navigation_panels, &mut app.navigation_panels);
        // The window owns the editor and attachments, but unsent chat runtimes
        // share one slot. Exchange only that slot when changing window context.
        if let Some(id) = app.main_tabs.active_chat {
            crate::app::resource_tabs::chat::swap_runtime(app, id);
        }
        std::mem::swap(&mut self.main_tabs, &mut app.main_tabs);
        if let Some(id) = app.main_tabs.active_chat {
            crate::app::resource_tabs::chat::swap_runtime(app, id);
        }
        std::mem::swap(&mut self.page_history, &mut app.page_history);
        std::mem::swap(&mut self.layout_drag, &mut app.layout_drag);
        std::mem::swap(&mut self.popover_visibility, &mut app.popover_visibility);

        std::mem::swap(&mut self.active_session_id, &mut app.session_state.active_session_id);
        std::mem::swap(&mut self.model, &mut app.session_state.model);
        std::mem::swap(&mut self.reasoning_effort, &mut app.session_state.reasoning_effort);
        std::mem::swap(&mut self.acp_agent, &mut app.session_state.acp_agent);
        std::mem::swap(
            &mut self.navigation_generation,
            &mut app.session_state.session_view_cache.navigation_generation,
        );
        std::mem::swap(
            &mut self.parked_project_tab_sessions,
            &mut app.session_state.parked_project_tab_sessions,
        );
        std::mem::swap(&mut self.session_rename_id, &mut app.session_state.session_rename_id);
        std::mem::swap(&mut self.session_rename_value, &mut app.session_state.session_rename_value);
        std::mem::swap(&mut self.input_text, &mut app.session_state.input_text);
        std::mem::swap(&mut self.input_editor, &mut app.session_state.input_editor);
        std::mem::swap(&mut self.files, &mut app.session_state.files);
        std::mem::swap(
            &mut self.paged_chat_timeline,
            &mut app.session_state.paged_chat_timeline,
        );
        std::mem::swap(&mut self.chat_context_menu, &mut app.session_state.chat_context_menu);
        std::mem::swap(&mut self.input_context_menu, &mut app.session_state.input_context_menu);
        std::mem::swap(&mut self.chat_reset_menu_idx, &mut app.session_state.chat_reset_menu_idx);
        std::mem::swap(&mut self.chat_fork_dialog, &mut app.session_state.chat_fork_dialog);
        std::mem::swap(&mut self.input_popovers, &mut app.session_state.input_popovers);
        std::mem::swap(&mut self.input_editor_id, &mut app.session_state.input_editor_id);
        std::mem::swap(&mut self.chat_view, &mut app.chat_view);
        std::mem::swap(&mut self.chat_interaction, &mut app.chat_interaction);
        std::mem::swap(&mut self.todo_state, &mut app.todo_state);
        std::mem::swap(&mut self.input_suggestions, &mut app.input_suggestions);
        std::mem::swap(&mut self.file_search_scroll_id, &mut app.file_search_scroll_id);
        std::mem::swap(&mut self.slash_palette_scroll_id, &mut app.slash_palette_scroll_id);

        std::mem::swap(&mut self.project_input, &mut app.project_input);
        std::mem::swap(&mut self.project_find, &mut app.project_find);
        std::mem::swap(&mut self.project_editor, &mut app.project_editor);
        std::mem::swap(&mut self.file_manager, &mut app.file_manager);
        std::mem::swap(&mut self.file_tree_interaction, &mut app.file_tree_interaction);
        std::mem::swap(&mut self.preview_state, &mut app.preview_state);
        std::mem::swap(&mut self.search, &mut app.search);
        std::mem::swap(&mut self.work_browser, &mut app.work_browser);
        #[cfg(not(target_arch = "wasm32"))]
        {
            std::mem::swap(&mut self.shiju_apps, &mut app.shiju_apps);
            std::mem::swap(&mut self.shiju_app_preview, &mut app.shiju_app_preview);
        }
        std::mem::swap(&mut self.git, &mut app.git);
        #[cfg(not(target_arch = "wasm32"))]
        {
            use std::mem::swap;
            swap(&mut self.git_workbench, &mut app.git_workbench);
            // Rendering also swaps windows. Move live sessions without saving or spawning a PTY.
            swap(&mut self.terminal, &mut app.terminal);
            swap(&mut self.terminals_by_project, &mut app.terminals_by_project);
            swap(&mut self.terminal_project_override, &mut app.terminal_project_override);
            swap(&mut self.linked_directory, &mut app.workbench_projects.linked_directory);
            swap(&mut self.terminal_projects_collapsed, &mut app.terminal_projects_collapsed);
            swap(&mut self.terminal_projects_layout, &mut app.terminal_projects_layout);
            swap(&mut self.terminal_ssh, &mut app.terminal_ssh);
            swap(&mut self.cli_workbench, &mut app.cli_workbench);
        }
        crate::app::resource_tabs::board::runtime::sync(app);
    }
}

#[derive(Clone, Copy)]
pub(crate) struct WindowSnapshot<'a> {
    pub(crate) screen: crate::app::ui_types::Screen,
    pub(crate) project_path: Option<&'a str>,
    pub(crate) active_session_id: Option<&'a str>,
    pub(crate) window_size: (f32, f32),
    pub(crate) window_position: (f32, f32),
    pub(crate) window_focused: bool,
    pub(crate) main_tabs: &'a crate::app::main_tabs::State,
    pub(crate) navigation_tabs: &'a desktop_navigation::panel::tabs::State,
    pub(crate) navigation_mode: &'a desktop_navigation::panel::workspace_mode::State,
    pub(crate) file_manager: &'a desktop_workspace::file_manager::FileManagerState,
}

#[derive(Default)]
pub(crate) struct MainWindows {
    inactive: BTreeMap<iced::window::Id, MainWindowState>,
    ordered_ids: Vec<iced::window::Id>,
    active_id: Option<iced::window::Id>,
    redraw_requests: Vec<iced::window::Id>,
    background_update_depth: usize,
    shared_projection_revision: u64,
    active_projection_revision: u64,
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) recovery: crate::app::desktop_lifecycle::WindowRecovery,
}

impl MainWindows {
    pub(crate) fn bump_shared_projection_revision(&mut self) {
        self.shared_projection_revision = self.shared_projection_revision.wrapping_add(1);
        self.active_projection_revision = self.shared_projection_revision;
    }

    pub(crate) fn request_redraw(&mut self, id: iced::window::Id) {
        if !self.redraw_requests.contains(&id) {
            self.redraw_requests.push(id);
        }
    }

    pub(crate) fn take_redraw_requests(&mut self) -> Vec<iced::window::Id> {
        std::mem::take(&mut self.redraw_requests)
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) fn has_redraw_requests(&self) -> bool {
        !self.redraw_requests.is_empty()
    }

    pub(crate) fn request_all_redraws(&mut self) {
        self.redraw_requests.clone_from(&self.ordered_ids);
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) fn inactive_mut(&mut self) -> impl Iterator<Item = &mut MainWindowState> {
        self.inactive.values_mut()
    }

    pub(crate) fn is_background_update(&self) -> bool {
        self.background_update_depth > 0
    }

    pub(crate) fn enter_background_update(&mut self) {
        self.background_update_depth = self.background_update_depth.saturating_add(1);
    }

    pub(crate) fn leave_background_update(&mut self) {
        self.background_update_depth = self.background_update_depth.saturating_sub(1);
    }

    pub(crate) fn register_primary(&mut self, id: iced::window::Id) {
        if !self.ordered_ids.contains(&id) {
            self.ordered_ids.push(id);
        }
        self.inactive.remove(&id);
        self.active_id = Some(id);
    }

    pub(crate) fn insert_secondary(&mut self, id: iced::window::Id, state: MainWindowState) {
        if !self.ordered_ids.contains(&id) {
            self.ordered_ids.push(id);
        }
        if self.active_id == Some(id) {
            self.inactive.remove(&id);
            return;
        }
        self.inactive.insert(id, state);
    }

    pub(crate) fn contains(&self, id: iced::window::Id) -> bool {
        self.ordered_ids.contains(&id)
    }

    pub(crate) fn ordered_ids(&self) -> &[iced::window::Id] {
        &self.ordered_ids
    }

    pub(crate) fn active_id(&self) -> Option<iced::window::Id> {
        self.active_id
    }

    pub(crate) fn len(&self) -> usize {
        self.ordered_ids.len()
    }

    pub(crate) fn is_empty(&self) -> bool {
        self.ordered_ids.is_empty()
    }

    pub(crate) fn inactive_state(&self, id: iced::window::Id) -> Option<&MainWindowState> {
        self.inactive.get(&id)
    }

    pub(crate) fn remove(&mut self, id: iced::window::Id) -> Option<MainWindowState> {
        self.redraw_requests.retain(|candidate| *candidate != id);
        if let Some(pos) = self.ordered_ids.iter().position(|candidate| *candidate == id) {
            self.ordered_ids.remove(pos);
        }
        if self.active_id == Some(id) {
            self.active_id = None;
        }
        self.inactive.remove(&id)
    }
}

impl App {
    pub(crate) fn request_window_redraw(&mut self) {
        if let Some(id) = self.main_windows.active_id().or(self.main_window_id) {
            self.main_windows.request_redraw(id);
        }
    }

    pub(crate) fn request_session_redraw(&mut self, session: &str) {
        for index in 0..self.main_windows.len() {
            let id = self.main_windows.ordered_ids()[index];
            if self.window_snapshot(id).and_then(|window| window.active_session_id) == Some(session)
            {
                self.main_windows.request_redraw(id);
            }
        }
    }

    pub(crate) fn register_primary_window(&mut self, id: iced::window::Id) {
        self.main_windows.register_primary(id);
        self.main_window_id = Some(id);
    }

    pub(crate) fn insert_secondary_window(
        &mut self,
        id: iced::window::Id,
        mut state: MainWindowState,
    ) {
        if self.main_windows.active_id().is_none() {
            state.swap_with_app(self);
            self.main_windows.register_primary(id);
            self.main_window_id = Some(id);
        } else {
            self.main_windows.insert_secondary(id, state);
        }
    }

    pub(crate) fn swap_in_window(&mut self, target_id: iced::window::Id) -> bool {
        if !self.main_windows.contains(target_id) {
            return false;
        }
        if self.main_windows.active_id == Some(target_id) {
            self.main_window_id = Some(target_id);
            return true;
        }
        let Some(mut target_state) = self.main_windows.inactive.remove(&target_id) else {
            return false;
        };
        let previous = self.main_windows.active_id;
        #[cfg(not(target_arch = "wasm32"))]
        if !self.main_windows.is_background_update() {
            let _ = crate::app::shiju_apps::preview::hide(self);
        }
        target_state.swap_with_app(self);
        if let Some(prev_id) = previous {
            self.main_windows.inactive.insert(prev_id, target_state);
        }
        self.main_windows.active_id = Some(target_id);
        self.main_window_id = Some(target_id);
        if self.main_windows.active_projection_revision
            != self.main_windows.shared_projection_revision
        {
            self.session_ui_projection.prepare(
                desktop_session::session::ui_projection::ProjectionChange::All,
            );
            self.main_windows.active_projection_revision =
                self.main_windows.shared_projection_revision;
        }
        if !self.main_windows.is_background_update() {
            #[cfg(not(target_arch = "wasm32"))]
            {
                crate::app::workbench_projects::close_workspace_picker(self);
            }
            self.workspace_state.project_tools_menu_path = None;
            self.workspace_state.session_menu_id = None;
            self.workspace_state.session_menu_anchor = None;
            self.model_popover_hover = None;
        }
        true
    }

    pub(crate) fn sync_active_window_session_cache(&mut self) {
        let Some(session_id) = self.session_state.active_session_id.clone() else {
            return;
        };
        let Some(cached) = self.cached_chat_messages(&session_id) else {
            return;
        };
        if cached.is_empty() && !self.chat_view.chat.is_empty() {
            return;
        }
        let cached_ids = self
            .session_state
            .session_chat_message_id_cache
            .get(&session_id)
            .filter(|ids| ids.len() == cached.len())
            .cloned()
            .unwrap_or_else(|| vec![None; cached.len()]);
        let current_sig = desktop_session::session::loading::session_content_signature(
            &self.chat_view.chat,
            &self.chat_view.chat_message_ids,
        );
        let cached_sig = desktop_session::session::loading::session_content_signature(
            &cached,
            &cached_ids,
        );
        if cached_sig != current_sig {
            self.chat_view.chat = cached.to_vec();
            self.chat_view.chat_message_ids = cached_ids;
            self.invalidate_chat_ui_state();
        }
    }

    pub(crate) fn remove_main_window(&mut self, id: iced::window::Id) -> bool {
        if !self.main_windows.contains(id) {
            return false;
        }
        let was_active = self.main_windows.active_id == Some(id);
        #[cfg(not(target_arch = "wasm32"))]
        if self.main_windows.len() > 1 {
            self.with_window_context(id, crate::app::message::terminal::workspace::save_window);
        }
        let _ = self.main_windows.remove(id);
        if was_active {
            if let Some(&next_id) = self.main_windows.ordered_ids.last() {
                if let Some(mut next_state) = self.main_windows.inactive.remove(&next_id) {
                    next_state.swap_with_app(self);
                }
                self.main_windows.active_id = Some(next_id);
                self.main_window_id = Some(next_id);
                self.session_ui_projection.prepare(
                    desktop_session::session::ui_projection::ProjectionChange::All,
                );
                #[cfg(not(target_arch = "wasm32"))]
                {
                    crate::app::workbench_projects::close_workspace_picker(self);
                }
                self.workspace_state.project_tools_menu_path = None;
                self.workspace_state.session_menu_id = None;
                self.workspace_state.session_menu_anchor = None;
                self.model_popover_hover = None;
            } else {
                self.main_windows.active_id = None;
                self.main_window_id = None;
            }
        }
        if self.main_windows.len() == 1 {
            self.main_tabs.content_changed = true;
        }
        true
    }

    pub(crate) fn with_window_context<R>(
        &mut self,
        id: iced::window::Id,
        f: impl FnOnce(&mut Self) -> R,
    ) -> Option<R> {
        if !self.main_windows.contains(id) {
            return None;
        }
        let previous = self.main_windows.active_id();
        let background = previous.is_some_and(|prev| prev != id);
        if background {
            self.main_windows.enter_background_update();
        }
        self.swap_in_window(id);
        let result = f(self);
        if let Some(prev) = previous
            && prev != id
            && self.main_windows.contains(prev)
            && self.main_windows.active_id() == Some(id)
        {
            self.swap_in_window(prev);
        }
        if background {
            self.main_windows.leave_background_update();
        }
        Some(result)
    }

    pub(crate) fn window_snapshot(&self, id: iced::window::Id) -> Option<WindowSnapshot<'_>> {
        if self.main_windows.active_id == Some(id)
            || (self.main_windows.is_empty() && self.main_window_id == Some(id))
        {
            return Some(WindowSnapshot {
                screen: self.navigation_tabs.screen,
                project_path: self.navigation_tabs.project_path.as_deref(),
                active_session_id: self.session_state.active_session_id.as_deref(),
                window_size: self.window_size,
                window_position: self.window_position,
                window_focused: self.work_browser.window_focused,
                main_tabs: &self.main_tabs,
                navigation_tabs: &self.navigation_tabs,
                navigation_mode: &self.navigation_mode,
                file_manager: &self.file_manager,
            });
        }
        self.main_windows.inactive_state(id).map(|state| WindowSnapshot {
            screen: state.navigation_tabs.screen,
            project_path: state.navigation_tabs.project_path.as_deref(),
            active_session_id: state.active_session_id.as_deref(),
            window_size: state.window_size,
            window_position: state.window_position,
            window_focused: state.work_browser.window_focused,
            main_tabs: &state.main_tabs,
            navigation_tabs: &state.navigation_tabs,
            navigation_mode: &state.navigation_mode,
            file_manager: &state.file_manager,
        })
    }
}

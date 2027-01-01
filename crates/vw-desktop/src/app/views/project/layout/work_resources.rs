use crate::app::components::{file_tree, preview_panel};
use crate::app::state::{WorkResourceMode, WorkspaceMode};
use crate::app::{App, Message, message::ViewMessage, resource_tabs, subagents};
use desktop_assets::assets::{Icon, file_icon_for};
use desktop_navigation::view_layout::drag::HorizontalPane;
use desktop_workspace::views::project::layout::{floating_files, work_resources as resources};
use iced::{Element, Length, widget::container};

pub(super) use resources::ResourceBodyKind;

pub(crate) fn selected_mode(app: &App, mode: WorkspaceMode) -> WorkResourceMode {
    let selected = match mode {
        WorkspaceMode::Work => app.navigation_workspace.work_resource_mode,
        WorkspaceMode::Code => app.navigation_workspace.code_resource_mode,
    };
    match selected {
        WorkResourceMode::Dynamic(id) if !resource_tabs::panel_owns(app, id) => {
            resource_tabs::last_fixed_mode(app, mode)
        }
        _ => selected,
    }
}

pub(crate) fn code_resources_visible(app: &App) -> bool {
    !app.navigation_workspace.code_resources_hidden
        && (app.file_manager.show_file_manager || code_preview_enabled(app))
}

pub(crate) fn panel_visible(app: &App, mode: WorkspaceMode) -> bool {
    match mode {
        WorkspaceMode::Work => app.navigation_workspace.resources_showing(),
        WorkspaceMode::Code => {
            !app.chat_interaction.chat_panel_fullscreen
                && if app.chat_interaction.chat_panel_half_fullscreen {
                    !app.navigation_workspace.code_resources_hidden
                        && app.file_manager.show_file_manager
                } else {
                    code_resources_visible(app)
                }
        }
    }
}

fn code_preview_enabled(app: &App) -> bool {
    app.navigation_panels.show_diff
        || app.git.git_diff_fullscreen
        || app.git.git_diff_half_fullscreen
}

pub(crate) fn tab_visible(app: &App, tab: WorkResourceMode) -> bool {
    resource_tabs::active_promoted(app).is_none() && panel_tab_visible(app, tab)
}

pub(crate) fn panel_tab_visible(app: &App, tab: WorkResourceMode) -> bool {
    let mode = app.navigation_mode.workspace_mode;
    selected_mode(app, mode) == tab
        && panel_visible(app, mode)
        && (mode == WorkspaceMode::Work || !app.chat_interaction.chat_panel_half_fullscreen)
}

pub(crate) fn preview_visible(app: &App) -> bool {
    tab_visible(app, WorkResourceMode::WorkspaceFiles)
        && match app.navigation_mode.workspace_mode {
            WorkspaceMode::Work => app.navigation_workspace.work_show_diff,
            WorkspaceMode::Code => code_preview_enabled(app),
        }
}

pub(super) fn body_kind(mode: WorkResourceMode, has_subagents: bool) -> ResourceBodyKind {
    match mode {
        WorkResourceMode::Subagents if has_subagents => ResourceBodyKind::Subagents,
        WorkResourceMode::Overview | WorkResourceMode::Subagents => ResourceBodyKind::Overview,
        #[cfg(target_arch = "wasm32")]
        WorkResourceMode::Browser => ResourceBodyKind::Overview,
        #[cfg(not(target_arch = "wasm32"))]
        WorkResourceMode::Browser => ResourceBodyKind::Browser,
        WorkResourceMode::WorkspaceFiles => ResourceBodyKind::WorkspaceFiles,
        WorkResourceMode::Dynamic(id) => ResourceBodyKind::Dynamic(id),
    }
}

pub(super) fn overview_model(app: &App) -> resources::OverviewModel {
    let title = resources::active_session_title(
        app.session_state.active_session_id.as_deref(),
        app.session_state
            .sessions
            .iter()
            .chain(
                app.workspace_state.project_sessions.values().flat_map(|sessions| sessions.iter()),
            )
            .map(|s| (s.id.as_str(), s.title.as_str())),
        app.general_settings.desktop_locale,
    );
    resources::overview_model(
        app.navigation_tabs.project_path.as_deref(),
        title,
        app.navigation_tabs
            .project_path
            .as_ref()
            .and_then(|p| app.workspace_state.project_sessions.get(p))
            .map(Vec::len),
        app.session_state.sessions.iter().map(|s| s.directory.as_str()),
        app.git.git_changed_files.len(),
        app.git.selected_branch.as_deref(),
        crate::app::components::git_panel::displayed_repo_path(app).is_some(),
        app.general_settings.desktop_locale,
    )
}
fn horizontal_pane(mode: WorkspaceMode) -> HorizontalPane {
    match mode {
        WorkspaceMode::Work => HorizontalPane::WorkResources,
        WorkspaceMode::Code => HorizontalPane::CodeResources,
    }
}

fn event(resource_event: resources::ResourceEvent, mode: WorkspaceMode) -> Message {
    Message::View(Box::new(match resource_event {
        resources::ResourceEvent::ModeSelected(tab) => {
            ViewMessage::WorkResourceModeSelected(match tab {
                ResourceBodyKind::Overview => WorkResourceMode::Overview,
                ResourceBodyKind::Subagents => WorkResourceMode::Subagents,
                ResourceBodyKind::WorkspaceFiles => WorkResourceMode::WorkspaceFiles,
                ResourceBodyKind::Browser => WorkResourceMode::Browser,
                ResourceBodyKind::Dynamic(id) => WorkResourceMode::Dynamic(id),
            })
        }
        resources::ResourceEvent::FileManagerDragStarted { width, min_width, max_width } => {
            ViewMessage::HorizontalPaneDragStarted {
                pane: horizontal_pane(mode),
                width,
                min_width,
                max_width,
            }
        }
        resources::ResourceEvent::FloatingToggled => ViewMessage::ToggleWorkspaceFilesFloating,
        resources::ResourceEvent::HalfFullscreenToggled => {
            ViewMessage::WorkResourceHalfFullscreenToggled
        }
        resources::ResourceEvent::FullscreenToggled => ViewMessage::WorkResourceFullscreenToggled,
        resources::ResourceEvent::PanelToggled => ViewMessage::ToggleWorkspacePanel,
    }))
}

fn files_visible(app: &App, mode: WorkspaceMode) -> bool {
    match mode {
        WorkspaceMode::Work => app.navigation_workspace.work_show_file_manager,
        WorkspaceMode::Code => app.file_manager.show_file_manager,
    }
}

pub(super) fn float_over_chat(app: &App, mode: WorkspaceMode, file_only: bool) -> bool {
    app.layout_drag.workspace_files_floating
        && panel_visible(app, mode)
        && files_visible(app, mode)
        && (file_only || selected_mode(app, mode) == WorkResourceMode::WorkspaceFiles)
        && (file_only || !preview_visible(app))
}

pub(super) fn float_files<'a>(
    app: &App,
    mode: WorkspaceMode,
    base: Element<'a, Message>,
    files: Element<'a, Message>,
) -> Element<'a, Message> {
    let pane = horizontal_pane(mode);
    let keep_open = floating_files::interacting(&app.file_tree_interaction)
        || app.project_find.find_results_tab_menu_id.is_some()
        || app.session_state.chat_context_menu.file.is_some();
    floating_files::view(
        base,
        files,
        file_width(app, mode),
        app.layout_drag.file_tree_left,
        keep_open,
        app.layout_drag.dragging_horizontal_pane(pane),
        move |width, min_width, max_width| {
            Message::View(Box::new(ViewMessage::HorizontalPaneDragStarted {
                pane,
                width,
                min_width,
                max_width,
            }))
        },
    )
}

fn file_width(app: &App, mode: WorkspaceMode) -> f32 {
    match mode {
        WorkspaceMode::Work => app.layout_drag.work_file_manager_width.unwrap_or(286.0),
        WorkspaceMode::Code => app.layout_drag.file_manager_width,
    }
}

fn workspace_files(
    app: &App,
    mode: WorkspaceMode,
    file_only: bool,
    event: fn(resources::ResourceEvent) -> Message,
) -> Element<'_, Message> {
    let show_preview = match mode {
        WorkspaceMode::Work => app.navigation_workspace.work_show_diff,
        WorkspaceMode::Code => !file_only && code_preview_enabled(app),
    };
    match (show_preview, files_visible(app, mode)) {
        (true, true) if app.layout_drag.workspace_files_floating => {
            float_files(app, mode, preview_panel::project_view(app), file_tree::view_file_manager(app))
        }
        (true, true) => {
            resources::workspace_files(
                file_width(app, mode),
                app.layout_drag.file_tree_left,
                move || (preview_panel::project_view(app), file_tree::view_file_manager(app)),
                event,
            )
        }
        (_, true) => container(file_tree::view_file_manager(app))
            .width(Length::Fill)
            .height(Length::Fill)
            .padding(6)
            .into(),
        _ => preview_panel::project_view(app),
    }
}

pub(super) fn view(app: &App, mode: WorkspaceMode, file_only: bool) -> Element<'_, Message> {
    let selected_mode =
        if file_only { WorkResourceMode::WorkspaceFiles } else { selected_mode(app, mode) };
    let has_subagents = subagents::has_panel(app, selected_mode == WorkResourceMode::Subagents);
    let kind = body_kind(selected_mode, has_subagents);
    let (fullscreen, half_fullscreen, event): (_, _, fn(_) -> _) = match mode {
        WorkspaceMode::Work => (
            app.navigation_workspace.work_resource_fullscreen,
            app.navigation_workspace.work_resource_half_fullscreen,
            |message| event(message, WorkspaceMode::Work),
        ),
        WorkspaceMode::Code => (
            app.git.git_diff_fullscreen && !file_only,
            app.git.git_diff_half_fullscreen && !file_only,
            |message| event(message, WorkspaceMode::Code),
        ),
    };
    let body = match kind {
        ResourceBodyKind::Overview => {
            resources::overview(overview_model(app), app.general_settings.desktop_locale)
        }
        ResourceBodyKind::Subagents => subagents::view(app, false),
        ResourceBodyKind::WorkspaceFiles => workspace_files(app, mode, file_only, event),
        ResourceBodyKind::Browser => crate::app::message::view::panel::work_browser::view(app),
        ResourceBodyKind::Dynamic(id) => resource_tabs::view(app, id),
    };
    let dynamic_id = match kind {
        ResourceBodyKind::Dynamic(id) => Some(id),
        _ => None,
    };
    let has_panel_tabs = resource_tabs::has_panel_tabs(app);
    resources::view_with_translucent_backdrop(
        kind,
        fullscreen,
        half_fullscreen,
        app.general_settings.desktop_locale,
        body,
        has_subagents.then(|| subagents::message(subagents::Event::Refresh)),
        resources::ResourceTabs {
            files_floating: (kind == ResourceBodyKind::WorkspaceFiles && files_visible(app, mode))
                .then_some(app.layout_drag.workspace_files_floating),
            show_browser: cfg!(not(target_arch = "wasm32")),
            browser_title: app.work_browser.title.as_deref(),
            workspace_file_icon: app.navigation_tabs.active_preview_path.as_deref()
                .map_or(Icon::Document, file_icon_for),
            additional: if !file_only && (cfg!(not(target_arch = "wasm32")) || has_panel_tabs) {
                Some(Box::new(move || resource_tabs::strip(app, dynamic_id)))
            } else {
                None
            },
        },
        event,
        crate::app::components::top_bar::is_panoramic_theme(app),
    )
}

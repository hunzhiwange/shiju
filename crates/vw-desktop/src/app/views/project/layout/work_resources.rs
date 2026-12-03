use crate::app::{App, Message, state::WorkResourceMode, message::ViewMessage};
use crate::app::components::{file_tree, preview_panel};
use crate::app::subagents;
use desktop_navigation::view_layout::drag::HorizontalPane;
use desktop_workspace::views::project::layout::work_resources as resources;
pub(super) use resources::ResourceBodyKind;
pub(super) fn body_kind(app: &App) -> ResourceBodyKind { mode(app.navigation_workspace.work_resource_mode) }
fn mode(mode: WorkResourceMode) -> ResourceBodyKind {
    match mode {
        WorkResourceMode::Overview => ResourceBodyKind::Overview,
        WorkResourceMode::Subagents => ResourceBodyKind::Subagents,
        WorkResourceMode::WorkspaceFiles => ResourceBodyKind::WorkspaceFiles,
        WorkResourceMode::Browser => ResourceBodyKind::Browser,
    }
}
pub(super) fn overview_model(app: &App) -> resources::OverviewModel {
    let title = resources::active_session_title(app.session_state.active_session_id.as_deref(), app.session_state.sessions.iter().chain(app.workspace_state.project_sessions.values().flat_map(|sessions| sessions.iter())).map(|s| (s.id.as_str(), s.title.as_str())),app.general_settings.desktop_locale);
    resources::overview_model(app.navigation_tabs.project_path.as_deref(),title,app.navigation_tabs.project_path.as_ref().and_then(|p| app.workspace_state.project_sessions.get(p)).map(Vec::len),app.session_state.sessions.iter().map(|s| s.directory.as_str()),app.git.git_changed_files.len(),app.git.selected_branch.as_deref(),crate::app::components::git_panel::git_repo_path_for_app(app).is_some(),app.general_settings.desktop_locale)
}
fn event(event: resources::ResourceEvent) -> Message { Message::View(match event {
    resources::ResourceEvent::ModeSelected(value) => ViewMessage::WorkResourceModeSelected(match value {
        ResourceBodyKind::Overview => WorkResourceMode::Overview,
        ResourceBodyKind::Subagents => WorkResourceMode::Subagents,
        ResourceBodyKind::WorkspaceFiles => WorkResourceMode::WorkspaceFiles,
        ResourceBodyKind::Browser => WorkResourceMode::Browser,
    }),
    resources::ResourceEvent::SplitRatioChanged(ratio)=>ViewMessage::WorkSplitRatioChanged(ratio),
    resources::ResourceEvent::FileManagerDragStarted { width, min_width, max_width } => {
        ViewMessage::HorizontalPaneDragStarted {
            pane: HorizontalPane::WorkResources,
            width,
            min_width,
            max_width,
        }
    }
    resources::ResourceEvent::HalfFullscreenToggled=>ViewMessage::WorkResourceHalfFullscreenToggled,
    resources::ResourceEvent::FullscreenToggled=>ViewMessage::WorkResourceFullscreenToggled,
}) }
pub(super) fn view(app: &App, _radius: f32) -> iced::Element<'_,Message> {
    let kind = body_kind(app);
    let body = match kind {
        ResourceBodyKind::Overview => {
            let overview = resources::overview(overview_model(app), app.general_settings.desktop_locale);
            if app.session_state.active_session_id.is_some() {
                iced::widget::column![overview, subagents::overview(app)].spacing(12).into()
            } else {
                overview
            }
        }
        ResourceBodyKind::Subagents => subagents::view(app, false),
        ResourceBodyKind::WorkspaceFiles => resources::workspace_files(
            app.layout_drag.work_file_manager_width,
            move || (file_tree::view_file_manager(app), preview_panel::view(app)),
            event,
        ),
        ResourceBodyKind::Browser=>crate::app::message::view::panel::work_browser::view(app),
    };
    let refresh = (kind == ResourceBodyKind::Subagents && app.session_state.active_session_id.is_some())
        .then(|| subagents::message(subagents::Event::Refresh));
    resources::view(
        kind,
        app.navigation_workspace.work_resource_fullscreen,
        app.navigation_workspace.work_resource_half_fullscreen,
        app.navigation_workspace.work_split_ratio,
        app.general_settings.desktop_locale,
        body,
        refresh,
        event,
    )
}

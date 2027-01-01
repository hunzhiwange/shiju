use crate::app::{App, Message, message};
pub(super) use desktop_workspace::views::project::components::sessions_panel as domain;
pub(in crate::app::views::project) fn map(event: domain::Message) -> Message {
 match event {
 domain::Message::Open | domain::Message::HeaderToolsToggle => Message::None,
 domain::Message::Project(event) => Message::Project(Box::new(match event {
domain::events::ProjectMessage::OpenRecentPressed(value) => message::ProjectMessage::OpenRecentPressed(value),
domain::events::ProjectMessage::ProjectToolsMenuToggled(value) => message::ProjectMessage::ProjectToolsMenuToggled(value),
domain::events::ProjectMessage::ProjectEditOpened(value) => message::ProjectMessage::ProjectEditOpened(value),
domain::events::ProjectMessage::ProjectCopyPathPressed(path) => message::ProjectMessage::ProjectCopyPathPressed(path),
domain::events::ProjectMessage::RecentRevealPressed(value) => message::ProjectMessage::RecentRevealPressed(value),
domain::events::ProjectMessage::RecentRemovePressed(value) => message::ProjectMessage::RecentRemovePressed(value),
domain::events::ProjectMessage::ProjectLoadSessions(value) => message::ProjectMessage::ProjectLoadSessions(value),
domain::events::ProjectMessage::ProjectLoadMoreSessions(value) => message::ProjectMessage::ProjectLoadMoreSessions(value),
domain::events::ProjectMessage::SessionRenamePressed(value) => message::ProjectMessage::SessionRenamePressed(value),
domain::events::ProjectMessage::SessionArchivePressed(value) => message::ProjectMessage::SessionArchivePressed(value),
domain::events::ProjectMessage::SessionDeletePressed(value) => message::ProjectMessage::SessionDeletePressed(value),
domain::events::ProjectMessage::ProjectToolsMenuClosed => message::ProjectMessage::ProjectToolsMenuClosed,
domain::events::ProjectMessage::SessionMenuClose => message::ProjectMessage::SessionMenuClose,
domain::events::ProjectMessage::OpenProjectSessionPressed(path, id) => message::ProjectMessage::OpenProjectSessionPressed(path, id),
domain::events::ProjectMessage::SessionRightClicked(id, x, y) => message::ProjectMessage::SessionRightClicked(id, x, y),
domain::events::ProjectMessage::SessionPinPressed(project, id, pinned) => message::ProjectMessage::SessionPinPressed(project, id, pinned),
domain::events::ProjectMessage::ProjectSessionListScrollChanged { project_path, has_vertical_scrollbar } => message::ProjectMessage::ProjectSessionListScrollChanged { project_path, has_vertical_scrollbar },
})),
 domain::Message::ToggleBoard => Message::TaskBoard(Box::new(message::TaskBoardMessage::ToggleBoard)),
 domain::Message::NewSession(event) => super::new_session::map(event),
 domain::Message::TaskGroupToggled(group) => Message::View(Box::new(message::ViewMessage::CodeTaskGroupToggled(group))),
 domain::Message::CustomSectionToggled(id) => Message::View(Box::new(message::ViewMessage::CodeCustomSectionToggled(id))),
 domain::Message::CustomSectionMenuToggled(key) => Message::View(Box::new(message::ViewMessage::CustomSectionMenuToggled(key))),
 domain::Message::CustomSectionMenuClosed => Message::View(Box::new(message::ViewMessage::CustomSectionMenuClosed)),
 domain::Message::OpenCreateCustomSectionModal => Message::View(Box::new(message::ViewMessage::OpenCreateCustomSectionModal(None))),
 domain::Message::OpenRenameCustomSectionModal(id) => Message::View(Box::new(message::ViewMessage::OpenRenameCustomSectionModal(id))),
 domain::Message::DeleteCustomSection(id) => Message::View(Box::new(message::ViewMessage::DeleteCustomSection(id))),
 domain::Message::SetCustomSectionSortMode(id, mode) => Message::View(Box::new(message::ViewMessage::SetCustomSectionSortMode(id, mode))),
 domain::Message::MarkCustomSectionAllRead { section_id, project_path } => Message::View(Box::new(message::ViewMessage::MarkCustomSectionAllRead { section_id, project_path: Some(project_path) })),
 domain::Message::ArchiveCustomSectionChats { section_id, project_path } => Message::View(Box::new(message::ViewMessage::ArchiveCustomSectionChats { section_id, project_path: Some(project_path) })),
 domain::Message::CreateNewChatInSection { placement, project_path } => Message::View(Box::new(message::ViewMessage::CreateNewChatInSection { placement, project_path: Some(project_path) })),
 domain::Message::CustomSectionDrag { scope, section_id, visible, event } => Message::View(Box::new(message::ViewMessage::CustomSectionDrag { scope, section_id, kind: crate::app::state::CustomSectionItemKind::Session, visible, event })),
 domain::Message::CreateCustomSectionForSession { project_id, session_id } => Message::View(Box::new(message::ViewMessage::OpenCreateCustomSectionModal(Some(crate::app::state::CustomSectionTarget::Session { project_id, session_id })))),
 domain::Message::AssignSessionSection { project_id, session_id, section_id } => Message::View(Box::new(message::ViewMessage::AssignSessionCustomSection { project_id, session_id, section_id })),
 domain::Message::ShareSession { session_id, directory } => Message::View(Box::new(message::ViewMessage::ShareSession { session_id, directory })),
 domain::Message::CopySessionMarkdown { session_id, directory } => Message::View(Box::new(message::ViewMessage::CopySessionMarkdown { session_id, directory })),
 domain::Message::SessionAction(action) => Message::View(Box::new(message::ViewMessage::SessionAction(action))),
 domain::Message::CopySessionDirectory(directory) => Message::View(Box::new(message::ViewMessage::CopySessionDirectory(directory))),
 domain::Message::ToggleSessionUnread { session_id, unread } => Message::View(Box::new(message::ViewMessage::ToggleSessionUnread { session_id, unread })),
 domain::Message::MoveSessionToProject { session_id, source_directory, target_directory } => Message::View(Box::new(message::ViewMessage::MoveSessionToProject { session_id, source_directory, target_directory })),
 domain::Message::ForkSession { session_id, directory, mode } => Message::View(Box::new(message::ViewMessage::ForkSessionFromMenu { session_id, directory, mode })),
 domain::Message::OpenSessionInNewWindow { session_id, directory } => Message::View(Box::new(message::ViewMessage::OpenSessionInNewWindow { session_id, directory })),
 domain::Message::SessionDetailsHovered { session_id, project_id, directory } => Message::SessionDetailsHovered { session_id: Box::new(session_id), project_id: Box::new(project_id), directory: Box::new(directory) },
 }
}
pub(crate) fn header_menu(app: &App, can_compact: bool) -> Option<iced::Element<'static, Message>> {
    use desktop_workspace::views::project::layout::work_sidebar::project_label;
    let id = app.session_state.active_session_id.as_ref()?;
    let info = app
        .session_state
        .sessions
        .iter()
        .chain(app.workspace_state.project_sessions.values().flatten())
        .find(|session| &session.id == id && !session.is_first_response_pending())?;
    let owner = message::project::helpers::find_session_project_path(app, id);
    let workspace = &app.workspace_state;
    let projects = workspace
        .recent_projects
        .iter()
        .map(|path| domain::SessionMenuProjectTarget {
            path: path.clone(),
            label: project_label(
                &workspace.recent_projects,
                &workspace.recent_projects_edits,
                path,
            ),
            is_current: owner.as_ref() == Some(path),
        })
        .collect();
    let sections = &app.navigation_sidebar.custom_sections;
    let status = super::session_row::status_for_session(app, id);
    let spec = domain::SessionMenuSpec {
        project_id: info.project_id.clone(),
        session_id: id.clone(),
        directory: info.directory.clone(),
        pinned: app.session_ui_projection.pinned.contains(&(info.project_id.clone(), id.clone())),
        unread: status == super::session_row::SessionRowStatus::Updated,
        follow_up: sections.menu_follow_up(id, info.time.updated, status),
        presets: sections.snooze_presets.unwrap_or_default(),
        compact: Some(can_compact),
        projects,
        custom_sections: &sections.sections,
        current_section_id: sections.section_id_for_session(id),
    };
    Some(
        domain::build_session_menu_with_spec(
            crate::app::i18n::I18n::new(app.general_settings.desktop_locale),
            spec,
        )
        .map(|event| {
            Message::Batch(vec![Message::View(Box::new(message::ViewMessage::ClosePopovers)), map(event)])
        }),
    )
}

fn input(app: &App) -> domain::Input<'_> {
 let drafts = super::session_row::running_draft_sessions(app).map(|(path, info)| (path.to_owned(), info)).collect::<Vec<_>>();
 let rows = app.workspace_state.project_sessions.values().flat_map(|sessions| domain::session_tree_projection(sessions, usize::MAX, &app.session_ui_projection.pinned).rows.into_iter().map(|row| row.session)).chain(drafts.iter().map(|(_, info)| info)).map(|info| {
 let mut row = super::session_row::row_input(app, &info.id, &info.title, info.time.updated);
 row.pinned = app.session_ui_projection.pinned.contains(&(info.project_id.clone(), info.id.clone()));
 (info.id.clone(), (row, super::session_row::status_for_session(app, &info.id).into()))
 }).collect();
 domain::Input { desktop_locale: app.general_settings.desktop_locale, pinned: &app.session_ui_projection.pinned,
 collapsed_groups: &app.navigation_sidebar.code_task_collapsed_groups,
 custom_sections: &app.navigation_sidebar.custom_sections,
 custom_section_menu: app.navigation_sidebar.custom_section_menu.as_ref(),
 custom_section_drag: app.navigation_sidebar.custom_section_drag.as_ref(),
 session_menu_id: &app.workspace_state.session_menu_id, session_menu_anchor: app.workspace_state.session_menu_anchor, rows, drafts,
 recent_projects: &app.workspace_state.recent_projects, recent_projects_edits: &app.workspace_state.recent_projects_edits,
 project_sessions_loading: &app.workspace_state.project_sessions_loading, project_session_load_counts: &app.workspace_state.project_session_load_counts,
 project_session_has_vertical_scrollbar: &app.workspace_state.project_session_has_vertical_scrollbar, project_sessions: &app.workspace_state.project_sessions,
 project_tools_menu_path: &app.workspace_state.project_tools_menu_path,
 new_session: super::new_session::button_input(app), }
}
pub fn project_sessions_panel(app: &App, path: Option<String>) -> iced::Element<'_, Message> {
    #[cfg(not(target_arch = "wasm32"))]
    if path.is_some()
        && path.as_deref() == crate::app::workbench_projects::workspace_picker_target(app, false)
    {
        return domain::project_sessions_panel_with_header(
            &input(app),
            path,
            |title, path| {
                workspace_project_header(
                    app,
                    title,
                    path,
                    message::ProjectMessage::ProjectToolsMenuToggled(path.to_owned()),
                    app.workspace_state.project_tools_menu_path.as_deref() == Some(path),
                    false,
                )
            },
            map,
        );
    }
    domain::project_sessions_panel(&input(app), path).map(map)
}

pub(in crate::app::views::project) fn workspace_project_header<'a>(
    app: &'a App,
    title: String,
    path: &str,
    toggle_tools: message::ProjectMessage,
    show_tools_menu: bool,
    refreshing: bool,
) -> iced::Element<'a, Message> {
    #[cfg(not(target_arch = "wasm32"))]
    let title = crate::app::components::workbench_sidebar::workspace_project_title(app, title, path);
    #[cfg(target_arch = "wasm32")]
    let title = domain::project_title_label(title).into();
    domain::project_sessions_header_with_title(
        crate::app::i18n::I18n::new(app.general_settings.desktop_locale),
        title,
        path.to_owned(),
        Message::Project(Box::new(toggle_tools)),
        show_tools_menu,
        refreshing,
        map,
    )
}
#[cfg(test)]
pub fn build_session_menu<'a>(i18n: crate::app::i18n::I18n, id: String) -> iced::Element<'a, Message> { domain::build_session_menu(i18n, id).map(map) }
#[cfg(test)]
pub fn project_sessions_header_with_tools<'a>(i18n: crate::app::i18n::I18n, title: String, path: String, clickable: bool, toggle: message::ProjectMessage, show: bool, refreshing: bool) -> iced::Element<'a, Message> { domain::project_sessions_header_with_tools(i18n, title, path, clickable, domain::Message::HeaderToolsToggle, show, refreshing).map(move |event| match event { domain::Message::HeaderToolsToggle => Message::Project(Box::new(toggle.clone())), other => map(other) }) }

#[cfg(test)]
fn session_items_list<'a>(app: &App, path: &str, sessions: Option<&Vec<session_info::Info>>, title: &str, count: usize, loading: bool) -> iced::Element<'a, Message> {
 let mut input = input(app);
 if let Some(sessions) = sessions { for info in sessions { let mut row = super::session_row::row_input(app, &info.id, &info.title, info.time.updated); row.pinned = app.session_ui_projection.pinned.contains(&(info.project_id.clone(), info.id.clone())); input.rows.insert(info.id.clone(), (row, super::session_row::status_for_session(app, &info.id).into())); } }
 domain::session_items_list(&input, path, sessions, title, count, loading).map(map)
}
#[cfg(test)]
#[path = "sessions_panel_tests.rs"]
mod sessions_panel_tests;

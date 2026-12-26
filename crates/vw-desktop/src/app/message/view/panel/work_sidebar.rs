use super::ViewMessage;
use crate::app::{App, Message};
use desktop_navigation::panel::work_sidebar as domain;
use iced::Task;

pub(super) fn update(app: &mut App, message: ViewMessage) -> Task<Message> {
    if matches!(message, ViewMessage::WorkProjectHome) {
        if app.navigation_tabs.screen.shows_workspace_session_sidebar() {
            return match app.navigation_tabs.project_path.clone() {
                Some(path) => app.open_project_and_index(path),
                None => super::tabs::update(app, ViewMessage::GoHome),
            };
        }
        if domain::project_home(
            app.navigation_tabs.screen,
            app.navigation_tabs.project_path.is_some(),
            app.session_state.active_session_id.is_some(),
            &mut app.navigation_workspace,
        ) {
            app.stash_active_session_view();
            app.session_state.active_session_id = None;
            app.chat_view.chat.clear();
            app.chat_view.chat_message_ids.clear();
            app.chat_view.usage = Default::default();
            app.chat_view.active_session_view_state = Default::default();
            app.chat_view.chat_panel_mode = Default::default();
            app.invalidate_chat_ui_state();
        }
        return Task::none();
    }
    let message = match message {
        ViewMessage::WorkSidebarToggled => domain::Message::WorkSidebarToggled,
        ViewMessage::WorkSidebarFilterToggled => domain::Message::WorkSidebarFilterToggled,
        ViewMessage::WorkSidebarFilterClosed => domain::Message::WorkSidebarFilterClosed,
        ViewMessage::WorkSidebarMoreOpened => domain::Message::WorkSidebarMoreOpened,
        ViewMessage::WorkSidebarMoreClosed => domain::Message::WorkSidebarMoreClosed,
        ViewMessage::WorkSidebarProjectNavHovered(hovered) => {
            domain::Message::WorkSidebarProjectNavHovered(hovered)
        }
        ViewMessage::WorkSidebarFilterScopeSelected(scope) => {
            domain::Message::WorkSidebarFilterScopeSelected(scope)
        }
        ViewMessage::WorkSidebarFilterStatusSelected(status) => {
            domain::Message::WorkSidebarFilterStatusSelected(status)
        }
        ViewMessage::WorkSidebarFilterTimeSelected(time) => {
            domain::Message::WorkSidebarFilterTimeSelected(time)
        }
        ViewMessage::WorkSidebarFilterReset => domain::Message::WorkSidebarFilterReset,
        ViewMessage::WorkSidebarTabSelected(tab) => domain::Message::WorkSidebarTabSelected(tab),
        ViewMessage::WorkSidebarLoadMorePressed => domain::Message::WorkSidebarLoadMorePressed,
        ViewMessage::WorkSidebarSpaceTasksLoadMorePressed(project_path) => {
            domain::Message::WorkSidebarSpaceTasksLoadMorePressed(project_path)
        }
        ViewMessage::WorkSpacePickerToggled => domain::Message::WorkSpacePickerToggled,
        ViewMessage::WorkSpacePickerClosed => domain::Message::WorkSpacePickerClosed,
        ViewMessage::WorkSpacePickerQueryChanged(query) => {
            domain::Message::WorkSpacePickerQueryChanged(query)
        }
        ViewMessage::WorkTaskGroupToggled(group) => domain::Message::WorkTaskGroupToggled(group),
        ViewMessage::WorkSpaceTaskGroupToggled(project_path, group) => {
            domain::Message::WorkSpaceTaskGroupToggled(project_path, group)
        }
        ViewMessage::CodeTaskGroupToggled(group) => domain::Message::CodeTaskGroupToggled(group),
        ViewMessage::WorkCustomSectionToggled(section_id) => {
            domain::Message::WorkCustomSectionToggled(section_id)
        }
        ViewMessage::CodeCustomSectionToggled(section_id) => {
            domain::Message::CodeCustomSectionToggled(section_id)
        }
        ViewMessage::WorkSpaceSectionToggled(group_key) => {
            domain::Message::WorkSpaceSectionToggled(group_key)
        }
        ViewMessage::WorkSpaceInnerCustomSectionToggled(project_path, section_id) => {
            domain::Message::WorkSpaceInnerCustomSectionToggled(project_path, section_id)
        }
        ViewMessage::CustomSectionMenuToggled(key) => {
            app.workspace_state.session_menu_id = None;
            app.workspace_state.session_menu_anchor = None;
            app.workspace_state.project_tools_menu_path = None;
            domain::Message::CustomSectionMenuToggled(key)
        }
        ViewMessage::CustomSectionMenuClosed => domain::Message::CustomSectionMenuClosed,
        ViewMessage::OpenCreateCustomSectionModal(target) => {
            app.workspace_state.session_menu_id = None;
            app.workspace_state.session_menu_anchor = None;
            app.workspace_state.project_tools_menu_path = None;
            domain::Message::OpenCreateCustomSectionModal(target)
        }
        ViewMessage::OpenRenameCustomSectionModal(section_id) => {
            app.workspace_state.session_menu_id = None;
            app.workspace_state.session_menu_anchor = None;
            app.workspace_state.project_tools_menu_path = None;
            let fallback_name = builtin_section_fallback_name(app, &section_id);
            domain::Message::OpenRenameCustomSectionModal { section_id, fallback_name }
        }
        ViewMessage::CustomSectionModalNameChanged(name) => {
            domain::Message::CustomSectionModalNameChanged(name)
        }
        ViewMessage::CustomSectionModalCancelled => domain::Message::CustomSectionModalCancelled,
        ViewMessage::CustomSectionModalSubmitted => {
            if let Some(crate::app::state::CustomSectionModalMode::ArchiveChats {
                section_id,
                project_path,
                ..
            }) = app
                .navigation_sidebar
                .custom_section_modal
                .as_ref()
                .map(|modal| modal.mode.clone())
            {
                app.navigation_sidebar.custom_section_modal = None;
                let ids = collect_custom_section_archivable_session_ids(
                    app,
                    &section_id,
                    project_path.as_deref(),
                );
                return crate::app::message::project::archive_sessions_batch(app, ids);
            }
            domain::Message::CustomSectionModalSubmitted
        }
        ViewMessage::DeleteCustomSection(section_id) => {
            domain::Message::DeleteCustomSection(section_id)
        }
        ViewMessage::SetCustomSectionSortMode(section_id, sort_mode) => {
            let mut assigned_sessions: Vec<(u64, String)> = Vec::new();
            let mut seen_sessions = std::collections::HashSet::new();
            for session in app
                .session_state
                .sessions
                .iter()
                .chain(app.workspace_state.project_sessions.values().flatten())
            {
                if is_sidebar_session(session)
                    && session_belongs_to_section(app, session, &section_id)
                    && seen_sessions.insert(session.id.clone())
                {
                    assigned_sessions.push((session.time.updated, session.id.clone()));
                }
            }
            assigned_sessions.sort_by(|left, right| {
                right.0.cmp(&left.0).then_with(|| left.1.cmp(&right.1))
            });
            let seed_sessions: Vec<String> =
                assigned_sessions.into_iter().map(|(_, id)| id).collect();

            let mut seed_projects: Vec<String> = app
                .workspace_state
                .recent_projects
                .iter()
                .filter(|path| project_belongs_to_section(app, path, &section_id))
                .cloned()
                .collect();
            app.project_order.sort(&mut seed_projects, |path| path.as_str());

            domain::Message::SetCustomSectionSortMode {
                section_id,
                sort_mode,
                seed_sessions,
                seed_projects,
            }
        }
        ViewMessage::MarkCustomSectionAllRead { section_id, project_path } => {
            app.navigation_sidebar.custom_section_menu = None;
            let mut target_sessions = std::collections::HashSet::new();
            if project_path.is_none() {
                for (sid, sec_id) in &app.navigation_sidebar.custom_sections.session_sections {
                    if sec_id == &section_id {
                        target_sessions.insert(sid.clone());
                    }
                }
            }
            for session in iter_scoped_sessions(app, project_path.as_deref()) {
                if is_sidebar_session(session)
                    && session_belongs_to_section(app, session, &section_id)
                {
                    target_sessions.insert(session.id.clone());
                }
            }
            if project_path.is_none() {
                for (path, sessions) in &app.workspace_state.project_sessions {
                    if project_belongs_to_section(app, path, &section_id) {
                        for session in sessions {
                            if is_sidebar_session(session) {
                                target_sessions.insert(session.id.clone());
                            }
                        }
                    }
                }
            }
            for sid in target_sessions {
                if app
                    .session_state
                    .session_runtime_states
                    .get(&sid)
                    .is_some_and(|runtime| runtime.has_unseen_success)
                {
                    app.mark_session_viewed(&sid);
                }
            }
            return Task::none();
        }
        ViewMessage::ArchiveCustomSectionChats { section_id, project_path } => {
            app.workspace_state.session_menu_id = None;
            app.workspace_state.session_menu_anchor = None;
            app.workspace_state.project_tools_menu_path = None;
            let chat_count = collect_custom_section_archivable_session_ids(
                app,
                &section_id,
                project_path.as_deref(),
            )
            .len();
            let fallback_name = builtin_section_fallback_name(app, &section_id);
            domain::Message::OpenArchiveCustomSectionChatsModal {
                section_id,
                chat_count,
                project_path,
                fallback_name,
            }
        }
        ViewMessage::CreateNewChatInSection { placement, project_path } => {
            return create_new_chat_in_section(app, placement, project_path);
        }
        ViewMessage::CustomSectionDrag { scope, section_id, kind, visible, event } => {
            if matches!(event, desktop_workspace::project_order::view::DragEvent::Start(_)) {
                app.workspace_state.session_menu_id = None;
                app.workspace_state.session_menu_anchor = None;
                app.workspace_state.project_tools_menu_path = None;
            }
            let pin_task =
                if matches!(event, desktop_workspace::project_order::view::DragEvent::Drop) {
                    sync_pin_on_session_drop(app)
                } else {
                    Task::none()
                };
            let result = domain::update(
                &mut app.navigation_sidebar,
                domain::Message::CustomSectionDrag { scope, section_id, kind, visible, event },
            );
            let save_task = result
                .map_or_else(Task::none, |(key, value)| app.save_desktop_preference(key, value));
            return Task::batch([pin_task, save_task]);
        }
        ViewMessage::CustomSectionFinishDrag(event) => {
            let pin_task =
                if matches!(event, desktop_workspace::project_order::view::DragEvent::Drop) {
                    sync_pin_on_session_drop(app)
                } else {
                    Task::none()
                };
            let result = domain::update(
                &mut app.navigation_sidebar,
                domain::Message::CustomSectionFinishDrag(event),
            );
            let save_task = result
                .map_or_else(Task::none, |(key, value)| app.save_desktop_preference(key, value));
            return Task::batch([pin_task, save_task]);
        }
        ViewMessage::AssignSessionCustomSection { project_id, session_id, section_id } => {
            app.workspace_state.session_menu_id = None;
            app.workspace_state.session_menu_anchor = None;
            let unpin_task = if section_id.is_some()
                && !project_id.is_empty()
                && app
                    .session_ui_projection
                    .pinned
                    .contains(&(project_id.clone(), session_id.clone()))
            {
                app.session_ui_projection
                    .apply_pin((project_id.clone(), session_id.clone()), false);
                app.set_session_pin(project_id, session_id.clone(), false)
            } else {
                Task::none()
            };
            let result = domain::update(
                &mut app.navigation_sidebar,
                domain::Message::AssignSessionCustomSection { session_id, section_id },
            );
            let save_task = result
                .map_or_else(Task::none, |(key, value)| app.save_desktop_preference(key, value));
            return Task::batch([unpin_task, save_task]);
        }
        ViewMessage::AssignProjectCustomSection { path, section_id } => {
            app.workspace_state.project_tools_menu_path = None;
            let unpin_task = if section_id.is_some() {
                crate::app::project_order::unpin_if_pinned(app, &path)
            } else {
                Task::none()
            };
            let result = domain::update(
                &mut app.navigation_sidebar,
                domain::Message::AssignProjectCustomSection { path, section_id },
            );
            let save_task = result
                .map_or_else(Task::none, |(key, value)| app.save_desktop_preference(key, value));
            return Task::batch([unpin_task, save_task]);
        }
        _ => return Task::none(),
    };
    let opening_picker = matches!(&message, domain::Message::WorkSpacePickerToggled);
    let query_changed = matches!(&message, domain::Message::WorkSpacePickerQueryChanged(_));
    let opening_section_modal = matches!(
        &message,
        domain::Message::OpenCreateCustomSectionModal(_)
            | domain::Message::OpenRenameCustomSectionModal { .. }
    );
    let pending_submit_target = matches!(&message, domain::Message::CustomSectionModalSubmitted)
        .then(|| {
            app.navigation_sidebar.custom_section_modal.as_ref().and_then(|modal| {
                match &modal.mode {
                    crate::app::state::CustomSectionModalMode::Create { assign_to } => {
                        assign_to.clone()
                    }
                    crate::app::state::CustomSectionModalMode::Rename { .. }
                    | crate::app::state::CustomSectionModalMode::ArchiveChats { .. } => None,
                }
            })
        })
        .flatten();
    let result = domain::update(&mut app.navigation_sidebar, message);
    if opening_section_modal && app.navigation_sidebar.custom_section_modal.is_some() {
        return iced::widget::operation::focus(
            desktop_workspace::views::modals::custom_section::custom_section_input_id(),
        );
    }
    if let Some((key, value)) = result {
        let save_task = app.save_desktop_preference(key, value);
        let unpin_task = match pending_submit_target {
            Some(crate::app::state::CustomSectionTarget::Session { project_id, session_id })
                if !project_id.is_empty()
                    && app
                        .session_ui_projection
                        .pinned
                        .contains(&(project_id.clone(), session_id.clone())) =>
            {
                app.session_ui_projection
                    .apply_pin((project_id.clone(), session_id.clone()), false);
                app.set_session_pin(project_id, session_id, false)
            }
            Some(crate::app::state::CustomSectionTarget::Project { path }) => {
                crate::app::project_order::unpin_if_pinned(app, &path)
            }
            _ => Task::none(),
        };
        return Task::batch([unpin_task, save_task]);
    }
    if app.navigation_sidebar.work_space_picker_open {
        use desktop_chat_input::input_panel::quick_messages;
        use iced::widget::operation;
        if opening_picker {
            return operation::focus(quick_messages::workspace_search_id());
        }
        if query_changed {
            return operation::snap_to(
                quick_messages::workspace_results_id(),
                operation::RelativeOffset::START,
            );
        }
    }
    Task::none()
}

fn resolve_section_new_chat_project(
    app: &App,
    placement: &crate::app::state::NewSessionPlacement,
    explicit_project_path: Option<String>,
) -> Option<String> {
    if let Some(path) = explicit_project_path.filter(|path| !path.trim().is_empty()) {
        return Some(path);
    }
    if let Some(active_path) =
        app.navigation_tabs.project_path.clone().filter(|path| !path.trim().is_empty())
    {
        return Some(active_path);
    }
    if let crate::app::state::NewSessionPlacement::CustomSection(sec_id) = placement {
        let mut best_session: Option<(u64, &str)> = None;
        for (path, sessions) in &app.workspace_state.project_sessions {
            for session in sessions {
                if session.time.archived.is_none()
                    && session.is_user_navigable()
                    && app.navigation_sidebar.custom_sections.section_id_for_session(&session.id)
                        == Some(sec_id.as_str())
                    && best_session.is_none_or(|(best_ts, _)| session.time.updated > best_ts)
                {
                    best_session = Some((session.time.updated, path.as_str()));
                }
            }
        }
        if let Some((_, path)) = best_session {
            return Some(path.to_owned());
        }
        if let Some(path) = app.workspace_state.recent_projects.iter().find(|path| {
            app.navigation_sidebar.custom_sections.section_id_for_project(path)
                == Some(sec_id.as_str())
        }) {
            return Some(path.clone());
        }
    }
    None
}

fn create_new_chat_in_section(
    app: &mut App,
    placement: crate::app::state::NewSessionPlacement,
    explicit_project_path: Option<String>,
) -> Task<Message> {
    app.navigation_sidebar.custom_section_menu = None;
    app.workspace_state.session_menu_id = None;
    app.workspace_state.session_menu_anchor = None;
    app.workspace_state.project_tools_menu_path = None;

    let mut expand_tasks = Vec::new();
    match &placement {
        crate::app::state::NewSessionPlacement::Pinned => {
            let mut collapsed_changed = false;
            if app
                .navigation_sidebar
                .work_task_collapsed_groups
                .remove(&crate::app::state::TaskStatusGroup::Pinned)
            {
                collapsed_changed = true;
            }
            if app
                .navigation_sidebar
                .code_task_collapsed_groups
                .remove(&crate::app::state::TaskStatusGroup::Pinned)
            {
                collapsed_changed = true;
            }
            if collapsed_changed {
                expand_tasks.push(app.save_desktop_preference(
                    domain::TASK_STATUS_COLLAPSED_GROUPS_PREF_KEY,
                    app.navigation_sidebar.collapsed_groups_json(),
                ));
            }
        }
        crate::app::state::NewSessionPlacement::CustomSection(sec_id) => {
            if !app.navigation_sidebar.custom_sections.has_section(sec_id) {
                return Task::none();
            }
            let mut custom_changed = false;
            if app.navigation_sidebar.custom_sections.collapsed_work_task_sections.remove(sec_id) {
                custom_changed = true;
            }
            if app.navigation_sidebar.custom_sections.collapsed_code_task_sections.remove(sec_id) {
                custom_changed = true;
            }
            if custom_changed {
                expand_tasks.push(app.save_desktop_preference(
                    crate::app::state::SIDEBAR_CUSTOM_SECTIONS_PREF_KEY,
                    app.navigation_sidebar.custom_sections.to_json(),
                ));
            }
        }
    }

    if app.workspace_state.new_session_creating {
        return Task::batch(expand_tasks);
    }

    if let Some(target_path) = resolve_section_new_chat_project(app, &placement, explicit_project_path)
    {
        let create_task = crate::app::message::project::update(
            app,
            crate::app::message::ProjectMessage::ProjectCreateSession(target_path),
        );
        app.navigation_sidebar.pending_new_session_placement = Some(placement);
        expand_tasks.push(create_task);
        return Task::batch(expand_tasks);
    }

    let resolve_task =
        super::settings::update(app, ViewMessage::ProjectFileNewSession);
    app.navigation_sidebar.pending_new_session_placement = Some(placement);
    expand_tasks.push(resolve_task);
    Task::batch(expand_tasks)
}

fn find_session_project_id(app: &App, session_id: &str) -> Option<String> {
    if let Some((project_id, _)) = app
        .session_ui_projection
        .pinned
        .iter()
        .find(|(_, sid)| sid == session_id)
    {
        return Some(project_id.clone());
    }
    app.session_state
        .sessions
        .iter()
        .chain(app.workspace_state.project_sessions.values().flatten())
        .find(|session| session.id == session_id && !session.project_id.trim().is_empty())
        .map(|session| session.project_id.clone())
}

fn sync_pin_on_session_drop(app: &mut App) -> Task<Message> {
    use desktop_workspace::views::project::components::custom_sections::{
        CustomSectionItemKind, SPACE_GROUP_PINNED_KEY,
    };

    let Some(drag) = app.navigation_sidebar.custom_section_drag.as_ref() else {
        return Task::none();
    };
    if drag.kind != CustomSectionItemKind::Session {
        return Task::none();
    }
    let Some(target) = drag.target.as_deref() else {
        return Task::none();
    };
    let Some(target_sec) = drag.target_section_id.as_deref() else {
        return Task::none();
    };
    if target_sec == drag.section_id
        || !app
            .navigation_sidebar
            .custom_sections
            .can_accept_session_drop(drag, target_sec, Some(target))
    {
        return Task::none();
    }
    let session_id = drag.source.clone();
    let Some(project_id) = find_session_project_id(app, &session_id) else {
        return Task::none();
    };
    let key = (project_id.clone(), session_id.clone());
    let currently_pinned = app.session_ui_projection.pinned.contains(&key);
    if target_sec == SPACE_GROUP_PINNED_KEY {
        if !currently_pinned {
            app.session_ui_projection.apply_pin(key, true);
            return app.set_session_pin(project_id, session_id, true);
        }
    } else if currently_pinned {
        app.session_ui_projection.apply_pin(key, false);
        return app.set_session_pin(project_id, session_id, false);
    }
    Task::none()
}

fn builtin_section_fallback_name(app: &App, section_id: &str) -> Option<String> {
    let default_label =
        desktop_workspace::views::project::components::custom_sections::builtin_section_default_label(
            section_id,
        )?;
    let i18n = crate::app::i18n::I18n::new(app.general_settings.desktop_locale);
    Some(i18n.__(default_label).to_owned())
}

fn iter_scoped_sessions<'a>(
    app: &'a App,
    project_path: Option<&'a str>,
) -> Box<dyn Iterator<Item = &'a session_info::Info> + 'a> {
    if let Some(path) = project_path {
        Box::new(
            app.workspace_state
                .project_sessions
                .get(path)
                .into_iter()
                .flatten()
                .chain(app.session_state.sessions.iter().filter(move |s| s.directory == path)),
        )
    } else {
        Box::new(
            app.session_state
                .sessions
                .iter()
                .chain(app.workspace_state.project_sessions.values().flatten()),
        )
    }
}

fn session_belongs_to_section(
    app: &App,
    session: &session_info::Info,
    section_id: &str,
) -> bool {
    use desktop_workspace::views::project::components::task_status_group::TaskStatusGroup;

    if let Some(assigned) =
        app.navigation_sidebar.custom_sections.section_id_for_session(&session.id)
    {
        return assigned == section_id;
    }
    let Some(target_group) = TaskStatusGroup::from_section_key(section_id) else {
        return false;
    };
    let is_pinned = app
        .session_ui_projection
        .pinned
        .contains(&(session.project_id.clone(), session.id.clone()));
    let status =
        crate::app::views::project::components::session_row::status_for_session(app, &session.id);
    TaskStatusGroup::classify(is_pinned, session.is_first_response_pending(), status)
        == target_group
}

fn project_belongs_to_section(app: &App, path: &str, section_id: &str) -> bool {
    use desktop_workspace::views::project::components::custom_sections::{
        SPACE_GROUP_PINNED_KEY, SPACE_GROUP_PROJECTS_KEY,
    };

    if let Some(assigned) = app.navigation_sidebar.custom_sections.section_id_for_project(path) {
        return assigned == section_id;
    }
    let is_pinned = app.project_order.order().is_some_and(|order| order.is_pinned(path));
    match section_id {
        SPACE_GROUP_PINNED_KEY => is_pinned,
        SPACE_GROUP_PROJECTS_KEY => !is_pinned,
        _ => false,
    }
}

fn is_sidebar_session(session: &session_info::Info) -> bool {
    session.time.archived.is_none()
        && session.is_user_navigable()
        && (session.parent_id.as_deref().is_none_or(|id| id.trim().is_empty())
            || session.is_visible_task())
}

fn collect_custom_section_archivable_session_ids(
    app: &App,
    section_id: &str,
    project_path: Option<&str>,
) -> Vec<String> {
    let mut ids = Vec::new();
    let mut seen = std::collections::HashSet::new();
    for session in iter_scoped_sessions(app, project_path) {
        if is_sidebar_session(session)
            && !session.is_first_response_pending()
            && session_belongs_to_section(app, session, section_id)
            && seen.insert(session.id.clone())
        {
            ids.push(session.id.clone());
        }
    }
    ids
}

#[cfg(test)]
#[path = "work_sidebar_tests.rs"]
mod work_sidebar_tests;

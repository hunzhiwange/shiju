use std::collections::{BTreeMap, BTreeSet, HashMap};
use crate::presentation::*;
use desktop_workspace::project_order::view::DragEvent;

pub const TASK_STATUS_COLLAPSED_GROUPS_PREF_KEY: &str = "task_status_collapsed_groups";

#[derive(Debug, Clone)]
pub enum Message {
    WorkSidebarToggled,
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
    WorkTaskGroupToggled(TaskStatusGroup),
    WorkSpaceTaskGroupToggled(String, TaskStatusGroup),
    CodeTaskGroupToggled(TaskStatusGroup),
    WorkCustomSectionToggled(String),
    CodeCustomSectionToggled(String),
    WorkSpaceSectionToggled(String),
    WorkSpaceInnerCustomSectionToggled(String, String),
    CustomSectionMenuToggled(CustomSectionMenuKey),
    CustomSectionMenuClosed,
    OpenCreateCustomSectionModal(Option<CustomSectionTarget>),
    OpenRenameCustomSectionModal {
        section_id: String,
        fallback_name: Option<String>,
    },
    OpenArchiveCustomSectionChatsModal {
        section_id: String,
        chat_count: usize,
        project_path: Option<String>,
        fallback_name: Option<String>,
    },
    CustomSectionModalNameChanged(String),
    CustomSectionModalCancelled,
    CustomSectionModalSubmitted,
    DeleteCustomSection(String),
    SetCustomSectionSortMode {
        section_id: String,
        sort_mode: CustomSectionSortMode,
        seed_sessions: Vec<String>,
        seed_projects: Vec<String>,
    },
    CustomSectionDrag {
        scope: String,
        section_id: String,
        kind: CustomSectionItemKind,
        visible: Vec<String>,
        event: DragEvent,
    },
    CustomSectionFinishDrag(DragEvent),
    AssignSessionCustomSection { session_id: String, section_id: Option<String> },
    AssignProjectCustomSection { path: String, section_id: Option<String> },
}
pub struct State {
    pub work_sidebar_visible_tasks: usize,
    pub work_sidebar_visible_spaces: usize,
    pub work_sidebar_space_task_visible: HashMap<String, usize>,
    pub work_task_collapsed_groups: BTreeSet<TaskStatusGroup>,
    pub code_task_collapsed_groups: BTreeSet<TaskStatusGroup>,
    pub work_space_collapsed_groups: BTreeMap<String, BTreeSet<TaskStatusGroup>>,
    pub custom_sections: CustomSectionsCatalog,
    pub session_find: Option<desktop_workspace::views::project::components::session_actions::Find>,
    pub snooze_modal: Option<desktop_workspace::views::project::components::session_actions::SnoozeModal>,
    pub custom_section_modal: Option<CustomSectionModalState>,
    pub create_project_modal: Option<CreateProjectModalState>,
    pub custom_section_menu: Option<CustomSectionMenuKey>,
    pub custom_section_drag: Option<CustomSectionDragState>,
    pub pending_new_session_placement: Option<NewSessionPlacement>,
    pub work_sidebar_project_nav_hovered: bool,
    pub work_sidebar_filter_open: bool,
    pub work_sidebar_more_open: bool,
    pub work_sidebar_collapsed: bool,
    pub work_sidebar_filter_scope: WorkSidebarFilterScope,
    pub work_sidebar_filter_status: WorkSidebarFilterStatus,
    pub work_sidebar_filter_time: WorkSidebarFilterTime,
    pub work_sidebar_tab: WorkSidebarTab,
    pub work_space_picker_open: bool,
    pub work_space_picker_query: String,
}

fn toggle_group(groups: &mut BTreeSet<TaskStatusGroup>, group: TaskStatusGroup) {
    if !groups.insert(group) {
        groups.remove(&group);
    }
}

fn parse_group_set(value: Option<&serde_json::Value>) -> BTreeSet<TaskStatusGroup> {
    value
        .and_then(serde_json::Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(serde_json::Value::as_str)
        .filter_map(TaskStatusGroup::parse)
        .collect()
}

fn serialize_group_set(groups: &BTreeSet<TaskStatusGroup>) -> serde_json::Value {
    serde_json::Value::Array(
        groups
            .iter()
            .map(|group| serde_json::Value::String(group.as_str().to_owned()))
            .collect(),
    )
}

impl State {
    pub fn apply_collapsed_groups_config(&mut self, cfg: &serde_json::Value) {
        let Some(raw) = cfg
            .get(TASK_STATUS_COLLAPSED_GROUPS_PREF_KEY)
            .and_then(serde_json::Value::as_object)
        else {
            return;
        };
        if raw.contains_key("work_tasks") {
            self.work_task_collapsed_groups = parse_group_set(raw.get("work_tasks"));
        }
        if raw.contains_key("code_tasks") {
            self.code_task_collapsed_groups = parse_group_set(raw.get("code_tasks"));
        }
        if let Some(spaces) = raw.get("work_spaces").and_then(serde_json::Value::as_object) {
            self.work_space_collapsed_groups = spaces
                .iter()
                .filter(|(path, _)| !path.trim().is_empty())
                .filter_map(|(path, groups)| {
                    let parsed = parse_group_set(Some(groups));
                    (!parsed.is_empty()).then(|| (path.clone(), parsed))
                })
                .collect();
        }
    }

    pub fn collapsed_groups_json(&self) -> serde_json::Value {
        let spaces: serde_json::Map<String, serde_json::Value> = self
            .work_space_collapsed_groups
            .iter()
            .filter(|(_, groups)| !groups.is_empty())
            .map(|(path, groups)| (path.clone(), serialize_group_set(groups)))
            .collect();
        serde_json::json!({
            "work_tasks": serialize_group_set(&self.work_task_collapsed_groups),
            "code_tasks": serialize_group_set(&self.code_task_collapsed_groups),
            "work_spaces": spaces,
        })
    }

    pub fn apply_custom_sections_config(&mut self, cfg: &serde_json::Value) {
        if let Some(catalog) = CustomSectionsCatalog::from_config(cfg) {
            self.custom_sections = catalog;
        }
    }
}

fn reset_visible_items(app: &mut State) {
    app.work_sidebar_visible_tasks = WORK_SIDEBAR_INITIAL_VISIBLE_ITEMS;
    app.work_sidebar_visible_spaces = WORK_SIDEBAR_INITIAL_VISIBLE_SPACES;
    app.work_sidebar_space_task_visible.clear();
}

fn apply_completed_drag(
    custom_sections: &mut CustomSectionsCatalog,
    drag: &CustomSectionDragState,
) -> bool {
    match drag.kind {
        CustomSectionItemKind::Session => custom_sections.apply_session_drop(drag),
        CustomSectionItemKind::Project => {
            let Some(target) = drag.target.as_deref() else {
                return false;
            };
            if drag.target_section_id.as_deref().unwrap_or(drag.section_id.as_str())
                != drag.section_id
            {
                return false;
            }
            custom_sections.move_project_in_section(
                &drag.section_id,
                &drag.visible,
                &drag.source,
                target,
            )
        }
    }
}

pub fn update(app: &mut State, message: Message) -> Option<(&'static str, serde_json::Value)> {
    match message {
        Message::WorkSidebarToggled => {
            app.work_sidebar_project_nav_hovered = false;
            app.work_sidebar_filter_open = false;
            app.work_sidebar_more_open = false;
            app.work_sidebar_collapsed = !app.work_sidebar_collapsed;
            return Some(("work_sidebar_collapsed", app.work_sidebar_collapsed.into()));
        }
        Message::WorkSidebarFilterToggled => {
            app.work_sidebar_filter_open = !app.work_sidebar_filter_open;
            app.work_sidebar_more_open = false;
        }
        Message::WorkSidebarFilterClosed => {
            app.work_sidebar_filter_open = false;
        }
        Message::WorkSidebarMoreOpened => {
            app.work_sidebar_more_open = true;
            app.work_sidebar_filter_open = false;
        }
        Message::WorkSidebarMoreClosed => {
            app.work_sidebar_more_open = false;
        }
        Message::WorkSidebarProjectNavHovered(hovered) => {
            app.work_sidebar_project_nav_hovered = hovered;
        }
        Message::WorkSidebarFilterScopeSelected(scope) => {
            app.work_sidebar_filter_scope = scope;
            reset_visible_items(app);
        }
        Message::WorkSidebarFilterStatusSelected(status) => {
            app.work_sidebar_filter_status = status;
            reset_visible_items(app);
        }
        Message::WorkSidebarFilterTimeSelected(time) => {
            app.work_sidebar_filter_time = time;
            reset_visible_items(app);
        }
        Message::WorkSidebarFilterReset => {
            app.work_sidebar_filter_scope = WorkSidebarFilterScope::All;
            app.work_sidebar_filter_status = WorkSidebarFilterStatus::All;
            app.work_sidebar_filter_time = WorkSidebarFilterTime::All;
            reset_visible_items(app);
        }
        Message::WorkSidebarTabSelected(tab) => {
            app.work_sidebar_tab = tab;
        }
        Message::WorkSidebarLoadMorePressed => match app.work_sidebar_tab {
            WorkSidebarTab::Tasks => {
                app.work_sidebar_visible_tasks =
                    app.work_sidebar_visible_tasks.saturating_add(WORK_SIDEBAR_LOAD_MORE_STEP);
            }
            WorkSidebarTab::Spaces => {
                app.work_sidebar_visible_spaces =
                    app.work_sidebar_visible_spaces.saturating_add(WORK_SIDEBAR_LOAD_MORE_STEP);
            }
        },
        Message::WorkSidebarSpaceTasksLoadMorePressed(project_path) => {
            let current = app
                .work_sidebar_space_task_visible
                .get(&project_path)
                .copied()
                .unwrap_or(WORK_SIDEBAR_SPACE_TASKS_INITIAL_VISIBLE);
            app.work_sidebar_space_task_visible.insert(
                project_path,
                current.saturating_add(WORK_SIDEBAR_SPACE_TASKS_LOAD_MORE_STEP),
            );
        }
        Message::WorkSpacePickerToggled => {
            app.work_space_picker_open = !app.work_space_picker_open;
            app.work_space_picker_query.clear();
        }
        Message::WorkSpacePickerClosed => {
            app.work_space_picker_open = false;
            app.work_space_picker_query.clear();
        }
        Message::WorkSpacePickerQueryChanged(query) => {
            if app.work_space_picker_open {
                app.work_space_picker_query = query;
            }
        }
        Message::WorkTaskGroupToggled(group) => {
            toggle_group(&mut app.work_task_collapsed_groups, group);
            return Some((TASK_STATUS_COLLAPSED_GROUPS_PREF_KEY, app.collapsed_groups_json()));
        }
        Message::WorkSpaceTaskGroupToggled(project_path, group) => {
            let entry = app.work_space_collapsed_groups.entry(project_path.clone()).or_default();
            toggle_group(entry, group);
            if entry.is_empty() {
                app.work_space_collapsed_groups.remove(&project_path);
            }
            return Some((TASK_STATUS_COLLAPSED_GROUPS_PREF_KEY, app.collapsed_groups_json()));
        }
        Message::CodeTaskGroupToggled(group) => {
            toggle_group(&mut app.code_task_collapsed_groups, group);
            return Some((TASK_STATUS_COLLAPSED_GROUPS_PREF_KEY, app.collapsed_groups_json()));
        }
        Message::WorkCustomSectionToggled(section_id) => {
            app.custom_sections.toggle_work_task_section(&section_id);
            return Some((SIDEBAR_CUSTOM_SECTIONS_PREF_KEY, app.custom_sections.to_json()));
        }
        Message::CodeCustomSectionToggled(section_id) => {
            app.custom_sections.toggle_code_task_section(&section_id);
            return Some((SIDEBAR_CUSTOM_SECTIONS_PREF_KEY, app.custom_sections.to_json()));
        }
        Message::WorkSpaceSectionToggled(group_key) => {
            app.custom_sections.toggle_work_space_section(&group_key);
            return Some((SIDEBAR_CUSTOM_SECTIONS_PREF_KEY, app.custom_sections.to_json()));
        }
        Message::WorkSpaceInnerCustomSectionToggled(project_path, section_id) => {
            app.custom_sections.toggle_space_inner_section(&project_path, &section_id);
            return Some((SIDEBAR_CUSTOM_SECTIONS_PREF_KEY, app.custom_sections.to_json()));
        }
        Message::CustomSectionMenuToggled(key) => {
            if app.custom_section_menu.as_ref() == Some(&key) {
                app.custom_section_menu = None;
            } else {
                app.custom_section_menu = Some(key);
            }
        }
        Message::CustomSectionMenuClosed => {
            app.custom_section_menu = None;
        }
        Message::OpenCreateCustomSectionModal(assign_to) => {
            app.custom_section_menu = None;
            app.custom_section_modal = Some(CustomSectionModalState {
                mode: CustomSectionModalMode::Create { assign_to },
                name: String::new(),
            });
        }
        Message::OpenRenameCustomSectionModal { section_id, fallback_name } => {
            app.custom_section_menu = None;
            let current_name = app
                .custom_sections
                .section_name(&section_id)
                .or_else(|| app.custom_sections.builtin_section_custom_name(&section_id))
                .map(str::to_owned)
                .or_else(|| {
                    is_builtin_section_key(&section_id).then(|| {
                        fallback_name
                            .or_else(|| {
                                builtin_section_default_label(&section_id).map(str::to_owned)
                            })
                            .unwrap_or_default()
                    })
                })
                .filter(|name| !name.trim().is_empty());
            if let Some(name) = current_name {
                app.custom_section_modal = Some(CustomSectionModalState {
                    mode: CustomSectionModalMode::Rename { section_id },
                    name,
                });
            }
        }
        Message::OpenArchiveCustomSectionChatsModal {
            section_id,
            chat_count,
            project_path,
            fallback_name,
        } => {
            app.custom_section_menu = None;
            let current_name = app
                .custom_sections
                .section_name(&section_id)
                .or_else(|| app.custom_sections.builtin_section_custom_name(&section_id))
                .map(str::to_owned)
                .or_else(|| {
                    is_builtin_section_key(&section_id).then(|| {
                        fallback_name
                            .or_else(|| {
                                builtin_section_default_label(&section_id).map(str::to_owned)
                            })
                            .unwrap_or_default()
                    })
                })
                .filter(|name| !name.trim().is_empty());
            if chat_count > 0
                && let Some(name) = current_name
            {
                app.custom_section_modal = Some(CustomSectionModalState {
                    mode: CustomSectionModalMode::ArchiveChats {
                        section_id,
                        chat_count,
                        project_path,
                    },
                    name,
                });
            }
        }
        Message::CustomSectionModalNameChanged(name) => {
            if let Some(modal) = app.custom_section_modal.as_mut()
                && !matches!(modal.mode, CustomSectionModalMode::ArchiveChats { .. })
            {
                modal.name = name;
            }
        }
        Message::CustomSectionModalCancelled => {
            app.custom_section_modal = None;
        }
        Message::CustomSectionModalSubmitted => {
            let Some(modal) = app.custom_section_modal.clone() else {
                return None;
            };
            if !matches!(modal.mode, CustomSectionModalMode::ArchiveChats { .. })
                && modal.name.trim().is_empty()
            {
                return None;
            }
            app.custom_section_modal = None;
            match modal.mode {
                CustomSectionModalMode::Create { assign_to } => {
                    let id = app.custom_sections.create_section(&modal.name)?;
                    match assign_to {
                        Some(CustomSectionTarget::Session { session_id, .. }) => {
                            app.custom_sections.assign_session(&session_id, Some(&id));
                        }
                        Some(CustomSectionTarget::Project { path }) => {
                            app.custom_sections.assign_project(&path, Some(&id));
                        }
                        None => {}
                    }
                    return Some((SIDEBAR_CUSTOM_SECTIONS_PREF_KEY, app.custom_sections.to_json()));
                }
                CustomSectionModalMode::Rename { section_id } => {
                    if app.custom_sections.rename_section(&section_id, &modal.name) {
                        return Some((
                            SIDEBAR_CUSTOM_SECTIONS_PREF_KEY,
                            app.custom_sections.to_json(),
                        ));
                    }
                }
                CustomSectionModalMode::ArchiveChats { .. } => {}
            }
        }
        Message::DeleteCustomSection(section_id) => {
            app.custom_section_menu = None;
            if app.custom_section_modal.as_ref().is_some_and(|modal| match &modal.mode {
                CustomSectionModalMode::Rename { section_id: modal_sec_id }
                | CustomSectionModalMode::ArchiveChats { section_id: modal_sec_id, .. } => {
                    modal_sec_id == &section_id
                }
                CustomSectionModalMode::Create { .. } => false,
            }) {
                app.custom_section_modal = None;
            }
            if app
                .custom_section_drag
                .as_ref()
                .is_some_and(|drag| drag.section_id == section_id)
            {
                app.custom_section_drag = None;
            }
            if app.pending_new_session_placement.as_ref()
                == Some(&NewSessionPlacement::CustomSection(section_id.clone()))
            {
                app.pending_new_session_placement = None;
            }
            if app.custom_sections.delete_section(&section_id) {
                return Some((SIDEBAR_CUSTOM_SECTIONS_PREF_KEY, app.custom_sections.to_json()));
            }
        }
        Message::SetCustomSectionSortMode {
            section_id,
            sort_mode,
            seed_sessions,
            seed_projects,
        } => {
            app.custom_section_menu = None;
            app.custom_section_drag = None;
            if app.custom_sections.set_sort_mode(
                &section_id,
                sort_mode,
                &seed_sessions,
                &seed_projects,
            ) {
                return Some((SIDEBAR_CUSTOM_SECTIONS_PREF_KEY, app.custom_sections.to_json()));
            }
        }
        Message::CustomSectionDrag { scope, section_id, kind, visible, event } => match event {
            DragEvent::Start(source)
                if !source.trim().is_empty()
                    && (kind == CustomSectionItemKind::Session
                        || app.custom_sections.sort_mode(&section_id)
                            == CustomSectionSortMode::Manual) =>
            {
                app.custom_section_menu = None;
                app.custom_section_drag = Some(CustomSectionDragState {
                    scope,
                    section_id,
                    kind,
                    visible,
                    source,
                    target: None,
                    target_section_id: None,
                    target_visible: Vec::new(),
                });
            }
            DragEvent::Hover(target) => {
                if let Some(drag) = app.custom_section_drag.as_mut()
                    && drag.kind == kind
                {
                    let accepted = match kind {
                        CustomSectionItemKind::Session => app
                            .custom_sections
                            .can_accept_session_drop(drag, &section_id, Some(target.as_str())),
                        CustomSectionItemKind::Project => {
                            drag.scope == scope && drag.section_id == section_id
                        }
                    };
                    if accepted {
                        drag.target = Some(target);
                        drag.target_section_id = Some(section_id);
                        drag.target_visible = visible;
                    }
                }
            }
            DragEvent::Leave(target) => {
                if let Some(drag) = app.custom_section_drag.as_mut()
                    && drag.kind == kind
                    && drag.target.as_deref() == Some(target.as_str())
                    && drag.target_section_id.as_deref() == Some(section_id.as_str())
                {
                    drag.target = None;
                    drag.target_section_id = None;
                    drag.target_visible.clear();
                }
            }
            DragEvent::Drop => {
                if let Some(drag) = app.custom_section_drag.take()
                    && drag.kind == kind
                    && apply_completed_drag(&mut app.custom_sections, &drag)
                {
                    return Some((
                        SIDEBAR_CUSTOM_SECTIONS_PREF_KEY,
                        app.custom_sections.to_json(),
                    ));
                }
            }
            DragEvent::Cancel => {
                app.custom_section_drag = None;
            }
            _ => {}
        },
        Message::CustomSectionFinishDrag(event) => match event {
            DragEvent::Drop => {
                if let Some(drag) = app.custom_section_drag.take()
                    && apply_completed_drag(&mut app.custom_sections, &drag)
                {
                    return Some((
                        SIDEBAR_CUSTOM_SECTIONS_PREF_KEY,
                        app.custom_sections.to_json(),
                    ));
                }
            }
            DragEvent::Cancel => {
                app.custom_section_drag = None;
            }
            _ => {}
        },
        Message::AssignSessionCustomSection { session_id, section_id } => {
            if app.custom_sections.assign_session(&session_id, section_id.as_deref()) {
                return Some((SIDEBAR_CUSTOM_SECTIONS_PREF_KEY, app.custom_sections.to_json()));
            }
        }
        Message::AssignProjectCustomSection { path, section_id } => {
            if app.custom_sections.assign_project(&path, section_id.as_deref()) {
                return Some((SIDEBAR_CUSTOM_SECTIONS_PREF_KEY, app.custom_sections.to_json()));
            }
        }
    }

    None
}

impl Default for State {
    fn default() -> Self {
        Self {
            work_sidebar_visible_tasks: WORK_SIDEBAR_INITIAL_VISIBLE_ITEMS,
            work_sidebar_visible_spaces: WORK_SIDEBAR_INITIAL_VISIBLE_SPACES,
            work_sidebar_space_task_visible: HashMap::new(),
            work_task_collapsed_groups: BTreeSet::new(),
            code_task_collapsed_groups: BTreeSet::new(),
            work_space_collapsed_groups: BTreeMap::new(),
            custom_sections: CustomSectionsCatalog::default(),
            session_find: None,
            snooze_modal: None,
            custom_section_modal: None,
            create_project_modal: None,
            custom_section_menu: None,
            custom_section_drag: None,
            pending_new_session_placement: None,
            work_sidebar_project_nav_hovered: false,
            work_sidebar_filter_open: false,
            work_sidebar_more_open: false,
            work_sidebar_collapsed: false,
            work_sidebar_filter_scope: WorkSidebarFilterScope::default(),
            work_sidebar_filter_status: WorkSidebarFilterStatus::default(),
            work_sidebar_filter_time: WorkSidebarFilterTime::default(),
            work_sidebar_tab: WorkSidebarTab::default(),
            work_space_picker_open: false,
            work_space_picker_query: String::new(),
        }
    }
}

pub fn project_home(screen: crate::ui_types::Screen, has_project: bool, has_session: bool, workspace: &mut super::work_workspace::State) -> bool {
 if screen != crate::ui_types::Screen::Project || !has_project { return false; }
 workspace.work_resource_half_fullscreen = false;
 has_session
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum WorkResourceMode {
    Overview,
    Subagents,
    #[default]
    WorkspaceFiles,
    Browser,
    Dynamic(u64),
}

pub use desktop_workspace::views::project::layout::work_sidebar::presentation::{
    CreateProjectModalState, CustomSection, CustomSectionDragState, CustomSectionItemKind,
    CustomSectionMenuKey, CustomSectionModalMode, CustomSectionModalState, CustomSectionSortMode,
    CustomSectionTarget, CustomSectionsCatalog, NewSessionPlacement, SECTION_HEADER_DROP_PREFIX,
    SIDEBAR_CUSTOM_SECTIONS_PREF_KEY, SPACE_GROUP_PINNED_KEY, SPACE_GROUP_PROJECTS_KEY,
    SPACE_GROUP_UNSECTIONED_KEY, STATUS_GROUP_COMPLETED_KEY, STATUS_GROUP_NEEDS_CONFIRMATION_KEY,
    STATUS_GROUP_PENDING_KEY, STATUS_GROUP_RUNNING_KEY, STATUS_GROUP_UNREAD_KEY, TaskGroupKey,
    TaskStatusGroup, WORK_SIDEBAR_INITIAL_VISIBLE_ITEMS, WORK_SIDEBAR_INITIAL_VISIBLE_SPACES,
    WORK_SIDEBAR_LOAD_MORE_STEP, WORK_SIDEBAR_RAIL_WIDTH, WORK_SIDEBAR_SPACE_TASKS_INITIAL_VISIBLE,
    WORK_SIDEBAR_SPACE_TASKS_LOAD_MORE_STEP, WorkSidebarFilterScope, WorkSidebarFilterStatus,
    WorkSidebarFilterTime, WorkSidebarTab, builtin_section_default_label, is_builtin_section_key,
    is_section_header_drop_target, is_status_group_section_key,
};

#[cfg(test)]
#[path="presentation_tests.rs"]
mod presentation_tests;

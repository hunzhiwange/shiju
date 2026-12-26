pub use crate::views::modals::create_project::CreateProjectModalState;
pub use crate::views::project::components::custom_sections::{
    CustomSection, CustomSectionDragState, CustomSectionItemKind, CustomSectionMenuKey,
    CustomSectionModalMode, CustomSectionModalState, CustomSectionSortMode, CustomSectionTarget,
    CustomSectionsCatalog, NewSessionPlacement, SECTION_HEADER_DROP_PREFIX,
    SIDEBAR_CUSTOM_SECTIONS_PREF_KEY, SPACE_GROUP_PINNED_KEY, SPACE_GROUP_PROJECTS_KEY,
    SPACE_GROUP_UNSECTIONED_KEY, STATUS_GROUP_COMPLETED_KEY, STATUS_GROUP_NEEDS_CONFIRMATION_KEY,
    STATUS_GROUP_PENDING_KEY, STATUS_GROUP_RUNNING_KEY, STATUS_GROUP_UNREAD_KEY,
    builtin_section_default_label, is_builtin_section_key, is_section_header_drop_target,
    is_status_group_section_key,
};
pub use crate::views::project::components::task_status_group::{TaskGroupKey, TaskStatusGroup};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum WorkSidebarFilterScope {
    #[default]
    All,
    CurrentProject,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum WorkSidebarFilterStatus {
    #[default]
    All,
    NeedsConfirmation,
    InProgress,
    Completed,
    Pending,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum WorkSidebarFilterTime {
    #[default]
    All,
    LastDay,
    LastSevenDays,
    LastThirtyDays,
}

pub const WORK_SIDEBAR_RAIL_WIDTH: f32 = 54.0;
pub const WORK_SIDEBAR_INITIAL_VISIBLE_ITEMS: usize = 10;
pub const WORK_SIDEBAR_INITIAL_VISIBLE_SPACES: usize = 100;
pub const WORK_SIDEBAR_LOAD_MORE_STEP: usize = 5;
pub const WORK_SIDEBAR_SPACE_TASKS_INITIAL_VISIBLE: usize = 20;
pub const WORK_SIDEBAR_SPACE_TASKS_LOAD_MORE_STEP: usize = 20;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum WorkSidebarTab {
    #[default]
    Tasks,
    Spaces,
}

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
    WORK_SIDEBAR_INITIAL_VISIBLE_ITEMS, WORK_SIDEBAR_LOAD_MORE_STEP, WORK_SIDEBAR_RAIL_WIDTH,
    WORK_SIDEBAR_SPACE_TASKS_INITIAL_VISIBLE, WORK_SIDEBAR_SPACE_TASKS_LOAD_MORE_STEP,
    WorkSidebarFilterScope, WorkSidebarFilterStatus, WorkSidebarFilterTime, WorkSidebarTab,
};

#[cfg(test)]
#[path="presentation_tests.rs"]
mod presentation_tests;

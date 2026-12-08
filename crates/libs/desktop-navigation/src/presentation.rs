/// 工作区右侧资源面板的呈现模式。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum WorkResourceMode {
    /// 展示当前项目与会话摘要。
    Overview,
    /// 查看当前会话委托的子智能体。
    Subagents,
    /// 展示当前项目的工作空间文件。
    #[default]
    WorkspaceFiles,
    /// 展示内置浏览器承载面。
    Browser,
    /// 展示当前项目打开的资源标签。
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

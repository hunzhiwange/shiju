use super::presentation::*;
use crate::project_order::view::DragEvent;

#[derive(Debug, Clone)]
pub enum ProjectMessage {
    CurrentProjectMenuToggled(String),
    OpenProjectSessionPressed(String, String),
    ProjectEditOpened(String),
    ProjectLoadSessions(String),
    ProjectToolsMenuClosed,
    ProjectToolsMenuToggled(String),
    RecentHovered(Option<String>),
    RecentRemovePressed(String),
    RecentRevealPressed(String),
    SessionMenuClose,
    SessionRightClicked(String, f32, f32),
    SwitchWorkSpacePressed(String),
}
#[derive(Debug, Clone)]
pub enum ViewMessage {
    OpenApps,
    OpenKnowledge,
    OpenAgentManagement,
    OpenCron,
    OpenProjects,
    OpenWorkflowTool,
    ProjectFileNewProject,
    ProjectFileNewSession,
    ToggleWebLinksMenu,
    WorkProjectHome,
    WorkSidebarFilterClosed,
    WorkSidebarFilterReset,
    WorkSidebarFilterScopeSelected(WorkSidebarFilterScope),
    WorkSidebarFilterStatusSelected(WorkSidebarFilterStatus),
    WorkSidebarFilterTimeSelected(WorkSidebarFilterTime),
    WorkSidebarFilterToggled,
    WorkSidebarLoadMorePressed,
    WorkSidebarMoreClosed,
    WorkSidebarMoreOpened,
    WorkSidebarProjectNavHovered(bool),
    WorkSidebarSpaceTasksLoadMorePressed(String),
    WorkSidebarTabSelected(WorkSidebarTab),
    WorkSidebarToggled,
    WorkSpaceToggled(String),
    WorkTaskGroupToggled(TaskStatusGroup),
    WorkSpaceTaskGroupToggled(String, TaskStatusGroup),
    WorkCustomSectionToggled(String),
    WorkSpaceSectionToggled(String),
    WorkSpaceInnerCustomSectionToggled(String, String),
    CustomSectionMenuToggled(CustomSectionMenuKey),
    CustomSectionMenuClosed,
    OpenCreateCustomSectionModal,
    OpenRenameCustomSectionModal(String),
    DeleteCustomSection(String),
    SetCustomSectionSortMode(String, CustomSectionSortMode),
    MarkCustomSectionAllRead {
        section_id: String,
        project_path: Option<String>,
    },
    ArchiveCustomSectionChats {
        section_id: String,
        project_path: Option<String>,
    },
    CreateNewChatInSection {
        placement: NewSessionPlacement,
        project_path: Option<String>,
    },
    CustomSectionDrag {
        scope: String,
        section_id: String,
        kind: CustomSectionItemKind,
        visible: Vec<String>,
        event: DragEvent,
    },
    CreateCustomSectionForProject(String),
    AssignProjectCustomSection(String, Option<String>),
}
#[derive(Debug, Clone)]
pub enum SkillHubMessage {
    Open,
    OpenShijuSkills,
    SelectSection(ExpertHubSection),
}
#[derive(Debug, Clone)]
pub enum ShijuAppsMessage {
    Open,
}
#[derive(Debug, Clone)]
pub enum SearchMessage {
    Open,
}
#[derive(Debug, Clone)]
pub enum TaskBoardMessage {
    ToggleBoard,
}
#[derive(Debug, Clone)]
pub enum ExpertHubSection {
    Experts,
    Knowledge,
}
#[derive(Debug, Clone)]
pub enum Message {
    Batch(Vec<Message>),
    Project(ProjectMessage),
    View(ViewMessage),
    #[cfg(not(target_arch = "wasm32"))]
    SkillHub(SkillHubMessage),
    #[cfg(not(target_arch = "wasm32"))]
    ShijuApps(ShijuAppsMessage),
    #[cfg(not(target_arch = "wasm32"))]
    DigitalEmployees,
    Search(SearchMessage),
    TaskBoard(TaskBoardMessage),
    Session(super::super::super::components::sessions_panel::Message),
}

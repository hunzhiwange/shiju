use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;

use chrono::NaiveDate;
use desktop_task_model::{
    OwnedStatusDefinition, Task, TaskBoardSettings, TaskStatus, TaskType, TaskWorkflow,
    default_task_workflow,
};
use iced::widget::text_editor;
use vw_api_agent_scheduler::{
    AgentSchedulerCreateTaskRequest, AgentSchedulerTaskBoardStatusResponse,
    AgentSchedulerTaskLabelDto, AgentSchedulerTaskModuleDto, AgentSchedulerTaskPropertyDto,
    AgentSchedulerTaskPropertyKind, AgentSchedulerTaskPropertyValue,
};

use crate::detail::{AttachmentUploadProgress, AttachmentUploadResult};

mod ai;
mod references;
pub use ai::{
    AGENT_PICKER_ID, AiAgent, AiDirectory, AiEvent, AiPreview, AiState, MODEL_PICKER_ID,
    PREVIEW_TITLE_ID,
};
pub use references::{
    ADD_REFERENCE_ID, AiReferenceAction, AiReferenceCatalog, AiReferences, REFERENCE_RESULTS_ID,
    REFERENCE_SEARCH_ID,
};

pub const INPUT_ID: &str = "task-create-property";
pub const ATTACHMENT_BUTTON_ID: &str = "task-create-attachment";

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DraftAttachmentSource {
    LocalPath(PathBuf),
    Bytes(Arc<[u8]>),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DraftAttachment {
    pub id: String,
    pub name: String,
    pub size_bytes: usize,
    pub source: DraftAttachmentSource,
}

#[derive(Debug, Clone)]
pub enum PasteOutcome {
    Attachments { files: Vec<DraftAttachment>, failures: Vec<String> },
    Text(String),
    Empty,
    Error(String),
}

pub fn subtask_phase_choices(
    current: Option<u16>,
    highest_sibling: u16,
) -> impl Iterator<Item = u16> {
    1..=current.unwrap_or_default().max(highest_sibling).max(2).saturating_add(1)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Field {
    TitleColor,
    TaskType,
    Status,
    Priority,
    Assignee,
    TaskFlag(crate::work_views::TaskFlag),
    Labels,
    Versions(desktop_task_model::TaskVersionField),
    ReleaseDefinition(desktop_task_model::TaskVersionField),
    Modules,
    Project,
    More,
    StartDate,
    DueDate,
    Parent,
    SubtaskPhase,
    Children,
    Properties,
    Custom,
    PropertyDefinition,
    Schedule,
}

#[derive(Default)]
pub struct ScheduleDraft {
    pub date: Option<String>,
    pub time: String,
}

pub struct CommentSource {
    pub comment_id: String,
    pub parent_title: String,
    pub parent_description: String,
    pub author: String,
    pub body: String,
    pub links: Vec<String>,
    pub file_names: Vec<String>,
    pub expanded: bool,
}

#[derive(Default)]
pub struct State {
    pub editor: Option<Field>,
    pub input: String,
    pub title_color: Option<[u8; 3]>,
    pub calendar_month: Option<NaiveDate>,
    pub project_path: Option<String>,
    pub settings: Option<TaskBoardSettings>,
    pub status: Option<TaskStatus>,
    pub resolution: desktop_task_model::TaskResolution,
    pub archived: bool,
    pub parent_id: Option<String>,
    pub subtask_phase: Option<u16>,
    pub highest_child_phase: HashMap<String, u16>,
    pub creating_subtask: bool,
    pub comment_source: Option<CommentSource>,
    pub child_ids: Vec<String>,
    pub start_date: Option<String>,
    pub due_date: Option<String>,
    pub property_id: Option<String>,
    pub property_text: text_editor::Content,
    pub schedule: Option<ScheduleDraft>,
    pub candidate_tasks: Vec<Task>,
    pub candidates_loading: bool,
    pub candidates_error: Option<String>,
    pub release_status: vw_api_agent_scheduler::AgentSchedulerTaskReleaseStatus,
    pub releases: Vec<vw_api_agent_scheduler::AgentSchedulerTaskReleaseDto>,
    pub labels: Vec<AgentSchedulerTaskLabelDto>,
    pub modules: Vec<AgentSchedulerTaskModuleDto>,
    pub properties: Vec<AgentSchedulerTaskPropertyDto>,
    pub submitting: bool,
    pub error: Option<String>,
    pub project_request: u64,
    pub editing_handoff: bool,
    pub handoff_save: Option<u64>,
    pub submit_request: u64,
    pub label_request: Option<u64>,
    pub module_request: Option<u64>,
    pub attachments: Vec<DraftAttachment>,
    pub pending_dropped_paths: Vec<PathBuf>,
    pub drop_flush_scheduled: bool,
    pub prompt_images: HashMap<String, crate::detail::PromptImage>,
    pub attachment_request: Option<u64>,
    pub attachment_upload: Option<AttachmentUploadProgress>,
    pub ai: Option<AiState>,
    pub retry_tree_draft: Option<vw_api_agent_scheduler::AgentSchedulerTaskCreationDraft>,
    pub retry_request: Option<AgentSchedulerCreateTaskRequest>,
}

impl State {
    pub fn status_workflow(&self, board_settings: &TaskBoardSettings) -> Option<TaskWorkflow> {
        let settings = self.settings.as_ref().unwrap_or(board_settings);
        settings.workflow().or_else(|| {
            settings.workflow_snapshot.is_none().then(|| default_task_workflow().into())
        })
    }

    pub fn selected_status<'a>(
        &self,
        workflow: &'a TaskWorkflow,
    ) -> Option<&'a OwnedStatusDefinition> {
        workflow.selectable_statuses().find(|definition| {
            self.status.map_or_else(
                || definition.key == workflow.initial_status_key,
                |status| definition.status == status,
            )
        })
    }
}

#[derive(Debug, Clone)]
pub enum Event {
    Ai(AiEvent),
    ToggleCommentSource,
    EditField(Option<Field>),
    Input(String),
    SetTitleColor(Option<[u8; 3]>),
    ShiftCalendar(i32),
    PickProject(String),
    PickTaskType(TaskType),
    PickStatus(TaskStatus),
    PickPriority(u32),
    SetTaskFlag(crate::work_views::TaskFlagValue),
    PickAssignee(String),
    ToggleLabel(String),
    CreateLabel,
    ManageLabels,
    ToggleRelease(desktop_task_model::TaskVersionField, String),
    PickReleaseStatus(vw_api_agent_scheduler::AgentSchedulerTaskReleaseStatus),
    CreateRelease,
    ManageReleases,
    ToggleModule(String),
    CreateModule,
    ManageModules,
    SetDate(Field, Option<NaiveDate>),
    SetParent(Option<String>),
    PickSubtaskPhase(Option<u16>),
    ToggleChild(String),
    EditProperty(String),
    EditPropertyText(text_editor::Action),
    SetProperty(String, Option<AgentSchedulerTaskPropertyValue>),
    CreateProperty(AgentSchedulerTaskPropertyKind),
    ManageProperties,
    ToggleSchedule(bool),
    SetScheduleTime(String),
    PickAttachments,
    DropAttachment(PathBuf),
    FlushDroppedAttachments,
    Paste,
    PasteAttachmentsOnly,
    RemoveAttachment(String),
    AttachmentsPicked {
        generation: u64,
        result: Result<(Vec<DraftAttachment>, Vec<String>), String>,
    },
    DroppedAttachmentsInspected {
        generation: u64,
        result: Result<(Vec<DraftAttachment>, Vec<String>), String>,
    },
    PasteResolved {
        generation: u64,
        outcome: PasteOutcome,
    },
    PasteAttachmentsOnlyResolved {
        generation: u64,
        outcome: PasteOutcome,
    },
    LoadDraftPromptImage(String),
    DraftPromptImageLoaded {
        id: String,
        request: u64,
        report_error: bool,
        result: Result<iced::widget::image::Handle, String>,
    },
    AttachmentUploadProgress {
        generation: u64,
        progress: AttachmentUploadProgress,
    },
    ProjectLoaded {
        generation: u64,
        result: Result<Box<AgentSchedulerTaskBoardStatusResponse>, String>,
    },
    LabelCreated {
        generation: u64,
        name: String,
        result: Result<Vec<AgentSchedulerTaskLabelDto>, String>,
    },
    ModuleCreated {
        generation: u64,
        name: String,
        result: Result<Vec<AgentSchedulerTaskModuleDto>, String>,
    },
    Submitted {
        generation: u64,
        result: Result<Box<(Task, AttachmentUploadResult)>, String>,
    },
}

#[cfg(test)]
#[path = "creation_phase_tests.rs"]
mod phase_tests;

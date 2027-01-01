use std::collections::{HashMap, HashSet};

use desktop_editor::components::markdown_editor::{MarkdownFormat, PreviewDocument, TaskToggle, parse_preview};
use desktop_ui_controls::text_editor_context_menu::TextEditorContextMenuState;
use iced::widget::{Id, text_editor};
use vw_api_agent_scheduler::{
    AgentSchedulerCopyTaskResponse, AgentSchedulerTaskAgentTurnStatus,
    AgentSchedulerTaskAttachmentDto, AgentSchedulerTaskCommentDto, AgentSchedulerTaskDetailDto,
    AgentSchedulerTaskReplyMode,
};

#[path = "detail/issue_links.rs"]
pub mod issue_links;

#[path = "detail/reply.rs"]
pub mod reply;

#[path = "detail/subtasks.rs"]
pub mod subtasks;

#[path = "detail/time_tracking.rs"]
pub mod time_tracking;

pub const PROPERTY_INPUT_ID: &str = "task-detail-property";
pub const TITLE_INPUT_ID: &str = "task-detail-title";
pub const PROMPT_EDITOR_ID: &str = "task-detail-prompt";
pub const FORM_PROMPT_EDITOR_ID: &str = "task-form-prompt";
pub const PROMPT_IMAGE_ATTACHMENT_PREFIX: &str = "attachment:";
pub const COMMENT_EDIT_INPUT_ID: &str = "task-detail-comment-edit";
pub const REACTION_SEARCH_ID: &str = "task-detail-reaction-search";
pub const REACTION_SCROLL_ID: &str = "task-detail-reaction-scroll";
pub const SIDEBAR_PREFS_KEY: &str = "task_detail_sidebar";
pub const ACTIVITY_NEWEST_FIRST_PREF_KEY: &str = "task_detail_activity_newest_first";

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SidebarSection {
    QuickActions,
    PullRequests,
    Execution,
    TimeTracking,
    Details,
}

impl SidebarSection {
    pub const ALL: [Self; 5] = [
        Self::QuickActions,
        Self::PullRequests,
        Self::TimeTracking,
        Self::Execution,
        Self::Details,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::QuickActions => "快捷操作",
            Self::PullRequests => "Pull Request",
            Self::Execution => "执行日志",
            Self::TimeTracking => "时间追踪",
            Self::Details => "详情",
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct SidebarPreferences {
    order: Vec<SidebarSection>,
    hidden: Vec<SidebarSection>,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub collapsed: bool,
}

impl SidebarPreferences {
    pub fn sections(&self) -> Vec<SidebarSection> {
        let mut sections = Vec::with_capacity(SidebarSection::ALL.len());
        for section in self.order.iter().copied().chain(SidebarSection::ALL) {
            if !sections.contains(&section) {
                sections.push(section);
            }
        }
        sections
    }

    pub fn visible(&self, section: SidebarSection) -> bool {
        !self.hidden.contains(&section)
    }

    pub fn set_visible(&mut self, section: SidebarSection, visible: bool) {
        match (self.visible(section), visible) {
            (true, false) => self.hidden.push(section),
            (false, true) => self.hidden.retain(|hidden| *hidden != section),
            _ => {}
        }
    }

    pub fn move_to(&mut self, section: SidebarSection, target: SidebarSection) {
        if section == target {
            return;
        }
        let mut sections = self.sections();
        let Some(from) = sections.iter().position(|entry| *entry == section) else { return };
        let Some(to) = sections.iter().position(|entry| *entry == target) else { return };
        sections.remove(from);
        sections.insert(to, section);
        self.order = if sections == SidebarSection::ALL { Vec::new() } else { sections };
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Field {
    Title,
    InlineTitle,
    Delete,
    TaskType,
    Status,
    Assignee,
    Followers,
    Priority,
    StartDate,
    DueDate,
    Flag(crate::work_views::TaskFlag),
    PullRequest,
    Properties,
    Custom,
    LabelDefinition,
    ReleaseDefinition(desktop_task_model::TaskVersionField),
    ModuleDefinition,
    Sidebar,
    Labels,
    Versions(desktop_task_model::TaskVersionField),
    Modules,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ToolbarPage {
    Actions,
    Property(Field),
    WorkflowResolution,
    QuickActions,
    Relations,
    Parent,
    Child,
    Duplicate,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum ToolbarAnchor {
    #[default]
    Header,
    More,
    Assignee,
    Workflow,
}

impl ToolbarAnchor {
    pub fn initial_page(self) -> ToolbarPage {
        match self {
            Self::Header | Self::More | Self::Workflow => ToolbarPage::Actions,
            Self::Assignee => ToolbarPage::Property(Field::Assignee),
        }
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum ActivityTab {
    #[default]
    All,
    Notes,
    WorkLog,
    Changes,
    Activity,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum PromptToolbarMenu {
    Selection(iced::Point),
    TextColor,
    Heading,
    Image,
    Table { columns: u8, rows: u8 },
}

#[derive(Debug, Clone)]
pub enum PromptEditorEvent {
    Edit(text_editor::Action),
    ContextMenu(PromptContextMenuEvent),
    EditTextColor(String),
    Format(MarkdownFormat),
    SetMenu(Option<PromptToolbarMenu>),
    Preview(bool),
    ToggleTask(TaskToggle),
    InsertImage(String),
}

#[derive(Debug, Clone)]
pub enum PromptContextMenuEvent {
    Open(iced::Point),
    Close,
    Undo,
    Redo,
    Copy,
    Cut,
    Paste,
    Delete,
    Pasted { request: u64, text: String },
}

#[derive(Default)]
pub struct PromptContextMenu {
    pub menu: TextEditorContextMenuState,
    pub pending_paste: Option<u64>,
}

#[derive(Debug, Clone)]
pub enum Event {
    TimeTracking(time_tracking::Event),
    IssueLinks(issue_links::Event),
    Subtasks(subtasks::Event),
    CopyTitle,
    TitleCopyFinished {
        request: u64,
        result: Result<(), String>,
    },
    TitleCopyExpired(u64),
    InlineTitleBlurred,
    StartPromptEdit,
    EditPrompt(text_editor::Action),
    PromptContextMenu(PromptContextMenuEvent),
    EditPromptTextColor(String),
    FormatPrompt(MarkdownFormat),
    SetPromptToolbarMenu(Option<PromptToolbarMenu>),
    InsertPromptImage(String),
    LoadPromptImage(String),
    PromptImageLoaded {
        id: String,
        request: u64,
        report_error: bool,
        result: Result<iced::widget::image::Handle, String>,
    },
    PreviewPrompt(bool),
    ToggleDraftTask(TaskToggle),
    TogglePromptTask(TaskToggle),
    CancelPromptEdit,
    SavePrompt,
    PromptSaved {
        request: u64,
        result: Result<String, String>,
    },
    OpenRelated(String),
    RelatedLoaded {
        request: u64,
        task_id: String,
        result: Result<Box<vw_api_agent_scheduler::AgentSchedulerTaskBoardStatusResponse>, String>,
    },
    ShowReactionPicker {
        target: ReactionTarget,
        show: bool,
    },
    ExpandReactionPicker,
    FilterReactions(String),
    SelectReactionGroup(Option<usize>),
    SetReaction {
        target: ReactionTarget,
        emoji: String,
        reacted: bool,
    },
    ShowThreadMenu {
        id: String,
        show: bool,
    },
    StartCommentEdit(String),
    CommentEditAction(text_editor::Action),
    CancelCommentEdit,
    SaveCommentEdit,
    AskDeleteComment(String),
    CancelDeleteComment,
    ConfirmDeleteComment,
    CreateSubtaskFromComment(String),
    CreatePlanFromComment(String),
    ToggleThread(String),
    SetThreadResolved {
        id: String,
        resolved: bool,
    },
    OpenReplyExecution(String),
    PickAttachment(Option<CommentTarget>),
    DropAttachment {
        target: AttachmentPasteTarget,
        path: std::path::PathBuf,
    },
    FlushDroppedAttachments,
    PasteIntoTarget(AttachmentPasteTarget),
    PasteAtPointer {
        target: AttachmentPasteTarget,
        editor: Option<AttachmentPasteTarget>,
    },
    PasteResolved {
        request: u64,
        editor: Option<AttachmentPasteTarget>,
        target: AttachmentPasteTarget,
        outcome: crate::creation::PasteOutcome,
    },
    AttachmentUploadProgress {
        request: u64,
        progress: AttachmentUploadProgress,
    },
    AttachmentUploadFinished {
        request: u64,
        target: Option<CommentTarget>,
        prompt_insert: Option<PromptInsertTarget>,
        result: Result<AttachmentUploadResult, String>,
    },
    RemoveCommentAttachment(CommentTarget, String),
    AttachmentMenu {
        target: AttachmentMenuTarget,
        show: bool,
    },
    OpenTaskAttachment {
        id: String,
        preview: bool,
    },
    TaskAttachmentDownloaded(Result<bool, String>),
    TaskAttachmentPreviewed(Result<(), String>),
    DeleteTaskAttachment(String),
    OpenToolbar(ToolbarAnchor),
    ShowToolbar(Option<ToolbarPage>),
    DismissToolbarSubmenu(ToolbarPage),
    ToggleSidebar,
    CreateSubtask,
    CopyTask,
    TaskCopied {
        project_path: String,
        request: u64,
        result: Result<AgentSchedulerCopyTaskResponse, String>,
    },
    CopyWorkDirectory,
    LocateInSidebar,
    SetParent(Option<String>),
    SetFollower {
        member_id: String,
        following: bool,
    },
    ShowSubtaskPhase(bool),
    SetSubtaskPhase(Option<u16>),
    AddChild(String),
    SetDuplicateOf(Option<String>),
    ConfirmDelete,
    Renamed {
        request: u64,
        result: Result<String, String>,
    },
    ShowTitleColor(bool),
    TitleColorInput(String),
    SetTitleColor(Option<[u8; 3]>),
    TitleColorSaved {
        project_path: String,
        task_id: String,
        request: u64,
        result: Result<Option<[u8; 3]>, String>,
    },
    Reload,
    PollReplies(u64),
    ReplyStream {
        comment_id: String,
        request: u64,
        update: reply::StreamUpdate,
    },
    ExpandComment(CommentTarget),
    CollapseComment(CommentTarget),
    EditComment(CommentTarget, text_editor::Action),
    OpenCommentEditorMenu(CommentTarget, iced::Point),
    CommentEditorMenu(CommentTarget, CommentEditorMenuAction),
    PasteCommentText(CommentTarget, u64, String),
    PostComment(CommentTarget),
    ToggleReplyMenu(CommentTarget),
    CloseReplyMenu,
    SelectReplyMode(CommentTarget, Option<AgentSchedulerTaskReplyMode>),
    ReplyOptions(CommentTarget, reply::Action),
    EditField(Option<Field>),
    EditProperty(String),
    CreateLabel,
    LabelCreated {
        task_id: String,
        label_id: String,
    },
    SetLabel {
        id: String,
        selected: bool,
    },
    CreateModule,
    ModuleCreated {
        task_id: String,
        module_id: String,
    },
    SetModule {
        id: String,
        selected: bool,
    },
    ClearLabels,
    ClearModules,
    CreateRelease,
    ReleaseCreated {
        task_id: String,
        release_id: String,
        field: desktop_task_model::TaskVersionField,
    },
    PickReleaseStatus(vw_api_agent_scheduler::AgentSchedulerTaskReleaseStatus),
    SetRelease {
        field: desktop_task_model::TaskVersionField,
        id: String,
        selected: bool,
    },
    ClearReleases(desktop_task_model::TaskVersionField),
    PickProperty {
        field_id: String,
        value: Option<vw_api_agent_scheduler::AgentSchedulerTaskPropertyValue>,
    },
    EditPropertyText(text_editor::Action),
    SubmitPropertyInput(String),
    AppendPropertyItem(String),
    FieldInput(String),
    PickField(Field, String),
    SetTaskType(desktop_task_model::TaskType),
    TaskTypeSaved {
        project_path: String,
        task_id: String,
        request: u64,
        result: Result<desktop_task_model::TaskType, String>,
    },
    PickStatus(desktop_task_model::TaskStatus),
    TaskStatusSaved {
        project_path: String,
        request: u64,
        status: desktop_task_model::TaskStatus,
        result: Result<(), String>,
    },
    SetTaskFlag(crate::work_views::TaskFlagValue),
    TaskFlagSaved {
        project_path: String,
        request: u64,
        value: crate::work_views::TaskFlagValue,
        result: Result<Box<vw_api_agent_scheduler::AgentSchedulerTaskBoardTaskDto>, String>,
    },
    ShiftCalendar(i32),
    DragSidebarSection(SidebarSection),
    DropSidebarSection(SidebarSection),
    MoveSidebarSection(SidebarSection, SidebarSection),
    SetSidebarSectionVisible(SidebarSection, bool),
    CancelSidebarDrag,
    ResetSidebar,
    SaveField,
    ClearField,
    UnlinkPullRequest(String),
    ToggleProperties,
    ToggleQuickActions,
    ToggleDetails,
    SelectActivityTab(ActivityTab),
    SetActivityNewestFirst(bool),
    Loaded {
        request: u64,
        result: Result<AgentSchedulerTaskDetailDto, String>,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PropertySubmission {
    Selection,
    Input,
    ListItem,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Operation {
    SaveTimeTracking,
    SaveWorkLog,
    DeleteWorkLog,
    OpenRelated,
    ChangeSubtasks,
    AssignSubtask,
    Load,
    PollReplies,
    RefreshActivity,
    PostComment,
    SaveField,
    SaveTaskType,
    SaveTaskStatus,
    SaveFollowers,
    SaveTaskFlag,
    Rename,
    SaveTitleColor,
    CopyTask,
    SavePrompt,
    SetReaction,
    SetThreadResolved,
    SetSubtaskPhase,
    EditComment,
    DeleteComment,
    UploadAttachment,
    DeleteAttachment,
    AddIssueLink,
    RemoveIssueLink,
    Unlink,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum CommentTarget {
    Task,
    Reply(String),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PromptInsertTarget {
    Modal,
    Form,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AttachmentPasteTarget {
    TaskBody,
    PromptModal,
    FormPrompt,
    Comment(CommentTarget),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PendingAttachmentUpload {
    pub target: AttachmentPasteTarget,
    pub path: std::path::PathBuf,
}

#[derive(Debug, Clone, Copy)]
pub enum CommentEditorMenuAction {
    Close,
    Copy,
    Cut,
    Paste,
    Delete,
}

#[derive(Debug, Clone)]
pub struct AttachmentUploadProgress {
    pub target: Option<CommentTarget>,
    pub name: String,
    pub file_index: usize,
    pub file_count: usize,
    pub sent_bytes: usize,
    pub total_bytes: usize,
    pub bytes_per_second: f64,
    pub average_bytes_per_second: f64,
}

#[derive(Debug, Clone, Default)]
pub struct AttachmentUploadResult {
    pub uploaded: Vec<AgentSchedulerTaskAttachmentDto>,
    pub failures: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AttachmentLocation {
    Task,
    Draft(CommentTarget),
    Comment(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AttachmentMenuTarget {
    pub id: String,
    pub location: AttachmentLocation,
}

impl CommentTarget {
    pub fn editor_id(&self) -> Id {
        match self {
            Self::Task => Id::new("task-detail-comment"),
            Self::Reply(id) => format!("task-detail-reply-{id}").into(),
        }
    }
}

#[derive(Default)]
pub struct CommentDraft {
    pub body: text_editor::Content,
    pub comment_id: Option<String>,
    pub file_ids: Vec<String>,
    pub delivery: CommentDelivery,
    pub reply: reply::ReplyDraft,
    pub pending_paste: Option<u64>,
}

#[derive(Default, PartialEq, Eq)]
pub enum CommentDelivery {
    #[default]
    Automatic,
    CommentOnly,
    Agent,
    Restart(String),
}

pub struct CommentEditDraft {
    pub id: String,
    pub original_body: String,
    pub editor: text_editor::Content,
}

impl CommentEditDraft {
    pub fn can_save(&self, comment: &AgentSchedulerTaskCommentDto) -> bool {
        let body = self.editor.text();
        let body = body.trim();
        self.original_body == comment.body
            && body != self.original_body
            && body.chars().count() <= 4000
            && (!body.is_empty() || !comment.attachments.is_empty() || !comment.file_ids.is_empty())
    }
}

pub fn can_manage_comment(comment: &AgentSchedulerTaskCommentDto) -> bool {
    comment.can_manage
        && !comment.deleted
        && !comment.agent_turn.as_ref().is_some_and(|turn| {
            matches!(
                turn.status,
                AgentSchedulerTaskAgentTurnStatus::Queued
                    | AgentSchedulerTaskAgentTurnStatus::Running
            )
        })
}

#[derive(Default)]
pub struct ReactionPicker {
    pub target: ReactionTarget,
    pub expanded: bool,
    pub query: String,
    pub group: Option<usize>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub enum ReactionTarget {
    #[default]
    Task,
    Comment(String),
}

impl CommentDraft {
    pub fn is_empty(&self) -> bool {
        self.file_ids.is_empty() && self.body.text().trim().is_empty()
    }
}

pub struct PromptDraft {
    pub body: text_editor::Content,
    pub history: desktop_ui_controls::text_editor_context_menu::EditHistory,
    pub context_menu: PromptContextMenu,
    pub preview: Option<PreviewDocument>,
    pub toolbar_menu: Option<PromptToolbarMenu>,
    pub text_color: Option<String>,
}

pub enum PromptImage {
    Loading(u64),
    Ready(iced::widget::image::Handle),
    Failed,
}

#[derive(Default)]
pub struct PromptMarkdown {
    source: String,
    pub document: PreviewDocument,
}

impl PromptMarkdown {
    pub fn update(&mut self, source: &str) {
        if self.source != source {
            self.document = parse_preview(source);
            source.clone_into(&mut self.source);
        }
    }
}

pub struct TitleCopy {
    pub request: u64,
    pub text: String,
    pub copied: bool,
}

#[derive(Default)]
pub struct State {
    pub time_tracking_editor: Option<time_tracking::Editor>,
    pub deleting_work_log: Option<crate::work_log::Deletion>,
    pub release_status: vw_api_agent_scheduler::AgentSchedulerTaskReleaseStatus,
    pub subtasks: subtasks::State,
    pub project: String,
    pub task_id: String,
    pub title_copy: Option<TitleCopy>,
    pub title_color_input: Option<String>,
    pub inline_title_original: Option<String>,
    pub prompt_markdown: PromptMarkdown,
    pub prompt_draft: Option<PromptDraft>,
    pub prompt_images: HashMap<String, PromptImage>,
    pub data: Option<AgentSchedulerTaskDetailDto>,
    pub issue_link_draft: Option<issue_links::Draft>,
    pub request: Option<(u64, Operation)>,
    pub activity_refresh_pending: bool,
    pub copy_request_id: Option<String>,
    pub load_failed: bool,
    pub reply_poll_generation: u64,
    pub reply_streams: HashMap<String, reply::CommentStream>,
    pub comment_drafts: HashMap<CommentTarget, CommentDraft>,
    pub comment_editor_menu: Option<(CommentTarget, iced::Point)>,
    pub attachment_menu: Option<AttachmentMenuTarget>,
    pub attachment_upload: Option<AttachmentUploadProgress>,
    pub pending_dropped_uploads: Vec<PendingAttachmentUpload>,
    pub drop_flush_scheduled: bool,
    pub pending_paste: Option<(u64, AttachmentPasteTarget)>,
    pub posting_comment: Option<CommentTarget>,
    pub reply_menu_target: Option<CommentTarget>,
    pub thread_menu: Option<String>,
    pub comment_edit: Option<CommentEditDraft>,
    pub deleting_comment: Option<String>,
    pub collapsed_comment_threads: HashSet<String>,
    pub expanded_resolved_threads: HashSet<String>,
    pub toolbar: Option<ToolbarPage>,
    pub toolbar_anchor: ToolbarAnchor,
    pub reaction_picker: Option<ReactionPicker>,
    pub locate_in_sidebar: bool,
    pub editor: Option<Field>,
    pub property_id: Option<String>,
    pub calendar_month: Option<chrono::NaiveDate>,
    pub property_text: text_editor::Content,
    pub sidebar_drag: Option<SidebarSection>,
    pub input: String,
    pub properties_collapsed: bool,
    pub quick_actions_collapsed: bool,
    pub details_collapsed: bool,
    pub activity_tab: ActivityTab,
    pub phase_picker_open: bool,
}

impl State {
    pub fn has_time_tracking_dialog(&self) -> bool {
        self.time_tracking_editor.is_some() || self.deleting_work_log.is_some()
    }

    pub fn has_active_replies(&self) -> bool {
        self.data.as_ref().is_some_and(|detail| {
            detail.collaboration.comments.iter().any(|comment| {
                comment.agent_turn.as_ref().is_some_and(|turn| {
                    matches!(
                        turn.status,
                        AgentSchedulerTaskAgentTurnStatus::Queued
                            | AgentSchedulerTaskAgentTurnStatus::Running
                    )
                })
            })
        })
    }

    pub fn comment_target_exists(&self, target: &CommentTarget) -> bool {
        match target {
            CommentTarget::Task => self.data.is_some(),
            CommentTarget::Reply(id) => self.comment(id).is_some_and(|comment| {
                comment.reply_to.is_none() && comment.resolved_at_ms.is_none()
            }),
        }
    }

    pub fn comment(&self, id: &str) -> Option<&AgentSchedulerTaskCommentDto> {
        self.data.as_ref()?.collaboration.comments.iter().find(|comment| comment.id == id)
    }

    pub fn reaction_target_exists(&self, target: &ReactionTarget) -> bool {
        match target {
            ReactionTarget::Task => self.data.is_some(),
            ReactionTarget::Comment(id) => self.comment(id).is_some_and(|comment| !comment.deleted),
        }
    }

    pub fn can_collapse_comment(&self, target: &CommentTarget) -> bool {
        self.request.is_none_or(|(_, operation)| operation != Operation::UploadAttachment)
            && self.posting_comment.as_ref() != Some(target)
            && !self
                .pending_paste
                .as_ref()
                .is_some_and(|(_, active)| matches!(active, AttachmentPasteTarget::Comment(active) if active == target))
            && !self
                .pending_dropped_uploads
                .iter()
                .any(|item| matches!(&item.target, AttachmentPasteTarget::Comment(active) if active == target))
            && self.comment_drafts.get(target).is_some_and(|draft| {
                draft.pending_paste.is_none() && draft.is_empty()
            })
    }

    pub fn can_post(&self, draft: &CommentDraft) -> bool {
        let body = draft.body.text();
        self.data.is_some()
            && !self.write_pending()
            && (!body.trim().is_empty() || !draft.file_ids.is_empty())
            && body.trim().chars().count() <= 4000
            && self.reply_selection_current(draft)
            && self.reply_settings_valid(draft)
    }

    pub fn write_pending(&self) -> bool {
        self.request.is_some_and(|(_, operation)| operation != Operation::PollReplies)
    }
}

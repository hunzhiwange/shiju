use desktop_chat_tools::state::{SessionToolBucket, SessionToolGroup, SessionToolSelectorState};
use desktop_settings_skills::types::SkillsDirectoryScope;
pub enum SelectionMessage {
    Bucket(SessionToolBucket),
    Search(String),
    Scope(SkillsDirectoryScope),
    Collapse(SessionToolGroup),
    Group(SessionToolGroup),
    All,
    Invert,
    Tool(String),
    ManualTool(String),
    Skill(String),
    ClearManualContext,
    Reset,
}
pub fn update(
    selector: &mut SessionToolSelectorState,
    base_tools: &[String],
    message: SelectionMessage,
) -> Option<&'static str> {
    match message {
        SelectionMessage::Bucket(bucket) => {
            if !selector.toggle_bucket(bucket) {
                return Some("至少保留一个工具分桶");
            }
            selector.reconcile_tools(base_tools);
        }
        SelectionMessage::Search(query) => selector.set_query(query),
        SelectionMessage::Scope(scope) => selector.select_skill_directory_scope(scope),
        SelectionMessage::Collapse(group) => selector.toggle_group_collapsed(group),
        SelectionMessage::Group(group) => {
            if !selector.toggle_group_tools(base_tools, group) {
                return Some("至少保留一个会话工具");
            }
        }
        SelectionMessage::All => selector.select_all_tools(base_tools),
        SelectionMessage::Invert => {
            if !selector.invert_tools(base_tools) {
                return Some("当前工具范围无法直接反选");
            }
        }
        SelectionMessage::Tool(tool_id) => {
            if !selector.toggle_tool(base_tools, &tool_id) {
                return Some("至少保留一个会话工具");
            }
        }
        SelectionMessage::ManualTool(tool_id) => selector.toggle_manual_tool(&tool_id),
        SelectionMessage::Skill(skill_id) => selector.toggle_manual_skill(&skill_id),
        SelectionMessage::ClearManualContext => selector.clear_manual_context_selection(),
        SelectionMessage::Reset => {
            selector.reset();
            selector.reconcile_tools(base_tools);
        }
    }
    None
}

#[derive(Debug, Clone)]
pub enum KnowledgeMessage {
    Open,
    Close,
    Create,
    Manage,
    Refresh,
    Loaded {
        session: String,
        request: desktop_chat_tools::state::KnowledgeRequest,
        entries: Option<Vec<desktop_chat_tools::state::KnowledgeEntry>>,
    },
    Search(String),
    Toggle(String),
    Confirm,
    Clear,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KnowledgeUnavailable {
    Employee,
    ExternalAcp,
    Workflow,
    Media,
    Task,
}

pub fn knowledge_unavailable<R>(
    runtime: &crate::session::agent::SessionRuntimeState<R>,
) -> Option<KnowledgeUnavailable> {
    if runtime.is_employee_chat() {
        Some(KnowledgeUnavailable::Employee)
    } else if runtime.acp_agent.is_some() {
        Some(KnowledgeUnavailable::ExternalAcp)
    } else if runtime.workflow_mode_enabled || runtime.is_plan_run_session {
        Some(KnowledgeUnavailable::Workflow)
    } else if runtime.pending_media_model.is_some() {
        Some(KnowledgeUnavailable::Media)
    } else if runtime.task_mode_enabled {
        Some(KnowledgeUnavailable::Task)
    } else {
        None
    }
}

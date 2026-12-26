use crate::draft::{normalize_task_model, set_task_executor_selection};
use desktop_task_model::TaskImportRecord;
use desktop_task_model::{Task, TaskDraft, TaskStatus};

pub fn duplicate_task(source_task: Task, initial_status: TaskStatus) -> Task {
    let mut copied_task = Task::new(source_task.priority);
    if crate::draft::independent_native_backend(&source_task).is_some() {
        copied_task.model = source_task.model;
        copied_task.agent = source_task.agent;
        copied_task.acp_agent = source_task.acp_agent;
        copied_task.acp_native_selection = source_task.acp_native_selection;
    }
    copied_task.task_type = source_task.task_type;
    copied_task.assignee = source_task.assignee;
    copied_task.description = source_task.description;
    copied_task.title_color = source_task.title_color;
    copied_task.prompt = source_task.prompt;
    copied_task.status = initial_status;
    copied_task.auto_promote_delay_ms = source_task.auto_promote_delay_ms;
    copied_task
}

pub fn task_from_draft(draft: &TaskDraft, initial_status: TaskStatus) -> Option<Task> {
    let title = draft.description.trim();
    let prompt = if draft.prompt.trim().is_empty() { title } else { draft.prompt.as_str() };
    if prompt.is_empty() {
        return None;
    }
    let priority = draft.priority.parse().unwrap_or(999);
    let auto_promote_delay_seconds: u64 = draft.auto_promote_delay_seconds.parse().unwrap_or(0);
    let auto_promote_delay_ms = auto_promote_delay_seconds.saturating_mul(1000);

    let mut task = Task::new(priority);
    task.apply_native_selection(draft.acp_native_selection.clone());
    task.task_type = draft.task_type;
    task.status = initial_status;
    task.description = title.to_owned();
    task.prompt = prompt.to_owned();
    task.auto_promote_delay_ms =
        if auto_promote_delay_ms > 0 { Some(auto_promote_delay_ms) } else { None };
    Some(task)
}

pub fn apply_task_draft(task: &mut Task, draft: &TaskDraft, now_ms: u64) {
    if let Some(change) = &draft.acp_native_selection
        && let Some(backend) = crate::draft::independent_native_backend(task)
        && change.as_ref().is_none_or(|selection| selection.backend == backend)
    {
        task.apply_native_selection(Some(change.clone()));
    }
    task.priority = draft.priority.parse().unwrap_or(task.priority);
    task.prompt = draft.prompt.clone();
    task.updated_at_ms = now_ms;
}

fn tasks_from_import(
    imported: Vec<TaskImportRecord>,
    default_priority: u32,
    draft: &TaskDraft,
    initial_status: TaskStatus,
) -> Vec<Task> {
    let mut tasks_to_create = Vec::new();
    for record in imported {
        let mut task = Task::new(record.priority.unwrap_or(default_priority));
        task.task_type = draft.task_type;
        task.status = initial_status;
        task.prompt = record.prompt;
        if record.model.as_deref() == Some(desktop_task_model::TASK_MODEL_ACP_NATIVE) {
            task.model = desktop_task_model::TASK_MODEL_ACP_NATIVE.to_owned();
            task.agent = record.agent;
            task.acp_agent = record.acp_agent;
            task.apply_native_selection(record.acp_native_selection);
        }
        tasks_to_create.push(task);
    }

    tasks_to_create
}

pub fn draft_from_task(draft: &mut TaskDraft, task: &Task) {
    draft.acp_native_selection = crate::draft::independent_native_backend(task)
        .and_then(|_| task.acp_native_selection.clone())
        .map(Some);
    draft.task_type = task.task_type;
    draft.priority = task.priority.to_string();
    draft.prompt = task.prompt.clone();
}

pub struct InputModelSelection<'a> {
    pub model: &'a str,
    pub task_mode_enabled: bool,
    pub executor: Option<String>,
}
pub struct InputTaskOptions {
    pub agent: Option<String>,
    pub acp_native_selection: Option<vw_api_agent_scheduler::AcpNativeSelection>,
    pub priority: String,
    pub model: String,
    pub reasoning_effort: Option<vw_api_chat_identity::ReasoningEffortDto>,
}
pub fn task_from_input(
    content: &str,
    default_priority: u32,
    initial_status: TaskStatus,
    selection: InputModelSelection<'_>,
    options: Option<InputTaskOptions>,
) -> Option<Task> {
    let raw = content.trim();
    if raw.is_empty() {
        return None;
    }
    let priority = options
        .as_ref()
        .and_then(|options| options.priority.trim().parse::<u32>().ok().filter(|p| *p > 0))
        .unwrap_or(default_priority);
    let mut task = Task::new(priority);
    task.status = initial_status;
    task.prompt = crate::helpers::output::build_task_prompt_from_input(raw, Some(priority));
    if let Some(options) = options {
        task.reasoning_effort = options.reasoning_effort;
        if selection.task_mode_enabled {
            task.model = normalize_task_model(&options.model);
        } else if !selection.model.trim().is_empty() {
            task.model = selection.model.trim().to_string();
        }
        let native = task.model == desktop_task_model::TASK_MODEL_ACP_NATIVE;
        set_task_executor_selection(&mut task, selection.executor);
        if native {
            let backend = task.acp_agent.as_deref()?;
            if !selection.task_mode_enabled
                || options.acp_native_selection.as_ref().is_some_and(|s| {
                    vw_api_agent_scheduler::validate_task_native_selection(
                        s,
                        Some(&task.model),
                        Some(backend),
                        false,
                    )
                    .is_err()
                })
            {
                return None;
            }
            task.agent = options.agent;
            task.reasoning_effort = None;
            task.acp_native_selection = options.acp_native_selection;
        } else if options.acp_native_selection.is_some() {
            return None;
        }
    } else {
        if !selection.model.trim().is_empty() {
            task.model = selection.model.trim().to_string();
        }
        set_task_executor_selection(&mut task, None);
    }
    Some(task)
}

pub fn tasks_from_import_content(
    content: &str,
    default_priority: u32,
    draft: &TaskDraft,
    initial_status: TaskStatus,
) -> Result<Vec<Task>, String> {
    if content.trim().is_empty() {
        return Ok(Vec::new());
    }
    let imported = desktop_task_model::parse_task_import_content(content)?;
    Ok(tasks_from_import(imported, default_priority, draft, initial_status))
}

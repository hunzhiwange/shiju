use desktop_task_model::{Task, TaskDraft, TaskStatus, normalize_task_model_input, normalize_task_acp_agent_input};
use desktop_task_model::TaskExecutorBackend;

const DEFAULT_TASK_EXECUTOR_LABEL: &str = "未使用 ACP";

pub fn normalize_task_model(model: &str) -> String {
    normalize_task_model_input(model)
}

pub fn normalize_task_acp_agent(value: Option<&str>) -> Option<String> {
    value.and_then(normalize_task_acp_agent_input)
}

// The gateway only projects this source and backend for standalone tasks.
pub fn independent_native_backend(task: &Task) -> Option<&str> {
    let backend = task.acp_agent.as_deref().filter(|id| !id.is_empty())?;
    (task.model == desktop_task_model::TASK_MODEL_ACP_NATIVE
        && task.acp_native_selection.as_ref().is_none_or(|s| s.backend == backend)).then_some(backend)
}

pub fn set_task_executor_selection(task: &mut Task, value: Option<String>) {
    let next = normalize_task_acp_agent(value.as_deref());
    if task.acp_agent.is_some() && task.acp_agent != next {
        task.agent = None;
        task.reasoning_effort = None;
    }
    task.set_acp_agent(next);
    if task.acp_agent.is_none() && task.model == desktop_task_model::TASK_MODEL_ACP_NATIVE {
        task.model.clear();
    }
}

pub fn initial_task_status_for_workflow_id(workflow_id: &str) -> TaskStatus {
    TaskStatus::all_for_workflow_id(workflow_id).into_iter().next().unwrap_or(TaskStatus::Pool)
}

pub fn task_acp_agent_label(value: Option<&str>) -> String {
    match normalize_task_acp_agent(value) {
        Some(agent) => TaskExecutorBackend::from_id(&agent)
            .map(|backend| backend.label().to_string())
            .unwrap_or(agent),
        None => DEFAULT_TASK_EXECUTOR_LABEL.to_string(),
    }
}

pub fn parse_priority_or_default(priority: &str, default_priority: u32) -> u32 {
    priority.trim().parse::<u32>().ok().filter(|value| *value > 0).unwrap_or(default_priority)
}

pub fn import_demo_content(template: &str) -> Option<&'static str> {
    match template {
        "JSON 示例" => Some(
            r#"[
  {"priority": 900, "prompt": "定位登录接口 500 错误的根因，并给出修复方案"},
  {"priority": 700, "prompt": "为登录接口补充单元测试和错误码断言"}
]"#,
        ),
        "CSV 示例" => Some(
            "priority,prompt\n900,定位登录接口 500 错误的根因，并给出修复方案\n700,为登录接口补充单元测试和错误码断言",
        ),
        "TSV 示例" => Some(
            "priority\tprompt\n900\t定位登录接口 500 错误的根因，并给出修复方案\n700\t为登录接口补充单元测试和错误码断言",
        ),
        _ => None,
    }
}

#[cfg(test)]
#[path = "draft_tests.rs"]
mod draft_tests;

pub fn reset_create_draft(
    draft: &mut TaskDraft,
    prompt_editor: &mut iced::widget::text_editor::Content,
) {
    *draft = TaskDraft::default();
    *prompt_editor = iced::widget::text_editor::Content::with_text(&draft.prompt);
}

use desktop_chat_input::input_panel::{execution_model_picker as picker, task_mode::NativeScope};
use vw_api_acp_model::acp_model_source::{AcpModelSource, AcpModelSourceCapability, AcpSessionModelSelection};

pub struct NativeEditor {
    pub scope: NativeScope,
    pub picker: picker::Picker,
    pub original: Option<desktop_task_model::AcpNativeSelection>,
}

impl NativeEditor {
    pub fn new(task: &Task, scope: NativeScope) -> Self {
        let mut picker = picker::Picker::new(Some(AcpSessionModelSelection {
            source: AcpModelSource::CliLocal, ..Default::default()
        }), None);
        picker.restore_native(task.acp_native_selection.clone());
        Self { scope, picker, original: task.acp_native_selection.clone() }
    }

    pub fn context(backend: &str) -> picker::Context<'_> {
        picker::Context {
            agent: picker::Agent::Acp { backend, sources: Some(&[AcpModelSourceCapability::Supported {
                source: AcpModelSource::CliLocal,
            }]) },
            catalog: picker::Catalog::Unavailable,
        }
    }
}

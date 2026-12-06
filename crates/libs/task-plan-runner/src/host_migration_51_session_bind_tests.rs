//! plan-run 子会话 Info 绑定与可渲染历史落盘测试。

use crate::{
    PlanTaskEntry, PlanTasksDocument, SessionRunRequest, SessionRunner,
    session_bind::{ensure_plan_run_session_info, persist_plan_run_session_history},
};
use async_trait::async_trait;
use std::collections::VecDeque;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use vw_api_task::TaskPlanRunRequest;

#[derive(Clone)]
struct ScriptedSessionRunner {
    responses: Arc<Mutex<VecDeque<Result<String, String>>>>,
    plan_fixture: Arc<Mutex<Option<PlanFixture>>>,
    task_files: Arc<Mutex<Vec<PathBuf>>>,
}

#[derive(Clone)]
struct PlanFixture {
    plan_dir: PathBuf,
    tasks: Vec<PlanTaskEntry>,
}

#[async_trait]
impl SessionRunner for ScriptedSessionRunner {
    async fn run_session(
        &self,
        request: SessionRunRequest,
        _delta_tx: Option<tokio::sync::mpsc::Sender<String>>,
    ) -> Result<String, String> {
        if let Some(fixture) = self.plan_fixture.lock().expect("fixture lock").take() {
            write_plan_fixture(&fixture)?;
            *self.task_files.lock().expect("task files lock") =
                fixture.tasks.iter().map(|task| fixture.plan_dir.join(&task.file)).collect();
        }
        // 子任务成功后写入完成清单，使目标模式无需模型验收即可通过。
        if !request.session_id.ends_with("-plan") {
            complete_task_mds(&self.task_files.lock().expect("task files lock"));
        }
        self.responses
            .lock()
            .expect("responses lock")
            .pop_front()
            .unwrap_or_else(|| Err("scripted session runner: no more responses".to_string()))
    }
}

fn complete_task_mds(task_files: &[PathBuf]) {
    for path in task_files {
        if path.extension().and_then(|ext| ext.to_str()) == Some("md")
            && path.file_name().and_then(|name| name.to_str()) != Some("plan.md")
            && path.file_name().and_then(|name| name.to_str()) != Some("prompt.md")
        {
            let _ = std::fs::write(
                path,
                "# 任务\n\n状态：已完成\n\n完成条件：子任务已实现\n\n验证命令：cargo test -p vw-agent --lib\n\n验证结果：退出码：0；通过\n",
            );
        }
    }
}

fn write_plan_fixture(fixture: &PlanFixture) -> Result<(), String> {
    let plan_abs = &fixture.plan_dir;
    std::fs::create_dir_all(plan_abs)
        .map_err(|error| format!("create plan dir failed: {error}"))?;

    let doc = PlanTasksDocument {
        plan_dir: plan_abs.to_string_lossy().to_string(),
        tasks: fixture.tasks.clone(),
    };
    let tasks_json = serde_json::to_string_pretty(&doc)
        .map_err(|error| format!("serialize tasks.json failed: {error}"))?;
    std::fs::write(plan_abs.join("tasks.json"), tasks_json)
        .map_err(|error| format!("write tasks.json failed: {error}"))?;
    std::fs::write(plan_abs.join("plan.md"), "# plan\n")
        .map_err(|error| format!("write plan.md failed: {error}"))?;
    std::fs::write(plan_abs.join("prompt.md"), "# prompt\n")
        .map_err(|error| format!("write prompt.md failed: {error}"))?;

    for task in &fixture.tasks {
        let path = plan_abs.join(&task.file);
        std::fs::write(&path, format!("# {}\n\nstatus: 未开始\n", task.title))
            .map_err(|error| format!("write {} failed: {error}", path.display()))?;
    }
    Ok(())
}

fn entry(id: &str, title: &str, file: &str, batch: u32) -> PlanTaskEntry {
    PlanTaskEntry {
        id: id.to_string(),
        title: title.to_string(),
        file: file.to_string(),
        batch,
        depends_on_batches: Vec::new(),
        status: "未开始".to_string(),
    }
}

#[tokio::test]
async fn plan_run_binds_child_session_info_with_parent() {
    crate::test_host::install();
    let temp = tempfile::tempdir().expect("tempdir");
    let root = temp.path().to_string_lossy().to_string();
    let session_id = "bind-demo-plan";
    let parent_id = "main-chat-session";

    ensure_plan_run_session_info(session_id, Some(parent_id), &root)
        .await
        .expect("ensure info should succeed");

    let info = session_store::ui_store::load_agent_session_any(session_id)
        .expect("Info should be readable from store");
    assert_eq!(info.id, session_id);
    assert_eq!(info.parent_id.as_deref(), Some(parent_id));
    assert_eq!(info.directory, root);
    assert!(info.is_first_response_pending());
    assert!(info.title.is_empty());
    assert!(info.is_plan_run());
    let created = info.time.created;
    let slug = info.slug.clone();

    ensure_plan_run_session_info(session_id, Some(parent_id), &root)
        .await
        .expect("repeated ensure info should succeed");

    let rebound = session_store::ui_store::load_agent_session_any(session_id)
        .expect("rebound Info should be readable from store");
    assert_eq!(rebound.time.created, created);
    assert_eq!(rebound.slug, slug);
    assert_eq!(rebound.parent_id.as_deref(), Some(parent_id));
    assert!(rebound.title.is_empty());
    assert!(rebound.is_plan_run());

    persist_plan_run_session_history(
        session_id,
        &root,
        "规划 · bind-demo",
        "user prompt",
        "assistant reply",
        Some(created),
    )
    .await
    .expect("history persist should succeed");

    let chat = session_store::ui_store::load_session_any(session_id)
        .expect("ChatSession should be loadable");
    assert!(chat.steps.iter().any(|step| {
        step.finish_reason.as_deref() == Some(session_ui_types::PLAN_RUN_PLANNING_SUCCEEDED)
            && step.started_ms == created
            && step.finished_ms.is_some_and(|finished| finished >= created)
    }));
    assert!(
        !chat.messages.is_empty() || !chat.calls.is_empty(),
        "messages or calls must be non-empty for desktop render"
    );
    assert!(
        chat.messages.len() >= 2,
        "expected user+assistant messages, got {}",
        chat.messages.len()
    );
    assert_eq!(chat.messages[0].content, "user prompt");
    assert_eq!(chat.messages[1].content, "assistant reply");
    assert_eq!(chat.title, "规划 · bind-demo");
    let committed = session_store::ui_store::load_agent_session_any(session_id).unwrap();
    assert_eq!(committed.title, chat.title);
    assert!(!committed.is_first_response_pending());
}

#[tokio::test]
async fn plan_run_binds_session_info_without_parent() {
    crate::test_host::install();
    let temp = tempfile::tempdir().expect("tempdir");
    let root = temp.path().to_string_lossy().to_string();
    let session_id = "bind-orphan-plan";

    ensure_plan_run_session_info(session_id, None, &root)
        .await
        .expect("ensure info without parent should still create Info");

    let info = session_store::ui_store::load_agent_session_any(session_id)
        .expect("Info should exist even without parent_session_id");
    assert_eq!(info.id, session_id);
    assert_eq!(info.parent_id, None);
    assert!(info.is_first_response_pending());
    assert!(info.title.is_empty());
}

#[tokio::test]
async fn plan_run_binds_and_persists_history_through_run_task_plan() {
    crate::test_host::install();
    let temp = tempfile::tempdir().expect("tempdir");
    let root = temp.path().to_string_lossy().to_string();
    let task_id = "bind-flow";
    let plan_dir = crate::plan_dir_abs(temp.path(), task_id);
    let parent_id = "parent-main";

    let runner = ScriptedSessionRunner {
        responses: Arc::new(Mutex::new(VecDeque::from(vec![
            Ok("plan ready".to_string()),
            Ok("subtask done".to_string()),
        ]))),
        plan_fixture: Arc::new(Mutex::new(Some(PlanFixture {
            plan_dir,
            tasks: vec![entry("1", "实现绑定", "1-bind.md", 1)],
        }))),
        task_files: Arc::new(Mutex::new(Vec::new())),
    };

    let request = TaskPlanRunRequest {
        query: "绑定子会话并落盘历史".to_string(),
        root: root.clone(),
        model: None,
        agent: None,
        acp_agent: None,
        parent_session_id: Some(parent_id.to_string()),
    };

    crate::runner::run_task_plan_in_home(task_id, &request, &runner, temp.path(), |_| true)
        .await
        .expect("run_task_plan should succeed");

    let planning_id = format!("{task_id}-plan");
    let subtask_id = format!("{task_id}-1");

    let planning_info = session_store::ui_store::load_agent_session_any(&planning_id)
        .expect("planning Info should exist");
    assert_eq!(planning_info.parent_id.as_deref(), Some(parent_id));
    assert!(planning_info.title.contains("规划"));

    let subtask_info = session_store::ui_store::load_agent_session_any(&subtask_id)
        .expect("subtask Info should exist");
    assert_eq!(subtask_info.parent_id.as_deref(), Some(parent_id));
    assert!(subtask_info.title.contains("实现绑定"));

    let planning_chat = session_store::ui_store::load_session_any(&planning_id)
        .expect("planning ChatSession should load");
    assert!(!planning_chat.messages.is_empty(), "planning messages must be non-empty for desktop");

    let subtask_chat = session_store::ui_store::load_session_any(&subtask_id)
        .expect("subtask ChatSession should load");
    assert!(!subtask_chat.messages.is_empty(), "subtask messages must be non-empty for desktop");
}

#[tokio::test]
async fn run_plan_persists_subtask_details_before_finished_event() {
    crate::test_host::install();
    let temp = tempfile::tempdir().expect("tempdir");
    let root = temp.path().join("project");
    std::fs::create_dir_all(&root).expect("create project root");
    let root = root.to_string_lossy().to_string();
    let task_id = format!("clickable-{}", std::process::id());
    let plan_dir = crate::plan_dir_abs(temp.path(), &task_id);
    let parent_id = "parent-clickable";
    let subtask_id = format!("{task_id}-1");

    let runner = ScriptedSessionRunner {
        responses: Arc::new(Mutex::new(VecDeque::from(vec![
            Ok("plan ready".to_string()),
            Ok("subtask persisted".to_string()),
        ]))),
        plan_fixture: Arc::new(Mutex::new(Some(PlanFixture {
            plan_dir,
            tasks: vec![entry("1", "可点击子任务", "1-clickable.md", 1)],
        }))),
        task_files: Arc::new(Mutex::new(Vec::new())),
    };
    let request = TaskPlanRunRequest {
        query: "完成子任务并在结束事件前持久化".to_string(),
        root: root.clone(),
        model: None,
        agent: None,
        acp_agent: None,
        parent_session_id: Some(parent_id.to_string()),
    };
    let observed = Arc::new(Mutex::new(None));
    let captured = Arc::clone(&observed);

    crate::runner::run_task_plan_in_home(&task_id, &request, &runner, temp.path(), |event| {
        if let vw_api_task::TaskPlanRunStreamEventDto::SubtaskFinished {
            session_id,
            success,
            ..
        } = event
        {
            assert!(success, "persisted subtask should finish successfully");
            let info = session_store::ui_store::load_agent_session_any(&session_id)
                .expect("Info must be readable before SubtaskFinished");
            let chat = session_store::ui_store::load_session_any(&session_id)
                .expect("ChatSession must be readable before SubtaskFinished");
            *captured.lock().expect("observed lock") = Some((info, chat));
            return false;
        }
        true
    })
    .await
    .expect("plan run should reach persisted subtask event");

    let (info, chat) = observed.lock().expect("observed lock").take().expect("finished snapshot");
    assert_eq!(info.id, subtask_id);
    assert_eq!(info.parent_id.as_deref(), Some(parent_id));
    assert_eq!(info.directory, root);
    assert!(!chat.messages.is_empty(), "persisted ChatSession messages must be non-empty");
}

#[tokio::test]
async fn run_plan_does_not_report_subtask_success_when_session_persistence_fails() {
    crate::test_host::install();
    let temp = tempfile::tempdir().expect("tempdir");
    let missing_root = temp.path().join("missing-project");
    let task_id = format!("unpersisted-{}", std::process::id());
    let runner = ScriptedSessionRunner {
        responses: Arc::new(Mutex::new(VecDeque::from(vec![
            Ok("plan ready".to_string()),
            Ok("subtask output".to_string()),
        ]))),
        plan_fixture: Arc::new(Mutex::new(Some(PlanFixture {
            plan_dir: crate::plan_dir_abs(temp.path(), &task_id),
            tasks: vec![entry("1", "不可持久化子任务", "1-unpersisted.md", 1)],
        }))),
        task_files: Arc::new(Mutex::new(Vec::new())),
    };
    let request = TaskPlanRunRequest {
        query: "存储失败必须显式报告".to_string(),
        root: missing_root.to_string_lossy().to_string(),
        model: None,
        agent: None,
        acp_agent: None,
        parent_session_id: Some("parent-unpersisted".to_string()),
    };
    let finished = Arc::new(Mutex::new(None));
    let captured = Arc::clone(&finished);

    crate::runner::run_task_plan_in_home(&task_id, &request, &runner, temp.path(), |event| {
        if let vw_api_task::TaskPlanRunStreamEventDto::SubtaskFinished {
            success,
            error,
            ..
        } = event
        {
            *captured.lock().expect("finished lock") = Some((success, error));
            return false;
        }
        true
    })
    .await
    .expect("storage failure should be reported by event");

    let (success, error) = finished.lock().expect("finished lock").take().expect("finished event");
    assert!(!success, "unpersisted session must not report success");
    assert!(
        error.as_deref().is_some_and(|error| error.contains("plan-run root 不是目录")),
        "storage failure should be visible in SubtaskFinished: {error:?}"
    );
}

#[tokio::test]
async fn plan_run_retry_replaces_legacy_failure_history_and_preserves_title() {
    crate::test_host::install();
    use session_store::ui_store;
    use session_ui_types::{ChatMessage, ChatRole};

    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().to_str().unwrap();
    let tenant = ui_store::current_tenant_scope();
    let project_id = agent_project::from_directory(&tenant, temp.path()).await.unwrap().0.id;
    let scope = Some(project_id.as_str());
    let session_id = "legacy-subtask";
    let info = session_info::Info {
        id: session_id.into(),
        slug: session_info::Info::plan_run_slug("legacy"),
        project_id: project_id.clone(),
        directory: root.into(),
        parent_id: Some("parent-chat".into()),
        summary: None,
        share: None,
        title: "Renamed".into(),
        version: agent_installation::version(),
        time: session_info::TimeInfo {
            created: 1,
            updated: 1,
            compacting: None,
            archived: None,
        },
        permission: None,
        fork_execution_started: None,
        revert: None,
    };
    ui_store::save_agent_session_scoped_for_tenant(&tenant, &info, scope).unwrap();
    let mut legacy = session_ui_types::ChatSession {
        id: session_id.into(),
        title: info.title.clone(),
        messages: Vec::new(),
        message_ids: vec![None, None],
        calls: Vec::new(),
        steps: Vec::new(),
        created_ms: 1,
        updated_ms: 1,
    };
    for (role, content) in
        [(ChatRole::User, "failed prompt"), (ChatRole::Assistant, "子任务失败: old error")]
    {
        legacy.messages.push(ChatMessage {
            role,
            content: content.into(),
            model: None,
            think_timing: Vec::new(),
            processing_timing: None,
        });
    }
    ui_store::save_session_scoped(&legacy, scope).unwrap();

    ensure_plan_run_session_info(session_id, Some("parent-chat"), root).await.unwrap();
    persist_plan_run_session_history(session_id, root, "Stage label", "retry prompt", "new answer", None)
        .await
        .unwrap();

    let chat = ui_store::load_session_scoped(session_id, scope).unwrap();
    assert_eq!(chat.title, "Renamed");
    assert_eq!(chat.messages[0].content, "retry prompt");
    assert_eq!(chat.messages[1].content, "new answer");
}

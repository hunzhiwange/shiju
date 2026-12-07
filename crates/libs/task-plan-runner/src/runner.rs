//! 计划生成与按批次调度的子会话执行器。

use super::goal::check_plan_file;
use super::goal::{
    GoalTaskFilesState, build_goal_continuation_prompt, goal_turn_session_id,
    inspect_goal_task_file, inspect_goal_task_files,
};
use super::prompts::{
    build_execution_prompt, build_goal_planning_prompt_for_dir, plan_dir_abs, plan_dir_name,
};
use super::session_bind::{ensure_plan_run_session_info, persist_plan_run_session_history};
use super::{PlanTaskEntry, build_batch_stages, load_tasks_json};
use async_trait::async_trait;
use futures_util::{StreamExt, stream::FuturesUnordered};
use session_engine::child_agent::coordinator::{
    ChildAgentTaskSnapshot, ChildAgentTaskState, ScopedChildExecution,
    global_child_agent_coordinator,
};
use std::path::{Path, PathBuf};
use std::time::Duration;
use tokio_util::sync::CancellationToken;
use vw_api_task::{TaskPlanRunRequest, TaskPlanRunStreamEventDto};

const MAX_CONCURRENT_SUBTASKS_PER_BATCH: usize = 5;

/// 子任务首次执行失败后允许的额外重试次数。
///
/// 重试只重新运行当前子任务，不重新进入规划阶段，也不会提前启动后续批次。
const SUBTASK_RETRY_MAX_ATTEMPTS: usize = 3;

/// plan-run 本身不为后台后代设置业务超时；用长等待兜底协调器的有限超时接口。
const DESCENDANT_WAIT_TIMEOUT: Duration = Duration::from_secs(365 * 24 * 60 * 60);
const DESCENDANT_SHUTDOWN_TIMEOUT: Duration = Duration::from_secs(30);
pub const DESCENDANT_SHUTDOWN_UNCONFIRMED: &str = "plan descendant shutdown unconfirmed";

/// 单次会话启动参数（规划或子任务）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SessionRunRequest {
    /// 会话 ID。
    pub session_id: String,
    /// 提示词 / 查询文本。
    pub query: String,
    /// 工作区根目录。
    pub root: String,
    /// 可选模型。
    pub model: Option<String>,
    /// 可选委托 agent。
    pub agent: Option<String>,
    /// 可选 ACP agent。
    pub acp_agent: Option<String>,
}

/// 可注入的会话启动抽象，便于单测替换真实 LLM。
#[async_trait]
pub trait SessionRunner: Send + Sync {
    /// 启动一次会话并返回完整输出文本。
    async fn run_session(
        &self,
        request: SessionRunRequest,
        delta_tx: Option<tokio::sync::mpsc::Sender<String>>,
    ) -> Result<String, String>;

    async fn run_session_with_cancellation(
        &self,
        request: SessionRunRequest,
        delta_tx: Option<tokio::sync::mpsc::Sender<String>>,
        cancellation: CancellationToken,
    ) -> Result<String, String> {
        tokio::select! {
            biased;
            _ = cancellation.cancelled() => Err("子任务会话已取消".to_string()),
            result = self.run_session(request, delta_tx) => result,
        }
    }
}

pub fn prepare_plan_directory(
    root: &str,
    home: &Path,
    task_id: &str,
    acp_agent: Option<&str>,
) -> anyhow::Result<PathBuf> {
    use anyhow::{Context, ensure};
    if selected_acp_agent(acp_agent).is_none() {
        let path = plan_dir_abs(home, task_id);
        ensure!(
            !home.as_os_str().is_empty(),
            "无法解析用户 home，计划目录目标: {}",
            path.display()
        );
        std::fs::create_dir_all(&path).with_context(|| path.display().to_string())?;
        return Ok(path);
    }

    prepare_workspace_plan_directory(root, task_id)
}

fn prepare_workspace_plan_directory(root: &str, task_id: &str) -> anyhow::Result<PathBuf> {
    use anyhow::ensure;
    let workspace = Path::new(root).canonicalize()?;
    let plans = workspace.join("shiju-plans");
    std::fs::create_dir_all(&plans)?;
    ensure!(plans.canonicalize()? == plans, "工作区计划目录不能使用符号链接");
    let path = plans.join(plan_dir_name(task_id));
    std::fs::create_dir_all(&path)?;
    ensure!(path.canonicalize()? == path, "工作区计划目录不能使用符号链接");
    Ok(path)
}

/// 使用根取消令牌执行计划；取消会抢占当前规划、批次等待、重试或目标续轮。
pub async fn run_task_plan_with_cancellation<R, F>(
    task_id: &str,
    request: &TaskPlanRunRequest,
    runner: &R,
    cancellation: CancellationToken,
    mut on_event: F,
) -> Result<(), String>
where
    R: SessionRunner + ?Sized,
    F: FnMut(TaskPlanRunStreamEventDto) -> bool,
{
    tokio::select! {
        biased;
        _ = cancellation.cancelled() => {
            let _ = on_event(TaskPlanRunStreamEventDto::Cancelled {
                task_id: task_id.to_string(),
                session_id: None,
            });
            Ok(())
        }
        result = run_task_plan(task_id, request, runner, &mut on_event) => result,
    }
}

/// Scheduled turns may write plan files only inside their registered worktree.
pub async fn run_scheduled_task_plan<R, F>(
    task_id: &str,
    request: &TaskPlanRunRequest,
    runner: &R,
    cancellation: CancellationToken,
    mut on_event: F,
) -> Result<(), String>
where
    R: SessionRunner + ?Sized,
    F: FnMut(TaskPlanRunStreamEventDto) -> bool,
{
    let result = run_plan(
        task_id, request, runner, &agent_paths::paths().home, &cancellation, true, &mut on_event,
    ).await;
    if cancellation.is_cancelled() && !result.as_ref().is_err_and(|error|
        error.starts_with(DESCENDANT_SHUTDOWN_UNCONFIRMED))
    {
        let _ = on_event(TaskPlanRunStreamEventDto::Cancelled {
            task_id: task_id.to_string(),
            session_id: None,
        });
        return Ok(());
    }
    result
}

/// 规划 → 读 `tasks.json` → 按批次执行子会话，并通过回调推送事件。
///
/// 回调返回 `false` 时提前停止。子任务失败时先在原子任务会话内进行有限重试；
/// 重试耗尽后发出 `Blocked` 并停止后续批次。该路径仍返回 `Ok(())`
/// （失败已通过事件表达）。规划/调度级错误发出 `Error` 并返回 `Err`。
pub async fn run_task_plan<R, F>(
    task_id: &str,
    request: &TaskPlanRunRequest,
    runner: &R,
    on_event: F,
) -> Result<(), String>
where
    R: SessionRunner + ?Sized,
    F: FnMut(TaskPlanRunStreamEventDto) -> bool,
{
    run_task_plan_in_home(task_id, request, runner, &agent_paths::paths().home, on_event).await
}

pub async fn run_task_plan_in_home<R, F>(
    task_id: &str,
    request: &TaskPlanRunRequest,
    runner: &R,
    home: &Path,
    on_event: F,
) -> Result<(), String>
where
    R: SessionRunner + ?Sized,
    F: FnMut(TaskPlanRunStreamEventDto) -> bool,
{
    run_plan(task_id, request, runner, home, &CancellationToken::new(), false, on_event).await
}

async fn run_plan<R, F>(
    task_id: &str,
    request: &TaskPlanRunRequest,
    runner: &R,
    home: &Path,
    cancellation: &CancellationToken,
    scheduled: bool,
    mut on_event: F,
) -> Result<(), String>
where
    R: SessionRunner + ?Sized,
    F: FnMut(TaskPlanRunStreamEventDto) -> bool,
{
    if cancellation.is_cancelled() {
        return Ok(());
    }
    let root = request.root.trim();
    if root.is_empty() {
        let message = "task-plan-run 需要非空 root".to_string();
        let _ = on_event(TaskPlanRunStreamEventDto::Error {
            task_id: Some(task_id.to_string()),
            message: message.clone(),
        });
        return Err(message);
    }
    if request.query.trim().is_empty() {
        let message = "task-plan-run 需要非空 query".to_string();
        let _ = on_event(TaskPlanRunStreamEventDto::Error {
            task_id: Some(task_id.to_string()),
            message: message.clone(),
        });
        return Err(message);
    }

    let plan_dir = if scheduled {
        prepare_workspace_plan_directory(root, task_id)
    } else {
        prepare_plan_directory(root, home, task_id, request.acp_agent.as_deref())
    };
    let plan_abs = match plan_dir {
        Ok(plan_abs) => plan_abs,
        Err(error) => {
            let message = format!("无法创建计划目录: {error}");
            let _ = on_event(TaskPlanRunStreamEventDto::Error {
                task_id: Some(task_id.to_string()),
                message: message.clone(),
            });
            return Err(message);
        }
    };
    let plan_dir_display = path_display(&plan_abs);
    let planning_session = planning_session_id(task_id);
    let coordinator = global_child_agent_coordinator();
    // 规划会话是本次运行的团队根。团队可使用更低的项目并发设置。
    coordinator.cap_team_capacity(&planning_session, MAX_CONCURRENT_SUBTASKS_PER_BATCH);
    let parent_session_id =
        request.parent_session_id.as_deref().map(str::trim).filter(|value| !value.is_empty());
    let planning_title = format!("规划 · {task_id}");

    if let Err(error) =
        ensure_plan_run_session_info(&planning_session, parent_session_id, root).await
    {
        tracing::warn!(
            target: "vw_agent::task_plan_run",
            task_id = %task_id,
            session_id = %planning_session,
            error = %error,
            "绑定规划会话 Info 失败，继续规划"
        );
    }

    if !emit(
        &mut on_event,
        TaskPlanRunStreamEventDto::PlanningStarted {
            task_id: task_id.to_string(),
            plan_dir: plan_dir_display.clone(),
            session_id: planning_session.clone(),
        },
    ) {
        return Ok(());
    }

    // 网关 plan-run 固定目标模式：规划提示始终要求独立验收关卡。
    let planning_prompt = build_goal_planning_prompt_for_dir(task_id, &request.query, &plan_abs);
    let (planning_delta_tx, mut planning_delta_rx) = tokio::sync::mpsc::channel(64);
    let planning_started_ms = crate::host::host().now_ms();
    let planning_cancellation = cancellation.child_token();
    let planning_run = runner.run_session_with_cancellation(
        SessionRunRequest {
            session_id: planning_session.clone(),
            query: planning_prompt.clone(),
            root: root.to_string(),
            model: request.model.clone(),
            agent: request.agent.clone(),
            acp_agent: request.acp_agent.clone(),
        },
        Some(planning_delta_tx),
        planning_cancellation.clone(),
    );
    tokio::pin!(planning_run);
    let planning_result = loop {
        tokio::select! {
            result = &mut planning_run => {
                while let Ok(delta) = planning_delta_rx.try_recv() {
                    if !emit(
                        &mut on_event,
                        TaskPlanRunStreamEventDto::SessionDelta {
                            task_id: task_id.to_string(),
                            session_id: planning_session.clone(),
                            delta,
                        },
                    ) {
                        return Ok(());
                    }
                }
                break result;
            },
            delta = planning_delta_rx.recv() => {
                let Some(delta) = delta else {
                    break planning_run.await;
                };
                if !emit(
                    &mut on_event,
                    TaskPlanRunStreamEventDto::SessionDelta {
                        task_id: task_id.to_string(),
                        session_id: planning_session.clone(),
                        delta,
                    },
                ) {
                    return Ok(());
                }
            }
        }
    };
    let Some(planning_descendants) =
        wait_for_session_descendants(task_id, &planning_session, &planning_cancellation, scheduled, |event| {
            std::future::ready(emit(&mut on_event, event))
        })
        .await?
    else {
        return Ok(());
    };
    if cancellation.is_cancelled() {
        return Ok(());
    }
    let planning_output = match planning_result.and_then(require_stage_response) {
        Ok(mut output) => {
            append_descendant_evidence(&mut output, &planning_descendants);
            output
        }
        Err(mut error) => {
            append_descendant_evidence(&mut error, &planning_descendants);
            let message = format!("规划会话失败: {error}");
            let _ = on_event(TaskPlanRunStreamEventDto::Error {
                task_id: Some(task_id.to_string()),
                message: message.clone(),
            });
            return Err(message);
        }
    };

    let restrict_files = scheduled || selected_acp_agent(request.acp_agent.as_deref()).is_some();
    let tasks_json_path = plan_abs.join("tasks.json");
    let plan = check_plan_file(&plan_abs, &tasks_json_path, restrict_files)
        .and_then(|()| load_tasks_json(&tasks_json_path));
    if let Err(error) = persist_plan_run_session_history(
        &planning_session,
        root,
        &planning_title,
        &planning_prompt,
        &planning_output,
        plan.is_ok().then_some(planning_started_ms),
    )
    .await {
        tracing::warn!(session_id = %planning_session, %error, "提交规划会话历史失败");
    }
    let document = match plan {
        Ok(document) => document,
        Err(error) => {
            let preview = truncate_for_error(&planning_output, 800);
            let guidance = if tasks_json_path.is_file() {
                "tasks.json 已写出，但内容格式不符合运行时要求；请检查字段类型和必填字段"
            } else {
                "规划会话未在固定目录写出任务文件；请确认模型通过写文件工具落盘，而不是只在回复里描述计划"
            };
            let message = format!(
                "规划完成后无法加载 tasks.json: {error}。{guidance}。规划输出预览:\n{preview}"
            );
            let _ = on_event(TaskPlanRunStreamEventDto::Error {
                task_id: Some(task_id.to_string()),
                message: message.clone(),
            });
            return Err(message);
        }
    };

    if !emit(
        &mut on_event,
        TaskPlanRunStreamEventDto::PlanCreated {
            task_id: task_id.to_string(),
            plan_dir: plan_dir_display.clone(),
            plan_md_path: path_display(&plan_abs.join("plan.md")),
            prompt_md_path: path_display(&plan_abs.join("prompt.md")),
            tasks_json_path: path_display(&tasks_json_path),
            subtask_count: document.tasks.len(),
            session_id: planning_session.clone(),
        },
    ) {
        return Ok(());
    }

    let stages = match build_batch_stages(&document.tasks) {
        Ok(stages) => stages,
        Err(error) => {
            let message = format!("批次调度失败: {error}");
            let _ = on_event(TaskPlanRunStreamEventDto::Error {
                task_id: Some(task_id.to_string()),
                message: message.clone(),
            });
            return Err(message);
        }
    };

    let check_file = |path: &Path, on_event: &mut F| {
        check_plan_file(&plan_abs, path, restrict_files).inspect_err(|message| {
            let _ = on_event(TaskPlanRunStreamEventDto::Error {
                task_id: Some(task_id.to_string()),
                message: message.clone(),
            });
        })
    };
    let plan_markdown_path = plan_abs.join("plan.md");
    check_file(&plan_markdown_path, &mut on_event)?;
    let plan_markdown = std::fs::read_to_string(plan_markdown_path).unwrap_or_default();
    let mut combined_output = String::new();
    let team_capacity = coordinator.team_capacity(&planning_session);

    for stage in stages {
        let batch = document.tasks[stage[0]].batch;
        let subtask_ids: Vec<String> =
            stage.iter().map(|&index| document.tasks[index].id.clone()).collect();

        if !emit(
            &mut on_event,
            TaskPlanRunStreamEventDto::BatchStarted {
                task_id: task_id.to_string(),
                batch,
                subtask_ids: subtask_ids.clone(),
            },
        ) {
            return Ok(());
        }

        // 启动本批任务前，检查所有任务文件并准备提示词。
        let mut launches = Vec::with_capacity(stage.len());
        for index in stage {
            let task = &document.tasks[index];
            let task_file_abs = resolve_task_file(&plan_abs, task);
            check_file(&task_file_abs, &mut on_event)?;
            let subtask_markdown = std::fs::read_to_string(&task_file_abs).unwrap_or_default();
            let prompt = build_execution_prompt(
                &request.query,
                task.batch,
                &task.depends_on_batches,
                &plan_abs,
                &task_file_abs,
                &plan_markdown,
                &subtask_markdown,
            );
            launches.push(PreparedLaunch {
                index,
                task: task.clone(),
                task_file_display: path_display(&task_file_abs),
                session_title: task.title.clone(),
                session_request: SessionRunRequest {
                    session_id: plan_subtask_session_id(task_id, &task.id, index, scheduled),
                    query: prompt,
                    root: root.to_string(),
                    model: request.model.clone(),
                    agent: request.agent.clone(),
                    acp_agent: request.acp_agent.clone(),
                },
            });
        }

        let (stage_event_tx, mut stage_event_rx) = tokio::sync::mpsc::channel(64);
        let mut launches = launches.into_iter().peekable();
        let mut running = FuturesUnordered::new();
        let mut stage_success = true;
        let mut stage_evidence = Vec::with_capacity(subtask_ids.len());
        let mut stopping = false;
        let mut batch_error = None;
        let batch_cancellation = cancellation.child_token();
        while launches.peek().is_some() || !running.is_empty() {
            if batch_cancellation.is_cancelled() && !stopping {
                stopping = true;
                launches.by_ref().for_each(drop);
            }
            if stopping && running.is_empty() {
                break;
            }
            // 等待许可的同时继续处理已启动的任务，以便它们完成并归还许可。
            let can_launch =
                running.len() < MAX_CONCURRENT_SUBTASKS_PER_BATCH && launches.peek().is_some();
            let ((index, task, task_file_display, result), execution) = tokio::select! {
                biased;
                _ = batch_cancellation.cancelled(), if !stopping => continue,
                permit = team_capacity.clone().acquire_owned(), if can_launch => {
                    let launch = launches.next().expect("pending workflow subtask");
                    let session_id = &launch.session_request.session_id;
                    if let Err(error) =
                        ensure_plan_run_session_info(session_id, parent_session_id, root).await
                    {
                        tracing::warn!(
                            target: "vw_agent::task_plan_run",
                            task_id = %task_id,
                            session_id = %session_id,
                            error = %error,
                            "绑定子任务会话 Info 失败，继续执行"
                        );
                    }
                    let agent = launch.session_request.agent.as_deref()
                        .map(str::trim)
                        .filter(|agent| !agent.is_empty())
                        .unwrap_or("main");
                    let title = launch.task.title.trim();
                    let tracked_task = if title.is_empty() { session_id.as_str() } else { title };
                    let started = permit.map_err(anyhow::Error::from).and_then(|permit| {
                        coordinator.start_scoped_child(
                            &planning_session, session_id, agent, tracked_task, permit,
                        )
                    });
                    let execution = match started {
                        Ok(execution) => execution,
                        Err(error) => {
                            let message = format!("启动工作流子智能体失败: {error}");
                            let _ = on_event(TaskPlanRunStreamEventDto::Error {
                                task_id: Some(task_id.to_string()),
                                message: message.clone(),
                            });
                            batch_error = Some(message);
                            batch_cancellation.cancel();
                            continue;
                        }
                    };
                    if !emit(
                        &mut on_event,
                        TaskPlanRunStreamEventDto::SubtaskStarted {
                            task_id: task_id.to_string(),
                            batch,
                            subtask_id: launch.task.id.clone(),
                            title: launch.task.title.clone(),
                            task_file: launch.task_file_display.clone(),
                            session_id: session_id.clone(),
                        },
                    ) {
                        return Ok(());
                    }
                    let stage_event_tx = stage_event_tx.clone();
                    let turn_cancellation = batch_cancellation.child_token();
                    running.push(async move {
                        let result = {
                            let execution_cancel = execution.cancellation_token();
                            let runnable = run_prepared_launch_with_retry(
                                task_id, runner, launch, stage_event_tx, &execution,
                                turn_cancellation.clone(), scheduled,
                            );
                            tokio::pin!(runnable);
                            tokio::select! {
                                biased;
                                _ = execution_cancel.cancelled() => {
                                    turn_cancellation.cancel();
                                    runnable.await
                                },
                                result = &mut runnable => result,
                            }
                        };
                        (result, execution)
                    });
                    continue;
                }
                Some(result) = running.next(), if !running.is_empty() => {
                    // 子任务结束事件必须在该会话已发出的增量之后。
                    while let Ok(event) = stage_event_rx.try_recv() {
                        if !emit(&mut on_event, event) {
                            return Ok(());
                        }
                    }
                    result
                }
                Some(event) = stage_event_rx.recv() => {
                    if !emit(&mut on_event, event) {
                        return Ok(());
                    }
                    continue;
                }
            };

            if let Err(error) = &result
                && error.starts_with(DESCENDANT_SHUTDOWN_UNCONFIRMED)
            {
                batch_error = Some(error.clone());
                batch_cancellation.cancel();
            }
            let (output, error) = match result {
                Ok(output) => {
                    let error = match inspect_goal_task_file(&plan_abs, &task, restrict_files) {
                        Ok(GoalTaskFilesState::Complete) => None,
                        Ok(GoalTaskFilesState::Pending(reason))
                        | Ok(GoalTaskFilesState::Blocked(reason))
                        | Err(reason) => Some(reason),
                    };
                    (Some(output), error)
                }
                Err(error) => (None, Some(error)),
            };
            stage_evidence.push((
                index,
                subtask_execution_evidence(&task, output.as_deref(), error.as_deref()),
            ));
            let success = error.is_none();
            stage_success &= success;
            let session_id = plan_subtask_session_id(task_id, &task.id, index, scheduled);
            if let Err(error) = execution.finish(None, error.as_deref()) {
                tracing::warn!(%session_id, %error, "更新工作流子智能体终态失败");
            }
            if !emit(
                &mut on_event,
                TaskPlanRunStreamEventDto::SubtaskFinished {
                    task_id: task_id.to_string(),
                    batch,
                    subtask_id: task.id,
                    title: task.title,
                    task_file: task_file_display,
                    success,
                    output,
                    error,
                    session_id,
                },
            ) {
                return Ok(());
            }
        }

        if let Some(error) = batch_error {
            return Err(error);
        }
        if cancellation.is_cancelled() {
            return Ok(());
        }
        stage_evidence.sort_unstable_by_key(|(index, _)| *index);
        for (_, evidence) in stage_evidence {
            if !combined_output.is_empty() {
                combined_output.push_str("\n\n");
            }
            combined_output.push_str(&evidence);
        }

        if !emit(
            &mut on_event,
            TaskPlanRunStreamEventDto::BatchFinished {
                task_id: task_id.to_string(),
                batch,
                subtask_ids,
                success: stage_success,
            },
        ) {
            return Ok(());
        }
    }

    run_goal_completion_loop(
        task_id,
        request,
        runner,
        &mut on_event,
        &plan_abs,
        &plan_dir_display,
        &plan_markdown,
        &document.tasks,
        combined_output,
        cancellation,
        restrict_files,
        scheduled,
    )
    .await
}

#[allow(clippy::too_many_arguments)]
async fn run_goal_completion_loop<R, F>(
    task_id: &str,
    request: &TaskPlanRunRequest,
    runner: &R,
    on_event: &mut F,
    plan_abs: &Path,
    plan_dir_display: &str,
    plan_markdown: &str,
    tasks: &[PlanTaskEntry],
    mut execution_evidence: String,
    cancellation: &CancellationToken,
    restrict_files: bool,
    scheduled: bool,
) -> Result<(), String>
where
    R: SessionRunner + ?Sized,
    F: FnMut(TaskPlanRunStreamEventDto) -> bool,
{
    let root = request.root.trim();
    let parent_session_id =
        request.parent_session_id.as_deref().map(str::trim).filter(|value| !value.is_empty());
    let mut turn = 1_u32;
    while !cancellation.is_cancelled() {
        let task_files_state = match inspect_goal_task_files(plan_abs, tasks, restrict_files) {
            Ok(state) => state,
            Err(message) => {
                let _ = on_event(TaskPlanRunStreamEventDto::Error {
                    task_id: Some(task_id.to_string()),
                    message: message.clone(),
                });
                return Err(message);
            }
        };
        let reason = match &task_files_state {
            GoalTaskFilesState::Complete => {
                let _ = on_event(TaskPlanRunStreamEventDto::Finished {
                    task_id: task_id.to_string(),
                    plan_dir: plan_dir_display.to_string(),
                    status: "completed".to_string(),
                    output: execution_evidence,
                    session_id: Some(goal_turn_session_id(task_id, turn)),
                });
                return Ok(());
            }
            GoalTaskFilesState::Blocked(reason) => {
                let _ = on_event(TaskPlanRunStreamEventDto::Blocked {
                    task_id: task_id.to_string(),
                    batch: None,
                    subtask_id: None,
                    reason: reason.clone(),
                    session_id: goal_turn_session_id(task_id, turn),
                });
                return Ok(());
            }
            GoalTaskFilesState::Pending(reason) => reason.clone(),
        };

        if !emit(
            on_event,
            TaskPlanRunStreamEventDto::GoalEvaluated {
                task_id: task_id.to_string(),
                turn,
                achieved: false,
                reason: reason.clone(),
                session_id: goal_turn_session_id(task_id, turn),
            },
        ) {
            return Ok(());
        }

        turn = turn.saturating_add(1);
        let continuation_session_id = goal_turn_session_id(task_id, turn);
        let continuation_title = format!("目标续轮 · 第 {turn} 轮");
        if let Err(error) =
            ensure_plan_run_session_info(&continuation_session_id, parent_session_id, root).await
        {
            tracing::warn!(
                target: "vw_agent::task_plan_run",
                task_id = %task_id,
                session_id = %continuation_session_id,
                error = %error,
                "绑定目标续轮会话 Info 失败，继续执行"
            );
        }

        if !emit(
            on_event,
            TaskPlanRunStreamEventDto::GoalTurnStarted {
                task_id: task_id.to_string(),
                turn,
                session_id: continuation_session_id.clone(),
                reason: reason.clone(),
            },
        ) {
            return Ok(());
        }

        let continuation_prompt = build_goal_continuation_prompt(
            &request.query,
            plan_abs,
            tasks,
            plan_markdown,
            &reason,
            &task_files_state,
            &execution_evidence,
        );
        let continuation_cancellation = cancellation.child_token();
        let continuation_result = runner
            .run_session_with_cancellation(
                SessionRunRequest {
                    session_id: continuation_session_id.clone(),
                    query: continuation_prompt.clone(),
                    root: root.to_string(),
                    model: request.model.clone(),
                    agent: request.agent.clone(),
                    acp_agent: request.acp_agent.clone(),
                },
                None,
                continuation_cancellation.clone(),
            )
            .await;
        let Some(continuation_descendants) =
            wait_for_session_descendants(task_id, &continuation_session_id, &continuation_cancellation, scheduled, |event| {
                std::future::ready(emit(on_event, event))
            })
            .await?
        else {
            return Ok(());
        };

        if cancellation.is_cancelled() {
            return Ok(());
        }
        match continuation_result.and_then(require_stage_response) {
            Ok(mut output) => {
                append_descendant_evidence(&mut output, &continuation_descendants);
                if let Err(error) = persist_plan_run_session_history(
                    &continuation_session_id,
                    root,
                    &continuation_title,
                    &continuation_prompt,
                    &output,
                    None,
                )
                .await
                {
                    tracing::warn!(session_id = %continuation_session_id, %error, "提交目标续轮会话历史失败");
                }
                if !execution_evidence.is_empty() {
                    execution_evidence.push_str("\n\n");
                }
                execution_evidence.push_str(&output);
            }
            Err(mut error) => {
                append_descendant_evidence(&mut error, &continuation_descendants);
                if scheduled {
                    let message = format!("目标续轮失败: {error}");
                    let _ = on_event(TaskPlanRunStreamEventDto::Error {
                        task_id: Some(task_id.to_string()),
                        message: message.clone(),
                    });
                    return Err(message);
                }
                if !execution_evidence.is_empty() {
                    execution_evidence.push_str("\n\n");
                }
                execution_evidence.push_str(&format!("目标续轮失败: {error}"));
            }
        }
    }
    Ok(())
}

fn require_stage_response(output: String) -> Result<String, String> {
    if session_engine::child_agent::history::visible_answer_from_execution_output(&output).is_empty() {
        return Err("计划会话未返回有效回复".to_string());
    }
    Ok(output)
}

pub async fn wait_for_session_descendants<F, Fut>(
    task_id: &str,
    session_id: &str,
    cancellation: &CancellationToken,
    close_runtimes: bool,
    on_waiting: F,
) -> Result<Option<Vec<ChildAgentTaskSnapshot>>, String>
where
    F: FnOnce(TaskPlanRunStreamEventDto) -> Fut,
    Fut: std::future::Future<Output = bool>,
{
    let coordinator = global_child_agent_coordinator();
    let initial = coordinator
        .descendant_snapshots(session_id, &[])
        .map_err(|error| format!("{DESCENDANT_SHUTDOWN_UNCONFIRMED}: {session_id}: {error}"))?;
    let active_descendant_session_ids = initial
        .iter()
        .filter(|task| !task.state.is_terminal())
        .map(|task| task.child_session_id.clone())
        .collect::<Vec<_>>();

    if !active_descendant_session_ids.is_empty()
        && !on_waiting(TaskPlanRunStreamEventDto::SessionWaiting {
            task_id: task_id.to_string(),
            session_id: session_id.to_string(),
            active_descendant_session_ids,
        })
        .await
    {
        return Ok(None);
    }

    let waiting = coordinator.wait_for_descendants(session_id, &[], DESCENDANT_WAIT_TIMEOUT);
    tokio::pin!(waiting);
    let outcome = tokio::select! {
        outcome = &mut waiting => outcome,
        _ = cancellation.cancelled() => {
            tokio::time::timeout(DESCENDANT_SHUTDOWN_TIMEOUT, waiting).await.map_err(|_| {
                format!("{DESCENDANT_SHUTDOWN_UNCONFIRMED}: {session_id}: timed out after cancellation")
            })?
        }
    }.map_err(|error| format!("{DESCENDANT_SHUTDOWN_UNCONFIRMED}: {session_id}: {error}"))?;
    if outcome.timed_out {
        return Err(format!("{DESCENDANT_SHUTDOWN_UNCONFIRMED}: {session_id}: timed out"));
    }
    if close_runtimes
        && !coordinator.close_descendant_runtimes(session_id, DESCENDANT_SHUTDOWN_TIMEOUT).await
    {
        return Err(format!("{DESCENDANT_SHUTDOWN_UNCONFIRMED}: {session_id}: worker still running"));
    }
    Ok(Some(outcome.tasks))
}

fn append_descendant_evidence(output: &mut String, tasks: &[ChildAgentTaskSnapshot]) {
    if tasks.is_empty() {
        return;
    }
    if !output.is_empty() {
        output.push_str("\n\n");
    }
    output.push_str("[AgentTool 后代终态]\n");
    for task in tasks {
        output.push_str("- session=");
        output.push_str(&task.child_session_id);
        output.push_str(" state=");
        output.push_str(descendant_state_label(task.state));
        if let Some(task_output) = task.output.as_deref().filter(|value| !value.trim().is_empty()) {
            output.push_str(" output=");
            output.push_str(&descendant_evidence_preview(task_output));
        }
        if let Some(error) = task.error.as_deref().filter(|value| !value.trim().is_empty()) {
            output.push_str(" error=");
            output.push_str(&descendant_evidence_preview(error));
        }
        output.push('\n');
    }
}

fn descendant_state_label(state: ChildAgentTaskState) -> &'static str {
    match state {
        ChildAgentTaskState::Queued => "queued",
        ChildAgentTaskState::Running => "running",
        ChildAgentTaskState::Succeeded => "succeeded",
        ChildAgentTaskState::Failed => "failed",
        ChildAgentTaskState::Cancelled => "cancelled",
    }
}

fn descendant_evidence_preview(value: &str) -> String {
    truncate_for_error(&value.split_whitespace().collect::<Vec<_>>().join(" "), 400)
}

struct PreparedLaunch {
    index: usize,
    task: PlanTaskEntry,
    task_file_display: String,
    session_title: String,
    session_request: SessionRunRequest,
}

async fn run_prepared_launch_with_retry<R>(
    task_id: &str,
    runner: &R,
    launch: PreparedLaunch,
    stage_event_tx: tokio::sync::mpsc::Sender<TaskPlanRunStreamEventDto>,
    execution: &ScopedChildExecution,
    cancellation: CancellationToken,
    scheduled: bool,
) -> (usize, PlanTaskEntry, String, Result<String, String>)
where
    R: SessionRunner + ?Sized,
{
    let session_id = launch.session_request.session_id.clone();
    let query = launch.session_request.query.clone();
    let root = launch.session_request.root.clone();
    let title = launch.session_title.clone();
    let mut retry_attempt = 0usize;

    loop {
        let (delta_tx, mut delta_rx) = tokio::sync::mpsc::channel(64);
        let turn_cancellation = cancellation.child_token();
        let session_run = runner.run_session_with_cancellation(
            launch.session_request.clone(),
            Some(delta_tx),
            turn_cancellation.clone(),
        );
        tokio::pin!(session_run);
        let result = loop {
            tokio::select! {
                result = &mut session_run => {
                    while let Ok(delta) = delta_rx.try_recv() {
                        let _ = stage_event_tx
                            .send(TaskPlanRunStreamEventDto::SessionDelta {
                                task_id: task_id.to_string(),
                                session_id: session_id.clone(),
                                delta,
                            })
                            .await;
                    }
                    break result;
                },
                delta = delta_rx.recv() => {
                    let Some(delta) = delta else {
                        break session_run.await;
                    };
                    let _ = stage_event_tx
                        .send(TaskPlanRunStreamEventDto::SessionDelta {
                            task_id: task_id.to_string(),
                            session_id: session_id.clone(),
                            delta,
                        })
                        .await;
                }
            }
        };
        // 工作流槽位仍归此任务。暂让出执行许可，供同一团队的后代使用。
        execution.pause();
        let descendants = wait_for_session_descendants(task_id, &session_id, &turn_cancellation, scheduled, |event| {
            let stage_event_tx = stage_event_tx.clone();
            async move { stage_event_tx.send(event).await.is_ok() }
        }).await;
        let descendants = match descendants {
            Ok(Some(descendants)) => descendants,
            Ok(None) => Vec::new(),
            Err(error) => {
                return (launch.index, launch.task, launch.task_file_display, Err(error));
            }
        };
        if cancellation.is_cancelled() {
            return (launch.index, launch.task, launch.task_file_display, Err("子任务会话已取消".into()));
        }
        let result = result
            .and_then(require_stage_response)
            .map(|mut output| {
                append_descendant_evidence(&mut output, &descendants);
                output
            })
            .map_err(|mut error| {
                append_descendant_evidence(&mut error, &descendants);
                error
            });

        match result {
            Ok(output) => {
                let result = persist_plan_run_session_history(
                    &session_id,
                    &root,
                    &title,
                    &query,
                    &output,
                    None,
                )
                .await
                .map(|()| output)
                .map_err(|error| format!("子任务会话持久化失败: {error}"));
                return (launch.index, launch.task, launch.task_file_display, result);
            }
            Err(error) if retry_attempt < SUBTASK_RETRY_MAX_ATTEMPTS => {
                retry_attempt += 1;
                tracing::warn!(
                    target: "vw_agent::task_plan_run",
                    task_id = %launch.task.id,
                    session_id = %session_id,
                    retry_attempt,
                    max_retries = SUBTASK_RETRY_MAX_ATTEMPTS,
                    error = %error,
                    "子任务会话失败，重新执行当前子任务"
                );
                let retry_notice = format!(
                    "\n\n[系统] 当前子任务执行失败，正在重试（{retry_attempt}/{SUBTASK_RETRY_MAX_ATTEMPTS}）：{}\n",
                    truncate_for_error(&error, 280)
                );
                let _ = stage_event_tx
                    .send(TaskPlanRunStreamEventDto::SessionDelta {
                        task_id: task_id.to_string(),
                        session_id: session_id.clone(),
                        delta: retry_notice,
                    })
                    .await;
                let resume = tokio::select! {
                    _ = cancellation.cancelled() => {
                        return (launch.index, launch.task, launch.task_file_display, Err("子任务会话已取消".into()));
                    }
                    result = execution.resume() => result,
                };
                if let Err(error) = resume {
                    return (
                        launch.index,
                        launch.task,
                        launch.task_file_display,
                        Err(format!("无法恢复子任务会话: {error}")),
                    );
                }
            }
            Err(error) => {
                return (
                    launch.index,
                    launch.task,
                    launch.task_file_display,
                    Err(format!(
                        "当前子任务已额外重试 {SUBTASK_RETRY_MAX_ATTEMPTS} 次仍失败: {error}"
                    )),
                );
            }
        }
    }
}

fn subtask_execution_evidence(
    task: &PlanTaskEntry,
    output: Option<&str>,
    error: Option<&str>,
) -> String {
    let mut evidence = format!("## 子任务 [{}] {}", task.id, task.title);
    if let Some(output) = output {
        evidence.push_str("\n会话输出：\n");
        evidence.push_str(if output.trim().is_empty() { "（空）" } else { output.trim() });
    }
    match error {
        Some(error) => {
            evidence.push_str("\n验收结果：失败\n失败原因：");
            evidence.push_str(error.trim());
        }
        None => evidence.push_str("\n验收结果：满足任务文件完成契约"),
    }
    evidence
}

fn emit<F>(on_event: &mut F, event: TaskPlanRunStreamEventDto) -> bool
where
    F: FnMut(TaskPlanRunStreamEventDto) -> bool,
{
    on_event(event)
}

fn resolve_task_file(plan_abs: &Path, task: &PlanTaskEntry) -> PathBuf {
    let file = Path::new(&task.file);
    if file.is_absolute() { file.to_path_buf() } else { plan_abs.join(file) }
}

fn path_display(path: &Path) -> String {
    path.to_string_lossy().replace('\\', "/")
}

fn sanitize_session_part(value: &str) -> String {
    super::prompts::sanitize_task_plan_id_part(value)
}

fn planning_session_id(task_id: &str) -> String {
    format!("{}-plan", sanitize_session_part(task_id))
}

fn subtask_session_id(task_id: &str, subtask_id: &str) -> String {
    format!("{}-{}", sanitize_session_part(task_id), sanitize_session_part(subtask_id))
}

fn plan_subtask_session_id(task_id: &str, subtask_id: &str, index: usize, scheduled: bool) -> String {
    if scheduled {
        format!("{}-subtask-{index}", sanitize_session_part(task_id))
    } else {
        subtask_session_id(task_id, subtask_id)
    }
}

fn truncate_for_error(value: &str, max_chars: usize) -> String {
    let trimmed = value.trim();
    if trimmed.is_empty() {
        return "(空)".to_string();
    }
    let truncated: String = trimmed.chars().take(max_chars).collect();
    if trimmed.chars().count() > max_chars { format!("{truncated}…") } else { truncated }
}

fn selected_acp_agent(agent: Option<&str>) -> Option<&str> { agent.map(str::trim).filter(|agent| !agent.is_empty()) }

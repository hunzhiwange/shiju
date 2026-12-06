//! Native Agent tools for the current project's task board.
use anyhow::{Context, Result, ensure};
use async_trait::async_trait;
use serde::Deserialize;
use serde_json::{Value, json};
use tool_types::{Tool, ToolCallResult, ToolResult};
use vw_api_agent_scheduler::{
    AgentSchedulerCommandKindDto as Command, AgentSchedulerCommandPayloadDto,
    AgentSchedulerCommandRequest, AgentSchedulerCreateTaskRequest,
    AgentSchedulerMoveTaskPayloadDto, AgentSchedulerSelectWorkflowRequest,
    AgentSchedulerTaskBoardTaskDto, AgentSchedulerTaskMetadataPatchDto,
    AgentSchedulerUpdateWorkflowHandoffRequest, AgentTaskKindDto,
};
use vw_api_task::TaskPoolWorkflowStepHandoffDto;
use vw_api_transport::TimestampMs;

use crate::gateway::api::handlers::agent_scheduler::scheduler;

pub(super) enum TaskBoardTool {
    Read,
    Write,
}

#[derive(Deserialize)]
#[serde(tag = "action", rename_all = "snake_case", deny_unknown_fields)]
enum ReadAction {
    List { status_key: Option<String>, offset: Option<usize> },
    Get { task_id: String },
    Workflow,
    Workflows,
    Agents,
}

#[derive(Deserialize)]
#[serde(tag = "action", rename_all = "snake_case", deny_unknown_fields)]
enum WriteAction {
    Create { request_id: String, title: String, prompt: String },
    Move { task_id: String, from_status_key: String, to_status_key: String },
    Update { task_id: String, title: Option<String>, prompt: Option<String> },
    Assign { task_id: String, assignee: String },
    Command { task_id: String, command: TaskCommand },
    SelectWorkflow { workflow_id: String },
    SetHandoff { status_key: String, handoff: TaskPoolWorkflowStepHandoffDto },
}

#[derive(Clone, Copy, Deserialize)]
#[serde(rename_all = "snake_case")]
enum TaskCommand {
    Start,
    Retry,
    Pause,
    Resume,
    Cancel,
    Archive,
    Restore,
}

#[async_trait]
impl Tool for TaskBoardTool {
    fn name(&self) -> &str {
        match self {
            Self::Read => "read_task_board",
            Self::Write => "manage_task_board",
        }
    }

    fn description(&self) -> &str {
        match self {
            Self::Read => {
                "Read the current project's task board, tasks, workflow, available workflow presets or agent IDs. List takes optional status_key and offset, get requires task_id."
            }
            Self::Write => {
                "Manage tasks and workflow handoffs in the current project. Read the workflow first. Create adds a task to the initial step. Moving a task into a step configured for an agent queues its execution. In a scheduled run use move_workflow_step for the current task."
            }
        }
    }

    fn parameters_schema(&self) -> Value {
        let properties = match self {
            Self::Read => json!({
                "action": {"enum": ["list", "get", "workflow", "workflows", "agents"], "type": "string"},
                "task_id": {"type": "string"}, "status_key": {"type": "string"},
                "offset": {"type": "integer", "minimum": 0}
            }),
            Self::Write => json!({
                "action": {"enum": ["create", "move", "update", "assign", "command", "select_workflow", "set_handoff"], "type": "string"},
                "request_id": {"type": "string", "description": "Required for create. Reuse the same ID to retry the same creation."},
                "title": {"type": "string", "description": "Required for create. Optional for update."},
                "prompt": {"type": "string", "description": "Task instructions. Required for create. Optional for update."},
                "task_id": {"type": "string", "description": "Required for move, update, assign and command."},
                "from_status_key": {"type": "string", "description": "Current step key. Required for move."},
                "to_status_key": {"type": "string", "description": "Destination step key. Required for move."},
                "assignee": {"type": "string", "description": "Required for assign. Empty clears the manual assignee."},
                "command": {"enum": ["start", "retry", "pause", "resume", "cancel", "archive", "restore"], "type": "string"},
                "workflow_id": {"type": "string", "description": "Required for select_workflow. Use generic_task for the built-in general task workflow."},
                "status_key": {"type": "string", "description": "Step being configured by set_handoff."},
                "handoff": {"type": "object", "additionalProperties": false, "required": ["kind"], "properties": {
                    "kind": {"enum": ["keep_assignee", "member", "agent"], "type": "string"},
                    "member_id": {"type": "string", "description": "The current login ID for member handoff."},
                    "agent_id": {"type": "string", "description": "Required for agent handoff."},
                    "instructions": {"type": "string", "description": "Required for agent handoff. Describe what the agent should do before moving the step."},
                    "completion_status_key": {"type": "string"}, "return_status_key": {"type": "string"}
                }}
            }),
        };
        json!({"type": "object", "required": ["action"], "additionalProperties": false, "properties": properties})
    }

    fn is_read_only(&self) -> bool {
        matches!(self, Self::Read)
    }

    async fn execute(&self, input: Value) -> Result<ToolResult> {
        let result = self.call(input).await?;
        Ok(ToolResult { success: true, output: result.data.to_string(), error: None })
    }

    async fn call(&self, input: Value) -> Result<ToolCallResult> {
        let context =
            super::current_tool_use_context().context("task board requires a project session")?;
        if matches!(self, Self::Write) {
            ensure!(
                context.run_worktree_owner().is_none() && !context.is_delegated(),
                "scheduled or delegated agents cannot manage project tasks; use move_workflow_step for the current scheduled step"
            );
            ensure!(
                context.security().is_some_and(|security| security.can_act()),
                "task board edits require write access"
            );
        }
        let tenant = context.tenant_scope();
        let session_id = context.session().to_owned();
        let session_tenant = tenant.clone();
        let session = tokio::task::spawn_blocking(move || {
            crate::session::ui_store::load_agent_session_any_for_tenant_fallible(
                &session_tenant,
                &session_id,
            )
        })
        .await??
        .context("task board requires a saved project session")?;
        let project_id = session.project_id;
        let project = gateway_agent_scheduler::resolve_project_context(tenant, &project_id).await?;
        let data = match self {
            Self::Read => read(serde_json::from_value(input)?, project_id, project).await?,
            Self::Write => write(serde_json::from_value(input)?, project_id, project).await?,
        };
        Ok(ToolCallResult {
            data: data.clone(),
            model_result: data.clone(),
            content_blocks: vec![vw_api_tools::ToolResultContentDto::Json { value: data }],
            ..Default::default()
        })
    }
}

async fn read(
    action: ReadAction,
    project_id: String,
    project: task_scheduler::domain::AgentSchedulerContext,
) -> Result<Value> {
    const PAGE_SIZE: usize = 25;
    let gateway = scheduler();
    match action {
        ReadAction::List { status_key, offset } => {
            let offset = offset.unwrap_or(0);
            let board = gateway.task_board_status(project_id, project).await?;
            let mut tasks = board
                .tasks
                .iter()
                .chain(&board.read_model.archived_tasks)
                .filter(|task| status_key.as_ref().is_none_or(|key| key == &task.status_key))
                .skip(offset);
            let page: Vec<_> = tasks.by_ref().take(PAGE_SIZE).map(task_summary).collect();
            Ok(json!({"project_id": board.project_id, "tasks": page,
                "next_offset": tasks.next().map(|_| offset + PAGE_SIZE)}))
        }
        ReadAction::Get { task_id } => {
            let board = gateway.task_board_status(project_id, project).await?;
            let task = board
                .tasks
                .iter()
                .chain(&board.read_model.archived_tasks)
                .find(|task| task.task_id.as_ref() == task_id)
                .context("task not found")?;
            Ok(serde_json::to_value(task)?)
        }
        ReadAction::Workflow => {
            let board = gateway.task_board_workflow(project_id, project).await?;
            let saved = board.workflow.is_some();
            let workflow = board
                .workflow
                .unwrap_or_else(task_scheduler::lifecycle_bridge::builtin_task_workflow_snapshot);
            Ok(json!({"project_id": board.project_id, "saved": saved, "workflow": workflow}))
        }
        ReadAction::Workflows => {
            let database = agent_database::GlobalDatabase::for_home(&crate::global::paths().home)?;
            let tenant = project.scope().project_scope().tenant_scope().clone();
            let workflows = task_lifecycle::store::list_workflows(database, tenant).await?;
            Ok(json!({"workflows": workflows.iter().map(|workflow| json!({
                "id": workflow.id, "label": workflow.label, "built_in": workflow.built_in
            })).collect::<Vec<_>>() }))
        }
        ReadAction::Agents => {
            let agents = crate::agent::list().await;
            Ok(
                json!({"agents": agents.iter().filter(|agent| !agent.definition.hidden).map(|agent| json!({
                "id": agent.key, "runtime": agent.definition.runtime
            })).collect::<Vec<_>>() }),
            )
        }
    }
}

fn task_summary(task: &AgentSchedulerTaskBoardTaskDto) -> Value {
    json!({"task_id": task.task_id, "title": task.read_model.title, "status_key": task.status_key,
        "runtime_status": task.status, "agent": task.agent, "assignee": task.read_model.assignee,
        "run_id": task.run_id, "archived": task.read_model.archived})
}

async fn write(
    action: WriteAction,
    project_id: String,
    project: task_scheduler::domain::AgentSchedulerContext,
) -> Result<Value> {
    let gateway = scheduler();
    let (task_id, command, payload) = match action {
        WriteAction::Create { request_id, title, prompt } => {
            ensure!(
                !title.trim().is_empty() && !prompt.trim().is_empty(),
                "task title and prompt are required"
            );
            let task = gateway
                .create_task_scoped(
                    project,
                    AgentSchedulerCreateTaskRequest {
                        spec_uri: format!("task-board/{request_id}/spec.md"),
                        meta_uri: format!("task-board/{request_id}/meta.json"),
                        task_id: request_id,
                        generate_task_id: true,
                        title,
                        kind: AgentTaskKindDto::Finite,
                        status: None,
                        assigned_to: None,
                        team_id: None,
                        room_id: None,
                        project_room_id: None,
                        delegated_to_team: None,
                        schedule: None,
                        timezone: None,
                        next_scheduled_at: None,
                        last_executed_at: None,
                        metadata: json!({"prompt": prompt}),
                        created_at_ms: TimestampMs(chrono::Utc::now().timestamp_millis()),
                    },
                )
                .await?;
            return Ok(json!({"task_id": task.task_id, "title": task.task.title,
                "status_key": task.task.metadata.get("task_board.status_key"), "runtime_status": task.task.status}));
        }
        WriteAction::Move { task_id, from_status_key, to_status_key } => {
            ensure!(!from_status_key.trim().is_empty(), "from_status_key is required");
            (
                task_id,
                Command::Move,
                AgentSchedulerCommandPayloadDto {
                    move_task: Some(AgentSchedulerMoveTaskPayloadDto {
                        from_status_key: Some(from_status_key),
                        to_status_key,
                        to_status: None,
                        order_no: None,
                    }),
                    ..Default::default()
                },
            )
        }
        WriteAction::Update { task_id, title, prompt } => {
            ensure!(title.is_some() || prompt.is_some(), "provide a title or prompt to update");
            (
                task_id,
                Command::UpdateMetadata,
                AgentSchedulerCommandPayloadDto {
                    metadata_update: Some(AgentSchedulerTaskMetadataPatchDto {
                        title,
                        prompt,
                        ..Default::default()
                    }),
                    ..Default::default()
                },
            )
        }
        WriteAction::Assign { task_id, assignee } => (
            task_id,
            Command::SetAssignee,
            AgentSchedulerCommandPayloadDto { assignee: Some(assignee), ..Default::default() },
        ),
        WriteAction::Command { task_id, command } => {
            let command = match command {
                TaskCommand::Start => Command::Start,
                TaskCommand::Retry => Command::Retry,
                TaskCommand::Pause => Command::Pause,
                TaskCommand::Resume => Command::Resume,
                TaskCommand::Cancel => Command::Cancel,
                TaskCommand::Archive => Command::Archive,
                TaskCommand::Restore => Command::Restore,
            };
            (task_id, command, Default::default())
        }
        WriteAction::SelectWorkflow { workflow_id } => {
            let board = gateway.task_board_workflow(project_id.clone(), project.clone()).await?;
            if board.workflow.as_ref().is_some_and(|workflow| workflow.id == workflow_id) {
                return Ok(serde_json::to_value(board)?);
            }
            let request = AgentSchedulerSelectWorkflowRequest {
                workflow_id,
                expected_workflow: board.workflow,
            };
            return Ok(serde_json::to_value(
                gateway.select_task_board_workflow(project_id, project, request).await?,
            )?);
        }
        WriteAction::SetHandoff { status_key, handoff } => {
            let board = gateway.task_board_workflow(project_id.clone(), project.clone()).await?;
            let request = AgentSchedulerUpdateWorkflowHandoffRequest {
                status_key,
                handoff,
                expected_workflow: board.workflow,
            };
            return Ok(serde_json::to_value(
                gateway.update_task_board_workflow_handoff(project_id, project, request).await?,
            )?);
        }
    };
    let result = gateway
        .command(
            project_id,
            project,
            AgentSchedulerCommandRequest {
                task_id: task_id.into(),
                command,
                payload,
                max_concurrent: None,
                reason: None,
            },
        )
        .await?;
    ensure!(result.accepted, "task board command was rejected");
    Ok(json!({"task": result.task.as_ref().map(task_summary)}))
}

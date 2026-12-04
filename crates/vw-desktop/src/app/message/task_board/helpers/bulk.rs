//! 提供任务看板消息处理过程中复用的局部辅助逻辑。
//!
//! 注释说明当前文件的职责边界，帮助调用方理解数据流与错误传播，
//! 不改变任何运行时行为。

use super::*;
use desktop_task_board::bulk::ListBulkResult;
use desktop_task_model::TaskVersionField;
use vw_api_agent_scheduler::{
    AgentSchedulerBulkCommandRequest, AgentSchedulerBulkCommandResponse, AgentSchedulerCommandRequest,
};

async fn submit_agent_scheduler_bulk_command(
    project_path: &str,
    commands: Vec<AgentSchedulerCommandRequest>,
    action_label: &str,
) -> Result<(), String> {
    if commands.is_empty() {
        return Ok(());
    }
    let response = send_bulk_command(project_path, commands, true).await?;
    if response.rejected == 0 {
        return Ok(());
    }
    Err(format!(
        "{action_label}失败：gateway 拒绝 {} 个命令，已接受 {} 个命令",
        response.rejected, response.accepted
    ))
}

async fn send_bulk_command(
    project_path: &str,
    commands: Vec<AgentSchedulerCommandRequest>,
    stop_on_error: bool,
) -> Result<AgentSchedulerBulkCommandResponse, String> {
    let scope = resolve_task_board_scheduler_scope(project_path).await?;
    let client = crate::app::config::gateway_client()?;
    gateway_scheduler::GatewaySchedulerClient::new(client.transport().clone())
        .agent_scheduler_bulk_command(
            &scope,
            &AgentSchedulerBulkCommandRequest {
                commands,
                stop_on_error,
            },
        )
        .await
}

pub(crate) async fn apply_list_bulk_via_gateway(
    project_path: &str,
    commands: Vec<AgentSchedulerCommandRequest>,
    single: bool,
) -> Result<ListBulkResult, String> {
    if single && let [command] = commands.as_slice() {
        let scope = resolve_task_board_scheduler_scope(project_path).await?;
        let client = crate::app::config::gateway_client()?;
        let response = client.agent_scheduler_command(&scope, command).await?;
        return Ok(ListBulkResult {
            succeeded: response
                .accepted
                .then(|| command.task_id.as_ref().to_owned())
                .into_iter()
                .collect(),
            failed: usize::from(!response.accepted),
            updated_task: response.task.filter(|_| response.accepted).map(Box::new),
        });
    }
    let ids: Vec<_> = commands
        .iter()
        .map(|command| command.task_id.as_ref().to_owned())
        .collect();
    let submitted = ids.len();
    let response = send_bulk_command(project_path, commands, false).await?;
    let succeeded: Vec<_> = ids
        .into_iter()
        .zip(response.results)
        .filter_map(|(id, result)| result.accepted.then_some(id))
        .collect();
    Ok(ListBulkResult {
        failed: submitted - succeeded.len(),
        succeeded,
        updated_task: None,
    })
}

pub(crate) async fn persist_bulk_catalog_via_gateway(
    project_path: &str,
    ids: &[String],
    field: desktop_task_board::bulk::CatalogField,
    id: String,
    selected: bool,
) -> Result<(), String> {
    use desktop_task_board::bulk::CatalogField;
    use vw_api_agent_scheduler::AgentSchedulerTaskMetadataPatchDto;

    let mut patch = AgentSchedulerTaskMetadataPatchDto::default();
    let action = match field {
        CatalogField::TaskType => return Err("任务类型需要单选值".into()),
        CatalogField::Labels => {
            patch.label_changes.insert(id, selected);
            "更新任务标签"
        }
        CatalogField::Versions(field) => {
            let selection = vw_api_agent_scheduler::AgentSchedulerTaskReleaseSelection::Set {
                release_id: id, selected,
            };
            set_version_selection(&mut patch, field, selection)
        }
        CatalogField::Modules => {
            patch.module_changes.insert(id, selected);
            "更新任务模块"
        }
    };
    persist_bulk_metadata_patch_via_gateway(project_path, ids, patch, action).await
}

pub(crate) async fn persist_bulk_task_type_via_gateway(
    project_path: &str,
    ids: &[String],
    task_type: desktop_task_model::TaskType,
) -> Result<(), String> {
    let patch = vw_api_agent_scheduler::AgentSchedulerTaskMetadataPatchDto {
        task_type: Some(task_type),
        ..Default::default()
    };
    persist_bulk_metadata_patch_via_gateway(project_path, ids, patch, "更新任务类型").await
}

async fn persist_bulk_metadata_patch_via_gateway(
    project_path: &str,
    ids: &[String],
    patch: vw_api_agent_scheduler::AgentSchedulerTaskMetadataPatchDto,
    action: &str,
) -> Result<(), String> {
    use vw_api_agent_scheduler::{AgentSchedulerCommandKindDto, AgentSchedulerCommandPayloadDto};

    let commands = ids.iter().map(|task_id| {
        desktop_task_board::bulk::agent_scheduler_command_request(
            task_id,
            AgentSchedulerCommandKindDto::UpdateMetadata,
            Some(action.to_owned()),
            AgentSchedulerCommandPayloadDto {
                metadata_update: Some(patch.clone()),
                ..Default::default()
            },
        )
    }).collect();
    submit_agent_scheduler_bulk_command(project_path, commands, action).await
}

pub(crate) async fn persist_updated_tasks_via_gateway(
    project_path: &str,
    tasks: &[Task],
    action_label: &str,
    workflow_id: &str,
) -> Result<(), String> {
    let commands =
        desktop_task_board::bulk::persist_updated_tasks_commands(tasks, action_label, workflow_id);
    submit_agent_scheduler_bulk_command(project_path, commands, action_label).await
}

pub(crate) async fn persist_task_labels_via_gateway(
    project_path: &str,
    task_id: &str,
    label_ids: Vec<String>,
) -> Result<Vec<String>, String> {
    use vw_api_agent_scheduler::{
        AgentSchedulerTaskMetadataPatchDto, AgentSchedulerTaskMetadataUpdateRequest,
    };

    let scope = resolve_task_board_scheduler_scope(project_path).await?;
    let client = crate::app::config::gateway_client()?;
    let response = client.agent_scheduler_update_task_metadata(
        &scope,
        task_id,
        &AgentSchedulerTaskMetadataUpdateRequest {
            patch: AgentSchedulerTaskMetadataPatchDto {
                label_ids: Some(label_ids),
                ..Default::default()
            },
            reason: Some("更新任务标签".into()),
        },
    ).await?;
    Ok(response.task.read_model.label_ids)
}

fn set_version_selection(
    patch: &mut vw_api_agent_scheduler::AgentSchedulerTaskMetadataPatchDto,
    field: TaskVersionField,
    selection: vw_api_agent_scheduler::AgentSchedulerTaskReleaseSelection,
) -> &'static str {
    match field {
        TaskVersionField::Affected => {
            patch.affected_version_selection = Some(selection);
            "更新任务影响版本"
        }
        TaskVersionField::Release => {
            patch.release_selection = Some(selection);
            "更新任务发布版本"
        }
    }
}

pub(crate) async fn persist_task_releases_via_gateway(
    project_path: &str,
    task_id: &str,
    field: TaskVersionField,
    selection: vw_api_agent_scheduler::AgentSchedulerTaskReleaseSelection,
) -> Result<Vec<String>, String> {
    use vw_api_agent_scheduler::{
        AgentSchedulerTaskMetadataPatchDto, AgentSchedulerTaskMetadataUpdateRequest,
    };

    let scope = resolve_task_board_scheduler_scope(project_path).await?;
    let client = crate::app::config::gateway_client()?;
    let mut patch = AgentSchedulerTaskMetadataPatchDto::default();
    let action = set_version_selection(&mut patch, field, selection);
    let response = client.agent_scheduler_update_task_metadata(
        &scope,
        task_id,
        &AgentSchedulerTaskMetadataUpdateRequest { patch, reason: Some(action.into()) },
    ).await?;
    let model = response.task.read_model;
    Ok(match field {
        TaskVersionField::Affected => model.affected_version_ids,
        TaskVersionField::Release => model.release_ids,
    })
}

pub(crate) async fn persist_task_modules_via_gateway(
    project_path: &str,
    task_id: &str,
    patch: vw_api_agent_scheduler::AgentSchedulerTaskMetadataPatchDto,
) -> Result<Vec<String>, String> {
    use vw_api_agent_scheduler::AgentSchedulerTaskMetadataUpdateRequest;

    let scope = resolve_task_board_scheduler_scope(project_path).await?;
    let client = crate::app::config::gateway_client()?;
    let response = client.agent_scheduler_update_task_metadata(
        &scope,
        task_id,
        &AgentSchedulerTaskMetadataUpdateRequest {
            patch,
            reason: Some("更新任务模块".into()),
        },
    ).await?;
    Ok(response.task.read_model.module_ids)
}

pub(crate) async fn persist_task_property_via_gateway(
    project_path: &str,
    task_id: &str,
    field_id: &str,
    value: Option<vw_api_agent_scheduler::AgentSchedulerTaskPropertyValue>,
) -> Result<Option<vw_api_agent_scheduler::AgentSchedulerTaskPropertyValue>, String> {
    use vw_api_agent_scheduler::{
        AgentSchedulerTaskMetadataPatchDto, AgentSchedulerTaskMetadataUpdateRequest,
    };

    let scope = resolve_task_board_scheduler_scope(project_path).await?;
    let client = crate::app::config::gateway_client()?;
    let mut response = client.agent_scheduler_update_task_metadata(
        &scope,
        task_id,
        &AgentSchedulerTaskMetadataUpdateRequest {
            patch: AgentSchedulerTaskMetadataPatchDto {
                property_changes: [(field_id.to_owned(), value)].into(),
                ..Default::default()
            },
            reason: Some("更新任务属性".into()),
        },
    ).await?;
    Ok(response.task.read_model.properties.remove(field_id))
}

pub(crate) async fn delete_tasks_via_gateway(
    project_path: &str,
    task_ids: &[String],
) -> Result<(), String> {
    let commands = desktop_task_board::bulk::delete_tasks_commands(task_ids);
    submit_agent_scheduler_bulk_command(project_path, commands, "删除任务").await
}

pub(crate) async fn persist_task_flag_via_gateway(
    project_path: &str,
    ids: &[String],
    value: desktop_task_board::work_views::TaskFlagValue,
) -> Result<(), String> {
    let (command, payload, action) = task_flag_command(value);
    let commands = ids.iter().map(|id| desktop_task_board::bulk::agent_scheduler_command_request(
        id, command, Some(action.to_owned()), payload.clone(),
    )).collect();
    submit_agent_scheduler_bulk_command(project_path, commands, action).await
}

pub(crate) async fn persist_detail_task_flag_via_gateway(
    project_path: &str,
    task_id: &str,
    value: desktop_task_board::work_views::TaskFlagValue,
) -> Result<Box<vw_api_agent_scheduler::AgentSchedulerTaskBoardTaskDto>, String> {
    use desktop_task_board::work_views::TaskFlagValue;

    let (kind, payload, action) = task_flag_command(value);
    let command = desktop_task_board::bulk::agent_scheduler_command_request(
        task_id,
        kind,
        Some(action.to_owned()),
        payload,
    );
    let scope = resolve_task_board_scheduler_scope(project_path).await?;
    let client = crate::app::config::gateway_client()?;
    let response = client.agent_scheduler_command(&scope, &command).await?;
    let snapshot = response
        .task
        .filter(|task| response.accepted && task.task_id.as_ref() == task_id)
        .ok_or_else(|| format!("{action}失败：网关未返回更新后的任务"))?;
    if let TaskFlagValue::Archive(archived) = value
        && snapshot.read_model.archived != archived
    {
        return Err(format!("{action}失败：网关返回的归档状态未更新"));
    }
    Ok(Box::new(snapshot))
}

pub(crate) fn task_flag_command(
    value: desktop_task_board::work_views::TaskFlagValue,
) -> (
    vw_api_agent_scheduler::AgentSchedulerCommandKindDto,
    vw_api_agent_scheduler::AgentSchedulerCommandPayloadDto,
    &'static str,
) {
    use desktop_task_board::work_views::TaskFlagValue;
    use vw_api_agent_scheduler::{
        AgentSchedulerCommandKindDto as Command, AgentSchedulerCommandPayloadDto,
        AgentSchedulerTaskMetadataPatchDto,
    };

    match value {
        TaskFlagValue::Resolution(resolution) => (
            Command::UpdateMetadata,
            AgentSchedulerCommandPayloadDto {
                metadata_update: Some(AgentSchedulerTaskMetadataPatchDto {
                    resolution: Some(resolution),
                    ..Default::default()
                }),
                ..Default::default()
            },
            value.label(),
        ),
        TaskFlagValue::Archive(true) => (Command::Archive, Default::default(), "归档任务"),
        TaskFlagValue::Archive(false) => (
            Command::Restore,
            AgentSchedulerCommandPayloadDto { restore_archive_only: true, ..Default::default() },
            "恢复任务",
        ),
    }
}

pub(crate) async fn send_archive_commands_via_gateway(
    project_path: &str,
    task_ids: &[String],
) -> Result<(), String> {
    let commands = desktop_task_board::bulk::archive_tasks_commands(task_ids);
    submit_agent_scheduler_bulk_command(project_path, commands, "归档任务").await
}

pub(crate) async fn move_task_status_via_gateway(
    project_path: &str,
    task_id: &str,
    target_status: TaskStatus,
    workflow_id: &str,
    order_no: Option<i64>,
) -> Result<(), String> {
    let command = desktop_task_board::bulk::move_task_status_command(
        task_id,
        target_status,
        workflow_id,
        order_no,
    );
    let scope = resolve_task_board_scheduler_scope(project_path).await?;
    let client = crate::app::config::gateway_client()?;
    let response = client.agent_scheduler_command(&scope, &command).await?;
    if response.accepted {
        Ok(())
    } else {
        Err("gateway rejected the task status change".into())
    }
}

pub(crate) async fn move_tasks_to_status_via_gateway(
    project_path: &str,
    task_ids: &[String],
    target_status: TaskStatus,
    workflow_id: &str,
) -> Result<(), String> {
    let commands = desktop_task_board::bulk::move_tasks_to_status_commands(
        task_ids,
        target_status,
        workflow_id,
    );
    submit_agent_scheduler_bulk_command(project_path, commands, "批量移动任务").await
}

pub(crate) fn bulk_state(
    app: &mut crate::app::App,
) -> desktop_task_board::update::bulk::BulkState<'_> {
    desktop_task_board::update::bulk::BulkState {
        task_board_bulk_active_status: &mut app.task_board.task_board_bulk_active_status,
        task_board_bulk_acp_agent: &mut app.task_board.task_board_bulk_acp_agent,
        task_board_bulk_agent: &mut app.task_board.task_board_bulk_agent,
        task_board_bulk_model_input: &mut app.task_board.task_board_bulk_model_input,
        task_board_bulk_priority_input: &mut app.task_board.task_board_bulk_priority_input,
        task_board_bulk_reasoning_effort: &mut app.task_board.task_board_bulk_reasoning_effort,
        task_board_context_menu: &mut app.task_board.task_board_context_menu,
        task_board_draft: &mut app.task_board.task_board_draft,
        task_board_editing_task_id: &mut app.task_board.task_board_editing_task_id,
        task_board_last_acp_agent: &mut app.task_board.task_board_last_acp_agent,
        task_board_last_model: &mut app.task_board.task_board_last_model,
        task_board_manual_merge_queue: &mut app.task_board.task_board_manual_merge_queue,
        task_board_selected_tasks: &mut app.task_board.task_board_selected_tasks,
        task_board_tasks: &mut app.task_board.task_board_tasks,
    }
}

pub(crate) fn start_manual_merge_queue_task(
    app: &mut crate::app::App,
) -> iced::Task<crate::app::Message> {
    let effect = desktop_task_board::bulk::prepare_manual_merge(
        &mut app.task_board.task_board_tasks,
        &app.task_board.task_board_executor.running_tasks,
        &mut app.task_board.task_board_manual_merge_queue,
        app.navigation_tabs.project_path.is_some(),
    );
    let task = match effect {
        desktop_task_board::bulk::ManualMergeEffect::None => return iced::Task::none(),
        desktop_task_board::bulk::ManualMergeEffect::MissingProject => {
            app.push_localized_notification("缺少项目路径，无法执行批量合并", vec![]);
            return iced::Task::none();
        }
        desktop_task_board::bulk::ManualMergeEffect::Dispatch(task) => task,
    };
    let Some(project_path) = app.navigation_tabs.project_path.clone() else {
        return iced::Task::none();
    };
    let task_id = task.id.clone();
    sync_viewing_logs(app, &task_id);
    iced::Task::batch(vec![
        send_agent_scheduler_command(
            project_path.clone(),
            task,
            app.task_board.task_board_settings.workflow_id.clone(),
            vw_api_agent_scheduler::AgentSchedulerCommandKindDto::Merge,
            None,
            None,
        ),
        schedule_agent_scheduler_command_in_flight_status_sync(project_path, task_id),
    ])
}
#[cfg(test)]
#[path = "bulk_tests.rs"]
mod bulk_tests;

//! 实现 PostgreSQL 任务与看板状态的创建、筛选和并发安全更新。
//! 状态和元数据更新锁定目标行，并要求恰好一行受影响以暴露并发删除。

use ::postgres::types::ToSql;
use ::postgres::{GenericClient, Row};
use anyhow::{Context, Result, bail};
use serde_json::Value;
use vw_api_agent_scheduler::{
    AgentSchedulerScope, AgentSchedulerTaskBoardCreateDetailsDto, AgentSchedulerTaskPropertyChanges,
    AgentSchedulerWorkLogEntry,
};
use vw_api_transport::common::TimestampMs;
use vw_api_task::TaskPoolWorkflowSnapshotDto;

use super::PostgresAgentSchedulerStore;
use crate::domain::{AgentSchedulerContext, AssigneeId, TaskId, TeamId};
use crate::lifecycle_bridge::normalize_workflow_transitions;
use crate::state_machine::{AgentTaskKind, AgentTaskStatus, ensure_transition};
use crate::store::AgentSchedulerStorageContext;
use crate::store::logs::{
    TaskFieldChangesLog, copied_task_log, subtask_relation_logs, subtask_update_logs,
    task_field_changes_log, title_change_log,
};
use crate::store::tasks::copy::{
    COPY_ATTACHMENTS, collect_copy_sources, copied_task_ids, copy_event,
    load_copied_tasks, prepare_copies,
};
use crate::store::tasks::create_details::{prepare_creation, prepare_relations};
use crate::store::tasks::create_tree::{TaskTreeCreateNode, TaskTreeReceiptKey, persist_tree, task_created_event};
use crate::store::tasks::{
    AgentTaskBoardEdit, AgentTaskBoardPropertyUpdate, AgentTaskBoardUpdate, AgentTaskFilter,
    NewAgentTask, StoredAgentTask, TASK_PROPERTIES_META_KEY, WorkflowChange,
    apply_task_property_changes, bool_metadata_field, ensure_non_empty, parse_dag_value,
    parse_directory, parse_saved_workflow, preserve_task_board_fields, serialize_dag,
    assign_task_number, task_board_sort_key, task_creation_key, task_kind_key, workflow_changed,
    workflow_task_updates,
};
use crate::task_board::detail::parent_task_id;


const TASK_COLUMNS: &str = "id, kind, status, title, spec_uri, meta_uri, assigned_to, team_id, \
room_id, project_room_id, delegated_to_team, schedule, timezone, next_scheduled_at, \
last_executed_at, dag_json, metadata_json, created_at_ms, updated_at_ms";
const TASK_BOARD_WORKFLOW_META_KEY: &str = "task_board.workflow";

impl PostgresAgentSchedulerStore {
    pub(in crate::store) fn create_task(
        &self,
        context: &(impl AgentSchedulerStorageContext + ?Sized),
        mut task: NewAgentTask,
        details: Option<AgentSchedulerTaskBoardCreateDetailsDto>,
        generate_task_id: bool,
    ) -> Result<(StoredAgentTask, bool)> {
        agent_database::run_sync_database(|| {
            let scope = context.storage_scope()?;
            let project = scope.project_scope();
            let mut connection = self.database.connect_postgres()?;
            let mut transaction =
                connection.transaction().context("begin PostgreSQL agent task create")?;
            super::lock_project_for_task_update(&mut transaction, &scope)?;
            if let Some(key) = task_creation_key(&task.id, generate_task_id) {
                if let Some(id) = load_meta(&mut transaction, &scope, &key)? {
                    let stored = load_task_with_client(&mut transaction, &scope, &TaskId::new(id)?)?
                        .context("numbered task from this creation request no longer exists")?;
                    return Ok((stored, false));
                }
                let id = next_task_number(&mut transaction, project)?;
                upsert_meta(&mut transaction, &scope, &key, id.as_str())?;
                assign_task_number(&mut task, id);
            } else if let Some(stored) = load_task_with_client(&mut transaction, &scope, &task.id)? {
                return Ok((stored, false));
            }
            let stored = insert_new_task(&mut transaction, &scope, task, details)?;
            transaction.commit().context("commit PostgreSQL agent task create")?;
            Ok((stored, true))
        })
    }

    pub(in crate::store) fn replay_task_tree(
        &self,
        scope: &AgentSchedulerScope,
        receipt: &TaskTreeReceiptKey,
    ) -> Result<Option<Vec<StoredAgentTask>>> {
        agent_database::run_sync_database(|| {
            let mut connection = self.database.connect_postgres()?;
            let receipt_value = load_meta(&mut *connection, scope, &receipt.key)?;
            receipt.replay(receipt_value, |id| load_task_with_client(&mut *connection, scope, id))
        })
    }

    pub(in crate::store) fn create_task_tree(
        &self,
        scope: &AgentSchedulerScope,
        receipt: &TaskTreeReceiptKey,
        nodes: Vec<TaskTreeCreateNode>,
    ) -> Result<(Vec<StoredAgentTask>, bool)> {
        agent_database::run_sync_database(|| {
            let mut connection = self.database.connect_postgres()?;
            let mut tx = connection.transaction()?;
            super::lock_project_for_task_update(&mut tx, scope)?;
            let receipt_value = load_meta(&mut tx, scope, &receipt.key)?;
            if let Some(tasks) = receipt.replay(receipt_value, |id| load_task_with_client(&mut tx, scope, id))? {
                return Ok((tasks, false));
            }
            let tasks = persist_tree(nodes, |mut task, details| {
                assign_task_number(&mut task, next_task_number(&mut tx, scope.project_scope())?);
                let stored = insert_new_task(&mut tx, scope, task, Some(details))?;
                super::events::insert_event_with_client(&mut tx, scope, task_created_event(&stored))?;
                Ok(stored)
            })?;
            upsert_meta(&mut tx, scope, &receipt.key, &receipt.encode(&tasks)?)?;
            tx.commit()?;
            Ok((tasks, true))
        })
    }

    pub(in crate::store) fn load_task_for_creation(
        &self,
        context: &(impl AgentSchedulerStorageContext + ?Sized),
        key: &str,
    ) -> Result<Option<StoredAgentTask>> {
        agent_database::run_sync_database(|| {
            let scope = context.storage_scope()?;
            let mut connection = self.database.connect_postgres()?;
            let Some(id) = load_meta(&mut *connection, &scope, key)? else {
                return Ok(None);
            };
            load_task_with_client(&mut *connection, &scope, &TaskId::new(id)?)
        })
    }

    pub(in crate::store) fn copy_task_tree(
        &self,
        scope: &AgentSchedulerScope,
        task_id: &TaskId,
        key: &str,
        workflow: &TaskPoolWorkflowSnapshotDto,
        now: TimestampMs,
    ) -> Result<Option<(Vec<StoredAgentTask>, bool)>> {
        use super::events::insert_event_with_client;
        use crate::task_board::detail::link_task_copy;

        agent_database::run_sync_database(|| {
            let project = scope.project_scope();
            let mut connection = self.database.connect_postgres()?;
            let mut tx = connection.transaction()?;
            super::lock_project_for_task_update(&mut tx, scope)?;
            if let Some(ids) = load_meta(&mut tx, scope, key)? {
                let tasks = load_copied_tasks(&ids, |id| load_task_with_client(&mut tx, scope, id))?;
                return Ok(Some((tasks, false)));
            }
            let Some(mut original) = load_task_for_update(&mut tx, scope, task_id)? else {
                return Ok(None);
            };
            let sources = collect_copy_sources(&original, |parent| {
                let rows = tx.query(
                    &format!(
                        "SELECT {TASK_COLUMNS} FROM scheduler_tasks
                         WHERE platform_id = $1 AND company_id = $2 AND project_id = $3
                           AND metadata_json::jsonb ->> 'task_board.parent_task_id' = $4
                           AND metadata_json::jsonb -> 'task_board.deleted' IS DISTINCT FROM 'true'::jsonb
                         ORDER BY id"
                    ),
                    &[
                        &project.platform_id().as_ref(),
                        &project.company_id().as_ref(),
                        &project.project_id().as_ref(),
                        &parent.as_str(),
                    ],
                )?;
                rows.iter().map(map_task_row).collect()
            })?;
            let copies = prepare_copies(sources, scope, workflow, now, || next_task_number(&mut tx, project))?;
            let mut stored = Vec::with_capacity(copies.len());
            for (source, copy) in copies {
                insert_task_with_client(&mut tx, scope, &copy)?;
                tx.execute(COPY_ATTACHMENTS, &[
                    &copy.id.as_str(), &now.0, &project.platform_id().as_ref(),
                    &project.company_id().as_ref(), &project.project_id().as_ref(), &source.as_str(),
                ])?;
                insert_event_with_client(&mut tx, scope, copy_event(&copy))?;
                stored.push(load_task_with_client(&mut tx, scope, &copy.id)?.context("copied task disappeared")?);
            }
            link_task_copy(&mut original, &stored[0])
                .map_err(crate::store::tasks::create_details::invalid)?;
            write_related_task_metadata(&mut tx, scope, &original)?;
            let (log, activity) = copied_task_log(scope, &original, &stored[0]);
            super::logs::insert_task_log_with_client(&mut tx, scope, &log, None, Some(&activity))?;
            upsert_meta(&mut tx, scope, key, &copied_task_ids(&stored)?)?;
            tx.commit()?;
            Ok(Some((stored, true)))
        })
    }

    pub(in crate::store) fn load_task(
        &self,
        context: &(impl AgentSchedulerStorageContext + ?Sized),
        task_id: &TaskId,
    ) -> Result<Option<StoredAgentTask>> {
        agent_database::run_sync_database(|| {
            let scope = context.storage_scope()?;
            load_task_with_client(&mut *self.database.connect_postgres()?, &scope, task_id)
        })
    }

    pub(in crate::store) fn list_child_task_ids(
        &self,
        context: &(impl AgentSchedulerStorageContext + ?Sized),
        task_id: &TaskId,
    ) -> Result<Vec<String>> {
        agent_database::run_sync_database(|| {
            let scope = context.storage_scope()?;
            let project = scope.project_scope();
            self.database.connect_postgres()?.query(
                "SELECT id FROM scheduler_tasks
                 WHERE platform_id = $1 AND company_id = $2 AND project_id = $3
                   AND status NOT IN ('cancelled', 'archived')
                   AND metadata_json::jsonb ->> 'task_board.parent_task_id' = $4
                   AND metadata_json::jsonb -> 'task_board.archived' IS DISTINCT FROM 'true'::jsonb
                   AND metadata_json::jsonb -> 'task_board.deleted' IS DISTINCT FROM 'true'::jsonb
                 ORDER BY id",
                &[
                    &project.platform_id().as_ref(),
                    &project.company_id().as_ref(),
                    &project.project_id().as_ref(),
                    &task_id.as_str(),
                ],
            )?.into_iter().map(|row| Ok(row.try_get(0)?)).collect()
        })
    }

    pub(in crate::store) fn unfinished_subtask_phases(
        &self,
        context: &(impl AgentSchedulerStorageContext + ?Sized),
    ) -> Result<crate::store::phases::UnfinishedPhases> {
        agent_database::run_sync_database(|| {
            let scope = context.storage_scope()?;
            crate::store::phases::postgres_unfinished_phases(
                &mut *self.database.connect_postgres()?, &scope, None,
            )
        })
    }

    pub(in crate::store) fn list_active_tasks(
        &self,
        context: &(impl AgentSchedulerStorageContext + ?Sized),
        filter: AgentTaskFilter,
    ) -> Result<Vec<StoredAgentTask>> {
        self.list_tasks_matching(
            context,
            filter,
            " AND status NOT IN ('completed', 'cancelled', 'archived')",
            "status, id",
        )
    }

    pub(in crate::store) fn list_tasks(
        &self,
        context: &(impl AgentSchedulerStorageContext + ?Sized),
        filter: AgentTaskFilter,
    ) -> Result<Vec<StoredAgentTask>> {
        self.list_tasks_matching(context, filter, "", "id")
    }

    pub(in crate::store) fn list_task_board_tasks(
        &self,
        context: &(impl AgentSchedulerStorageContext + ?Sized),
        filter: AgentTaskFilter,
    ) -> Result<Vec<StoredAgentTask>> {
        let mut tasks = self.list_tasks_matching(
            context,
            filter,
            " AND (status != 'cancelled'
                   OR (status = 'cancelled'
                       AND metadata_json::jsonb ->> 'task_board.status_category' = 'closed')
                   OR metadata_json::jsonb -> 'task_board.archived' = 'true'::jsonb)",
            "status, id",
        )?;
        tasks.retain(|task| !bool_metadata_field(&task.metadata, "task_board.deleted"));
        tasks.sort_by_key(task_board_sort_key);
        Ok(tasks)
    }

    pub(in crate::store) fn list_work_logs(
        &self,
        context: &AgentSchedulerContext,
        start: TimestampMs,
        end: TimestampMs,
        include_ai: bool,
    ) -> Result<Vec<AgentSchedulerWorkLogEntry>> {
        agent_database::run_sync_database(|| {
            let project = context.scope().project_scope();
            let rows = self.database.connect_postgres()?.query(
                "SELECT task.id, task.title,
                        task.status = 'archived'
                            OR task.metadata_json::jsonb -> 'task_board.archived' IS NOT DISTINCT FROM 'true'::jsonb,
                        log.value::text
                 FROM scheduler_tasks AS task
                 CROSS JOIN LATERAL (
                     SELECT task.metadata_json::jsonb -> 'task_board.collaboration'
                         -> 'time_tracking' -> 'work_logs' AS logs
                 ) AS tracking
                 CROSS JOIN LATERAL jsonb_array_elements(
                     CASE WHEN jsonb_typeof(tracking.logs) = 'array' THEN tracking.logs ELSE '[]'::jsonb END
                 ) AS log
                 CROSS JOIN LATERAL (
                     SELECT CASE WHEN jsonb_typeof(log.value -> 'started_at_ms') = 'number'
                         THEN (log.value ->> 'started_at_ms')::numeric END AS started_at_ms
                 ) AS work_time
                 WHERE task.platform_id = $1 AND task.company_id = $2 AND task.project_id = $3
                   AND task.metadata_json::jsonb -> 'task_board.deleted' IS DISTINCT FROM 'true'::jsonb
                   AND ((log.value ->> 'author' = $4 AND log.value ->> 'agent_run_id' IS NULL)
                        OR ($7 AND log.value ->> 'agent_run_id' IS NOT NULL))
                   AND work_time.started_at_ms >= $5::bigint
                   AND work_time.started_at_ms < $6::bigint",
                &[
                    &project.platform_id().as_ref(),
                    &project.company_id().as_ref(),
                    &project.project_id().as_ref(),
                    &project.user_id().as_ref(),
                    &start.0,
                    &end.0,
                    &include_ai,
                ],
            )?;
            rows.into_iter()
                .map(|row| {
                    let payload: String = row.try_get(3)?;
                    Ok(AgentSchedulerWorkLogEntry {
                        task_id: row.try_get(0)?,
                        task_title: row.try_get(1)?,
                        archived: row.try_get(2)?,
                        log: serde_json::from_str(&payload).context("decode task work log")?,
                    })
                })
                .collect()
        })
    }

    pub(in crate::store) fn edit_task_board_task(
        &self,
        context: &(impl AgentSchedulerStorageContext + ?Sized),
        task_id: &TaskId,
        property_update: AgentTaskBoardPropertyUpdate,
        lookup_scope: Option<AgentSchedulerScope>,
        edit: impl FnOnce(
            &StoredAgentTask,
            &mut dyn FnMut(&TaskId) -> Result<Option<StoredAgentTask>>,
        ) -> Result<(AgentTaskBoardUpdate, Option<TaskFieldChangesLog>)>
        + Send,
    ) -> Result<Option<AgentTaskBoardEdit>> {
        agent_database::run_sync_database(|| {
            let scope = context.storage_scope()?;
            let project = scope.project_scope();
            let mut connection = self.database.connect_postgres()?;
            let mut transaction =
                connection.transaction().context("begin PostgreSQL task board update")?;
            super::lock_project_for_task_update(&mut transaction, &scope)?;
            let Some(current) = load_task_for_update(&mut transaction, &scope, task_id)? else {
                return Ok(None);
            };
            let lookup_scope = lookup_scope.as_ref().unwrap_or(&scope);
            let (mut update, activity) = edit(&current, &mut |id| {
                load_task_with_client(&mut transaction, lookup_scope, id)
            })?;
            if !property_update.is_empty() {
                let properties = parse_directory(load_meta(&mut transaction, &scope, TASK_PROPERTIES_META_KEY)?)?;
                property_update.apply(&mut update.metadata, &properties)?;
            }
            let title = match update.title {
                Some(title) => {
                    ensure_non_empty(&title, "task title")?;
                    title
                }
                None => current.title.clone(),
            };
            let status = update.status.unwrap_or(current.status);
            let metadata_json = serde_json::to_string(&update.metadata)
                .context("serialize PostgreSQL task metadata")?;
            let changed = transaction
                .execute(
                    "UPDATE scheduler_tasks
                 SET title = $1, status = $2, metadata_json = $3, updated_at_ms = $4
                 WHERE platform_id = $5 AND company_id = $6 AND project_id = $7 AND id = $8
                   AND status = $9",
                    &[
                        &title,
                        &status.as_str(),
                        &metadata_json,
                        &update.updated_at_ms.0,
                        &project.platform_id().as_ref(),
                        &project.company_id().as_ref(),
                        &project.project_id().as_ref(),
                        &task_id.as_str(),
                        &current.status.as_str(),
                    ],
                )
                .context("update scoped PostgreSQL task board row")?;
            ensure_single_update(changed, task_id, "task board update")?;
            let updated =
                load_task_with_client(&mut transaction, &scope, task_id)?.with_context(|| {
                    format!("PostgreSQL task disappeared after board update: {}", task_id.as_str())
                })?;
            let mut logged_changes = false;
            if let Some((log, change)) = title_change_log(&current, &updated) {
                super::logs::insert_task_log_with_client(
                    &mut transaction,
                    &scope,
                    &log,
                    Some(&change),
                    None,
                )?;
                logged_changes = true;
            }
            logged_changes |= write_task_field_changes(&mut transaction, &scope, &current, &updated)?;
            if let Some((log, activity)) = activity {
                super::logs::insert_task_log_with_client(&mut transaction, &scope, &log, None, Some(&activity))?;
                logged_changes = true;
            }
            transaction.commit().context("commit PostgreSQL task board update")?;
            Ok(Some(AgentTaskBoardEdit { before: current, after: updated, logged_changes }))
        })
    }

    pub(in crate::store) fn transition_task_status(
        &self,
        context: &(impl AgentSchedulerStorageContext + ?Sized),
        task_id: &TaskId,
        to_status: AgentTaskStatus,
        updated_at_ms: TimestampMs,
    ) -> Result<Option<StoredAgentTask>> {
        agent_database::run_sync_database(|| {
            let scope = context.storage_scope()?;
            let project = scope.project_scope();
            let mut connection = self.database.connect_postgres()?;
            let mut transaction =
                connection.transaction().context("begin PostgreSQL task status transition")?;
            super::lock_project_for_task_update(&mut transaction, &scope)?;
            let Some(current) = load_task_for_update(&mut transaction, &scope, task_id)? else {
                return Ok(None);
            };
            ensure_transition(current.kind, current.status, to_status)?;
            let metadata =
                super::super::tasks::task_board_projection_metadata(current.metadata.clone(), to_status);
            let metadata_json =
                serde_json::to_string(&metadata).context("serialize PostgreSQL task metadata")?;
            let changed = transaction
                .execute(
                    "UPDATE scheduler_tasks
                 SET status = $1, metadata_json = $2, updated_at_ms = $3
                 WHERE platform_id = $4 AND company_id = $5 AND project_id = $6 AND id = $7
                   AND status = $8",
                    &[
                        &to_status.as_str(),
                        &metadata_json,
                        &updated_at_ms.0,
                        &project.platform_id().as_ref(),
                        &project.company_id().as_ref(),
                        &project.project_id().as_ref(),
                        &task_id.as_str(),
                        &current.status.as_str(),
                    ],
                )
                .context("transition scoped PostgreSQL task status")?;
            ensure_single_update(changed, task_id, "status transition")?;
            let updated =
                load_task_with_client(&mut transaction, &scope, task_id)?.with_context(|| {
                    format!("PostgreSQL task disappeared after transition: {}", task_id.as_str())
                })?;
            transaction.commit().context("commit PostgreSQL task status transition")?;
            Ok(Some(updated))
        })
    }

    pub(in crate::store) fn transition_task_status_with_metadata(
        &self,
        context: &(impl AgentSchedulerStorageContext + ?Sized),
        task_id: &TaskId,
        to_status: AgentTaskStatus,
        mut metadata: Value,
        updated_at_ms: TimestampMs,
    ) -> Result<Option<StoredAgentTask>> {
        agent_database::run_sync_database(|| {
            let scope = context.storage_scope()?;
            let project = scope.project_scope();
            let mut connection = self.database.connect_postgres()?;
            let mut transaction =
                connection.transaction().context("begin PostgreSQL task metadata transition")?;
            super::lock_project_for_task_update(&mut transaction, &scope)?;
            let Some(current) = load_task_for_update(&mut transaction, &scope, task_id)? else {
                return Ok(None);
            };
            super::super::tasks::preserve_runtime_step(&current.metadata, &mut metadata)?;
            ensure_transition(current.kind, current.status, to_status)?;
            preserve_task_board_fields(&current.metadata, &mut metadata);
            let metadata_json =
                serde_json::to_string(&metadata).context("serialize PostgreSQL task metadata")?;
            let changed = transaction
                .execute(
                    "UPDATE scheduler_tasks
                 SET status = $1, metadata_json = $2, updated_at_ms = $3
                 WHERE platform_id = $4 AND company_id = $5 AND project_id = $6 AND id = $7
                   AND status = $8",
                    &[
                        &to_status.as_str(),
                        &metadata_json,
                        &updated_at_ms.0,
                        &project.platform_id().as_ref(),
                        &project.company_id().as_ref(),
                        &project.project_id().as_ref(),
                        &task_id.as_str(),
                        &current.status.as_str(),
                    ],
                )
                .context("transition scoped PostgreSQL task status with metadata")?;
            ensure_single_update(changed, task_id, "metadata status transition")?;
            let updated =
                load_task_with_client(&mut transaction, &scope, task_id)?.with_context(|| {
                    format!("PostgreSQL task disappeared after transition: {}", task_id.as_str())
                })?;
            transaction.commit().context("commit PostgreSQL task metadata transition")?;
            Ok(Some(updated))
        })
    }

    pub(in crate::store) fn update_recurring_task_execution(
        &self,
        context: &(impl AgentSchedulerStorageContext + ?Sized),
        task_id: &TaskId,
        last_executed_at: &str,
        next_scheduled_at: &str,
        updated_at_ms: TimestampMs,
    ) -> Result<Option<StoredAgentTask>> {
        agent_database::run_sync_database(|| {
            let scope = context.storage_scope()?;
            let project = scope.project_scope();
            let mut connection = self.database.connect_postgres()?;
            let mut transaction =
                connection.transaction().context("begin PostgreSQL recurring task update")?;
            let Some(current) = load_task_for_update(&mut transaction, &scope, task_id)? else {
                return Ok(None);
            };
            if current.kind != AgentTaskKind::Infinite {
                bail!(
                    "recurring execution can only be recorded for infinite task: {}",
                    task_id.as_str()
                );
            }
            let changed = transaction
                .execute(
                    "UPDATE scheduler_tasks
                 SET last_executed_at = $1, next_scheduled_at = $2, updated_at_ms = $3
                 WHERE platform_id = $4 AND company_id = $5 AND project_id = $6 AND id = $7",
                    &[
                        &last_executed_at,
                        &next_scheduled_at,
                        &updated_at_ms.0,
                        &project.platform_id().as_ref(),
                        &project.company_id().as_ref(),
                        &project.project_id().as_ref(),
                        &task_id.as_str(),
                    ],
                )
                .context("update scoped PostgreSQL recurring task")?;
            ensure_single_update(changed, task_id, "recurring update")?;
            let updated =
                load_task_with_client(&mut transaction, &scope, task_id)?.with_context(|| {
                    format!(
                        "PostgreSQL task disappeared after recurring update: {}",
                        task_id.as_str()
                    )
                })?;
            transaction.commit().context("commit PostgreSQL recurring task update")?;
            Ok(Some(updated))
        })
    }

    pub(in crate::store) fn save_task_board_workflow(
        &self,
        context: &(impl AgentSchedulerStorageContext + ?Sized),
        workflow: &TaskPoolWorkflowSnapshotDto,
    ) -> Result<()> {
        let scope = context.storage_scope()?;
        let workflow_json =
            serde_json::to_string(&normalize_workflow_transitions(workflow.clone()))
                .context("serialize PostgreSQL task board workflow")?;
        agent_database::run_sync_database(|| {
            let mut connection = self.database.connect_postgres()?;
            let mut tx = connection.transaction()?;
            super::lock_project_for_task_update(&mut tx, &scope)?;
            upsert_meta(&mut tx, &scope, TASK_BOARD_WORKFLOW_META_KEY, &workflow_json)?;
            tx.commit()?;
            Ok(())
        })
    }

    pub(in crate::store) fn load_task_board_workflow(
        &self,
        context: &(impl AgentSchedulerStorageContext + ?Sized),
    ) -> Result<Option<TaskPoolWorkflowSnapshotDto>> {
        let scope = context.storage_scope()?;
        parse_saved_workflow(self.load_meta(&scope, TASK_BOARD_WORKFLOW_META_KEY)?)
    }

    pub(in crate::store) fn replace_task_board_workflow(
        &self,
        context: &(impl AgentSchedulerStorageContext + ?Sized),
        expected: Option<&TaskPoolWorkflowSnapshotDto>,
        workflow: &TaskPoolWorkflowSnapshotDto,
        change: WorkflowChange,
    ) -> Result<Option<String>> {
        let scope = context.storage_scope()?;
        let project = scope.project_scope();
        agent_database::run_sync_database(|| {
            let mut connection = self.database.connect_postgres()?;
            let mut tx = connection.transaction()?;
            let platform_id = project.platform_id().as_ref();
            let company_id = project.company_id().as_ref();
            let project_id = project.project_id().as_ref();
            let project_params: &[&(dyn ToSql + Sync)] = &[&platform_id, &company_id, &project_id];
            super::lock_project_for_task_update(&mut tx, &scope)?;
            let current = parse_saved_workflow(tx.query_opt(
                "SELECT value FROM scheduler_meta
                 WHERE platform_id = $1 AND company_id = $2 AND project_id = $3
                   AND key = 'task_board.workflow' FOR UPDATE",
                project_params,
            )?.map(|row| row.get(0)))?;
            if let Some(conflict) = workflow_changed(current.as_ref(), expected) {
                return Ok(Some(conflict));
            }
            if current.as_ref() == Some(workflow) {
                return Ok(None);
            }

            let tasks = tx.query(
                &format!("SELECT {TASK_COLUMNS} FROM scheduler_tasks
                 WHERE platform_id = $1 AND company_id = $2 AND project_id = $3
                   AND status NOT IN ('cancelled', 'archived') ORDER BY id FOR UPDATE"),
                project_params,
            )?.iter().map(map_task_row).collect::<Result<Vec<_>>>()?;
            let drafts = match workflow_task_updates(&tasks, current.as_ref(), workflow, change) {
                Ok(drafts) => drafts,
                Err(conflict) => return Ok(Some(conflict)),
            };
            for (task_id, metadata) in drafts {
                tx.execute(
                    "UPDATE scheduler_tasks SET status = 'draft', metadata_json = $1
                     WHERE platform_id = $2 AND company_id = $3 AND project_id = $4 AND id = $5",
                    &[
                        &serde_json::to_string(&metadata)?,
                        &platform_id,
                        &company_id,
                        &project_id,
                        &task_id.as_str(),
                    ],
                )?;
            }

            let workflow_json = serde_json::to_string(workflow)?;
            upsert_meta(&mut tx, &scope, TASK_BOARD_WORKFLOW_META_KEY, &workflow_json)?;
            tx.commit()?;
            Ok(None)
        })
    }

    fn list_tasks_matching(
        &self,
        context: &(impl AgentSchedulerStorageContext + ?Sized),
        filter: AgentTaskFilter,
        fixed_predicate: &str,
        order_by: &str,
    ) -> Result<Vec<StoredAgentTask>> {
        agent_database::run_sync_database(|| {
            let scope = context.storage_scope()?;
            let project = scope.project_scope();
            let mut query = format!(
                "SELECT {TASK_COLUMNS} FROM scheduler_tasks
             WHERE platform_id = $1 AND company_id = $2 AND project_id = $3{fixed_predicate}"
            );
            let mut values: Vec<Box<dyn ToSql + Sync>> = vec![
                Box::new(project.platform_id().as_ref().to_owned()),
                Box::new(project.company_id().as_ref().to_owned()),
                Box::new(project.project_id().as_ref().to_owned()),
            ];
            if let Some(status) = filter.status {
                push_filter(&mut query, &mut values, "status", status.as_str().to_owned());
            }
            if let Some(worker) = filter.assigned_to {
                push_filter(&mut query, &mut values, "assigned_to", worker.as_str().to_owned());
            }
            if let Some(task_id) = filter.task_id {
                push_filter(&mut query, &mut values, "id", task_id.as_str().to_owned());
            }
            query.push_str(&format!(" ORDER BY {order_by}"));
            let parameters = values.iter().map(Box::as_ref).collect::<Vec<_>>();
            self.database
                .connect_postgres()?
                .query(&query, &parameters)
                .context("list scoped PostgreSQL agent tasks")?
                .iter()
                .map(map_task_row)
                .collect()
        })
    }

    pub(in crate::store) fn load_task_directory<T: serde::de::DeserializeOwned>(
        &self,
        scope: &AgentSchedulerScope,
        key: &str,
    ) -> Result<Vec<T>> {
        parse_directory(self.load_meta(scope, key)?)
    }

    pub(in crate::store) fn edit_task_directory<T: serde::de::DeserializeOwned + serde::Serialize + Send>(
        &self,
        scope: &AgentSchedulerScope,
        key: &str,
        edit: impl FnOnce(&mut Vec<T>) -> Result<()> + Send,
    ) -> Result<Vec<T>> {
        agent_database::run_sync_database(|| {
            let mut connection = self.database.connect_postgres()?;
            let mut tx = connection.transaction()?;
            super::lock_project_for_task_update(&mut tx, scope)?;
            let mut directory = parse_directory(load_meta(&mut tx, scope, key)?)?;
            edit(&mut directory)?;
            upsert_meta(&mut tx, scope, key, &serde_json::to_string(&directory)?)?;
            tx.commit()?;
            Ok(directory)
        })
    }

    fn load_meta(&self, scope: &AgentSchedulerScope, key: &str) -> Result<Option<String>> {
        agent_database::run_sync_database(|| {
            load_meta(&mut *self.database.connect_postgres()?, scope, key)
        })
    }
}

fn insert_task_with_client(
    client: &mut impl GenericClient,
    scope: &AgentSchedulerScope,
    task: &NewAgentTask,
) -> Result<()> {
    let project = scope.project_scope();
    let dag_json = serialize_dag(&task.dag)?;
    let metadata_json = serde_json::to_string(&task.metadata)
        .context("serialize PostgreSQL task metadata")?;
    client
        .execute(
            "INSERT INTO scheduler_tasks (
             platform_id, company_id, project_id, id, kind, status, title, spec_uri,
             meta_uri, assigned_to, team_id, room_id, project_room_id, delegated_to_team,
             schedule, timezone, next_scheduled_at, last_executed_at, dag_json,
             metadata_json, created_at_ms, updated_at_ms
         ) VALUES (
             $1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14, $15,
             $16, $17, $18, $19, $20, $21, $22
         )",
            &[
                &project.platform_id().as_ref(),
                &project.company_id().as_ref(),
                &project.project_id().as_ref(),
                &task.id.as_str(),
                &task_kind_key(task.kind),
                &task.status.as_str(),
                &task.title,
                &task.spec_uri,
                &task.meta_uri,
                &task.assigned_to.as_ref().map(AssigneeId::as_str),
                &task.team_id.as_ref().map(TeamId::as_str),
                &task.room_id,
                &task.project_room_id,
                &task.delegated_to_team.as_ref().map(TeamId::as_str),
                &task.schedule,
                &task.timezone,
                &task.next_scheduled_at,
                &task.last_executed_at,
                &dag_json,
                &metadata_json,
                &task.created_at_ms.0,
                &task.created_at_ms.0,
            ],
        )
        .with_context(|| format!("create scoped PostgreSQL task: {}", task.id.as_str()))?;
    Ok(())
}

fn write_task_field_changes(
    client: &mut impl GenericClient,
    scope: &AgentSchedulerScope,
    before: &StoredAgentTask,
    after: &StoredAgentTask,
) -> Result<bool> {
    let field_log = task_field_changes_log(before, after, scope, |key| load_meta(client, scope, key))?;
    let changes = field_log.as_ref().map(|(_, log)| log.changes.as_slice()).unwrap_or_default();
    write_parent_task_logs(client, scope, subtask_update_logs(scope, before, after, changes)?)?;
    let Some((log, changes)) = field_log else {
        return Ok(false);
    };
    super::logs::insert_task_log_with_client(client, scope, &log, None, Some(&changes))?;
    Ok(true)
}

fn insert_new_task(
    client: &mut impl GenericClient,
    scope: &AgentSchedulerScope,
    mut task: NewAgentTask,
    details: Option<AgentSchedulerTaskBoardCreateDetailsDto>,
) -> Result<StoredAgentTask> {
    let source = details.as_ref().and_then(|details| details.source_comment_id.clone());
    let (parent, children) =
        prepare_creation(&mut task, details, |key| load_meta(client, scope, key))?;
    let children = prepare_relations(&mut task, parent, children, source, |id| {
        load_task_for_update(client, scope, id)
    })?;
    insert_task_with_client(client, scope, &task)?;
    for (before, child) in children {
        write_related_task_metadata(client, scope, &child)?;
        write_task_field_changes(client, scope, &before, &child)?;
    }
    let stored =
        load_task_with_client(client, scope, &task.id)?.with_context(|| {
            format!("PostgreSQL task disappeared after create: {}", task.id.as_str())
        })?;
    write_parent_task_logs(client, scope, subtask_relation_logs(
        scope, &stored.id, None, parent_task_id(&stored.metadata), stored.created_at_ms,
    )?)?;
    Ok(stored)
}

fn write_parent_task_logs(
    client: &mut impl GenericClient,
    scope: &AgentSchedulerScope,
    logs: Vec<TaskFieldChangesLog>,
) -> Result<()> {
    for (log, changes) in logs {
        if super::logs::lock_task_for_log(client, scope, &log.task_id)? {
            super::logs::insert_task_log_with_client(client, scope, &log, None, Some(&changes))?;
        }
    }
    Ok(())
}

fn write_related_task_metadata(
    client: &mut impl GenericClient,
    scope: &AgentSchedulerScope,
    task: &StoredAgentTask,
) -> Result<()> {
    let project = scope.project_scope();
    let updated = client.execute(
        "UPDATE scheduler_tasks SET metadata_json = $1, updated_at_ms = $2
         WHERE platform_id = $3 AND company_id = $4 AND project_id = $5 AND id = $6",
        &[
            &serde_json::to_string(&task.metadata)?,
            &task.updated_at_ms.0,
            &project.platform_id().as_ref(),
            &project.company_id().as_ref(),
            &project.project_id().as_ref(),
            &task.id.as_str(),
        ],
    )?;
    ensure_single_update(updated, &task.id, "update related task metadata")?;
    Ok(())
}

fn next_task_number(
    conn: &mut impl GenericClient,
    project: &vw_api_transport::ProjectScope,
) -> Result<TaskId> {
    use agent_project::store::task_numbers;

    let prefix = task_numbers::read_postgres(conn, project)?;
    loop {
        let id = task_numbers::allocate_postgres(conn, project.tenant_scope(), prefix.as_deref())?;
        let exists: bool = conn.query_one(
            "SELECT EXISTS(SELECT 1 FROM scheduler_tasks WHERE platform_id = $1 AND company_id = $2 AND id = $3)",
            &[&project.platform_id().as_ref(), &project.company_id().as_ref(), &id],
        )?.try_get(0)?;
        if !exists {
            return TaskId::new(id);
        }
    }
}

pub(super) fn load_workflow_with_client(
    client: &mut impl GenericClient,
    scope: &AgentSchedulerScope,
) -> Result<Option<TaskPoolWorkflowSnapshotDto>> {
    parse_saved_workflow(load_meta(client, scope, TASK_BOARD_WORKFLOW_META_KEY)?)
}

fn load_meta(
    client: &mut impl GenericClient,
    scope: &AgentSchedulerScope,
    key: &str,
) -> Result<Option<String>> {
    let project = scope.project_scope();
    client.query_opt(
        "SELECT value FROM scheduler_meta
         WHERE platform_id = $1 AND company_id = $2 AND project_id = $3 AND key = $4",
        &[
            &project.platform_id().as_ref(),
            &project.company_id().as_ref(),
            &project.project_id().as_ref(),
            &key,
        ],
    )
    .context("load scoped PostgreSQL agent scheduler metadata")?
    .map(|row| row.try_get(0).context("read PostgreSQL scheduler metadata value"))
    .transpose()
}

fn upsert_meta(
    client: &mut impl GenericClient,
    scope: &AgentSchedulerScope,
    key: &str,
    value: &str,
) -> Result<()> {
    let project = scope.project_scope();
    client.execute(
        "INSERT INTO scheduler_meta (platform_id, company_id, project_id, key, value)
         VALUES ($1, $2, $3, $4, $5)
         ON CONFLICT (platform_id, company_id, project_id, key)
         DO UPDATE SET value = excluded.value",
        &[
            &project.platform_id().as_ref(),
            &project.company_id().as_ref(),
            &project.project_id().as_ref(),
            &key,
            &value,
        ],
    ).context("save scoped PostgreSQL agent scheduler metadata")?;
    Ok(())
}

pub(super) fn load_task_with_client(
    client: &mut impl GenericClient,
    scope: &AgentSchedulerScope,
    task_id: &TaskId,
) -> Result<Option<StoredAgentTask>> {
    let project = scope.project_scope();
    client
        .query_opt(
            &format!(
                "SELECT {TASK_COLUMNS} FROM scheduler_tasks
                 WHERE platform_id = $1 AND company_id = $2 AND project_id = $3 AND id = $4"
            ),
            &[
                &project.platform_id().as_ref(),
                &project.company_id().as_ref(),
                &project.project_id().as_ref(),
                &task_id.as_str(),
            ],
        )
        .with_context(|| format!("load scoped PostgreSQL agent task: {}", task_id.as_str()))?
        .as_ref()
        .map(map_task_row)
        .transpose()
}

pub(super) fn load_task_for_update(
    client: &mut impl GenericClient,
    scope: &AgentSchedulerScope,
    task_id: &TaskId,
) -> Result<Option<StoredAgentTask>> {
    let project = scope.project_scope();
    client
        .query_opt(
            &format!(
                "SELECT {TASK_COLUMNS} FROM scheduler_tasks
                 WHERE platform_id = $1 AND company_id = $2 AND project_id = $3 AND id = $4
                 FOR UPDATE"
            ),
            &[
                &project.platform_id().as_ref(),
                &project.company_id().as_ref(),
                &project.project_id().as_ref(),
                &task_id.as_str(),
            ],
        )
        .with_context(|| format!("lock scoped PostgreSQL agent task: {}", task_id.as_str()))?
        .as_ref()
        .map(map_task_row)
        .transpose()
}

fn map_task_row(row: &Row) -> Result<StoredAgentTask> {
    let id_value: String = row.try_get(0).context("read PostgreSQL task id")?;
    let task_id = TaskId::new(id_value).context("parse PostgreSQL task id")?;
    let kind_key: String = row.try_get(1).context("read PostgreSQL task kind")?;
    let status_key: String = row.try_get(2).context("read PostgreSQL task status")?;
    let assigned_to: Option<String> = row.try_get(6).context("read PostgreSQL task worker")?;
    let team_id: Option<String> = row.try_get(7).context("read PostgreSQL task team")?;
    let delegated_to_team: Option<String> =
        row.try_get(10).context("read PostgreSQL delegated team")?;
    let dag_json: String = row.try_get(15).context("read PostgreSQL task DAG")?;
    let metadata_json: String = row.try_get(16).context("read PostgreSQL task metadata")?;
    let dag = parse_dag_value(&dag_json)
        .with_context(|| format!("parse PostgreSQL task DAG: {}", task_id.as_str()))?;
    let metadata = serde_json::from_str(&metadata_json)
        .with_context(|| format!("parse PostgreSQL task metadata: {}", task_id.as_str()))?;
    Ok(StoredAgentTask {
        id: task_id,
        kind: AgentTaskKind::parse(&kind_key).context("parse PostgreSQL task kind")?,
        status: AgentTaskStatus::parse(&status_key).context("parse PostgreSQL task status")?,
        title: row.try_get(3)?,
        spec_uri: row.try_get(4)?,
        meta_uri: row.try_get(5)?,
        assigned_to: assigned_to
            .map(AssigneeId::new)
            .transpose()
            .context("parse PostgreSQL task worker")?,
        team_id: team_id.map(TeamId::new).transpose().context("parse PostgreSQL task team")?,
        room_id: row.try_get(8)?,
        project_room_id: row.try_get(9)?,
        delegated_to_team: delegated_to_team
            .map(TeamId::new)
            .transpose()
            .context("parse PostgreSQL delegated team")?,
        schedule: row.try_get(11)?,
        timezone: row.try_get(12)?,
        next_scheduled_at: row.try_get(13)?,
        last_executed_at: row.try_get(14)?,
        dag,
        metadata,
        created_at_ms: TimestampMs(row.try_get(17)?),
        updated_at_ms: TimestampMs(row.try_get(18)?),
    })
}

fn push_filter(
    query: &mut String,
    values: &mut Vec<Box<dyn ToSql + Sync>>,
    column: &str,
    value: String,
) {
    values.push(Box::new(value));
    query.push_str(&format!(" AND {column} = ${}", values.len()));
}

fn ensure_single_update(changed: u64, task_id: &TaskId, operation: &str) -> Result<()> {
    if changed != 1 {
        bail!("PostgreSQL task {operation} affected {changed} rows: {}", task_id.as_str());
    }
    Ok(())
}

#[cfg(test)]
#[path = "tasks_tests.rs"]
mod tasks_tests;

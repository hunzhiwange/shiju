use anyhow::Result;
use vw_api_agent_scheduler::{AgentSchedulerTaskAttachmentDto, MAX_TASK_ATTACHMENTS};
use vw_api_transport::common::TimestampMs;

use crate::domain::TaskId;
use crate::store::attachments::{ATTACHMENTS_FOR_TASK, DELETE_ATTACHMENT, INSERT_ATTACHMENT, READ_ATTACHMENT};
use crate::store::{AgentSchedulerStorageContext, scope_params};

use super::{PostgresAgentSchedulerStore, lock_project_for_task_update};

impl PostgresAgentSchedulerStore {
    pub(in crate::store) fn delete_task_attachment(
        &self,
        context: &(impl AgentSchedulerStorageContext + ?Sized),
        task: &TaskId,
        attachment: &str,
    ) -> Result<()> {
        agent_database::run_sync_database(|| {
            let scope = context.storage_scope()?;
            let (platform, company, project) = scope_params(&scope);
            let mut conn = self.database.connect_postgres()?;
            let mut tx = conn.transaction()?;
            lock_project_for_task_update(&mut tx, &scope)?;
            tx.execute(
                &format!(
                    "{DELETE_ATTACHMENT}
                     AND metadata_json::jsonb -> 'task_board.deleted' IS DISTINCT FROM 'true'::jsonb
                     AND metadata_json::jsonb -> 'task_board.archived' IS DISTINCT FROM 'true'::jsonb)"
                ),
                &[&platform, &company, &project, &task.as_str(), &attachment],
            )?;
            tx.commit()?;
            Ok(())
        })
    }

    pub(in crate::store) fn list_task_attachments(
        &self,
        context: &(impl AgentSchedulerStorageContext + ?Sized),
        task: &TaskId,
    ) -> Result<Vec<AgentSchedulerTaskAttachmentDto>> {
        agent_database::run_sync_database(|| {
            let scope = context.storage_scope()?;
            let (platform, company, project) = scope_params(&scope);
            self.database
                .connect_postgres()?
                .query(ATTACHMENTS_FOR_TASK, &[&platform, &company, &project, &task.as_str()])?
                .into_iter()
                .map(|row| {
                    Ok(AgentSchedulerTaskAttachmentDto {
                        id: row.try_get(0)?,
                        name: row.try_get(1)?,
                        size_bytes: row.try_get(2)?,
                    })
                })
                .collect()
        })
    }

    pub(in crate::store) fn write_task_attachment(
        &self,
        context: &(impl AgentSchedulerStorageContext + ?Sized),
        task: &TaskId,
        attachment: &AgentSchedulerTaskAttachmentDto,
        content: &[u8],
        now: TimestampMs,
    ) -> Result<bool> {
        agent_database::run_sync_database(|| {
            let scope = context.storage_scope()?;
            let (platform, company, project) = scope_params(&scope);
            let mut conn = self.database.connect_postgres()?;
            let mut tx = conn.transaction()?;
            lock_project_for_task_update(&mut tx, &scope)?;
            let changed = tx.execute(
                &format!(
                    "{INSERT_ATTACHMENT}
                     AND metadata_json::jsonb -> 'task_board.deleted' IS DISTINCT FROM 'true'::jsonb
                     AND metadata_json::jsonb -> 'task_board.archived' IS DISTINCT FROM 'true'::jsonb)"
                ),
                &[
                    &platform, &company, &project, &task.as_str(), &attachment.id, &attachment.name,
                    &attachment.size_bytes, &content, &now.0, &(MAX_TASK_ATTACHMENTS as i64),
                ],
            )?;
            tx.commit()?;
            Ok(changed == 1)
        })
    }

    pub(in crate::store) fn read_task_attachment(
        &self,
        context: &(impl AgentSchedulerStorageContext + ?Sized),
        task: &TaskId,
        attachment: &str,
    ) -> Result<Option<Vec<u8>>> {
        agent_database::run_sync_database(|| {
            let scope = context.storage_scope()?;
            let (platform, company, project) = scope_params(&scope);
            self.database
                .connect_postgres()?
                .query_opt(
                    &format!(
                        "{READ_ATTACHMENT}
                         AND t.metadata_json::jsonb -> 'task_board.deleted' IS DISTINCT FROM 'true'::jsonb"
                    ),
                    &[&platform, &company, &project, &task.as_str(), &attachment],
                )?
                .map(|row| Ok(row.try_get(0)?))
                .transpose()
        })
    }
}

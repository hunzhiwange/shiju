use anyhow::Result;
use rusqlite::{OptionalExtension, TransactionBehavior, params};
use vw_api_agent_scheduler::{AgentSchedulerTaskAttachmentDto, MAX_TASK_ATTACHMENTS};
use vw_api_transport::common::TimestampMs;

use crate::domain::TaskId;

use super::logs::{attachment_change_log, insert_task_log_with_conn};
use super::{
    AgentSchedulerStorageContext, AgentSchedulerStore, open_initialized_connection,
    open_locked_initialized_connection, postgres_provider, scope_params,
};

pub(super) const ATTACHMENTS_FOR_TASK: &str = "
    SELECT id, name, size_bytes FROM scheduler_task_attachments
    WHERE platform_id = $1 AND company_id = $2 AND project_id = $3 AND task_id = $4
    ORDER BY created_at_ms, id";

pub(super) const INSERT_ATTACHMENT: &str = "
    INSERT INTO scheduler_task_attachments (
        platform_id, company_id, project_id, task_id, id, name, size_bytes, content, created_at_ms
    )
    SELECT $1, $2, $3, $4, $5, $6, $7, $8, $9
    WHERE (SELECT COUNT(*) FROM scheduler_task_attachments
           WHERE platform_id = $1 AND company_id = $2 AND project_id = $3 AND task_id = $4) < $10
      AND EXISTS (SELECT 1 FROM scheduler_tasks
                  WHERE platform_id = $1 AND company_id = $2 AND project_id = $3 AND id = $4";

pub(super) const READ_ATTACHMENT: &str = "
    SELECT a.content FROM scheduler_task_attachments a
    JOIN scheduler_tasks t ON (t.platform_id, t.company_id, t.project_id, t.id) =
                              (a.platform_id, a.company_id, a.project_id, a.task_id)
    WHERE t.platform_id = $1 AND t.company_id = $2 AND t.project_id = $3 AND t.id = $4
      AND a.id = $5";

pub(super) const DELETE_ATTACHMENT: &str = "
    DELETE FROM scheduler_task_attachments
    WHERE platform_id = $1 AND company_id = $2 AND project_id = $3 AND task_id = $4 AND id = $5
      AND EXISTS (SELECT 1 FROM scheduler_tasks
                  WHERE platform_id = $1 AND company_id = $2 AND project_id = $3 AND id = $4";

impl AgentSchedulerStore {
    pub(crate) fn delete_task_attachment(
        &self,
        context: &(impl AgentSchedulerStorageContext + ?Sized),
        task: &TaskId,
        attachment: &str,
        now: TimestampMs,
    ) -> Result<()> {
        if let Some(store) = postgres_provider(self, context)? {
            return store.delete_task_attachment(context, task, attachment, now);
        }
        let (_guard, mut conn) = open_locked_initialized_connection(self, context)?;
        let scope = context.storage_scope()?;
        let (platform, company, project) = scope_params(&scope);
        let tx = conn.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let changed = tx.execute(
            &format!(
                "{DELETE_ATTACHMENT}
                 AND coalesce(json_type(metadata_json, '$.\"task_board.deleted\"'), '') != 'true'
                 AND coalesce(json_type(metadata_json, '$.\"task_board.archived\"'), '') != 'true')"
            ),
            params![platform, company, project, task.as_str(), attachment],
        )?;
        if changed == 1 {
            let (log, changes) = attachment_change_log(&scope, task, now, false);
            insert_task_log_with_conn(&tx, &scope, &log, None, Some(&changes))?;
        }
        tx.commit()?;
        Ok(())
    }

    pub(crate) fn list_task_attachments(
        &self,
        context: &(impl AgentSchedulerStorageContext + ?Sized),
        task: &TaskId,
    ) -> Result<Vec<AgentSchedulerTaskAttachmentDto>> {
        if let Some(store) = postgres_provider(self, context)? {
            return store.list_task_attachments(context, task);
        }
        let conn = open_initialized_connection(self, context)?;
        let scope = context.storage_scope()?;
        let (platform, company, project) = scope_params(&scope);
        let mut stmt = conn.prepare(ATTACHMENTS_FOR_TASK)?;
        let rows = stmt.query_map(params![platform, company, project, task.as_str()], |row| {
            Ok(AgentSchedulerTaskAttachmentDto {
                id: row.get(0)?,
                name: row.get(1)?,
                size_bytes: row.get(2)?,
            })
        })?;
        Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
    }

    pub fn write_task_attachment(
        &self,
        context: &(impl AgentSchedulerStorageContext + ?Sized),
        task: &TaskId,
        attachment: &AgentSchedulerTaskAttachmentDto,
        content: &[u8],
        now: TimestampMs,
    ) -> Result<bool> {
        if let Some(store) = postgres_provider(self, context)? {
            return store.write_task_attachment(context, task, attachment, content, now);
        }
        let (_guard, mut conn) = open_locked_initialized_connection(self, context)?;
        let scope = context.storage_scope()?;
        let (platform, company, project) = scope_params(&scope);
        let tx = conn.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let changed = tx.execute(
            &format!(
                "{INSERT_ATTACHMENT}
                 AND coalesce(json_type(metadata_json, '$.\"task_board.deleted\"'), '') != 'true'
                 AND coalesce(json_type(metadata_json, '$.\"task_board.archived\"'), '') != 'true')"
            ),
            params![
                platform,
                company,
                project,
                task.as_str(),
                attachment.id,
                attachment.name,
                attachment.size_bytes,
                content,
                now.0,
                MAX_TASK_ATTACHMENTS as i64,
            ],
        )?;
        if changed == 1 {
            let (log, changes) = attachment_change_log(&scope, task, now, true);
            insert_task_log_with_conn(&tx, &scope, &log, None, Some(&changes))?;
        }
        tx.commit()?;
        Ok(changed == 1)
    }

    pub fn read_task_attachment(
        &self,
        context: &(impl AgentSchedulerStorageContext + ?Sized),
        task: &TaskId,
        attachment: &str,
    ) -> Result<Option<Vec<u8>>> {
        if let Some(store) = postgres_provider(self, context)? {
            return store.read_task_attachment(context, task, attachment);
        }
        let conn = open_initialized_connection(self, context)?;
        let scope = context.storage_scope()?;
        let (platform, company, project) = scope_params(&scope);
        Ok(conn
            .query_row(
                &format!(
                    "{READ_ATTACHMENT}
                     AND coalesce(json_type(t.metadata_json, '$.\"task_board.deleted\"'), '') != 'true'"
                ),
                params![platform, company, project, task.as_str(), attachment],
                |row| row.get(0),
            )
            .optional()?)
    }
}

use std::collections::{BTreeMap, HashMap};

use ::postgres::GenericClient;
use anyhow::Result;
use rusqlite::{Connection, params};
use serde_json::Value;
use vw_api_agent_scheduler::AgentSchedulerScope;

use super::{
    AgentSchedulerStorageContext, AgentSchedulerStore, open_initialized_connection,
    postgres_provider, scope_params,
};
use crate::domain::TaskId;
use crate::task_board::detail::{parent_task_id, subtask_phase};

#[derive(Default)]
pub(crate) struct UnfinishedPhases(HashMap<String, BTreeMap<u16, Vec<TaskId>>>);

impl UnfinishedPhases {
    pub(crate) fn earlier_than(&self, metadata: &Value) -> Option<(u16, &[TaskId])> {
        let phase = subtask_phase(metadata)?;
        let (&earlier, tasks) = self.0.get(parent_task_id(metadata)?)?.first_key_value()?;
        (earlier < phase).then_some((earlier, tasks.as_slice()))
    }

    fn insert(&mut self, parent: String, phase: i64, id: String) -> Result<()> {
        let phase = u16::try_from(phase)?;
        self.0.entry(parent).or_default().entry(phase).or_default().push(TaskId::new(id)?);
        Ok(())
    }
}

impl AgentSchedulerStore {
    pub(crate) fn unfinished_subtask_phases(
        &self,
        context: &(impl AgentSchedulerStorageContext + ?Sized),
    ) -> Result<UnfinishedPhases> {
        if let Some(store) = postgres_provider(self, context)? {
            return store.unfinished_subtask_phases(context);
        }
        let scope = context.storage_scope()?;
        let connection = open_initialized_connection(self, context)?;
        sqlite_unfinished_phases(&connection, &scope, None)
    }
}

pub(super) fn sqlite_phase_blocked(
    connection: &Connection,
    scope: &AgentSchedulerScope,
    metadata: &Value,
) -> Result<bool> {
    if let Some(parent) = parent_task_id(metadata)
        && subtask_phase(metadata).is_some_and(|phase| phase > 1)
    {
        return Ok(sqlite_unfinished_phases(connection, scope, Some(parent))?
            .earlier_than(metadata)
            .is_some());
    }
    Ok(false)
}

// A finite runner can complete while its workflow step is still open. An
// active lease also holds the phase barrier while a terminal step settles.
fn sqlite_unfinished_phases(
    connection: &Connection,
    scope: &AgentSchedulerScope,
    parent: Option<&str>,
) -> Result<UnfinishedPhases> {
    let (platform, company, project) = scope_params(scope);
    let mut statement = connection.prepare(
        r#"SELECT id, json_extract(metadata_json, '$."task_board.parent_task_id"'),
                    json_extract(metadata_json, '$."task_board.subtask_phase"')
           FROM scheduler_tasks
           WHERE platform_id = ?1 AND company_id = ?2 AND project_id = ?3
             AND kind = 'finite' AND (
                 (status NOT IN ('cancelled', 'archived')
                  AND CASE json_extract(metadata_json, '$."task_board.status_category"')
                      WHEN 'done' THEN FALSE
                      WHEN 'closed' THEN FALSE
                      WHEN 'started' THEN TRUE
                      WHEN 'unstarted' THEN TRUE
                      ELSE status <> 'completed'
                  END
                  AND COALESCE(json_type(metadata_json, '$."task_board.archived"'), '') != 'true'
                  AND COALESCE(json_type(metadata_json, '$."task_board.deleted"'), '') != 'true')
                 OR EXISTS (
                    SELECT 1 FROM scheduler_runs r
                    WHERE r.platform_id = ?1 AND r.company_id = ?2 AND r.project_id = ?3
                      AND r.task_id = scheduler_tasks.id
                      AND r.finished_at_ms IS NULL AND r.status IN ('leased', 'running')
                 )
             )
             AND json_type(metadata_json, '$."task_board.parent_task_id"') = 'text'
             AND (?4 IS NULL OR json_extract(metadata_json, '$."task_board.parent_task_id"') = ?4)
             AND json_type(metadata_json, '$."task_board.subtask_phase"') = 'integer'
             AND json_extract(metadata_json, '$."task_board.subtask_phase"') BETWEEN 1 AND 65535
           ORDER BY id"#,
    )?;
    let mut rows = statement.query(params![platform, company, project, parent])?;
    let mut phases = UnfinishedPhases::default();
    while let Some(row) = rows.next()? {
        phases.insert(row.get(1)?, row.get(2)?, row.get(0)?)?;
    }
    Ok(phases)
}

pub(super) fn postgres_phase_blocked(
    client: &mut impl GenericClient,
    scope: &AgentSchedulerScope,
    metadata: &Value,
) -> Result<bool> {
    if let Some(parent) = parent_task_id(metadata)
        && subtask_phase(metadata).is_some_and(|phase| phase > 1)
    {
        return Ok(postgres_unfinished_phases(client, scope, Some(parent))?
            .earlier_than(metadata)
            .is_some());
    }
    Ok(false)
}

pub(super) fn postgres_unfinished_phases(
    client: &mut impl GenericClient,
    scope: &AgentSchedulerScope,
    parent: Option<&str>,
) -> Result<UnfinishedPhases> {
    let project = scope.project_scope();
    let rows = client.query(
        "SELECT id, metadata_json::jsonb ->> 'task_board.parent_task_id',
                (metadata_json::jsonb ->> 'task_board.subtask_phase')::bigint
         FROM scheduler_tasks
         WHERE platform_id = $1 AND company_id = $2 AND project_id = $3
           AND kind = 'finite' AND (
               (status NOT IN ('cancelled', 'archived')
                AND CASE metadata_json::jsonb ->> 'task_board.status_category'
                    WHEN 'done' THEN FALSE
                    WHEN 'closed' THEN FALSE
                    WHEN 'started' THEN TRUE
                    WHEN 'unstarted' THEN TRUE
                    ELSE status <> 'completed'
                END
                AND metadata_json::jsonb -> 'task_board.archived' IS DISTINCT FROM 'true'::jsonb
                AND metadata_json::jsonb -> 'task_board.deleted' IS DISTINCT FROM 'true'::jsonb)
               OR EXISTS (
                   SELECT 1 FROM scheduler_runs r
                   WHERE r.platform_id = $1 AND r.company_id = $2 AND r.project_id = $3
                     AND r.task_id = scheduler_tasks.id
                     AND r.finished_at_ms IS NULL AND r.status IN ('leased', 'running')
               )
           )
           AND jsonb_typeof(metadata_json::jsonb -> 'task_board.parent_task_id') = 'string'
           AND ($4::text IS NULL OR metadata_json::jsonb ->> 'task_board.parent_task_id' = $4)
           AND CASE WHEN jsonb_typeof(metadata_json::jsonb -> 'task_board.subtask_phase') = 'number'
             AND metadata_json::jsonb ->> 'task_board.subtask_phase' ~ '^[0-9]{1,5}$'
             THEN (metadata_json::jsonb ->> 'task_board.subtask_phase')::bigint BETWEEN 1 AND 65535
             ELSE FALSE END
         ORDER BY id",
        &[
            &project.platform_id().as_ref(),
            &project.company_id().as_ref(),
            &project.project_id().as_ref(),
            &parent,
        ],
    )?;
    let mut phases = UnfinishedPhases::default();
    for row in rows {
        phases.insert(row.try_get(1)?, row.try_get(2)?, row.try_get(0)?)?;
    }
    Ok(phases)
}

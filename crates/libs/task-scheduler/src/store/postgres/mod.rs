//! 组装 PostgreSQL 调度存储实现，并在初始化时校验父级项目和数据库结构。
//! 连接只接受已注册项目作用域，避免调度数据脱离平台层级成为孤儿记录。

use anyhow::{Context, Result, bail};
use vw_api_agent_scheduler::AgentSchedulerScope;

use agent_database::GlobalDatabase;

mod artifacts;
mod attachments;
mod dependencies;
mod events;
mod logs;
mod outbox;
mod resources;
mod runs;
mod schema;
mod tasks;

#[derive(Debug)]
pub(super) struct PostgresAgentSchedulerStore {
    database: GlobalDatabase,
}

impl PostgresAgentSchedulerStore {
    pub(super) fn new(database: GlobalDatabase, scope: &AgentSchedulerScope) -> Result<Self> {
        agent_database::run_sync_database(|| {
            database.initialize_postgres_schema(|transaction| {
                schema::reject_unsupported_schema(transaction)?;
                ensure_parent_project(transaction, scope)?;
                schema::initialize_schema(transaction)?;
                Ok(())
            })?;
            Ok(Self { database })
        })
    }

    pub(super) fn reject_sqlite_connection(self) -> Result<rusqlite::Connection> {
        debug_assert_eq!(
            self.database.provider(),
            agent_database::config::DatabaseProvider::Postgres
        );
        bail!("PostgreSQL agent scheduler operation provider is not implemented")
    }
}

fn ensure_parent_project(
    connection: &mut impl ::postgres::GenericClient,
    scope: &AgentSchedulerScope,
) -> Result<()> {
    let projects_table: bool = connection
        .query_one(
            "SELECT EXISTS(
                 SELECT 1
                 FROM pg_catalog.pg_class AS class
                 JOIN pg_catalog.pg_namespace AS namespace
                   ON namespace.oid = class.relnamespace
                 WHERE namespace.nspname = current_schema()
                   AND class.relname = 'projects'
                   AND class.relkind IN ('r', 'p')
             )",
            &[],
        )
        .context("inspect PostgreSQL agent scheduler parent projects table")?
        .get(0);
    if !projects_table {
        bail!("agent scheduler parent projects table is not initialized");
    }

    let project = scope.project_scope();
    let parent_count: i64 = connection
        .query_one(
            "SELECT COUNT(*) FROM projects
             WHERE platform_id = $1 AND company_id = $2 AND project_id = $3",
            &[
                &project.platform_id().as_ref(),
                &project.company_id().as_ref(),
                &project.project_id().as_ref(),
            ],
        )
        .context("inspect scoped PostgreSQL agent scheduler parent project")?
        .get(0);
    if parent_count != 1 {
        bail!(
            "agent scheduler parent project does not exist: {}/{}/{}",
            project.platform_id().as_ref(),
            project.company_id().as_ref(),
            project.project_id().as_ref()
        );
    }
    Ok(())
}

#[cfg(test)]
#[path = "mod_tests.rs"]
mod tests;

pub(super) fn lock_project_for_task_update(
    tx: &mut ::postgres::Transaction<'_>,
    scope: &vw_api_agent_scheduler::AgentSchedulerScope,
) -> anyhow::Result<()> {
    let project = scope.project_scope();
    tx.query_one(
        "SELECT project_id FROM projects
         WHERE platform_id = $1 AND company_id = $2 AND project_id = $3 FOR NO KEY UPDATE",
        &[
            &project.platform_id().as_ref(),
            &project.company_id().as_ref(),
            &project.project_id().as_ref(),
        ],
    )?;
    Ok(())
}

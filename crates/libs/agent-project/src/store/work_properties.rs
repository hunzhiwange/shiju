use anyhow::Result;
use postgres::GenericClient;
use project_types::{WorkProjectProperties, WorkProjectPropertyChange};
use rusqlite::{Connection, OptionalExtension, TransactionBehavior, params};
use vw_api_transport::ProjectScope;

use super::{ProjectStore, ProjectStoreProvider, scope_params};

pub(super) const SCHEMA: &str = "
CREATE TABLE IF NOT EXISTS project_work_properties (
    platform_id TEXT NOT NULL,
    company_id TEXT NOT NULL,
    project_id TEXT NOT NULL,
    properties_json TEXT NOT NULL,
    PRIMARY KEY (platform_id, company_id, project_id),
    FOREIGN KEY (platform_id, company_id, project_id)
        REFERENCES projects(platform_id, company_id, project_id) ON DELETE CASCADE
);
";

const READ_SQL: &str = "
SELECT properties_json FROM projects
LEFT JOIN project_work_properties USING (platform_id, company_id, project_id)
WHERE platform_id = $1 AND company_id = $2 AND project_id = $3
";

const WRITE_SQL: &str = "
INSERT INTO project_work_properties (platform_id, company_id, project_id, properties_json)
VALUES ($1, $2, $3, $4)
ON CONFLICT (platform_id, company_id, project_id)
DO UPDATE SET properties_json = excluded.properties_json
";

impl ProjectStore {
    pub fn work_properties(&self, scope: &ProjectScope) -> Result<Option<WorkProjectProperties>> {
        match &self.provider {
            ProjectStoreProvider::Sqlite(database) => {
                read_sqlite(&database.connect_sqlite()?, scope)
            }
            ProjectStoreProvider::Postgres(store) => {
                read_postgres(&mut *store.database.connect_postgres()?, scope)
            }
        }
    }

    pub fn update_work_properties(
        &self,
        scope: &ProjectScope,
        change: WorkProjectPropertyChange,
    ) -> Result<Option<WorkProjectProperties>> {
        match &self.provider {
            ProjectStoreProvider::Sqlite(database) => {
                database.with_sqlite_transaction(TransactionBehavior::Immediate, |transaction| {
                    let Some(current) = read_sqlite(transaction, scope)? else {
                        return Ok(None);
                    };
                    let updated = current.apply(change)?;
                    write_sqlite(transaction, scope, &updated)?;
                    Ok(Some(updated))
                })
            }
            ProjectStoreProvider::Postgres(store) => {
                let (platform, company, project) = scope_params(scope);
                let mut connection = store.database.connect_postgres()?;
                let mut transaction = connection.transaction()?;
                // Lock the project even when its properties have never been edited.
                let project_row = transaction.query_opt(
                    "SELECT project_id FROM projects
                     WHERE platform_id = $1 AND company_id = $2 AND project_id = $3 FOR UPDATE",
                    &[&platform, &company, &project],
                )?;
                if project_row.is_none() {
                    return Ok(None);
                }
                let current = read_postgres(&mut transaction, scope)?.unwrap_or_default();
                let updated = current.apply(change)?;
                write_postgres(&mut transaction, scope, &updated)?;
                transaction.commit()?;
                Ok(Some(updated))
            }
        }
    }
}

pub(super) fn write_sqlite(
    connection: &Connection,
    scope: &ProjectScope,
    properties: &WorkProjectProperties,
) -> Result<()> {
    let (platform, company, project) = scope_params(scope);
    let json = serde_json::to_string(properties)?;
    connection.execute(WRITE_SQL, params![platform, company, project, json])?;
    Ok(())
}

pub(super) fn write_postgres(
    connection: &mut impl GenericClient,
    scope: &ProjectScope,
    properties: &WorkProjectProperties,
) -> Result<()> {
    let (platform, company, project) = scope_params(scope);
    let json = serde_json::to_string(properties)?;
    connection.execute(WRITE_SQL, &[&platform, &company, &project, &json])?;
    Ok(())
}

fn read_sqlite(
    connection: &Connection,
    scope: &ProjectScope,
) -> Result<Option<WorkProjectProperties>> {
    let json = connection
        .query_row(READ_SQL, scope_params(scope), |row| row.get::<_, Option<String>>(0))
        .optional()?;
    json.map(decode).transpose()
}

fn read_postgres(
    connection: &mut impl GenericClient,
    scope: &ProjectScope,
) -> Result<Option<WorkProjectProperties>> {
    let (platform, company, project) = scope_params(scope);
    connection
        .query_opt(READ_SQL, &[&platform, &company, &project])?
        .map(|row| decode(row.try_get(0)?))
        .transpose()
}

fn decode(json: Option<String>) -> Result<WorkProjectProperties> {
    match json {
        Some(json) => Ok(serde_json::from_str(&json)?),
        None => Ok(WorkProjectProperties::default()),
    }
}

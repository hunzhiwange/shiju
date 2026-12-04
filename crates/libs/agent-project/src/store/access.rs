use anyhow::{Result, ensure};
use postgres::GenericClient;
use project_types::{ProjectAccess, UpdateProjectAccessRequest};
use rusqlite::{Connection, OptionalExtension, TransactionBehavior, params};
use std::collections::HashSet;
use vw_api_transport::{DEFAULT_USER_ID, ProjectScope, TenantScope, UserId};

use super::{ProjectStore, ProjectStoreProvider, scope_params};

pub(super) const SCHEMA: &str = "
CREATE TABLE IF NOT EXISTS project_access (
    platform_id TEXT NOT NULL,
    company_id TEXT NOT NULL,
    project_id TEXT NOT NULL,
    access_json TEXT NOT NULL,
    PRIMARY KEY (platform_id, company_id, project_id),
    FOREIGN KEY (platform_id, company_id, project_id)
        REFERENCES projects(platform_id, company_id, project_id) ON DELETE CASCADE
);
";

const READ: &str = "
SELECT access_json FROM projects LEFT JOIN project_access USING (platform_id, company_id, project_id)
WHERE platform_id = $1 AND company_id = $2 AND project_id = $3
";

const LIST: &str = "
SELECT project_id, access_json FROM project_access WHERE platform_id = $1 AND company_id = $2
";

const WRITE: &str = "
INSERT INTO project_access (platform_id, company_id, project_id, access_json)
VALUES ($1, $2, $3, $4)
ON CONFLICT (platform_id, company_id, project_id) DO UPDATE SET access_json = excluded.access_json
";

pub enum AccessUpdate {
    Saved(ProjectAccess),
    Missing,
    Forbidden,
    Conflict,
}

impl ProjectStore {
    pub fn project_access(&self, scope: &ProjectScope) -> Result<Option<ProjectAccess>> {
        match &self.provider {
            ProjectStoreProvider::Sqlite(database) => {
                read_sqlite(&database.connect_sqlite()?, scope)
            }
            ProjectStoreProvider::Postgres(store) => {
                read_postgres(&mut *store.database.connect_postgres()?, scope)
            }
        }
    }

    pub fn inaccessible_projects(&self, tenant: &TenantScope) -> Result<HashSet<String>> {
        let platform = tenant.platform_id().as_ref();
        let company = tenant.company_id().as_ref();
        let rows: Vec<(String, String)> = match &self.provider {
            ProjectStoreProvider::Sqlite(database) => {
                let connection = database.connect_sqlite()?;
                let mut statement = connection.prepare(LIST)?;
                statement
                    .query_map(params![platform, company], |row| Ok((row.get(0)?, row.get(1)?)))?
                    .collect::<rusqlite::Result<_>>()?
            }
            ProjectStoreProvider::Postgres(store) => store
                .database
                .connect_postgres()?
                .query(LIST, &[&platform, &company])?
                .into_iter()
                .map(|row| Ok((row.try_get(0)?, row.try_get(1)?)))
                .collect::<std::result::Result<_, postgres::Error>>()?,
        };
        let mut denied = HashSet::new();
        for (id, json) in rows {
            if !serde_json::from_str::<ProjectAccess>(&json)?.allows(tenant.user_id()) {
                denied.insert(id);
            }
        }
        Ok(denied)
    }

    pub fn update_project_access(
        &self,
        scope: &ProjectScope,
        request: UpdateProjectAccessRequest,
    ) -> Result<AccessUpdate> {
        ensure!(
            request.members.iter().all(|id| {
                let id = id.as_ref();
                id != DEFAULT_USER_ID && id.trim() == id && !id.chars().any(char::is_control)
            }),
            "invalid project member ID"
        );
        match &self.provider {
            ProjectStoreProvider::Sqlite(database) => {
                database.with_sqlite_transaction(TransactionBehavior::Immediate, |transaction| {
                    let result = apply(read_sqlite(transaction, scope)?, scope.user_id(), request);
                    if let AccessUpdate::Saved(access) = &result {
                        write_sqlite(transaction, scope, access)?;
                    }
                    Ok(result)
                })
            }
            ProjectStoreProvider::Postgres(store) => {
                let mut connection = store.database.connect_postgres()?;
                let mut transaction = connection.transaction()?;
                let (platform, company, project) = scope_params(scope);
                let row = transaction.query_opt(
                    "SELECT project_id FROM projects
                     WHERE platform_id = $1 AND company_id = $2 AND project_id = $3 FOR UPDATE",
                    &[&platform, &company, &project],
                )?;
                if row.is_none() {
                    return Ok(AccessUpdate::Missing);
                }
                let result =
                    apply(read_postgres(&mut transaction, scope)?, scope.user_id(), request);
                if let AccessUpdate::Saved(access) = &result {
                    write_postgres(&mut transaction, scope, access)?;
                }
                transaction.commit()?;
                Ok(result)
            }
        }
    }
}

fn apply(
    current: Option<ProjectAccess>,
    user: &UserId,
    request: UpdateProjectAccessRequest,
) -> AccessUpdate {
    let Some(current) = current else { return AccessUpdate::Missing };
    if !current.allows(user) {
        return AccessUpdate::Missing;
    }
    if !current.can_manage(user) {
        return AccessUpdate::Forbidden;
    }
    if current != request.expected {
        return AccessUpdate::Conflict;
    }
    let mut seen = HashSet::<UserId>::new();
    let members = request
        .members
        .into_iter()
        .filter(|member| member != user && seen.insert(member.clone()))
        .collect();
    AccessUpdate::Saved(ProjectAccess {
        visibility: request.visibility,
        owner: Some(user.clone()),
        members,
    })
}

pub(super) fn new_owner(scope: &ProjectScope) -> Option<ProjectAccess> {
    (scope.user_id().as_ref() != DEFAULT_USER_ID)
        .then(|| ProjectAccess { owner: Some(scope.user_id().clone()), ..Default::default() })
}

fn read_sqlite(connection: &Connection, scope: &ProjectScope) -> Result<Option<ProjectAccess>> {
    connection
        .query_row(READ, scope_params(scope), |row| row.get::<_, Option<String>>(0))
        .optional()?
        .map(decode)
        .transpose()
}

fn read_postgres(
    connection: &mut impl GenericClient,
    scope: &ProjectScope,
) -> Result<Option<ProjectAccess>> {
    let (platform, company, project) = scope_params(scope);
    connection
        .query_opt(READ, &[&platform, &company, &project])?
        .map(|row| decode(row.try_get(0)?))
        .transpose()
}

fn decode(json: Option<String>) -> Result<ProjectAccess> {
    match json {
        Some(json) => Ok(serde_json::from_str(&json)?),
        None => Ok(ProjectAccess::default()),
    }
}

pub(super) fn write_sqlite(
    connection: &Connection,
    scope: &ProjectScope,
    access: &ProjectAccess,
) -> Result<()> {
    let (platform, company, project) = scope_params(scope);
    connection
        .execute(WRITE, params![platform, company, project, serde_json::to_string(access)?])?;
    Ok(())
}

pub(super) fn write_postgres(
    connection: &mut impl GenericClient,
    scope: &ProjectScope,
    access: &ProjectAccess,
) -> Result<()> {
    let (platform, company, project) = scope_params(scope);
    let json = serde_json::to_string(access)?;
    connection.execute(WRITE, &[&platform, &company, &project, &json])?;
    Ok(())
}

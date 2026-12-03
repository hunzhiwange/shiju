use std::path::Path;

use anyhow::{Result, bail};
use postgres::GenericClient;
use rusqlite::{Connection, OptionalExtension, TransactionBehavior, params};
use vw_api_transport::{ProjectScope, TenantScope};

use super::{ProjectStore, ProjectStoreProvider, scope_params};

const DEFAULT_PREFIX: &str = "ISSUE";

pub(super) const TASK_NUMBER_SCHEMA: &str = "
CREATE TABLE IF NOT EXISTS project_task_prefixes (
    platform_id TEXT NOT NULL,
    company_id TEXT NOT NULL,
    project_id TEXT NOT NULL,
    prefix TEXT NOT NULL,
    PRIMARY KEY (platform_id, company_id, project_id),
    UNIQUE (platform_id, company_id, prefix),
    FOREIGN KEY (platform_id, company_id, project_id)
        REFERENCES projects(platform_id, company_id, project_id) ON DELETE CASCADE
);

CREATE TABLE IF NOT EXISTS project_task_sequences (
    platform_id TEXT NOT NULL,
    company_id TEXT NOT NULL,
    prefix TEXT NOT NULL,
    last_number BIGINT NOT NULL,
    PRIMARY KEY (platform_id, company_id, prefix)
);
";

pub(super) fn normalize_task_prefix(value: &str) -> Result<Option<String>> {
    if value.trim().is_empty() {
        return Ok(None);
    }
    let bytes = value.as_bytes();
    if !bytes.first().is_some_and(u8::is_ascii_uppercase)
        || !bytes.last().is_some_and(u8::is_ascii_alphanumeric)
        || !value
            .bytes()
            .all(|byte| matches!(byte, b'A'..=b'Z' | b'0'..=b'9' | b'-' | b'_' | b'.'))
    {
        bail!(
            "task prefix must start with an uppercase English letter, end with a letter or digit, and contain only uppercase English letters, digits, '-', '_', or '.'"
        );
    }
    if value == DEFAULT_PREFIX {
        bail!("ISSUE is reserved for projects without a task prefix");
    }
    Ok(Some(value.to_owned()))
}

impl ProjectStore {
    pub fn task_prefix(&self, scope: &ProjectScope) -> Result<Option<String>> {
        match &self.provider {
            ProjectStoreProvider::Sqlite(database) => {
                read_sqlite(&database.connect_sqlite()?, scope)
            }
            ProjectStoreProvider::Postgres(store) => store.task_prefix(scope),
        }
    }

    /// The bootstrap pool stores task data separately but uses the same tenant numbering.
    pub fn next_task_number_for_directory(
        &self,
        tenant: &TenantScope,
        directory: &Path,
    ) -> Result<String> {
        let directory = directory.canonicalize()?;
        let project = self
            .list(tenant)?
            .into_iter()
            .filter_map(|project| {
                std::iter::once(&project.worktree)
                    .chain(project.sandboxes.iter())
                    .filter_map(|root| Path::new(root).canonicalize().ok())
                    .filter(|root| directory.starts_with(root))
                    .map(|root| root.components().count())
                    .max()
                    .map(|depth| (depth, project.id))
            })
            .max()
            .map(|(_, id)| ProjectScope::new(tenant.clone(), id.into()))
            .transpose()?;
        match &self.provider {
            ProjectStoreProvider::Sqlite(database) => {
                database.with_sqlite_transaction(TransactionBehavior::Immediate, |tx| {
                    let prefix =
                        project.as_ref().map(|scope| read_sqlite(tx, scope)).transpose()?.flatten();
                    allocate_sqlite(tx, tenant, prefix.as_deref())
                })
            }
            ProjectStoreProvider::Postgres(store) => {
                store.next_task_number(tenant, project.as_ref())
            }
        }
    }
}

pub fn read_sqlite(conn: &Connection, scope: &ProjectScope) -> Result<Option<String>> {
    Ok(conn
        .query_row(
            "SELECT prefix FROM project_task_prefixes
         WHERE platform_id = ?1 AND company_id = ?2 AND project_id = ?3",
            scope_params(scope),
            |row| row.get(0),
        )
        .optional()?)
}

pub fn read_postgres(
    conn: &mut impl GenericClient,
    scope: &ProjectScope,
) -> Result<Option<String>> {
    let (platform, company, project) = scope_params(scope);
    conn.query_opt(
        "SELECT prefix FROM project_task_prefixes
         WHERE platform_id = $1 AND company_id = $2 AND project_id = $3",
        &[&platform, &company, &project],
    )?
    .map(|row| Ok(row.try_get(0)?))
    .transpose()
}

pub(super) fn set_sqlite(conn: &Connection, scope: &ProjectScope, prefix: &str) -> Result<()> {
    let (platform, company, project) = scope_params(scope);
    let inserted = conn.execute(
        "INSERT INTO project_task_prefixes (platform_id, company_id, project_id, prefix)
         VALUES (?1, ?2, ?3, ?4) ON CONFLICT DO NOTHING",
        params![platform, company, project, prefix],
    )?;
    if inserted == 0 {
        check_existing(read_sqlite(conn, scope)?.as_deref(), prefix)?;
    }
    Ok(())
}

pub(super) fn set_postgres(
    conn: &mut impl GenericClient,
    scope: &ProjectScope,
    prefix: &str,
) -> Result<()> {
    let (platform, company, project) = scope_params(scope);
    let inserted = conn.execute(
        "INSERT INTO project_task_prefixes (platform_id, company_id, project_id, prefix)
         VALUES ($1, $2, $3, $4) ON CONFLICT DO NOTHING",
        &[&platform, &company, &project, &prefix],
    )?;
    if inserted == 0 {
        check_existing(read_postgres(conn, scope)?.as_deref(), prefix)?;
    }
    Ok(())
}

fn check_existing(existing: Option<&str>, prefix: &str) -> Result<()> {
    match existing {
        Some(existing) if existing == prefix => Ok(()),
        Some(_) => bail!("the project task prefix cannot be changed"),
        None => bail!("the task prefix is already in use"),
    }
}

pub fn allocate_sqlite(
    conn: &Connection,
    tenant: &TenantScope,
    prefix: Option<&str>,
) -> Result<String> {
    let prefix = prefix.unwrap_or(DEFAULT_PREFIX);
    let number: i64 = conn.query_row(
        "INSERT INTO project_task_sequences (platform_id, company_id, prefix, last_number)
         VALUES (?1, ?2, ?3, 1)
         ON CONFLICT (platform_id, company_id, prefix)
         DO UPDATE SET last_number = project_task_sequences.last_number + 1
         RETURNING last_number",
        params![tenant.platform_id().as_ref(), tenant.company_id().as_ref(), prefix],
        |row| row.get(0),
    )?;
    Ok(format!("{prefix}-{number}"))
}

pub fn allocate_postgres(
    conn: &mut impl GenericClient,
    tenant: &TenantScope,
    prefix: Option<&str>,
) -> Result<String> {
    let prefix = prefix.unwrap_or(DEFAULT_PREFIX);
    let number: i64 = conn
        .query_one(
            "INSERT INTO project_task_sequences (platform_id, company_id, prefix, last_number)
         VALUES ($1, $2, $3, 1)
         ON CONFLICT (platform_id, company_id, prefix)
         DO UPDATE SET last_number = project_task_sequences.last_number + 1
         RETURNING last_number",
            &[&tenant.platform_id().as_ref(), &tenant.company_id().as_ref(), &prefix],
        )?
        .try_get(0)?;
    Ok(format!("{prefix}-{number}"))
}

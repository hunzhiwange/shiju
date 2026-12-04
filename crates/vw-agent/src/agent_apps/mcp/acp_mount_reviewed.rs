use super::*;
use crate::model_relay::{RelayBinding, RelayIdentity};
use acp_client::ApprovalValidity;
use agent_acp::mount_store::MountRecord;
use agent_app_services::mcp::{McpCatalogStore, reviewed_stdio::ReviewedProjectStdio};
use agent_database::run_sync_database;
use std::{path::Path, sync::Arc, time::Instant};
use vw_api_transport::ProjectScope;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ReviewedStdioSource {
    Project,
    Mounted,
}

pub(crate) struct ReviewedStdioMount {
    pub(crate) source: ReviewedStdioSource,
    pub(crate) server: McpServer,
    pub(crate) review: Arc<ReviewedProjectStdio>,
    // Share the current check across discovery, approval issuance and dispatch.
    pub(crate) current: Arc<dyn Fn() -> bool + Send + Sync>,
}

impl ReviewedStdioMount {
    pub(crate) fn guard(&self, approval: ApprovalValidity) -> ApprovalValidity {
        let current = self.current.clone();
        Box::new(move || current() && approval())
    }
}

const MAX_REVIEWED_STDIO_SERVICES: usize = 16;

#[derive(Clone, Copy)]
enum SelectionMode {
    Single,
    List,
    Preflight { require_owned_session: bool },
}

impl SelectionMode {
    fn limit(self) -> usize {
        match self {
            Self::Single => 1,
            Self::List | Self::Preflight { .. } => MAX_REVIEWED_STDIO_SERVICES,
        }
    }
}

/// Resolve the current session's committed reference or an explicit project selection.
pub(crate) async fn reviewed_linux_stdio(
    launch: Arc<RelayBinding>,
    cwd: &Path,
    project_selected: &[McpServer],
) -> anyhow::Result<Option<ReviewedStdioMount>> {
    let mut services =
        resolve_for_session(launch, cwd, project_selected, SelectionMode::Single).await?;
    Ok(services.pop())
}

/// Resolve project and session selections for one projection. Every returned
/// service shares a validity check for the full set of reviewed revisions.
pub(crate) async fn reviewed_linux_stdio_list(
    launch: Arc<RelayBinding>,
    cwd: &Path,
    project_selected: &[McpServer],
) -> anyhow::Result<Vec<ReviewedStdioMount>> {
    resolve_for_session(launch, cwd, project_selected, SelectionMode::List).await
}

/// Check the host's selection before any model discovery, without issuing a relay or starting tools.
pub(crate) async fn preflight_reviewed_linux_stdio(
    owner: ProjectScope,
    session: &str,
    cwd: &Path,
    project_selected: &[McpServer],
    require_owned_session: bool,
) -> anyhow::Result<()> {
    resolve_for_owner(
        owner, session, cwd, project_selected, SelectionMode::Preflight { require_owned_session }, || true,
    ).await?;
    Ok(())
}

/// Recheck the exact launch selection before preparing a model against the live catalog.
pub(crate) async fn preflight_reviewed_linux_stdio_launch(
    identity: &RelayIdentity,
    cwd: &Path,
    project_selected: &[McpServer],
) -> anyhow::Result<()> {
    resolve_for_launch(
        identity, cwd, project_selected, SelectionMode::Preflight { require_owned_session: false },
        || true,
    ).await?;
    Ok(())
}

async fn resolve_for_session(
    launch: Arc<RelayBinding>,
    cwd: &Path,
    project_selected: &[McpServer],
    mode: SelectionMode,
) -> anyhow::Result<Vec<ReviewedStdioMount>> {
    resolve_for_launch(launch.identity(), cwd, project_selected, mode, {
        let launch = Arc::clone(&launch);
        move || {
            !launch.cancelled().is_cancelled()
                && launch.expires().is_none_or(|expiry| Instant::now() < expiry)
        }
    }).await
}

async fn resolve_for_launch(
    identity: &RelayIdentity,
    cwd: &Path,
    project_selected: &[McpServer],
    mode: SelectionMode,
    launch_current: impl Fn() -> bool + Send + Sync + 'static,
) -> anyhow::Result<Vec<ReviewedStdioMount>> {
    let owner = ProjectScope::new(identity.tenant.clone(), identity.project.as_str().into())?;
    let Some(context) = crate::tools::current_tool_use_context() else {
        return resolve(owner, project_selected, mode, launch_current, || Ok(None));
    };
    let session = context.session();
    let Some((session_scope, adapter)) = identity.session.rsplit_once(':') else {
        anyhow::bail!("Invalid reviewed MCP relay owner");
    };
    anyhow::ensure!(
        !adapter.is_empty()
            && session_scope
                .rsplit_once(":acp-source-")
                .is_some_and(|(bound, generation)| bound == session && !generation.is_empty())
            && context.tenant_scope() == identity.tenant,
        "Reviewed MCP relay belongs to another session"
    );
    resolve_for_owner(owner, session, cwd, project_selected, mode, launch_current).await
}

async fn resolve_for_owner(
    owner: ProjectScope,
    session: &str,
    cwd: &Path,
    project_selected: &[McpServer],
    mode: SelectionMode,
    launch_current: impl Fn() -> bool + Send + Sync + 'static,
) -> anyhow::Result<Vec<ReviewedStdioMount>> {
    let scope = SessionScope::new(owner.tenant_scope().clone(), cwd)?;
    let owns_session = owns_reviewed_session(&owner, session, &scope)?;
    anyhow::ensure!(
        owns_session || !matches!(mode, SelectionMode::Preflight { require_owned_session: true }),
        "Reviewed MCP gateway session ownership is unavailable"
    );
    let read = agent_acp::mount_store::reader(&scope, session).await;
    // A project-only launch can precede publication of the native session.
    resolve(owner, project_selected, mode, launch_current, move || {
        let record = read()?;
        if !owns_session && record.is_some() {
            return Err(BackendError::InvalidRequest(
                "Cannot establish reviewed MCP session ownership".into(),
            ));
        }
        Ok(record)
    })
}

pub(crate) fn verify_reviewed_gateway_session(
    owner: &ProjectScope,
    session: &str,
    cwd: &Path,
) -> anyhow::Result<()> {
    let scope = SessionScope::new(owner.tenant_scope().clone(), cwd)?;
    anyhow::ensure!(
        owns_reviewed_session(owner, session, &scope)?,
        "Reviewed MCP gateway session ownership is unavailable"
    );
    Ok(())
}

fn owns_reviewed_session(
    owner: &ProjectScope,
    session: &str,
    scope: &SessionScope,
) -> anyhow::Result<bool> {
    let record_scope = run_sync_database(|| {
        session_store::ui_store::load_agent_session_strict(
            owner.tenant_scope(),
            owner.project_id().as_ref(),
            session,
        )
    })?;
    if let Some(record) = &record_scope {
        anyhow::ensure!(
            record.id == session
                && record.project_id == owner.project_id().as_ref()
                && Path::new(&record.directory).canonicalize()? == scope.directory(),
            "Reviewed MCP session ownership mismatch"
        );
    }
    Ok(record_scope.is_some())
}

struct ReviewedSelection {
    server: McpServer,
    proof: Arc<ReviewedProjectStdio>,
    mount: Option<McpCatalogMount>,
}

fn resolve(
    owner: ProjectScope,
    project_selected: &[McpServer],
    mode: SelectionMode,
    launch_current: impl Fn() -> bool + Send + Sync + 'static,
    read: impl Fn() -> Result<Option<MountRecord>, BackendError> + Send + Sync + 'static,
) -> anyhow::Result<Vec<ReviewedStdioMount>> {
    anyhow::ensure!(
        project_selected.len() <= mode.limit(),
        "Too many reviewed project MCP selections"
    );
    let committed = read()?;
    let refs = committed.as_ref().map(|record| record.mcp_catalog.as_slice()).unwrap_or_default();
    if refs.is_empty() && project_selected.is_empty() {
        return Ok(Vec::new());
    }
    let mut names = HashSet::new();
    for server in project_selected {
        let name = mcp_client::server_name(server);
        anyhow::ensure!(
            names.insert(name)
                && committed.as_ref().is_none_or(|record| !record.has_mcp_name(name)),
            "Reviewed MCP name conflicts across project and session selections"
        );
    }
    for mount in refs {
        anyhow::ensure!(names.insert(mount.record.id.0.as_str()), "Duplicate reviewed MCP name");
    }
    let database = GlobalDatabase::for_home(&crate::global::paths().home)?;
    let load = |error| anyhow::anyhow!("reviewed MCP selection: {error:?}");
    let store = run_sync_database(|| McpCatalogStore::new(database).map_err(load))?;
    let mut selections = Vec::new();
    for mount in refs {
        let reviewed = run_sync_database(|| {
            store.reviewed_mounted_stdio(&owner, mount).map_or_else(
                |error| match error {
                    vw_api_mcp_management::McpFailureCode::NotFound
                    | vw_api_mcp_management::McpFailureCode::PermissionDenied
                    | vw_api_mcp_management::McpFailureCode::StaleRevision
                        if !matches!(mode, SelectionMode::Preflight { .. }) => Ok(None),
                    error => Err(load(error)),
                },
                |service| Ok(Some(service)),
            )
        })?;
        if let Some((proof, server)) = reviewed {
            anyhow::ensure!(
                selections.len() + project_selected.len() < mode.limit(),
                "Too many reviewed MCP selections"
            );
            selections.push(ReviewedSelection {
                server: McpServer::Stdio(server),
                proof: Arc::new(proof),
                mount: Some(mount.clone()),
            });
        }
    }
    for server in project_selected {
        let proof = run_sync_database(|| {
            store.reviewed_project_stdio(&owner, std::slice::from_ref(server)).map_err(load)
        })?;
        selections.push(ReviewedSelection {
            server: server.clone(),
            proof: Arc::new(proof),
            mount: None,
        });
    }
    if selections.is_empty() {
        return Ok(Vec::new());
    }

    let mount_revision = committed.as_ref().map(|record| record.revision);
    let pin_mount_revision = !matches!(mode, SelectionMode::Single)
        || selections.iter().any(|selection| selection.mount.is_some());
    let pins: Vec<_> = selections
        .iter()
        .map(|selection| {
            (
                mcp_client::server_name(&selection.server).to_owned(),
                selection.mount.clone(),
                selection.proof.clone(),
            )
        })
        .collect();
    let current = Arc::new(move || {
        if !launch_current() {
            return false;
        }
        let Ok(record) = read() else { return false };
        if pin_mount_revision && record.as_ref().map(|record| record.revision) != mount_revision {
            return false;
        }
        let same_selections = pins.iter().all(|(name, mount, _)| match mount {
            Some(mount) => record.as_ref().is_some_and(|record| {
                record.mcp_catalog.iter().filter(|entry| &entry.record.id.0 == name).eq([mount])
            }),
            None => record.as_ref().is_none_or(|record| !record.has_mcp_name(name)),
        });
        same_selections
            && run_sync_database(|| {
                Ok(pins
                    .iter()
                    .all(|(_, _, proof)| proof.is_current(&store, &owner).unwrap_or(false)))
            })
            .unwrap_or(false)
    });
    anyhow::ensure!(current(), "Reviewed MCP selection was revoked");
    Ok(selections
        .into_iter()
        .map(|selection| ReviewedStdioMount {
            source: if selection.mount.is_some() {
                ReviewedStdioSource::Mounted
            } else {
                ReviewedStdioSource::Project
            },
            server: selection.server,
            review: selection.proof,
            current: current.clone(),
        })
        .collect())
}

#[cfg(test)]
#[path = "acp_mount_reviewed_tests.rs"]
mod tests;

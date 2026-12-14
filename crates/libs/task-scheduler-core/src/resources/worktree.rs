use anyhow::{Result, bail};
use async_trait::async_trait;
use serde_json::Value;
use vw_api_task::TaskPoolWorktreeSlotDto;
use vw_api_transport::id::TaskId;

use crate::domain::ResourceId;
use crate::resource_kind::ResourceKind;
use crate::resources::{AcquireResourceRequest, ResourceLease, ResourceProvider};
use project_types as project;
use task_worktree_pool::TaskWorktreePoolService;

#[derive(Clone)]
pub struct WorktreeResourceProvider {
    pool: TaskWorktreePoolService,
    project: project::Info,
}

impl WorktreeResourceProvider {
    pub fn new(pool: TaskWorktreePoolService, project: project::Info) -> Self {
        Self { pool, project }
    }

    #[cfg(test)]
    pub(crate) fn pool(&self) -> &TaskWorktreePoolService {
        &self.pool
    }
}

#[async_trait]
impl ResourceProvider for WorktreeResourceProvider {
    async fn acquire(&self, request: AcquireResourceRequest) -> Result<Option<ResourceLease>> {
        let desk = self
            .pool
            .bind_run(&self.project, &request.task_id, request.holder_id.as_str(), None)
            .await?;
        Ok(Some(lease_from_desk(request, desk)?))
    }

    async fn release(&self, lease: &ResourceLease) -> Result<()> {
        validate_worktree_lease(lease)?;
        if !self
            .pool
            .finish_run(&self.project, &lease.task_id, lease.holder_id.as_str(), None)
            .await?
        {
            bail!("worktree lease is not active for task: {}", lease.task_id.as_ref());
        }
        Ok(())
    }

    async fn recycle(&self, lease: &ResourceLease, taint_reason: Option<String>) -> Result<()> {
        validate_worktree_lease(lease)?;
        if !self
            .pool
            .finish_run(&self.project, &lease.task_id, lease.holder_id.as_str(), taint_reason)
            .await?
        {
            bail!("worktree lease is not active for task: {}", lease.task_id.as_ref());
        }
        Ok(())
    }
}

pub(super) fn lease_from_desk(
    request: AcquireResourceRequest,
    desk: TaskPoolWorktreeSlotDto,
) -> Result<ResourceLease> {
    Ok(ResourceLease {
        resource_kind: ResourceKind::WorkerSlot,
        resource_id: ResourceId::new(desk.id)?,
        holder_id: request.holder_id,
        task_id: leased_task_id(desk.leased_task_id, &request.task_id)?,
        metadata_json: Value::Null,
    })
}

fn leased_task_id(desk_task_id: Option<TaskId>, request_task_id: &TaskId) -> Result<TaskId> {
    match desk_task_id {
        Some(task_id) if task_id == *request_task_id => Ok(task_id),
        Some(task_id) => {
            bail!(
                "task desk leased task mismatch: requested {}, got {}",
                request_task_id.as_ref(),
                task_id.as_ref()
            )
        }
        None => bail!("task desk pool returned a desk without a leased task"),
    }
}

fn validate_worktree_lease(lease: &ResourceLease) -> Result<()> {
    if lease.resource_kind != ResourceKind::WorkerSlot {
        bail!("resource lease is not a worktree lease");
    }
    Ok(())
}

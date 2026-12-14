use vw_api_task::{
    TaskPlanRunRequest, TaskPlanRunStatusResponse, TaskPlanRunStreamEventDto,
    TaskPoolWorktreeAcquireRequest, TaskPoolWorktreeAcquireResponse,
    TaskPoolWorktreeMaintenanceRequest, TaskPoolWorktreeMaintenanceResponse,
    TaskPoolWorktreeMergeLockRequest, TaskPoolWorktreeMergeLockResponse,
    TaskPoolWorktreeMergeUnlockRequest, TaskPoolWorktreeMergeUnlockResponse,
    TaskPoolWorktreeRecycleRequest, TaskPoolWorktreeRecycleResponse,
    TaskPoolWorktreeReleaseRequest, TaskPoolWorktreeReleaseResponse,
    TaskPoolWorktreeSlotRecycleRequest, TaskPoolWorktreeSlotRecycleResponse,
    TaskPoolWorktreeSnapshotRequest, TaskPoolWorktreeSnapshotResponse,
};

use super::GatewayClient;

impl GatewayClient {
    pub async fn task_plan_run_stream_stop(&self, request_id: &str) -> Result<bool, String> {
        gateway_task_pool::GatewayTaskPoolClient::new(self.transport().clone())
            .task_plan_run_stream_stop(request_id)
            .await
    }

    pub async fn stream_task_plan_run(
        endpoint: &crate::endpoint::GatewayEndpoint,
        body: &TaskPlanRunRequest,
        on_event: impl FnMut(TaskPlanRunStreamEventDto) -> bool,
    ) -> Result<(), String> {
        gateway_task_pool::GatewayTaskPoolClient::stream_task_plan_run(endpoint, body, on_event).await
    }

    pub async fn stream_task_plan_run_with_result(
        endpoint: &crate::endpoint::GatewayEndpoint,
        body: &TaskPlanRunRequest,
        on_event: impl FnMut(crate::stream::GatewayStreamEvent<TaskPlanRunStreamEventDto>) -> bool,
    ) -> Result<crate::stream::GatewayStreamAttemptResult, String> {
        gateway_task_pool::GatewayTaskPoolClient::stream_task_plan_run_with_result(
            endpoint, body, on_event,
        )
        .await
    }

    pub async fn stream_task_plan_run_resumable(
        endpoint: &crate::endpoint::GatewayEndpoint,
        body: &TaskPlanRunRequest,
        resume: &crate::stream::GatewayStreamResume,
        on_event: impl FnMut(crate::stream::GatewayStreamEvent<TaskPlanRunStreamEventDto>) -> bool,
    ) -> Result<crate::stream::GatewayStreamAttemptResult, String> {
        gateway_task_pool::GatewayTaskPoolClient::stream_task_plan_run_resumable(
            endpoint, body, resume, on_event,
        )
        .await
    }

    pub async fn task_plan_run_status(
        &self,
        task_id: &str,
    ) -> Result<TaskPlanRunStatusResponse, String> {
        gateway_task_pool::GatewayTaskPoolClient::new(self.transport().clone())
            .task_plan_run_status(task_id)
            .await
    }

    pub async fn task_plan_run_stop(
        &self,
        task_id: &str,
    ) -> Result<TaskPlanRunStatusResponse, String> {
        gateway_task_pool::GatewayTaskPoolClient::new(self.transport().clone())
            .task_plan_run_stop(task_id)
            .await
    }

    pub async fn task_pool_worktree_snapshot(
        &self,
        request: &TaskPoolWorktreeSnapshotRequest,
    ) -> Result<TaskPoolWorktreeSnapshotResponse, String> {
        gateway_task_pool::GatewayTaskPoolClient::new(self.transport().clone())
            .task_pool_worktree_snapshot(request)
            .await
    }

    pub async fn task_pool_worktree_maintain(
        &self,
        request: &TaskPoolWorktreeMaintenanceRequest,
    ) -> Result<TaskPoolWorktreeMaintenanceResponse, String> {
        gateway_task_pool::GatewayTaskPoolClient::new(self.transport().clone())
            .task_pool_worktree_maintain(request)
            .await
    }

    pub async fn task_pool_worktree_acquire(
        &self,
        request: &TaskPoolWorktreeAcquireRequest,
    ) -> Result<TaskPoolWorktreeAcquireResponse, String> {
        gateway_task_pool::GatewayTaskPoolClient::new(self.transport().clone())
            .task_pool_worktree_acquire(request)
            .await
    }

    pub async fn task_pool_worktree_release(
        &self,
        request: &TaskPoolWorktreeReleaseRequest,
    ) -> Result<TaskPoolWorktreeReleaseResponse, String> {
        gateway_task_pool::GatewayTaskPoolClient::new(self.transport().clone())
            .task_pool_worktree_release(request)
            .await
    }

    pub async fn task_pool_worktree_recycle(
        &self,
        request: &TaskPoolWorktreeRecycleRequest,
    ) -> Result<TaskPoolWorktreeRecycleResponse, String> {
        gateway_task_pool::GatewayTaskPoolClient::new(self.transport().clone())
            .task_pool_worktree_recycle(request)
            .await
    }

    pub async fn task_pool_worktree_slot_recycle(
        &self,
        request: &TaskPoolWorktreeSlotRecycleRequest,
    ) -> Result<TaskPoolWorktreeSlotRecycleResponse, String> {
        gateway_task_pool::GatewayTaskPoolClient::new(self.transport().clone())
            .task_pool_worktree_slot_recycle(request)
            .await
    }

    pub async fn task_pool_worktree_merge_lock(
        &self,
        request: &TaskPoolWorktreeMergeLockRequest,
    ) -> Result<TaskPoolWorktreeMergeLockResponse, String> {
        gateway_task_pool::GatewayTaskPoolClient::new(self.transport().clone())
            .task_pool_worktree_merge_lock(request)
            .await
    }

    pub async fn task_pool_worktree_merge_unlock(
        &self,
        request: &TaskPoolWorktreeMergeUnlockRequest,
    ) -> Result<TaskPoolWorktreeMergeUnlockResponse, String> {
        gateway_task_pool::GatewayTaskPoolClient::new(self.transport().clone())
            .task_pool_worktree_merge_unlock(request)
            .await
    }
}

#[cfg(test)]
#[path = "task_pool_api_tests.rs"]
mod task_pool_api_tests;

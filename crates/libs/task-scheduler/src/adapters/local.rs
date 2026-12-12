use vw_api_transport::common::TimestampMs;

use task_scheduler_core::domain::{RunId, TaskId};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LocalDispatchRequest {
    pub task_id: TaskId,
    pub run_id: RunId,
    pub requested_at_ms: TimestampMs,
}

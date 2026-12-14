mod error;
pub use error::TaskLifecycleError;

pub mod builtin;
pub mod registry;
pub mod store;

pub use builtin::{
    DEFAULT_TASK_LIFECYCLE_WORKFLOW_ID, built_in_workflow_by_id, built_in_workflows,
    is_built_in_workflow_id,
};
pub use registry::TaskLifecycleRegistry;

#[cfg(test)]
#[path = "registry_tests.rs"]
mod registry_tests;

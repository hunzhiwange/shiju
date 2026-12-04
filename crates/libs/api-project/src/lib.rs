//! 项目实体与项目级操作协议。

pub mod project;
pub use project::*;
pub use project_types::{
    ProjectAccess, ProjectAccessResponse, ProjectVisibility, UpdateProjectAccessRequest,
    WorkProjectPriority, WorkProjectProperties, WorkProjectPropertyChange, WorkProjectStatus,
};

#[cfg(test)]
mod project_tests;

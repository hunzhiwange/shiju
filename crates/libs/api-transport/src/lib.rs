pub mod common;
pub mod error;
pub mod id;

pub use common::*;
pub use error::*;
pub use id::*;

#[cfg(test)]
mod common_tests;
#[cfg(test)]
mod error_tests;
#[cfg(test)]
mod id_tests;

pub const LOCAL_PROJECT_ID: &str = "desktop-local";

pub fn local_settings_project(project: Option<&str>) -> &str {
    project.filter(|id| !id.trim().is_empty()).unwrap_or(LOCAL_PROJECT_ID)
}

pub const LOCAL_HOST_ID: &str = "desktop-local";

pub fn local_project_id() -> ProjectId {
    LOCAL_PROJECT_ID.into()
}

pub fn local_host_id() -> String {
    LOCAL_HOST_ID.into()
}

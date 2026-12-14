pub mod content_search;
pub mod external_directory;
pub mod file_edit;
pub mod file_read;
pub mod file_write;
pub mod glob;
pub mod glob_search;
pub mod grep;
pub mod image_asset_read;
pub mod pdf_read;

pub trait FileToolHost: tool_context::host::ContextHost {
    fn session_skill_allows_read(
        path: &std::path::Path, security: &agent_security::SecurityPolicy,
    ) -> bool;
    fn skill_directories() -> impl std::future::Future<Output = Vec<String>> + tool_context::host::HostFuture;
}

#[cfg(test)]
mod host_migration_30_tests;

#[cfg(test)]
mod host_migration_34_tests;

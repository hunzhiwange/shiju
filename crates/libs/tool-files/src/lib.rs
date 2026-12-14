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

async fn commit_direct_write(
    path: &std::path::Path,
    before: Option<String>,
    content: String,
) -> anyhow::Result<()> {
    use std::io::Write;
    use tool_types::{FileState, record_committed_file_delta};

    // A create must not overwrite a concurrent addition, and an update must
    // not silently recreate a file deleted since the snapshot check.
    let target = path.to_owned();
    let existed = before.is_some();
    let written = tokio::task::spawn_blocking(move || {
        let mut output = std::fs::OpenOptions::new()
            .write(true)
            .create_new(!existed)
            .truncate(existed)
            .open(target)?;
        output.write_all(content.as_bytes())?;
        Ok::<_, std::io::Error>(content)
    })
    .await?
    .map_err(|error| anyhow::anyhow!("Failed to write file: {error}"))?;

    record_committed_file_delta(
        path,
        before.map_or(FileState::Missing, FileState::Text),
        None,
        FileState::Text(written),
    );
    Ok(())
}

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

#[cfg(test)]
mod committed_write_tests;

use std::path::Path;

use app_workspace_paths::{PathError, WorkspaceArea, WorkspaceDirectory};
use vw_api_workspace_memory::DailyMemoryFilename;

pub fn read_daily_memory_file(
    authorized_host: &str,
    executor_host: &str,
    home: &Path,
    workspace_root: &Path,
    filename: &DailyMemoryFilename,
) -> Result<Option<String>, PathError> {
    let Some(directory) = WorkspaceDirectory::open(
        authorized_host,
        executor_host,
        home,
        workspace_root,
        WorkspaceArea::OpenClawMemory,
        false,
    )?
    else {
        return Ok(None);
    };
    directory.read(filename.as_str())
}

pub fn write_daily_memory_file(
    authorized_host: &str,
    executor_host: &str,
    home: &Path,
    workspace_root: &Path,
    filename: &DailyMemoryFilename,
    content: &str,
) -> Result<(), PathError> {
    let directory = WorkspaceDirectory::open(
        authorized_host,
        executor_host,
        home,
        workspace_root,
        WorkspaceArea::OpenClawMemory,
        true,
    )?
    .ok_or(PathError::Io)?;
    directory.write(filename.as_str(), content)
}

pub fn delete_daily_memory_file(
    authorized_host: &str,
    executor_host: &str,
    home: &Path,
    workspace_root: &Path,
    filename: &DailyMemoryFilename,
) -> Result<(), PathError> {
    let Some(directory) = WorkspaceDirectory::open(
        authorized_host,
        executor_host,
        home,
        workspace_root,
        WorkspaceArea::OpenClawMemory,
        false,
    )?
    else {
        return Ok(());
    };
    directory.delete(filename.as_str())
}

use std::path::Path;

use app_workspace_paths::{PathError, WorkspaceArea, WorkspaceDirectory};
use vw_api_workspace_memory::WorkspaceFilename;

pub fn read_workspace_file(
    authorized_host: &str,
    executor_host: &str,
    home: &Path,
    workspace_root: &Path,
    filename: WorkspaceFilename,
) -> Result<Option<String>, PathError> {
    let Some(directory) = WorkspaceDirectory::open(
        authorized_host,
        executor_host,
        home,
        workspace_root,
        WorkspaceArea::OpenClawWorkspace,
        false,
    )?
    else {
        return Ok(None);
    };
    directory.read(filename.as_str())
}

pub fn write_workspace_file(
    authorized_host: &str,
    executor_host: &str,
    home: &Path,
    workspace_root: &Path,
    filename: WorkspaceFilename,
    content: &str,
) -> Result<(), PathError> {
    let directory = WorkspaceDirectory::open(
        authorized_host,
        executor_host,
        home,
        workspace_root,
        WorkspaceArea::OpenClawWorkspace,
        true,
    )?
    .ok_or(PathError::Io)?;
    directory.write(filename.as_str(), content)
}

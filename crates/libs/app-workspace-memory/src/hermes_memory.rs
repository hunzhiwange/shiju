use app_workspace_paths::{PathError, WorkspaceArea, WorkspaceDirectory};
use std::path::Path;
use vw_api_hermes_memory::{HermesMemoryKind, HermesMemoryResponse};

#[derive(Debug)]
pub struct HermesMemory {
    directory: Option<WorkspaceDirectory>,
    path: std::path::PathBuf,
}

impl HermesMemory {
    pub fn open(
        authorized_host: &str,
        executor_host: &str,
        home: &Path,
        resolved_root: &Path,
        create: bool,
    ) -> Result<Self, PathError> {
        Ok(Self {
            path: resolved_root.join("memories"),
            directory: WorkspaceDirectory::open(
                authorized_host,
                executor_host,
                home,
                resolved_root,
                WorkspaceArea::HermesMemories,
                create,
            )?,
        })
    }

    pub fn read_memory(&self, kind: HermesMemoryKind) -> Result<HermesMemoryResponse, PathError> {
        let content = match &self.directory {
            Some(directory) => directory.read(filename(kind))?,
            None => None,
        };
        Ok(HermesMemoryResponse {
            kind,
            path: Some(self.path.join(filename(kind)).to_string_lossy().into_owned()),
            exists: content.is_some(),
            content: content.unwrap_or_default(),
        })
    }

    pub fn write_memory(&self, kind: HermesMemoryKind, content: &str) -> Result<(), PathError> {
        self.directory.as_ref().ok_or(PathError::Io)?.write(filename(kind), content)
    }
}

fn filename(kind: HermesMemoryKind) -> &'static str {
    match kind {
        HermesMemoryKind::Memory => "MEMORY.md",
        HermesMemoryKind::User => "USER.md",
    }
}

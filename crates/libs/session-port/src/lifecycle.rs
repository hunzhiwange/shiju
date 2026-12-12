use std::{fmt, io};
use std::path::{Path, PathBuf};
use vw_api_transport::id::TenantScope;
use permission_types as permission_next;
use session_info as session;
use message_types as message;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SessionScope {
    tenant: TenantScope,
    directory: PathBuf,
}

impl SessionScope {
    pub fn new(tenant: TenantScope, directory: impl AsRef<Path>) -> Result<Self, LifecycleError> {
        let directory = directory.as_ref().to_path_buf();
        if !directory.is_absolute() {
            return Err(LifecycleError::DirectoryMustBeAbsolute { directory });
        }

        let canonical = std::fs::canonicalize(&directory).map_err(|source| {
            LifecycleError::DirectoryUnavailable { directory: directory.clone(), source }
        })?;
        let metadata = std::fs::metadata(&canonical).map_err(|source| {
            LifecycleError::DirectoryUnavailable { directory: canonical.clone(), source }
        })?;
        if !metadata.is_dir() {
            return Err(LifecycleError::DirectoryNotDirectory { directory: canonical });
        }

        Ok(Self { tenant, directory: canonical })
    }

    pub fn tenant(&self) -> &TenantScope {
        &self.tenant
    }

    pub fn directory(&self) -> &Path {
        &self.directory
    }
}

#[derive(Debug, Clone)]
pub struct CreateSessionInput {
    pub scope: SessionScope,
    pub parent_id: Option<String>,
    pub title: Option<String>,
    pub permission: Option<permission_next::Ruleset>,
}

#[derive(Debug, Clone)]
pub struct SessionSnapshot {
    pub info: session::Info,
    pub history: Vec<message::WithParts>,
    #[cfg(not(target_arch = "wasm32"))]
    pub dynamic_tools: Option<crate::PersistedDynamicTools>,
}

#[derive(Debug)]
pub enum LifecycleError {
    DirectoryMustBeAbsolute {
        directory: PathBuf,
    },
    DirectoryUnavailable {
        directory: PathBuf,
        source: io::Error,
    },
    DirectoryNotDirectory {
        directory: PathBuf,
    },
    Project(project_types::Error),
    Session(session::Error),
    SessionNotFound {
        session_id: String,
    },
    SessionOwnershipMismatch {
        session_id: String,
        expected_directory: PathBuf,
        actual_directory: PathBuf,
        expected_project_id: String,
        actual_project_id: String,
    },
}

impl fmt::Display for LifecycleError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::DirectoryMustBeAbsolute { directory } => {
                write!(f, "session directory must be absolute: {}", directory.display())
            }
            Self::DirectoryUnavailable { directory, source } => {
                write!(f, "session directory is unavailable ({}): {source}", directory.display())
            }
            Self::DirectoryNotDirectory { directory } => {
                write!(f, "session directory is not a directory: {}", directory.display())
            }
            Self::Project(error) => write!(f, "session project resolution failed: {error}"),
            Self::Session(error) => write!(f, "native session operation failed: {error}"),
            Self::SessionNotFound { session_id } => {
                write!(f, "session not found in the requested tenant scope: {session_id}")
            }
            Self::SessionOwnershipMismatch {
                session_id,
                expected_directory,
                actual_directory,
                expected_project_id,
                actual_project_id,
            } => write!(
                f,
                "session {session_id} does not belong to directory {} and project {expected_project_id} (recorded directory: {}, project: {actual_project_id})",
                expected_directory.display(),
                actual_directory.display()
            ),
        }
    }
}

impl std::error::Error for LifecycleError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::DirectoryUnavailable { source, .. } => Some(source),
            Self::Project(error) => Some(error),
            Self::Session(error) => Some(error),
            _ => None,
        }
    }
}

impl From<project_types::Error> for LifecycleError {
    fn from(value: project_types::Error) -> Self {
        Self::Project(value)
    }
}

impl From<session::Error> for LifecycleError {
    fn from(value: session::Error) -> Self {
        Self::Session(value)
    }
}

#[cfg(test)]
#[path = "lifecycle_tests.rs"]
mod lifecycle_tests;

use super::write_guard::{AppWriteGuard, FilePrivacy, PreparedWrite, WriteError};
use base64::{Engine as _, engine::general_purpose::URL_SAFE_NO_PAD};
use sha2::{Digest, Sha256};
use std::{collections::HashSet, ffi::OsStr};

pub struct FileRevision {
    pub directory: usize,
    pub source: std::ffi::OsString,
    pub before: Option<String>,
    pub after: Option<String>,
}
pub fn digest(bytes: &[u8]) -> String {
    URL_SAFE_NO_PAD.encode(Sha256::digest(bytes))
}

pub trait FilePatch {
    fn apply(&self, before: Option<&[u8]>) -> Result<Option<Vec<u8>>, WriteError>;
}
impl<F: Fn(Option<&[u8]>) -> Result<Vec<u8>, WriteError>> FilePatch for F {
    fn apply(&self, before: Option<&[u8]>) -> Result<Option<Vec<u8>>, WriteError> {
        self(before).map(Some)
    }
}
pub struct WholeFile {
    expected: Option<String>,
    after: Option<Vec<u8>>,
}
impl WholeFile {
    pub fn new(before: Option<&[u8]>, after: Option<Vec<u8>>) -> Self {
        Self { expected: before.map(digest), after }
    }
}
impl FilePatch for WholeFile {
    fn apply(&self, before: Option<&[u8]>) -> Result<Option<Vec<u8>>, WriteError> {
        if before.map(digest) != self.expected {
            return Err(WriteError::Conflict);
        }
        Ok(self.after.clone())
    }
}
pub type Patch<'a> = &'a dyn FilePatch;

pub struct FileChange<'a> {
    pub name: &'a OsStr,
    pub privacy: FilePrivacy,
    pub patch: Patch<'a>,
}

pub struct StagedBatch<'a> {
    pub writes: Vec<PreparedWrite<'a>>,
    pub revisions: Vec<FileRevision>,
}
impl StagedBatch<'_> {
    pub fn len(&self) -> usize {
        self.writes.len()
    }
    pub fn is_empty(&self) -> bool {
        self.writes.is_empty()
    }
    pub fn publish(self) -> Result<(), WriteError> {
        for write in self.writes {
            write.commit()?;
        }
        Ok(())
    }
}
impl AppWriteGuard {
    pub fn stage<'a>(
        &'a mut self,
        changes: &[FileChange<'_>],
    ) -> Result<StagedBatch<'a>, WriteError> {
        let mut names = HashSet::new();
        for change in changes {
            if !names.insert(change.name) {
                return Err(WriteError::InvalidResource);
            }
        }
        let mut plans = Vec::with_capacity(changes.len());
        for change in changes {
            let before = self.read(change.name)?;
            let after = change.patch.apply(before.as_deref())?;
            if after.as_ref().is_some_and(|bytes| bytes.len() > 1024 * 1024) {
                return Err(WriteError::InvalidResource);
            }
            if before != after {
                let revision = FileRevision {
                    directory: self.resolve(change.name)?.0,
                    source: change.name.to_owned(),
                    before: before.as_deref().map(digest),
                    after: after.as_deref().map(digest),
                };
                plans.push((change, after, revision));
            }
        }
        let mut writes = Vec::with_capacity(plans.len());
        let mut revisions = Vec::with_capacity(plans.len());
        for (change, bytes, revision) in plans {
            let mut write =
                self.stage_one(change.name, bytes.as_deref().unwrap_or_default(), change.privacy)?;
            write.delete = bytes.is_none();
            writes.push(write);
            revisions.push(revision);
        }
        Ok(StagedBatch { writes, revisions })
    }
}

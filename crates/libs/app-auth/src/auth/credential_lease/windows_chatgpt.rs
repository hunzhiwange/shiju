//! ChatGPT OAuth material under the gateway process user's private DACL.
use super::super::credential_file::{ChatGptCredential, INVALID_MATERIAL, MAX_BYTES};
use config_runtime_paths::windows_private_dir::{
    DirectoryGuard, open_credential_file, verify_credential_file,
};
use std::{
    fs::{self, File, TryLockError},
    io::{ErrorKind, Read, Write},
    path::{Path, PathBuf},
    sync::Mutex,
};

const UNAVAILABLE: &str = "official credential storage unavailable";

pub(super) struct ChatGptLease {
    path: PathBuf,
    lock: File,
    directories: Vec<DirectoryGuard>,
    write: Mutex<()>,
}

impl ChatGptLease {
    pub(super) fn open(
        root: &Path,
        root_guard: &DirectoryGuard,
        path: PathBuf,
        create: bool,
    ) -> Result<Self, String> {
        let parent = path.parent().ok_or(UNAVAILABLE)?;
        let relative = parent.strip_prefix(root).map_err(|_| UNAVAILABLE)?;
        let held_root = DirectoryGuard::open_private(root, false).map_err(|_| UNAVAILABLE)?;
        if held_root.identity().map_err(|_| UNAVAILABLE)?
            != root_guard.identity().map_err(|_| UNAVAILABLE)?
        {
            return Err(UNAVAILABLE.into());
        }
        let mut directories = vec![held_root];
        let mut directory = root.to_path_buf();
        for component in relative.components() {
            directory.push(component);
            directories
                .push(DirectoryGuard::open_private(&directory, create).map_err(|_| UNAVAILABLE)?);
        }
        // Use the verbatim path for tempfile's Win32 rename, including long scoped paths.
        let directory = fs::canonicalize(directory).map_err(|_| UNAVAILABLE)?;
        let path = directory.join(path.file_name().ok_or(UNAVAILABLE)?);
        let lock = open_credential_file(&path.with_extension("session-lock"), true)
            .map_err(|_| UNAVAILABLE)?;
        match lock.try_lock() {
            Ok(()) => Ok(Self { path, lock, directories, write: Mutex::new(()) }),
            Err(TryLockError::WouldBlock) => Err("official account is in use".into()),
            Err(TryLockError::Error(_)) => Err(UNAVAILABLE.into()),
        }
    }

    fn check(&self) -> Result<(), String> {
        for directory in &self.directories {
            directory.verify_private().map_err(|_| UNAVAILABLE)?;
        }
        verify_credential_file(&self.lock).map_err(|_| UNAVAILABLE.into())
    }

    fn open_material(&self) -> Result<Option<File>, String> {
        match open_credential_file(&self.path, false) {
            Ok(file) => Ok(Some(file)),
            Err(error) if error.kind() == ErrorKind::NotFound => Ok(None),
            Err(_) => Err(UNAVAILABLE.into()),
        }
    }

    pub(super) fn read(&self) -> Result<ChatGptCredential, String> {
        self.check()?;
        decode(self.open_material()?.ok_or("official account not found")?)
    }

    pub(super) fn save(&self, credential: &ChatGptCredential) -> Result<(), String> {
        let _write = self.write.lock().map_err(|_| UNAVAILABLE)?;
        self.check()?;
        validate(credential)?;
        let previous = self.open_material()?;
        if let Some(file) = &previous {
            let current = decode(file)?;
            if current.client_id != credential.client_id || current.subject != credential.subject {
                return Err("official account identity or representation changed".into());
            }
        }
        let bytes = serde_json::to_vec(credential).map_err(|_| INVALID_MATERIAL)?;
        if bytes.len() > MAX_BYTES {
            return Err(INVALID_MATERIAL.into());
        }
        let mut staged = tempfile::NamedTempFile::new_in(self.path.parent().ok_or(UNAVAILABLE)?)
            .map_err(|_| UNAVAILABLE)?;
        verify_credential_file(staged.as_file()).map_err(|_| UNAVAILABLE)?;
        staged
            .write_all(&bytes)
            .and_then(|_| staged.as_file().sync_all())
            .map_err(|_| UNAVAILABLE)?;
        self.check()?;
        verify_credential_file(staged.as_file()).map_err(|_| UNAVAILABLE)?;
        if let Some(previous) = previous {
            verify_credential_file(&previous).map_err(|_| UNAVAILABLE)?;
            // Windows requires closing this handle before the atomic replacement.
            drop(previous);
            staged.persist(&self.path).map_err(|_| UNAVAILABLE)?;
        } else {
            staged.persist_noclobber(&self.path).map_err(|_| UNAVAILABLE)?;
        }
        Ok(())
    }

    pub(super) fn remove(&self) -> Result<(), String> {
        let _write = self.write.lock().map_err(|_| UNAVAILABLE)?;
        self.check()?;
        if let Some(file) = self.open_material()? {
            drop(file);
            fs::remove_file(&self.path).map_err(|_| UNAVAILABLE)?;
        }
        Ok(())
    }
}

fn decode(file: impl Read) -> Result<ChatGptCredential, String> {
    let mut bytes = Vec::new();
    file.take((MAX_BYTES + 1) as u64).read_to_end(&mut bytes).map_err(|_| UNAVAILABLE)?;
    if bytes.len() > MAX_BYTES {
        return Err(INVALID_MATERIAL.into());
    }
    let credential = serde_json::from_slice(&bytes).map_err(|_| INVALID_MATERIAL)?;
    validate(&credential)?;
    Ok(credential)
}

fn validate(credential: &ChatGptCredential) -> Result<(), String> {
    if credential.client_id.is_empty() || credential.subject.is_empty() {
        return Err(INVALID_MATERIAL.into());
    }
    Ok(())
}

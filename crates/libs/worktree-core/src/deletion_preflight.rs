//! Read-only content verification for managed checkout deletion.
use super::{Error, registry};
use git2::{Index, Oid, Repository};
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use std::fs::OpenOptions;
use std::io::Read;
use std::path::Path;

fn invalid(error: impl std::fmt::Display) -> Error {
    Error::Invalid(error.to_string())
}

pub(super) struct Contents {
    pub fingerprint: String,
    pub has_changes: bool,
    pub has_ignored_files: bool,
    pub detached: bool,
}

pub(super) fn inspect(record: &registry::Record) -> Result<Contents, Error> {
    let repo = Repository::open(&record.directory).map_err(invalid)?;
    if repo.state() != git2::RepositoryState::Clean {
        return Err(invalid("In-progress Git operation prevents safe worktree deletion"));
    }
    let head = repo.head().map_err(invalid)?;
    let commit = head.peel_to_commit().map_err(invalid)?;
    let detached = repo.head_detached().map_err(invalid)?;
    let index_path = record.git_dir.join("index");
    let raw = std::fs::read(&index_path)?;
    let index = Index::open(&index_path).map_err(invalid)?;
    if index.has_conflicts() {
        return Err(invalid("Conflicted index prevents safe worktree deletion"));
    }
    let mut tracked = BTreeMap::new();
    for entry in index.iter() {
        std::str::from_utf8(&entry.path)
            .map_err(|_| invalid("Non-UTF-8 file path is unsupported"))?;
        if entry.mode == 0o160000 {
            return Err(invalid("Submodules prevent safe worktree deletion"));
        }
        if entry.flags_extended != 0 {
            return Err(invalid("Sparse or intent-to-add index prevents safe worktree deletion"));
        }
        tracked.insert(entry.path, (entry.mode, entry.id));
    }
    let mut working = BTreeMap::new();
    let mut has_ignored_files = false;
    visit(&repo, &record.directory, Path::new(""), &tracked, &mut working, &mut has_ignored_files)?;
    if std::fs::read(&index_path)? != raw {
        return Err(invalid("Index changed during deletion preflight"));
    }
    let head_tree = commit.tree().map_err(invalid)?;
    let staged = repo
        .diff_tree_to_index(Some(&head_tree), Some(&index), None)
        .map_err(invalid)?
        .deltas()
        .next()
        .is_some();
    let mut hash = Sha256::new();
    hash.update(commit.id().as_bytes());
    hash.update(Sha256::digest(raw));
    hash.update(Sha256::digest(head.name_bytes()));
    hash.update([detached as u8, has_ignored_files as u8]);
    for (path, (mode, oid)) in &working {
        hash.update((path.len() as u64).to_le_bytes());
        hash.update(path);
        hash.update(mode.to_le_bytes());
        hash.update(oid.as_bytes());
    }
    Ok(Contents {
        fingerprint: hex::encode(hash.finalize()),
        has_changes: staged || working != tracked,
        has_ignored_files,
        detached,
    })
}

fn visit(
    repo: &Repository,
    root: &Path,
    relative: &Path,
    tracked: &BTreeMap<Vec<u8>, (u32, Oid)>,
    working: &mut BTreeMap<Vec<u8>, (u32, Oid)>,
    has_ignored_files: &mut bool,
) -> Result<(), Error> {
    for entry in std::fs::read_dir(root.join(relative))? {
        let entry = entry?;
        let path = relative.join(entry.file_name());
        if relative.as_os_str().is_empty() && entry.file_name() == ".git" {
            continue;
        }
        // Inspect symlinks without following them and protect nested repositories.
        let metadata = std::fs::symlink_metadata(entry.path())?;
        if metadata.is_dir() {
            if entry.path().join(".git").symlink_metadata().is_ok()
                || (entry.path().join("HEAD").is_file()
                    && entry.path().join("objects").is_dir()
                    && entry.path().join("refs").is_dir())
            {
                return Err(invalid("Nested Git repository prevents safe worktree deletion"));
            }
            if repo.status_should_ignore(&path).map_err(invalid)? {
                *has_ignored_files = true;
            }
            visit(repo, root, &path, tracked, working, has_ignored_files)?;
            continue;
        }
        let path_text = path
            .to_str()
            .ok_or_else(|| invalid("Non-UTF-8 file path is unsupported"))?
            .replace(std::path::MAIN_SEPARATOR, "/");
        if !tracked.contains_key(path_text.as_bytes())
            && repo.status_should_ignore(&path).map_err(invalid)?
        {
            *has_ignored_files = true;
            continue;
        }
        let (data, mode) = if metadata.file_type().is_symlink() {
            (std::fs::read_link(entry.path())?.as_os_str().as_encoded_bytes().to_vec(), 0o120000)
        } else if metadata.is_file() {
            let mut options = OpenOptions::new();
            options.read(true);
            #[cfg(unix)]
            {
                use std::os::unix::fs::OpenOptionsExt;
                options.custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK);
            }
            let mut file = options.open(entry.path())?;
            if !file.metadata()?.is_file() {
                return Err(invalid("Entry changed during deletion preflight"));
            }
            let mut data = Vec::new();
            file.read_to_end(&mut data)?;
            #[cfg(unix)]
            let executable = {
                use std::os::unix::fs::PermissionsExt;
                metadata.permissions().mode() & 0o111 != 0
            };
            #[cfg(not(unix))]
            let executable =
                tracked.get(path_text.as_bytes()).is_some_and(|(mode, _)| *mode == 0o100755);
            (data, if executable { 0o100755 } else { 0o100644 })
        } else {
            return Err(invalid("Special filesystem entry prevents safe worktree deletion"));
        };
        let oid = Oid::hash_object(git2::ObjectType::Blob, &data).map_err(invalid)?;
        working.insert(path_text.into_bytes(), (mode, oid));
    }
    Ok(())
}

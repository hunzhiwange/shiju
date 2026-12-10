//! Private session directory leases. Sources stay live: validate before handing a view
//! to an executor and retain the lease until that executor has stopped using it.
use anyhow::{Result, bail, ensure};
use sha2::{Digest, Sha256};
use std::{
    collections::HashSet,
    fs,
    io::Read,
    path::{Path, PathBuf},
};
use acp_types::SessionSkillMount;
use config_skills::SkillSecurityConfig;

#[cfg(windows)]
mod windows;
#[cfg(windows)]
use windows::{DirectoryIdentity, ViewDirectory, directory_identity, private_directory};
#[cfg(not(windows))]
type DirectoryIdentity = (u64, u64);
#[cfg(not(windows))]
type ViewDirectory = tempfile::TempDir;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SessionSkillBinding {
    pub tenant: String,
    pub project: PathBuf,
    pub session: String,
    pub revision: u64,
}

struct Source {
    mount: SessionSkillMount,
    canonical: PathBuf,
    identity: DirectoryIdentity,
    digest: String,
}

/// Dropping a lease removes only its private directory and projection.
/// Replacements are prepared separately; callers swap leases only after success.
pub struct SessionSkillView {
    // Release the read locks before the private directory tries to remove its contents.
    #[cfg(windows)]
    projected_files: std::collections::HashMap<PathBuf, fs::File>,
    _directory: ViewDirectory,
    root: PathBuf,
    root_identity: DirectoryIdentity,
    #[cfg(windows)]
    project_identity: DirectoryIdentity,
    binding: SessionSkillBinding,
    sources: Vec<Source>,
    fingerprint: String,
}

#[cfg(not(windows))]
fn private_directory() -> Result<ViewDirectory> {
    let mut builder = tempfile::Builder::new();
    builder.prefix("shiju-session-skills-");
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        builder.permissions(fs::Permissions::from_mode(0o700));
    }
    Ok(builder.tempdir()?)
}

impl SessionSkillView {
    pub fn prepare(
        mut binding: SessionSkillBinding,
        mounts: &[SessionSkillMount],
        security: &SkillSecurityConfig,
    ) -> Result<Self> {
        ensure!(
            !binding.tenant.trim().is_empty() && !binding.session.trim().is_empty(),
            "missing session skill binding"
        );
        #[cfg(windows)]
        let project = windows::DirectoryGuard::open(&binding.project)?;
        binding.project = binding.project.canonicalize()?;
        ensure!(binding.project.is_dir(), "project must be a directory");
        #[cfg(windows)]
        let project_identity = project.identity()?;
        let directory = private_directory()?;
        let root = directory.path().join("skills");
        #[cfg(windows)]
        let stage = &root;
        #[cfg(not(windows))]
        let stage = directory.path().join("staging");
        fs::create_dir(&stage)?;
        #[cfg(windows)]
        let mut projected_files = std::collections::HashMap::new();
        let mut names = HashSet::new();
        let mut sources = Vec::new();
        for mount in mounts {
            mount.validate()?;
            ensure!(names.insert(mount.name.to_lowercase()), "duplicate skill mount name");
            #[cfg(windows)]
            windows::validate_file_name(mount.name.as_ref())?;
            let original = Path::new(&mount.path);
            #[cfg(windows)]
            let guard = windows::DirectoryGuard::open(original)?;
            #[cfg(windows)]
            let identity = guard.identity()?;
            #[cfg(not(windows))]
            let identity = directory_identity(original)?;
            let canonical = original.canonicalize()?;
            let before = tree_digest(&canonical)?;
            let source = Source { mount: mount.clone(), canonical, identity, digest: before };
            source.validate()?;
            let projected = stage.join(&mount.name);
            #[cfg(windows)]
            {
                windows::project(&source.canonical, &projected, &mut projected_files)?;
                ensure!(tree_digest(&projected)? == source.digest, "skill projection differs from source");
            }
            let audited = if cfg!(windows) { &projected } else { &source.canonical };
            ensure!(audited.join("SKILL.md").is_file(), "skill mount requires a native SKILL.md");
            ensure!(
                super::loader::load_skill_directory(
                    audited,
                    crate::types::SkillLoadMode::Full,
                    security,
                    true
                )?
                .is_some(),
                "disabled or invalid skill mount"
            );
            #[cfg(not(windows))]
            link_directory(&source.canonical, &projected)?;
            source.validate()?;
            sources.push(source);
        }
        sources.sort_by(|a, b| a.mount.name.cmp(&b.mount.name));
        // Length-prefixed structured encoding keeps collection and binding boundaries unambiguous.
        let entries: Vec<_> = sources
            .iter()
            .map(|source| (&source.mount.name, &source.canonical, &source.identity, &source.digest))
            .collect();
        #[cfg(windows)]
        let entries = (&project_identity, entries);
        let fingerprint = hex::encode(Sha256::digest(serde_json::to_vec(&(
            &binding.tenant,
            &binding.project,
            &binding.session,
            binding.revision,
            entries,
        ))?));
        let root_identity = directory_identity(&stage)?;
        #[cfg(not(windows))]
        fs::rename(&stage, &root)?;
        let view = Self {
            #[cfg(windows)]
            projected_files,
            _directory: directory,
            root,
            root_identity,
            #[cfg(windows)]
            project_identity,
            binding,
            sources,
            fingerprint,
        };
        view.validate()?;
        Ok(view)
    }

    /// Validate live sources immediately before passing this path to an executor.
    pub fn root(&self) -> &Path {
        &self.root
    }

    pub fn binding(&self) -> &SessionSkillBinding {
        &self.binding
    }
    pub fn fingerprint(&self) -> &str {
        &self.fingerprint
    }

    pub(crate) fn resolve_read_file(&self, path: &Path) -> Option<PathBuf> {
        if !path.is_absolute()
            || path.components().any(|component| component == std::path::Component::ParentDir)
        {
            return None;
        }
        let canonical = path.canonicalize().ok()?;
        #[cfg(windows)]
        let selected = (path.starts_with(&self.root)
            || self.root.canonicalize().is_ok_and(|root| path.starts_with(root)))
            && self.projected_files.contains_key(&canonical);
        #[cfg(not(windows))]
        let selected = self.sources.iter().any(|source| {
            let in_source = path.starts_with(&source.canonical)
                || path.starts_with(Path::new(&source.mount.path));
            let in_view = path.starts_with(self.root.join(&source.mount.name));
            (in_source || in_view) && canonical.starts_with(&source.canonical)
        });
        (selected && canonical.is_file()).then_some(canonical)
    }

    #[cfg(windows)]
    pub(crate) fn contains_projected_file(&self, path: &Path) -> bool {
        path.canonicalize().is_ok_and(|path| self.projected_files.contains_key(&path))
    }

    /// Publish a verified snapshot for a request-owned read-only adapter.
    #[cfg(unix)]
    pub fn snapshot(&self, destination: &Path) -> Result<()> {
        use std::os::unix::fs::DirBuilderExt;
        self.validate()?;
        fs::DirBuilder::new().mode(0o700).create(destination)?;
        for source in &self.sources {
            let copy = destination.join(&source.mount.name);
            copy_snapshot(&source.canonical, &copy)?;
            ensure!(tree_digest(&copy)? == source.digest, "skill snapshot differs from lease");
            restrict_snapshot(&copy)?;
        }
        self.validate()
    }

    #[cfg(windows)]
    pub fn snapshot(&self, destination: &Path) -> Result<()> {
        self.validate()?;
        fs::create_dir(destination)?;
        let mut files = std::collections::HashMap::new();
        for source in &self.sources {
            let copy = destination.join(&source.mount.name);
            windows::project(&self.root.join(&source.mount.name), &copy, &mut files)?;
            ensure!(tree_digest(&copy)? == source.digest, "skill snapshot differs from lease");
        }
        self.validate()
    }

    pub fn validate(&self) -> Result<()> {
        #[cfg(windows)]
        ensure!(
            directory_identity(&self.binding.project)? == self.project_identity,
            "skill project directory replaced"
        );
        ensure!(
            directory_identity(self.root())? == self.root_identity,
            "skill view directory replaced"
        );
        for source in &self.sources {
            source.validate()?;
            let projected = self.root().join(&source.mount.name);
            #[cfg(windows)]
            ensure!(tree_digest(&projected)? == source.digest, "skill view projection changed");
            #[cfg(not(windows))]
            {
                ensure!(
                    fs::symlink_metadata(&projected)?.file_type().is_symlink(),
                    "skill view link replaced"
                );
                ensure!(fs::read_link(projected)? == source.canonical, "skill view link changed");
            }
        }
        ensure!(
            fs::read_dir(self.root())?.collect::<std::io::Result<Vec<_>>>()?.len()
                == self.sources.len(),
            "skill view collection changed"
        );
        Ok(())
    }
}

impl Source {
    fn validate(&self) -> Result<()> {
        let original = Path::new(&self.mount.path);
        #[cfg(windows)]
        let guard = windows::DirectoryGuard::open(original)?;
        #[cfg(windows)]
        let identity = guard.identity()?;
        #[cfg(not(windows))]
        let identity = directory_identity(original)?;
        ensure!(
            identity == self.identity && original.canonicalize()? == self.canonical,
            "skill source identity changed"
        );
        ensure!(!crate::local::is_local_skill_disabled(&self.canonical), "skill source disabled");
        ensure!(tree_digest(&self.canonical)? == self.digest, "skill source content changed");
        Ok(())
    }
}

#[cfg(unix)]
fn directory_identity(path: &Path) -> Result<(u64, u64)> {
    use std::os::unix::fs::MetadataExt;
    let metadata = fs::symlink_metadata(path)?;
    ensure!(
        metadata.is_dir() && !metadata.file_type().is_symlink(),
        "skill source must be a real directory"
    );
    Ok((metadata.dev(), metadata.ino()))
}

#[cfg(not(any(unix, windows)))]
fn directory_identity(_path: &Path) -> Result<(u64, u64)> {
    bail!("safe session skill directory links are unsupported on this platform")
}

#[cfg(unix)]
fn link_directory(source: &Path, destination: &Path) -> Result<()> {
    std::os::unix::fs::symlink(source, destination)?;
    Ok(())
}
#[cfg(not(any(unix, windows)))]
fn link_directory(_source: &Path, _destination: &Path) -> Result<()> {
    bail!("safe session skill directory links are unsupported on this platform")
}

fn tree_digest(root: &Path) -> Result<String> {
    let mut hasher = Sha256::new();
    hash_tree(root, root, &mut hasher)?;
    Ok(hex::encode(hasher.finalize()))
}

fn hash_tree(root: &Path, path: &Path, hasher: &mut Sha256) -> Result<()> {
    let metadata = fs::symlink_metadata(path)?;
    #[cfg(windows)]
    windows::verify_ordinary(&metadata)?;
    // Conservatively reject even in-tree links: linked sources must not acquire
    // unaudited files through a later symlink replacement.
    ensure!(
        !metadata.file_type().is_symlink(),
        "symbolic links inside skill sources are unsupported"
    );
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        hasher.update(metadata.mode().to_le_bytes());
    }
    let relative = path.strip_prefix(root)?;
    let encoded = serde_json::to_vec(relative)?;
    hasher.update((encoded.len() as u64).to_le_bytes());
    hasher.update(encoded);
    if metadata.is_dir() {
        #[cfg(windows)]
        let _guard = windows::DirectoryGuard::open(path)?;
        hasher.update(b"directory");
        let mut children = fs::read_dir(path)?.collect::<std::io::Result<Vec<_>>>()?;
        children.sort_by_key(|entry| entry.file_name());
        hasher.update((children.len() as u64).to_le_bytes());
        for child in children {
            #[cfg(windows)]
            windows::validate_file_name(&child.file_name())?;
            hash_tree(root, &child.path(), hasher)?;
        }
    } else if metadata.is_file() {
        hasher.update(b"file");
        #[cfg(not(windows))]
        let mut file = {
            hasher.update(metadata.len().to_le_bytes());
            let mut options = fs::OpenOptions::new();
            options.read(true);
            #[cfg(unix)]
            {
                use std::os::unix::fs::OpenOptionsExt;
                options.custom_flags(libc::O_NOFOLLOW);
            }
            options.open(path)?
        };
        #[cfg(windows)]
        let mut file = {
            let file = windows::open_read_only(path)?;
            hasher.update(file.metadata()?.len().to_le_bytes());
            file
        };
        let mut buffer = [0; 8192];
        loop {
            let read = file.read(&mut buffer)?;
            if read == 0 {
                break;
            }
            hasher.update(&buffer[..read]);
        }
    } else {
        bail!("unsupported special file in skill source");
    }
    Ok(())
}


#[cfg(unix)]
fn copy_snapshot(source: &Path, destination: &Path) -> Result<()> {
    use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt};
    let metadata = fs::symlink_metadata(source)?;
    if metadata.is_dir() {
        fs::DirBuilder::new().mode(0o700).create(destination)?;
        for entry in fs::read_dir(source)? {
            let entry = entry?;
            copy_snapshot(&entry.path(), &destination.join(entry.file_name()))?;
        }
    } else {
        ensure!(metadata.is_file(), "invalid skill snapshot resource");
        let mut input = fs::OpenOptions::new().read(true).custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK).open(source)?;
        ensure!(input.metadata()?.is_file(), "invalid opened skill resource");
        let mut output = fs::OpenOptions::new().create_new(true).write(true).mode(0o600).open(destination)?;
        std::io::copy(&mut input, &mut output)?;
    }
    fs::set_permissions(destination, metadata.permissions())?;
    Ok(())
}

#[cfg(unix)]
fn restrict_snapshot(path: &Path) -> Result<()> {
    use std::os::unix::fs::PermissionsExt;
    if path.is_dir() {
        fs::set_permissions(path, fs::Permissions::from_mode(0o700))?;
        for entry in fs::read_dir(path)? {
            restrict_snapshot(&entry?.path())?;
        }
    } else {
        fs::set_permissions(path, fs::Permissions::from_mode(0o400))?;
    }
    Ok(())
}

use super::{rollout, state_db};
use app_config_write::write_guard::prepare_private_child;
use app_config_paths::open_beneath;
use app_session_core::source::SourceRegistry;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeSet,
    fs::File,
    io::{self, Read},
    os::unix::fs::MetadataExt,
    path::{Path, PathBuf},
};
use toml_edit::DocumentMut;
use {
    vw_api_external_session::ExternalSessionIdentity,
    vw_api_external_session::SessionProvider,
    vw_api_external_session::SessionSource,
    vw_api_transport::id::ProjectScope,
};

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct GenerationBinding {
    pub scope: ProjectScope,
    pub target_host: String,
    pub instance_id: String,
    pub codex_root: PathBuf,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct BackupEntry {
    pub source: PathBuf,
    pub image: String,
    pub wal: Option<String>,
    pub state_database: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct GenerationMeta {
    pub version: u32,
    pub binding: GenerationBinding,
    pub complete: bool,
    pub entries: Vec<BackupEntry>,
}

pub struct BackupGeneration {
    directory: File,
    meta: GenerationMeta,
}
impl BackupGeneration {
    pub fn inspect(path: &Path, binding: &GenerationBinding) -> io::Result<Option<GenerationMeta>> {
        let root = open(&binding.codex_root, true)?;
        if !root.metadata()?.is_dir() || std::fs::canonicalize(&binding.codex_root)? != binding.codex_root {
            return Err(invalid());
        }
        let directory = open(path, true)?;
        let permissions = directory.metadata()?;
        if !permissions.is_dir() || permissions.uid() != unsafe { libc::geteuid() } || permissions.mode() & 0o077 != 0 {
            return Err(invalid());
        }
        let Some(bytes) = read_child(&directory, "meta.json", 8 * 1024 * 1024)? else { return Ok(None); };
        let meta: GenerationMeta = serde_json::from_slice(&bytes).map_err(|_| invalid())?;
        if meta.version != 1 || &meta.binding != binding { return Err(invalid()); }
        Ok(Some(meta))
    }

    pub fn metadata(&self) -> &GenerationMeta {
        &self.meta
    }

    pub fn open(path: &Path, binding: GenerationBinding) -> io::Result<Self> {
        let root = open(&binding.codex_root, true)?;
        if std::fs::canonicalize(&binding.codex_root)? != binding.codex_root
            || !root.metadata()?.is_dir()
            || binding.target_host.trim().is_empty()
            || binding.instance_id.trim().is_empty()
        {
            return Err(invalid());
        }
        let directory = open(path, true)?;
        let permissions = directory.metadata()?;
        if permissions.uid() != unsafe { libc::geteuid() } || permissions.mode() & 0o077 != 0 {
            return Err(invalid());
        }
        let existing = read_child(&directory, "meta.json", 8 * 1024 * 1024)?;
        let meta = match existing {
            Some(bytes) => {
                let meta: GenerationMeta = serde_json::from_slice(&bytes).map_err(|_| invalid())?;
                if meta.version != 1 || meta.binding != binding {
                    return Err(invalid());
                }
                meta
            }
            None => GenerationMeta { version: 1, binding, complete: false, entries: Vec::new() },
        };
        let generation = Self { directory, meta };
        generation.persist()?;
        Ok(generation)
    }

    pub(super) fn same_directory(&self, other: &Self) -> io::Result<bool> {
        let a = self.directory.metadata()?;
        let b = other.directory.metadata()?;
        Ok((a.dev(), a.ino()) == (b.dev(), b.ino()))
    }

    fn persist(&self) -> io::Result<()> {
        let bytes = serde_json::to_vec(&self.meta).map_err(|_| invalid())?;
        if bytes.len() > 8 * 1024 * 1024 {
            return Err(invalid());
        }
        write_child(&self.directory, "meta.json", &bytes)
    }

    pub(super) fn backup(
        &mut self,
        path: &Path,
        bytes: &[u8],
        wal: Option<&[u8]>,
        database: bool,
    ) -> io::Result<()> {
        if self.meta.complete {
            return Err(invalid());
        }
        if let Some(entry) = self.meta.entries.iter().find(|entry| entry.source == path) {
            if entry.state_database != database {
                return Err(invalid());
            }
            self.verify_image(&entry.image)?;
            if let Some(wal) = &entry.wal {
                self.verify_image(wal)?;
            }
            return Ok(());
        }
        let image = self.image(bytes)?;
        let wal = wal.map(|bytes| self.image(bytes)).transpose()?;
        self.meta.entries.push(BackupEntry {
            source: path.to_owned(),
            image,
            wal,
            state_database: database,
        });
        if let Err(error) = self.persist() {
            self.meta.entries.pop();
            return Err(error);
        }
        Ok(())
    }
    fn image(&self, bytes: &[u8]) -> io::Result<String> {
        let name = format!("{}.image", hex::encode(Sha256::digest(bytes)));
        write_child(&self.directory, &name, bytes)?;
        Ok(name)
    }
    fn verify_image(&self, name: &str) -> io::Result<()> {
        self.read_image(name).map(|_| ())
    }
    pub(super) fn read_image(&self, name: &str) -> io::Result<Vec<u8>> {
        if name.len() != 70
            || !name.is_ascii()
            || !name.ends_with(".image")
            || !name[..64].bytes().all(|b| b.is_ascii_hexdigit())
        {
            return Err(invalid());
        }
        let bytes = read_child(&self.directory, name, 512 * 1024 * 1024)?.ok_or_else(invalid)?;
        if format!("{}.image", hex::encode(Sha256::digest(&bytes))) != name {
            return Err(invalid());
        }
        Ok(bytes)
    }
}

#[derive(Default)]
pub struct UnifyOutcome {
    pub migrated_rollouts: usize,
    pub migrated_state_rows: usize,
    pub skipped_reason: Option<&'static str>,
}

#[allow(clippy::too_many_arguments)]
pub fn migrate(
    registry: &SourceRegistry,
    generation: &mut BackupGeneration,
    enabled: bool,
    migrate_existing_requested: bool,
    live_config: &str,
    identities: &[ExternalSessionIdentity],
    database_paths: &[PathBuf],
    mut still_enabled: impl FnMut() -> io::Result<bool>,
    mut advanced: impl FnMut(),
) -> io::Result<UnifyOutcome> {
    let skip = |reason| Ok(UnifyOutcome { skipped_reason: Some(reason), ..Default::default() });
    if !enabled {
        return skip("unify_toggle_off");
    }
    if !migrate_existing_requested {
        return skip("stock_migration_not_requested");
    }
    let config = live_config.parse::<DocumentMut>().map_err(|_| invalid())?;
    if config.get("model_provider").and_then(|item| item.as_str()).map(str::trim) != Some("custom")
    {
        return skip("live_not_unified");
    }
    let sources = BTreeSet::from(["openai".to_owned()]);
    migrate_buckets(
        registry,
        generation,
        identities,
        database_paths,
        &sources,
        &mut still_enabled,
        &mut advanced,
    )
}

#[allow(clippy::too_many_arguments)]
pub fn migrate_buckets(
    registry: &SourceRegistry,
    generation: &mut BackupGeneration,
    identities: &[ExternalSessionIdentity],
    database_paths: &[PathBuf],
    sources: &BTreeSet<String>,
    mut still_enabled: impl FnMut() -> io::Result<bool>,
    mut advanced: impl FnMut(),
) -> io::Result<UnifyOutcome> {
    if generation.meta.complete {
        return Ok(UnifyOutcome { skipped_reason: Some("already_migrated"), ..Default::default() });
    }
    let binding = &generation.meta.binding;
    let mut threads = BTreeSet::new();
    for identity in identities {
        if identity.provider != SessionProvider::Codex
            || identity.scope != binding.scope
            || identity.target_host != binding.target_host
            || identity.instance_id != binding.instance_id
        {
            return Err(invalid());
        }
        let source = registry.resolve(identity)?;
        if matches!(&identity.source, SessionSource::File { .. })
            && !source.path().starts_with(&binding.codex_root)
        {
            return Err(invalid());
        }
        threads.insert(identity.session_id.0.clone());
    }
    let mut outcome = UnifyOutcome::default();
    for identity in identities {
        if !still_enabled()? {
            outcome.skipped_reason = Some("toggle_disabled_during_migration");
            return Ok(outcome);
        }
        if matches!(&identity.source, SessionSource::File { .. })
            && rollout::migrate(registry, identity, sources, "custom", |source, bytes| {
                generation.backup(source.path(), bytes, None, false)
            })?
        {
            outcome.migrated_rollouts += 1;
        }
        advanced();
    }
    for path in database_paths {
        if !still_enabled()? {
            outcome.skipped_reason = Some("toggle_disabled_during_migration");
            return Ok(outcome);
        }
        outcome.migrated_state_rows +=
            state_db::migrate(path, &threads, sources, "custom", |path, backup| {
                generation.backup(path, &backup.database, backup.wal.as_deref(), true)
            })?;
        advanced();
    }
    if still_enabled()? {
        generation.meta.complete = true;
        if let Err(error) = generation.persist() {
            generation.meta.complete = false;
            return Err(error);
        }
    } else {
        outcome.skipped_reason = Some("toggle_disabled_during_migration");
    }
    Ok(outcome)
}

fn open(path: &Path, directory: bool) -> io::Result<File> {
    open_beneath(Path::new("/"), path, directory).map_err(|_| invalid())
}
fn write_child(directory: &File, name: &str, bytes: &[u8]) -> io::Result<()> {
    prepare_private_child(directory, std::ffi::OsStr::new(name), bytes)
        .and_then(|staged| staged.commit())
        .map_err(|_| invalid())?;
    directory.sync_all()
}
fn read_child(directory: &File, name: &str, limit: u64) -> io::Result<Option<Vec<u8>>> {
    use std::os::fd::{AsRawFd, FromRawFd};
    let name = std::ffi::CString::new(name).map_err(|_| invalid())?;
    let fd = unsafe {
        libc::openat(
            directory.as_raw_fd(),
            name.as_ptr(),
            libc::O_RDONLY | libc::O_NOFOLLOW | libc::O_NONBLOCK | libc::O_CLOEXEC,
        )
    };
    if fd < 0 {
        let error = io::Error::last_os_error();
        return if error.kind() == io::ErrorKind::NotFound { Ok(None) } else { Err(error) };
    }
    let file = unsafe { File::from_raw_fd(fd) };
    if !file.metadata()?.is_file() {
        return Err(invalid());
    }
    let mut bytes = Vec::new();
    file.take(limit + 1).read_to_end(&mut bytes)?;
    if bytes.len() as u64 > limit {
        return Err(invalid());
    }
    Ok(Some(bytes))
}
fn invalid() -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, "invalid Codex history generation or binding")
}

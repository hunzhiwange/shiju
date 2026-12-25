use app_catalog::catalog::app_id_key;
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeMap,
    ffi::OsStr,
    fmt, fs,
    io::{self, Write},
    path::{Component, Path, PathBuf},
};
use vw_api_app_identity::AppId;

#[derive(Debug)]
pub enum RegistryError {
    InvalidPath,
    CommandMismatch,
    NotExecutable,
    ManagedAcpRuntime,
    Io(io::Error),
}

impl PartialEq for RegistryError {
    fn eq(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::InvalidPath, Self::InvalidPath)
            | (Self::CommandMismatch, Self::CommandMismatch)
            | (Self::NotExecutable, Self::NotExecutable)
            | (Self::ManagedAcpRuntime, Self::ManagedAcpRuntime) => true,
            (Self::Io(left), Self::Io(right)) => {
                left.kind() == right.kind() && left.to_string() == right.to_string()
            }
            _ => false,
        }
    }
}

impl Eq for RegistryError {}

impl fmt::Display for RegistryError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidPath => f.write_str("invalid native CLI path"),
            Self::CommandMismatch => f.write_str("executable name does not match target CLI"),
            Self::NotExecutable => f.write_str("target CLI executable is missing or not runnable"),
            Self::ManagedAcpRuntime => f.write_str("managed acp-runtime path cannot be registered"),
            Self::Io(error) => write!(f, "native CLI registry I/O error: {error}"),
        }
    }
}

impl std::error::Error for RegistryError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Io(error) => Some(error),
            _ => None,
        }
    }
}

impl From<io::Error> for RegistryError {
    fn from(error: io::Error) -> Self {
        Self::Io(error)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NativeCliRegistry {
    path: PathBuf,
}

impl NativeCliRegistry {
    pub fn new(path: impl Into<PathBuf>) -> Self {
        Self { path: path.into() }
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    pub fn resolve_candidate_executable(
        input: &Path,
        command: &str,
    ) -> Result<PathBuf, RegistryError> {
        resolve_candidate_executable(input, command)
    }

    pub fn get(&self, host_id: &str, app: AppId) -> Result<Option<PathBuf>, RegistryError> {
        get(&self.path, host_id, app)
    }

    pub fn set(&self, host_id: &str, app: AppId, executable: &Path) -> Result<(), RegistryError> {
        set(&self.path, host_id, app, executable)
    }

    pub fn remove(&self, host_id: &str, app: AppId) -> Result<bool, RegistryError> {
        remove(&self.path, host_id, app)
    }
}

#[derive(Debug, Default, Serialize, Deserialize)]
struct RegistryDocument {
    #[serde(default = "default_version")]
    version: u32,
    #[serde(default)]
    hosts: BTreeMap<String, BTreeMap<String, String>>,
}

const fn default_version() -> u32 {
    1
}

pub const fn cli_command_for(app: AppId) -> Option<&'static str> {
    match app {
        AppId::Claude => Some("claude"),
        AppId::ClaudeDesktop => None,
        AppId::Codex => Some("codex"),
        AppId::Gemini => Some("gemini"),
        AppId::GrokBuild => Some("grok"),
        AppId::OpenCode => Some("opencode"),
        AppId::OpenClaw => Some("openclaw"),
        AppId::Hermes => Some("hermes"),
        AppId::Pi => Some("pi"),
        AppId::Mcode => Some("mcode"),
        AppId::Kimi => Some("kimi"),
        AppId::Dsh => Some("dsh"),
        AppId::Agy => Some("agy"),
        AppId::Omp => Some("omp"),
        AppId::Aionrs => Some("aionrs"),
        AppId::Amp => Some("amp"),
        AppId::Auggie => Some("auggie"),
        AppId::Autohand => Some("autohand"),
        AppId::CodeBuddy => Some("codebuddy"),
        AppId::Copilot => Some("copilot"),
        AppId::CorustAgent => Some("corust-agent-acp"),
        AppId::CortexCode => Some("cortex"),
        AppId::Cursor => Some("cursor-agent"),
        AppId::DeepAgents => Some("deepagents-acp"),
        AppId::DimCode => Some("dim"),
        AppId::Dirac => Some("dirac"),
        AppId::Droid => Some("droid"),
        AppId::GlmAgent => Some("glm-acp-agent"),
        AppId::Goose => Some("goose"),
        AppId::Harn => Some("harn"),
        AppId::Iflow => Some("iflow"),
        AppId::Junie => Some("junie"),
        AppId::KiloCode => Some("kilo"),
        AppId::Kiro => Some("kiro-cli"),
        AppId::MiMoCode => Some("mimo"),
        AppId::Nova => Some("nova"),
        AppId::Poolside => Some("pool"),
        AppId::Qoder => Some("qoder"),
        AppId::Qwen => Some("qwen"),
        AppId::ShiJu => Some("shiju"),
        AppId::Sigit => Some("sigit"),
        AppId::Snow => Some("snow"),
        AppId::Stakpak => Some("stakpak"),
        AppId::Trae => Some("traecli"),
        AppId::Vibe => Some("vibe"),
        AppId::VtCode => Some("vtcode"),
    }
}

pub(crate) fn valid_command_token(command: &str) -> bool {
    !command.is_empty()
        && !matches!(command, "." | "..")
        && command.bytes().all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b))
}

pub(crate) fn has_acp_runtime_component(path: &Path) -> bool {
    path.components().any(|part| part.as_os_str().eq_ignore_ascii_case("acp-runtime"))
        || path
            .to_string_lossy()
            .split(['/', '\\'])
            .any(|part| part.eq_ignore_ascii_case("acp-runtime"))
}

pub(crate) fn has_parent_dir_segment(path: &Path) -> bool {
    path.components().any(|part| matches!(part, Component::ParentDir))
        || path.to_string_lossy().split(['/', '\\']).any(|part| part == "..")
}

pub(crate) fn matches_windows_command_name(file_name: &str, command: &str) -> bool {
    if file_name.eq_ignore_ascii_case(command) {
        return true;
    }
    [".exe", ".cmd", ".bat"].iter().any(|ext| {
        file_name.len() == command.len() + ext.len()
            && file_name.is_char_boundary(command.len())
            && file_name[..command.len()].eq_ignore_ascii_case(command)
            && file_name[command.len()..].eq_ignore_ascii_case(ext)
    })
}

pub(crate) fn matches_command_name(file_name: &OsStr, command: &str) -> bool {
    #[cfg(windows)]
    {
        file_name.to_str().is_some_and(|name| matches_windows_command_name(name, command))
    }
    #[cfg(not(windows))]
    {
        file_name == OsStr::new(command)
    }
}

pub(crate) fn validate_lexical_path(input: &Path) -> Result<PathBuf, RegistryError> {
    let bytes = input.as_os_str().as_encoded_bytes();
    if bytes.is_empty()
        || bytes.iter().any(|b| matches!(b, b'\0' | b'\r' | b'\n'))
        || !input.is_absolute()
        || has_parent_dir_segment(input)
    {
        return Err(RegistryError::InvalidPath);
    }
    if has_acp_runtime_component(input) {
        return Err(RegistryError::ManagedAcpRuntime);
    }
    let clean: PathBuf = input.components().collect();
    if !clean.is_absolute() {
        return Err(RegistryError::InvalidPath);
    }
    Ok(clean)
}

pub fn resolve_candidate_executable(input: &Path, command: &str) -> Result<PathBuf, RegistryError> {
    if !valid_command_token(command) {
        return Err(RegistryError::InvalidPath);
    }
    let clean = validate_lexical_path(input)?;
    let candidate = if fs::metadata(&clean).is_ok_and(|meta| meta.is_dir()) {
        #[cfg(windows)]
        {
            shell_command::windows_path::executable_candidates(
                Path::new(command),
                std::iter::once(clean.clone()),
                Some(".EXE;.CMD;.BAT"),
            )
            .next()
            .unwrap_or_else(|| clean.join(command))
        }
        #[cfg(not(windows))]
        {
            clean.join(command)
        }
    } else {
        let Some(file_name) = clean.file_name() else {
            return Err(RegistryError::InvalidPath);
        };
        match fs::symlink_metadata(&clean) {
            Ok(_) => {
                if !matches_command_name(file_name, command) {
                    return Err(RegistryError::CommandMismatch);
                }
            }
            Err(error) if error.kind() == io::ErrorKind::NotFound => {
                return Err(RegistryError::NotExecutable);
            }
            Err(error) if error.kind() == io::ErrorKind::PermissionDenied => {
                return Err(RegistryError::NotExecutable);
            }
            Err(error) => return Err(RegistryError::Io(error)),
        }
        clean
    };

    if has_acp_runtime_component(&candidate) {
        return Err(RegistryError::ManagedAcpRuntime);
    }
    let canonical = fs::canonicalize(&candidate).map_err(|_| RegistryError::NotExecutable)?;
    if has_acp_runtime_component(&canonical) {
        return Err(RegistryError::ManagedAcpRuntime);
    }
    let metadata = fs::metadata(&candidate).map_err(|_| RegistryError::NotExecutable)?;
    if !metadata.is_file() {
        return Err(RegistryError::NotExecutable);
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        if metadata.permissions().mode() & 0o111 == 0 {
            return Err(RegistryError::NotExecutable);
        }
    }
    #[cfg(windows)]
    {
        if !shell_command::windows_path::executable_candidate(&candidate) {
            return Err(RegistryError::NotExecutable);
        }
    }
    Ok(candidate)
}

fn validate_registry_target(registry_file: &Path, host_id: &str) -> Result<PathBuf, RegistryError> {
    if host_id.trim().is_empty() || host_id.contains('\0') {
        return Err(RegistryError::InvalidPath);
    }
    let clean = validate_lexical_path(registry_file)?;
    if clean.parent().is_none() || clean.file_name().is_none() {
        return Err(RegistryError::InvalidPath);
    }
    match fs::symlink_metadata(&clean) {
        Ok(metadata) if metadata.file_type().is_symlink() || metadata.is_dir() => {
            return Err(RegistryError::InvalidPath);
        }
        Ok(_) => {}
        Err(error) if error.kind() == io::ErrorKind::NotFound => {}
        Err(error) => return Err(RegistryError::Io(error)),
    }
    Ok(clean)
}

fn load_document(registry_file: &Path) -> Result<Option<RegistryDocument>, RegistryError> {
    let bytes = match fs::read(registry_file) {
        Ok(bytes) => bytes,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(RegistryError::Io(error)),
    };
    let doc: RegistryDocument = serde_json::from_slice(&bytes)
        .map_err(|error| RegistryError::Io(io::Error::new(io::ErrorKind::InvalidData, error)))?;
    Ok(Some(doc))
}

fn write_document_atomically(
    registry_file: &Path,
    document: &RegistryDocument,
) -> Result<(), RegistryError> {
    let parent = registry_file.parent().ok_or(RegistryError::InvalidPath)?;
    fs::create_dir_all(parent)?;
    let mut payload = serde_json::to_vec_pretty(document)
        .map_err(|error| RegistryError::Io(io::Error::new(io::ErrorKind::InvalidData, error)))?;
    payload.push(b'\n');

    let mut temp = tempfile::NamedTempFile::new_in(parent)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        temp.as_file().set_permissions(fs::Permissions::from_mode(0o600))?;
    }
    temp.write_all(&payload)?;
    temp.flush()?;
    temp.as_file().sync_all()?;
    temp.persist(registry_file).map_err(|error| RegistryError::Io(error.error))?;
    Ok(())
}

pub fn get(
    registry_file: &Path,
    host_id: &str,
    app: AppId,
) -> Result<Option<PathBuf>, RegistryError> {
    let command = cli_command_for(app).ok_or(RegistryError::InvalidPath)?;
    let clean_registry = validate_registry_target(registry_file, host_id)?;
    let Some(document) = load_document(&clean_registry)? else {
        return Ok(None);
    };
    let key = app_id_key(app);
    let Some(stored) = document.hosts.get(host_id).and_then(|apps| apps.get(&key)) else {
        return Ok(None);
    };
    let clean_entry = validate_lexical_path(Path::new(stored))?;
    let Some(file_name) = clean_entry.file_name() else {
        return Err(RegistryError::InvalidPath);
    };
    if !matches_command_name(file_name, command) {
        return Err(RegistryError::CommandMismatch);
    }
    Ok(Some(clean_entry))
}

pub fn set(
    registry_file: &Path,
    host_id: &str,
    app: AppId,
    executable: &Path,
) -> Result<(), RegistryError> {
    let command = cli_command_for(app).ok_or(RegistryError::InvalidPath)?;
    let clean_registry = validate_registry_target(registry_file, host_id)?;
    let resolved = resolve_candidate_executable(executable, command)?;
    let mut document = load_document(&clean_registry)?
        .unwrap_or(RegistryDocument { version: default_version(), hosts: BTreeMap::new() });
    document.version = default_version();
    document
        .hosts
        .entry(host_id.to_owned())
        .or_default()
        .insert(app_id_key(app), resolved.to_string_lossy().into_owned());
    write_document_atomically(&clean_registry, &document)
}

pub fn remove(registry_file: &Path, host_id: &str, app: AppId) -> Result<bool, RegistryError> {
    let _ = cli_command_for(app).ok_or(RegistryError::InvalidPath)?;
    let clean_registry = validate_registry_target(registry_file, host_id)?;
    let Some(mut document) = load_document(&clean_registry)? else {
        return Ok(false);
    };
    let key = app_id_key(app);
    let removed = if let Some(apps) = document.hosts.get_mut(host_id) {
        let existed = apps.remove(&key).is_some();
        if apps.is_empty() {
            document.hosts.remove(host_id);
        }
        existed
    } else {
        false
    };
    if !removed {
        return Ok(false);
    }
    document.version = default_version();
    write_document_atomically(&clean_registry, &document)?;
    Ok(true)
}

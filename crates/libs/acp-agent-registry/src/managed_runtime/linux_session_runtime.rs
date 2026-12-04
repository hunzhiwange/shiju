//! Binds a private launch tree to a currently installed, reviewed Linux release.

use super::{
    Stage,
    linux_profiles::{Profile, Reviewed, profile, sigit},
    linux_source_runtime, publish_linux_runtime, root,
};
use serde::Serialize;
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeMap,
    fs::{self, File, OpenOptions},
    io::{self, Read, Seek},
    os::unix::fs::{DirBuilderExt, MetadataExt, OpenOptionsExt},
    path::{Component, Path, PathBuf},
    sync::{LazyLock, Mutex},
};

/// Provider-owned, compiled release metadata. Session data never supplies this contract.
#[derive(Clone, serde::Deserialize, Serialize)]
pub struct LinuxRuntimeContract {
    pub revision: String,
    pub version: String,
    /// The GNU target triple for the selected manifest.
    pub target: String,
    /// The same relative path in the versioned install and the launch tree.
    pub entry: PathBuf,
    pub args: Vec<String>,
    /// An optional distinct wrapper for ordinary CLI-local launch.
    #[serde(default)]
    pub native: Option<LinuxRuntimeEntry>,
    /// Every file under each covered top-level path, including libraries and scripts.
    pub files: BTreeMap<PathBuf, LinuxRuntimeFile>,
}

#[derive(Clone, serde::Deserialize, Serialize)]
pub struct LinuxRuntimeEntry {
    pub entry: PathBuf,
    pub args: Vec<String>,
}

#[derive(Clone, serde::Deserialize, Serialize)]
pub struct LinuxRuntimeFile {
    pub sha256: String,
    pub executable: bool,
}

pub(super) type ContractForTarget = fn() -> Result<Option<LinuxRuntimeContract>, String>;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct DirectoryId(u64, u64);

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Installation {
    pub(super) directory: PathBuf,
    pub(super) identity: DirectoryId,
    contract_sha256: [u8; 32],
    recipe_identity: Option<[u8; 32]>,
}

#[derive(Clone, PartialEq, Eq)]
struct Binding {
    agent: String,
    source: Installation,
    launch_identity: DirectoryId,
    stage_identity: DirectoryId,
}

static ACTIVE: LazyLock<Mutex<BTreeMap<PathBuf, Binding>>> =
    LazyLock::new(|| Mutex::new(BTreeMap::new()));

/// A request-owned authorization to use the staged runtime. Drop revokes it.
pub struct LinuxRuntimeLease {
    command: PathBuf,
    args: Vec<String>,
}

impl LinuxRuntimeLease {
    pub fn command(&self) -> &Path {
        &self.command
    }

    pub fn args(&self) -> &[String] {
        &self.args
    }
}

impl Drop for LinuxRuntimeLease {
    fn drop(&mut self) {
        if let Ok(mut bindings) = ACTIVE.lock() {
            bindings.remove(&self.command);
        }
    }
}

fn session_data(path: &Path) -> bool {
    matches!(path.to_str(), Some("workspace" | "skills" | "config" | "state"))
}

fn relative_path(path: &Path) -> bool {
    !path.as_os_str().is_empty()
        && path.components().all(|part| matches!(part, Component::Normal(_)))
        && path.components().collect::<PathBuf>().as_os_str() == path.as_os_str()
}

pub(super) fn validate(contract: &LinuxRuntimeContract) -> Result<[u8; 32], String> {
    let revision = Path::new(&contract.revision);
    if !relative_path(revision)
        || revision.components().count() != 1
        || contract.version.trim().is_empty()
        || contract.target != format!("{}-unknown-linux-gnu", std::env::consts::ARCH)
        || !cfg!(all(target_env = "gnu", any(target_arch = "x86_64", target_arch = "aarch64")))
        || !contract.files.get(&contract.entry).is_some_and(|file| file.executable)
        || contract.args.iter().any(|arg| arg.contains('\0'))
        || contract.native.as_ref().is_some_and(|native| {
            native.entry == contract.entry
                || !contract.files.get(&native.entry).is_some_and(|file| file.executable)
                || native.args.iter().any(|arg| arg.contains('\0'))
        })
        || contract.files.iter().any(|(path, file)| {
            !relative_path(path)
                || path.iter().next().is_some_and(|name| session_data(Path::new(name)))
                || file.sha256.len() != 64
                || !file
                    .sha256
                    .bytes()
                    .all(|byte| byte.is_ascii_digit() || matches!(byte, b'a'..=b'f'))
        })
    {
        return Err("Invalid reviewed Linux session runtime contract".into());
    }
    let encoded = serde_json::to_vec(contract)
        .map_err(|_| "Cannot encode reviewed Linux runtime identity")?;
    Ok(Sha256::digest(encoded).into())
}

pub(super) fn directory_id(path: &Path, private: bool) -> Result<DirectoryId, String> {
    if !path.is_absolute() || path.canonicalize().ok().as_deref() != Some(path) {
        return Err("Linux runtime directory must have a canonical path".into());
    }
    let uid = unsafe { libc::geteuid() };
    let metadata = path.symlink_metadata().map_err(|_| "Cannot inspect Linux runtime directory")?;
    if private && (metadata.uid() != uid || metadata.mode() & 0o7777 != 0o700) {
        return Err("Linux launch directory must be private".into());
    }
    for ancestor in path.ancestors() {
        let meta =
            ancestor.symlink_metadata().map_err(|_| "Cannot inspect Linux runtime ancestor")?;
        if !meta.is_dir()
            || (meta.uid() != 0 && meta.uid() != uid)
            || (meta.mode() & 0o022 != 0 && (ancestor == path || meta.mode() & 0o1000 == 0))
        {
            return Err("Insecure Linux runtime directory ancestry".into());
        }
    }
    Ok(DirectoryId(metadata.dev(), metadata.ino()))
}

fn measured_file(path: &Path, executable: bool) -> Result<(File, String), String> {
    if path.canonicalize().ok().as_deref() != Some(path) {
        return Err("Reviewed Linux runtime file is missing or redirected".into());
    }
    let mut file = OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
        .open(path)
        .map_err(|_| "Cannot open reviewed Linux runtime file")?;
    let meta = file.metadata().map_err(|_| "Cannot inspect reviewed Linux runtime file")?;
    let uid = unsafe { libc::geteuid() };
    if !meta.is_file()
        || meta.nlink() != 1
        || (meta.uid() != 0 && meta.uid() != uid)
        || meta.mode() & 0o7022 != 0
        || (meta.mode() & 0o111 != 0) != executable
    {
        return Err("Invalid reviewed Linux runtime file metadata".into());
    }
    let mut digest = Sha256::new();
    let mut buffer = [0; 64 * 1024];
    loop {
        let size = file.read(&mut buffer).map_err(|_| "Cannot hash reviewed Linux runtime file")?;
        if size == 0 {
            break;
        }
        digest.update(&buffer[..size]);
    }
    let digest = hex::encode(digest.finalize());
    file.rewind().map_err(|_| "Cannot rewind reviewed Linux runtime file")?;
    Ok((file, digest))
}

pub(super) fn measure_file(path: &Path, executable: bool) -> Result<String, String> {
    measured_file(path, executable).map(|(_, digest)| digest)
}

pub(super) fn verified_file(path: &Path, expected: &LinuxRuntimeFile) -> Result<File, String> {
    let (file, digest) = measured_file(path, expected.executable)?;
    if digest != expected.sha256 {
        return Err("Reviewed Linux runtime file checksum mismatch".into());
    }
    Ok(file)
}

pub(super) fn verify_tree(
    root: &Path,
    contract: &LinuxRuntimeContract,
    stage: bool,
) -> Result<(), String> {
    fn visit(
        root: &Path,
        path: &Path,
        contract: &LinuxRuntimeContract,
        stage: bool,
    ) -> Result<(), String> {
        let relative = path.strip_prefix(root).map_err(|_| "Linux runtime path escaped root")?;
        if let Some(file) = contract.files.get(relative) {
            verified_file(path, file)?;
        } else {
            if !contract.files.keys().any(|file| file.starts_with(relative)) {
                return Err("Unexpected content in reviewed Linux runtime".into());
            }
            directory_id(path, stage)?;
            for item in path.read_dir().map_err(|_| "Cannot list reviewed Linux runtime")? {
                visit(
                    root,
                    &item.map_err(|_| "Cannot read Linux runtime entry")?.path(),
                    contract,
                    stage,
                )?;
            }
        }
        Ok(())
    }

    let prefixes: std::collections::BTreeSet<_> =
        contract.files.keys().filter_map(|file| file.iter().next()).collect();
    for prefix in &prefixes {
        visit(root, &root.join(prefix), contract, stage)?;
    }
    // The traversal rejects additions. Independently require every declared member.
    if !contract.files.keys().all(|file| root.join(file).is_file()) {
        return Err("Missing content in reviewed Linux runtime".into());
    }
    if stage {
        for item in root.read_dir().map_err(|_| "Cannot list Linux launch directory")? {
            let item = item.map_err(|_| "Cannot read Linux launch entry")?;
            let name = item.file_name();
            if !prefixes.contains(name.as_os_str())
                && !(session_data(Path::new(&name))
                    && item.file_type().is_ok_and(|kind| kind.is_dir()))
            {
                return Err("Unexpected content in Linux launch directory".into());
            }
        }
    }
    Ok(())
}

pub(super) struct Selection {
    reviewed: &'static Reviewed,
    pub(super) contract: LinuxRuntimeContract,
    source: Option<[u8; 32]>,
}

impl Selection {
    pub(super) fn from_source_recipe(
        reviewed: &'static Reviewed,
        recipe: &linux_source_runtime::LinuxSourceRecipe,
    ) -> Result<Option<Self>, String> {
        let Some(contract) = recipe.approved_contract()? else { return Ok(None) };
        Ok(Some(Self { reviewed, contract, source: Some(recipe.identity()?) }))
    }

    pub(super) fn installed(&self, root: &Path) -> Result<Option<Installation>, String> {
        let Some(mut installation) = installed(root, self.reviewed, &self.contract)? else {
            return Ok(None);
        };
        if let Some(recipe) = self.source {
            linux_source_runtime::verify_layout(&installation.directory, &self.contract)?;
            if directory_id(&installation.directory, false)? != installation.identity
                || root.canonicalize().ok().as_deref() != installation.directory.parent()
            {
                return Err("Reviewed Linux source installation changed during verification".into());
            }
            installation.recipe_identity = Some(recipe);
        }
        Ok(Some(installation))
    }
}

fn selected(agent: &str) -> Result<Option<Selection>, String> {
    selected_profile(profile(agent))
}

fn profile_for_revision(agent: &str, revision: Option<&std::ffi::OsStr>) -> Profile {
    if agent == "sigit"
        && let Some(release) = revision.and_then(sigit::profile_for_revision)
    {
        return release;
    }
    profile(agent)
}

fn profile_for_persistent_entry(agent: &str, command: &Path) -> Profile {
    let revision = command.parent().and_then(Path::parent).and_then(Path::file_name);
    profile_for_revision(agent, revision)
}

fn selected_profile(profile: Profile) -> Result<Option<Selection>, String> {
    let (reviewed, contract) = match profile {
        Profile::Derived { reviewed, runtime } => {
            if !reviewed.supports_current_target() {
                return Ok(None);
            }
            let Some(contract) = runtime()? else { return Ok(None) };
            (reviewed, contract)
        }
        Profile::SourceBuiltDerived { reviewed, recipe, .. } => {
            let Some(recipe) = linux_source_runtime::checked_recipe(reviewed, recipe)? else {
                return Ok(None);
            };
            return Selection::from_source_recipe(reviewed, &recipe);
        }
        _ => return Ok(None),
    };
    validate(&contract)?;
    Ok(Some(Selection { reviewed, contract, source: None }))
}

pub(super) fn installed(
    root: &Path,
    reviewed: &Reviewed,
    contract: &LinuxRuntimeContract,
) -> Result<Option<Installation>, String> {
    let discover = reviewed.discover_host.ok_or("Derived Linux runtime requires host discovery")?;
    if !super::installed_runtime_exists(&root.join(&contract.revision))? {
        return Ok(None);
    }
    let directory = root
        .canonicalize()
        .map_err(|_| "Cannot resolve Linux installation root")?
        .join(&contract.revision);
    let identity = directory_id(&directory, false)?;
    let (entry, args) =
        discover(root)?.ok_or("Installed Linux runtime has no verified host entry")?;
    if Path::new(&entry) != directory.join(&contract.entry) || args != contract.args {
        return Err("Discovered Linux installation differs from its reviewed contract".into());
    }
    verify_tree(&directory, contract, false)?;
    Ok(Some(Installation {
        directory,
        identity,
        contract_sha256: validate(contract)?,
        recipe_identity: None,
    }))
}

pub(super) fn supports(reviewed: &Reviewed, runtime: ContractForTarget) -> bool {
    reviewed.supports_current_target()
        && reviewed.discover_host.is_some()
        && runtime().is_ok_and(|value| value.is_some_and(|contract| validate(&contract).is_ok()))
}

fn verify_native_entry(
    source: &Installation,
    native: Option<&LinuxRuntimeEntry>,
    command: &Path,
    args: &[String],
) -> Result<(), String> {
    if !native.is_some_and(|native| {
        command == source.directory.join(&native.entry) && args == native.args
    }) {
        return Err("Invalid reviewed Linux native entry or arguments".into());
    }
    Ok(())
}

fn installed_native(
    root: &Path,
    selected: &Selection,
) -> Result<Option<(String, Vec<String>)>, String> {
    let Some(native) = &selected.contract.native else { return Ok(None) };
    let source = selected.installed(root)?;
    match ((selected.reviewed.discover)(root)?, source) {
        (Some((entry, args)), Some(source)) => {
            verify_native_entry(&source, Some(native), Path::new(&entry), &args)?;
            Ok(Some((entry, args)))
        }
        (None, None) => Ok(None),
        _ => Err("Linux native discovery differs from its reviewed installation".into()),
    }
}

fn installed_builtin_command(
    root: &Path,
    selected: &Selection,
) -> Result<Option<(String, Vec<String>)>, String> {
    if selected.contract.native.is_some() {
        return installed_native(root, selected);
    }
    // The host entry is the model-selection identity. Its discovery does not
    // authorize running it as a generic/native process.
    installed_host_command(root, selected)
}

pub(super) fn discover_builtin(agent: &str) -> Result<Option<(String, Vec<String>)>, String> {
    if agent == "sigit" {
        return discover_host(agent);
    }
    let Some(selected) = selected(agent)? else { return Ok(None) };
    installed_builtin_command(&root(agent)?, &selected)
}

pub(super) enum PersistentCheck {
    Installation,
    DirectLaunch,
}

fn verify_selected_persistent(
    root: &Path,
    selected: &Selection,
    command: &Path,
    args: &[String],
    check: PersistentCheck,
) -> Result<(), String> {
    let source = selected.installed(root)?.ok_or("Reviewed Linux runtime is not installed")?;
    let contract = &selected.contract;
    if matches!(check, PersistentCheck::Installation) && contract.native.is_none() {
        if command == source.directory.join(&contract.entry) && args == contract.args {
            return Ok(());
        }
        return Err("Invalid reviewed Linux host installation entry or arguments".into());
    }
    verify_native_entry(&source, contract.native.as_ref(), command, args)
}

pub(super) fn verify_persistent(
    agent: &str,
    command: &Path,
    args: &[String],
    check: PersistentCheck,
) -> Result<(), String> {
    verify_persistent_profile(
        profile_for_persistent_entry(agent, command), &root(agent)?, command, args, check,
    )
}

fn verify_persistent_profile(
    profile: Profile,
    runtime_root: &Path,
    command: &Path,
    args: &[String],
    check: PersistentCheck,
) -> Result<(), String> {
    let (reviewed, revision, source_recipe) = match profile {
        Profile::Derived { reviewed, runtime } => {
            let contract = runtime()?;
            if let Some(contract) = &contract {
                validate(contract)?;
            }
            (reviewed, contract.map(|contract| contract.revision), None)
        }
        Profile::SourceBuiltDerived { reviewed, recipe, .. } => {
            let recipe = linux_source_runtime::checked_recipe(reviewed, recipe)?;
            let revision = recipe.as_ref().map(|recipe| recipe.revision.clone());
            (reviewed, revision, recipe)
        }
        _ => return Err("No reviewed Linux session runtime profile".into()),
    };
    if let Some(revision) = revision {
        let directory = runtime_root.join(&revision);
        let canonical_root = runtime_root.canonicalize().ok();
        let owns = |path: &Path| {
            path.starts_with(&directory)
                || canonical_root
                    .as_ref()
                    .is_some_and(|root| path.starts_with(root.join(&revision)))
        };
        if owns(command) || command.canonicalize().ok().as_deref().is_some_and(owns) {
            let selected = match source_recipe {
                Some(recipe) => Selection::from_source_recipe(reviewed, &recipe)?,
                None => selected_profile(profile)?,
            }
            .ok_or("No reviewed Linux session runtime for this target")?;
            return verify_selected_persistent(runtime_root, &selected, command, args, check);
        }
    }
    (reviewed.verify_launch)(runtime_root, command, args)
}

fn installed_host_command(
    root: &Path,
    selected: &Selection,
) -> Result<Option<(String, Vec<String>)>, String> {
    let Some(installation) = selected.installed(root)? else { return Ok(None) };
    let entry = installation.directory.join(&selected.contract.entry);
    Ok(Some((
        entry.to_str().ok_or("Invalid reviewed Linux entry path")?.into(),
        selected.contract.args.clone(),
    )))
}

pub(super) fn discover_host(agent: &str) -> Result<Option<(String, Vec<String>)>, String> {
    let Some(selected) = selected(agent)? else { return Ok(None) };
    let root = root(agent)?;
    let entry = installed_host_command(&root, &selected)?;
    if entry.is_some() || agent != "sigit" || selected.contract.revision == sigit::READ_ONLY_REVISION {
        return Ok(entry);
    }
    if selected.contract.revision == sigit::UNIX_MCP_REVISION
        && let Some(skill_snapshot) = selected_profile(sigit::SKILL_SNAPSHOT_PROFILE)?
        && let Some(entry) = installed_host_command(&root, &skill_snapshot)?
    {
        return Ok(Some(entry));
    }
    if let Some(read_only) = selected_profile(sigit::READ_ONLY_PROFILE)? {
        return installed_host_command(&root, &read_only);
    }
    Ok(entry)
}

/// Verify the host entry for model/session selection without authorizing a
/// generic launch. The sandbox must launch the request's derived entry.
pub fn verify_reviewed_linux_host_entry(
    agent: &str,
    command: &str,
    args: &[String],
) -> Result<(), String> {
    verify_host_entry(agent, Path::new(command), Some(args))
}

/// Attest the exact persistent Auggie Node entry in one installation check.
/// The request host still derives and rechecks its private runtime for execution.
pub fn verify_auggie_linux_persistent_host_entry(
    command: &str,
    args: &[String],
) -> Result<(), String> {
    let selected = selected("auggie")?.ok_or("No installed reviewed Auggie Linux entry")?;
    verify_persistent_host_command(&root("auggie")?, &selected, Path::new(command), args)
}

fn verify_persistent_host_command(
    root: &Path,
    selected: &Selection,
    command: &Path,
    args: &[String],
) -> Result<(), String> {
    let directory = root
        .canonicalize()
        .map_err(|_| "Cannot resolve reviewed Auggie Linux installation root")?
        .join(&selected.contract.revision);
    let expected = directory.join(&selected.contract.entry);
    if command != expected
        || args != selected.contract.args
        || is_linux_session_runtime_entry("auggie", command)
    {
        return Err("Auggie Linux launch differs from the reviewed persistent entry".into());
    }
    let source = selected.installed(root)?.ok_or("No installed reviewed Auggie Linux entry")?;
    if source.directory != directory
        || directory_id(&directory, false)? != source.identity
        || command.canonicalize().ok().as_deref() != Some(expected.as_path())
    {
        return Err("Reviewed Auggie Linux entry changed during verification".into());
    }
    Ok(())
}

pub(super) fn verify_host_entry(
    agent: &str,
    command: &Path,
    args: Option<&[String]>,
) -> Result<(), String> {
    if verify_active(agent, command, args)? {
        return Ok(());
    }
    let entry = if agent == "sigit" {
        let profile = profile_for_persistent_entry(agent, command);
        match selected_profile(profile)? {
            Some(selected) => installed_host_command(&root(agent)?, &selected)?,
            None => None,
        }
    } else {
        discover_host(agent)?
    };
    if let Some((expected, fixed_args)) = entry
        && command == Path::new(&expected)
        && args.is_none_or(|args| args == fixed_args)
    {
        return Ok(());
    }
    Err("No matching reviewed Linux host entry or arguments".into())
}

/// Derive a runtime in the request owner's fresh, private launch directory.
/// Only the reviewed payload is copied. The caller owns workspace and state setup.
pub fn stage_reviewed_linux_runtime(
    agent: &str,
    launch: &Path,
) -> Result<LinuxRuntimeLease, String> {
    stage_current_installation(agent, launch, None)
}

/// Derive a private runtime only if the freshly verified installation matches
/// the profile's exact persistent host command and arguments.
pub fn stage_reviewed_linux_runtime_for_entry(
    agent: &str,
    launch: &Path,
    command: &str,
    args: &[String],
) -> Result<LinuxRuntimeLease, String> {
    stage_current_installation(agent, launch, Some((command, args)))
}

fn stage_current_installation(
    agent: &str,
    launch: &Path,
    expected: Option<(&str, &[String])>,
) -> Result<LinuxRuntimeLease, String> {
    let selected = match expected {
        Some((command, _)) => {
            selected_profile(profile_for_persistent_entry(agent, Path::new(command)))?
        }
        None => selected(agent)?,
    }.ok_or("No reviewed Linux session runtime for this target")?;
    stage_selected_installation(agent, &root(agent)?, launch, &selected, expected)
}

fn stage_selected_installation(
    agent: &str,
    root: &Path,
    launch: &Path,
    selected: &Selection,
    expected: Option<(&str, &[String])>,
) -> Result<LinuxRuntimeLease, String> {
    let source =
        selected.installed(root)?.ok_or("Reviewed Linux runtime is not installed")?;
    if let Some((command, args)) = expected {
        let entry = source.directory.join(&selected.contract.entry);
        let entry = entry.to_str().ok_or("Invalid reviewed Linux entry path")?;
        if command != entry || args != selected.contract.args {
            return Err("Linux profile differs from the reviewed installation".into());
        }
    }
    stage(agent, launch, &selected.contract, source)
}

fn create_stage_parents(stage: &Path, relative: &Path) -> Result<(), String> {
    if !relative_path(relative) {
        return Err("Invalid Linux runtime stage path".into());
    }
    let parent = relative.parent().ok_or("Invalid Linux runtime stage path")?;
    directory_id(stage, true)?;
    let mut directory = stage.to_path_buf();
    for component in parent.components() {
        directory.push(component);
        match fs::DirBuilder::new().mode(0o700).create(&directory) {
            Ok(()) => {}
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {}
            Err(_) => return Err("Cannot create Linux runtime stage directory".into()),
        }
        // Only reuse canonical, private directories. Never chmod a path that
        // may already exist or descend through a redirected parent.
        directory_id(&directory, true)?;
    }
    Ok(())
}

fn stage(
    agent: &str,
    launch: &Path,
    contract: &LinuxRuntimeContract,
    source: Installation,
) -> Result<LinuxRuntimeLease, String> {
    let launch_identity = directory_id(launch, true)?;
    let destination = launch.join("linux");
    // A new request must derive a fresh tree. Never adopt an existing stage.
    match destination.symlink_metadata() {
        Err(error) if error.kind() == io::ErrorKind::NotFound => {}
        _ => return Err("Linux launch directory already exists or cannot be inspected".into()),
    }
    let staged = Stage::new(agent, launch)?;
    for (relative, expected) in &contract.files {
        let mut input = verified_file(&source.directory.join(relative), expected)?;
        let output = staged.0.join(relative);
        create_stage_parents(&staged.0, relative)?;
        let mut file = OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(if expected.executable { 0o700 } else { 0o600 })
            .open(output)
            .map_err(|_| "Cannot create staged Linux runtime file")?;
        io::copy(&mut input, &mut file).map_err(|_| "Cannot stage Linux runtime file")?;
    }
    verify_tree(&staged.0, contract, true)?;
    let stage_identity = directory_id(&staged.0, true)?;
    publish_linux_runtime(&staged.0, &destination)?;
    if directory_id(&destination, true)? != stage_identity {
        return Err("Linux stage was replaced before publication".into());
    }
    let command = destination.join(&contract.entry);
    let mut bindings = ACTIVE.lock().map_err(|_| "Cannot register Linux launch runtime")?;
    if bindings.contains_key(&command) {
        return Err("Linux launch runtime is already registered".into());
    }
    bindings.insert(
        command.clone(),
        Binding { agent: agent.into(), source, launch_identity, stage_identity },
    );
    Ok(LinuxRuntimeLease { command, args: contract.args.clone() })
}

fn reserved_path(command: &Path) -> bool {
    command.ancestors().any(|path| {
        path.file_name().is_some_and(|name| name == "linux")
            && path
                .parent()
                .and_then(Path::file_name)
                .and_then(|name| name.to_str())
                .is_some_and(|name| name == "launch" || name.starts_with("shiju-acp-launch-"))
    })
}

/// Detect an owned or reserved session entry so a generic spawn cannot use it.
pub fn is_linux_session_runtime_entry(agent: &str, command: &Path) -> bool {
    let canonical = command.canonicalize().ok();
    if ACTIVE.lock().is_ok_and(|bindings| {
        bindings.contains_key(command)
            || canonical.as_ref().is_some_and(|path| bindings.contains_key(path))
    }) {
        return true;
    }
    (matches!(agent, "aionrs" | "auggie")
        || matches!(profile(agent), Profile::Derived { .. } | Profile::SourceBuiltDerived { .. }))
        && (reserved_path(command) || canonical.as_deref().is_some_and(reserved_path))
}

/// Check the exact command and arguments of a live, request-owned Linux launch.
/// Both trees are checked again at this boundary. Persistent entries cannot pass.
pub fn verify_active_linux_session_runtime(
    agent: &str,
    command: &Path,
    args: &[String],
) -> Result<(), String> {
    if verify_active(agent, command, Some(args))? {
        Ok(())
    } else {
        Err("Linux session runtime was not derived by this request host".into())
    }
}

pub(super) fn verify_active(
    agent: &str,
    command: &Path,
    args: Option<&[String]>,
) -> Result<bool, String> {
    if !is_linux_session_runtime_entry(agent, command) {
        return Ok(false);
    }
    verify_registered(agent, command, args, |binding| {
        let profile = profile_for_revision(agent, binding.source.directory.file_name());
        registered_installation(agent, profile)
    })?;
    Ok(true)
}

pub(super) fn verify_sigit_unix_mcp(command: &Path, args: &[String]) -> Result<(), String> {
    verify_registered("sigit", command, Some(args), |binding| {
        if binding.source.directory.file_name().is_none_or(|revision| revision != sigit::UNIX_MCP_REVISION) {
            return Err("siGit Linux Unix MCP requires its independently reviewed runtime".into());
        }
        registered_installation("sigit", sigit::UNIX_MCP_PROFILE)
    })
}

fn registered_installation(
    agent: &str,
    profile: Profile,
) -> Result<(LinuxRuntimeContract, Installation), String> {
    let selected = selected_profile(profile)?.ok_or("No reviewed Linux session runtime for this target")?;
    let source = selected
        .installed(&root(agent)?)?
        .ok_or("Reviewed Linux runtime is no longer installed")?;
    Ok((selected.contract, source))
}

pub(super) fn verify_sigit_skill_snapshot(command: &Path, args: &[String]) -> Result<(), String> {
    verify_registered("sigit", command, Some(args), |binding| {
        if binding.source.directory.file_name().is_none_or(|revision| revision != sigit::SKILL_SNAPSHOT_REVISION) {
            return Err("siGit Skill snapshot requires its independently reviewed runtime".into());
        }
        registered_installation("sigit", sigit::SKILL_SNAPSHOT_PROFILE)
    })
}

fn verify_registered(
    agent: &str,
    command: &Path,
    args: Option<&[String]>,
    current_installation: impl FnOnce(&Binding) -> Result<(LinuxRuntimeContract, Installation), String>,
) -> Result<(), String> {
    let binding = ACTIVE
        .lock()
        .map_err(|_| "Cannot inspect Linux launch runtime")?
        .get(command)
        .cloned()
        .ok_or("Linux session runtime was not derived by this request host")?;
    let (contract, source) = current_installation(&binding)?;
    verify_binding(agent, command, args, &binding, &contract, &source)?;
    // The owner can revoke the lease while the files are being read.
    let bindings = ACTIVE.lock().map_err(|_| "Cannot inspect Linux launch runtime")?;
    if bindings.get(command) != Some(&binding) {
        return Err("Linux session runtime lease changed during verification".into());
    }
    Ok(())
}

fn verify_binding(
    agent: &str,
    command: &Path,
    args: Option<&[String]>,
    binding: &Binding,
    contract: &LinuxRuntimeContract,
    source: &Installation,
) -> Result<(), String> {
    let stage = command
        .ancestors()
        .nth(contract.entry.components().count())
        .ok_or("Invalid derived Linux runtime entry")?;
    let launch = stage.parent().ok_or("Missing Linux launch directory")?;
    if binding.agent != agent
        || &binding.source != source
        || args.is_some_and(|args| args != contract.args)
        || stage.file_name().is_none_or(|name| name != "linux")
        || stage.join(&contract.entry) != command
        || directory_id(launch, true)? != binding.launch_identity
        || directory_id(stage, true)? != binding.stage_identity
    {
        return Err("Linux session runtime does not match its reviewed installation".into());
    }
    verify_tree(stage, contract, true)
}

#[cfg(test)]
#[path = "linux_session_runtime_tests.rs"]
mod tests;

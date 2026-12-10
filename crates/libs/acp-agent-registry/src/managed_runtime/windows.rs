//! Per-key Windows contracts compiled into the gateway.
use super::{Contract, Digest, Path, PathBuf, Sha256};
use serde::Deserialize;
use std::io::{Read, Seek, SeekFrom};

macro_rules! windows_contracts {
    ($($key:literal),+ $(,)?) => {
        const WINDOWS_CONTRACTS: &[(&str, &[u8], &[u8])] = &[
            $((
                $key,
                include_bytes!(concat!("windows/", $key, ".json")),
                include_bytes!(concat!("windows/", $key, ".patch")),
            )),+
        ];
    };
}

// Each adapter owns its JSON and optional unified patch. The shared dispatcher
// never discovers contracts or scripts in an installation or configuration dir.
windows_contracts![
    "aionrs",
    "amp-acp",
    "antigravity",
    "auggie",
    "autohand",
    "claude",
    "codebuddy",
    "codex",
    "copilot",
    "cortex-code",
    "corust-agent",
    "cursor",
    "deepagents",
    "dimcode",
    "dirac",
    "droid",
    "employee-acp",
    "gemini",
    "glm-acp-agent",
    "goose",
    "grok",
    "harn",
    "hermes",
    "iflow",
    "junie",
    "kilocode",
    "kimi",
    "kiro",
    "mimo-code",
    "nova",
    "omp",
    "openclaw",
    "opencode",
    "pi",
    "poolside",
    "qoder",
    "qwen",
    "sigit",
    "snow",
    "stakpak",
    "trae",
    "vibe",
    "vtcode",
];

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct WindowsContract {
    key: String,
    x86_64: Target,
    aarch64: Target,
}

#[derive(Deserialize)]
#[serde(tag = "status", rename_all = "snake_case")]
enum Target {
    Pending,
    AuthenticatedHost,
    GlmCompat,
    Reviewed {
        #[serde(flatten)]
        artifact: Box<NativeArtifact>,
    },
}

#[derive(Default, Deserialize)]
#[serde(rename_all = "snake_case")]
enum ArchiveFormat {
    #[default]
    Zip,
    Pe,
    Msi,
    TarGz,
    Components,
}

#[derive(Deserialize)]
#[serde(rename_all = "snake_case")]
enum ComponentFormat {
    Raw,
    NpmTgz,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ComponentFile {
    size: u64,
    sha256: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RuntimeComponent {
    url: String,
    sha256: String,
    size: u64,
    format: ComponentFormat,
    prefix: Option<String>,
    unpacked_size: Option<u64>,
    files: std::collections::BTreeMap<String, ComponentFile>,
}

/// Fixed download with installed paths relative to the standalone runtime root.
#[derive(Deserialize)]
struct NativeArtifact {
    #[serde(flatten)]
    contract: Contract,
    #[serde(default)]
    archive_url: String,
    #[serde(default)]
    archive_sha256: String,
    #[serde(default)]
    archive_format: ArchiveFormat,
    archive_size: Option<u64>,
    msi: Option<MsiPayload>,
    archive_unpacked_size: Option<u64>,
    archive_root: Option<String>,
    #[serde(default)]
    archive_links: std::collections::BTreeMap<String, NodeCliLink>,
    #[serde(default)]
    archive_empty_directories: Vec<String>,
    script: Option<String>,
    #[serde(default)]
    components: Vec<RuntimeComponent>,
    #[serde(default)]
    original: std::collections::BTreeMap<String, String>,
    args: Vec<String>,
    #[serde(default)]
    archive_components: Vec<ArchiveComponent>,
    #[serde(default)]
    cli_local: bool,
    #[serde(default)]
    session_model: bool,
}

/// Additional fixed upstream archives composing one installed identity. Members
/// map exact archive names to paths already pinned by the enclosing contract.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ArchiveComponent {
    archive_url: String,
    archive_sha256: String,
    archive_size: u64,
    archive_format: String,
    members: std::collections::BTreeMap<String, String>,
}

/// One signed MSI used exclusively as a read-only database, never installed.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct MsiPayload {
    product_version: String,
    template: String,
    cabinet: String,
    cabinet_size: u64,
    cabinet_sha256: String,
    member: String,
    file_size: u64,
}

/// A fixed npm CLI symlink becomes a regular forwarding script locally. Loading
/// the original module preserves its relative requires; copying its bytes does not.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct NodeCliLink {
    #[serde(rename = "type")]
    kind: String,
    target: String,
    source: String,
}

const PLAYWRIGHT_FORWARD: &[u8] = b"#!/usr/bin/env node\nrequire('../playwright-core/cli.js');\n";

const NO_ARTIFACT: &str = "当前 Windows 架构暂无受审 ACP 托管制品";
const AUTHENTICATED_HOST: &str = "数字员工 ACP 由认证宿主提供";
const INVALID_CONTRACT: &str = "Windows ACP 制品合约无效";

fn select(agent: &str, arch: &str) -> Result<(Target, (&'static [u8], &'static [u8])), String> {
    let &(_, json, patch) =
        WINDOWS_CONTRACTS.iter().find(|(key, _, _)| *key == agent).ok_or("未知的内置 ACP")?;
    let contract: WindowsContract = serde_json::from_slice(json).map_err(|_| INVALID_CONTRACT)?;
    if contract.key != agent {
        return Err(INVALID_CONTRACT.into());
    }
    let target = match arch {
        "x86_64" => contract.x86_64,
        "aarch64" => contract.aarch64,
        _ => return Err("当前网关架构不支持 Windows ACP 托管安装".into()),
    };
    match &target {
        Target::AuthenticatedHost if agent != crate::EMPLOYEE_ACP_BACKEND => {
            return Err(INVALID_CONTRACT.into());
        }
        Target::AuthenticatedHost => {}
        _ if agent == crate::EMPLOYEE_ACP_BACKEND => return Err(INVALID_CONTRACT.into()),
        Target::GlmCompat if agent != "glm-acp-agent" => return Err(INVALID_CONTRACT.into()),
        Target::Reviewed { artifact } => artifact.validate(patch)?,
        _ => {}
    }
    Ok((target, (json, patch)))
}

fn sha256(value: &str) -> bool {
    value.len() == 64 && value.bytes().all(|byte| matches!(byte, b'0'..=b'9' | b'a'..=b'f'))
}

fn relative_file(path: &str) -> bool {
    path.split('/').all(file_component)
}

fn file_component(component: &str) -> bool {
    file_component_with(component, b"")
}

fn file_component_with(component: &str, extra: &[u8]) -> bool {
    let device = component.split('.').next().unwrap_or_default().trim_end_matches(' ').to_ascii_uppercase();
    !component.is_empty()
        && !component.starts_with(' ')
        && !component.ends_with(['.', ' '])
        && component.bytes().all(|byte| {
            byte.is_ascii_alphanumeric() || matches!(byte, b'.' | b'_' | b'-') || extra.contains(&byte)
        })
        && !matches!(device.as_str(), "CON" | "PRN" | "AUX" | "NUL")
        && !["COM", "LPT"].iter().any(|prefix| {
            device.strip_prefix(prefix).is_some_and(|suffix| {
                suffix.len() == 1 && suffix.bytes().all(|byte| byte.is_ascii_digit())
            })
        })
}

fn tar_artifact_path(path: &str) -> bool {
    let mut parent = "";
    path.split('/').all(|component| {
        let name = if parent == "node_modules" {
            component.strip_prefix('@').unwrap_or(component)
        } else {
            component
        };
        parent = component;
        file_component_with(name, b" +[]")
    })
}

fn tar_paths_unambiguous(files: &std::collections::BTreeMap<String, String>) -> bool {
    let mut paths = std::collections::BTreeMap::new();
    for name in files.keys().map(String::as_str) {
        let prefixes = std::iter::successors(Some(name), |&path| {
            path.rsplit_once('/').map(|(parent, _)| parent)
        });
        for path in prefixes {
            let identity = (path, path == name);
            if *paths.entry(path.to_ascii_lowercase()).or_insert(identity) != identity {
                return false;
            }
        }
    }
    true
}

fn node_artifact_path(path: &str) -> bool {
    let mut components = path.split('/').peekable();
    let mut parent = "";
    while let Some(component) = components.next() {
        let name = if parent == "node_modules" && components.peek().is_some() {
            component.strip_prefix('@').unwrap_or(component)
        } else {
            component
        };
        // The reviewed LangGraph distribution carries regular bundled files
        // under .pnpm/package@version. This remains one literal path component.
        let valid = if parent == ".pnpm" && components.peek().is_some() {
            file_component_with(name, b"@")
        } else {
            file_component(name)
        };
        if !valid {
            return false;
        }
        parent = component;
    }
    true
}

impl NativeArtifact {
    fn validate(&self, patch: &[u8]) -> Result<(), String> {
        let contract = &self.contract;
        let is_tar = matches!(self.archive_format, ArchiveFormat::TarGz);
        let is_components = matches!(self.archive_format, ArchiveFormat::Components);
        let version_extra: &[u8] = if is_tar { b"+" } else { b"" };
        if contract.layout != "standalone"
            || !file_component_with(&contract.version, version_extra)
            || contract.package.is_empty()
            || !contract.bin.to_ascii_lowercase().ends_with(".exe")
            || !contract.files.contains_key(&contract.bin)
            || (!is_components
                && (!sha256(&self.archive_sha256) || !self.archive_url.starts_with("https://")))
            || self.args.iter().any(|arg| arg.contains('\0'))
        {
            return Err(INVALID_CONTRACT.into());
        }
        if is_components {
            self.validate_components(patch)?;
        } else if !self.components.is_empty() {
            return Err(INVALID_CONTRACT.into());
        }
        if is_tar {
            if self.archive_size.is_none_or(|size| size == 0)
                || self.archive_unpacked_size.is_none_or(|size| size < 1536 || size % 512 != 0)
                || self.archive_root.as_ref().is_some_and(|root| !file_component_with(root, b"+"))
            {
                return Err(INVALID_CONTRACT.into());
            }
        } else if self.archive_root.is_some() || self.archive_unpacked_size.is_some()
            || !self.archive_links.is_empty() || !self.archive_empty_directories.is_empty()
        {
            return Err(INVALID_CONTRACT.into());
        }
        if contract.engine_version.is_some()
            || contract.engine.as_ref().is_some_and(|engine| {
                !(engine.to_ascii_lowercase().ends_with(".exe")
                    || vibe_runtime::is_engine(self, engine))
                    || !contract.files.contains_key(engine)
            })
        {
            return Err(INVALID_CONTRACT.into());
        }
        if matches!(self.archive_format, ArchiveFormat::Pe)
            && (self.archive_size.is_none_or(|size| size == 0)
                || contract.bin.contains('/')
                || contract.files.len() != 1
                || contract.files[&contract.bin] != self.archive_sha256
                || contract.engine.is_some()
                || self.script.is_some()
                || contract.patch_sha256.is_some()
                || !patch.is_empty()
                || !self.original.is_empty())
        {
            return Err(INVALID_CONTRACT.into());
        }
        if matches!(self.archive_format, ArchiveFormat::Msi) {
            let msi = self.msi.as_ref().ok_or(INVALID_CONTRACT)?;
            if self.archive_size.is_none_or(|size| size == 0)
                || contract.bin.contains('/')
                || contract.files.len() != 1
                || contract.engine.is_some()
                || self.script.is_some()
                || contract.patch_sha256.is_some()
                || !patch.is_empty()
                || !self.original.is_empty()
                || !self.archive_components.is_empty()
                || self.cli_local || self.session_model
                || !file_component(&msi.product_version)
                || !matches!(msi.template.as_str(), "x64;1033" | "Arm64;1033")
                || !file_component(&msi.cabinet) || !msi.cabinet.ends_with(".cab")
                || !file_component(&msi.member)
                || msi.cabinet_size == 0 || msi.file_size == 0
                || msi.cabinet_size >= self.archive_size.unwrap_or_default()
                || msi.file_size > u64::from(u32::MAX)
                || !sha256(&msi.cabinet_sha256)
            {
                return Err(INVALID_CONTRACT.into());
            }
        } else if self.msi.is_some() {
            return Err(INVALID_CONTRACT.into());
        }
        if let Some(script) = &self.script
            && (!matches!(self.archive_format, ArchiveFormat::Zip | ArchiveFormat::Components)
                || contract.bin.rsplit('/').next() != Some("node.exe")
                || !matches!(
                    Path::new(script).extension().and_then(|ext| ext.to_str()),
                    Some("js" | "mjs" | "cjs")
                )
                || !contract.files.contains_key(script))
        {
            return Err(INVALID_CONTRACT.into());
        }
        if !self.archive_components.is_empty() {
            // Composite identities use the fixed Node/absolute-script boundary.
            // Never add a second executable search path or a mutable npm install.
            if self.script.is_none() || !matches!(self.archive_format, ArchiveFormat::Zip)
                || self.archive_size.is_none_or(|size| size == 0)
            {
                return Err(INVALID_CONTRACT.into());
            }
            let mut destinations = std::collections::BTreeSet::new();
            for component in &self.archive_components {
                if !component.archive_url.starts_with("https://")
                    || !sha256(&component.archive_sha256)
                    || component.archive_size == 0
                    || !matches!(component.archive_format.as_str(), "zip" | "tar_gz")
                    || component.members.is_empty()
                {
                    return Err(INVALID_CONTRACT.into());
                }
                for (member, destination) in &component.members {
                    if !node_artifact_path(member)
                        || !contract.files.contains_key(destination)
                        || destination == &contract.bin
                        || !destinations.insert(destination)
                    {
                        return Err(INVALID_CONTRACT.into());
                    }
                }
            }
        }
        let valid_path: fn(&str) -> bool = if is_tar {
            tar_artifact_path
        } else if vibe_runtime::is_stock(self) {
            vibe_runtime::stock_path
        } else if self.script.is_some() {
            node_artifact_path
        } else {
            relative_file
        };
        let mut paths = std::collections::BTreeSet::new();
        for (path, hash) in &contract.files {
            if !valid_path(path) || !sha256(hash) || !paths.insert(path.to_ascii_lowercase()) {
                return Err(INVALID_CONTRACT.into());
            }
        }
        if (is_tar || self.script.is_some() || vibe_runtime::is_stock(self))
            && !tar_paths_unambiguous(&contract.files)
        {
            return Err(INVALID_CONTRACT.into());
        }
        if is_tar {
            self.validate_tar_materialization()?;
        }
        if self
            .original
            .iter()
            .any(|(path, hash)| !contract.files.contains_key(path) || !sha256(hash))
            || match &contract.patch_sha256 {
                Some(hash) => {
                    patch.is_empty()
                        || self.original.is_empty()
                        || *hash != hex::encode(Sha256::digest(patch))
                }
                None => !patch.is_empty() || !self.original.is_empty(),
            }
        {
            return Err(INVALID_CONTRACT.into());
        }
        Ok(())
    }

    fn validate_tar_materialization(&self) -> Result<(), String> {
        let files = &self.contract.files;
        let forward_hash = hex::encode(Sha256::digest(PLAYWRIGHT_FORWARD));
        for (name, link) in &self.archive_links {
            let base = name.strip_suffix("/.bin/playwright-core").ok_or(INVALID_CONTRACT)?;
            if !base.ends_with("node_modules")
                || link.kind != "symlink"
                || link.target != "../playwright-core/cli.js"
                || link.source != format!("{base}/playwright-core/cli.js")
                || !files.contains_key(&link.source)
                || self.archive_links.contains_key(&link.source)
                || files.get(name) != Some(&forward_hash)
                || self.original.contains_key(name)
                || self.original.contains_key(&link.source)
            {
                return Err(INVALID_CONTRACT.into());
            }
        }
        // Include empty directories in the alias/conflict check while keeping
        // their identities separate from the ordinary file digest table.
        let mut identities = files.clone();
        for name in &self.archive_empty_directories {
            if !tar_artifact_path(name) || identities.insert(name.clone(), String::new()).is_some() {
                return Err(INVALID_CONTRACT.into());
            }
        }
        if !tar_paths_unambiguous(&identities) {
            return Err(INVALID_CONTRACT.into());
        }
        Ok(())
    }

    fn validate_components(&self, _patch: &[u8]) -> Result<(), String> {
        if self.components.is_empty()
            || self.script.is_none()
            || !self.archive_url.is_empty()
            || !self.archive_sha256.is_empty()
            || self.archive_size.is_some()
        {
            return Err(INVALID_CONTRACT.into());
        }
        let mut outputs = std::collections::BTreeMap::new();
        for component in &self.components {
            if !component.url.starts_with("https://")
                || component.size == 0
                || !sha256(&component.sha256)
                || component.files.is_empty()
            {
                return Err(INVALID_CONTRACT.into());
            }
            match component.format {
                ComponentFormat::Raw => {
                    if component.prefix.is_some()
                        || component.unpacked_size.is_some()
                        || component.files.len() != 1
                        || component.files.values().any(|file| {
                            file.sha256 != component.sha256 || file.size != component.size
                        })
                    {
                        return Err(INVALID_CONTRACT.into());
                    }
                }
                ComponentFormat::NpmTgz => {
                    if component
                        .prefix
                        .as_ref()
                        .is_none_or(|prefix| !node_artifact_path(prefix))
                        || component.unpacked_size.is_none_or(|size| size < 1536 || size % 512 != 0)
                    {
                        return Err(INVALID_CONTRACT.into());
                    }
                }
            }
            for (name, file) in &component.files {
                if !node_artifact_path(name) || !sha256(&file.sha256) {
                    return Err(INVALID_CONTRACT.into());
                }
                let path = match &component.prefix {
                    Some(prefix) => format!("{prefix}/{name}"),
                    None => name.clone(),
                };
                if outputs.insert(path, file.sha256.clone()).is_some() {
                    return Err(INVALID_CONTRACT.into());
                }
            }
        }
        let mut inputs = self.contract.files.clone();
        inputs.extend(self.original.clone());
        if outputs != inputs || !tar_paths_unambiguous(&outputs) {
            return Err(INVALID_CONTRACT.into());
        }
        Ok(())
    }
}

fn machine(arch: &str) -> Option<u16> {
    match arch {
        "x86_64" => Some(0x8664),
        "aarch64" => Some(0xaa64),
        _ => None,
    }
}

fn verify_pe(path: &Path, arch: &str) -> Result<(), String> {
    verify_pe_image(path, arch, false)
}

fn verify_pe_image(path: &Path, arch: &str, dll: bool) -> Result<(), String> {
    let invalid = |_| "Windows ACP entry is not a native PE executable";
    let mut file = std::fs::File::open(path).map_err(invalid)?;
    let mut dos = [0u8; 64];
    file.read_exact(&mut dos).map_err(invalid)?;
    let offset = u32::from_le_bytes(dos[60..64].try_into().unwrap());
    if &dos[..2] != b"MZ" || offset < dos.len() as u32 {
        return Err("Windows ACP entry is not a native PE executable".into());
    }
    let mut pe = [0u8; 26];
    file.seek(SeekFrom::Start(offset.into())).map_err(invalid)?;
    file.read_exact(&mut pe).map_err(invalid)?;
    let flags = u16::from_le_bytes(pe[22..24].try_into().unwrap());
    if &pe[..4] != b"PE\0\0"
        || flags & 2 == 0
        || (flags & 0x2000 != 0) != dll
        || pe[24..26] != [0x0b, 0x02]
    {
        return Err("Windows ACP entry is not a native PE executable".into());
    }
    let actual = u16::from_le_bytes([pe[4], pe[5]]);
    if machine(arch) != Some(actual) {
        return Err("Windows ACP executable architecture differs from the gateway".into());
    }
    Ok(())
}

fn ordinary(metadata: &std::fs::Metadata) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x400;
        metadata.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT == 0
    }
    #[cfg(not(windows))]
    {
        !metadata.file_type().is_symlink()
    }
}

fn verify_tree(root: &Path, contract: &Contract, empty_directories: &[String]) -> Result<usize, String> {
    let error = |_| "Cannot inspect Windows ACP installation";
    let metadata = root.symlink_metadata().map_err(error)?;
    if !metadata.is_dir() || !ordinary(&metadata) {
        return Err("Windows ACP runtime directory is redirected".into());
    }
    let mut files = 0;
    let mut directories = vec![root.to_path_buf()];
    let mut buffer = [0u8; 64 * 1024];
    while let Some(directory) = directories.pop() {
        for item in std::fs::read_dir(&directory).map_err(error)? {
            let path = item.map_err(error)?.path();
            let metadata = path.symlink_metadata().map_err(error)?;
            if !ordinary(&metadata) {
                return Err("Windows ACP installation contains a path redirect".into());
            }
            let name = path
                .strip_prefix(root)
                .map_err(|_| "Invalid Windows ACP artifact path")?
                .to_str()
                .ok_or("Invalid Windows ACP artifact path")?
                .replace('\\', "/");
            if metadata.is_dir() {
                let prefix = format!("{name}/");
                if !contract
                    .files
                    .range(prefix.clone()..)
                    .next()
                    .is_some_and(|(file, _)| file.starts_with(&prefix))
                    && !empty_directories.iter().any(|dir| dir == &name || dir.starts_with(&prefix))
                {
                    return Err("Unreviewed directory in Windows ACP installation".into());
                }
                directories.push(path);
                continue;
            }
            let expected = contract
                .files
                .get(&name)
                .filter(|_| metadata.is_file())
                .ok_or("Unreviewed file in Windows ACP installation")?;
            let mut file = std::fs::File::open(&path).map_err(error)?;
            let mut digest = Sha256::new();
            loop {
                let count = file.read(&mut buffer).map_err(error)?;
                if count == 0 {
                    break;
                }
                digest.update(&buffer[..count]);
            }
            if hex::encode(digest.finalize()) != *expected {
                return Err("Windows ACP artifact checksum mismatch".into());
            }
            files += 1;
        }
    }
    Ok(files)
}

fn verify_native(
    directory: &Path,
    artifact: &NativeArtifact,
    arch: &str,
) -> Result<(String, Vec<String>), String> {
    if verify_tree(directory, &artifact.contract, &artifact.archive_empty_directories)? != artifact.contract.files.len() {
        return Err("Windows ACP installation is incomplete".into());
    }
    if artifact.archive_empty_directories.iter().any(|name| {
        directory.join(name).symlink_metadata().map_or(true, |metadata| !metadata.is_dir() || !ordinary(&metadata))
    }) {
        return Err("Windows ACP installation is missing a reviewed directory".into());
    }
    let entry = directory.join(&artifact.contract.bin);
    if let Some(msi) = &artifact.msi
        && (entry.metadata().ok().map(|metadata| metadata.len()) != Some(msi.file_size)
            || !matches!((arch, msi.template.as_str()),
                ("x86_64", "x64;1033") | ("aarch64", "Arm64;1033")))
    {
        return Err("Windows ACP MSI payload size or architecture differs from the reviewed input".into());
    }
    if matches!(artifact.archive_format, ArchiveFormat::Pe)
        && entry.metadata().ok().map(|metadata| metadata.len()) != artifact.archive_size
    {
        return Err("Windows ACP executable size differs from the reviewed download".into());
    }
    verify_pe(&entry, arch)?;
    if matches!(artifact.archive_format, ArchiveFormat::Components) {
        for component in &artifact.components {
            for (name, file) in &component.files {
                let path = component.prefix.as_ref().map_or_else(
                    || directory.join(name),
                    |prefix| directory.join(prefix).join(name),
                );
                let relative = component.prefix.as_ref().map_or_else(
                    || name.clone(), |prefix| format!("{prefix}/{name}"),
                );
                // Input size is pinned during extraction. Patched JS is instead
                // pinned by the final tree digest checked above.
                if !artifact.original.contains_key(&relative)
                    && path.metadata().ok().map(|metadata| metadata.len()) != Some(file.size) {
                    return Err("Windows ACP component file size differs from the reviewed input".into());
                }
                match path
                    .extension()
                    .and_then(|ext| ext.to_str())
                    .map(str::to_ascii_lowercase)
                    .as_deref()
                {
                    Some("exe") => verify_pe(&path, arch)?,
                    Some("dll" | "node") => verify_pe_image(&path, arch, true)?,
                    _ => {}
                }
            }
        }
    }
    if let Some(engine) = &artifact.contract.engine {
        verify_pe_image(&directory.join(engine), arch, vibe_runtime::is_engine(artifact, engine))?;
    }
    if vibe_runtime::is_stock(artifact) {
        vibe_runtime::verify_images(directory, artifact, arch)?;
    }
    let mut args = Vec::new();
    if let Some(script) = &artifact.script {
        if !directory.is_absolute() {
            return Err("Reviewed Windows ACP script requires an absolute installation path".into());
        }
        let mut path = directory.to_path_buf();
        path.extend(script.split('/'));
        args.push(
            path.into_os_string().into_string().map_err(|_| "Invalid Windows ACP script path")?,
        );
    }
    args.extend(artifact.args.iter().cloned());
    Ok((
        entry.into_os_string().into_string().map_err(|_| "Invalid Windows ACP path")?,
        args,
    ))
}

fn verify_identity(
    (entry, reviewed_args): (String, Vec<String>),
    command: &str,
    args: Option<&[String]>,
) -> Result<PathBuf, String> {
    let path = Path::new(command);
    let expected = Path::new(&entry)
        .canonicalize()
        .map_err(|_| "Reviewed Windows ACP entry is unavailable")?;
    if !path.is_absolute()
        || path.canonicalize().ok().as_ref() != Some(&expected)
        || args.is_some_and(|args| args != reviewed_args.as_slice())
    {
        return Err("Windows ACP command or arguments differ from the reviewed launch".into());
    }
    Ok(expected)
}

fn verify_script_identity(
    installed: (String, Vec<String>),
    command: &str,
    args: Option<&[String]>,
) -> Result<PathBuf, String> {
    if args.is_none() || command != installed.0 {
        return Err("Reviewed Windows ACP script requires the exact interpreter and arguments".into());
    }
    verify_identity(installed, command, args)
}

#[cfg(windows)]
const ARCH: &str = std::env::consts::ARCH;

#[cfg(windows)]
fn check_install_target(target: &Target) -> Result<(), String> {
    match target {
        Target::Pending => Err(NO_ARTIFACT.into()),
        Target::AuthenticatedHost => Err(AUTHENTICATED_HOST.into()),
        Target::GlmCompat | Target::Reviewed { .. } => Ok(()),
    }
}

#[cfg(windows)]
pub(crate) fn check_install(agent: &str) -> Result<(), String> {
    check_install_target(&select(agent, ARCH)?.0)
}

#[cfg(windows)]
pub(super) fn pinned_build(agent: &str) -> Option<super::versions::AcpPinnedBuild> {
    use super::versions::AcpPinnedBuild;

    match select(agent, ARCH).ok()?.0 {
        Target::GlmCompat => super::versions::shared_build(agent),
        Target::Reviewed { artifact } => {
            let revision = native_directory(Path::new(""), agent, &artifact)
                .file_name()?.to_str()?.to_owned();
            let contract = artifact.contract;
            let version = contract.version.split_once("-windows-")
                .or_else(|| contract.version.split_once("-win-"))
                .map_or(contract.version.as_str(), |(version, _)| version);
            Some(AcpPinnedBuild {
                version: version.to_owned(),
                revision: Some(revision),
                engine_version: contract.engine_version,
            })
        }
        Target::Pending | Target::AuthenticatedHost => None,
    }
}

#[cfg(windows)]
fn native_root(agent: &str) -> Result<PathBuf, String> {
    Ok(super::root(agent)?.join("windows"))
}

#[cfg(windows)]
fn native_directory(root: &Path, agent: &str, artifact: &NativeArtifact) -> PathBuf {
    if agent == "qwen" && let Some(patch) = &artifact.contract.patch_sha256 {
        // Keep the stock installation intact; patch revisions get a fresh tree.
        return root.join(format!("{agent}-{}-{ARCH}-model-source-{}", artifact.contract.version, &patch[..12]));
    }
    root.join(format!("{agent}-{}-{ARCH}", artifact.contract.version))
}

#[cfg(windows)]
pub(super) fn glm_node() -> Result<PathBuf, String> {
    let command = acp_host_io::spawn_command_options::build_spawn_command(
        "node.exe",
        &[] as &[&str],
        None,
        &Default::default(),
    )
    .map_err(|_| "Managed GLM requires Node.js on the gateway PATH")?;
    let node = PathBuf::from(command.as_std().get_program());
    verify_pe(&node, ARCH)?;
    Ok(node)
}

#[cfg(windows)]
fn discover(agent: &str, target: &Target) -> Result<Option<(String, Vec<String>)>, String> {
    match target {
        Target::Pending | Target::AuthenticatedHost => Ok(None),
        Target::GlmCompat => {
            let contract = super::contract(agent).ok_or(INVALID_CONTRACT)?;
            let directory = super::installed_directory(agent, &contract)?;
            if !super::installed_runtime_exists(&directory)? {
                return Ok(None);
            }
            let entry = super::reviewed_command_at(agent, &directory, &contract)?;
            glm_node()?;
            Ok(Some(entry))
        }
        Target::Reviewed { artifact } => {
            let root = native_root(agent)?;
            let directory = native_directory(&root, agent, artifact);
            if !super::installed_runtime_exists(&directory)? {
                return Ok(None);
            }
            config_runtime_paths::windows_private_dir::create_or_verify(&root)
                .map_err(|_| "Windows ACP runtime root is not private")?;
            verify_native(&directory, artifact, ARCH).map(Some)
        }
    }
}

#[cfg(windows)]
pub(super) fn reviewed_command(agent: &str) -> Result<Option<(String, Vec<String>)>, String> {
    discover(agent, &select(agent, ARCH)?.0)
}

#[cfg(windows)]
pub(super) fn sources(agent: &str) -> Result<(bool, bool), String> {
    let target = select(agent, ARCH)?.0;
    if discover(agent, &target)?.is_none() {
        return Ok((false, false));
    }
    match target {
        Target::GlmCompat => Ok((true, true)),
        Target::Reviewed { artifact } => Ok((artifact.cli_local, artifact.session_model)),
        _ => Ok((false, false)),
    }
}

// The profile is checked before and after Codex adds its one fixed managed
// suffix. Interpreter switches, reordered suffixes and extra CLI flags remain
// part of the identity check and cannot redirect the reviewed script.
fn identity_arguments<'a>(agent: &str, args: Option<&'a [String]>, session_model: Option<bool>) -> Option<&'a [String]> {
    if agent == "gemini" && session_model == Some(true) {
        return args.map(|args| {
            // Only the fixed managed suffix may be appended to Node + script
            // + ACP. Installation identity still checks the complete base.
            if args.len() == 3 && args[2] == "--shiju-model-source" {
                &args[..2]
            } else {
                args
            }
        });
    }
    if agent == "codex" && session_model == Some(true) {
        args.map(|args| {
            let len = args.len();
            if len >= 3 && args[len - 2] == "cli" && args[len - 1] == "--shiju-model-source" {
                &args[..len - 2]
            } else {
                args
            }
        })
    } else {
        args
    }
}

#[cfg(windows)]
pub(super) fn verify_launch(
    agent: &str,
    command: &str,
    args: Option<&[String]>,
    session_model: Option<bool>,
) -> Result<PathBuf, String> {
    let target = select(agent, ARCH)?.0;
    check_install_target(&target)?;
    if let Target::Reviewed { artifact } = &target
        && let Some(session_model) = session_model
        && !(if session_model { artifact.session_model } else { artifact.cli_local })
    {
        return Err("Windows ACP has no reviewed launch for the selected model source".into());
    }
    let installed =
        discover(agent, &target)?.ok_or("Windows ACP reviewed runtime is not installed")?;
    let args = if agent == "qwen" && session_model == Some(true) {
        match args {
            Some(args) if args.len() != 3 => {
                // Before configuration the profile has only the fixed base;
                // after configuration accept exactly the reviewed managed route.
                if !acp_access_policy::access_policy::qwen::verified_entry(command, args) {
                    return Err("Windows Qwen managed arguments differ from the reviewed launch".into());
                }
                Some(&args[..3])
            }
            _ => args,
        }
    } else {
        args
    };
    if matches!(&target, Target::Reviewed { artifact } if artifact.script.is_some()) {
        return verify_script_identity(installed, command, identity_arguments(agent, args, session_model));
    }
    verify_identity(installed, command, args)
}

#[cfg(windows)]
pub(super) async fn install_native(
    agent: &str,
    log: &mut crate::install::InstallLog,
) -> Result<bool, String> {
    let (target, (json, patch)) = select(agent, ARCH)?;
    check_install_target(&target)?;
    let Target::Reviewed { artifact } = &target else { return Ok(false) };
    log.step("检查托管运行时");
    if discover(agent, &target)?.is_some() {
        return Ok(true);
    }
    let root = native_root(agent)?;
    std::fs::create_dir_all(root.parent().ok_or("Invalid Windows ACP runtime root")?)
        .map_err(|_| "Cannot create Windows ACP runtime parent")?;
    config_runtime_paths::windows_private_dir::create_or_verify(&root)
        .map_err(|_| "Cannot prepare private Windows ACP runtime root")?;
    if agent == "vibe" {
        return vibe_runtime::install(&root, artifact, json, log).await.map(|()| true);
    }
    let stage = super::Stage::new(agent, &root)?;
    let assets = stage.0.join("assets");
    std::fs::create_dir(&assets).map_err(|_| "Cannot stage Windows ACP installer")?;
    for (name, bytes) in [
        ("install.py", include_bytes!("install.py").as_slice()),
        ("contract.json", json),
        ("reviewed.patch", patch),
    ] {
        std::fs::write(assets.join(name), bytes).map_err(|_| "Cannot stage Windows ACP assets")?;
    }
    if matches!(artifact.archive_format, ArchiveFormat::TarGz | ArchiveFormat::Components) {
        std::fs::write(assets.join("windows_tar.py"), include_bytes!("windows_tar.py"))
            .map_err(|_| "Cannot stage Windows ACP TAR installer")?;
    }
    if matches!(artifact.archive_format, ArchiveFormat::Components) {
        std::fs::write(assets.join("windows_components.py"), include_bytes!("windows_components.py"))
            .map_err(|_| "Cannot stage Windows ACP component installer")?;
        std::fs::write(assets.join("windows_pi_components.py"), include_bytes!("windows_pi_components.py"))
            .map_err(|_| "Cannot stage Pi Windows component reader")?;
    }
    if matches!(artifact.archive_format, ArchiveFormat::Msi) {
        std::fs::write(assets.join("windows_msi.py"), include_bytes!("windows_msi.py"))
            .map_err(|_| "Cannot stage Windows ACP MSI reader")?;
    }
    if !artifact.archive_components.is_empty() {
        std::fs::write(assets.join("windows_archive_components.py"), include_bytes!("windows_archive_components.py"))
            .map_err(|_| "Cannot stage Windows ACP component installer")?;
    }
    let installer = assets.join("install.py");
    let runtime = stage.0.join("runtime");
    crate::install::run_installer(
        log,
        "运行 Windows ACP 托管安装脚本",
        "python.exe",
        &[
            "-I",
            installer.to_str().ok_or("Invalid Windows ACP installer path")?,
            assets.to_str().ok_or("Invalid Windows ACP asset path")?,
            runtime.to_str().ok_or("Invalid Windows ACP runtime path")?,
            agent,
            "--windows-native",
            ARCH,
        ],
    )
    .await?;
    log.step("校验托管运行时");
    verify_native(&runtime, artifact, ARCH)?;
    log.step("发布托管运行时");
    let destination = native_directory(&root, agent, artifact);
    if std::fs::rename(&runtime, &destination).is_err()
        && !super::installed_runtime_exists(&destination)?
    {
        return Err("Cannot atomically publish reviewed Windows ACP runtime".into());
    }
    verify_native(&destination, artifact, ARCH)?;
    Ok(true)
}

#[path = "windows_vibe.rs"]
mod vibe_runtime;

#[cfg(test)]
#[path = "windows_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "windows/qwen_model_source_tests.rs"]
mod qwen_model_source_tests;

#[cfg(test)]
#[path = "windows_components_tests.rs"]
mod components_tests;

#[cfg(test)]
#[path = "windows_pi_tests.rs"]
mod pi_tests;

#[cfg(test)]
#[path = "windows_archive_components_tests.rs"]
mod archive_components_tests;

#[cfg(test)]
#[path = "windows_cortex_code_tests.rs"]
mod cortex_code_tests;

#[cfg(test)]
#[path = "windows_kiro_tests.rs"]
mod kiro_tests;

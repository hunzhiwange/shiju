//! Fixed source recipe; publication and request-owned copies use the registry's factory.
use super::{Profile, Reviewed};
use crate::managed_runtime::{self, LinuxSourceRecipe};
use serde::Deserialize;
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeMap,
    fs,
    io::Read,
    os::unix::fs::{MetadataExt, PermissionsExt},
    path::{Path, PathBuf},
};

const MANIFEST: &str = include_str!("../../../../../../patches/acp-model-source/aionrs/linux.json");
const ASSETS: &[(&str, &str)] = &[
    (
        "install_linux.py",
        include_str!("../../../../../../patches/acp-model-source/aionrs/install_linux.py"),
    ),
    (
        "build_linux_common.py",
        include_str!("../../../../../../patches/acp-model-source/aionrs/build_linux_common.py"),
    ),
    (
        "prepare_graph_grammars.py",
        include_str!("../../../../../../patches/acp-model-source/aionrs/prepare_graph_grammars.py"),
    ),
    (
        "prepare_graph_linux.py",
        include_str!("../../../../../../patches/acp-model-source/aionrs/prepare_graph_linux.py"),
    ),
    (
        "linux-rustcodegraph.json",
        include_str!("../../../../../../patches/acp-model-source/aionrs/linux-rustcodegraph.json"),
    ),
    (
        "linux-rustcodegraph.patch",
        include_str!("../../../../../../patches/acp-model-source/aionrs/linux-rustcodegraph.patch"),
    ),
    (
        "read-only-skills.patch",
        include_str!("../../../../../../patches/acp-model-source/aionrs/read-only-skills.patch"),
    ),
    (
        "linux-mcp-call-id.patch",
        include_str!("../../../../../../patches/acp-model-source/aionrs/linux-mcp-call-id.patch"),
    ),
    (
        "linux-unix-relay.patch",
        include_str!("../../../../../../patches/acp-model-source/aionrs/linux-unix-relay.patch"),
    ),
    (
        "linux-readonly-entry.patch",
        include_str!(
            "../../../../../../patches/acp-model-source/aionrs/linux-readonly-entry.patch"
        ),
    ),
    (
        "linux-host-fs.patch",
        include_str!("../../../../../../patches/acp-model-source/aionrs/linux-host-fs.patch"),
    ),
];

const REVIEWED: Reviewed = Reviewed {
    supports_target,
    discover,
    discover_host: Some(discover),
    verify_launch,
    install: |_| {
        Box::pin(async { Err("AionRS source builds require the registry factory".into()) })
    },
};
pub(super) const PROFILE: Profile = Profile::SourceBuiltDerived {
    reviewed: &REVIEWED,
    recipe,
    build: |root, log| Box::pin(build(root, log)),
};

#[derive(Deserialize)]
struct Manifest {
    version: String,
    revision: String,
    source_sha256: String,
    patches: BTreeMap<String, String>,
    helpers: BTreeMap<String, String>,
    prepared_tree_sha256: String,
    toolchain: String,
    targets: BTreeMap<String, u16>,
    outputs: BTreeMap<PathBuf, bool>,
    extra_libraries: BTreeMap<String, Vec<String>>,
    reviewed_files: BTreeMap<String, BTreeMap<PathBuf, String>>,
    reviewed_receipts: BTreeMap<String, serde_json::Value>,
}

fn manifest() -> Result<Manifest, String> {
    let value: Manifest =
        serde_json::from_str(MANIFEST).map_err(|_| "Invalid AionRS Linux source recipe")?;
    for (name, content) in ASSETS {
        let expected = value.patches.get(*name).or_else(|| value.helpers.get(*name));
        if expected != Some(&hex::encode(Sha256::digest(content.as_bytes()))) {
            return Err("AionRS Linux build input differs from its compiled digest".into());
        }
    }
    Ok(value)
}

fn native_target() -> String {
    format!("{}-unknown-linux-gnu", std::env::consts::ARCH)
}

fn recipe_digest() -> Result<String, String> {
    let mut value: serde_json::Value =
        serde_json::from_str(MANIFEST).map_err(|_| "Invalid AionRS recipe")?;
    let object = value.as_object_mut().ok_or("Invalid AionRS recipe object")?;
    object.remove("reviewed_files");
    object.remove("reviewed_engine_sha256");
    object.remove("reviewed_receipts");
    let bytes =
        serde_json::to_vec(&sorted_json(value)).map_err(|_| "Invalid AionRS recipe digest")?;
    Ok(hex::encode(Sha256::digest(bytes)))
}

fn sorted_json(value: serde_json::Value) -> serde_json::Value {
    match value {
        serde_json::Value::Object(map) => serde_json::Value::Object(
            map.into_iter()
                .collect::<BTreeMap<_, _>>()
                .into_iter()
                .map(|(key, value)| (key, sorted_json(value)))
                .collect(),
        ),
        serde_json::Value::Array(values) => {
            serde_json::Value::Array(values.into_iter().map(sorted_json).collect())
        }
        value => value,
    }
}

fn output_layout(m: &Manifest, target: &str) -> Result<BTreeMap<PathBuf, bool>, String> {
    let mut files = m.outputs.clone();
    for library in m.extra_libraries.get(target).ok_or("Missing AionRS library layout")? {
        if Path::new(library).components().count() != 1
            || library.starts_with('.')
            || !library.ends_with(".so") && !library.contains(".so.")
        {
            return Err("Invalid AionRS library path".into());
        }
        files.insert(Path::new("libraries").join(library), false);
    }
    Ok(files)
}

fn receipt_bytes(value: serde_json::Value) -> Result<Vec<u8>, String> {
    let mut bytes = serde_json::to_vec_pretty(&sorted_json(value))
        .map_err(|_| "Invalid reviewed AionRS receipt")?;
    bytes.push(b'\n');
    Ok(bytes)
}

fn reviewed_outputs(
    m: &Manifest,
    target: &str,
    bridge: &str,
) -> Result<Option<BTreeMap<PathBuf, String>>, String> {
    let Some(files) = m.reviewed_files.get(target) else { return Ok(None) };
    let mut files = files.clone();
    let mut template = m
        .reviewed_receipts
        .get(target)
        .cloned()
        .ok_or("Missing independently reviewed AionRS receipt template")?;
    if !template["sha256"].is_null()
        || !template["files"]["aionrs-acp"]["sha256"].is_null()
        || files.contains_key(Path::new("aionrs-acp"))
        || files.contains_key(Path::new("build-receipt.json"))
    {
        return Err("AionRS review data contains a self-referential bridge digest".into());
    }
    template["sha256"] = bridge.into();
    template["files"]["aionrs-acp"]["sha256"] = bridge.into();
    files.insert("aionrs-acp".into(), bridge.into());
    files
        .insert("build-receipt.json".into(), hex::encode(Sha256::digest(receipt_bytes(template)?)));
    Ok(Some(files))
}

fn recipe_for(m: &Manifest, target: &str) -> Result<Option<LinuxSourceRecipe>, String> {
    if !m.targets.contains_key(target) {
        return Ok(None);
    }
    let reviewed_files = if m.reviewed_files.contains_key(target) {
        reviewed_outputs(m, target, &packaged_bridge()?.1)?
    } else {
        None
    };
    Ok(Some(LinuxSourceRecipe {
        revision: m.revision.clone(),
        version: m.version.clone(),
        target: target.into(),
        recipe_sha256: recipe_digest()?,
        entry: "aionrs-acp".into(),
        args: vec![],
        native: None,
        files: output_layout(m, target)?,
        reviewed_files,
    }))
}

fn recipe() -> Result<Option<LinuxSourceRecipe>, String> {
    if !managed_runtime::LINUX_GNU {
        return Ok(None);
    }
    recipe_for(&manifest()?, &native_target())
}

fn supports_target() -> bool {
    managed_runtime::LINUX_GNU && manifest().is_ok_and(|m| m.targets.contains_key(&native_target()))
}

fn hash_file(path: &Path, executable: bool) -> Result<String, String> {
    let metadata = path.symlink_metadata().map_err(|_| "Missing AionRS runtime file")?;
    if !metadata.is_file()
        || metadata.nlink() != 1
        || !matches!(metadata.uid(), 0) && metadata.uid() != unsafe { libc::geteuid() }
        || metadata.permissions().mode() & 0o022 != 0
        || (executable && metadata.permissions().mode() & 0o111 == 0)
        || path.canonicalize().ok().as_deref() != Some(path)
    {
        return Err("Invalid AionRS runtime file or permissions".into());
    }
    let mut input = fs::File::open(path).map_err(|_| "Cannot open AionRS runtime file")?;
    let mut result = Sha256::new();
    let mut buffer = [0; 65536];
    loop {
        let count = input.read(&mut buffer).map_err(|_| "Cannot hash AionRS runtime file")?;
        if count == 0 {
            break;
        }
        result.update(&buffer[..count]);
    }
    Ok(hex::encode(result.finalize()))
}

fn packaged_bridge() -> Result<(PathBuf, String), String> {
    let executable = std::env::current_exe().map_err(|_| "Missing ShiJu executable")?;
    packaged_bridge_for(&executable)
}

fn packaged_bridge_for(executable: &Path) -> Result<(PathBuf, String), String> {
    let path = executable.with_file_name("aionrs-acp");
    // Validate the companion on every operation and use that same measurement.
    // A symlink must not change the companion trust boundary.
    let digest = hash_file(&path, true)?;
    Ok((path, digest))
}

fn verify_elf(path: &Path, machine: u16) -> Result<(), String> {
    let mut header = [0; 20];
    fs::File::open(path)
        .and_then(|mut file| file.read_exact(&mut header))
        .map_err(|_| "Invalid AionRS ELF header")?;
    if &header[..7] != b"\x7fELF\x02\x01\x01"
        || !matches!(u16::from_le_bytes([header[16], header[17]]), 2 | 3)
        || u16::from_le_bytes([header[18], header[19]]) != machine
    {
        return Err("AionRS ELF target mismatch".into());
    }
    Ok(())
}

fn verified_entry(
    root: &Path,
    m: &Manifest,
    target: &str,
    bridge_digest: &str,
) -> Result<Option<PathBuf>, String> {
    let Some(reviewed) = reviewed_outputs(m, target, bridge_digest)? else { return Ok(None) };
    let root = match root.canonicalize() {
        Ok(root) => root,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(_) => return Err("Cannot resolve AionRS runtime root".into()),
    };
    let runtime = root.join(&m.revision);
    if !runtime.try_exists().map_err(|_| "Cannot inspect AionRS runtime")? {
        return Ok(None);
    }
    if runtime.is_symlink() || !runtime.is_dir() {
        return Err("Invalid AionRS runtime directory".into());
    }
    let files = output_layout(m, target)?;
    if files.len() != reviewed.len() || files.keys().any(|name| !reviewed.contains_key(name)) {
        return Err("Incomplete independently reviewed AionRS file map".into());
    }
    for (name, executable) in &files {
        if hash_file(&runtime.join(name), *executable)? != reviewed[name] {
            return Err("AionRS runtime differs from the independently reviewed file map".into());
        }
    }
    for name in ["aionrs", "aionrs-acp", "rustcodegraph"] {
        verify_elf(&runtime.join(name), m.targets[target])?;
    }
    let receipt: serde_json::Value = serde_json::from_slice(
        &fs::read(runtime.join("build-receipt.json")).map_err(|_| "Missing AionRS receipt")?,
    )
    .map_err(|_| "Invalid AionRS receipt")?;
    if receipt["version"] != m.version
        || receipt["target"] != target
        || receipt["source_sha256"] != m.source_sha256
        || receipt["prepared_tree_sha256"] != m.prepared_tree_sha256
        || receipt["patches"]
            != serde_json::to_value(&m.patches).map_err(|_| "Invalid AionRS patches")?
        || receipt["compiler"]["release"] != m.toolchain
        || receipt["recipe_sha256"] != recipe_digest()?
        || receipt["sha256"] != bridge_digest
        || reviewed.get(Path::new("aionrs-acp")).map(String::as_str) != Some(bridge_digest)
    {
        return Err("AionRS source build provenance mismatch".into());
    }
    Ok(Some(runtime.join("aionrs-acp")))
}

fn discover(root: &Path) -> Result<Option<(String, Vec<String>)>, String> {
    let m = manifest()?;
    if !m.reviewed_files.contains_key(&native_target()) {
        return Ok(None);
    }
    let (_, bridge_digest) = packaged_bridge()?;
    Ok(verified_entry(root, &m, &native_target(), &bridge_digest)?
        .map(|path| (path.to_string_lossy().into_owned(), vec![])))
}

fn verify_launch(root: &Path, command: &Path, args: &[String]) -> Result<(), String> {
    let m = manifest()?;
    let owns = |path: &Path, root: &Path| {
        path.strip_prefix(root)
            .ok()
            .and_then(|p| p.components().next())
            .is_some_and(|p| p.as_os_str().to_string_lossy().starts_with("aionrs-"))
    };
    let canonical = root.canonicalize().ok();
    if !owns(command, root)
        && !canonical.as_ref().is_some_and(|root| {
            owns(command, root) || command.canonicalize().is_ok_and(|path| owns(&path, root))
        })
    {
        return Ok(());
    }
    if !args.is_empty() {
        return Err("Unexpected AionRS launch arguments".into());
    }
    let (expected, _) = discover(root)?.ok_or("No reviewed AionRS runtime is installed")?;
    if command != Path::new(&expected) && command != root.join(m.revision).join("aionrs-acp") {
        return Err("Unexpected AionRS launch path".into());
    }
    Ok(())
}

async fn build(root: &Path, log: &mut crate::install::InstallLog) -> Result<(), String> {
    manifest()?;
    let (bridge, _) = packaged_bridge()?;
    verify_elf(&bridge, manifest()?.targets[&native_target()])?;
    fs::write(root.join("linux.json"), MANIFEST).map_err(|_| "Cannot stage AionRS recipe")?;
    for (name, content) in ASSETS {
        fs::write(root.join(name), content).map_err(|_| "Cannot stage AionRS build input")?;
    }
    let text = |path: &Path| path.to_str().map(str::to_owned).ok_or("Invalid AionRS build path");
    crate::install::run_installer(
        log,
        "Build pinned AionRS Linux runtime",
        "/usr/bin/python3",
        &[
            "-I",
            &text(&root.join("install_linux.py"))?,
            "--output",
            &text(root)?,
            "--bridge",
            &text(&bridge)?,
        ],
    )
    .await
}

#[cfg(test)]
#[path = "aionrs_linux_tests.rs"]
mod tests;

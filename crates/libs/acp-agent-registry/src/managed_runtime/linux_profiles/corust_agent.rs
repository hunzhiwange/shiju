use super::Artifact;
use serde::Deserialize;
use std::collections::BTreeMap;

const MANIFEST: &str =
    include_str!("../../../../../../patches/acp-model-source/corust-agent/linux-x64.json");
const INSTALLER: &str =
    include_str!("../../../../../../patches/acp-model-source/corust-agent/install_linux.py");

#[derive(Deserialize)]
struct Manifest {
    version: String,
    target: String,
    artifact_url: String,
    archive_sha256: String,
    bin: String,
    files: BTreeMap<String, String>,
}

pub(super) fn artifact(target: &str) -> Result<Option<Artifact>, String> {
    let manifest: Manifest =
        serde_json::from_str(MANIFEST).map_err(|_| "Invalid Corust Linux CLI contract")?;
    if manifest.target != target {
        return Ok(None);
    }
    Ok(Some(Artifact {
        directory: format!("corust-agent-{}-linux-x64-native", manifest.version),
        version: manifest.version,
        executable_sha256: manifest
            .files
            .get(&manifest.bin)
            .ok_or("Missing Corust Linux executable digest")?
            .clone(),
        archive_entry: Some(manifest.bin.clone()),
        bin: manifest.bin,
        args: vec![],
        url: manifest.artifact_url,
        archive_sha256: Some(manifest.archive_sha256),
        installer_assets: &[("install_linux.py", INSTALLER), ("linux-x64.json", MANIFEST)],
    }))
}

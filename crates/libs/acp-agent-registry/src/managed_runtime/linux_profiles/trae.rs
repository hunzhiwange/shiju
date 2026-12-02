use super::{Artifact, manifest_artifact};

const MANIFEST: &str = include_str!("../../../../../../patches/acp-model-source/trae/linux.json");
const INSTALLER: &str =
    include_str!("../../../../../../patches/acp-model-source/trae/install_linux_native.py");

pub(super) fn artifact(arch: &str) -> Result<Option<Artifact>, String> {
    let mut artifact = manifest_artifact(MANIFEST, arch, |_, _| {})?;
    if let Some(artifact) = &mut artifact {
        artifact.installer_assets =
            &[("install_linux_native.py", INSTALLER), ("linux.json", MANIFEST)];
    }
    Ok(artifact)
}

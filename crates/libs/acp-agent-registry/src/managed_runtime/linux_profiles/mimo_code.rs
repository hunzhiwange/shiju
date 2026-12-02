use super::{Artifact, manifest_artifact};

const MANIFEST: &str =
    include_str!("../../../../../../patches/acp-model-source/mimo-code/linux.json");

pub(super) fn artifact(target: &str) -> Result<Option<Artifact>, String> {
    manifest_artifact(MANIFEST, target, |manifest, _| {
        manifest.directory = Some(format!("mimo-code-{}-linux-cli-v1", manifest.version));
        manifest.archive_entry = Some(manifest.bin.clone());
        manifest.args = vec!["acp".into()];
    })
}

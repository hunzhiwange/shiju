use super::{Artifact, manifest_artifact};

const MANIFEST: &str =
    include_str!("../../../../../../patches/acp-model-source/poolside/linux.json");

pub(super) fn artifact(target: &str) -> Result<Option<Artifact>, String> {
    manifest_artifact(MANIFEST, target, |manifest, target| {
        manifest.directory = Some(format!("poolside-{}-linux-cli-v1", manifest.version));
        manifest.archive_entry = target.archive_member.take();
        manifest.bin = "pool".into();
        manifest.args = vec!["acp".into()];
    })
}

//! Fixed Linux CLI-local profiles. Host-managed capabilities retain their own review gates.
use super::{
    linux_cli::{Artifact, manifest_artifact},
    omp, stakpak, vtcode,
};

#[path = "linux_profiles/corust_agent.rs"]
mod corust_agent;
#[path = "linux_profiles/mimo_code.rs"]
mod mimo_code;
#[path = "linux_profiles/poolside.rs"]
mod poolside;
#[path = "linux_profiles/trae.rs"]
mod trae;

pub(super) fn artifact(agent: &str, arch: &str) -> Result<Option<Artifact>, String> {
    let triple = format!("{arch}-unknown-linux-gnu");
    match agent {
        "corust-agent" => corust_agent::artifact(&triple),
        "mimo-code" => mimo_code::artifact(&triple),
        "omp" => manifest_artifact(omp::MANIFEST, &triple, |manifest, _| {
            manifest.directory = Some(format!("omp-{}-linux-cli-{arch}", manifest.version));
        }),
        "poolside" => poolside::artifact(&triple),
        "stakpak" => manifest_artifact(stakpak::LINUX_CLI_CONTRACT, arch, |manifest, _| {
            manifest.archive_entry = Some(manifest.bin.clone());
        }),
        "trae" => trae::artifact(arch),
        "vtcode" => manifest_artifact(vtcode::LINUX_CLI_CONTRACT, arch, |_, _| {}),
        _ => Ok(None),
    }
}

//! Goose's reviewed native scanner appends the request-owned skill view.
use agent_config::schema::AcpAgentConfig;

#[cfg(not(windows))]
const COEXISTENCE_PATCH: &str = "3b75b96dc038b60f294de02354de34150a204e5e08f51a5bd37ff9095898ebcb";
const ROOT_ENV: &str = "SHIJU_GOOSE_SKILL_ROOT";

pub(super) fn configure(
    config: &mut AcpAgentConfig,
    view: Option<&super::MountedSkills>,
) -> Result<(), super::Error> {
    if config.env.contains_key(ROOT_ENV) {
        return Err(super::super::acp_option_error(
            "conflicting Goose skill directory environment",
        ));
    }
    let root = if let Some(view) = view {
        view.0.validate().map_err(super::super::to_api_error)?;
        acp_agent_registry::verify_reviewed_agent_executable("goose", &config.command)
            .map_err(super::super::to_api_error)?;
        // The registry also recognizes stock or legacy artifacts. Require the
        // platform's coexistence receipt before passing any session data.
        let receipt = std::path::Path::new(&config.command)
            .canonicalize()
            .map_err(super::super::to_api_error)?
            .parent()
            .unwrap()
            .join("build-receipt.json");
        let receipt: serde_json::Value =
            serde_json::from_slice(&std::fs::read(receipt).map_err(super::super::to_api_error)?)
                .map_err(super::super::to_api_error)?;
        #[cfg(not(windows))]
        let reviewed = receipt["patch_sha256"] == COEXISTENCE_PATCH;
        #[cfg(windows)]
        let reviewed = {
            let (local, model) = acp_agent_registry::windows_acp_model_sources("goose");
            (local || model) && windows_receipt_matches(&receipt)
        };
        if !reviewed {
            return Err(super::super::acp_option_error(
                "Goose skill scanner requires the reviewed coexistence patch",
            ));
        }
        view.0.root().to_string_lossy().into_owned()
    } else {
        // Mask inherited session roots while leaving native discovery on.
        String::new()
    };
    config.env.insert(ROOT_ENV.into(), root);
    Ok(())
}

#[cfg(windows)]
fn windows_receipt_matches(receipt: &serde_json::Value) -> bool {
    let architecture = match std::env::consts::ARCH {
        "x86_64" => "x64",
        "aarch64" => "arm64",
        _ => return false,
    };
    serde_json::from_str::<serde_json::Value>(include_str!(
        "../../../../../../patches/acp-model-source/goose/windows-source.json"
    ))
    .is_ok_and(|source| {
        ["version", "source_sha256", "patch_sha256", "lock_sha256"]
            .iter()
            .all(|key| receipt[*key].is_string() && receipt[*key] == source[*key])
            && receipt["target"] == source["targets"][architecture]
            && receipt["architecture"] == architecture
    })
}

#[cfg(test)]
#[path = "goose_tests.rs"]
mod tests;

#[cfg(all(test, windows))]
#[path = "goose_windows_tests.rs"]
mod windows_tests;

//! Supplier bootstrap overrides are derived from the reviewed script identity.
use std::{collections::HashMap, path::Path};

pub(super) fn pin_environment(
    env: &mut HashMap<String, String>,
    bootstrap: &Path,
    cli_local: bool,
) -> Result<(), &'static str> {
    #[cfg(not(windows))]
    let _ = cli_local;
    #[cfg(windows)]
    {
        let managed_key = |key: &str| {
            let key = key.to_ascii_uppercase();
            matches!(
                key.as_str(),
                "SHIJU_QWEN_MODEL_LOCK"
                    | "SHIJU_QWEN_GENERATION_CONFIG"
                    | "SHIJU_QWEN_SKILL_ROOT"
                    | "SHIJU_QWEN_MANAGED"
                    | "VW_ACP_LAUNCH_REFERENCE"
                    | "VW_ACP_CONNECTION_RELAY"
            )
        };
        if cli_local
            && (env.keys().any(|key| managed_key(key))
                || std::env::vars_os()
                    .any(|(key, value)| !value.is_empty() && managed_key(&key.to_string_lossy())))
        {
            return Err("Qwen native-account launch conflicts with a managed session environment");
        }
        // Windows environment keys are case-insensitive. Remove aliases before
        // publishing canonical values so HashMap iteration cannot select a stale pin.
        const OVERRIDES: &[&str] = &[
            "QWEN_CODE_RELAUNCH_ARGS",
            "QWEN_CODE_LAUNCHER_PATH",
            "QWEN_CODE_STARTUP_VERSION",
            "QWEN_CODE_MANAGED_NPM_PIN",
            "QWEN_CODE_MANAGED_NPM_ROOT",
            "QWEN_CODE_MANAGED_NPM_UPDATE",
            "QWEN_CODE_PENDING_COMPILE_CACHE",
            "QWEN_CODE_CLI",
            "NODE_OPTIONS",
            "NODE_PATH",
        ];
        env.retain(|key, _| !OVERRIDES.iter().any(|name| key.eq_ignore_ascii_case(name)));
        for key in OVERRIDES {
            env.insert((*key).into(), String::new());
        }
    }
    env.insert(
        "QWEN_CODE_MANAGED_NPM_PIN".into(),
        serde_json::json!({
            "bootstrap": bootstrap,
            "version": null,
            "updateRoot": bootstrap.parent().expect("reviewed Qwen bootstrap has a parent"),
        })
        .to_string(),
    );
    Ok(())
}

#[cfg(all(test, windows))]
#[path = "qwen_launch_tests.rs"]
mod tests;

use super::{AppId, AppRuntimeKind};
use serde_json::json;

#[test]
fn cc_apps_catalog_roundtrip_all_public_ids() {
    for id in [
        "claude",
        "claude-desktop",
        "codex",
        "gemini",
        "grokbuild",
        "opencode",
        "openclaw",
        "hermes",
        "pi",
        "mcode",
        "kimi",
        "dsh",
        "agy",
        "omp",
    ] {
        let parsed: AppId = serde_json::from_value(json!(id)).unwrap();
        assert!(parsed.is_standard_catalog_app(), "{id}");
        assert_eq!(parsed.is_workbench_catalog_cli(), id != "claude-desktop", "{id}");
        assert_eq!(serde_json::to_value(parsed).unwrap(), json!(id));
    }
}
#[test]
fn cc_apps_catalog_roundtrip_acp_only_public_ids() {
    for id in [
        "aionrs",
        "amp",
        "auggie",
        "autohand",
        "codebuddy",
        "copilot",
        "corust-agent",
        "cortex-code",
        "cursor",
        "deepagents",
        "dimcode",
        "dirac",
        "droid",
        "glm-agent",
        "goose",
        "harn",
        "iflow",
        "junie",
        "kilocode",
        "kiro",
        "mimo-code",
        "nova",
        "poolside",
        "qoder",
        "qwen",
        "shiju",
        "sigit",
        "snow",
        "stakpak",
        "trae",
        "vibe",
        "vtcode",
    ] {
        let parsed: AppId = serde_json::from_value(json!(id)).unwrap();
        assert!(!parsed.is_standard_catalog_app(), "{id}");
        assert_eq!(
            parsed.is_workbench_catalog_cli(),
            !matches!(id, "shiju" | "corust-agent" | "deepagents" | "glm-agent"),
            "{id}",
        );
        assert_eq!(serde_json::to_value(parsed).unwrap(), json!(id));
    }
}
#[test]
fn cc_apps_catalog_roundtrip_rejects_unknown_and_internal_ids() {
    for id in [
        "grok",
        "antigravity",
        "amp-acp",
        "glm-acp-agent",
        "employee-acp",
        "unknown",
        "Claude",
        "claude_desktop",
        "claudeDesktop",
        "",
        " codex",
    ] {
        assert!(serde_json::from_value::<AppId>(json!(id)).is_err(), "{id}");
    }
}
#[test]
fn cc_apps_catalog_roundtrip_distinct_runtime_kinds() {
    let mut parsed = Vec::new();
    for kind in ["native_cli", "acp_adapter", "review_runtime", "desktop_app", "editor_integration"]
    {
        let value: AppRuntimeKind = serde_json::from_value(json!(kind)).unwrap();
        assert!(!parsed.contains(&value));
        parsed.push(value);
        assert_eq!(serde_json::to_value(value).unwrap(), json!(kind));
    }
    assert!(serde_json::from_value::<AppRuntimeKind>(json!("cli")).is_err());
}
#[test]
fn cc_apps_catalog_roundtrip_entries_preserves_runtime_identity() {
    let wire = json!([{"id": "grokbuild", "name": "Grok Build", "cliCommand": "grok", "runtimeKinds": ["native_cli", "acp_adapter"]}, {"id": "claude-desktop", "name": "Claude Desktop", "cliCommand": null, "runtimeKinds": ["desktop_app"]}]);
    let response: Vec<super::AppCatalogEntry> = serde_json::from_value(wire.clone()).unwrap();
    assert_eq!(serde_json::to_value(response).unwrap(), wire);
    let mut invalid = wire;
    invalid[0]["id"] = json!("grok");
    assert!(serde_json::from_value::<Vec<super::AppCatalogEntry>>(invalid).is_err());
    let empty: Vec<super::AppCatalogEntry> = serde_json::from_value(json!([])).unwrap();
    assert!(empty.is_empty());
}

use super::acp_projection::*;
use crate::catalog::{Operation, SupportState, catalog};
use acp_agent_registry::agent_registry::{
    built_in_agent_key, built_in_agent_labels, built_in_backend_for_profile,
};
use std::collections::{BTreeMap, HashSet};
use vw_api_app_identity::{AppId, AppRuntimeKind};

fn expected_acp_identities() -> BTreeMap<&'static str, AppId> {
    use AppId::*;

    BTreeMap::from([
        ("aionrs", Aionrs),
        ("amp-acp", Amp),
        ("antigravity", Agy),
        ("auggie", Auggie),
        ("autohand", Autohand),
        ("claude", Claude),
        ("codebuddy", CodeBuddy),
        ("codex", Codex),
        ("copilot", Copilot),
        ("cortex-code", CortexCode),
        ("corust-agent", CorustAgent),
        ("cursor", Cursor),
        ("deepagents", DeepAgents),
        ("dimcode", DimCode),
        ("dirac", Dirac),
        ("droid", Droid),
        ("employee-acp", ShiJu),
        ("gemini", Gemini),
        ("glm-acp-agent", GlmAgent),
        ("goose", Goose),
        ("grok", GrokBuild),
        ("harn", Harn),
        ("hermes", Hermes),
        ("iflow", Iflow),
        ("junie", Junie),
        ("kilocode", KiloCode),
        ("kimi", Kimi),
        ("kiro", Kiro),
        ("mimo-code", MiMoCode),
        ("nova", Nova),
        ("omp", Omp),
        ("openclaw", OpenClaw),
        ("opencode", OpenCode),
        ("pi", Pi),
        ("poolside", Poolside),
        ("qoder", Qoder),
        ("qwen", Qwen),
        ("sigit", Sigit),
        ("snow", Snow),
        ("stakpak", Stakpak),
        ("trae", Trae),
        ("vibe", Vibe),
        ("vtcode", VtCode),
    ])
}

#[test]
fn cc_apps_workbench_activity_identity_sets_are_exact() {
    use AppId::*;

    fn assert_members<T: Eq + std::hash::Hash + std::fmt::Debug>(
        actual: &HashSet<T>,
        expected: &HashSet<T>,
    ) {
        assert!(
            actual == expected,
            "missing: {:?}, unexpected: {:?}",
            expected.difference(actual).collect::<Vec<_>>(),
            actual.difference(expected).collect::<Vec<_>>()
        );
    }

    let expected = expected_acp_identities();
    let keys: HashSet<_> = built_in_agent_labels().map(|(key, _)| key).collect();
    assert_members(&keys, &expected.keys().copied().collect());
    let mut acp = HashSet::new();
    for key in keys {
        let id = native_cli_app_id(key).unwrap_or_else(|| panic!("missing mapping for {key}"));
        assert_eq!(id, expected[key], "{key}");
        assert!(acp.insert(id), "duplicate product for {key}");
        let public_id = match key {
            "amp-acp" => "amp",
            "antigravity" => "agy",
            "employee-acp" => "shiju",
            "glm-acp-agent" => "glm-agent",
            "grok" => "grokbuild",
            _ => key,
        };
        assert_eq!(serde_json::to_value(id).unwrap(), public_id, "{key}");
        assert_eq!(built_in_backend_for_profile(&format!("acp-{key}")), Some(key));
        if public_id != key {
            assert_eq!(built_in_backend_for_profile(&format!("acp-{public_id}")), None);
        }
    }
    assert_eq!(acp.len(), 43);
    for alias in ["Auggie-CLI", "codex cli", "claude-legacy", "mcode", "dsh"] {
        assert_eq!(built_in_backend_for_profile(&format!("acp-{alias}")), None, "{alias}");
    }

    // Only the standard catalog supplies native entries. ACP projection also marks
    // adapter-only products as NativeCli, including the protected ShiJu command.
    let native: HashSet<_> = catalog()
        .iter()
        .filter(|app| app.metadata.runtime_kinds.contains(&AppRuntimeKind::NativeCli))
        .map(|app| app.metadata.id)
        .collect();
    let shared = HashSet::from([
        Claude, Codex, Gemini, GrokBuild, OpenCode, OpenClaw, Hermes, Pi, Kimi, Agy, Omp,
    ]);
    let native_only = HashSet::from([Mcode, Dsh]);
    assert_eq!(serde_json::to_value(Mcode).unwrap(), "mcode");
    assert_eq!(serde_json::to_value(Dsh).unwrap(), "dsh");
    assert_members(&native, &shared.union(&native_only).copied().collect());
    assert_members(&native.intersection(&acp).copied().collect(), &shared);
    assert_members(&native.difference(&acp).copied().collect(), &native_only);

    let acp_only = HashSet::from([
        // Protected employee session (4).
        ShiJu,
        // Reference list (7).
        Amp, Copilot, Cursor, Droid, KiloCode, Kiro, Qoder, Qwen,
        // CLI and editor entry points (8).
        Auggie, Autohand, CodeBuddy, DimCode, Iflow, Sigit, Snow, Trae,
        // Standalone distributions (9).
        CortexCode, Goose, Harn, Junie, MiMoCode, Nova, Poolside, Stakpak, Vibe, VtCode,
        // Protocol adapters (10).
        Aionrs, CorustAgent, DeepAgents, Dirac, GlmAgent,
    ]);
    assert_members(&acp.difference(&native).copied().collect(), &acp_only);

    let products: HashSet<_> = native.union(&acp).copied().collect();
    assert_members(&products, &expected.values().copied().chain(native_only).collect());
    assert_eq!(products.len(), 45);
    let apps = catalog_with_acp();
    assert_eq!(apps.len(), 46);
    for (kind, ids) in [(AppRuntimeKind::AcpAdapter, &acp), (AppRuntimeKind::NativeCli, &products)] {
        let projected = apps
            .iter()
            .filter(|app| app.metadata.runtime_kinds.contains(&kind))
            .map(|app| app.metadata.id)
            .collect();
        assert_members(&projected, ids);
    }
    assert!(apps.iter().any(|app| app.metadata.id == ClaudeDesktop));
}

#[test]
fn cc_apps_acp_projection_native_cli_identity_matches_all_builtins() {
    use AppId::*;

    let expected = expected_acp_identities();
    let registered: Vec<_> = built_in_agent_labels().collect();
    assert_eq!(registered.len(), 43);
    assert_eq!(
        registered.iter().map(|(key, _)| *key).collect::<HashSet<_>>(),
        expected.keys().copied().collect()
    );

    let apps = catalog_with_acp();
    let projected: HashSet<_> = apps
        .iter()
        .filter(|app| app.metadata.runtime_kinds.contains(&AppRuntimeKind::AcpAdapter))
        .map(|app| app.metadata.id)
        .collect();
    assert_eq!(projected.len(), 43);
    assert_eq!(apps.len(), 46);
    assert_eq!(apps.iter().map(|app| app.metadata.id).collect::<HashSet<_>>().len(), apps.len());

    for (key, label) in registered {
        let id = expected[key];
        assert_eq!(native_cli_app_id(key), Some(id), "{key}");
        assert!(projected.contains(&id), "{key}");
        let app = apps.iter().find(|app| app.metadata.id == id).unwrap();
        assert!(app.metadata.runtime_kinds.contains(&AppRuntimeKind::NativeCli), "{key}");
        if !id.is_standard_catalog_app() {
            let (name, cli) =
                if id == ShiJu { ("ShiJu CLI", Some("shiju")) } else { (label, None) };
            assert_eq!(
                (app.metadata.name.as_str(), app.metadata.cli_command.as_deref()),
                (name, cli)
            );
            for operation in Operation::ALL {
                assert_eq!(app.capability(operation).state, SupportState::Unsupported, "{key}");
            }
        }
    }

    let amp = apps.iter().find(|app| app.metadata.id == Amp).unwrap();
    assert_eq!(amp.metadata.name, "Amp");
    assert_eq!(built_in_agent_key("Auggie-CLI"), Some("auggie"));
    assert_eq!(built_in_agent_key("codex cli"), Some("codex"));
    for key in [
        "amp",
        "agy",
        "grokbuild",
        "shiju",
        "claude-legacy",
        "Auggie-CLI",
        "codex cli",
        "Claude",
        " codex ",
        "npx",
        "kiro-cli",
        "cursor-agent",
        "mcode",
        "dsh",
        "claude-desktop",
        "new-builtin",
        "",
    ] {
        assert_eq!(native_cli_app_id(key), None, "{key}");
    }
}

#[test]
fn cc_apps_acp_projection_preserves_registry_entries_and_legacy_view() {
    let projection = acp_registry();
    assert_eq!(projection, acp_agent_registry::built_in_agent_specs());
    assert_eq!(legacy_registry(), acp_agent_registry::built_in_agent_registry());
    assert!(legacy_registry().contains_key("claude-legacy"));
}

#[test]
fn cc_apps_acp_projection_preserves_registry_multiple_forms() {
    let apps = catalog_with_acp();
    let standard = catalog();
    assert_eq!(standard.len(), 14);
    for (ordinary, projected) in standard.iter().zip(&apps) {
        assert_eq!(ordinary.metadata.id, projected.metadata.id);
        assert_eq!(ordinary.metadata.name, projected.metadata.name);
        assert_eq!(ordinary.metadata.cli_command, projected.metadata.cli_command);
        for operation in Operation::ALL {
            assert_eq!(ordinary.capability(operation), projected.capability(operation));
        }
    }
    let claude = apps.iter().find(|app| app.metadata.id == AppId::Claude).unwrap();
    assert_eq!(
        claude.metadata.runtime_kinds,
        vec![AppRuntimeKind::NativeCli, AppRuntimeKind::AcpAdapter]
    );
    let desktop = apps.iter().find(|app| app.metadata.id == AppId::ClaudeDesktop).unwrap();
    assert_eq!(desktop.metadata.runtime_kinds, vec![AppRuntimeKind::DesktopApp]);
    let registry = acp_registry();
    assert_eq!(registry, acp_agent_registry::built_in_agent_specs());
    assert!(registry.contains_key("qwen"), "ACP registry remains the source of adapter commands");
}

#[test]
fn cc_apps_acp_projection_preserves_registry_review_gate() {
    for name in acp_registry().keys() {
        assert_eq!(reviewed_command(name), acp_agent_registry::reviewed_agent_command(name));
    }
    assert!(reviewed_command("claude-legacy").is_err());
    assert!(reviewed_command("arbitrary-command").is_err());
    assert!(verify_reviewed_executable("pi", "pi").is_err());
    assert!(verify_reviewed_executable("arbitrary-command", "anything").is_err());
}

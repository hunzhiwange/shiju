use super::acp_projection::*;
use crate::catalog::{Operation, SupportState, catalog};
use crate::preferences::{HostPlatform, default_user_preferences, normalize_preferences};
use acp_agent_registry::agent_registry::{built_in_agent_key, built_in_agent_labels};
use std::collections::{BTreeMap, HashSet};
use vw_api_app_identity::{AppHostPreferences, AppId, AppRuntimeKind, AppWslPreference};

#[test]
fn cc_apps_acp_projection_native_cli_identity_matches_all_builtins() {
    use AppId::*;

    let expected = BTreeMap::from([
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
    ]);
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
fn cc_apps_acp_projection_keeps_ordinary_preferences_scoped() {
    let mut user = default_user_preferences();
    let empty = AppHostPreferences::default();
    user.visible_apps.push(AppId::Amp);
    assert!(normalize_preferences(user, empty.clone(), &empty, HostPlatform::Windows).is_err());

    let host = AppHostPreferences {
        wsl_shells: vec![AppWslPreference { app_id: AppId::Amp, shell: None, flag: None }],
        ..Default::default()
    };
    assert!(
        normalize_preferences(default_user_preferences(), host, &empty, HostPlatform::Windows)
            .is_err()
    );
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

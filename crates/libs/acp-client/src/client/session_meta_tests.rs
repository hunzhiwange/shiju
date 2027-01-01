use crate::types::AcpSessionOptions;

use super::session_meta::build_session_options_meta;

#[test]
fn session_options_meta_omits_missing_options() {
    assert!(build_session_options_meta(None).is_none());
}

#[test]
fn session_options_meta_omits_whitespace_only_options() {
    let meta = build_session_options_meta(Some(&AcpSessionOptions {
        model: Some("  ".to_string()),
        allowed_tools: Some(vec!["".to_string(), " \t ".to_string()]),
        max_turns: None,
    }));

    assert!(meta.is_none());
}

#[test]
fn session_options_meta_includes_trimmed_tools_and_preserves_model() {
    let meta = build_session_options_meta(Some(&AcpSessionOptions {
        model: Some(" claude-sonnet ".to_string()),
        allowed_tools: Some(vec![" Read ".to_string(), "  ".to_string(), "Bash".to_string()]),
        max_turns: Some(0),
    }))
    .expect("meta");

    let options = &meta["claudeCode"]["options"];
    assert_eq!(options["model"], " claude-sonnet ");
    assert_eq!(options["allowedTools"], serde_json::json!(["Read", "Bash"]));
    assert_eq!(options["maxTurns"], 0);
}

#[test]
fn acp_model_source_claude_sdk_settings_override_model_without_exposing_credentials() {
    use super::session_meta::build_launch_session_meta;
    let mut config = crate::types::AcpAgentConfig::default();
    config.env.extend([
        ("VW_ACP_LAUNCH_REFERENCE".into(), "vw-session-model:opaque".into()),
        ("VW_ACP_CLAUDE_SETTINGS".into(), "/private/settings.json".into()),
        ("ANTHROPIC_MODEL".into(), "selected".into()),
        ("ANTHROPIC_AUTH_TOKEN".into(), "never-in-meta".into()),
    ]);
    let options = AcpSessionOptions {
        model: Some("local".into()),
        allowed_tools: Some(vec!["Read".into()]),
        max_turns: None,
    };
    let meta = build_launch_session_meta(Some(&options), &config).unwrap();
    assert_eq!(meta["claudeCode"]["options"]["settings"], "/private/settings.json");
    assert_eq!(meta["claudeCode"]["options"]["model"], "selected");
    assert_eq!(meta["claudeCode"]["options"]["allowedTools"], serde_json::json!(["Read"]));
    assert!(!serde_json::to_string(&meta).unwrap().contains("never-in-meta"));
    config.env.remove("VW_ACP_LAUNCH_REFERENCE");
    let local = build_launch_session_meta(Some(&options), &config).unwrap();
    assert_eq!(local["claudeCode"]["options"]["model"], "local");
    assert!(local["claudeCode"]["options"].get("settings").is_none());
}

#[test]
fn acp_skill_mount_claude_uses_sdk_plugin_options_without_cli_or_permission_overrides() {
    let client = super::AcpClient::new("claude", Default::default()).with_skill_mounts(
        Some(crate::SessionMountSelection {
            version: 1,
            skills: vec![crate::SessionSkillMount {
                name: "example".into(),
                path: "/private/view/skills/example".into(),
            }],
        }),
        None,
    );
    let meta = client.mounted_session_meta().unwrap();
    assert_eq!(
        meta["claudeCode"]["options"],
        serde_json::json!({"plugins":[{"type":"local", "path":"/private/view"}]})
    );
    assert!(!client.full_access);
    assert!(client.config.args.is_empty());
    let empty = client
        .with_skill_mounts(Some(crate::SessionMountSelection { version: 1, skills: vec![] }), None);
    assert_eq!(
        empty.mounted_session_meta().unwrap()["claudeCode"]["options"]["plugins"],
        serde_json::json!([])
    );
}

#[test]
fn nova_mount_carries_resolved_tool_allowlist() {
    let client = super::AcpClient::new("nova", Default::default())
        .with_session_options(Some(super::AcpSessionOptions {
            allowed_tools: Some(vec!["mcp__graph__query".into()]),
            ..Default::default()
        }));
    assert!(client.mounted_session_meta().unwrap().get("shiju.nova.mcpAllowlist").is_none());

    let mounted = client.with_mcp_servers(vec![
        serde_json::from_value(serde_json::json!({
            "name": "graph", "command": "/graph", "args": [], "env": []
        }))
        .unwrap(),
    ]);
    let meta = mounted.mounted_session_meta().unwrap();
    assert_eq!(meta["shiju.nova.mcpAllowlist"], serde_json::json!(["mcp__graph__query"]));
    assert_eq!(meta["compass.owner-approval.v1"], true);
}

#[test]
fn claude_session_modes_are_scoped_and_preserve_explicit_false() {
    let flags = crate::ClaudeSessionSettings { fast_mode: Some(false), ultracode: Some(true) };
    let client = super::AcpClient::new("claude", Default::default());
    assert!(client.mounted_session_meta().is_none());
    let client = client.with_claude_settings(flags);
    assert_eq!(
        client.mounted_session_meta().unwrap()["claudeCode"]["options"],
        serde_json::json!({"settings":{"fastMode":false, "ultracode":true}})
    );
    assert!(client.with_claude_settings(Default::default()).mounted_session_meta().is_none());
    assert!(super::AcpClient::new("codex", Default::default())
        .with_claude_settings(flags).mounted_session_meta().is_none());
    let mut cfg = crate::types::AcpAgentConfig::default();
    cfg.env.insert("VW_ACP_LAUNCH_REFERENCE".into(), "vw-session-model:opaque".into());
    cfg.env.insert("VW_ACP_CLAUDE_SETTINGS".into(), "/managed/settings.json".into());
    let managed = super::AcpClient::new("claude", cfg).with_claude_settings(flags);
    assert_eq!(managed.mounted_session_meta().unwrap()["claudeCode"]["options"]["settings"],
        "/managed/settings.json");
}

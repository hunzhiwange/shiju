use super::*;
use std::collections::HashMap;
#[test]
fn delegate_agent_entry_uses_main_kind_and_forces_main_enabled() {
    let config = DelegateAgentConfig {
        enabled: false,
        label: Some("Primary".to_string()),
        ..Default::default()
    };

    let entry = DelegateAgentSettingsEntry::from_config(MAIN_AGENT_KEY, Some(config));

    assert_eq!(entry.kind, AgentSettingsEntryKind::Main);
    assert!(entry.enabled);
    assert_eq!(entry.label, "Primary");
}

#[test]
fn delegate_agent_entry_uses_builtin_worker_defaults() {
    let entry = DelegateAgentSettingsEntry::from_config("coder", None);

    assert_eq!(entry.key, "coder");
    assert_eq!(entry.label, "代码实现");
    assert_eq!(entry.kind, AgentSettingsEntryKind::BuiltinWorker);
    assert!(entry.enabled);
    assert!(entry.allow_as_subagent);
    assert_eq!(entry.temperature, 0.2);
    assert_eq!(entry.max_depth, 1);
    assert_eq!(entry.max_iterations, 50_000);
}

#[test]
fn delegate_agent_entry_uses_custom_defaults_when_config_is_missing() {
    let entry = DelegateAgentSettingsEntry::from_config("custom-agent", None);

    assert_eq!(entry.key, "custom-agent");
    assert_eq!(entry.label, "custom-agent");
    assert_eq!(entry.kind, AgentSettingsEntryKind::Custom);
    assert!(entry.enabled);
    assert!(entry.allow_as_subagent);
    assert!((entry.temperature - 0.7).abs() < f32::EPSILON);
    assert_eq!(entry.system_prompt_editor.text(), "");
    assert_eq!(entry.api_key_input, "");
    assert_eq!(entry.max_depth, 3);
    assert_eq!(entry.max_iterations, 50_000);
}

#[test]
fn delegate_agent_entry_clamps_and_copies_config_values() {
    let config = DelegateAgentConfig {
        temperature: Some(5.0),
        max_depth: 0,
        max_iterations: 500,
        enabled: false,
        allow_as_subagent: true,
        max_parallel_subagents: 99,
        provider: "openai".to_string(),
        model: "gpt-4.1".to_string(),
        system_prompt: Some("  prompt  ".to_string()),
        api_key: Some("test-api-key".to_string()),
        agentic: true,
        allowed_tools: vec!["read".to_string()],
        allowed_skills: vec!["skill-a".to_string()],
        ..Default::default()
    };

    let entry = DelegateAgentSettingsEntry::from_config("custom", Some(config));

    assert_eq!(entry.kind, AgentSettingsEntryKind::Custom);
    assert!(!entry.enabled);
    assert!(entry.allow_as_subagent);
    assert_eq!(entry.max_parallel_subagents, 32);
    assert_eq!(entry.provider, "openai");
    assert_eq!(entry.model, "gpt-4.1");
    assert!(!entry.force_model_selection);
    assert_eq!(entry.temperature, 2.0);
    assert_eq!(entry.max_depth, 1);
    assert_eq!(entry.max_iterations, 500);
    assert_eq!(entry.system_prompt_editor.text(), "  prompt  ");
    assert_eq!(entry.api_key_input, "test-api-key");
    assert!(entry.agentic);
    assert_eq!(entry.allowed_tools, vec!["read"]);
    assert_eq!(entry.allowed_skills, vec!["skill-a"]);
    assert!(!entry.compact_context);
    assert_eq!(entry.max_history_messages, 100);
    assert!(!entry.parallel_tools);
}

#[test]
fn delegate_agent_entry_displays_legacy_forced_model_as_fixed() {
    let config = DelegateAgentConfig {
        provider: "openai".to_string(),
        model: "gpt-5".to_string(),
        force_model_selection: true,
        ..Default::default()
    };

    let entry = DelegateAgentSettingsEntry::from_config("custom", Some(config));

    assert!(entry.force_model_selection);
    assert_eq!(
        entry.defaults.model,
        config_agent_profile::AgentDefault::Fixed(config_agent_profile::AgentModelReference {
            provider: "openai".into(),
            model: "gpt-5".into(),
        })
    );
}

#[test]
fn delegate_agent_entry_copies_subagent_controls() {
    let config = DelegateAgentConfig {
        allow_as_subagent: true,
        max_parallel_subagents: 3,
        ..Default::default()
    };

    let entry = DelegateAgentSettingsEntry::from_config(MAIN_AGENT_KEY, Some(config));

    assert!(entry.allow_as_subagent);
    assert_eq!(entry.max_parallel_subagents, 3);
}

#[test]
fn delegate_agent_entry_replaces_blank_text_and_clamps_numeric_lower_bounds() {
    let config = DelegateAgentConfig {
        label: Some("  ".to_string()),
        system_prompt: Some(" \n\t ".to_string()),
        temperature: Some(-1.0),
        max_depth: 99,
        max_iterations: 0,
        ..Default::default()
    };

    let entry = DelegateAgentSettingsEntry::from_config("custom-agent", Some(config));

    assert_eq!(entry.label, "custom-agent");
    assert_eq!(entry.system_prompt_editor.text(), "");
    assert_eq!(entry.temperature, 0.0);
    assert_eq!(entry.max_depth, 32);
    assert_eq!(entry.max_iterations, 1);
}

#[test]
fn delegate_agent_entry_blank_builtin_label_falls_back_to_builtin_label() {
    let config = DelegateAgentConfig { label: Some(" \n ".to_string()), ..Default::default() };

    let entry = DelegateAgentSettingsEntry::from_config("coder", Some(config));

    assert_eq!(entry.kind, AgentSettingsEntryKind::BuiltinWorker);
    assert_eq!(entry.label, "代码实现");
}

#[test]
fn ordered_agent_keys_puts_builtin_keys_before_sorted_custom_keys() {
    let mut configured = HashMap::new();
    configured.insert("zeta".to_string(), DelegateAgentConfig::default());
    configured.insert("alpha".to_string(), DelegateAgentConfig::default());

    let keys = ordered_agent_keys(&configured);
    let alpha_index = keys.iter().position(|key| key == "alpha").expect("alpha key missing");
    let zeta_index = keys.iter().position(|key| key == "zeta").expect("zeta key missing");
    let main_index = keys.iter().position(|key| key == MAIN_AGENT_KEY).expect("main key missing");

    assert!(main_index < alpha_index);
    assert!(alpha_index < zeta_index);
}

#[test]
fn ordered_agent_keys_does_not_duplicate_configured_builtin_keys() {
    let mut configured = HashMap::new();
    configured.insert(MAIN_AGENT_KEY.to_string(), DelegateAgentConfig::default());
    configured.insert("reviewer".to_string(), DelegateAgentConfig::default());
    configured.insert("custom".to_string(), DelegateAgentConfig::default());

    let keys = ordered_agent_keys(&configured);
    let expected_builtin_keys = builtin_agent_keys();
    let actual_builtin_keys =
        keys.iter().take(expected_builtin_keys.len()).map(String::as_str).collect::<Vec<_>>();

    assert_eq!(actual_builtin_keys, expected_builtin_keys);
    assert_eq!(keys.iter().filter(|key| key.as_str() == MAIN_AGENT_KEY).count(), 1);
    assert_eq!(keys.iter().filter(|key| key.as_str() == "reviewer").count(), 1);
    assert_eq!(keys.last().map(String::as_str), Some("custom"));
}

#[test]
fn ordered_agent_keys_excludes_retired_builtin_agents_from_legacy_config() {
    let configured = ["build", "plan", "compaction", "title", "summary"]
        .into_iter()
        .map(|key| (key.to_string(), DelegateAgentConfig::default()))
        .collect();

    let keys = ordered_agent_keys(&configured);
    for key in ["build", "plan", "compaction", "title", "summary"] {
        assert!(!keys.iter().any(|actual| actual == key), "{key} must not be shown");
    }
}

#[test]
fn available_tools_preserve_only_registered_non_mcp_tools() {
    assert!(filter_mcp_from_available_tools(Vec::new()).is_empty());
    assert_eq!(
        filter_mcp_from_available_tools(vec![
            "bash".to_string(),
            "bash".to_string(),
            "mcp__rustcodegraph__search".to_string(),
            "bash".to_string(),
        ]),
        vec!["bash"]
    );
}

#[test]
fn stale_selections_are_removed_against_the_current_tool_catalog() {
    assert_eq!(filter_mcp_from_available_tools(vec!["read".to_string()]), vec!["read"]);

    let mut entries = vec![DelegateAgentSettingsEntry::from_config("custom", None)];
    entries[0].allowed_tools =
        vec!["removed_a".to_string(), "read".to_string(), "removed_b".to_string()];

    assert!(retain_available_allowed_tools(&mut entries, &["read".to_string()]));
    assert_eq!(entries[0].allowed_tools, ["read"]);
    assert!(!retain_available_allowed_tools(&mut entries, &["read".to_string()]));
}

#[test]
fn default_allowed_tools_preserves_builtin_role_defaults() {
    let mut entries = builtin_agent_keys()
        .into_iter()
        .map(|key| DelegateAgentSettingsEntry::from_config(key, None))
        .collect::<Vec<_>>();
    let available_tools = vec!["bash".to_string(), "read".to_string()];

    apply_default_allowed_tools(&mut entries, &available_tools);

    for entry in entries {
        let expected = config_agent::builtin_agent_config(&entry.key)
            .expect("builtin config")
            .allowed_tools;
        assert_eq!(entry.allowed_tools, expected, "{} must retain its role tools", entry.key);
    }
}

#[test]
fn default_allowed_tools_preserves_existing_selection() {
    let mut entry = DelegateAgentSettingsEntry::from_config("coder", None);
    entry.allowed_tools = vec!["read".to_string()];

    apply_default_allowed_tools(
        std::slice::from_mut(&mut entry),
        &["bash".to_string(), "read".to_string()],
    );

    assert_eq!(entry.allowed_tools, vec!["read"]);
}

#[test]
fn main_agent_fields_preserve_saved_binding_over_global_default() {
    let config = DelegateAgentConfig {
        provider: "custom".into(),
        model: "saved-model".into(),
        ..Default::default()
    };
    assert_eq!(
        super::main_agent_model_fields(&config, Some("shiju"), Some("shiju/deepseek-v4.1-flash"),),
        ("custom".into(), "saved-model".into()),
    );
}

//! 验证代理与工作区配置的默认值、合并规则、兼容序列化及权限边界。
//! 用例按路径解析、单代理契约、内置目录合并和角色安全限制组织。

use std::path::Path;
use std::{collections::HashMap, path::PathBuf};

// 工作区根目录允许相对配置，但最终必须稳定地解析到配置目录之下。
#[test]
fn workspaces_config_resolves_default_and_relative_roots() {
    let config_dir = Path::new("/tmp/vw");

    let default_root = super::WorkspacesConfig::default().resolve_root(config_dir);
    assert_eq!(default_root, config_dir.join("workspaces"));

    let relative = super::WorkspacesConfig { enabled: true, root: Some("custom".into()) }
        .resolve_root(config_dir);
    assert_eq!(relative, config_dir.join("custom"));
}

// 单代理默认值与序列化往返共同保护运行预算和子代理控制字段。
#[test]
fn agent_definition_defaults_and_builtin_specs_are_stable() {
    let definition = super::AgentDefinitionConfig::default();
    assert_eq!(definition.mode, "all");
    assert!(definition.enabled);
    assert!(definition.allow_as_subagent);
    assert!(definition.agentic);
    assert_eq!(definition.max_parallel_subagents, 5);
    assert_eq!(definition.max_depth, 3);
    assert_eq!(definition.max_iterations, 50_000);
    assert_eq!(definition.max_history_messages, 1_000);
    assert!(!definition.parallel_tools);
    assert!(definition.parallel_tools);

    assert_eq!(super::BUILTIN_AGENT_SPECS.len(), 12);
    assert_eq!(super::BUILTIN_AGENT_SPECS[0].key, "main");
    for spec in super::BUILTIN_AGENT_SPECS {
        let config = super::builtin_agent_config(spec.key).unwrap();
        assert_eq!(config.defaults.full_access, spec.key == "main");
    }
}

#[test]
fn agent_definition_defaults_include_subagent_controls() {
    let definition: super::AgentDefinitionConfig = serde_json::from_value(serde_json::json!({
        "provider": "openai",
        "model": "gpt-test",
        "compact_context": true
    }))
    .expect("legacy-shaped agent config should deserialize");

    assert!(definition.allow_as_subagent);
    assert!(definition.agentic);
    assert_eq!(definition.max_parallel_subagents, 5);

    let value = serde_json::to_value(&definition).expect("agent config should serialize");
    assert_eq!(value["allow_as_subagent"], true);
    assert_eq!(value["max_parallel_subagents"], 5);
    assert!(value.get("compact_context").is_none());
    assert_eq!(value["max_history_messages"], 1_000);
    assert_eq!(value["parallel_tools"], true);

    let mut disabled = value;
    disabled["parallel_tools"] = serde_json::json!(false);
    let config: super::AgentDefinitionConfig = serde_json::from_value(disabled).unwrap();
    assert!(!config.parallel_tools);
}

#[test]
fn skill_capability_policy_defaults_to_unrestricted_and_round_trips() {
    let legacy: super::AgentDefinitionConfig = serde_json::from_value(serde_json::json!({
        "provider": "openai",
        "model": "gpt-test"
    }))
    .expect("legacy-shaped agent config should deserialize");

    assert_eq!(legacy.skill_policy, super::DelegateCapabilityPolicy::Unrestricted);
    assert_eq!(
        super::AgentDefinitionConfig::default().skill_policy,
        super::DelegateCapabilityPolicy::Unrestricted
    );

    let definition = super::AgentDefinitionConfig {
        provider: "openai".into(),
        model: "gpt-test".into(),
        skill_policy: super::DelegateCapabilityPolicy::Strict,
        ..Default::default()
    };
    let value = serde_json::to_value(&definition).expect("agent config should serialize");
    assert!(value.get("tool_policy").is_none());
    assert_eq!(value["skill_policy"], "strict");

    let policy_schema =
        serde_json::to_value(schemars::schema_for!(super::DelegateCapabilityPolicy))
            .expect("capability policy schema should serialize");
    let policy_schema = policy_schema.to_string();
    assert!(policy_schema.contains("strict"));
    assert!(policy_schema.contains("unrestricted"));

    let decoded: super::AgentDefinitionConfig =
        serde_json::from_value(value).expect("agent config should deserialize");
    assert_eq!(decoded.skill_policy, super::DelegateCapabilityPolicy::Strict);

    let error = serde_json::from_value::<super::AgentDefinitionConfig>(serde_json::json!({
        "provider": "openai",
        "model": "gpt-test",
        "skill_policy": "unknown"
    }))
    .expect_err("invalid capability policy must fail to deserialize");
    assert!(error.to_string().contains("unknown variant"));
}

#[test]
fn builtin_agent_preserves_skill_prompt_override_and_legacy_inheritance() {
    use config_skills::SkillsPromptInjectionMode;
    use serde_json::json;

    let mut agents = serde_json::from_value(json!({
        "main": {"provider": "", "model": ""},
        "coder": {"provider": "", "model": "", "skill_prompt_injection_mode": "full"}
    }))
    .unwrap();
    assert_eq!(super::effective_main_agent_config(&agents).skill_prompt_injection_mode, None);
    assert_eq!(
        super::merged_agent_configs(&agents)["coder"].skill_prompt_injection_mode,
        Some(SkillsPromptInjectionMode::Full),
    );
    agents.get_mut("main").unwrap().skill_prompt_injection_mode =
        Some(SkillsPromptInjectionMode::Compact);
    assert_eq!(
        super::effective_main_agent_config(&agents).skill_prompt_injection_mode,
        Some(SkillsPromptInjectionMode::Compact),
    );
}

#[test]
fn agent_definition_force_model_selection_defaults_off() {
    let definition: super::AgentDefinitionConfig = serde_json::from_value(serde_json::json!({
        "provider": "openai",
        "model": "gpt-test"
    }))
    .expect("legacy-shaped agent config should deserialize");

    assert!(!definition.force_model_selection);
}

#[test]
fn agent_definition_force_model_selection_round_trips() {
    let definition = super::AgentDefinitionConfig {
        provider: "openai".into(),
        model: "gpt-test".into(),
        force_model_selection: true,
        ..Default::default()
    };

    let value = serde_json::to_value(&definition).expect("agent config should serialize");
    assert_eq!(value["force_model_selection"], true);

    let decoded: super::AgentDefinitionConfig =
        serde_json::from_value(value).expect("agent config should deserialize");
    assert!(decoded.force_model_selection);
}

#[test]
fn agent_definition_complete_model_binding_requires_non_blank_provider_and_model() {
    let complete = super::AgentDefinitionConfig {
        provider: " openai ".into(),
        model: " gpt-test ".into(),
        ..Default::default()
    };
    assert!(complete.has_complete_model_binding());

    for (provider, model) in
        [("", "gpt-test"), (" \t ", "gpt-test"), ("openai", ""), ("openai", " \t ")]
    {
        let incomplete = super::AgentDefinitionConfig {
            provider: provider.into(),
            model: model.into(),
            force_model_selection: true,
            ..Default::default()
        };
        assert!(!incomplete.has_complete_model_binding());
    }
}

#[test]
fn agent_definition_preserves_explicit_subagent_opt_out() {
    let definition: super::AgentDefinitionConfig = serde_json::from_value(serde_json::json!({
        "provider": "openai",
        "model": "gpt-test",
        "allow_as_subagent": false
    }))
    .expect("explicit subagent opt-out should deserialize");

    assert!(!definition.allow_as_subagent);
}

#[test]
fn workspaces_config_handles_blank_and_absolute_root_overrides() {
    let config_dir = Path::new("/tmp/vw");

    let blank = super::WorkspacesConfig { enabled: true, root: Some(" \t ".into()) };
    assert_eq!(blank.resolve_root(config_dir), config_dir.join("workspaces"));

    let absolute = super::WorkspacesConfig {
        enabled: true,
        root: Some("/var/lib/vibewindow/workspaces".into()),
    };
    assert_eq!(absolute.resolve_root(config_dir), PathBuf::from("/var/lib/vibewindow/workspaces"));
}

#[test]
fn builtin_agent_configs_apply_role_specific_permissions() {
    let main = super::builtin_agent_config("main").expect("main preset");
    assert_eq!(main.mode, "primary");
    assert_eq!(main.permission["file_write"], "allow");
    assert_eq!(main.permission["skill"], "ask");

    for key in super::builtin_agent_keys() {
        let config = super::builtin_agent_config(key).expect("builtin preset");
        let bash_selected = config.allowed_tools.iter().any(|tool| tool == "bash");
        for follow_up in ["bash_wait", "bash_cancel"] {
            assert_eq!(
                config.allowed_tools.iter().any(|tool| tool == follow_up),
                bash_selected,
                "{key}: {follow_up}"
            );
            assert_eq!(
                config.permission[follow_up].as_str(),
                bash_selected.then_some("allow"),
                "{key}: {follow_up}"
            );
        }
    }

    let explore = super::builtin_agent_config("explore").expect("explore preset");
    assert_eq!(explore.mode, "subagent");
    assert_eq!(explore.permission["*"], "deny");
    assert_eq!(explore.permission["file_read"], "allow");
    assert!(!explore.allowed_tools.iter().any(|tool| tool == "bash"));

    for key in ["build", "plan", "compaction", "title", "summary"] {
        assert!(super::builtin_agent_config(key).is_none(), "{key} must not be public");
    }

    assert!(super::builtin_agent_config("unknown").is_none());
}

#[test]
fn readonly_agents_can_explore_files_without_shell_access() {
    for key in ["explore", "reviewer", "researcher"] {
        let agent = super::builtin_agent_config(key).unwrap();
        assert_eq!(agent.permission["*"], "deny");
        for id in ["file_read", "glob", "grep"] {
            assert!(agent.allowed_tools.iter().any(|tool| tool == id), "{key}: {id}");
            assert_eq!(agent.permission[id], "allow", "{key}: {id}");
        }
        for id in ["ls", "bash", "shell", "git_operations", "enter_worktree", "exit_worktree"] {
            assert!(!agent.allowed_tools.iter().any(|tool| tool == id), "{key}: {id}");
            assert!(agent.permission.get(id).is_none(), "{key}: {id}");
        }
    }
}

#[test]
fn builtin_agent_configs_do_not_enable_git_or_semantic_analysis_by_default() {
    for key in super::builtin_agent_keys() {
        let config = super::builtin_agent_config(key).expect("builtin config");
        assert!(
            !config.allowed_tools.iter().any(|tool| tool == "lsp"),
            "{key} must not select semantic analysis by default"
        );
        assert!(
            !config.permission.as_object().is_some_and(|rules| rules.contains_key("lsp")),
            "{key} must not permit semantic analysis by default"
        );
    }

    for key in ["main", "coder"] {
        let config = super::builtin_agent_config(key).expect("builtin config");
        assert!(
            !config.allowed_tools.iter().any(|tool| tool == "git_operations"),
            "{key} must not select Git operations by default"
        );
        assert!(
            !config
                .permission
                .as_object()
                .is_some_and(|rules| rules.contains_key("git_operations")),
            "{key} must not permit Git operations by default"
        );
    }
}

#[test]
fn merged_agent_configs_fill_builtin_metadata_and_preserve_custom_entries() {
    let mut configured = HashMap::new();
    configured.insert(
        "coder".to_string(),
        super::AgentDefinitionConfig {
            provider: "openrouter".into(),
            model: "coder-model".into(),
            allowed_tools: vec!["file_read".into(), "bash".into()],
            ..Default::default()
        },
    );
    configured.insert(
        "custom".to_string(),
        super::AgentDefinitionConfig {
            label: Some("Custom".into()),
            provider: "local".into(),
            model: "custom-model".into(),
            ..Default::default()
        },
    );

    let merged = super::merged_agent_configs(&configured);
    let coder = merged.get("coder").expect("configured builtin");
    assert_eq!(coder.label.as_deref(), Some("代码实现"));
    assert!(coder.description.is_some());
    assert!(coder.builtin);
    assert_eq!(coder.model, "coder-model");
    assert_eq!(coder.allowed_tools, ["file_read", "bash", "bash_wait", "bash_cancel"]);

    let custom = merged.get("custom").expect("custom agent");
    assert_eq!(custom.label.as_deref(), Some("Custom"));
    assert!(!custom.builtin);
    assert_eq!(custom.provider, "local");
}

#[test]
fn agent_definition_debug_redacts_api_key_and_includes_runtime_fields() {
    let definition = super::AgentDefinitionConfig {
        label: Some("Sensitive".into()),
        provider: "anthropic".into(),
        model: "claude-test".into(),
        system_prompt: Some("be useful".into()),
        api_key: Some("sk-secret".into()),
        temperature: Some(0.2),
        top_p: Some(0.9),
        identity_format: Some("openclaw".into()),
        hidden: true,
        agentic: true,
        allowed_tools: vec!["read".into()],
        allowed_skills: vec!["rust".into()],
        options: HashMap::from([("effort".into(), serde_json::json!("high"))]),
        permission: serde_json::json!({ "read": "allow" }),
        steps: Some(12),
        ..Default::default()
    };

    let debug = format!("{definition:?}");

    assert!(debug.contains("AgentDefinitionConfig"));
    assert!(debug.contains("api_key_configured: true"));
    assert!(debug.contains("allowed_tools"));
    assert!(debug.contains("allowed_skills"));
    assert!(debug.contains("max_iterations"));
    assert!(!debug.contains("sk-secret"));
}

// 内置目录合并必须维持规范顺序和元数据，同时允许用户自定义条目共存。
#[test]
fn builtin_agent_keys_follow_spec_order() {
    let keys = super::builtin_agent_keys();

    assert_eq!(
        keys,
        vec![
            "main", "shiju-butler", "researcher", "coder", "reviewer", "explore",
            "office-ppt", "office-excel", "office-pdf", "mermaid-diagrams",
            "task-plan-master", "shiju-native",
        ]
    );
}

#[test]
fn merged_builtin_overrides_preserve_editable_metadata_and_builtin_identity() {
    let configured = HashMap::from([
        (
            "reviewer".to_string(),
            super::AgentDefinitionConfig {
                label: Some("Strict Reviewer".into()),
                description: Some("custom review role".into()),
                provider: "openrouter".into(),
                model: "review-model".into(),
                ..Default::default()
            },
        ),
        (
            "shiju-native".to_string(),
            super::AgentDefinitionConfig {
                runtime: super::AgentRuntime::Acp { backend: "codex".into() },
                ..Default::default()
            },
        ),
    ]);

    let merged = super::merged_agent_configs(&configured);
    let reviewer = merged.get("reviewer").expect("configured reviewer");

    assert_eq!(reviewer.label.as_deref(), Some("Strict Reviewer"));
    assert_eq!(reviewer.description.as_deref(), Some("custom review role"));
    assert_eq!(reviewer.provider, "openrouter");
    assert_eq!(reviewer.model, "review-model");
    assert!(reviewer.builtin);
    assert_eq!(reviewer.runtime, super::AgentRuntime::Native);

    let native = &merged["shiju-native"];
    assert_eq!(native.label.as_deref(), Some("识矩原生"));
    assert!(native.builtin && native.enabled);
    assert_eq!(native.runtime, super::AgentRuntime::Native);
    assert_eq!(native.permission["*"], "deny");
    assert_eq!(native.permission["move_workflow_step"], "allow");

    let coder = merged.get("coder").expect("unconfigured coder");
    let default_coder = super::builtin_agent_config("coder").expect("coder preset");
    assert_eq!(coder.label, default_coder.label);
    assert_eq!(coder.description, default_coder.description);
}

#[test]
fn builtin_agent_catalog_uses_chinese_metadata_and_safe_delegate_roles() {
    let keys = super::builtin_agent_keys();

    let expected_delegate_roles = ["researcher", "coder", "reviewer", "explore"];
    for key in &keys {
        let config = super::builtin_agent_config(key).expect("builtin config");
        assert!(config.label.as_deref().is_some_and(|label| !label.is_ascii()));
        assert!(config.description.as_deref().is_some_and(|description| !description.is_ascii()));
        let is_delegate_role = expected_delegate_roles.contains(key);
        assert_eq!(config.allow_as_subagent, is_delegate_role);
        assert_eq!(config.max_depth, u32::from(is_delegate_role));
        assert_eq!(config.max_iterations, 50_000);
        assert_eq!(
            config.enabled,
            !matches!(*key, "office-ppt" | "office-excel" | "office-pdf" | "mermaid-diagrams"),
        );
        if is_delegate_role {
            assert!(!config.allowed_tools.iter().any(|tool| tool == "AgentTool"));
        }
        if *key == super::SHIJU_BUTLER_AGENT_KEY {
            assert!(config.allowed_tools.is_empty(), "Butler uses the live tool catalog");
        } else {
            assert!(config.allowed_tools.iter().any(|tool| tool == "computer_control"), "{key}");
        }
    }

    for key in ["researcher", "reviewer", "explore"] {
        let config = super::builtin_agent_config(key).expect("readonly delegate config");
        assert_eq!(config.temperature, Some(0.1));
        assert_eq!(config.max_iterations, 50_000);
    }
    let coder = super::builtin_agent_config("coder").expect("coder config");
    assert_eq!(coder.temperature, Some(0.2));
    assert_eq!(coder.max_iterations, 50_000);
    let planner = super::builtin_agent_config("task-plan-master").expect("task planner config");
    assert!(planner.builtin);
    assert_eq!(planner.mode, "primary");
    assert_eq!(
        planner.defaults.skills,
        super::AgentDefault::Fixed(vec!["create-task-plans".into()]),
    );
    assert!(super::builtin_agent_config("compaction").is_none());
}

// 已退役角色和配置覆盖都不能重新扩大内置代理的委派及工具权限边界。
#[test]
fn retired_builtin_agents_cannot_reenter_effective_catalog() {
    let configured = ["build", "plan", "compaction", "title", "summary"]
        .into_iter()
        .map(|key| {
            (
                key.to_string(),
                super::AgentDefinitionConfig {
                    label: Some(format!("legacy-{key}")),
                    provider: "legacy".into(),
                    model: "legacy-model".into(),
                    ..Default::default()
                },
            )
        })
        .collect();

    let merged = super::merged_agent_configs(&configured);
    for key in ["build", "plan", "compaction", "title", "summary"] {
        assert!(!merged.contains_key(key), "{key} must not become a custom agent");
    }
}

#[test]
fn removed_general_agent_cannot_reenter_effective_catalog() {
    let configured = HashMap::from([(
        "general".to_string(),
        super::AgentDefinitionConfig {
            label: Some("旧通用代理".into()),
            provider: "legacy".into(),
            model: "legacy-model".into(),
            ..Default::default()
        },
    )]);

    assert!(super::builtin_agent_config("general").is_none());
    assert!(!super::merged_agent_configs(&configured).contains_key("general"));
}

#[test]
fn configured_builtin_override_cannot_broaden_role_safety_boundary() {
    let configured = HashMap::from([
        (
            "main".to_string(),
            super::AgentDefinitionConfig {
                label: Some("自定义主代理".into()),
                description: Some("自定义描述".into()),
                enabled: true,
                allow_as_subagent: true,
                max_parallel_subagents: 0,
                hidden: true,
                max_depth: 99,
                allowed_tools: vec!["AgentTool".into(), "shell".into()],
                permission: serde_json::json!({"*": "allow"}),
                max_iterations: 777,
                provider: "openrouter".into(),
                model: "main-model".into(),
                system_prompt: Some("覆盖提示词".into()),
                ..Default::default()
            },
        ),
        (
            "reviewer".to_string(),
            super::AgentDefinitionConfig {
                enabled: true,
                allow_as_subagent: true,
                max_depth: 99,
                allowed_tools: vec!["shell".into(), "file_read".into()],
                permission: serde_json::json!({"*": "allow"}),
                max_iterations: 888,
                provider: "openrouter".into(),
                model: "review-model".into(),
                ..Default::default()
            },
        ),
    ]);

    let merged = super::merged_agent_configs(&configured);

    let main = merged.get("main").expect("main config");
    assert_eq!(main.label.as_deref(), Some("自定义主代理"));
    assert_eq!(main.description.as_deref(), Some("自定义描述"));
    assert!(main.builtin);
    assert_eq!(main.runtime, super::AgentRuntime::Native);
    assert_eq!(main.max_parallel_subagents, 1);
    assert!(!main.allow_as_subagent);
    assert_eq!(main.max_depth, 0);
    assert!(!main.hidden);
    assert_eq!(main.permission["*"], "deny");
    assert_eq!(main.permission["move_workflow_step"], "allow");
    assert_eq!(main.max_iterations, 777);
    assert_eq!(main.provider, "openrouter");
    assert_eq!(main.model, "main-model");
    assert_eq!(main.system_prompt.as_deref(), Some("覆盖提示词"));

    let reviewer = merged.get("reviewer").expect("reviewer config");
    assert!(reviewer.allow_as_subagent);
    assert_eq!(reviewer.max_depth, 1);
    assert_eq!(reviewer.permission["*"], "deny");
    assert!(reviewer.permission.get("move_workflow_step").is_none());
    assert_eq!(reviewer.max_iterations, 888);
    assert_eq!(reviewer.allowed_tools, vec!["file_read"]);
    assert_eq!(reviewer.provider, "openrouter");
    assert_eq!(reviewer.model, "review-model");
}

#[test]
fn merged_builtin_subagent_opt_out_preserves_other_roles() {
    let configured = HashMap::from([
        (
            "researcher".to_string(),
            super::AgentDefinitionConfig { allow_as_subagent: false, ..Default::default() },
        ),
        (
            "coder".to_string(),
            super::AgentDefinitionConfig { enabled: false, ..Default::default() },
        ),
        (
            "main".to_string(),
            super::AgentDefinitionConfig { allow_as_subagent: true, ..Default::default() },
        ),
    ]);

    let merged = super::merged_agent_configs(&configured);

    assert!(!merged["researcher"].allow_as_subagent);
    assert!(merged["researcher"].enabled);
    assert!(!merged["coder"].enabled);
    assert!(!merged["main"].allow_as_subagent);
    assert!(merged["reviewer"].allow_as_subagent);
    assert!(merged["reviewer"].enabled);
}

#[test]
fn main_tool_defaults_include_optional_capabilities_and_preserve_cancellations() {
    let main = super::builtin_agent_config("main").unwrap();
    for id in [
        "pdf_read",
        "AgentTool",
        "memory_store",
        "bash_wait",
        "bash_cancel",
        "file_edit",
        "image_asset_read",
        "screenshot",
        "computer_control",
    ] {
        assert!(main.allowed_tools.iter().any(|tool| tool == id), "{id}");
    }
    assert!(!main.allowed_tools.iter().any(|tool| tool == "schedule" || tool == "exec_command"));
    let mut selected = main;
    selected.allowed_tools.retain(|tool| {
        !["pdf_read", "AgentTool", "memory_store", "computer_control"].contains(&tool.as_str())
    });
    let persisted = serde_json::to_value(&selected).unwrap();
    let restored = serde_json::from_value(persisted).unwrap();
    let merged =
        super::merged_agent_configs(&std::collections::HashMap::from([("main".into(), restored)]));
    assert_eq!(merged["main"].allowed_tools, selected.allowed_tools);
}

#[test]
fn builtin_discovery_selection_respects_saved_omissions_and_role_permissions() {
    for spec in super::BUILTIN_AGENT_SPECS {
        if spec.kind == super::BuiltinAgentKind::Butler {
            continue; // The Butler inherits the live registry.
        }
        let mut agent = super::builtin_agent_config(spec.key).unwrap();
        assert!(agent.allowed_tools.iter().any(|id| id == "tool_search"), "{}", spec.key);
        agent.allowed_tools.retain(|id| !matches!(id.as_str(), "tool_search" | "batch"));
        let configured = std::collections::HashMap::from([(spec.key.to_string(), agent.clone())]);
        let merged = super::merged_agent_configs(&configured);
        assert_eq!(merged[spec.key].allowed_tools, agent.allowed_tools, "{}", spec.key);
        assert_eq!(merged[spec.key].permission, agent.permission);
    }
}

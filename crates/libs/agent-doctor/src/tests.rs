use super::*;

#[allow(dead_code)]
mod cases {
    use super::*;

    use tempfile::TempDir;

    #[test]
    fn provider_validation_checks_custom_url_shape() {
        assert!(provider_validation_error("openrouter").is_none());
        assert!(provider_validation_error("custom:https://example.com").is_none());
        assert!(provider_validation_error("anthropic-custom:https://example.com").is_none());

        let invalid_custom = provider_validation_error("custom:").unwrap_or_default();
        assert!(invalid_custom.contains("requires a URL"));

        let invalid_unknown = provider_validation_error("totally-fake").unwrap_or_default();
        assert!(invalid_unknown.contains("Unknown provider"));
    }

    #[test]
    fn diag_item_icons() {
        assert_eq!(DiagItem::ok("t", "m").icon(), "✅");
        assert_eq!(DiagItem::warn("t", "m").icon(), "⚠️ ");
        assert_eq!(DiagItem::error("t", "m").icon(), "❌");
    }

    #[test]
    fn diag_item_constructors_preserve_fields() {
        let cases = [
            (DiagItem::ok("config", "valid"), Severity::Ok, "config", "valid"),
            (DiagItem::warn("workspace", "limited"), Severity::Warn, "workspace", "limited"),
            (DiagItem::error("daemon", "unavailable"), Severity::Error, "daemon", "unavailable"),
        ];

        for (item, expected_severity, expected_category, expected_message) in cases {
            assert_eq!(item.severity, expected_severity);
            assert_eq!(item.category, expected_category);
            assert_eq!(item.message, expected_message);
        }
    }

    #[test]
    fn diag_item_into_result_preserves_fields_and_result_icon() {
        let result = DiagItem::warn("daemon", "scheduler component not tracked").into_result();

        assert_eq!(result.severity, Severity::Warn);
        assert_eq!(result.category, "daemon");
        assert_eq!(result.message, "scheduler component not tracked");
        assert_eq!(result.icon(), "⚠️ ");
    }

    #[test]
    fn diag_result_icons_match_all_severities() {
        let cases = [(Severity::Ok, "✅"), (Severity::Warn, "⚠️ "), (Severity::Error, "❌")];

        for (severity, expected_icon) in cases {
            let result = DiagResult { severity, category: String::new(), message: String::new() };

            assert_eq!(result.icon(), expected_icon);
        }
    }

    #[test]
    fn severity_serializes_to_lowercase_names() {
        let cases = [(Severity::Ok, "ok"), (Severity::Warn, "warn"), (Severity::Error, "error")];

        for (severity, expected) in cases {
            assert_eq!(serde_json::to_value(severity).unwrap(), serde_json::json!(expected));
        }
    }

    #[test]
    fn diag_result_serializes_structured_payload() {
        let result = DiagResult {
            severity: Severity::Error,
            category: "workspace".into(),
            message: "path is not writable".into(),
        };

        assert_eq!(
            serde_json::to_value(result).unwrap(),
            serde_json::json!({
                "severity": "error",
                "category": "workspace",
                "message": "path is not writable",
            })
        );
    }

    #[test]
    fn classify_model_probe_error_marks_unsupported_as_skipped() {
        let outcome = classify_model_probe_error(
            "Provider 'copilot' does not support live model discovery yet",
        );
        assert_eq!(outcome, ModelProbeOutcome::Skipped);
    }

    #[test]
    fn classify_model_probe_error_marks_auth_and_plan_issues() {
        let auth_outcome = classify_model_probe_error("OpenAI API error (401): unauthorized");
        assert_eq!(auth_outcome, ModelProbeOutcome::AuthOrAccess);

        let plan_outcome = classify_model_probe_error(
            "Z.AI API error (429): plan does not include requested model",
        );
        assert_eq!(plan_outcome, ModelProbeOutcome::AuthOrAccess);
    }

    #[test]
    fn config_validation_catches_bad_temperature() {
        let config = Config {
            default_temperature: 5.0,
            ..Config::default()
        };
        let mut items = Vec::new();
        check_config_semantics(&config, &mut items);
        let temp_item = items.iter().find(|i| i.message.contains("temperature"));
        assert!(temp_item.is_some());
        assert_eq!(temp_item.unwrap().severity, Severity::Error);
    }

    #[test]
    fn config_validation_accepts_valid_temperature() {
        let config = Config {
            default_temperature: 0.7,
            ..Config::default()
        };
        let mut items = Vec::new();
        check_config_semantics(&config, &mut items);
        let temp_item = items.iter().find(|i| i.message.contains("temperature"));
        assert!(temp_item.is_some());
        assert_eq!(temp_item.unwrap().severity, Severity::Ok);
    }

    #[test]
    fn config_validation_warns_no_channels() {
        let config = Config::default();
        let mut items = Vec::new();
        check_config_semantics(&config, &mut items);
        let ch_item = items.iter().find(|i| i.message.contains("channel"));
        assert!(ch_item.is_some());
        assert_eq!(ch_item.unwrap().severity, Severity::Warn);
    }

    #[test]
    fn config_validation_catches_unknown_provider() {
        let config = Config {
            default_provider: Some("totally-fake".into()),
            ..Config::default()
        };
        let mut items = Vec::new();
        check_config_semantics(&config, &mut items);
        let prov_item = items.iter().find(|i| i.message.contains("default provider"));
        assert!(prov_item.is_some());
        assert_eq!(prov_item.unwrap().severity, Severity::Error);
    }

    #[test]
    fn config_validation_catches_malformed_custom_provider() {
        let config = Config {
            default_provider: Some("custom:".into()),
            ..Config::default()
        };
        let mut items = Vec::new();
        check_config_semantics(&config, &mut items);

        let prov_item = items
            .iter()
            .find(|item| item.message.contains("default provider \"custom:\" is invalid"));
        assert!(prov_item.is_some());
        assert_eq!(prov_item.unwrap().severity, Severity::Error);
    }

    #[test]
    fn config_validation_accepts_custom_provider() {
        let config = Config {
            default_provider: Some("custom:https://my-api.com".into()),
            ..Config::default()
        };
        let mut items = Vec::new();
        check_config_semantics(&config, &mut items);
        let prov_item = items.iter().find(|i| i.message.contains("is valid"));
        assert!(prov_item.is_some());
        assert_eq!(prov_item.unwrap().severity, Severity::Ok);
    }

    #[test]
    fn config_validation_warns_empty_model_route() {
        let config = Config {
            model_routes: vec![agent_config::runtime::ModelRouteConfig {
                hint: "fast".into(),
                provider: "groq".into(),
                model: String::new(),
                max_tokens: None,
                api_key: None,
            }],
            ..Config::default()
        };
        let mut items = Vec::new();
        check_config_semantics(&config, &mut items);
        let route_item = items.iter().find(|i| i.message.contains("empty model"));
        assert!(route_item.is_some());
        assert_eq!(route_item.unwrap().severity, Severity::Warn);
    }

    #[test]
    fn config_validation_warns_empty_embedding_route_model() {
        let config = Config {
            embedding_routes: vec![agent_config::runtime::EmbeddingRouteConfig {
                hint: "semantic".into(),
                provider: "openai".into(),
                model: String::new(),
                dimensions: Some(1536),
                api_key: None,
            }],
            ..Config::default()
        };

        let mut items = Vec::new();
        check_config_semantics(&config, &mut items);
        let route_item = items
            .iter()
            .find(|item| item.message.contains("embedding route \"semantic\" has empty model"));
        assert!(route_item.is_some());
        assert_eq!(route_item.unwrap().severity, Severity::Warn);
    }

    #[test]
    fn config_validation_warns_invalid_embedding_route_provider() {
        let config = Config {
            embedding_routes: vec![agent_config::runtime::EmbeddingRouteConfig {
                hint: "semantic".into(),
                provider: "groq".into(),
                model: "text-embedding-3-small".into(),
                dimensions: None,
                api_key: None,
            }],
            ..Config::default()
        };

        let mut items = Vec::new();
        check_config_semantics(&config, &mut items);
        let route_item =
            items.iter().find(|item| item.message.contains("uses invalid provider \"groq\""));
        assert!(route_item.is_some());
        assert_eq!(route_item.unwrap().severity, Severity::Warn);
    }

    #[test]
    fn config_validation_warns_missing_embedding_hint_target() {
        let mut config = Config::default();
        config.memory.embedding_model = "hint:semantic".into();

        let mut items = Vec::new();
        check_config_semantics(&config, &mut items);
        let route_item = items
            .iter()
            .find(|item| item.message.contains("no matching [[embedding_routes]] entry exists"));
        assert!(route_item.is_some());
        assert_eq!(route_item.unwrap().severity, Severity::Warn);
    }

    #[test]
    fn environment_check_finds_git() {
        let mut items = Vec::new();
        check_environment(&mut items);
        let git_item = items.iter().find(|i| i.message.starts_with("git:"));
        assert!(git_item.is_some());
        assert_eq!(git_item.unwrap().severity, Severity::Ok);
    }

    #[test]
    fn parse_df_available_mb_uses_last_data_line() {
        let stdout =
            "Filesystem 1M-blocks Used Available Use% Mounted on\n/dev/sda1 1000 500 500 50% /\n";
        assert_eq!(parse_df_available_mb(stdout), Some(500));
    }

    #[test]
    fn truncate_for_display_preserves_utf8_boundaries() {
        let preview = truncate_for_display("🙂example-alpha-build", 3);
        assert_eq!(preview, "🙂ex…");
    }

    #[test]
    fn workspace_probe_path_is_hidden_and_unique() {
        let tmp = TempDir::new().unwrap();
        let first = workspace_probe_path(tmp.path());
        let second = workspace_probe_path(tmp.path());

        assert_ne!(first, second);
        assert!(
            first
                .file_name()
                .and_then(|name| name.to_str())
                .is_some_and(|name| name.starts_with(".vibewindow_doctor_probe_"))
        );
    }

    #[test]
    fn config_validation_reports_delegate_agents_in_sorted_order() {
        let mut config = Config::default();
        config.agents.insert(
            "zeta".into(),
            agent_config::runtime::DelegateAgentConfig {
                runtime: Default::default(),
                recommended_prompts: Vec::new(),
                defaults: Default::default(),
                label: None,
                description: None,
                builtin: false,
                mode: "all".into(),
                enabled: true,
                allow_as_subagent: false,
                max_parallel_subagents: 4,
                provider: "totally-fake".into(),
                model: "model-z".into(),
                force_model_selection: false,
                system_prompt: None,
                top_p: None,
                identity_format: None,
                hidden: false,
                max_depth: 3,
                agentic: false,
                allowed_tools: Vec::new(),
                skill_policy: Default::default(),
                skill_prompt_injection_mode: None,
                allowed_skills: Vec::new(),
                options: std::collections::HashMap::new(),
                permission: serde_json::Value::Null,
                max_iterations: 10,
                max_history_messages: 100,
                parallel_tools: false,
                steps: None,
            },
        );
        config.agents.insert(
            "alpha".into(),
            agent_config::runtime::DelegateAgentConfig {
                runtime: Default::default(),
                recommended_prompts: Vec::new(),
                defaults: Default::default(),
                label: None,
                description: None,
                builtin: false,
                mode: "all".into(),
                enabled: true,
                allow_as_subagent: false,
                max_parallel_subagents: 4,
                provider: "totally-fake".into(),
                model: "model-a".into(),
                force_model_selection: false,
                system_prompt: None,
                top_p: None,
                identity_format: None,
                hidden: false,
                max_depth: 3,
                agentic: false,
                allowed_tools: Vec::new(),
                skill_policy: Default::default(),
                skill_prompt_injection_mode: None,
                allowed_skills: Vec::new(),
                options: std::collections::HashMap::new(),
                permission: serde_json::Value::Null,
                max_iterations: 10,
                max_history_messages: 100,
                parallel_tools: false,
                steps: None,
            },
        );

        let mut items = Vec::new();
        check_config_semantics(&config, &mut items);

        let agent_messages: Vec<_> = items
            .iter()
            .filter(|item| item.message.starts_with("agent \""))
            .map(|item| item.message.as_str())
            .collect();

        assert_eq!(agent_messages.len(), 2);
        assert!(agent_messages[0].contains("agent \"alpha\""));
        assert!(agent_messages[1].contains("agent \"zeta\""));
    }
}

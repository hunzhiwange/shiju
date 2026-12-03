#![allow(unused_imports)]
use crate::acp::model_source::profile::AcpLaunchProfile;
use std::{collections::HashMap, io::Write, path::Path};
use serde_json::json;
use model_reasoning::{ReasoningFormat, reasoning_levels, reasoning_profile};
use crate::acp::model_source::drivers::copilot::*;
use model_transport::RelayIdentity;


#[test]
fn acp_model_source_copilot_private_byok_launch_and_revocation() {
    verify_private_byok_launch(false, false, &[]);
}

#[test]
fn acp_model_source_copilot_reasoning_capability_preserves_native_model_routing() {
    verify_private_byok_launch(true, false, &[]);
}

#[test]
fn acp_model_source_copilot_selected_effort_preserves_bound_model() {
    verify_private_byok_launch(true, true, &[]);
}

#[test]
fn acp_model_source_copilot_explicit_tool_list_preserves_private_launch() {
    verify_private_byok_launch(
        false,
        false,
        &[
            "--available-tools=ruejs_graph_probe-rustcodegraph_query",
            "--available-tools=ruejs_graph_probe-rustcodegraph_node",
        ],
    );
}

#[test]
fn acp_model_source_copilot_native_messages_and_responses() {
    use crate::acp::model_source::drivers::{launch_route, source_protocol};
    use model_protocols::ModelProtocol;

    let config = agent_config::schema::AcpAgentConfig {
        command: "copilot".into(),
        args: ["--acp", "--stdio"].map(str::to_owned).to_vec(),
        ..Default::default()
    };
    for (adapter, url, protocol, provider_type, base_url, wire_api) in [
        ("anthropic", "https://example.invalid/v1/messages", ModelProtocol::Messages,
            "anthropic", "http://127.0.0.1:12345", "completions"),
        ("openai-compatible", "https://example.invalid/v1/responses", ModelProtocol::Responses,
            "openai", "http://127.0.0.1:12345/v1", "responses"),
        ("openai-responses", "https://chatgpt.com/backend-api/codex", ModelProtocol::Responses,
            "openai", "http://127.0.0.1:12345/v1", "responses"),
    ] {
        let mut profile = AcpLaunchProfile::new(
            &config,
            RelayIdentity {
                tenant: vw_api_transport::TenantScope::default(),
                project: "p".into(),
                session: format!("copilot-native-{adapter}"),
                provider: "openai".into(),
                model: "chosen".into(),
                generation: 0,
            },
        )
        .unwrap();
        let responses = protocol == ModelProtocol::Responses;
        profile.model_supports_tool_call = true;
        profile.model_supports_temperature = !responses;
        profile.model_supports_reasoning = responses;
        profile.model_reasoning_options = Some(vec![model_reasoning::ReasoningOption::Effort {
            values: vec!["low".into(), "high".into()],
        }]);
        let api = model_types::ApiInfo {
            protocols: None,
            id: "chosen".into(),
            adapter: adapter.into(),
            url: url.into(),
        };
        assert_eq!(source_protocol("copilot", &api).unwrap(), protocol);
        profile.model_api = Some(api);
        let route = launch_route("copilot", &profile).unwrap();
        assert_eq!(route.target, protocol);
        assert!(!route.conversion_required);
        configure(&mut profile, "http://127.0.0.1:12345", "").unwrap();
        let providers: serde_json::Value = serde_json::from_slice(
            &std::fs::read(profile.directory().join("providers.json")).unwrap(),
        )
        .unwrap();
        let provider = &providers["providers"][0];
        assert_eq!(provider["type"], provider_type);
        assert_eq!(provider["baseUrl"], base_url);
        assert_eq!(provider["wireApi"], wire_api);
        assert!(provider["apiKey"].as_str() == Some(profile.binding.bearer_token()));
        assert_eq!(profile.config().env["COPILOT_MODEL"], "vibewindow/chosen");
        let supports = &providers["models"][0]["capabilities"]["supports"];
        assert_eq!(supports["vision"], false);
        if responses {
            assert_eq!(supports["reasoning_effort"], json!(["low", "high"]));
        }
        let history = std::fs::read_link(profile.directory().join("session-state")).unwrap();
        drop(profile);
        std::fs::remove_dir_all(history).unwrap();
    }
}

fn verify_private_byok_launch(reasoning: bool, declared_effort: bool, extra_args: &[&str]) {
    let config = agent_config::schema::AcpAgentConfig {
        command: "copilot".into(),
        args: ["--acp", "--stdio"].into_iter().chain(extra_args.iter().copied()).map(str::to_owned).collect(),
        ..Default::default()
    };
    let mut profile = AcpLaunchProfile::new(
        &config,
        RelayIdentity {
            tenant: vw_api_transport::TenantScope::default(),
            project: "p".into(),
            session: format!("copilot-reasoning-{reasoning}-{declared_effort}-{}", extra_args.len()),
            provider: "provider".into(),
            model: "chosen".into(),
            generation: 0,
        },
    )
    .unwrap();
    profile.model_supports_tool_call = true;
    profile.model_supports_temperature = true;
    profile.model_supports_reasoning = reasoning;
    if declared_effort {
        profile.model_reasoning_options =
            Some(vec![model_reasoning::ReasoningOption::Effort {
                values: ["low", "high", "none", "unsupported", "high"].map(str::to_owned).to_vec(),
            }]);
    }
    profile.model_api = Some(model_types::ApiInfo {
        protocols: None,
        id: "chosen".into(),
        adapter: "openai-compatible".into(),
        url: "https://example.invalid/v1".into(),
    });
    configure(&mut profile, "http://127.0.0.1:12345", "").unwrap();
    let env = &profile.config().env;
    assert_eq!(env["COPILOT_MODEL"], "vibewindow/chosen");
    let providers: serde_json::Value =
        serde_json::from_slice(&std::fs::read(profile.directory().join("providers.json")).unwrap())
            .unwrap();
    assert_eq!(providers["providers"][0]["baseUrl"], "http://127.0.0.1:12345/v1");
    assert_eq!(providers["providers"][0]["apiKey"], profile.binding.bearer_token());
    assert_eq!(providers["models"][0]["wireModel"], "chosen");
    let levels = &providers["models"][0]["capabilities"]["supports"]["reasoning_effort"];
    if declared_effort {
        assert_eq!(levels, &serde_json::json!(["low", "high"]));
    } else {
        assert!(levels.is_null());
    }
    let expected_args: Vec<_> = ["--acp", "--stdio"]
        .into_iter()
        .chain(extra_args.iter().copied())
        .chain(["--no-auto-update"])
        .collect();
    assert_eq!(profile.config().args, expected_args);
    assert_eq!(env["COPILOT_OFFLINE"], "true");
    assert!(!profile.config().args.iter().any(|a| a.contains(profile.binding.bearer_token())));
    let directory = profile.directory().to_path_buf();
    assert_eq!(env["COPILOT_HOME"], directory.to_string_lossy());
    let history = std::fs::read_link(directory.join("session-state")).unwrap();
    std::fs::write(history.join("history-probe"), "no credentials").unwrap();
    let binding = profile.binding.clone();
    let token = binding.bearer_token().to_owned();
    let identity = binding.identity().clone();
    drop(profile);
    assert!(!directory.exists());
    assert!(!binding.accepts(&token, &identity));
    assert_eq!(std::fs::read_to_string(history.join("history-probe")).unwrap(), "no credentials");
    let reissued = AcpLaunchProfile::new(&config, identity).unwrap();
    preserve_history(&reissued).unwrap();
    assert_eq!(std::fs::read_link(reissued.directory().join("session-state")).unwrap(), history);
    assert_ne!(reissued.binding.bearer_token(), token);
    drop(reissued);
    std::fs::remove_dir_all(history).unwrap();
}

#[test]
fn acp_model_source_copilot_conflicting_account_environment_is_rejected() {
    for key in
        ["COPILOT_HOME", "COPILOT_PROVIDER_API_KEY_COMMAND", "GH_COPILOT_TOKEN", "GITHUB_TOKEN"]
    {
        let config = agent_config::schema::AcpAgentConfig {
            command: "copilot".into(),
            args: vec!["--acp".into(), "--stdio".into()],
            env: std::collections::HashMap::from([(key.into(), "conflicting".into())]),
        };
        let mut profile = AcpLaunchProfile::new(
            &config,
            RelayIdentity {
                tenant: vw_api_transport::TenantScope::default(),
                project: "p".into(),
                session: "s".into(),
                provider: "provider".into(),
                model: "chosen".into(),
                generation: 0,
            },
        )
        .unwrap();
        assert!(
            configure(&mut profile, "http://127.0.0.1:12345", "")
                .unwrap_err()
                .to_string()
                .contains("conflicting")
        );
        assert!(!profile.directory().join("providers.json").exists());
        assert_eq!(profile.config().env[key], "conflicting");
    }
}


#[test]
fn acp_model_source_copilot_rejects_nonexact_tool_filters_and_unreviewed_flags() {
    for arg in [
        "--available-tools=",
        "--available-tools",
        "--available-tools=*",
        "--available-tools=grep,view",
        "--available-tools=--allow-all",
        "--allow-all",
        "--excluded-tools=grep",
    ] {
        let config = agent_config::schema::AcpAgentConfig {
            command: "copilot".into(),
            args: ["--acp", "--stdio", arg].map(str::to_owned).to_vec(),
            ..Default::default()
        };
        let mut profile = AcpLaunchProfile::new(
            &config,
            RelayIdentity {
                tenant: vw_api_transport::TenantScope::default(),
                project: "p".into(),
                session: "invalid-copilot-tool-filter".into(),
                provider: "provider".into(),
                model: "chosen".into(),
                generation: 0,
            },
        )
        .unwrap();
        assert!(
            configure(&mut profile, "http://127.0.0.1:12345", "")
                .unwrap_err()
                .to_string()
                .contains("verified ACP arguments"),
            "{arg}",
        );
        assert!(!profile.directory().join("providers.json").exists());
    }
}

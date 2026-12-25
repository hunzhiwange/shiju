use super::*;
use serde_json::json;

#[test]
fn model_efforts_follow_each_models_protocol_and_declared_options() {
    for (provider, id, expected) in [
        (
            "shiju",
            "deepseek-v4-flash",
            vec![
                ReasoningEffort::Auto,
                ReasoningEffort::None,
                ReasoningEffort::High,
                ReasoningEffort::Max,
            ],
        ),
        (
            "token-plan",
            "deepseek-v4.1-flash-1017",
            vec![
                ReasoningEffort::Auto,
                ReasoningEffort::None,
                ReasoningEffort::Low,
                ReasoningEffort::High,
                ReasoningEffort::Max,
            ],
        ),
    ] {
        let io =
            json!({"text": true, "audio": false, "image": false, "video": false, "pdf": false});
        let mut model: model_types::Model = serde_json::from_value(json!({
            "id": id, "providerID": provider, "name": id,
            "api": {"id": id, "adapter": "openai-compatible", "url": "https://example.com/v1"},
            "capabilities": {"temperature": true, "reasoning": true, "attachment": false,
                "toolcall": true, "input": io, "output": io, "interleaved": false},
            "cost": {"input": 0, "output": 0, "cache": {"read": 0, "write": 0}},
            "limit": {"context": 1000, "output": 1000}, "status": "active", "release_date": ""
        }))
        .expect("model fixture");
        assert_eq!(model_efforts(&model), expected);
        model.capabilities.reasoning_options =
            Some(vec![model_reasoning::ReasoningOption::Effort { values: vec!["high".into()] }]);
        assert_eq!(model_efforts(&model), vec![ReasoningEffort::Auto, ReasoningEffort::High]);
        model.capabilities.reasoning = false;
        assert_eq!(model_efforts(&model), vec![ReasoningEffort::Auto]);
    }
}

#[test]
fn configured_delegate_agents_merges_primary_builtins_and_custom_profiles() {
    let config = json!({
        "agents": {
            "office-ppt": {"enabled": true},
            "shiju-native": {"enabled": false},
            "custom-helper": {
                "enabled": true,
                "label": "自定义助手",
                "description": "团队专用智能体"
            },
            "sub-only": {
                "enabled": true,
                "mode": "subagent"
            }
        }
    });
    let (agents, descriptions) = configured_delegate_agents(&config);
    let keys = agents.iter().map(|entry| entry.key.as_deref()).collect::<Vec<_>>();
    assert_eq!(keys[0], None);
    assert!(keys.contains(&Some("shiju-butler")));
    assert!(keys.contains(&Some("task-plan-master")));
    assert!(keys.contains(&Some("office-ppt")));
    assert!(keys.contains(&Some("custom-helper")));
    assert!(!keys.contains(&Some("shiju-native")), "disabled builtin must be excluded");
    assert!(
        !keys.contains(&Some("researcher")),
        "worker subagents must not appear as primary chat agents"
    );
    assert!(
        !keys.contains(&Some("sub-only")),
        "custom subagents must not appear as primary chat agents"
    );
    assert_eq!(descriptions.get("custom-helper").map(String::as_str), Some("团队专用智能体"));
}

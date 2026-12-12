//! 验证轮次策略选择代理及无效配置的主代理回退。

use super::*;

#[test]
fn turn_policy_uses_selected_agent_and_positive_fallbacks() {
    let mut config = agent_config::runtime_schema::Config::default();
    config.agents.insert(
        "main".to_string(),
        agent_config::runtime_schema::DelegateAgentConfig {
            max_iterations: 23,
            max_history_messages: 64,
            ..Default::default()
        },
    );
    config.agents.insert(
        "custom-reviewer".to_string(),
        agent_config::runtime_schema::DelegateAgentConfig {
            max_iterations: 7,
            max_history_messages: 31,
            max_parallel_subagents: 10,
            parallel_tools: false,
            ..Default::default()
        },
    );
    let selected = ChatTurnPolicy::from_config(&config, Some(" custom-reviewer "));
    assert_eq!(selected.max_iterations, 7);
    assert_eq!(selected.max_history_messages, 31);
    assert_eq!(selected.max_parallel_subagents, 10);
    assert!(!selected.parallel_tools);

    let main = ChatTurnPolicy::from_config(&config, None);
    assert_eq!(main.max_iterations, 23);
    assert_eq!(main.max_parallel_subagents, 5);
    assert!(main.parallel_tools);

    let reviewer = config.agents.get_mut("custom-reviewer").expect("custom-reviewer agent");
    reviewer.max_iterations = 0;
    reviewer.max_history_messages = 0;
    let zeroed = ChatTurnPolicy::from_config(&config, Some("custom-reviewer"));
    assert_eq!(zeroed.max_iterations, DEFAULT_MAX_ITERATIONS);
    assert_eq!(zeroed.max_history_messages, DEFAULT_MAX_HISTORY_MESSAGES);

    let reviewer = config.agents.get_mut("custom-reviewer").expect("custom-reviewer agent");
    reviewer.max_iterations = 50_001;
    reviewer.max_history_messages = usize::MAX;
    reviewer.max_parallel_subagents = usize::MAX;
    let unbounded_iterations = ChatTurnPolicy::from_config(&config, Some("custom-reviewer"));
    assert_eq!(unbounded_iterations.max_iterations, 50_001);
    assert_eq!(unbounded_iterations.max_parallel_subagents, 50);
    assert_eq!(unbounded_iterations.max_history_messages, MAX_HISTORY_MESSAGES);
}

#[test]
// 未知或空代理名回退主代理，避免使用未注册身份执行轮次。
fn turn_policy_falls_back_to_main_for_unknown_or_blank_agent() {
    let mut config = agent_config::runtime_schema::Config::default();
    config.agents.insert(
        "main".to_string(),
        agent_config::runtime_schema::DelegateAgentConfig { max_iterations: 19, ..Default::default() },
    );

    assert_eq!(ChatTurnPolicy::from_config(&config, Some("missing")).max_iterations, 19);
    assert_eq!(ChatTurnPolicy::from_config(&config, Some("  ")).max_iterations, 19);
}

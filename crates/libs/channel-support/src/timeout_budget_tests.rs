use super::*;

#[test]
fn effective_channel_message_timeout_secs_clamps_to_minimum() {
    assert_eq!(effective_channel_message_timeout_secs(0), MIN_CHANNEL_MESSAGE_TIMEOUT_SECS);
    assert_eq!(effective_channel_message_timeout_secs(15), MIN_CHANNEL_MESSAGE_TIMEOUT_SECS);
    assert_eq!(effective_channel_message_timeout_secs(300), 300);
}

#[test]
fn channel_message_timeout_budget_scales_with_tool_iterations() {
    assert_eq!(channel_message_timeout_budget_secs(300, 1), 300);
    assert_eq!(channel_message_timeout_budget_secs(300, 2), 600);
    assert_eq!(channel_message_timeout_budget_secs(300, 3), 900);
}

#[test]
fn channel_message_timeout_budget_uses_safe_defaults_and_cap() {
    assert_eq!(channel_message_timeout_budget_secs(300, 0), 300);
    assert_eq!(
        channel_message_timeout_budget_secs(300, 10),
        300 * CHANNEL_MESSAGE_TIMEOUT_SCALE_CAP
    );
}

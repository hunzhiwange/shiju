use super::*;

#[test]
fn parse_runtime_command_allows_approval_commands_on_non_model_channels() {
    assert_eq!(
        parse_runtime_command("slack", "/approve-request shell"),
        Some(ChannelRuntimeCommand::RequestToolApproval("shell".to_string()))
    );
    assert_eq!(
        parse_runtime_command("slack", "/approve-all-once"),
        Some(ChannelRuntimeCommand::RequestAllToolsOnce)
    );
    assert_eq!(
        parse_runtime_command("slack", "/approve-confirm apr-deadbeef"),
        Some(ChannelRuntimeCommand::ConfirmToolApproval("apr-deadbeef".to_string()))
    );
    assert_eq!(
        parse_runtime_command("slack", "/approve-allow apr-deadbeef"),
        Some(ChannelRuntimeCommand::ApprovePendingRequest("apr-deadbeef".to_string()))
    );
    assert_eq!(
        parse_runtime_command("slack", "/approve-deny apr-deadbeef"),
        Some(ChannelRuntimeCommand::DenyToolApproval("apr-deadbeef".to_string()))
    );
    assert_eq!(
        parse_runtime_command("slack", "/approve-pending"),
        Some(ChannelRuntimeCommand::ListPendingApprovals)
    );
    assert_eq!(
        parse_runtime_command("slack", "/approve shell"),
        Some(ChannelRuntimeCommand::ApproveTool("shell".to_string()))
    );
    assert_eq!(
        parse_runtime_command("slack", "/unapprove shell"),
        Some(ChannelRuntimeCommand::UnapproveTool("shell".to_string()))
    );
    assert_eq!(
        parse_runtime_command("slack", "/approvals"),
        Some(ChannelRuntimeCommand::ListApprovals)
    );
    assert_eq!(
        parse_runtime_command("slack", "/models"),
        Some(ChannelRuntimeCommand::ShowProviders)
    );
}

#[test]
fn approval_phrases_without_slash_are_not_commands() {
    for phrase in [
        "授权工具 shell",
        " approve tool shell ",
        "请一次性允许所有工具和命令",
        "确认授权 apr-deadbeef",
        "撤销工具 shell",
        "查看授权",
        "show pending approvals",
    ] {
        assert_eq!(parse_runtime_command("telegram", phrase), None, "{phrase}");
    }
}

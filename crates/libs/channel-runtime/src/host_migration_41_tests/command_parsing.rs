//! 验证通道审批命令的解析，以及普通文本不会被解析为命令。

use super::*;

/// 测试非模型通道上的工具授权命令解析
///
/// # 功能说明
///
/// 验证 `parse_runtime_command` 函数在文本通道（如 Slack）上能够正确解析
/// 各种工具授权相关的斜杠命令，包括：
///
/// - 请求授权：`/approve-request`
/// - 一次性授权：`/approve-all-once`
/// - 确认授权：`/approve-confirm`
/// - 允许待审批请求：`/approve-allow`
/// - 拒绝审批：`/approve-deny`
/// - 列出待审批：`/approve-pending`
/// - 批准工具：`/approve`
/// - 撤销授权：`/unapprove`
/// - 查看授权列表：`/approvals`
///
/// # 测试用例
///
/// | 命令 | 预期结果 |
/// |------|---------|
/// | `/approve-request shell` | 请求工具 "shell" 的授权 |
/// | `/approve-all-once` | 一次性允许所有工具 |
/// | `/approve-confirm apr-deadbeef` | 确认授权请求 "apr-deadbeef" |
/// | `/approve-allow apr-deadbeef` | 允许待审批请求 "apr-deadbeef" |
/// | `/approve-deny apr-deadbeef` | 拒绝工具审批 "apr-deadbeef" |
/// | `/approve-pending` | 列出所有待审批项 |
/// | `/approve shell` | 批准工具 "shell" |
/// | `/unapprove shell` | 撤销工具 "shell" 的授权 |
/// | `/approvals` | 列出所有授权 |
/// | `/models` | 展示可用 provider |
///
/// # 边界条件
///
/// - 审批命令与模型命令都可在 Slack 文本通道上解析，不按渠道限制模型命令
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

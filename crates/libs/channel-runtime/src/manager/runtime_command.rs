use super::*;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ChannelRuntimeCommand {
    Help(String),
    Status,
    Stop,
    Settings,
    Effort(String),
    Error(String),
    ListProjects,
    ShowProject,
    SelectProject(String),
    ShowProviders,
    SetProvider(String),
    ShowModel,
    SetModel(String),
    NewSession,
    ClearSession,
    ListSessions,
    ResumeSession(String),
    ContinueSession,
    RenameSession(String),
    ArchiveSession(String),
    ForkSession(String),
    CompactSession(String),
    ResetSession(String),
    TaskMode,
    RequestAllToolsOnce,
    RequestToolApproval(String),
    ConfirmToolApproval(String),
    ApprovePendingRequest(String),
    DenyToolApproval(String),
    ListPendingApprovals,
    ApproveTool(String),
    UnapproveTool(String),
    ListApprovals,
}

pub fn parse_runtime_command(
    _channel_name: &str,
    content: &str,
) -> Option<ChannelRuntimeCommand> {
    let trimmed = content.trim();
    if !trimmed.starts_with('/') {
        return None;
    }
    let mut parts = trimmed.split_whitespace();
    let token = parts.next()?;
    let name =
        token.split('@').next().unwrap_or(token).trim_start_matches('/').to_ascii_lowercase();
    let args: Vec<_> = parts.collect();
    let Some(meta) = super::catalog::find_command(&name) else {
        return Some(ChannelRuntimeCommand::Error(format!(
            "未知或不支持的命令 /{name}。使用 /help 查看已接通命令；CLI 管理命令暂不开放。"
        )));
    };
    if args.len() < meta.min_args || args.len() > meta.max_args {
        return Some(ChannelRuntimeCommand::Error(format!(
            "参数错误。用法：{}。使用 /help {} 查看详情。",
            meta.usage, meta.name
        )));
    }
    let tail = args.join(" ");
    Some(match meta.name {
        "help" => ChannelRuntimeCommand::Help(tail),
        "stop" => ChannelRuntimeCommand::Stop,
        "status" => ChannelRuntimeCommand::Status,
        "settings" => ChannelRuntimeCommand::Settings,
        "effort" => ChannelRuntimeCommand::Effort(tail),
        "projects" => ChannelRuntimeCommand::ListProjects,
        "project" if tail.is_empty() => ChannelRuntimeCommand::ShowProject,
        "project" => ChannelRuntimeCommand::SelectProject(tail),
        "new" => ChannelRuntimeCommand::NewSession,
        "clear" => ChannelRuntimeCommand::ClearSession,
        "sessions" => ChannelRuntimeCommand::ListSessions,
        "resume" => ChannelRuntimeCommand::ResumeSession(tail),
        "continue" => ChannelRuntimeCommand::ContinueSession,
        "rename" => ChannelRuntimeCommand::RenameSession(tail),
        "archive" if tail.is_empty() || (args.len() == 2 && args[0] == "confirm") => {
            ChannelRuntimeCommand::ArchiveSession(tail)
        }
        "archive" => {
            ChannelRuntimeCommand::Error("用法：/archive 或 /archive confirm <当前会话ID>。".into())
        }
        "fork" => ChannelRuntimeCommand::ForkSession(tail),
        "compact" => ChannelRuntimeCommand::CompactSession(tail),
        "reset" => ChannelRuntimeCommand::ResetSession(tail),
        "task" => ChannelRuntimeCommand::TaskMode,
        "models" if tail.is_empty() => ChannelRuntimeCommand::ShowProviders,
        "models" => ChannelRuntimeCommand::SetProvider(tail),
        "model" if tail.is_empty() => ChannelRuntimeCommand::ShowModel,
        "model" => ChannelRuntimeCommand::SetModel(tail),
        "approve-all-once" => ChannelRuntimeCommand::RequestAllToolsOnce,
        "approve-request" => ChannelRuntimeCommand::RequestToolApproval(tail),
        "approve-confirm" => ChannelRuntimeCommand::ConfirmToolApproval(tail),
        "approve-allow" => ChannelRuntimeCommand::ApprovePendingRequest(tail),
        "approve-deny" => ChannelRuntimeCommand::DenyToolApproval(tail),
        "approve-pending" => ChannelRuntimeCommand::ListPendingApprovals,
        "approve" => ChannelRuntimeCommand::ApproveTool(tail),
        "unapprove" => ChannelRuntimeCommand::UnapproveTool(tail),
        "approvals" => ChannelRuntimeCommand::ListApprovals,
        _ => ChannelRuntimeCommand::Error("该命令尚未接通。使用 /help。".into()),
    })
}

pub fn is_runtime_token(value: &str) -> bool {
    let token = value.trim();
    !token.is_empty()
        && token.chars().all(|ch| ch.is_ascii_alphanumeric() || matches!(ch, '_' | '-' | '.' | ':'))
}

pub fn approval_target_label(tool_name: &str) -> String {
    if tool_name == APPROVAL_ALL_TOOLS_ONCE_TOKEN {
        "all tools/commands (one-time bypass token)".to_string()
    } else {
        tool_name.to_string()
    }
}

pub fn is_approval_management_command(command: &ChannelRuntimeCommand) -> bool {
    matches!(
        command,
        ChannelRuntimeCommand::RequestAllToolsOnce
            | ChannelRuntimeCommand::RequestToolApproval(_)
            | ChannelRuntimeCommand::ConfirmToolApproval(_)
            | ChannelRuntimeCommand::ApprovePendingRequest(_)
            | ChannelRuntimeCommand::DenyToolApproval(_)
            | ChannelRuntimeCommand::ListPendingApprovals
            | ChannelRuntimeCommand::ApproveTool(_)
            | ChannelRuntimeCommand::UnapproveTool(_)
            | ChannelRuntimeCommand::ListApprovals
    )
}

#[cfg(test)]
#[path = "../runtime_command/command_tests.rs"]
mod command_tests;

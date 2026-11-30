//! 运行时命令的执行入口。
//!
//! 本模块在通道消息进入模型前拦截控制命令，并发送响应。审批管理使用明确的斜杠命令，
//! 入站消息遵循通道自身的访问控制。

use super::*;
use super::approval_commands::{
    handle_approve_pending_request, handle_approve_tool, handle_confirm_tool_approval,
    handle_deny_tool_approval, handle_list_approvals, handle_list_pending_approvals,
    handle_request_all_tools_once, handle_request_tool_approval, handle_unapprove_tool,
};
use super::command::{
    ChannelRuntimeCommand, is_approval_management_command, parse_runtime_command,
};
use super::session_commands::{
    handle_set_model, handle_set_provider, handle_show_model, handle_task_mode,
};
use super::task_mode::handle_task_mode_message_if_needed;

async fn send_runtime_command_response(
    channel: &Arc<dyn Channel>,
    msg: &traits::ChannelMessage,
    response: String,
) {
    if let Err(err) = channel
        .send(&SendMessage::new(response, &msg.reply_target).in_thread(msg.thread_ts.clone()))
        .await
    {
        tracing::warn!("Failed to send runtime command response on {}: {err}", channel.name());
    }
}

/// 如消息是运行时命令则执行它，并返回是否已消费该消息。
///
/// 参数：
/// - `ctx`：通道运行时上下文。
/// - `msg`：入站通道消息。
/// - `target_channel`：用于回复的通道实例，缺失时命令会被静默消费。
///
/// 返回值：消息被运行时命令或任务模式处理时返回 `true`；应继续进入模型时返回 `false`。
///
/// 错误处理：各子处理器把结果格式化为用户回复；发送失败只记录警告，避免监听循环中断。
pub async fn handle_runtime_command_if_needed(
    host: &dyn crate::command_host::CommandHost,
    ctx: &ChannelRuntimeContext,
    msg: &traits::ChannelMessage,
    target_channel: Option<&Arc<dyn Channel>>,
) -> bool {
    host.prepare_catalog();
    let sender_key = channel_support::scope::scoped_history_key(ctx, msg, host.command_tenant());
    let Some(command) = parse_runtime_command(&msg.channel, &msg.content) else {
        return handle_task_mode_message_if_needed(host, ctx, msg, &sender_key, target_channel).await;
    };

    let Some(channel) = target_channel else {
        return true;
    };

    let read_only = matches!(
        &command,
        ChannelRuntimeCommand::Stop
            | ChannelRuntimeCommand::Help(_)
            | ChannelRuntimeCommand::Error(_)
            | ChannelRuntimeCommand::Status
            | ChannelRuntimeCommand::Settings
            | ChannelRuntimeCommand::ListProjects
            | ChannelRuntimeCommand::ShowProject
            | ChannelRuntimeCommand::ShowProviders
            | ChannelRuntimeCommand::ShowModel
    ) || matches!(&command, ChannelRuntimeCommand::Effort(value) if value.is_empty())
        || is_approval_management_command(&command);
    if !read_only && active_channel_task(ctx, msg).is_some() {
        send_channel_busy(ctx, msg).await;
        return true;
    }
    let mut current = get_route_selection(ctx, &sender_key);
    let sender = msg.sender.as_str();
    let source_channel = msg.channel.as_str();
    let reply_target = msg.reply_target.as_str();
    if let ChannelRuntimeCommand::Help(query) = &command {
        for response in super::catalog::help_messages(query) {
            send_runtime_command_response(channel, msg, response).await;
        }
        return true;
    }

    let response_future = async {
        match command {
            ChannelRuntimeCommand::Help(_) => unreachable!("help already sent"),
            ChannelRuntimeCommand::Error(error) => error,
            ChannelRuntimeCommand::Stop => stop_channel_task(ctx, msg).await,
            ChannelRuntimeCommand::Status | ChannelRuntimeCommand::Settings => {
                super::session_commands::handle_status(host, ctx, msg, &current).await
            }
            ChannelRuntimeCommand::Effort(level) => {
                super::session_commands::handle_effort(ctx, &sender_key, &mut current, &level).await
            }
            ChannelRuntimeCommand::ListProjects
            | ChannelRuntimeCommand::ShowProject
            | ChannelRuntimeCommand::SelectProject(_) => {
                super::project_commands::handle_project_command(ctx, msg).await
            }
            ChannelRuntimeCommand::ShowProviders => {
                super::session_commands::handle_models(&current).await
            }
            ChannelRuntimeCommand::SetProvider(raw_provider) => {
                handle_set_provider(ctx, &sender_key, &mut current, raw_provider).await
            }
            ChannelRuntimeCommand::ShowModel => {
                handle_show_model(&current, ctx.workspace_dir.as_path())
            }
            ChannelRuntimeCommand::SetModel(raw_model) => {
                handle_set_model(ctx, &sender_key, &mut current, raw_model).await
            }
            command @ (ChannelRuntimeCommand::NewSession
            | ChannelRuntimeCommand::ClearSession
            | ChannelRuntimeCommand::ListSessions
            | ChannelRuntimeCommand::ResumeSession(_)
            | ChannelRuntimeCommand::ContinueSession
            | ChannelRuntimeCommand::RenameSession(_)
            | ChannelRuntimeCommand::ArchiveSession(_)
            | ChannelRuntimeCommand::ForkSession(_)
            | ChannelRuntimeCommand::CompactSession(_)
            | ChannelRuntimeCommand::ResetSession(_)) => {
                Box::pin(super::session_lifecycle::handle_session_lifecycle_command(host,
                    ctx, msg, command,
                ))
                .await
            }
            ChannelRuntimeCommand::TaskMode => handle_task_mode(ctx, msg, &sender_key).await,
            ChannelRuntimeCommand::RequestAllToolsOnce => {
                handle_request_all_tools_once(ctx, sender, source_channel, reply_target)
            }
            ChannelRuntimeCommand::RequestToolApproval(raw_tool_name) => {
                handle_request_tool_approval(
                    ctx,
                    sender,
                    source_channel,
                    reply_target,
                    raw_tool_name,
                )
            }
            ChannelRuntimeCommand::ApprovePendingRequest(raw_request_id) => {
                handle_approve_pending_request(
                    ctx,
                    sender,
                    source_channel,
                    reply_target,
                    raw_request_id,
                )
            }
            ChannelRuntimeCommand::ConfirmToolApproval(raw_request_id) => {
                handle_confirm_tool_approval(
                    ctx,
                    sender,
                    source_channel,
                    reply_target,
                    raw_request_id,
                )
                .await
            }
            ChannelRuntimeCommand::DenyToolApproval(raw_request_id) => {
                handle_deny_tool_approval(ctx, sender, source_channel, reply_target, raw_request_id)
            }
            ChannelRuntimeCommand::ListPendingApprovals => {
                handle_list_pending_approvals(ctx, sender, source_channel, reply_target)
            }
            ChannelRuntimeCommand::ApproveTool(raw_tool_name) => {
                handle_approve_tool(ctx, raw_tool_name).await
            }
            ChannelRuntimeCommand::UnapproveTool(raw_tool_name) => {
                handle_unapprove_tool(ctx, raw_tool_name).await
            }
            ChannelRuntimeCommand::ListApprovals => {
                handle_list_approvals(ctx, sender, source_channel, reply_target).await
            }
        }
    };
    let mut response = None;
    if let Some(snapshot) = &ctx.message_snapshot {
        host.in_project_scope(snapshot, Box::pin(async { response = Some(response_future.await); })).await;
    } else { response = Some(response_future.await); }
    let response = response.expect("command scope completed");

    send_runtime_command_response(channel, msg, response).await;
    true
}

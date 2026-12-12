use super::*;
use channel_support::routing_context::set_route_selection;

pub fn set_sender_task_mode(ctx: &ChannelRuntimeContext, sender_key: &str, enabled: bool) {
    let mut current = get_route_selection(ctx, sender_key);
    current.task_mode_enabled = enabled;
    set_route_selection(ctx, sender_key, current);
}

pub async fn handle_task_mode_message_if_needed(
    host: &dyn crate::command_host::CommandHost,
    ctx: &ChannelRuntimeContext,
    msg: &traits::ChannelMessage,
    sender_key: &str,
    target_channel: Option<&Arc<dyn Channel>>,
) -> bool {
    let current = get_route_selection(ctx, sender_key);
    if !current.task_mode_enabled {
        return false;
    }
    let Some(channel) = target_channel else {
        return true;
    };
    let content = msg.content.trim();
    if content.is_empty() {
        return true;
    }

    let model = (!current.model.trim().is_empty()).then_some(current.model.as_str());
    let project_dir = channel_project_directory(ctx);
    let project_path = project_dir.to_string_lossy().to_string();
    let response = match host.create_task(&project_path, 999, model, content) {
        Ok(created_task) => format!("任务已创建，任务编号：{}", created_task),
        Err(err) => format!("任务创建失败：{err}"),
    };

    if let Err(err) = channel
        .send(&SendMessage::new(response, &msg.reply_target).in_thread(msg.thread_ts.clone()))
        .await
    {
        tracing::warn!("Failed to send runtime command response on {}: {err}", channel.name());
    }
    true
}

//! 消息处理助手模块
//!
//! 本模块提供通道管理器中处理消息的核心辅助函数，负责消息的日志记录、
//! 钩子处理、错误通知以及历史记录管理等功能。
//!
//! # 主要功能
//!
//! - **入站消息处理**：记录消息日志、应用入站钩子
//! - **自动保存**：将符合条件的消息自动存储到记忆系统
//! - **历史管理**：查询和加载对话历史记录
//! - **错误通知**：向用户报告 provider 初始化失败等异常情况

use super::*;

/// 记录入站消息的日志信息
///
/// 将消息同时输出到控制台和运行时追踪系统，便于调试和监控。
/// 控制台输出使用截断格式以保持可读性，追踪系统则记录更完整的信息。
///
/// # 参数
///
/// - `msg`: 通道消息引用，包含发送者、内容、通道等元数据
///
/// # 日志内容
///
/// 控制台输出格式：`💬 [通道] from 发送者: 内容预览`
///
/// 追踪系统记录的字段：
/// - `sender`: 消息发送者标识
/// - `message_id`: 消息唯一标识
/// - `reply_target`: 回复目标
/// - `content_preview`: 消息内容预览（最多160字符）
pub fn log_inbound_message(msg: &traits::ChannelMessage) {
    println!(
        "  💬 [{}] from {}: {}",
        msg.channel,
        msg.sender,
        truncate_with_ellipsis(&msg.content, 80)
    );
    runtime_trace::record_event(
        "channel_message_inbound",
        Some(msg.channel.as_str()),
        None,
        None,
        None,
        None,
        None,
        serde_json::json!({
            "sender": msg.sender,
            "message_id": msg.id,
            "reply_target": msg.reply_target,
            "content_preview": truncate_with_ellipsis(&msg.content, 160),
        }),
    );
}

/// 对入站消息应用钩子处理
///
/// 如果配置了消息接收钩子，则执行钩子逻辑，允许钩子修改或取消消息。
/// 这是消息处理流水线中的第一个可扩展点。
///
/// # 参数
///
/// - `ctx`: 通道运行时上下文，包含钩子配置
/// - `msg`: 待处理的通道消息
///
/// # 返回值
///
/// - `Some(modified_msg)`: 消息通过钩子（可能被修改），继续处理流程
/// - `None`: 钩子取消了消息，应停止后续处理
///
/// # 钩子行为
///
/// - `HookResult::Cancel(reason)`: 钩子拒绝消息，记录原因并返回 `None`
/// - `HookResult::Continue(modified)`: 钩子允许消息通过，返回可能修改后的消息
///
/// # 示例
///
/// ```ignore
/// if let Some(processed_msg) = apply_inbound_hooks(&ctx, raw_msg).await {
///     // 继续处理消息
/// } else {
///     // 消息被钩子取消
/// }
/// ```
pub async fn apply_inbound_hooks(
    ctx: &ChannelRuntimeContext,
    msg: traits::ChannelMessage,
) -> Option<traits::ChannelMessage> {
    if let Some(hooks) = &ctx.hooks {
        match hooks.run_on_message_received(msg).await {
            agent_hooks::HookResult::Cancel(reason) => {
                tracing::info!(%reason, "incoming message dropped by hook");
                None
            }
            agent_hooks::HookResult::Continue(modified) => Some(modified),
        }
    } else {
        Some(msg)
    }
}

/// 通知用户 provider 初始化失败
///
/// 当 AI 模型 provider 初始化失败时，向用户发送友好的错误通知，
/// 提示用户使用 `/models` 命令选择其他 provider。
///
/// # 参数
///
/// - `msg`: 原始消息引用，用于确定回复目标
/// - `target_channel`: 目标通道引用
/// - `provider_name`: 失败的 provider 名称
/// - `err`: 初始化错误
///
/// # 安全处理
///
/// 错误信息会经过 `sanitize_api_error` 函数处理，移除敏感信息
/// （如 API 密钥、内部路径等）后再展示给用户。
pub async fn notify_provider_init_failure(
    msg: &traits::ChannelMessage,
    target_channel: Option<&Arc<dyn Channel>>,
    provider_name: &str,
    err: anyhow::Error,
) {
    // 清理错误信息，移除敏感内容
    let safe_err = agent_providers::sanitize_api_error(&err.to_string());
    let message = format!(
        "⚠️ Failed to initialize provider `{}`. Please run `/models` to choose another provider.\nDetails: {safe_err}",
        provider_name
    );
    if let Some(channel) = target_channel {
        let _ = channel
            .send(&SendMessage::new(message, &msg.reply_target).in_thread(msg.thread_ts.clone()))
            .await;
    }
}

/// 根据配置自动保存消息到记忆系统
///
/// 当满足以下条件时，将消息内容自动存储到对话记忆中：
/// 1. `auto_save_memory` 配置项已启用
/// 2. 消息内容长度达到最小字符数要求
///
/// # 参数
///
/// - `ctx`: 通道运行时上下文，包含自动保存配置和记忆存储
/// - `msg`: 待保存的通道消息
///
/// # 存储格式
///
/// - 类别：`MemoryCategory::Conversation`
/// - 键：由 `conversation_memory_key` 函数生成，基于通道和用户信息
/// - 无过期时间
pub async fn maybe_auto_save_message(
    ctx: &ChannelRuntimeContext,
    msg: &traits::ChannelMessage,
) {
    if ctx.auto_save_memory && msg.content.chars().count() >= AUTOSAVE_MIN_MESSAGE_CHARS {
        let scope_key = ctx.message_snapshot.as_ref().map(|snapshot| snapshot.scope.key());
        let autosave_key = match scope_key.as_deref() {
            Some(scope) => {
                serde_json::to_string(&(scope, &msg.id)).expect("serializable memory identity")
            }
            None => channel_support::history::conversation_memory_key(msg, channel_chat_scope(ctx, msg).tenant),
        };
        let _ = ctx
            .memory
            .store(&autosave_key, &msg.content, MemoryCategory::Conversation, scope_key.as_deref())
            .await;
    }
}

/// 检查指定键是否存在对话历史记录
///
/// 查询会话历史缓存，判断是否存在之前保存的对话轮次。
///
/// # 参数
///
/// - `ctx`: 通道运行时上下文，包含对话历史缓存
/// - `history_key`: 历史记录的查询键
///
/// # 返回值
///
/// - `true`: 存在至少一条历史记录
/// - `false`: 无历史记录或键不存在
///
/// # 线程安全
///
/// 使用 `Mutex` 保护共享状态，锁 poisoned 时会恢复并返回 false。
pub fn has_prior_history(ctx: &ChannelRuntimeContext, history_key: &str) -> bool {
    ctx.conversation_histories
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .get(history_key)
        .is_some_and(|turns| !turns.is_empty())
}

/// 加载之前的对话轮次
///
/// 从缓存中获取历史对话，并进行规范化处理。如果是首次对话（无历史记录），
/// 会将记忆上下文注入到用户消息中，为 AI 提供相关背景信息。
///
/// # 参数
///
/// - `ctx`: 通道运行时上下文
/// - `history_key`: 历史记录的查询键
/// - `user_turn_content`: 当前用户消息内容
/// - `had_prior_history`: 是否之前已存在历史记录
///
/// # 返回值
///
/// 返回规范化的对话轮次列表（`ChatMessage` 向量）
///
/// # 记忆上下文注入
///
/// 当 `had_prior_history` 为 `false` 时，会：
/// 1. 调用 `build_memory_context` 获取相关记忆
/// 2. 将记忆上下文追加到最后一轮用户消息的开头
///
/// 这样 AI 在首次对话时就能获得用户的相关背景信息。
///
/// # 示例流程
///
/// ```ignore
/// let history_key = format!("{}_{}", channel_id, user_id);
/// let had_prior = has_prior_history(&ctx, &history_key);
/// let turns = load_prior_turns(&ctx, &history_key, &user_msg, had_prior).await;
/// // turns 可直接用于构建 AI 请求
/// ```
pub async fn load_prior_turns(
    ctx: &ChannelRuntimeContext,
    history_key: &str,
    user_turn_content: &str,
    had_prior_history: bool,
) -> Vec<ChatMessage> {
    // 从缓存获取原始历史记录
    let prior_turns_raw = ctx
        .conversation_histories
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .get(history_key)
        .cloned()
        .unwrap_or_default();

    // Preserve message boundaries so checkpoint prefix validation can replay raw history.
    let mut prior_turns = prior_turns_raw;

    // 首次对话时注入记忆上下文
    if !had_prior_history {
        let memory_context = build_memory_context(
            ctx.memory.as_ref(),
            user_turn_content,
            ctx.min_relevance_score,
            ctx.message_snapshot.as_ref().map(|_| history_key),
        )
        .await;
        // 如果最后一轮是用户消息，在其前面追加记忆上下文
        if let Some(last_turn) = prior_turns.last_mut()
            && last_turn.role == "user" && !memory_context.is_empty() {
                last_turn.content = format!("{memory_context}{user_turn_content}");
            }
    }

    prior_turns
}

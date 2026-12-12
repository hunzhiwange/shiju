use super::*;

struct ChannelTaskGuard {
    ctx: Arc<ChannelRuntimeContext>,
    scope: ChannelChatScope,
    task_id: u64,
    completion: Arc<InFlightTaskCompletion>,
    gate: Option<tokio::sync::OwnedRwLockWriteGuard<()>>,
}

impl Drop for ChannelTaskGuard {
    fn drop(&mut self) {
        let mut state = self.ctx.project_state.lock().unwrap_or_else(|e| e.into_inner());
        if state.active.get(&self.scope).is_some_and(|task| task.task_id == self.task_id) {
            state.active.remove(&self.scope);
        }
        drop(self.gate.take());
        self.completion.mark_done();
    }
}

pub fn active_channel_task(
    ctx: &ChannelRuntimeContext,
    msg: &traits::ChannelMessage,
) -> Option<InFlightSenderTaskState> {
    tracing::trace!(scope = %interruption_scope_key(ctx, msg), "Checking active channel task");
    let scope = channel_chat_scope(ctx, msg);
    ctx.project_state.lock().unwrap_or_else(|e| e.into_inner()).active.get(&scope).cloned()
}

pub async fn stop_channel_task(
    ctx: &ChannelRuntimeContext,
    msg: &traits::ChannelMessage,
) -> String {
    let Some(task) = active_channel_task(ctx, msg) else {
        return "当前聊天没有正在执行的任务。".into();
    };
    task.cancellation.cancel();
    if tokio::time::timeout(Duration::from_secs(2), task.completion.wait()).await.is_err() {
        return "已请求取消，任务或反馈仍在退出；尚未停止，请稍后重试 /stop。".into();
    }
    "当前聊天执行已停止。".into()
}

pub async fn send_channel_busy(ctx: &ChannelRuntimeContext, msg: &traits::ChannelMessage) {
    if let Some(channel) = channel_for_message(ctx, msg) {
        let _ = channel
            .send(
                &SendMessage::new(
                    "当前聊天繁忙，请先使用 /stop，等待停止确认后重试。",
                    &msg.reply_target,
                )
                .in_thread(msg.thread_ts.clone()),
            )
            .await;
    }
}

pub async fn process_channel_message(
    host: &'static dyn crate::host::ChannelHost,
    ctx: Arc<ChannelRuntimeContext>,
    msg: traits::ChannelMessage,
    cancellation: CancellationToken,
) {
    if cancellation.is_cancelled() {
        return;
    }
    log_inbound_message(&msg);
    let Some(msg) = apply_inbound_hooks(ctx.as_ref(), msg).await else { return };
    if cancellation.is_cancelled() {
        return;
    }
    let command = parse_runtime_command(&msg.channel, &msg.content);
    if let Some(command) = command {
        let guarded = matches!(
            command,
            ChannelRuntimeCommand::SetModel(_)
                | ChannelRuntimeCommand::SetProvider(_)
                | ChannelRuntimeCommand::TaskMode
        ) || matches!(&command, ChannelRuntimeCommand::Effort(value) if !value.is_empty());
        let gate = channel_chat_gate(&ctx, &msg);
        let _guard = if guarded {
            match gate.try_write() {
                Ok(guard) => Some(guard),
                Err(_) => {
                    send_channel_busy(&ctx, &msg).await;
                    return;
                }
            }
        } else {
            None
        };
        Box::pin(super::message::process_channel_message_inner(host, ctx, msg, cancellation)).await;
        return;
    }
    if active_channel_task(&ctx, &msg).is_some() {
        send_channel_busy(&ctx, &msg).await;
        return;
    }
    let gate = channel_chat_gate(&ctx, &msg);
    let Ok(guard) = gate.try_write_owned() else {
        send_channel_busy(&ctx, &msg).await;
        return;
    };
    let scope = channel_chat_scope(&ctx, &msg);
    static SEQUENCE: AtomicU64 = AtomicU64::new(1);
    let id = SEQUENCE.fetch_add(1, Ordering::Relaxed);
    let completion = Arc::new(InFlightTaskCompletion::new());
    ctx.project_state.lock().unwrap_or_else(|e| e.into_inner()).active.insert(
        scope.clone(),
        InFlightSenderTaskState {
            task_id: id,
            cancellation: cancellation.clone(),
            completion: completion.clone(),
        },
    );
    let cancel_on_drop = cancellation.clone().drop_guard();
    let task_guard =
        ChannelTaskGuard { ctx: ctx.clone(), scope, task_id: id, completion, gate: Some(guard) };
    let operation = async move {
        let _task_guard = task_guard;
        super::message::process_channel_message_inner(host, ctx.clone(), msg, cancellation).await;
    };
    #[cfg(not(target_arch = "wasm32"))]
    let worker = tokio::spawn(operation);
    #[cfg(target_arch = "wasm32")]
    let worker = tokio::task::spawn_local(operation);
    log_worker_join_result(worker.await);
    drop(cancel_on_drop);
}

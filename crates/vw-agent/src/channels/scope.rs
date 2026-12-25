use super::*;

#[cfg(all(not(test), not(target_arch = "wasm32")))]
pub(crate) use channel_support::scope::ChannelMessageSnapshot;
#[cfg(any(test, target_arch = "wasm32"))]
pub(crate) use channel_support::scope::{
    ChannelChatScope, ChannelMessageScope, ChannelMessageSnapshot, ChannelProjectSource,
    ChannelProjectState,
};

pub(crate) async fn resolve_channel_message_snapshot(
    ctx: &ChannelRuntimeContext,
    msg: &traits::ChannelMessage,
) -> Result<ChannelMessageSnapshot> {
    channel_support::scope::resolve_channel_message_snapshot(
        &ctx.project_state,
        ctx.message_snapshot.as_ref(),
        &ctx.workspace_dir,
        msg,
    )
    .await
}

pub(crate) fn scoped_history_key(
    ctx: &ChannelRuntimeContext,
    msg: &traits::ChannelMessage,
) -> String {
    channel_support::scope::scoped_history_key(
        ctx,
        msg,
        crate::session::ui_store::current_tenant_scope(),
    )
}

#[cfg(any(test, target_arch = "wasm32"))]
pub(crate) use channel_support::scope::channel_project_directory;

#[cfg(any(test, target_arch = "wasm32"))]
pub(crate) use channel_support::scope::channel_instance_key;

#[cfg(any(test, target_arch = "wasm32"))]
pub(crate) use channel_support::scope::channel_for_message;

#[cfg(any(test, target_arch = "wasm32"))]
pub(crate) use channel_support::scope::channel_chat_scope;

pub(crate) fn channel_chat_gate(
    ctx: &ChannelRuntimeContext,
    msg: &traits::ChannelMessage,
) -> Arc<tokio::sync::RwLock<()>> {
    channel_support::scope::channel_chat_gate(&ctx.project_state, msg)
}

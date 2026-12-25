use super::*;

#[cfg(any(test, target_arch = "wasm32"))]
pub(crate) use channel_support::session::sender_session_store;

pub(crate) async fn clear_sender_session_id(
    ctx: &ChannelRuntimeContext,
    msg: &traits::ChannelMessage,
) -> Result<()> {
    let snapshot = resolve_channel_message_snapshot(ctx, msg).await?;
    channel_support::session::clear_sender_session_scope(&snapshot.scope);
    Ok(())
}

pub(crate) async fn resolve_or_create_sender_session_id(
    snapshot: &ChannelMessageSnapshot,
    msg: &traits::ChannelMessage,
    route: Option<ChannelRouteSelection>,
) -> Result<String> {
    crate::session::ui_store::with_tenant_scope(
        snapshot.scope.chat.tenant.clone(),
        channel_support::session::resolve_or_create_sender_session_id(
            &ChannelSessionHost,
            snapshot,
            msg,
            route,
        ),
    )
    .await
}

#[cfg(any(test, target_arch = "wasm32"))]
pub(crate) use channel_support::session::{ChannelSessionOwnership, ownership_scope_key};

#[cfg(any(test, target_arch = "wasm32"))]
pub(crate) use channel_support::session::channel_session_ownership;

#[cfg(any(test, target_arch = "wasm32"))]
pub(crate) use channel_support::session::save_channel_session_route;

pub(crate) async fn owned_channel_sessions(
    snapshot: &ChannelMessageSnapshot,
) -> Result<Vec<crate::session::session::Info>> {
    channel_support::session::owned_channel_sessions(&ChannelSessionHost, snapshot).await
}

pub(crate) async fn create_channel_session(
    snapshot: &ChannelMessageSnapshot,
    route: Option<ChannelRouteSelection>,
) -> Result<String> {
    channel_support::session::create_channel_session(&ChannelSessionHost, snapshot, route).await
}

pub(crate) async fn run_session_processor_for_channel(
    req: crate::app::agent::session::processor::Request,
    delta_tx: Option<tokio::sync::mpsc::Sender<String>>,
) -> anyhow::Result<String> {
    Ok(collect_channel_response(req, delta_tx).await?.text)
}

pub(crate) use channel_support::session_events::ChannelProcessorResponse;

pub(crate) async fn collect_channel_response(
    mut req: crate::session::processor::Request,
    delta_tx: Option<tokio::sync::mpsc::Sender<String>>,
) -> Result<ChannelProcessorResponse> {
    let user_id = if req.persist_app_session_artifacts && req.assistant_message_id.is_none() {
        let user_id = crate::id::ascending(crate::id::Prefix::Message, None)?;
        req.assistant_message_id = Some(crate::id::ascending(crate::id::Prefix::Message, None)?);
        Some(user_id)
    } else {
        None
    };
    let response = ChannelProcessorResponse {
        user_id,
        assistant_id: req.assistant_message_id.clone(),
        ..Default::default()
    };
    if req.persist_app_session_artifacts && req.app_session_scope.is_none() {
        req.app_session_scope =
            crate::app::agent::session::processor::app_session_scope_from_root_async(
                req.root.as_deref(),
            )
            .await;
    }

    let (event_tx, event_rx) = tokio::sync::mpsc::unbounded_channel::<session_port::PromptEvent>();

    let tenant = crate::session::ui_store::current_tenant_scope();
    let instance_context = if let Some(directory) = req.root.as_deref() {
        let (project, worktree) =
            crate::project::from_directory(&tenant, Path::new(directory)).await?;
        if let Some(scope) = &req.app_session_scope {
            anyhow::ensure!(scope == &project.id, "channel processor project scope mismatch");
        }
        Some(crate::project::instance::Context { directory: directory.into(), worktree, project })
    } else {
        None
    };
    let run_processor = move || {
        block_on_future(crate::session::ui_store::with_tenant_scope(tenant, async move {
            let run = async move {
                crate::app::agent::session::processor::run(
                    req,
                    move |ev| match channel_prompt_event(ev) {
                        Some(ev) => event_tx.send(ev).is_ok(),
                        None => !event_tx.is_closed(),
                    },
                );
            };
            if let Some(context) = instance_context {
                crate::project::instance::provide_context(context, run).await;
            } else {
                run.await;
            }
        }));
    };
    #[cfg(not(target_arch = "wasm32"))]
    let run_processor = {
        use crate::provider::connections::chatgpt;
        let local = chatgpt::local();
        move || chatgpt::with_local_sync(local, run_processor)
    };
    #[cfg(test)]
    let run_processor = crate::global_database::inherit_test_database_context(run_processor);
    let processor_task = tokio::task::spawn_blocking(run_processor);

    channel_support::session_events::collect_channel_events(
        event_rx,
        response,
        delta_tx,
        processor_task,
        crate::session::runtime::is_successful_finish_reason,
    )
    .await
}

#[cfg(any(test, target_arch = "wasm32"))]
pub(crate) use channel_support::session_events::to_session_history;

#[cfg(test)]
#[path = "session_tests.rs"]
pub(crate) mod session_tests;

struct ChannelSessionHost;
impl channel_support::session::ChannelSessions for ChannelSessionHost {
    fn get<'a>(
        &'a self,
        id: &'a str,
    ) -> std::pin::Pin<
        Box<
            dyn std::future::Future<
                    Output = Result<crate::session::session::Info, crate::session::session::Error>,
                > + Send
                + 'a,
        >,
    > {
        Box::pin(crate::session::session::get_any(id))
    }
    #[cfg(not(target_arch = "wasm32"))]
    fn reserve<'a>(
        &'a self,
        snapshot: &'a ChannelMessageSnapshot,
    ) -> std::pin::Pin<
        Box<dyn std::future::Future<Output = Result<crate::session::session::Info>> + Send + 'a>,
    > {
        Box::pin(async move {
            let directory = snapshot.directory.to_string_lossy().to_string();
            let context = crate::project::instance::Context {
                directory: directory.clone(),
                worktree: snapshot.project.worktree.clone(),
                project: snapshot.project.clone(),
            };
            crate::project::instance::provide_context(
                context,
                crate::session::session::reserve_next(crate::session::session::CreateInput {
                    parent_id: None,
                    title: None,
                    directory,
                    permission: None,
                }),
            )
            .await
            .map_err(Into::into)
        })
    }
    #[cfg(not(target_arch = "wasm32"))]
    fn discard<'a>(
        &'a self,
        snapshot: &'a ChannelMessageSnapshot,
        info: crate::session::session::Info,
    ) -> std::pin::Pin<Box<dyn std::future::Future<Output = Result<()>> + Send + 'a>> {
        Box::pin(async move {
            let tenant = snapshot.scope.chat.tenant.clone();
            let project = info.project_id;
            let id = info.id;
            crate::global_database::run_isolated(move || {
                crate::session::ui_store::discard_pending_session(&tenant, &project, &id)
            })
            .await??;
            Ok(())
        })
    }
}

use channel_runtime::session_events::channel_prompt_event;

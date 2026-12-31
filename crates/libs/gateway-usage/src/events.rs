use std::{
    collections::BTreeMap,
    convert::Infallible,
    path::PathBuf,
    sync::Arc,
    time::{Duration, Instant},
};

use agent_usage::events as bridge;
use axum::{
    Extension, Router,
    http::{HeaderMap, StatusCode},
    response::{
        IntoResponse,
        sse::{Event, KeepAlive, Sse},
    },
    routing::get,
};
use futures_util::StreamExt;
use serde_json::Value;
use vw_api_transport::{ProjectScope, TenantScope};

const FALLBACK_POLL_INTERVAL: Duration = Duration::from_secs(30);
const AUTHORIZE_CACHE_TTL: Duration = Duration::from_secs(5);

pub(super) fn router(host: crate::Host) -> Router {
    Router::new()
        .route("/usage/events", get(subscribe))
        .route_layer(axum::middleware::from_fn(crate::without_query))
        .layer(Extension(host))
}

struct EventAuth {
    host_context: crate::Host,
    policy: Option<PathBuf>,
    headers: HeaderMap,
    scope: ProjectScope,
    host: String,
}

impl EventAuth {
    fn authorize(&self) -> Result<String, StatusCode> {
        (self.host_context.authorize_events)(
            self.policy.as_deref(),
            &self.headers,
            &self.scope,
            &self.host,
        )
    }
}

struct StreamState {
    cache_rx: tokio::sync::broadcast::Receiver<bridge::CacheChange>,
    rev_rx: tokio::sync::watch::Receiver<u64>,
    fallback: tokio::time::Interval,
    previous: Option<BTreeMap<String, u64>>,
    initial: bool,
    last_authorized: Instant,
    auth: Arc<EventAuth>,
    principal: String,
}

pub(crate) async fn revision_event_stream(
    host_context: crate::Host,
    scope: ProjectScope,
    host: String,
    policy: Option<PathBuf>,
    headers: HeaderMap,
    fallback_interval: Duration,
) -> Result<impl futures_util::Stream<Item = Value> + Send + 'static, StatusCode> {
    let auth = Arc::new(EventAuth { host_context, policy, headers, scope, host });
    let auth_check = Arc::clone(&auth);
    let principal = tokio::task::spawn_blocking(move || auth_check.authorize())
        .await
        .map_err(|_| StatusCode::SERVICE_UNAVAILABLE)??;

    // Subscribe to both event channels before reading the initial snapshot so no commit is missed.
    let cache_rx = bridge::cache_channel().subscribe();
    let mut rev_rx = bridge::revision_channel().subscribe();
    let _ = rev_rx.borrow_and_update();
    let mut fallback = tokio::time::interval(fallback_interval);
    fallback.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
    fallback.tick().await;

    let state = StreamState {
        cache_rx,
        rev_rx,
        fallback,
        previous: None,
        initial: true,
        last_authorized: Instant::now(),
        auth,
        principal,
    };

    Ok(futures_util::stream::unfold(state, |mut state| async move {
        loop {
            let mut caches = BTreeMap::new();
            let mut recover = state.initial;
            let mut force_authorize = false;
            if !state.initial {
                tokio::select! {
                    rev = state.rev_rx.changed() => {
                        if rev.is_err() {
                            return None;
                        }
                    }
                    cache = state.cache_rx.recv() => {
                        match cache {
                            Ok(change)
                                if change.scope == state.auth.scope
                                    && change.host == state.auth.host
                                    && change.principal == state.principal =>
                            {
                                caches.insert((change.app, change.provider), change.revision);
                            }
                            Ok(_) => continue,
                            Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => {
                                recover = true;
                            }
                            Err(tokio::sync::broadcast::error::RecvError::Closed) => {
                                return None;
                            }
                        }
                    }
                    _ = state.fallback.tick() => {
                        force_authorize = true;
                    }
                }
            }

            // Mark seen before reading SQLite so concurrent commits trigger the next iteration.
            let _ = state.rev_rx.borrow_and_update();
            loop {
                match state.cache_rx.try_recv() {
                    Ok(change)
                        if change.scope == state.auth.scope
                            && change.host == state.auth.host
                            && change.principal == state.principal =>
                    {
                        caches.insert((change.app, change.provider), change.revision);
                    }
                    Ok(_) => {}
                    Err(tokio::sync::broadcast::error::TryRecvError::Lagged(_)) => {
                        recover = true;
                    }
                    Err(_) => break,
                }
            }

            let should_authorize = !state.initial
                && (force_authorize || state.last_authorized.elapsed() >= AUTHORIZE_CACHE_TTL);
            let auth = Arc::clone(&state.auth);
            let expected_principal = state.principal.clone();
            let current = match tokio::task::spawn_blocking(move || {
                if should_authorize
                    && auth.authorize().ok().as_deref() != Some(expected_principal.as_str())
                {
                    return Ok(None);
                }
                let database = (auth.host_context.database)()?;
                let revisions = bridge::revisions(&database, &auth.scope, &auth.host)?;
                Ok::<_, anyhow::Error>(Some(revisions))
            })
            .await
            {
                Ok(Ok(Some(value))) => value,
                _ => return None,
            };
            if should_authorize {
                state.last_authorized = Instant::now();
            }

            if !recover && state.previous.as_ref() == Some(&current) && caches.is_empty() {
                continue;
            }
            let payload = serde_json::json!({
                "type": "usage-revision",
                "tenant": state.auth.scope.tenant_scope(),
                "statistics_revisions": current,
                "cache_updates": caches
                    .into_iter()
                    .map(|((app, provider), revision)| {
                        serde_json::json!({
                            "app": app,
                            "provider_id": provider,
                            "revision": revision,
                        })
                    })
                    .collect::<Vec<_>>(),
                "recover": recover,
            });
            state.previous = Some(current);
            state.initial = false;
            return Some((payload, state));
        }
    }))
}

async fn subscribe(
    Extension(host_context): Extension<crate::Host>,
    Extension(tenant): Extension<TenantScope>,
    headers: HeaderMap,
) -> Result<axum::response::Response, StatusCode> {
    let scope = agent_usage::context::local_scope(tenant);
    let policy = std::env::var_os("SHIJU_AGENT_APPS_ACCESS_FILE").map(PathBuf::from);
    let host = agent_usage::context::local_host().map_err(|_| StatusCode::SERVICE_UNAVAILABLE)?;
    let stream =
        revision_event_stream(host_context, scope, host, policy, headers, FALLBACK_POLL_INTERVAL)
            .await?
            .map(|payload| Ok::<_, Infallible>(Event::default().data(payload.to_string())));
    Ok(Sse::new(stream).keep_alive(KeepAlive::default()).into_response())
}

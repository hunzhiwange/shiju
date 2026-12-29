use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

use tokio::sync::Semaphore;
use vw_api_transport::id::TenantScope;

use super::*;

fn tenant(company_id: &str) -> TenantScope {
    TenantScope::new("platform-test", company_id).expect("valid tenant")
}

#[tokio::test]
async fn reconnect_replays_after_cursor_without_restarting_producer() {
    let store = ResumableStreamStore::new(8, Duration::from_secs(60));
    let signature = request_signature(b"same request");
    let starts = Arc::new(AtomicUsize::new(0));
    let release = Arc::new(Semaphore::new(0));

    let opened =
        store.open(tenant("company-a"), StreamKind::Chat, "request-1", signature.clone(), 0);
    let mut first = opened.expect("first subscription");
    let producer = first.producer.take().expect("first subscriber starts producer");
    let starts_for_producer = Arc::clone(&starts);
    let release_for_producer = Arc::clone(&release);
    tokio::spawn(async move {
        starts_for_producer.fetch_add(1, Ordering::SeqCst);
        assert!(producer.publish(r#"{"type":"chat.delta","delta":"one"}"#, false));
        release_for_producer.acquire().await.expect("release producer").forget();
        assert!(producer.publish(r#"{"type":"chat.delta","delta":"two"}"#, false));
        assert!(producer.publish(r#"{"type":"chat.done"}"#, true));
    });

    let first_event = first.subscription.next().await.expect("first event");
    assert_eq!(first_event.id, 1);
    assert!(first_event.data.contains("one"));
    drop(first.subscription);

    let mut resumed = store
        .open(tenant("company-a"), StreamKind::Chat, "request-1", signature, first_event.id)
        .expect("resumed subscription");
    assert!(resumed.producer.is_none(), "reconnect must reuse the running producer");
    release.add_permits(1);

    let replayed = resumed.subscription.next().await.expect("event after cursor");
    let terminal = resumed.subscription.next().await.expect("terminal event");
    assert_eq!(replayed.id, 2);
    assert!(replayed.data.contains("two"));
    assert_eq!(terminal.id, 3);
    assert!(terminal.data.contains("chat.done"));
    assert!(resumed.subscription.next().await.is_none(), "terminal ends subscription");
    assert_eq!(starts.load(Ordering::SeqCst), 1, "producer starts exactly once");
}

#[tokio::test]
async fn child_chat_replays_only_the_subscribed_tenant_child_and_turn() {
    let store = ResumableStreamStore::new(8, Duration::from_secs(60));
    let company = tenant("company-a");
    let opened = store
        .open_subagent_chat(company.clone(), "child".into(), 2, "reply".into())
        .expect("register child chat");
    let producer = opened.producer.expect("child chat producer");
    producer.publish(r#"{"type":"chat.started"}"#, false);
    producer.publish(r#"{"type":"chat.delta","delta":"思考"}"#, false);
    producer.publish(r#"{"type":"chat.done"}"#, true);

    assert!(store.subscribe_subagent_chat(&tenant("other"), "child", 2, None, 0).is_none());
    assert!(store.subscribe_subagent_chat(&company, "another-child", 2, None, 0).is_none());
    assert!(store.subscribe_subagent_chat(&company, "child", 1, None, 0).is_none());
    let mut resumed = store
        .subscribe_subagent_chat(&company, "child", 2, Some("reply"), 1)
        .expect("resume after the start event");
    assert_eq!(resumed.next().await.expect("delta").id, 2);
    assert_eq!(resumed.next().await.expect("done").id, 3);
    assert!(resumed.next().await.is_none());
}

#[tokio::test]
async fn scheduler_chat_resumes_only_the_requested_turn_in_its_own_scope() {
    let store = ResumableStreamStore::new(8, Duration::from_secs(60));
    let company = tenant("company-a");
    let first = store
        .open_scheduler_chat(company.clone(), "project".into(), "session".into(), "msg_1".into())
        .expect("first turn");
    first.publish(r#"{"type":"chat.started","message_id":"msg_1"}"#, false);
    first.publish(r#"{"type":"chat.delta","delta":"part"}"#, false);

    assert!(store.subscribe_scheduler_chat(&tenant("other"), "project", "session", None).is_none());
    assert!(store.subscribe_scheduler_chat(&company, "other", "session", None).is_none());
    assert!(store.subscribe_scheduler_chat(&company, "project", "other", None).is_none());
    let mut resumed = store
        .subscribe_scheduler_chat(&company, "project", "session", Some(("msg_1", 1)))
        .expect("resume after the first event");
    assert_eq!(resumed.next().await.expect("delta").id, 2);
    first.publish(r#"{"type":"chat.done"}"#, true);
    assert_eq!(resumed.next().await.expect("done").id, 3);
    assert!(resumed.next().await.is_none());
    assert!(
        store
            .subscribe_scheduler_chat(&company, "project", "session", Some(("msg_1", 3)))
            .is_none()
    );

    let second = store
        .open_scheduler_chat(company.clone(), "project".into(), "session".into(), "msg_2".into())
        .expect("second turn");
    second.publish(r#"{"type":"chat.started","message_id":"msg_2"}"#, false);
    let mut latest = store
        .subscribe_scheduler_chat(&company, "project", "session", Some(("msg_1", 3)))
        .expect("cursor from first turn does not skip second turn events");
    let started = latest.next().await.expect("second turn start");
    assert_eq!(started.id, 1);
    assert!(started.data.contains("msg_2"));
}

#[test]
fn duplicate_request_id_with_different_body_is_rejected() {
    let store = ResumableStreamStore::new(8, Duration::from_secs(60));
    store
        .open(
            tenant("company-a"),
            StreamKind::TaskPlanRun,
            "request-1",
            request_signature(b"first body"),
            0,
        )
        .expect("first request");

    let error = store
        .open(
            tenant("company-a"),
            StreamKind::TaskPlanRun,
            "request-1",
            request_signature(b"different body"),
            0,
        )
        .expect_err("same id with another body must conflict");

    assert_eq!(error, StreamOpenError::RequestConflict);
}

#[test]
fn request_ids_are_isolated_by_tenant_and_stream_kind() {
    let store = ResumableStreamStore::new(8, Duration::from_secs(60));
    let signature = request_signature(b"same request");

    let chat_a = store
        .open(tenant("company-a"), StreamKind::Chat, "shared", signature.clone(), 0)
        .expect("tenant a chat");
    let chat_b = store
        .open(tenant("company-b"), StreamKind::Chat, "shared", signature.clone(), 0)
        .expect("tenant b chat");
    let plan_a = store
        .open(tenant("company-a"), StreamKind::TaskPlanRun, "shared", signature, 0)
        .expect("tenant a plan");

    assert!(chat_a.producer.is_some());
    assert!(chat_b.producer.is_some());
    assert!(plan_a.producer.is_some());
}

#[test]
fn registered_stream_cancellation_is_tenant_and_kind_scoped() {
    let store = ResumableStreamStore::new(8, Duration::from_secs(60));
    let signature = request_signature(b"same request");
    let cancellations = Arc::new(AtomicUsize::new(0));
    let producer = store
        .open(tenant("company-a"), StreamKind::Chat, "shared", signature, 0)
        .expect("chat stream")
        .producer
        .expect("chat producer");
    let cancellations_for_callback = Arc::clone(&cancellations);
    producer.install_cancellation(move || {
        cancellations_for_callback.fetch_add(1, Ordering::SeqCst);
    });

    assert!(!store.cancel(tenant("company-b"), StreamKind::Chat, "shared"));
    assert!(!store.cancel(tenant("company-a"), StreamKind::TaskPlanRun, "shared"));
    assert!(store.cancel(tenant("company-a"), StreamKind::Chat, "shared"));
    assert!(store.cancel(tenant("company-a"), StreamKind::Chat, "shared"));
    assert_eq!(cancellations.load(Ordering::SeqCst), 1, "cancellation remains idempotent");
}

#[test]
fn capacity_evicts_oldest_terminal_run_but_never_active_run() {
    let store = ResumableStreamStore::new(1, Duration::from_secs(60));
    let signature = request_signature(b"same request");

    let active = store
        .open(tenant("company-a"), StreamKind::Chat, "active", signature.clone(), 0)
        .expect("active run");
    let terminal_a = store
        .open(tenant("company-a"), StreamKind::Chat, "terminal-a", signature.clone(), 0)
        .expect("first terminal run")
        .producer
        .expect("first producer");
    assert!(terminal_a.publish(r#"{"type":"chat.done"}"#, true));
    let terminal_b = store
        .open(tenant("company-a"), StreamKind::Chat, "terminal-b", signature.clone(), 0)
        .expect("second terminal run")
        .producer
        .expect("second producer");
    assert!(terminal_b.publish(r#"{"type":"chat.done"}"#, true));

    let reopened_active = store
        .open(tenant("company-a"), StreamKind::Chat, "active", signature.clone(), 0)
        .expect("active run remains registered");
    let reopened_old_terminal = store
        .open(tenant("company-a"), StreamKind::Chat, "terminal-a", signature, 0)
        .expect("evicted terminal run can start again");

    assert!(active.producer.is_some());
    assert!(reopened_active.producer.is_none(), "active run must not be evicted");
    assert!(reopened_old_terminal.producer.is_some(), "oldest terminal run is evicted");
}

#[test]
fn expired_terminal_run_can_start_again() {
    let store = ResumableStreamStore::new(8, Duration::ZERO);
    let signature = request_signature(b"same request");
    let first = store
        .open(tenant("company-a"), StreamKind::Chat, "expired", signature.clone(), 0)
        .expect("first run")
        .producer
        .expect("first producer");
    assert!(first.publish(r#"{"type":"chat.done"}"#, true));

    let reopened = store
        .open(tenant("company-a"), StreamKind::Chat, "expired", signature, 0)
        .expect("expired run can reopen");

    assert!(reopened.producer.is_some());
}

#[test]
fn shell_session_completed_chat_retains_idempotent_stop_hook() {
    let store = ResumableStreamStore::new(8, Duration::from_secs(60));
    let producer = store
        .open(
            tenant("company-a"),
            StreamKind::Chat,
            "background",
            request_signature(b"background"),
            0,
        )
        .unwrap()
        .producer
        .unwrap();
    let cancellations = Arc::new(AtomicUsize::new(0));
    let observed = cancellations.clone();
    producer.install_cancellation(move || {
        observed.fetch_add(1, Ordering::SeqCst);
    });
    assert!(producer.publish("done", true));
    assert_eq!(
        cancellations.load(Ordering::SeqCst),
        0,
        "normal completion preserves background commands"
    );
    assert!(!store.cancel(tenant("company-b"), StreamKind::Chat, "background"));
    assert!(store.cancel(tenant("company-a"), StreamKind::Chat, "background"));
    assert!(store.cancel(tenant("company-a"), StreamKind::Chat, "background"));
    assert_eq!(cancellations.load(Ordering::SeqCst), 1);
}

#[tokio::test]
async fn recovery_event_resume_keeps_request_and_terminal_error() {
    let store = ResumableStreamStore::new(8, Duration::from_secs(60));
    let signature = request_signature(b"recovery request");
    let mut first = store
        .open(tenant("company-a"), StreamKind::Chat, "recovery-request", signature.clone(), 0)
        .unwrap();
    let producer = first.producer.take().unwrap();
    let waiting = r#"{"type":"chat.model_recovery","phase":"waiting","attempt":1,"max_attempts":2,"wait_ms":500,"reason":"temporary","next_action":"retry","session_id":"session-recovery"}"#;
    assert!(producer.publish(waiting, false));
    let delivered = first.subscription.next().await.unwrap();
    assert_eq!(delivered.data, waiting);
    drop(first.subscription);
    let mut resumed = store
        .open(
            tenant("company-a"),
            StreamKind::Chat,
            "recovery-request",
            signature.clone(),
            delivered.id,
        )
        .unwrap();
    assert!(resumed.producer.is_none());
    let stopped = waiting.replace("waiting", "stopped");
    assert!(producer.publish(&stopped, false));
    assert!(producer.publish(r#"{"type":"chat.error","error":"exhausted"}"#, true));
    let status = resumed.subscription.next().await.unwrap();
    let terminal = resumed.subscription.next().await.unwrap();
    assert_eq!(status.id, 2);
    assert_eq!(status.data, stopped);
    assert_eq!(terminal.id, 3);
    assert!(terminal.data.contains("exhausted"));
    assert!(resumed.subscription.next().await.is_none());
    let mut repeated = store
        .open(tenant("company-a"), StreamKind::Chat, "recovery-request", signature, terminal.id)
        .unwrap();
    assert!(repeated.producer.is_none());
    assert!(repeated.subscription.next().await.is_none());
}

fn collaboration_scope(company: &str, project: &str, principal: &str) -> CollaborationScope {
    CollaborationScope::new(ProjectScope::new(tenant(company), project.into()).unwrap(), principal)
        .unwrap()
}

fn collaboration_request() -> CollaborationRequest {
    CollaborationRequest {
        parent_session_id: None,
        body: serde_json::json!({"text":"review then implement","references":["reviewer","coder"]}),
        permissions: serde_json::json!({"write":false}),
        model: serde_json::json!({"provider":"local","model":"primary"}),
    }
}

#[tokio::test]
async fn collab_05_scoped_replay_and_stop_require_the_exact_owner_and_parent() {
    let store = ResumableStreamStore::new(8, Duration::from_secs(60));
    let owner = collaboration_scope("a", "p", "alice");
    let request = collaboration_request();
    let opened = store.open_collaboration(&owner, "shared", &request, None).unwrap();
    let parent = opened.chat_session_id.unwrap();
    let producer = opened.producer.unwrap();
    let calls = Arc::new(AtomicUsize::new(0));
    let count = calls.clone();
    producer.install_cancellation(move || {
        count.fetch_add(1, Ordering::SeqCst);
    });
    producer.publish("private", false);
    for other in [
        collaboration_scope("b", "p", "alice"),
        collaboration_scope("a", "q", "alice"),
        collaboration_scope("a", "p", "bob"),
    ] {
        assert_eq!(
            store.open_collaboration(&other, "shared", &request, Some(0)).unwrap_err(),
            StreamOpenError::ResumeUnavailable
        );
        let separate = store.open_collaboration(&other, "shared", &request, None).unwrap();
        assert!(separate.producer.is_some());
        assert_ne!(separate.chat_session_id.as_ref(), Some(&parent));
        assert!(store.subscribe_collaboration(&other, "shared", &parent, 0).is_err());
        assert!(!store.cancel_collaboration(&other, "shared", &parent));
    }
    assert!(store.subscribe_collaboration(&owner, "shared", "wrong", 0).is_err());
    assert!(!store.cancel_collaboration(&owner, "shared", "wrong"));
    assert!(!store.cancel(tenant("a"), StreamKind::Chat, "shared"));
    let chat = store
        .open_chat(tenant("a"), "shared".into(), "chat".into(), None, Some(parent.clone()))
        .unwrap();
    assert!(chat.producer.is_some());
    assert!(store.cancel(tenant("a"), StreamKind::Chat, "shared"));
    assert_eq!(calls.load(Ordering::SeqCst), 0);
    let mut replay = store.subscribe_collaboration(&owner, "shared", &parent, 0).unwrap();
    assert_eq!(replay.next().await.unwrap().data, "private");
    assert!(store.cancel_collaboration(&owner, "shared", &parent));
    assert_eq!(calls.load(Ordering::SeqCst), 1);
}

#[test]
fn collab_05_signature_binds_order_content_parent_permissions_and_model() {
    let store = ResumableStreamStore::new(8, Duration::from_secs(60));
    let owner = collaboration_scope("a", "p", "alice");
    let request = collaboration_request();
    let opened = store.open_collaboration(&owner, "r", &request, None).unwrap();
    for field in 0..5 {
        let mut changed = collaboration_request();
        match field {
            0 => changed.body["text"] = "changed".into(),
            1 => changed.body["references"] = serde_json::json!(["coder", "reviewer"]),
            2 => changed.parent_session_id = opened.chat_session_id.clone(),
            3 => changed.permissions["write"] = true.into(),
            _ => changed.model["provider"] = "other".into(),
        }
        assert_eq!(
            store.open_collaboration(&owner, "r", &changed, None).unwrap_err(),
            StreamOpenError::RequestConflict
        );
    }
}

#[tokio::test]
async fn collab_05_concurrent_open_and_reconnect_share_one_producer() {
    let store = ResumableStreamStore::new(8, Duration::from_secs(60));
    let owner = collaboration_scope("a", "p", "alice");
    let request = collaboration_request();
    let barrier = std::sync::Barrier::new(4);
    let mut streams = std::thread::scope(|threads| {
        let handles: Vec<_> = (0..4)
            .map(|_| {
                threads.spawn(|| {
                    barrier.wait();
                    store.open_collaboration(&owner, "r", &request, None).unwrap()
                })
            })
            .collect();
        handles.into_iter().map(|h| h.join().unwrap()).collect::<Vec<_>>()
    });
    let parent = streams[0].chat_session_id.clone().unwrap();
    assert!(streams.iter().all(|s| s.chat_session_id.as_ref() == Some(&parent)));
    assert_eq!(streams.iter().filter(|s| s.producer.is_some()).count(), 1);
    let producer = streams.iter_mut().find_map(|s| s.producer.take()).unwrap();
    producer.publish("started", false);
    assert_eq!(streams[0].subscription.next().await.unwrap().id, 1);
    drop(streams);
    producer.publish("progress", false);
    producer.publish("done", true);
    let mut resumed = store.open_collaboration(&owner, "r", &request, Some(1)).unwrap();
    assert!(resumed.producer.is_none());
    assert_eq!(resumed.chat_session_id, Some(parent));
    for (id, data) in [(2, "progress"), (3, "done")] {
        let event = resumed.subscription.next().await.unwrap();
        assert_eq!((event.id, event.data.as_str()), (id, data));
    }
    assert!(resumed.subscription.next().await.is_none());
}

#[test]
fn collab_05_expired_resume_requires_snapshot_even_at_zero() {
    let store = ResumableStreamStore::new(8, Duration::ZERO);
    let owner = collaboration_scope("a", "p", "alice");
    let mut request = collaboration_request();
    request.parent_session_id = Some("existing".into());
    let opened = store.open_collaboration(&owner, "r", &request, None).unwrap();
    assert_eq!(opened.chat_session_id.as_deref(), Some("existing"));
    opened.producer.unwrap().publish("done", true);
    for cursor in [0, 1] {
        assert_eq!(
            store.open_collaboration(&owner, "r", &request, Some(cursor)).unwrap_err(),
            StreamOpenError::ResumeUnavailable
        );
    }
    assert!(store.subscribe_collaboration(&owner, "r", "existing", 0).is_err());
    assert!(!store.cancel_collaboration(&owner, "r", "existing"));
    assert!(lock_or_recover(&store.state).runs.is_empty());
}

#[test]
fn collab_05_stop_before_or_during_hook_install_invokes_once() {
    for early in [true, false] {
        let store = ResumableStreamStore::new(8, Duration::from_secs(60));
        let owner = collaboration_scope("a", "p", "alice");
        let opened = store.open_collaboration(&owner, "r", &collaboration_request(), None).unwrap();
        let producer = opened.producer.unwrap();
        let parent = opened.chat_session_id.unwrap();
        let stop = || assert!(store.cancel_collaboration(&owner, "r", &parent));
        let calls = Arc::new(AtomicUsize::new(0));
        let install = || {
            let count = calls.clone();
            producer.install_cancellation(move || {
                count.fetch_add(1, Ordering::SeqCst);
            });
        };
        if early {
            stop();
        }
        std::thread::scope(|threads| {
            threads.spawn(&stop);
            threads.spawn(&install);
        });
        stop();
        install();
        assert_eq!(calls.load(Ordering::SeqCst), 1);
    }
}

#[tokio::test]
async fn collab_05_dropped_producer_preserves_parent_and_terminal_error() {
    let store = ResumableStreamStore::new(8, Duration::from_secs(60));
    let owner = collaboration_scope("a", "p", "alice");
    let request = collaboration_request();
    let opened = store.open_collaboration(&owner, "r", &request, None).unwrap();
    drop(opened.producer);
    let mut retry = store.open_collaboration(&owner, "r", &request, None).unwrap();
    assert_eq!(retry.chat_session_id, opened.chat_session_id);
    assert!(retry.producer.is_none());
    let event = retry.subscription.next().await.unwrap();
    assert_eq!(event.id, 1);
    assert!(event.data.contains("chat.error"));
    assert!(retry.subscription.next().await.is_none());
}

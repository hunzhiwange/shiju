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
fn pending_stop_matches_original_parent_and_cannot_bypass_versioned_stop() {
    let owner = collaboration_scope("a", "p", "alice");
    for parent in [None, Some("existing")] {
        let store = ResumableStreamStore::new(8, Duration::from_secs(60));
        let mut request = collaboration_request();
        request.parent_session_id = parent.map(str::to_owned);
        let opened = store.open_collaboration(&owner, "r", &request, None).unwrap();
        let producer = opened.producer.unwrap();
        for other in [
            collaboration_scope("a", "p", "bob"),
            collaboration_scope("a", "q", "alice"),
            collaboration_scope("b", "p", "alice"),
        ] {
            assert!(!store.cancel_pending_collaboration(&other, "r", parent));
        }
        let wrong = if parent.is_some() { None } else { opened.chat_session_id.as_deref() };
        assert!(!store.cancel_pending_collaboration(&owner, "r", wrong));
        assert_eq!(opened.subscription.pending_cancellation(), Some(false));
        assert!(store.cancel_pending_collaboration(&owner, "r", parent));
        assert_eq!(opened.subscription.pending_cancellation(), Some(true));

        let accepted = store.open_collaboration(&owner, "next", &request, None).unwrap();
        let active = accepted.producer.unwrap();
        assert!(active.publish("accepted", false));
        assert!(!store.cancel_pending_collaboration(&owner, "next", parent));
        assert_eq!(accepted.subscription.pending_cancellation(), Some(false));
        drop(producer);
    }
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

#[tokio::test]
async fn large_stream_multi_subscriber_o1_delivery() {
    const TOTAL_EVENTS: u64 = 20_000;
    let store = ResumableStreamStore::new(8, Duration::from_secs(60));
    let signature = request_signature(b"large-stream");
    let mut opened = store
        .open(tenant("company-a"), StreamKind::Chat, "large-req", signature.clone(), 0)
        .expect("open large stream");
    let producer = opened.producer.take().expect("producer");
    let mut live_shared = store
        .open(tenant("company-a"), StreamKind::Chat, "large-req", signature.clone(), 0)
        .expect("second live subscriber")
        .subscription;

    let publisher = tokio::spawn(async move {
        for id in 1..=TOTAL_EVENTS {
            let payload = format!(r#"{{"type":"chat.delta","seq":{id}}}"#);
            assert!(producer.publish(payload, id == TOTAL_EVENTS));
        }
    });

    let consumer_owned = tokio::spawn(async move {
        let mut count = 0_u64;
        while let Some(event) = opened.subscription.next().await {
            count += 1;
            assert_eq!(event.id, count);
            if count == 1 || count == TOTAL_EVENTS {
                assert_eq!(event.data, format!(r#"{{"type":"chat.delta","seq":{count}}}"#));
            }
        }
        count
    });

    let consumer_shared = tokio::spawn(async move {
        let mut count = 0_u64;
        let mut last_event = None;
        while let Some(event) = live_shared.next_shared().await {
            count += 1;
            assert_eq!(event.id, count);
            if count == TOTAL_EVENTS {
                last_event = Some(event);
            }
        }
        (count, last_event)
    });

    publisher.await.expect("publisher joined");
    let owned_count = consumer_owned.await.expect("owned consumer joined");
    let (shared_count, last_shared) = consumer_shared.await.expect("shared consumer joined");
    assert_eq!(owned_count, TOTAL_EVENTS);
    assert_eq!(shared_count, TOTAL_EVENTS);

    let mut mid_resume = store
        .open(tenant("company-a"), StreamKind::Chat, "large-req", signature, 10_000)
        .expect("resume mid stream")
        .subscription;
    let mut expected = 10_001_u64;
    let mut resumed_last = None;
    while let Some(event) = mid_resume.next_shared().await {
        assert_eq!(event.id, expected);
        if expected == TOTAL_EVENTS {
            resumed_last = Some(event);
        }
        expected += 1;
    }
    assert_eq!(expected, TOTAL_EVENTS + 1);
    assert!(Arc::ptr_eq(
        &last_shared.expect("last live shared event").data,
        &resumed_last.expect("last resumed shared event").data,
    ));
}

#[tokio::test]
async fn byte_budget_eviction_advances_base_id_and_rejects_stale_cursor() {
    let store = ResumableStreamStore::with_max_buffered_bytes(8, Duration::from_secs(60), 256);
    let signature = request_signature(b"bounded-chat");
    let opened = store
        .open_chat(tenant("company-a"), "bounded-1".into(), signature.clone(), None, None)
        .expect("open bounded chat");
    let producer = opened.producer.expect("producer");

    for seq in 1..=20_u64 {
        let payload = format!("event-{seq:04}-payload-0123456789012");
        assert_eq!(payload.len(), 32);
        assert!(producer.publish(payload, seq == 20));
    }

    // 256 / 32 = 8 events retained: ids 13..=20 (base_id = 13).
    assert_eq!(
        store
            .open(tenant("company-a"), StreamKind::Chat, "bounded-1", signature.clone(), 1)
            .unwrap_err(),
        StreamOpenError::ResumeUnavailable
    );
    assert_eq!(
        store
            .open_chat(tenant("company-a"), "bounded-1".into(), signature.clone(), Some(0), None)
            .unwrap_err(),
        StreamOpenError::ResumeUnavailable
    );
    assert_eq!(
        store
            .open_chat(tenant("company-a"), "bounded-1".into(), signature.clone(), Some(11), None)
            .unwrap_err(),
        StreamOpenError::ResumeUnavailable
    );

    let mut boundary = store
        .open_chat(tenant("company-a"), "bounded-1".into(), signature.clone(), Some(12), None)
        .expect("cursor at base_id - 1 resumes cleanly")
        .subscription;
    let mut seen = Vec::new();
    while let Some(event) = boundary.next_shared().await {
        seen.push(event.id);
    }
    assert_eq!(seen, (13..=20).collect::<Vec<_>>());

    let mut tail = store
        .open_chat(tenant("company-a"), "bounded-1".into(), signature.clone(), Some(18), None)
        .expect("latest cursor resumes cleanly")
        .subscription;
    assert_eq!(tail.next().await.expect("event 19").id, 19);
    assert_eq!(tail.next().await.expect("event 20").id, 20);
    assert!(tail.next().await.is_none());

    let mut done = store
        .open_chat(tenant("company-a"), "bounded-1".into(), signature, Some(20), None)
        .expect("cursor at terminal id succeeds")
        .subscription;
    assert!(done.next().await.is_none());

    // Collaboration runs preserve cursor=0 pending_cancellation inspection after eviction,
    // while rejecting stale positive cursors and replay-only zero cursors.
    let owner = collaboration_scope("a", "p", "alice");
    let request = collaboration_request();
    let collab = store.open_collaboration(&owner, "bounded-collab", &request, None).unwrap();
    let parent = collab.chat_session_id.unwrap();
    let collab_producer = collab.producer.unwrap();
    for seq in 1..=15_u64 {
        assert!(collab_producer.publish(format!("event-{seq:04}-payload-01234567890"), false));
    }
    assert_eq!(
        store.open_collaboration(&owner, "bounded-collab", &request, Some(0)).unwrap_err(),
        StreamOpenError::ResumeUnavailable
    );
    assert_eq!(
        store.subscribe_collaboration(&owner, "bounded-collab", &parent, 5).unwrap_err(),
        StreamOpenError::ResumeUnavailable
    );
    let inspect = store.subscribe_collaboration(&owner, "bounded-collab", &parent, 0).unwrap();
    assert_eq!(inspect.pending_cancellation(), Some(false));

    // A single event exceeding max_buffered_bytes remains readable as the newest event.
    let oversized = "x".repeat(512);
    assert!(collab_producer.publish(oversized.clone(), true));
    let mut latest = store.subscribe_collaboration(&owner, "bounded-collab", &parent, 15).unwrap();
    let event = latest.next_shared().await.expect("oversized event preserved");
    assert_eq!(event.id, 16);
    assert_eq!(event.data(), oversized);
    assert!(latest.next_shared().await.is_none());
}

use super::*;

fn artifact(turn_id: &str, step_index: u32) -> LlmRawArtifact {
    let raw = serde_json::json!({
        "session_id": "session-a",
        "step_index": step_index,
        "model": "provider/model",
        "system": ["system"],
        "messages": [{"role": "user", "content": "hello"}],
        "message_sources": [null],
        "request": {"config": {"model": "provider/model"}, "tools": []},
        "output": {"text": "answer"}
    });
    LlmRawArtifact::from_full_raw_rounds(turn_id, &[raw]).expect("valid raw artifact")
}

#[test]
fn failed_commit_retains_pending_raw() {
    let tenant = TenantScope::default();
    let mut registry = PendingRawCommitRegistry::default();
    registry.register(&tenant, Some("project-a"), artifact("turn-a", 0)).expect("register raw");

    let first = registry
        .claim(&tenant, Some("project-a"), "session-a", &[("turn-a".to_string(), 0)])
        .expect("claim raw");
    assert_eq!(first.raw_artifacts().len(), 1);

    let retry = registry
        .claim(&tenant, Some("project-a"), "session-a", &[("turn-a".to_string(), 0)])
        .expect("failed commit must remain claimable");
    assert_eq!(retry.raw_artifacts().len(), 1);
}

#[test]
fn successful_commit_acknowledges_only_claimed_version() {
    let tenant = TenantScope::default();
    let mut registry = PendingRawCommitRegistry::default();
    registry
        .register(&tenant, Some("project-a"), artifact("turn-a", 0))
        .expect("register first raw");
    let first = registry
        .claim(&tenant, Some("project-a"), "session-a", &[("turn-a".to_string(), 0)])
        .expect("claim first raw");
    registry
        .register(&tenant, Some("project-a"), artifact("turn-a", 1))
        .expect("register next raw");

    registry.acknowledge(&first);
    let remaining = registry
        .claim(
            &tenant,
            Some("project-a"),
            "session-a",
            &[("turn-a".to_string(), 0), ("turn-a".to_string(), 1)],
        )
        .expect("claim remaining raw");
    assert_eq!(remaining.raw_artifacts().len(), 1);
    assert_eq!(remaining.expected_steps()[0].step_index(), 1);
}

#[test]
fn multi_round_artifact_shares_single_arc_across_steps_and_deduplicates_claims() {
    let tenant = TenantScope::default();
    let mut registry = PendingRawCommitRegistry::default();
    let round_0 = serde_json::json!({
        "session_id": "session-a",
        "step_index": 0,
        "model": "provider/model",
        "system": ["system"],
        "messages": [{"role": "user", "content": "hello"}],
        "message_sources": [null],
        "request": {"config": {"model": "provider/model"}, "tools": []},
        "output": {"text": "step 0"}
    });
    let round_1 = serde_json::json!({
        "session_id": "session-a",
        "step_index": 1,
        "model": "provider/model",
        "system": ["system"],
        "messages": [
            {"role": "user", "content": "hello"},
            {"role": "assistant", "content": "step 0"}
        ],
        "message_sources": [null, null],
        "request": {"config": {"model": "provider/model"}, "tools": []},
        "output": {"text": "step 1"}
    });
    let multi = LlmRawArtifact::from_full_raw_rounds("turn-multi", &[round_0, round_1])
        .expect("valid multi-round raw artifact");

    registry.register(&tenant, Some("project-a"), multi).expect("register multi-round");
    let key = RawCommitKey {
        tenant: tenant.clone(),
        project_id: "project-a".to_string(),
        session_id: "session-a".to_string(),
        turn_id: "turn-multi".to_string(),
    };
    let rounds = registry.entries.get(&key).expect("turn rounds");
    assert!(Arc::ptr_eq(&rounds[&0].artifact, &rounds[&1].artifact));

    let claims = registry
        .claim(
            &tenant,
            Some("project-a"),
            "session-a",
            &[("turn-multi".to_string(), 0), ("turn-multi".to_string(), 1)],
        )
        .expect("claim both rounds");
    assert_eq!(claims.expected_steps().len(), 2);
    assert_eq!(claims.shared_artifacts().len(), 1);
    assert_eq!(claims.raw_artifacts().len(), 1);
}

#[test]
fn pending_registry_prunes_expired_entries_and_enforces_turn_capacity() {
    let tenant = TenantScope::default();
    let mut registry = PendingRawCommitRegistry::with_limits(Duration::from_secs(60), 2);
    let t0 = Instant::now();

    registry
        .register_at(&tenant, Some("project-a"), artifact("turn-1", 0), t0)
        .expect("register turn-1");
    registry
        .register_at(
            &tenant,
            Some("project-a"),
            artifact("turn-2", 0),
            t0 + Duration::from_secs(10),
        )
        .expect("register turn-2");
    registry
        .register_at(
            &tenant,
            Some("project-a"),
            artifact("turn-3", 0),
            t0 + Duration::from_secs(20),
        )
        .expect("register turn-3 evicts oldest turn-1");

    let evicted = registry
        .claim_at(
            &tenant,
            Some("project-a"),
            "session-a",
            &[("turn-1".to_string(), 0)],
            t0 + Duration::from_secs(20),
        )
        .expect("claim evicted");
    assert!(evicted.is_empty());

    let expired = registry
        .claim_at(
            &tenant,
            Some("project-a"),
            "session-a",
            &[("turn-2".to_string(), 0), ("turn-3".to_string(), 0)],
            t0 + Duration::from_secs(90),
        )
        .expect("claim expired");
    assert!(expired.is_empty());
    assert!(registry.entries.is_empty());
}

#[test]
fn discard_turn_and_pending_turn_guard_clean_up_uncommitted_entries() {
    let tenant = TenantScope::default();
    let turn_id = format!("turn-guard-{}", uuid::Uuid::new_v4());
    register(&tenant, Some("project-guard"), artifact(&turn_id, 0)).expect("register global raw");
    {
        let _guard = PendingTurnGuard::new(
            tenant.clone(),
            Some("project-guard".to_string()),
            "session-a",
            turn_id.clone(),
        );
        let claimed = claim(&tenant, Some("project-guard"), "session-a", &[(turn_id.clone(), 0)])
            .expect("claim before guard drop");
        assert_eq!(claimed.raw_artifacts().len(), 1);
    }

    let after_drop = claim(&tenant, Some("project-guard"), "session-a", &[(turn_id, 0)])
        .expect("claim after guard drop");
    assert!(after_drop.is_empty());
}

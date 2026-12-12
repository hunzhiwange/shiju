use super::*;

#[allow(dead_code)]
mod cases {
    use super::*;

    use config_security::AutonomyConfig;
    use config_security::AutonomyLevel;
    use chrono::{Duration, Utc};
    use std::collections::HashMap;

    fn supervised_config() -> AutonomyConfig {
        AutonomyConfig {
            level: AutonomyLevel::Supervised,
            auto_approve: vec!["file_read".into(), "memory_recall".into()],
            always_ask: vec!["shell".into()],
            ..AutonomyConfig::default()
        }
    }

    fn full_config() -> AutonomyConfig {
        AutonomyConfig { level: AutonomyLevel::Full, ..AutonomyConfig::default() }
    }

    #[test]
    fn auto_approve_tools_skip_prompt() {
        let mgr = ApprovalManager::from_config(&supervised_config());
        assert!(!mgr.needs_approval("file_read"));
        assert!(!mgr.needs_approval("memory_recall"));
    }

    #[test]
    fn always_ask_tools_always_prompt() {
        let mgr = ApprovalManager::from_config(&supervised_config());
        assert!(mgr.needs_approval("shell"));
    }

    #[test]
    fn unknown_tool_needs_approval_in_supervised() {
        let mgr = ApprovalManager::from_config(&supervised_config());
        assert!(mgr.needs_approval("file_write"));
        assert!(mgr.needs_approval("http_request"));
    }

    #[test]
    fn full_autonomy_never_prompts() {
        let mgr = ApprovalManager::from_config(&full_config());
        assert!(!mgr.needs_approval("shell"));
        assert!(!mgr.needs_approval("file_write"));
        assert!(!mgr.needs_approval("anything"));
    }

    #[test]
    fn readonly_never_prompts() {
        let config = AutonomyConfig { level: AutonomyLevel::ReadOnly, ..AutonomyConfig::default() };
        let mgr = ApprovalManager::from_config(&config);
        assert!(!mgr.needs_approval("shell"));
    }

    #[test]
    fn always_response_adds_to_session_allowlist() {
        let mgr = ApprovalManager::from_config(&supervised_config());
        assert!(mgr.needs_approval("file_write"));

        mgr.record_decision(
            "file_write",
            &serde_json::json!({"path": "test.txt"}),
            ApprovalResponse::Always,
            "cli",
        );

        assert!(!mgr.needs_approval("file_write"));
    }

    #[test]
    fn always_ask_overrides_session_allowlist() {
        let mgr = ApprovalManager::from_config(&supervised_config());

        mgr.record_decision(
            "shell",
            &serde_json::json!({"command": "ls"}),
            ApprovalResponse::Always,
            "cli",
        );

        assert!(mgr.needs_approval("shell"));
    }

    #[test]
    fn yes_response_does_not_add_to_allowlist() {
        let mgr = ApprovalManager::from_config(&supervised_config());
        mgr.record_decision("file_write", &serde_json::json!({}), ApprovalResponse::Yes, "cli");
        assert!(mgr.needs_approval("file_write"));
    }

    #[test]
    fn non_cli_session_approval_persists_across_checks() {
        let mgr = ApprovalManager::from_config(&supervised_config());
        assert!(!mgr.is_non_cli_session_granted("shell"));

        mgr.grant_non_cli_session("shell");
        assert!(mgr.is_non_cli_session_granted("shell"));
        assert!(mgr.is_non_cli_session_granted("shell"));
    }

    #[test]
    fn non_cli_session_approval_can_be_revoked() {
        let mgr = ApprovalManager::from_config(&supervised_config());
        mgr.grant_non_cli_session("shell");
        assert!(mgr.is_non_cli_session_granted("shell"));

        assert!(mgr.revoke_non_cli_session("shell"));
        assert!(!mgr.is_non_cli_session_granted("shell"));
        assert!(!mgr.revoke_non_cli_session("shell"));
    }

    #[test]
    fn non_cli_session_allowlist_snapshot_lists_granted_tools() {
        let mgr = ApprovalManager::from_config(&supervised_config());
        mgr.grant_non_cli_session("shell");
        mgr.grant_non_cli_session("file_write");

        let allowlist = mgr.non_cli_session_allowlist();
        assert!(allowlist.contains("shell"));
        assert!(allowlist.contains("file_write"));
    }

    #[test]
    fn non_cli_allow_all_once_tokens_are_counted_and_consumed() {
        let mgr = ApprovalManager::from_config(&supervised_config());
        assert_eq!(mgr.non_cli_allow_all_once_remaining(), 0);
        assert!(!mgr.consume_non_cli_allow_all_once());

        assert_eq!(mgr.grant_non_cli_allow_all_once(), 1);
        assert_eq!(mgr.grant_non_cli_allow_all_once(), 2);
        assert_eq!(mgr.non_cli_allow_all_once_remaining(), 2);

        assert!(mgr.consume_non_cli_allow_all_once());
        assert_eq!(mgr.non_cli_allow_all_once_remaining(), 1);
        assert!(mgr.consume_non_cli_allow_all_once());
        assert_eq!(mgr.non_cli_allow_all_once_remaining(), 0);
        assert!(!mgr.consume_non_cli_allow_all_once());
    }

    #[test]
    fn persistent_runtime_grant_updates_policy_immediately() {
        let mgr = ApprovalManager::from_config(&supervised_config());
        assert!(mgr.needs_approval("shell"));

        mgr.apply_persistent_runtime_grant("shell");
        assert!(!mgr.needs_approval("shell"));
        assert!(mgr.auto_approve_tools().contains("shell"));
        assert!(!mgr.always_ask_tools().contains("shell"));
    }

    #[test]
    fn persistent_runtime_revoke_updates_policy_immediately() {
        let mgr = ApprovalManager::from_config(&supervised_config());
        assert!(!mgr.needs_approval("file_read"));

        assert!(mgr.apply_persistent_runtime_revoke("file_read"));
        assert!(mgr.needs_approval("file_read"));
        assert!(!mgr.apply_persistent_runtime_revoke("file_read"));
    }

    #[test]
    fn create_and_confirm_pending_non_cli_approval_request() {
        let mgr = ApprovalManager::from_config(&supervised_config());
        let req = mgr.create_non_cli_pending_request(
            "shell",
            "alice",
            "telegram",
            "chat-1",
            None,
            serde_json::json!({"command": "pwd"}),
            Some("msg-1".to_string()),
            Some("call-1".to_string()),
        );
        assert_eq!(req.tool_name, "shell");
        assert_eq!(req.arguments, serde_json::json!({"command": "pwd"}));
        assert_eq!(req.message_id.as_deref(), Some("msg-1"));
        assert_eq!(req.call_id.as_deref(), Some("call-1"));
        assert!(req.request_id.starts_with("apr-"));

        let confirmed = mgr
            .confirm_non_cli_pending_request(&req.request_id, "alice", "telegram", "chat-1")
            .expect("request should confirm");
        assert_eq!(confirmed.request_id, req.request_id);
        assert!(
            mgr.confirm_non_cli_pending_request(&req.request_id, "alice", "telegram", "chat-1")
                .is_err()
        );
    }

    #[test]
    fn create_and_reject_pending_non_cli_approval_request() {
        let mgr = ApprovalManager::from_config(&supervised_config());
        let req = mgr.create_non_cli_pending_request(
            "shell",
            "alice",
            "telegram",
            "chat-1",
            None,
            serde_json::json!({"command": "pwd"}),
            None,
            None,
        );

        let rejected = mgr
            .reject_non_cli_pending_request(&req.request_id, "alice", "telegram", "chat-1")
            .expect("request should reject");
        assert_eq!(rejected.request_id, req.request_id);
        assert!(!mgr.has_non_cli_pending_request(&req.request_id));
    }

    #[test]
    fn pending_non_cli_resolution_is_recorded_and_consumed() {
        let mgr = ApprovalManager::from_config(&supervised_config());
        let req = mgr.create_non_cli_pending_request(
            "shell",
            "alice",
            "telegram",
            "chat-1",
            None,
            serde_json::json!({"command": "pwd"}),
            None,
            None,
        );

        mgr.record_non_cli_pending_resolution(&req.request_id, ApprovalResponse::Yes);
        assert_eq!(
            mgr.take_non_cli_pending_resolution(&req.request_id),
            Some(ApprovalResponse::Yes)
        );
        assert_eq!(mgr.take_non_cli_pending_resolution(&req.request_id), None);
    }

    #[test]
    fn pending_non_cli_approval_requires_same_sender_and_channel() {
        let mgr = ApprovalManager::from_config(&supervised_config());
        let req = mgr.create_non_cli_pending_request(
            "shell",
            "alice",
            "telegram",
            "chat-1",
            None,
            serde_json::json!({"command": "pwd"}),
            None,
            None,
        );

        let err = mgr
            .confirm_non_cli_pending_request(&req.request_id, "bob", "telegram", "chat-1")
            .expect_err("mismatched sender should fail");
        assert_eq!(err, PendingApprovalError::RequesterMismatch);

        let pending =
            mgr.list_non_cli_pending_requests(Some("alice"), Some("telegram"), Some("chat-1"));
        assert_eq!(pending.len(), 1);

        let err = mgr
            .confirm_non_cli_pending_request(&req.request_id, "alice", "discord", "chat-1")
            .expect_err("mismatched channel should fail");
        assert_eq!(err, PendingApprovalError::RequesterMismatch);

        let err = mgr
            .confirm_non_cli_pending_request(&req.request_id, "alice", "telegram", "chat-2")
            .expect_err("mismatched reply target should fail");
        assert_eq!(err, PendingApprovalError::RequesterMismatch);
    }

    #[test]
    fn list_pending_non_cli_approvals_filters_scope() {
        let mgr = ApprovalManager::from_config(&supervised_config());
        mgr.create_non_cli_pending_request(
            "shell",
            "alice",
            "telegram",
            "chat-1",
            None,
            serde_json::json!({"command": "pwd"}),
            None,
            None,
        );
        mgr.create_non_cli_pending_request(
            "file_write",
            "bob",
            "telegram",
            "chat-1",
            None,
            serde_json::json!({"filePath": "notes.txt"}),
            None,
            None,
        );
        mgr.create_non_cli_pending_request(
            "browser_open",
            "alice",
            "discord",
            "chat-9",
            None,
            serde_json::json!({"url": "https://example.com"}),
            None,
            None,
        );
        mgr.create_non_cli_pending_request(
            "schedule",
            "alice",
            "telegram",
            "chat-2",
            None,
            serde_json::json!({"cron": "0 * * * *"}),
            None,
            None,
        );

        let alice_telegram =
            mgr.list_non_cli_pending_requests(Some("alice"), Some("telegram"), Some("chat-1"));
        assert_eq!(alice_telegram.len(), 1);
        assert_eq!(alice_telegram[0].tool_name, "shell");

        let telegram_chat1 =
            mgr.list_non_cli_pending_requests(None, Some("telegram"), Some("chat-1"));
        assert_eq!(telegram_chat1.len(), 2);
    }

    #[test]
    fn pending_non_cli_approval_expiry_is_pruned() {
        let mgr = ApprovalManager::from_config(&supervised_config());
        let req = mgr.create_non_cli_pending_request(
            "shell",
            "alice",
            "telegram",
            "chat-1",
            None,
            serde_json::json!({"command": "pwd"}),
            None,
            None,
        );

        {
            let mut pending = mgr.pending_non_cli_requests.lock();
            let row = pending.get_mut(&req.request_id).expect("request row");
            row.expires_at = (Utc::now() - Duration::minutes(1)).to_rfc3339();
        }

        let rows = mgr.list_non_cli_pending_requests(None, None, None);
        assert!(rows.is_empty());
        let err = mgr
            .confirm_non_cli_pending_request(&req.request_id, "alice", "telegram", "chat-1")
            .expect_err("expired request should not confirm");
        assert_eq!(err, PendingApprovalError::NotFound);
    }

    #[test]
    fn pending_non_cli_approval_deduplicates_same_arguments_only() {
        let mgr = ApprovalManager::from_config(&supervised_config());

        let first = mgr.create_non_cli_pending_request(
            "shell",
            "alice",
            "telegram",
            "chat-1",
            Some("need approval".to_string()),
            serde_json::json!({"command": "pwd"}),
            Some("msg-1".to_string()),
            Some("call-1".to_string()),
        );
        let duplicate = mgr.create_non_cli_pending_request(
            "shell",
            "alice",
            "telegram",
            "chat-1",
            Some("need approval".to_string()),
            serde_json::json!({"command": "pwd"}),
            Some("msg-1".to_string()),
            Some("call-1".to_string()),
        );
        let distinct = mgr.create_non_cli_pending_request(
            "shell",
            "alice",
            "telegram",
            "chat-1",
            Some("need approval".to_string()),
            serde_json::json!({"command": "git status"}),
            Some("msg-1".to_string()),
            Some("call-2".to_string()),
        );

        assert_eq!(first.request_id, duplicate.request_id);
        assert_ne!(first.request_id, distinct.request_id);
    }

    #[test]
    fn audit_log_records_decisions() {
        let mgr = ApprovalManager::from_config(&supervised_config());

        mgr.record_decision(
            "shell",
            &serde_json::json!({"command": "rm -rf ./build/"}),
            ApprovalResponse::No,
            "cli",
        );
        mgr.record_decision(
            "file_write",
            &serde_json::json!({"path": "out.txt", "content": "hello"}),
            ApprovalResponse::Yes,
            "cli",
        );

        let log = mgr.audit_log();
        assert_eq!(log.len(), 2);
        assert_eq!(log[0].tool_name, "shell");
        assert_eq!(log[0].decision, ApprovalResponse::No);
        assert_eq!(log[1].tool_name, "file_write");
        assert_eq!(log[1].decision, ApprovalResponse::Yes);
    }

    #[test]
    fn audit_log_contains_timestamp_and_channel() {
        let mgr = ApprovalManager::from_config(&supervised_config());
        mgr.record_decision(
            "shell",
            &serde_json::json!({"command": "ls"}),
            ApprovalResponse::Yes,
            "telegram",
        );

        let log = mgr.audit_log();
        assert_eq!(log.len(), 1);
        assert!(!log[0].timestamp.is_empty());
        assert_eq!(log[0].channel, "telegram");
    }

    #[test]
    fn summarize_args_object() {
        let args = serde_json::json!({"command": "ls -la", "cwd": "/tmp"});
        let summary = summarize_args(&args);
        assert!(summary.contains("command: ls -la"));
        assert!(summary.contains("cwd: /tmp"));
    }

    #[test]
    fn summarize_args_truncates_long_values() {
        let long_val = "x".repeat(200);
        let args = serde_json::json!({ "content": long_val });
        let summary = summarize_args(&args);
        assert!(summary.contains('…'));
        assert!(summary.len() < 200);
    }

    #[test]
    fn summarize_args_unicode_safe_truncation() {
        let long_val = "🦀".repeat(120);
        let args = serde_json::json!({ "content": long_val });
        let summary = summarize_args(&args);
        assert!(summary.contains("content:"));
        assert!(summary.contains('…'));
    }

    #[test]
    fn summarize_args_non_object() {
        let args = serde_json::json!("just a string");
        let summary = summarize_args(&args);
        assert!(summary.contains("just a string"));
    }

    #[test]
    fn approval_response_serde_roundtrip() {
        let json = serde_json::to_string(&ApprovalResponse::Always).unwrap();
        assert_eq!(json, "\"always\"");
        let parsed: ApprovalResponse = serde_json::from_str("\"no\"").unwrap();
        assert_eq!(parsed, ApprovalResponse::No);
    }

    #[test]
    fn approval_request_serde() {
        let req = ApprovalRequest {
            tool_name: "shell".into(),
            arguments: serde_json::json!({"command": "echo hi"}),
        };
        let json = serde_json::to_string(&req).unwrap();
        let parsed: ApprovalRequest = serde_json::from_str(&json).unwrap();
        assert_eq!(parsed.tool_name, "shell");
    }
}

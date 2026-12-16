#[test]
fn skill_catalog_survives_an_unknown_context_window_and_replays_actual_invocation() {
    use serde_json::json;

    let root = tempfile::tempdir().unwrap();
    let source = root.path().join("SKILL.md");
    std::fs::write(&source, "# Review\nREVIEW_INSTRUCTIONS $ARGUMENTS").unwrap();
    let hidden_source = root.path().join("hidden/SKILL.md");
    std::fs::create_dir_all(hidden_source.parent().unwrap()).unwrap();
    std::fs::write(&hidden_source, "HIDDEN_INSTRUCTIONS").unwrap();
    let skills = vec![
        agent_skills::Skill {
            name: "review".into(),
            description: "Review metadata".into(),
            location: Some(source.clone()),
            ..Default::default()
        },
        agent_skills::Skill {
            name: "hidden".into(),
            location: Some(hidden_source),
            disable_model_invocation: true,
            ..Default::default()
        },
    ];
    let mut protocol = super::DesktopSessionProtocol::new(skills, "main", 0);
    let history = vec![json!({"role": "user", "content": "Review this change"})];

    assert!(protocol.skill_state.invoked_records("main").is_empty());
    let compact = protocol.assemble(&history, &[], true).unwrap();
    assert!(compact.messages.iter().any(|message| {
        message["role"] == "developer"
            && message["content"].as_str().unwrap().contains("Review metadata")
    }));
    assert!(!compact.messages.iter().any(|message| {
        message["content"].as_str().unwrap().contains("REVIEW_INSTRUCTIONS")
    }));

    assert!(!compact.messages.iter().any(|message| {
        message["content"].as_str().unwrap().contains("hidden")
    }));
    assert_eq!(protocol.assemble(&history, &[], false).unwrap().messages, history);
    assert_eq!(protocol.assemble_after_compaction(&history, &[], true).unwrap().messages, compact.messages);

    let record = agent_skills::invoked::InvokedSkillRecord::new("review", &source, Some("diff".into())).unwrap();
    protocol.skill_state.register_invoked("main", record);
    let invoked = protocol.assemble(&history, &[], true).unwrap();
    assert!(invoked.messages.iter().any(|message| {
        message["role"] == "user"
            && message["content"].as_str().unwrap().contains("REVIEW_INSTRUCTIONS diff")
    }));
}

#[test]
fn context_preflight_runs_before_next_llm_step_after_real_input_usage() {
    let mut messages = vec![serde_json::json!({"role": "system", "content": "system"})];
    for index in 0..9 {
        let call_id = format!("call-{index}");
        messages.push(serde_json::json!({
            "role": "assistant",
            "tool_calls": [{"id": call_id, "type": "function"}]
        }));
        messages.push(serde_json::json!({
            "role": "tool",
            "tool_call_id": call_id,
            "content": if index == 0 { "old output ".repeat(80) } else { "recent".to_string() }
        }));
    }
    messages.push(serde_json::json!({"role": "user", "content": "latest question"}));

    let result = super::prepare_context_before_llm_step(
        &mut messages,
        &["system".to_string()],
        &[],
        &model_types::ModelLimit {
            context: 500,
            input: Some(500),
            output: 0,
        },
        Some(490),
        false,
    )
    .expect("the next LLM step should report whether internal compaction is required");

    assert!(result.needs_internal_compaction);
    assert!(messages.iter().any(|message| message["role"] == "system"));
    assert!(messages.iter().any(|message| message["role"] == "user"));
    assert_ne!(
        messages
            .iter()
            .find(|message| message["tool_call_id"] == "call-0")
            .and_then(|message| message["content"].as_str()),
        Some(
            "old output old output old output old output old output old output old output old output old output old output old output old output old output old output old output old output old output old output old output old output old output old output old output old output old output old output old output old output old output old output old output old output old output old output old output old output old output old output old output old output old output old output old output old output old output old output old output old output old output old output old output old output old output old output old output old output old output old output old output old output old output old output old output old output old output old output old output old output old output old output "
        )
    );
}

#[test]
fn codex_skills_defaults_strict_policy_sends_only_visible_metadata() {
    let workspace = tempfile::tempdir().expect("skill workspace");
    let default_path = workspace.path().join("default/SKILL.md");
    let user_path = workspace.path().join("user/SKILL.md");
    std::fs::create_dir_all(default_path.parent().expect("default parent")).expect("default dir");
    std::fs::create_dir_all(user_path.parent().expect("user parent")).expect("user dir");
    std::fs::write(&default_path, "# Default\nDEFAULT_SKILL_BODY").expect("default skill");
    std::fs::write(&user_path, "# User\nUSER_SKILL_BODY").expect("user skill");
    let skills = vec![
        agent_skills::Skill {
            name: "default".to_string(),
            location: Some(default_path),
            ..Default::default()
        },
        agent_skills::Skill {
            name: "user".to_string(),
            location: Some(user_path),
            ..Default::default()
        },
    ];
    let options = serde_json::json!({
        "delegate_skill_policy": "strict",
        "delegate_default_allowed_skills": ["default"],
        "delegate_trusted_user_selected_skills": ["user"],
    });
    let resolution = super::delegated_skill_policy_resolution(&skills, &options)
        .expect("delegated policy should resolve");
    assert_eq!(resolution.visible_ids, ["default"].into_iter().map(String::from).collect());

    let skills = skills.into_iter()
        .filter(|skill| resolution.visible_ids.contains(&skill.invocation_name()))
        .collect::<Vec<_>>();
    agent_skills::session_state::validate_default_skills(&skills, &resolution.default_ids)
        .expect("default must resolve");
    let mut protocol = super::DesktopSessionProtocol::new(skills, "delegate", 20_000);
    let history = vec![serde_json::json!({"role": "user", "content": "work"})];
    let assembled = protocol.assemble(&history, &[], true).expect("assemble catalog");
    let catalog = assembled.iter().find(|message| message["role"] == "developer").unwrap();
    let catalog = catalog["content"].as_str().unwrap();
    assert!(catalog.contains("<name>default</name>"));
    assert!(!catalog.contains("<name>user</name>"));
    assert!(!assembled.iter().any(|message| {
        message["content"].as_str().is_some_and(|content| content.contains("SKILL_BODY"))
    }));
}

#[test]
fn codex_skills_defaults_missing_source_is_an_error() {
    use agent_skills::session_state::validate_default_skills;

    let error = validate_default_skills(&[], &["missing-default".to_string()].into_iter().collect())
        .expect_err("missing configured default must not silently succeed");
    assert!(error.contains("missing-default"));
    let item = agent_skills::Skill { name: "unlocated-default".into(), ..Default::default() };
    let error = validate_default_skills(&[item], &["unlocated-default".into()].into_iter().collect())
        .expect_err("discovered defaults need a real source");
    assert!(error.contains("unlocated-default"));
}

#[test]
fn codex_skills_catalog_protocol_retains_metadata_and_user_body_without_changing_history() {
    let root = tempfile::tempdir().unwrap();
    let source = root.path().join("SKILL.md");
    std::fs::write(&source, "# Review\nVERIFIED_REPLAY_BODY").unwrap();
    let item = agent_skills::Skill {
        name: "review".into(),
        description: "Review metadata".into(),
        location: Some(source.clone()),
        ..Default::default()
    };
    let mut protocol = super::DesktopSessionProtocol::new(vec![item], "main", 100_000);
    let record =
        agent_skills::invoked::InvokedSkillRecord::new("review", &source, None).unwrap();
    protocol.skill_state.register_invoked("main", record);
    let history = vec![serde_json::json!({"role":"user","content":"keep working"})];
    let original = history.clone();
    for _ in 0..2 {
        let assembled = protocol.assemble(&history, &[], true).unwrap();
        assert!(assembled.messages.iter().any(|m| m["role"] == "developer"
            && m["content"].as_str().is_some_and(|s| s.contains("Review metadata"))));
        assert!(assembled.messages.iter().any(|m| m["role"] == "user"
            && m["content"].as_str().is_some_and(|s| s.contains("VERIFIED_REPLAY_BODY"))));
        assert!(
            assembled
                .message_sources
                .iter()
                .any(|s| s["form"] == "skill_catalog"
                    && s["entries"] == serde_json::json!(["review"]))
        );
        assert_eq!(history, original);
    }
    protocol.skills.clear();
    let error =
        protocol.assemble(&history, &[], true).expect_err("revoked sources must stop replay");
    assert!(error.contains("review"));
}

#[cfg(not(target_arch = "wasm32"))]
mod chat_knowledge_admission {
    use crate::host_migration_19_tests::storage::{Context, Host};
    use crate::runner_admission::admit_turn_context;
    use serde_json::{Value, json};
    use session_store::ui_store::with_tenant_scope_sync;
    use std::sync::Arc;
    use tool_context::context::scope_tool_use_context_sync;
    use vw_api_transport::TenantScope;

    fn turn(options: Value) -> Result<Context, &'static str> {
        admit_turn_context::<Host>("session".into(), None, "first".into(), &options)
    }

    #[test]
    fn selection_is_bounded_and_reset_each_turn() {
        let gateway =
            Context::new("session", None).with_chat_knowledge_scope(vec!["A".into(), "b".into()]);
        scope_tool_use_context_sync(Arc::new(gateway), || {
            let first = turn(json!({"knowledge_dataset_ids":["b","x","A","b"]})).unwrap();
            assert_eq!(first.knowledge_dataset_ids().unwrap(), ["b", "A"]);
            let retry = first.clone().with_turn_id("first");
            assert_eq!(retry.knowledge_dataset_ids(), first.knowledge_dataset_ids());
            assert!(first.clone().with_turn_id("next").knowledge_dataset_ids().is_none());
            scope_tool_use_context_sync(Arc::new(first), || {
                assert!(
                    turn(json!({"knowledge_dataset_ids":["A"]}))
                        .unwrap()
                        .knowledge_dataset_ids()
                        .is_none()
                );
            });
            for options in [json!({}), json!({"knowledge_dataset_ids":[]})] {
                let next = admit_turn_context::<Host>("session".into(), None, "next".into(), &options).unwrap();
                assert!(next.knowledge_dataset_ids().unwrap().is_empty());
            }
            for options in [
                json!({"knowledge_dataset_ids":[" "]}),
                json!({"knowledge_dataset_ids":42}),
                json!({"knowledge_sources":[]}),
            ] {
                assert!(turn(options).is_err());
            }
            for options in [
                json!({"acp_agent":"external"}),
                json!({"goal_evaluation":true}),
                json!({(vw_api_chat::chat::SCHEDULER_HANDOFF_OPTION):{}}),
            ] {
                assert!(turn(options).unwrap().knowledge_dataset_ids().is_none());
            }
        });
    }

    #[test]
    fn options_cannot_grant_access_to_children_or_other_tenants() {
        let options = json!({
            "knowledge_dataset_ids":["A"], "knowledge_authorized":true,
            "knowledge_write_approved":true, "tenant_scope":"spoofed"
        });
        assert!(turn(options.clone()).unwrap().knowledge_dataset_ids().is_none());
        let tenant = TenantScope::new("platform", "company").unwrap();
        let other = TenantScope::new("platform", "other").unwrap();
        with_tenant_scope_sync(tenant.clone(), || {
            let gateway = Context::new("session", None).with_chat_knowledge_scope(vec!["A".into()]);
            scope_tool_use_context_sync(Arc::new(gateway), || {
                assert!(
                    admit_turn_context::<Host>("unrelated".into(), None, "id".into(), &options)
                        .unwrap()
                        .knowledge_dataset_ids()
                        .is_none()
                );
                let parent = turn(options.clone()).unwrap();
                assert_eq!(parent.tenant_scope(), tenant);
                assert_eq!(parent.knowledge_dataset_ids().unwrap(), ["A"]);
                for session in ["session", "child"] {
                    let child = parent.clone().for_child(session.into(), vec![]);
                    assert!(child.knowledge_dataset_ids().is_none());
                    scope_tool_use_context_sync(Arc::new(child), || {
                        let ctx = admit_turn_context::<Host>(
                            session.into(), None, "child-turn".into(), &options,
                        ).unwrap();
                        assert!(ctx.is_delegated());
                        assert!(ctx.knowledge_dataset_ids().is_none());
                    });
                }
                with_tenant_scope_sync(other.clone(), || {
                    let foreign = turn(options).unwrap();
                    assert_eq!(foreign.tenant_scope(), other);
                    assert!(foreign.knowledge_dataset_ids().is_none());
                });
            });
        });
    }

    #[test]
    fn full_access_cannot_approve_knowledge_writes() {
        let context = Context::new("session", None).with_bypass_non_cli_approval_for_turn(true);
        for name in ["knowledge_create", "knowledge_import", "knowledge_reindex"] {
            assert!(!context.can_bypass_non_cli_approval(name));
        }
        assert!(context.can_bypass_non_cli_approval("bash"));
    }

    #[test]
    fn provider_does_not_receive_local_scope() {
        let options = json!({"knowledge_dataset_ids":["A"], "knowledge_write_approved":true, "temperature":0});
        assert_eq!(super::super::provider_request_options(&options), json!({"temperature":0}));
    }
}

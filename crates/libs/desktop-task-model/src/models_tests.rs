#[test]
fn test_module_is_wired() {
    let module = std::hint::black_box(module_path!());

    assert!(module.ends_with("models_tests"));
}

#[test]
fn normalize_model_and_agent_inputs_trim_and_map_defaults() {
    assert_eq!(super::normalize_task_model_input("  "), "");
    assert_eq!(super::normalize_task_model_input(" gpt-5 "), "gpt-5");

    assert_eq!(super::claude_model_alias(""), Some(super::CLAUDE_DEFAULT_MODEL_ALIAS));
    assert_eq!(super::claude_model_alias(" AUTO "), Some(super::CLAUDE_DEFAULT_MODEL_ALIAS));
    assert_eq!(super::claude_model_alias("Sonnet"), Some("sonnet"));
    assert_eq!(super::claude_model_alias("unknown"), None);

    assert_eq!(super::normalize_task_acp_agent_input(" default "), None);
    assert_eq!(super::normalize_task_acp_agent_input("ACP 网关"), None);
    assert_eq!(
        super::normalize_task_acp_agent_input(" custom-agent "),
        Some("custom-agent".into())
    );
}

#[test]
fn executor_backend_ids_labels_and_legacy_mapping_are_stable() {
    let backends = super::TaskExecutorBackend::all();
    assert_eq!(backends.len(), 4);
    assert_eq!(super::TaskExecutorBackend::Internal.id(), "internal");
    assert_eq!(super::TaskExecutorBackend::OpenCode.label(), "OpenCode");
    assert_eq!(
        super::TaskExecutorBackend::from_id("Claude Code"),
        Some(super::TaskExecutorBackend::Claude)
    );
    assert_eq!(super::TaskExecutorBackend::from_id("missing"), None);

    assert_eq!(
        super::legacy_executor_to_task_acp_agent(super::TaskExecutorBackend::Internal),
        None
    );
    assert_eq!(
        super::legacy_executor_to_task_acp_agent(super::TaskExecutorBackend::Codex),
        Some("codex".into())
    );
}

#[test]
fn executor_backend_from_id_accepts_all_legacy_aliases() {
    for alias in ["internal", "Internal", "内置执行器", "ACP 智能体", "ACP 网关", "acp_gateway"]
    {
        assert_eq!(
            super::TaskExecutorBackend::from_id(alias),
            Some(super::TaskExecutorBackend::Internal)
        );
    }
    assert_eq!(
        super::TaskExecutorBackend::from_id("OpenCode"),
        Some(super::TaskExecutorBackend::OpenCode)
    );
    assert_eq!(
        super::TaskExecutorBackend::from_id("Claude"),
        Some(super::TaskExecutorBackend::Claude)
    );
    assert_eq!(
        super::TaskExecutorBackend::from_id("Codex CLI"),
        Some(super::TaskExecutorBackend::Codex)
    );
}

#[test]
fn task_status_keys_labels_and_next_states_cover_all_variants() {
    let statuses = super::TaskStatus::all();
    assert_eq!(statuses.len(), 9);
    for status in statuses {
        let key = status.to_string_key();
        assert_eq!(super::TaskStatus::parse_key(key), Some(status));
        assert!(!status.label().is_empty());
    }

    assert_eq!(super::TaskStatus::Pool.next(), Some(super::TaskStatus::Pending));
    assert_eq!(super::TaskStatus::Failed.next(), Some(super::TaskStatus::Pending));
    assert_eq!(super::TaskStatus::Paused.next(), None);
    assert_eq!(super::TaskStatus::Archived.next(), None);
    assert_eq!(super::TaskStatus::parse_key("bogus"), Some(super::TaskStatus::Custom("bogus")));
    assert_eq!(super::TaskStatus::parse_key(""), None);
}

#[test]
fn builtin_status_serialization_is_unchanged() {
    let cases = [
        (super::TaskStatus::Pool, "\"Pool\"", "pool"),
        (super::TaskStatus::Pending, "\"Pending\"", "pending"),
        (super::TaskStatus::Running, "\"Running\"", "running"),
        (super::TaskStatus::Failed, "\"Failed\"", "failed"),
        (super::TaskStatus::Paused, "\"Paused\"", "paused"),
        (super::TaskStatus::CodeComplete, "\"CodeComplete\"", "code_complete"),
        (super::TaskStatus::PrSubmitted, "\"PrSubmitted\"", "pr_submitted"),
        (super::TaskStatus::Completed, "\"Completed\"", "completed"),
        (super::TaskStatus::Archived, "\"Archived\"", "archived"),
    ];

    for (status, expected_json, expected_key) in cases {
        let json = serde_json::to_string(&status).expect("serialize builtin status");
        assert_eq!(json, expected_json, "{status:?} 的 serde 线格式不能变化");

        let decoded: super::TaskStatus =
            serde_json::from_str(&json).expect("deserialize builtin status");
        assert_eq!(decoded, status, "{status:?} serde 往返必须稳定");

        assert_eq!(status.to_string_key(), expected_key, "{status:?} 稳定 key 不能变化");
        assert_eq!(super::TaskStatus::parse_key(expected_key), Some(status));
    }

    assert_eq!(
        serde_json::from_str::<super::TaskStatus>(r#""CodeReview""#).unwrap(),
        super::TaskStatus::CodeComplete
    );

    assert_eq!(super::TaskStatus::parse_key("Pool"), Some(super::TaskStatus::Pool));
    assert_eq!(
        super::TaskStatus::parse_key("code_complete"),
        Some(super::TaskStatus::CodeComplete)
    );
}

#[test]
fn unknown_status_key_round_trips_as_custom() {
    let custom = super::TaskStatus::parse_key("qa_signoff").expect("unknown key 必须落 Custom");
    assert_ne!(custom, super::TaskStatus::Pool, "Custom 不能塌缩成内置变体");
    assert_eq!(custom.to_string_key(), "qa_signoff", "Custom 必须保留原始 key");
    assert!(!custom.label().is_empty(), "Custom 至少回退到自身 key 作为标签");

    let again = super::TaskStatus::parse_key("qa_signoff").expect("再次解析同一 key");
    assert_eq!(custom, again, "相同自定义 key 解析结果必须相等");

    let json = serde_json::to_string(&custom).expect("serialize custom status");
    assert_eq!(json, "\"qa_signoff\"", "Custom 的 serde 线格式为原始 key 字符串");
    let decoded: super::TaskStatus =
        serde_json::from_str(&json).expect("deserialize custom status");
    assert_eq!(decoded, custom, "Custom serde 往返必须无损");
    assert_eq!(decoded.to_string_key(), "qa_signoff");

    assert!(!super::TaskStatus::all().contains(&custom));
}



#[test]
fn task_lifecycle_preserves_and_sets_execution_fields() {
    let mut task = super::Task::new(7);
    assert_eq!(task.priority, 7);
    assert_eq!(task.status, super::TaskStatus::Pool);
    assert_eq!(task.logs.len(), 1);

    task.set_status(super::TaskStatus::Pending);
    task.last_error = Some("previous".into());
    task.start_execution("run now".into()).expect("pending start should be allowed");
    assert_eq!(task.status, super::TaskStatus::Running);
    assert_eq!(task.retry_count, 1);
    assert!(task.execution_started_at_ms.is_some());
    assert!(task.logs.iter().any(|log| log.message == "run now"));

    task.mark_execution_failed("boom".into());
    assert_eq!(task.status, super::TaskStatus::Failed);
    assert_eq!(task.last_error.as_deref(), Some("boom"));
    assert!(task.last_execution_duration_ms.is_some());
    let failed_duration = task.last_execution_duration_ms;
    assert!(task.logs.iter().any(|log| log.message == "失败原因: boom"));

    assert!(task.start_execution("retry before requeue".into()).is_err());
    assert_eq!(task.status, super::TaskStatus::Failed);
    assert_eq!(task.retry_count, 1);
    task.set_status(super::TaskStatus::Pending);
    assert_eq!(task.last_error, None);
    task.start_execution("retry".into()).expect("requeued retry start should be allowed");
    assert_eq!(task.retry_count, 1);
    assert_eq!(task.last_execution_duration_ms, failed_duration);
    task.mark_execution_succeeded();
    task.apply_task_transition(
        super::TaskStatus::Completed,
        super::super::workflow::TaskTransitionIntent::ExecutionSucceeded,
    )
    .expect("generic workflow execution should complete directly");
    assert_eq!(task.last_error, None);
    assert_eq!(task.pause_reason, None);
    assert_eq!(task.status, super::TaskStatus::Completed);
}

#[test]
fn apply_task_transition_rejects_illegal_edge_and_keeps_status() {
    use super::super::workflow::TaskTransitionIntent;

    let mut task = super::Task::new(1);
    task.set_status(super::TaskStatus::Running);
    let log_count_before = task.logs.len();

    let error = task
        .apply_task_transition(super::TaskStatus::Archived, TaskTransitionIntent::MergeSucceeded)
        .expect_err("illegal edge must be rejected");
    assert_eq!(error.from, super::TaskStatus::Running);
    assert_eq!(error.to, super::TaskStatus::Archived);
    assert_eq!(error.intent, TaskTransitionIntent::MergeSucceeded);
    assert_eq!(error.workflow_id, super::super::workflow::DEFAULT_TASK_WORKFLOW_ID);
    assert_eq!(task.status, super::TaskStatus::Running);
    assert!(task.logs.len() > log_count_before);
    assert!(task.logs.iter().any(|log| log.message.contains("状态转移被状态机拒绝")));
}

#[test]
fn start_execution_model_rejects_invalid_source_status() {
    let mut task = super::Task::new(1);
    assert_eq!(task.status, super::TaskStatus::Pool);
    let error = task
        .start_execution("启动".into())
        .expect_err("pool source must be rejected for StartExecution");
    assert_eq!(error.from, super::TaskStatus::Pool);
    assert_eq!(error.to, super::TaskStatus::Running);
    assert_eq!(task.status, super::TaskStatus::Pool);
    assert!(task.execution_started_at_ms.is_none());
    assert_eq!(task.retry_count, 0);
    assert!(task.logs.iter().any(|log| log.message.contains("拒绝开始执行")));

    task.set_status(super::TaskStatus::Completed);
    assert!(task.start_execution("再启动".into()).is_err());
    assert_eq!(task.status, super::TaskStatus::Completed);
}

#[test]
fn task_pause_merge_and_duration_helpers_use_expected_fallbacks() {
    let mut task = super::Task::default();
    assert!(!task.should_auto_merge());
    task.merge_source_branch = Some(" feature ".into());
    task.merge_target_branch = Some("main".into());
    assert!(task.should_auto_merge());

    task.start_merge_execution("merge".into());
    assert!(task.execution_started_at_ms.is_some());
    let merge_started_duration = task.last_execution_duration_ms;

    task.mark_paused("waiting".into());
    assert_eq!(task.status, super::TaskStatus::Paused);
    assert_eq!(task.pause_reason.as_deref(), Some("waiting"));
    assert!(task.last_execution_duration_ms.is_some());
    assert_ne!(task.last_execution_duration_ms, merge_started_duration);
    assert_eq!(task.running_duration_ms(super::now_ms()), None);
    assert!(task.display_execution_duration_ms(super::now_ms()).is_some());

    task.status = super::TaskStatus::Running;
    task.execution_started_at_ms = None;
    task.last_active_at_ms = 100;
    assert_eq!(task.running_duration_ms(125), Some(25));
    assert_eq!(task.running_duration_ms(75), Some(0));
}

#[test]
fn task_index_and_board_settings_defaults_are_sanitized() {
    let index = super::TaskIndex::new();
    assert_eq!(index.order_by_status.len(), super::TaskStatus::all().len());
    assert!(index.order_by_status.contains_key("pending"));

    let settings = super::TaskBoardSettings {
        max_concurrent: 99,
        refresh_interval_seconds: 0,
        scheduler_tick_interval_seconds: 99,
        auto_promote_tick_interval_seconds: 0,
        failed_retry_minutes: 0,
        failed_retry_max_attempts: 99,
        running_timeout_minutes: 9999,
        pr_submitted_stall_timeout_seconds: 1,
        ..super::TaskBoardSettings::new()
    }
    .sanitized();

    assert_eq!(settings.max_concurrent, 10);
    assert_eq!(settings.refresh_interval_seconds, 1);
    assert_eq!(settings.scheduler_tick_interval_seconds, 60);
    assert_eq!(settings.auto_promote_tick_interval_seconds, 1);
    assert_eq!(settings.failed_retry_minutes, 1);
    assert_eq!(settings.failed_retry_max_attempts, 10);
    assert_eq!(settings.running_timeout_minutes, 1440);
    assert_eq!(settings.pr_submitted_stall_timeout_seconds, 5);
}

#[test]
fn task_board_settings_new_and_default_keep_exact_runtime_defaults() {
    let settings = super::TaskBoardSettings::new();
    let default_settings = super::TaskBoardSettings::default();

    assert_eq!(settings.max_concurrent, 3);
    assert_eq!(settings.default_priority, 999);
    assert_eq!(settings.auto_promote_delay_seconds, 30);
    assert!(settings.auto_refresh);
    assert_eq!(settings.refresh_interval_seconds, 60);
    assert_eq!(settings.scheduler_tick_interval_seconds, 1);
    assert_eq!(settings.auto_promote_tick_interval_seconds, 30);
    assert_eq!(settings.failed_retry_minutes, 20);
    assert_eq!(settings.failed_retry_max_attempts, 3);
    assert_eq!(settings.running_timeout_minutes, 20);
    assert_eq!(settings.pr_submitted_stall_timeout_seconds, 30);
    assert_eq!(settings.workflow_id, crate::DEFAULT_TASK_WORKFLOW_ID);
    assert_eq!(default_settings.workflow_id, settings.workflow_id);

    let zero_retry_attempts = super::TaskBoardSettings {
        failed_retry_max_attempts: 0,
        ..super::TaskBoardSettings::new()
    }
    .sanitized();
    assert_eq!(zero_retry_attempts.failed_retry_max_attempts, 0);
}

#[test]
fn task_board_settings_sanitizes_workflow_id() {
    assert_eq!(
        super::TaskBoardSettings::new().workflow_id,
        crate::DEFAULT_TASK_WORKFLOW_ID
    );

    let settings = super::TaskBoardSettings {
        workflow_id: "does_not_exist".to_string(),
        ..super::TaskBoardSettings::new()
    }
    .sanitized();
    assert_eq!(settings.workflow_id, crate::DEFAULT_TASK_WORKFLOW_ID);

    let legacy: super::TaskBoardSettings = serde_json::from_str(
        "{\"auto_execute\":true,\"max_concurrent\":3,\"default_priority\":999,\"auto_promote_pool_tasks\":true,\"auto_promote_delay_seconds\":30,\"agent_scheduler_dispatch_mode\":\"auto\"}",
    )
    .expect("legacy settings without workflow_id should decode");
    assert_eq!(legacy.workflow_id, crate::DEFAULT_TASK_WORKFLOW_ID);
    let encoded = serde_json::to_value(&legacy).expect("legacy settings should serialize");
    assert!(encoded.get("auto_execute").is_none());
    assert!(encoded.get("auto_promote_pool_tasks").is_none());
    assert!(encoded.get("agent_scheduler_dispatch_mode").is_none());
}

#[test]
fn task_draft_defaults_match_task_creation_defaults() {
    let draft = super::TaskDraft::default();
    assert_eq!(draft.priority, "999");
    assert_eq!(draft.assignee, "VibeWindow");
    assert_eq!(draft.auto_promote_delay_seconds, "0");
}

#[test]
fn task_reasoning_effort_imports_roundtrip() {
    use vw_api_chat_identity::ReasoningEffortDto;

    let json = super::parse_task_import_content(
        r#"[
            {"prompt":"default"},
            {"prompt":"none","reasoning_effort":"none"},
            {"prompt":"high","reasoning_effort":"high"}
        ]"#,
    )
    .expect("JSON import should parse");
    assert_eq!(json[0].reasoning_effort, None);
    assert_eq!(json[1].reasoning_effort, Some(ReasoningEffortDto::None));
    assert_eq!(json[2].reasoning_effort, Some(ReasoningEffortDto::High));

    let csv = super::parse_task_import_content("prompt,reasoning_effort\ncsv task,xhigh")
        .expect("CSV import should parse");
    assert_eq!(csv[0].reasoning_effort, Some(ReasoningEffortDto::Xhigh));

    let tsv = super::parse_task_import_content("prompt\treasoning_effort\ntsv task\tmax")
        .expect("TSV import should parse");
    assert_eq!(tsv[0].reasoning_effort, Some(ReasoningEffortDto::Max));

    let error = super::parse_task_import_content("prompt,reasoning_effort\ninvalid,extreme")
        .expect_err("invalid reasoning effort should fail import");
    assert!(error.contains("reasoning_effort"));

    let task = super::Task {
        reasoning_effort: Some(ReasoningEffortDto::High),
        ..super::Task::default()
    };
    let encoded = serde_json::to_value(&task).expect("serialize task reasoning effort");
    assert_eq!(encoded["reasoning_effort"], "high");
    let decoded: super::Task =
        serde_json::from_value(encoded.clone()).expect("deserialize task reasoning effort");
    assert_eq!(decoded.reasoning_effort, Some(ReasoningEffortDto::High));

    let mut legacy = encoded;
    legacy.as_object_mut().expect("task JSON object").remove("reasoning_effort");
    let legacy: super::Task =
        serde_json::from_value(legacy).expect("legacy task without reasoning_effort should decode");
    assert_eq!(legacy.reasoning_effort, None);
}


#[test]
fn task_import_json_maps_optional_fields_and_rejects_invalid_shapes() {
    use vw_api_chat_identity::ReasoningEffortDto;

    let records = super::parse_task_import_content(
        r#"[
            {
                "priority": 7,
                "prompt": "  ship it  ",
                "model": " gpt-5 ",
                "agent": " main ",
                "acp_agent": " codex ",
                "reasoning_effort": " HIGH "
            },
            {"priority": null, "prompt": null, "reasoning_effort": null}
        ]"#,
    )
    .expect("valid JSON array should import");

    assert_eq!(records.len(), 2);
    assert_eq!(records[0].priority, Some(7));
    assert_eq!(records[0].prompt, "ship it");
    assert_eq!(records[0].model.as_deref(), Some("gpt-5"));
    assert_eq!(records[0].agent.as_deref(), Some("main"));
    assert_eq!(records[0].acp_agent.as_deref(), Some("codex"));
    assert_eq!(records[0].reasoning_effort, Some(ReasoningEffortDto::High));
    assert_eq!(records[1].priority, None);
    assert!(records[1].prompt.is_empty());
    assert_eq!(records[1].reasoning_effort, None);

    assert!(
        super::parse_task_import_content("{}").expect_err("object root must fail").contains("数组")
    );
    assert!(
        super::parse_task_import_content("[1]")
            .expect_err("scalar item must fail")
            .contains("对象")
    );
    assert!(
        super::parse_task_import_content(r#"[{"reasoning_effort":3}]"#)
            .expect_err("non-string reasoning effort must fail")
            .contains("字符串或 null")
    );
}

#[test]
fn task_import_delimited_content_supports_localized_headers_and_reports_missing_prompt() {
    use vw_api_chat_identity::ReasoningEffortDto;

    let records = super::parse_task_import_content(
        "优先级\t提示词\t模型\t代理\t智能体\t推理强度\n12\t 写测试 \t auto \t main \t codex \t low \n\n\t second ",
    )
    .expect("localized TSV should import");

    assert_eq!(records.len(), 2);
    assert_eq!(records[0].priority, Some(12));
    assert_eq!(records[0].prompt, "写测试");
    assert_eq!(records[0].model.as_deref(), Some("auto"));
    assert_eq!(records[0].agent.as_deref(), Some("main"));
    assert_eq!(records[0].acp_agent.as_deref(), Some("codex"));
    assert_eq!(records[0].reasoning_effort, Some(ReasoningEffortDto::Low));
    assert_eq!(records[1].priority, None);
    assert_eq!(records[1].prompt, "second");
    assert_eq!(records[1].model, None);

    assert!(
        super::parse_task_import_content("").expect_err("empty import must fail").contains("空")
    );
    assert!(
        super::parse_task_import_content("model,priority\nauto,1")
            .expect_err("prompt column is required")
            .contains("缺少 prompt")
    );
}

#[test]
fn task_status_workflow_helpers_use_selected_workflow_and_default_fallback() {
    let content_idea = super::TaskStatus::parse_key("content_idea").expect("custom status");
    let content_queued = super::TaskStatus::parse_key("content_queued").expect("custom status");
    let content_statuses = super::TaskStatus::all_for_workflow_id("content_publishing");

    assert_eq!(content_statuses.first(), Some(&content_idea));
    assert_eq!(content_idea.label_for_workflow_id("content_publishing"), "选题池");
    assert_eq!(content_idea.next_for_workflow_id("content_publishing"), Some(content_queued));
    assert_eq!(
        super::TaskStatus::all_for_workflow_id("missing-workflow"),
        vec![
            super::TaskStatus::Pool,
            super::TaskStatus::Pending,
            super::TaskStatus::Running,
            super::TaskStatus::Failed,
            super::TaskStatus::Paused,
            super::TaskStatus::Completed,
            super::TaskStatus::Archived,
        ]
    );
    assert_eq!(
        super::TaskStatus::Pool.label_for_workflow_id("missing-workflow"),
        super::TaskStatus::Pool.label()
    );
    assert_eq!(content_idea.next_for_workflow_id("missing-workflow"), None);
}

#[test]
fn task_status_deserialization_rejects_empty_and_non_string_values() {
    let empty = serde_json::from_str::<super::TaskStatus>(r#""""#)
        .expect_err("empty status key must be rejected");
    assert!(empty.to_string().contains("empty task status key"));

    let non_string = serde_json::from_str::<super::TaskStatus>("42")
        .expect_err("status must use its string wire format");
    assert!(non_string.to_string().contains("task status key string"));
}


#[test]
fn task_log_constructors_and_auto_merge_blank_checks_preserve_semantics() {
    let status_change =
        super::TaskLogEntry::new_status_change(super::TaskStatus::Pool, super::TaskStatus::Pending);
    assert_eq!(status_change.status_from, Some(super::TaskStatus::Pool));
    assert_eq!(status_change.status_to, Some(super::TaskStatus::Pending));
    assert!(status_change.message.contains(super::TaskStatus::Pool.label()));
    assert!(status_change.message.contains(super::TaskStatus::Pending.label()));

    let message = super::TaskLogEntry::new_message("note".into());
    assert_eq!(message.status_from, None);
    assert_eq!(message.status_to, None);
    assert_eq!(message.message, "note");

    let mut task = super::Task {
        merge_source_branch: Some("  ".into()),
        merge_target_branch: Some("main".into()),
        ..super::Task::default()
    };
    assert!(!task.should_auto_merge());
    task.merge_source_branch = Some("feature".into());
    task.merge_target_branch = Some("\t".into());
    assert!(!task.should_auto_merge());
}

#[test]
fn task_private_date_formatter_and_task_legacy_defaults_are_stable() {
    assert_eq!(super::format_task_date_from_ms(0), "19700101");
    assert_eq!(super::format_task_date_from_ms(1_704_067_200_000), "20240101");

    let mut value = serde_json::to_value(super::Task::new(5)).expect("task should serialize");
    let object = value.as_object_mut().expect("serialized task must be object");
    for field in [
        "agent",
        "acp_agent",
        "reasoning_effort",
        "last_error",
        "pause_reason",
        "retry_count",
        "last_active_at_ms",
        "execution_started_at_ms",
        "last_execution_duration_ms",
        "merge_source_branch",
        "merge_target_branch",
        "selected_worktree_slot_id",
        "selected_worktree_path",
        "selected_worktree_branch",
    ] {
        object.remove(field);
    }

    let decoded: super::Task =
        serde_json::from_value(value).expect("legacy task missing defaults should decode");
    assert_eq!(decoded.agent.as_deref(), None);
    assert_eq!(decoded.acp_agent, None);
    assert_eq!(decoded.reasoning_effort, None);
    assert_eq!(decoded.retry_count, 0);
    assert!(decoded.last_active_at_ms > 0);
    assert_eq!(decoded.execution_started_at_ms, None);
    assert_eq!(decoded.selected_worktree_path, None);
}

#[test]
fn task_import_rejects_unknown_reasoning_effort_in_json_and_delimited_content() {
    let json_error =
        super::parse_task_import_content(r#"[{"prompt":"ship","reasoning_effort":"ultra"}]"#)
            .expect_err("unknown JSON reasoning effort must fail");
    assert!(json_error.contains("非法 reasoning_effort 值: ultra"));

    let csv_error = super::parse_task_import_content("prompt,reasoning_effort\nship,ultra")
        .expect_err("unknown CSV reasoning effort must fail");
    assert!(csv_error.contains("非法 reasoning_effort 值: ultra"));
}

#[test]
fn acp_native_07_task_import_roundtrip_and_executor_change() {
    use serde_json::json;
    let selection = json!({"backend":"test","values":[
        {"address":"model","value":"vendor/模型 A"},
        {"address":{"config":"thinking"},"value":true}
    ]});
    let mut row = json!({"prompt":"work","model":"acp://native","acp_agent":"test",
        "acp_native_selection":selection});
    let parse = |row| super::parse_task_import_content(&json!([row]).to_string());
    let record = parse(row.clone()).unwrap().remove(0);
    let mut task = super::Task::new(1);
    task.apply_native_selection(record.acp_native_selection);
    assert_eq!(task.model, super::TASK_MODEL_ACP_NATIVE);
    let wire = serde_json::to_value(&task).unwrap();
    assert_eq!(wire["acp_native_selection"], selection);
    let mut restored: super::Task = serde_json::from_value(wire).unwrap();
    restored.apply_native_selection(None);
    assert_eq!(restored.acp_native_selection, task.acp_native_selection);
    restored.set_acp_agent(Some("other".into()));
    assert!(restored.acp_native_selection.is_none());
    task.apply_native_selection(Some(None));
    assert!(task.acp_native_selection.is_none());
    assert_eq!(task.model, super::TASK_MODEL_ACP_NATIVE);
    row["acp_agent"] = json!("other");
    assert!(parse(row.clone()).is_err());
    row["acp_agent"] = json!("test");
    row["model"] = json!("client/model");
    assert!(parse(row.clone()).is_err());
    row["model"] = json!("acp://native");
    row["acp_native_selection"]["values"][1]["value"] = json!(1);
    assert!(parse(row).is_err());
}

#[test]
fn acp_native_07_import_distinguishes_clear_and_omission() {
    let records =
        super::parse_task_import_content(r#"[{},{"acp_native_selection":null}]"#).unwrap();
    assert_eq!(records[0].acp_native_selection, None);
    assert_eq!(records[1].acp_native_selection, Some(None));
    assert!(super::TaskDraft::default().acp_native_selection.is_none());
}

#[test]
fn acp_native_07_delimited_import_preserves_typed_values() {
    let selection = r#"{"backend":"test","values":[{"address":"model","value":"vendor/a,b"}]}"#;
    let csv = format!(
        "prompt,model,acp_agent,acp_native_selection\nwork,acp://native,test,\"{}\"",
        selection.replace('"', "\"\"")
    );
    let tsv = format!(
        "prompt\tmodel\tacp_agent\tacp_native_selection\nwork\tacp://native\ttest\t{selection}"
    );
    for content in [csv, tsv] {
        let row = super::parse_task_import_content(&content).unwrap().remove(0);
        assert_eq!(row.acp_native_selection, Some(Some(serde_json::from_str(selection).unwrap())));
    }
}

#[test]
fn task_import_reports_invalid_values_instead_of_truncating_or_defaulting() {
    for (input, field) in [
        (r#"[{"title":"ok"},{"priority":4294967296}]"#, "优先级"),
        (r#"[{},{"prompt":3}]"#, "prompt"),
        ("prompt,priority\none,2\ntwo,invalid", "优先级"),
        ("prompt\none\ntwo,extra", "多余"),
        ("prompt,task_type\none,task\ntwo,missing", "task_type"),
        (r#"[{},{"prioroty":2}]"#, "prioroty"),
    ] {
        let error = super::parse_task_import_content(input).unwrap_err();
        assert!(error.contains("第 2 项") && error.contains(field), "{error}");
    }
    let error = super::parse_task_import_content("[{\"title\":}]").unwrap_err();
    assert!(error.contains("JSON") && error.contains("列"));
}

#[test]
fn task_import_reads_localized_types_bom_and_multiline_spreadsheet_cells() {
    let csv = "\u{feff}任务名称,任务类型,提示词\r\n登录,需求,\"a,b\r\nc\"\"d\"\r\n测试,,next";
    let records = super::parse_task_import_content(csv).unwrap();
    assert_eq!(records[0].prompt, "a,b\r\nc\"d");
    assert_eq!(records[0].task_type, super::TaskType::Requirement);
    assert_eq!(records[1].task_type, super::TaskType::Task);
    let pending = super::remaining_import(csv, 1).unwrap();
    assert_eq!(super::parse_task_import_content(&pending).unwrap(), records[1..]);
    for kind in super::TaskType::ALL {
        for name in [kind.as_str(), super::task_type_source(kind)] {
            let tsv = format!("title\ttask_type\nexample\t{name}");
            assert_eq!(super::parse_task_import_content(&tsv).unwrap()[0].task_type, kind);
        }
    }
}

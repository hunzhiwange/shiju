use super::*;
use crate::models::TaskStatus;

#[test]
fn default_task_workflow_preserves_existing_status_contract() {
    let workflow = &DEV_LIFECYCLE_WORKFLOW;
    assert_eq!(workflow.id, "dev_lifecycle");
    assert_eq!(workflow.id, "dev_lifecycle");

    let workflow_statuses: Vec<TaskStatus> = workflow.statuses.iter().map(|d| d.status).collect();
    assert_eq!(workflow_statuses, TaskStatus::all().to_vec());
    assert_eq!(workflow.statuses.len(), 9);

    for definition in workflow.statuses.iter() {
        assert_eq!(definition.key, definition.status.to_string_key());
        assert_eq!(definition.label, definition.status.label());
        assert_eq!(TaskStatus::parse_key(definition.key), Some(definition.status));
    }

    for definition in workflow.statuses.iter() {
        let has_no_next = definition.next.is_none();
        assert_eq!(
            definition.is_terminal, has_no_next,
            "终态标记应与 next() 是否为 None 对齐: {:?}",
            definition.status
        );
    }

    let pool = workflow.status_definition(TaskStatus::Pool).expect("pool definition");
    assert!(pool.auto_execution_candidate);
    let archived = workflow.status_definition(TaskStatus::Archived).expect("archived definition");
    assert!(!archived.auto_execution_candidate);
    assert!(archived.is_terminal);
}

#[test]
fn task_workflow_by_id_resolves_default_and_rejects_unknown() {
    let resolved = task_workflow_by_id(DEFAULT_TASK_WORKFLOW_ID).expect("default workflow");
    assert_eq!(resolved.id(), DEFAULT_TASK_WORKFLOW_ID);
    assert!(task_workflow_by_id("does_not_exist").is_none());
}

#[test]
fn builtin_gateway_snapshot_includes_failed_retry_transition() {
    let workflow = TaskWorkflow::from(default_task_workflow());

    let snapshot = task_workflow_snapshot_for_gateway(&workflow);

    let failed = snapshot
        .statuses
        .iter()
        .find(|status| status.key == "failed")
        .expect("default workflow should contain failed status");
    assert!(
        failed
            .transitions
            .iter()
            .any(|transition| { transition.outcome == "retry" && transition.target == "pending" })
    );
}

#[test]
fn default_task_workflow_next_matches_existing_status_next() {
    for status in TaskStatus::all() {
        assert_eq!(default_task_workflow().next_status(status), status.next());
    }
}

#[test]
fn state_machine_allows_default_lifecycle_intents() {
    let machine = TaskStateMachine::new(&DEV_LIFECYCLE_WORKFLOW);

    assert!(machine.can_transition(
        TaskStatus::Pool,
        TaskStatus::Completed,
        TaskTransitionIntent::ManualMove
    ));
    assert!(machine.can_transition(
        TaskStatus::Completed,
        TaskStatus::Pool,
        TaskTransitionIntent::ManualMove
    ));
    assert!(machine.can_transition(
        TaskStatus::Running,
        TaskStatus::Failed,
        TaskTransitionIntent::ManualMove
    ));

    assert!(machine.can_transition(
        TaskStatus::Pool,
        TaskStatus::Pending,
        TaskTransitionIntent::AutoPromote
    ));
    assert!(machine.can_transition(
        TaskStatus::Pending,
        TaskStatus::Running,
        TaskTransitionIntent::StartExecution
    ));
    assert!(machine.can_transition(
        TaskStatus::Failed,
        TaskStatus::Running,
        TaskTransitionIntent::StartExecution
    ));
    assert!(machine.can_transition(
        TaskStatus::Running,
        TaskStatus::CodeComplete,
        TaskTransitionIntent::ExecutionSucceeded
    ));
    assert!(machine.can_transition(
        TaskStatus::Running,
        TaskStatus::Failed,
        TaskTransitionIntent::ExecutionFailed
    ));
    assert!(machine.can_transition(
        TaskStatus::CodeComplete,
        TaskStatus::PrSubmitted,
        TaskTransitionIntent::EnterMerge
    ));
    assert!(machine.can_transition(
        TaskStatus::PrSubmitted,
        TaskStatus::Completed,
        TaskTransitionIntent::MergeSucceeded
    ));
    assert!(machine.can_transition(
        TaskStatus::PrSubmitted,
        TaskStatus::Failed,
        TaskTransitionIntent::MergeFailed
    ));
    assert!(machine.can_transition(
        TaskStatus::Completed,
        TaskStatus::Archived,
        TaskTransitionIntent::Archive
    ));

    assert!(
        machine
            .validate_transition(
                TaskStatus::Pool,
                TaskStatus::Pending,
                TaskTransitionIntent::AutoPromote
            )
            .is_ok()
    );

    assert_eq!(
        machine.next_for_intent(TaskStatus::Pool, TaskTransitionIntent::AutoPromote),
        Some(TaskStatus::Pending)
    );
    assert_eq!(
        machine.next_for_intent(TaskStatus::PrSubmitted, TaskTransitionIntent::MergeSucceeded),
        Some(TaskStatus::Completed)
    );
}

#[test]
fn state_machine_rejects_invalid_automatic_transition() {
    let machine = TaskStateMachine::new(&DEV_LIFECYCLE_WORKFLOW);

    assert!(!machine.can_transition(
        TaskStatus::Pending,
        TaskStatus::Running,
        TaskTransitionIntent::AutoPromote
    ));
    assert!(!machine.can_transition(
        TaskStatus::Pool,
        TaskStatus::Completed,
        TaskTransitionIntent::AutoPromote
    ));

    assert!(!machine.can_transition(
        TaskStatus::Running,
        TaskStatus::Completed,
        TaskTransitionIntent::MergeSucceeded
    ));

    assert!(!machine.can_transition(
        TaskStatus::Pool,
        TaskStatus::Running,
        TaskTransitionIntent::AutoPromote
    ));

    let err = machine
        .validate_transition(
            TaskStatus::Pending,
            TaskStatus::Running,
            TaskTransitionIntent::AutoPromote,
        )
        .expect_err("invalid automatic transition must be rejected");
    assert_eq!(err.from, TaskStatus::Pending);
    assert_eq!(err.to, TaskStatus::Running);
    assert_eq!(err.intent, TaskTransitionIntent::AutoPromote);
    assert_eq!(err.workflow_id, "dev_lifecycle");

    assert_eq!(
        machine.next_for_intent(TaskStatus::Pending, TaskTransitionIntent::AutoPromote),
        None
    );
}

#[test]
fn transition_error_display_preserves_rejected_transition_context() {
    let machine = TaskStateMachine::new(&DEV_LIFECYCLE_WORKFLOW);
    let error = machine
        .validate_transition(
            TaskStatus::Running,
            TaskStatus::Completed,
            TaskTransitionIntent::MergeSucceeded,
        )
        .expect_err("invalid transition must expose an error");

    assert_eq!(
        error.to_string(),
        "工作流 dev_lifecycle 拒绝转移: Running -> Completed (意图 MergeSucceeded)"
    );
    let source = std::error::Error::source(&error);
    assert!(source.is_none());
}

#[test]
fn builtin_statuses_bind_expected_roles() {
    let workflow = &DEV_LIFECYCLE_WORKFLOW;

    let expected = [
        (TaskStatus::Pool, StatusRole::Backlog),
        (TaskStatus::Pending, StatusRole::Queued),
        (TaskStatus::Running, StatusRole::Executing),
        (TaskStatus::Failed, StatusRole::Failed),
        (TaskStatus::Paused, StatusRole::Paused),
        (TaskStatus::CodeComplete, StatusRole::ReviewReady),
        (TaskStatus::PrSubmitted, StatusRole::Merging),
        (TaskStatus::Completed, StatusRole::Done),
        (TaskStatus::Archived, StatusRole::Archived),
    ];

    for (status, role) in expected {
        assert_eq!(
            workflow.status_definition(status).expect("status definition").role,
            role,
            "状态 {status:?} 必须绑定角色 {role:?}"
        );
        assert_eq!(
            workflow.status_role(status),
            Some(role),
            "status_role 查询必须返回状态 {status:?} 的角色 {role:?}"
        );
    }

    let mut roles: Vec<StatusRole> = expected.iter().map(|(_, role)| *role).collect();
    let total = roles.len();
    roles.sort_unstable_by_key(|role| format!("{role:?}"));
    roles.dedup();
    assert_eq!(roles.len(), total, "内置状态绑定的角色必须互异");

    assert!(
        !expected.iter().any(|(_, role)| *role == StatusRole::Custom),
        "Custom 角色必须独立于内置引擎角色，不被任何内置状态使用"
    );
}

#[test]
fn status_role_lookup_resolves_known_role() {
    let workflow = &DEV_LIFECYCLE_WORKFLOW;

    assert_eq!(workflow.status_role(TaskStatus::Running), Some(StatusRole::Executing));
    assert_eq!(workflow.status_role(TaskStatus::Pool), Some(StatusRole::Backlog));
    assert_eq!(workflow.status_role(TaskStatus::Archived), Some(StatusRole::Archived));

    let custom = StatusRole::Custom;
    assert_eq!(custom, StatusRole::Custom);
    assert_ne!(custom, StatusRole::Executing);
}

#[test]
fn role_derived_scheduling_semantics_match_builtin_flags() {
    let workflow = &DEV_LIFECYCLE_WORKFLOW;

    for definition in workflow.statuses.iter() {
        let status = definition.status;
        assert_eq!(
            workflow.role_occupies_execution_slot(status),
            definition.occupies_execution_slot,
            "状态 {status:?} 的角色派生占槽判定必须与布尔字段一致",
        );
        assert_eq!(
            workflow.role_is_scheduling_backlog(status),
            definition.is_scheduling_backlog,
            "状态 {status:?} 的角色派生调度积压判定必须与布尔字段一致",
        );
    }

    for definition in workflow.statuses.iter() {
        let status = definition.status;
        let expected_retry = workflow.status_role(status) == Some(StatusRole::Failed);
        assert_eq!(
            workflow.role_is_retry_candidate(status),
            expected_retry,
            "状态 {status:?} 的可重试判定必须由 Failed 角色推导",
        );
    }
    assert!(workflow.role_is_retry_candidate(TaskStatus::Failed));
    assert!(!workflow.role_is_retry_candidate(TaskStatus::Running));

    for definition in workflow.statuses.iter() {
        let status = definition.status;
        let expected_timeout = workflow.status_role(status) == Some(StatusRole::Executing);
        assert_eq!(
            workflow.role_is_timeout_monitored(status),
            expected_timeout,
            "状态 {status:?} 的超时监控判定必须由 Executing 角色推导",
        );
    }
    assert!(workflow.role_is_timeout_monitored(TaskStatus::Running));

    assert!(workflow.role_occupies_execution_slot(TaskStatus::Running));
    assert!(!workflow.role_occupies_execution_slot(TaskStatus::Pool));

    assert!(workflow.role_is_scheduling_backlog(TaskStatus::Pool));
    assert!(workflow.role_is_scheduling_backlog(TaskStatus::Pending));
    assert!(!workflow.role_is_scheduling_backlog(TaskStatus::Running));
}

#[test]
fn registered_workflow_ids_are_unique_and_documented() {
    let workflows = all_task_workflows();

    assert!(!workflows.is_empty(), "必须至少注册一个工作流");

    let mut ids: Vec<&str> = workflows.iter().map(|workflow| workflow.id()).collect();
    let total = ids.len();
    ids.sort_unstable();
    ids.dedup();
    assert_eq!(ids.len(), total, "工作流 id 必须唯一");

    assert!(
        workflows.iter().any(|workflow| workflow.id() == DEFAULT_TASK_WORKFLOW_ID),
        "默认工作流 {DEFAULT_TASK_WORKFLOW_ID} 必须在注册表中"
    );
    let default = task_workflow_by_id(DEFAULT_TASK_WORKFLOW_ID).expect("默认工作流可解析");
    assert_eq!(default.id(), DEFAULT_TASK_WORKFLOW_ID);

    for workflow in workflows {
        let resolved = task_workflow_by_id(workflow.id())
            .unwrap_or_else(|| panic!("注册工作流 {} 必须能按 id 解析", workflow.id()));
        assert_eq!(resolved.id(), workflow.id());

        assert!(!workflow.statuses().is_empty(), "工作流 {} 必须包含状态", workflow.id());
        let mut keys: Vec<&str> = Vec::with_capacity(workflow.statuses().len());
        for definition in workflow.statuses() {
            assert_eq!(
                TaskStatus::parse_key(&definition.key),
                Some(definition.status),
                "工作流 {} 的状态 key {} 必须可解析为对应枚举",
                workflow.id(),
                definition.key
            );
            assert_eq!(
                definition.key,
                definition.status.to_string_key(),
                "工作流 {} 的状态 key 必须与枚举 to_string_key 一致",
                workflow.id()
            );
            if workflow.id() == DEFAULT_TASK_WORKFLOW_ID {
                assert_eq!(
                    definition.label,
                    definition.status.label(),
                    "默认工作流 {} 的状态 label 必须与枚举 label 一致",
                    workflow.id()
                );
            }
            assert_eq!(
                definition.is_terminal,
                definition.next.is_none(),
                "工作流 {} 状态 {:?} 的终态标记必须与 next 是否为 None 对齐",
                workflow.id(),
                definition.status
            );
            keys.push(&definition.key);
        }
        let key_total = keys.len();
        keys.sort_unstable();
        keys.dedup();
        assert_eq!(keys.len(), key_total, "工作流 {} 的状态 key 必须唯一", workflow.id());

        for definition in workflow.statuses() {
            if let Some(next) = definition.next {
                assert!(
                    workflow.status_definition(next).is_some(),
                    "工作流 {} 状态 {:?} 的 next {:?} 必须在工作流内定义",
                    workflow.id(),
                    definition.status,
                    next
                );
            }
        }
    }
}

#[test]
fn industry_presets_are_registered_with_business_labels() {
    let content = task_workflow_by_id("content_publishing").expect("内容发布预设必须可按 id 解析");
    assert_eq!(content.label(), "内容创作与多平台发布");
    assert!(content.statuses().iter().any(|definition| definition.label == "多平台发布"));
    assert_eq!(
        content.status_role(TaskStatus::Custom("content_publishing")),
        Some(StatusRole::Merging)
    );
    assert_eq!(
        content.next_status(TaskStatus::Custom("content_publishing")),
        Some(TaskStatus::Custom("content_published"))
    );

    let workflow_ids: Vec<String> =
        all_task_workflows().into_iter().map(|workflow| workflow.id).collect();
    for id in
        ["content_publishing", "marketing_campaign", "customer_support", "recruiting_pipeline"]
    {
        assert!(workflow_ids.iter().any(|workflow_id| workflow_id == id), "缺少行业预设 {id}");
    }
}

#[test]
fn default_status_entrypoint_and_builtin_list_expose_stable_order() {
    let default_statuses = default_task_workflow_statuses();
    assert_eq!(default_statuses, DEV_LIFECYCLE_WORKFLOW.statuses);

    let workflows = builtin_task_workflows();
    assert_eq!(workflows.first().map(|workflow| workflow.id), Some(DEFAULT_TASK_WORKFLOW_ID));
    assert_eq!(
        workflows.iter().map(|workflow| workflow.id).collect::<Vec<_>>(),
        vec![
            "generic_task",
            "dev_lifecycle",
            "content_publishing",
            "marketing_campaign",
            "customer_support",
            "recruiting_pipeline",
        ]
    );
}

#[test]
fn gateway_snapshot_preserves_step_order_and_progress_categories() {
    let workflow = TaskWorkflow::from(&DEV_LIFECYCLE_WORKFLOW);
    let snapshot = task_workflow_snapshot_for_gateway(&workflow);
    let lifecycle = crate::workflow::registry::lifecycle_dto_from_task_workflow(workflow, false);
    assert_eq!(snapshot, vw_api_task::TaskPoolWorkflowSnapshotDto::from(lifecycle));
    assert_eq!(snapshot.initial_status_key, "pool");
    assert_eq!(snapshot.steps.iter().map(|step| step.status_key.as_str()).collect::<Vec<_>>(),
        snapshot.statuses.iter().map(|status| status.key.as_str()).collect::<Vec<_>>());
    assert_eq!(snapshot.statuses.iter().find(|status| status.key == "completed").unwrap().category,
        vw_api_task::TaskPoolWorkflowStatusCategoryDto::Done);
    assert_eq!(snapshot.statuses.iter().find(|status| status.key == "archived").unwrap().category,
        vw_api_task::TaskPoolWorkflowStatusCategoryDto::Closed);
}

#[test]
fn task_pool_schedule_desktop_default_matches_generic_lifecycle() {
    let workflow = default_task_workflow();
    assert_eq!(workflow.id, "generic_task");
    assert_eq!(workflow.next_status(TaskStatus::Running), Some(TaskStatus::Completed));
    assert!(workflow.status_definition(TaskStatus::Completed).unwrap().is_terminal);
    assert_eq!(TaskStatus::all().len(), 9);
    assert_eq!(
        task_workflow_by_id("dev_lifecycle").unwrap().next_status(TaskStatus::Running),
        Some(TaskStatus::CodeComplete)
    );
}

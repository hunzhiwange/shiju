//! 目标引擎的持久化、步骤选择、提示构造与停滞检测测试。
//! 未知状态字符串应回退到 Pending，保持旧状态文件可读取。
//!
//! 定向运行：
//! ```bash
//! python3 scripts/cargo_slot.py cargo test -p goal-engine --lib engine::tests
//! ```

use super::*;

#[allow(dead_code)]
mod cases {
    use super::*;

    use tempfile::TempDir;

    /// 高优先级目标包含已完成和待执行步骤，另有一个中优先级目标。
    fn sample_goal_state() -> GoalState {
        GoalState {
            goals: vec![
                Goal {
                    id: "g1".into(),
                    description: "Build automation platform".into(),
                    status: GoalStatus::InProgress,
                    priority: GoalPriority::High,
                    created_at: "2026-01-01T00:00:00Z".into(),
                    updated_at: "2026-01-01T00:00:00Z".into(),
                    steps: vec![
                        Step {
                            id: "s1".into(),
                            description: "Research tools".into(),
                            status: StepStatus::Completed,
                            result: Some("Found 3 tools".into()),
                            attempts: 1,
                        },
                        Step {
                            id: "s2".into(),
                            description: "Setup environment".into(),
                            status: StepStatus::Pending,
                            result: None,
                            attempts: 0,
                        },
                        Step {
                            id: "s3".into(),
                            description: "Write code".into(),
                            status: StepStatus::Pending,
                            result: None,
                            attempts: 0,
                        },
                    ],
                    context: "Using Python + Selenium".into(),
                    last_error: None,
                },
                Goal {
                    id: "g2".into(),
                    description: "Learn Rust".into(),
                    status: GoalStatus::InProgress,
                    priority: GoalPriority::Medium,
                    created_at: "2026-01-02T00:00:00Z".into(),
                    updated_at: "2026-01-02T00:00:00Z".into(),
                    steps: vec![Step {
                        id: "s1".into(),
                        description: "Read the book".into(),
                        status: StepStatus::Pending,
                        result: None,
                        attempts: 0,
                    }],
                    context: String::new(),
                    last_error: None,
                },
            ],
        }
    }

    /// 测试 GoalState 的 JSON 序列化/反序列化完整流程
    #[test]
    fn goal_state_serde_roundtrip() {
        let state = sample_goal_state();
        let json = serde_json::to_string_pretty(&state).unwrap();
        let parsed: GoalState = serde_json::from_str(&json).unwrap();
        assert_eq!(parsed.goals.len(), 2);
        assert_eq!(parsed.goals[0].steps.len(), 3);
        assert_eq!(parsed.goals[0].steps[0].status, StepStatus::Completed);
    }

    /// 测试 select_next_actionable 选择最高优先级的可执行步骤
    #[test]
    fn select_next_actionable_picks_highest_priority() {
        let state = sample_goal_state();
        let result = GoalEngine::select_next_actionable(&state);
        assert_eq!(result, Some((0, 1)));
    }

    /// 测试 select_next_actionable 跳过已耗尽重试次数的步骤
    #[test]
    fn select_next_actionable_skips_exhausted_steps() {
        let mut state = sample_goal_state();
        state.goals[0].steps[1].attempts = MAX_STEP_ATTEMPTS;
        let result = GoalEngine::select_next_actionable(&state);
        assert_eq!(result, Some((0, 2)));
    }

    /// 测试 select_next_actionable 跳过非进行中状态的目标
    #[test]
    fn select_next_actionable_skips_non_in_progress_goals() {
        let mut state = sample_goal_state();
        state.goals[0].status = GoalStatus::Completed;
        let result = GoalEngine::select_next_actionable(&state);
        assert_eq!(result, Some((1, 0)));
    }

    /// 测试 select_next_actionable 在无可执行步骤时返回 None
    #[test]
    fn select_next_actionable_returns_none_when_nothing_actionable() {
        let state = GoalState::default();
        assert!(GoalEngine::select_next_actionable(&state).is_none());
    }

    /// 测试 build_step_prompt 包含目标和步骤的关键信息
    #[test]
    fn build_step_prompt_includes_goal_and_step() {
        let state = sample_goal_state();
        let prompt = GoalEngine::build_step_prompt(&state.goals[0], &state.goals[0].steps[1]);
        assert!(prompt.contains("Build automation platform"));
        assert!(prompt.contains("Setup environment"));
        assert!(prompt.contains("Research tools"));
        assert!(prompt.contains("Using Python + Selenium"));
        assert!(!prompt.contains("WARNING"));
    }

    /// 测试 build_step_prompt 在重试场景下包含警告信息
    #[test]
    fn build_step_prompt_includes_retry_warning() {
        let mut state = sample_goal_state();
        state.goals[0].steps[1].attempts = 2;
        state.goals[0].last_error = Some("connection refused".into());
        let prompt = GoalEngine::build_step_prompt(&state.goals[0], &state.goals[0].steps[1]);
        assert!(prompt.contains("WARNING"));
        assert!(prompt.contains("2 time(s)"));
        assert!(prompt.contains("connection refused"));
    }

    /// 不含失败标志的输出判为成功。
    #[test]
    fn interpret_result_success() {
        assert!(GoalEngine::interpret_result("Successfully set up the environment"));
        assert!(GoalEngine::interpret_result("Done. All tasks completed."));
    }

    /// 含失败标志的输出判为失败。
    #[test]
    fn interpret_result_failure() {
        assert!(!GoalEngine::interpret_result("Failed to install package"));
        assert!(!GoalEngine::interpret_result("Error: connection timeout occurred"));
        assert!(!GoalEngine::interpret_result("Unable to find the resource"));
        assert!(!GoalEngine::interpret_result("cannot open file"));
        assert!(!GoalEngine::interpret_result("Fatal: repository not found"));
    }

    /// 测试目标状态的文件持久化完整流程
    #[tokio::test]
    async fn load_save_state_roundtrip() {
        let tmp = TempDir::new().unwrap();
        let engine = GoalEngine::new(tmp.path());

        let empty = engine.load_state().await.unwrap();
        assert!(empty.goals.is_empty());

        let state = sample_goal_state();
        engine.save_state(&state).await.unwrap();
        let loaded = engine.load_state().await.unwrap();
        assert_eq!(loaded.goals.len(), 2);
        assert_eq!(loaded.goals[0].id, "g1");
        assert_eq!(loaded.goals[1].priority, GoalPriority::Medium);
    }

    /// 测试目标优先级的排序关系
    #[test]
    fn priority_ordering() {
        assert!(GoalPriority::Critical > GoalPriority::High);
        assert!(GoalPriority::High > GoalPriority::Medium);
        assert!(GoalPriority::Medium > GoalPriority::Low);
    }

    /// 测试 GoalStatus 的默认值为 Pending
    #[test]
    fn goal_status_default_is_pending() {
        assert_eq!(GoalStatus::default(), GoalStatus::Pending);
    }

    /// 测试 StepStatus 的默认值为 Pending
    #[test]
    fn step_status_default_is_pending() {
        assert_eq!(StepStatus::default(), StepStatus::Pending);
    }

    /// 测试 find_stalled_goals 检测包含耗尽步骤的目标
    #[test]
    fn find_stalled_goals_detects_exhausted_steps() {
        let state = GoalState {
            goals: vec![Goal {
                id: "g1".into(),
                description: "Stalled goal".into(),
                status: GoalStatus::InProgress,
                priority: GoalPriority::High,
                created_at: String::new(),
                updated_at: String::new(),
                steps: vec![
                    Step {
                        id: "s1".into(),
                        description: "Done step".into(),
                        status: StepStatus::Completed,
                        result: Some("ok".into()),
                        attempts: 1,
                    },
                    Step {
                        id: "s2".into(),
                        description: "Exhausted step".into(),
                        status: StepStatus::Pending,
                        result: None,
                        attempts: 3, // 已达到 MAX_STEP_ATTEMPTS
                    },
                ],
                context: String::new(),
                last_error: Some("step failed 3 times".into()),
            }],
        };

        let stalled = GoalEngine::find_stalled_goals(&state);
        assert_eq!(stalled, vec![0]);
    }

    /// 测试 find_stalled_goals 忽略有可执行步骤的目标
    #[test]
    fn find_stalled_goals_ignores_actionable_goals() {
        let state = sample_goal_state();
        let stalled = GoalEngine::find_stalled_goals(&state);
        assert!(stalled.is_empty());
    }

    /// 测试 find_stalled_goals 忽略已完成的目标
    #[test]
    fn find_stalled_goals_ignores_completed_goals() {
        let state = GoalState {
            goals: vec![Goal {
                id: "g1".into(),
                description: "Done".into(),
                status: GoalStatus::Completed,
                priority: GoalPriority::Medium,
                created_at: String::new(),
                updated_at: String::new(),
                steps: vec![Step {
                    id: "s1".into(),
                    description: "Only step".into(),
                    status: StepStatus::Completed,
                    result: Some("ok".into()),
                    attempts: 1,
                }],
                context: String::new(),
                last_error: None,
            }],
        };

        let stalled = GoalEngine::find_stalled_goals(&state);
        assert!(stalled.is_empty());
    }

    /// 测试 build_reflection_prompt 包含步骤摘要信息
    #[test]
    fn build_reflection_prompt_includes_step_summary() {
        let goal = Goal {
            id: "g1".into(),
            description: "Test reflection".into(),
            status: GoalStatus::InProgress,
            priority: GoalPriority::High,
            created_at: String::new(),
            updated_at: String::new(),
            steps: vec![
                Step {
                    id: "s1".into(),
                    description: "Completed step".into(),
                    status: StepStatus::Completed,
                    result: Some("worked".into()),
                    attempts: 1,
                },
                Step {
                    id: "s2".into(),
                    description: "Failed step".into(),
                    status: StepStatus::Pending,
                    result: None,
                    attempts: 3,
                },
            ],
            context: "some context".into(),
            last_error: Some("policy_denied".into()),
        };

        let prompt = GoalEngine::build_reflection_prompt(&goal);
        assert!(prompt.contains("[Goal Reflection]"));
        assert!(prompt.contains("Test reflection"));
        assert!(prompt.contains("[done] Completed step"));
        assert!(prompt.contains("[exhausted] Failed step"));
        assert!(prompt.contains("some context"));
        assert!(prompt.contains("policy_denied"));
        assert!(prompt.contains("memory_store"));
    }

    /// 测试 GoalStatus 反序列化所有有效变体
    #[test]
    fn goal_status_deserializes_all_valid_variants() {
        let cases = vec![
            ("\"pending\"", GoalStatus::Pending),
            ("\"in_progress\"", GoalStatus::InProgress),
            ("\"completed\"", GoalStatus::Completed),
            ("\"blocked\"", GoalStatus::Blocked),
            ("\"cancelled\"", GoalStatus::Cancelled),
        ];
        for (json_str, expected) in cases {
            let parsed: GoalStatus =
                serde_json::from_str(json_str).unwrap_or_else(|e| panic!("{json_str}: {e}"));
            assert_eq!(parsed, expected, "GoalStatus mismatch for {json_str}");
        }
    }

    /// 未知目标状态（含大小写错误、空字符串）回退到 Pending。
    #[test]
    fn goal_status_self_healing_unknown_variants() {
        for variant in &["\"unknown\"", "\"invalid\"", "\"PENDING\"", "\"IN_PROGRESS\"", "\"\""] {
            let parsed: GoalStatus =
                serde_json::from_str(variant).unwrap_or_else(|e| panic!("{variant}: {e}"));
            assert_eq!(parsed, GoalStatus::Pending);
        }
    }

    /// 测试 StepStatus 反序列化所有有效变体
    #[test]
    fn step_status_deserializes_all_valid_variants() {
        let cases = vec![
            ("\"pending\"", StepStatus::Pending),
            ("\"in_progress\"", StepStatus::InProgress),
            ("\"completed\"", StepStatus::Completed),
            ("\"failed\"", StepStatus::Failed),
            ("\"blocked\"", StepStatus::Blocked),
        ];
        for (json_str, expected) in cases {
            let parsed: StepStatus =
                serde_json::from_str(json_str).unwrap_or_else(|e| panic!("{json_str}: {e}"));
            assert_eq!(parsed, expected, "StepStatus mismatch for {json_str}");
        }
    }

    /// 未知步骤状态（含大小写错误、空字符串）回退到 Pending。
    #[test]
    fn step_status_self_healing_unknown_variants() {
        for variant in &["\"unknown\"", "\"done\"", "\"FAILED\"", "\"\""] {
            let parsed: StepStatus =
                serde_json::from_str(variant).unwrap_or_else(|e| panic!("{variant}: {e}"));
            assert_eq!(parsed, StepStatus::Pending);
        }
    }

    /// 状态字段无效时仍可读取完整目标，并回退到 Pending。
    #[test]
    fn goal_status_self_healing_in_full_goal_json() {
        let json = r#"{"id":"g1","description":"test","status":"totally_bogus","steps":[]}"#;
        let goal: Goal = serde_json::from_str(json).unwrap();
        assert_eq!(goal.status, GoalStatus::Pending);
    }

    /// 空步骤列表不构成停滞。
    #[test]
    fn find_stalled_goals_empty_steps_not_stalled() {
        let state = GoalState {
            goals: vec![Goal {
                id: "g1".into(),
                description: "No steps".into(),
                status: GoalStatus::InProgress,
                priority: GoalPriority::High,
                created_at: String::new(),
                updated_at: String::new(),
                steps: vec![],
                context: String::new(),
                last_error: None,
            }],
        };
        assert!(GoalEngine::find_stalled_goals(&state).is_empty());
    }

    /// 测试 find_stalled_goals 检测多个停滞目标
    #[test]
    fn find_stalled_goals_multiple_stalled() {
        let stalled_goal = |id: &str| Goal {
            id: id.into(),
            description: format!("Stalled {id}"),
            status: GoalStatus::InProgress,
            priority: GoalPriority::Medium,
            created_at: String::new(),
            updated_at: String::new(),
            steps: vec![Step {
                id: "s1".into(),
                description: "Exhausted".into(),
                status: StepStatus::Pending,
                result: None,
                attempts: MAX_STEP_ATTEMPTS,
            }],
            context: String::new(),
            last_error: None,
        };
        let state =
            GoalState { goals: vec![stalled_goal("g1"), stalled_goal("g2"), stalled_goal("g3")] };
        assert_eq!(GoalEngine::find_stalled_goals(&state), vec![0, 1, 2]);
    }

    /// 步骤已全部完成但目标状态未更新时，仍需反思收敛。
    #[test]
    fn find_stalled_goals_all_steps_completed_is_stalled() {
        let state = GoalState {
            goals: vec![Goal {
                id: "g1".into(),
                description: "All done but still in-progress".into(),
                status: GoalStatus::InProgress,
                priority: GoalPriority::High,
                created_at: String::new(),
                updated_at: String::new(),
                steps: vec![
                    Step {
                        id: "s1".into(),
                        description: "Done".into(),
                        status: StepStatus::Completed,
                        result: Some("ok".into()),
                        attempts: 1,
                    },
                    Step {
                        id: "s2".into(),
                        description: "Also done".into(),
                        status: StepStatus::Completed,
                        result: Some("ok".into()),
                        attempts: 1,
                    },
                ],
                context: String::new(),
                last_error: None,
            }],
        };
        assert_eq!(GoalEngine::find_stalled_goals(&state), vec![0]);
    }

    /// 测试 find_stalled_goals 处理已完成步骤和阻塞步骤混合的情况
    #[test]
    fn find_stalled_goals_mix_completed_and_blocked_steps() {
        let state = GoalState {
            goals: vec![Goal {
                id: "g1".into(),
                description: "Mixed".into(),
                status: GoalStatus::InProgress,
                priority: GoalPriority::High,
                created_at: String::new(),
                updated_at: String::new(),
                steps: vec![
                    Step {
                        id: "s1".into(),
                        description: "Done".into(),
                        status: StepStatus::Completed,
                        result: Some("ok".into()),
                        attempts: 1,
                    },
                    Step {
                        id: "s2".into(),
                        description: "Blocked".into(),
                        status: StepStatus::Blocked,
                        result: None,
                        attempts: 0,
                    },
                ],
                context: String::new(),
                last_error: None,
            }],
        };
        assert_eq!(GoalEngine::find_stalled_goals(&state), vec![0]);
    }

    /// 测试 build_reflection_prompt 在空上下文时省略该段落
    #[test]
    fn build_reflection_prompt_empty_context_omits_section() {
        let goal = Goal {
            id: "g1".into(),
            description: "Empty context".into(),
            status: GoalStatus::InProgress,
            priority: GoalPriority::High,
            created_at: String::new(),
            updated_at: String::new(),
            steps: vec![Step {
                id: "s1".into(),
                description: "Step".into(),
                status: StepStatus::Completed,
                result: Some("ok".into()),
                attempts: 1,
            }],
            context: String::new(),
            last_error: None,
        };
        let prompt = GoalEngine::build_reflection_prompt(&goal);
        assert!(!prompt.contains("Accumulated context"));
    }

    /// 测试 build_reflection_prompt 在无最后错误时省略该段落
    #[test]
    fn build_reflection_prompt_no_last_error_omits_section() {
        let goal = Goal {
            id: "g1".into(),
            description: "No error".into(),
            status: GoalStatus::InProgress,
            priority: GoalPriority::High,
            created_at: String::new(),
            updated_at: String::new(),
            steps: vec![Step {
                id: "s1".into(),
                description: "Step".into(),
                status: StepStatus::Completed,
                result: Some("ok".into()),
                attempts: 1,
            }],
            context: "some ctx".into(),
            last_error: None,
        };
        let prompt = GoalEngine::build_reflection_prompt(&goal);
        assert!(!prompt.contains("Last error"));
    }

    /// 测试 build_reflection_prompt 在所有步骤完成时的标记
    #[test]
    fn build_reflection_prompt_all_done_tags() {
        let goal = Goal {
            id: "g1".into(),
            description: "All done".into(),
            status: GoalStatus::InProgress,
            priority: GoalPriority::High,
            created_at: String::new(),
            updated_at: String::new(),
            steps: vec![
                Step {
                    id: "s1".into(),
                    description: "First".into(),
                    status: StepStatus::Completed,
                    result: Some("ok".into()),
                    attempts: 1,
                },
                Step {
                    id: "s2".into(),
                    description: "Second".into(),
                    status: StepStatus::Completed,
                    result: Some("ok".into()),
                    attempts: 1,
                },
            ],
            context: String::new(),
            last_error: None,
        };
        let prompt = GoalEngine::build_reflection_prompt(&goal);
        assert!(prompt.contains("[done] First"));
        assert!(prompt.contains("[done] Second"));
        assert!(!prompt.contains("[exhausted]"));
        assert!(!prompt.contains("[blocked]"));
    }

    /// 测试 GoalPriority 的完整比较关系
    #[test]
    fn priority_all_comparisons() {
        assert!(GoalPriority::Critical > GoalPriority::High);
        assert!(GoalPriority::High > GoalPriority::Medium);
        assert!(GoalPriority::Medium > GoalPriority::Low);
        assert!(GoalPriority::Low < GoalPriority::Critical);
    }

    /// 测试 GoalPriority 所有变体的序列化/反序列化完整流程
    #[test]
    fn priority_serde_roundtrip_all_variants() {
        for priority in
            &[GoalPriority::Low, GoalPriority::Medium, GoalPriority::High, GoalPriority::Critical]
        {
            let json = serde_json::to_string(priority).unwrap();
            let parsed: GoalPriority = serde_json::from_str(&json).unwrap();
            assert_eq!(*priority, parsed);
        }
    }

    #[tokio::test]
    async fn load_state_empty_file_returns_default_state() {
        let tmp = TempDir::new().unwrap();
        let state_dir = tmp.path().join("state");
        tokio::fs::create_dir_all(&state_dir).await.unwrap();
        tokio::fs::write(state_dir.join("goals.json"), "").await.unwrap();

        let engine = GoalEngine::new(tmp.path());
        let state = engine.load_state().await.unwrap();

        assert!(state.goals.is_empty());
    }

    #[tokio::test]
    async fn load_state_invalid_json_returns_error() {
        let tmp = TempDir::new().unwrap();
        let state_dir = tmp.path().join("state");
        tokio::fs::create_dir_all(&state_dir).await.unwrap();
        tokio::fs::write(state_dir.join("goals.json"), "{not json").await.unwrap();

        let engine = GoalEngine::new(tmp.path());
        let error = engine.load_state().await.unwrap_err();

        assert!(error.to_string().contains("key must be a string"));
    }

    #[test]
    fn select_next_actionable_keeps_first_goal_on_equal_priority() {
        let mut state = sample_goal_state();
        state.goals[0].priority = GoalPriority::High;
        state.goals[1].priority = GoalPriority::High;

        assert_eq!(GoalEngine::select_next_actionable(&state), Some((0, 1)));
    }

    #[test]
    fn select_next_actionable_ignores_non_pending_steps() {
        let state = GoalState {
            goals: vec![Goal {
                id: "g1".into(),
                description: "No pending work".into(),
                status: GoalStatus::InProgress,
                priority: GoalPriority::Critical,
                created_at: String::new(),
                updated_at: String::new(),
                steps: vec![
                    Step {
                        id: "s1".into(),
                        description: "Running".into(),
                        status: StepStatus::InProgress,
                        result: None,
                        attempts: 0,
                    },
                    Step {
                        id: "s2".into(),
                        description: "Failed".into(),
                        status: StepStatus::Failed,
                        result: None,
                        attempts: 0,
                    },
                ],
                context: String::new(),
                last_error: None,
            }],
        };

        assert_eq!(GoalEngine::select_next_actionable(&state), None);
    }

    #[test]
    fn build_step_prompt_uses_no_result_for_completed_step_without_result() {
        let goal = Goal {
            id: "g1".into(),
            description: "Handle missing result".into(),
            status: GoalStatus::InProgress,
            priority: GoalPriority::Medium,
            created_at: String::new(),
            updated_at: String::new(),
            steps: vec![
                Step {
                    id: "s1".into(),
                    description: "Already done".into(),
                    status: StepStatus::Completed,
                    result: None,
                    attempts: 1,
                },
                Step {
                    id: "s2".into(),
                    description: "Continue".into(),
                    status: StepStatus::Pending,
                    result: None,
                    attempts: 0,
                },
            ],
            context: String::new(),
            last_error: None,
        };

        let prompt = GoalEngine::build_step_prompt(&goal, &goal.steps[1]);

        assert!(prompt.contains("- [done] Already done: (no result)"));
        assert!(!prompt.contains("Context so far"));
    }

    #[test]
    fn build_step_prompt_retry_without_last_error_uses_unknown() {
        let mut state = sample_goal_state();
        state.goals[0].steps[1].attempts = 1;
        state.goals[0].last_error = None;

        let prompt = GoalEngine::build_step_prompt(&state.goals[0], &state.goals[0].steps[1]);

        assert!(prompt.contains("Last error: unknown"));
    }

    #[test]
    fn interpret_result_is_case_insensitive_and_matches_all_indicators() {
        for output in [
            "FAILED TO create file",
            "Could not connect",
            "PANIC: unreachable",
            "The process CANNOT continue",
        ] {
            assert!(!GoalEngine::interpret_result(output), "{output}");
        }
        assert!(GoalEngine::interpret_result("No failure keywords here"));
    }

    #[test]
    fn max_step_attempts_exposes_retry_limit() {
        assert_eq!(GoalEngine::max_step_attempts(), MAX_STEP_ATTEMPTS);
    }

    #[test]
    fn build_reflection_prompt_tags_failed_blocked_pending_and_no_result() {
        let goal = Goal {
            id: "g1".into(),
            description: "Mixed tags".into(),
            status: GoalStatus::InProgress,
            priority: GoalPriority::Medium,
            created_at: String::new(),
            updated_at: String::new(),
            steps: vec![
                Step {
                    id: "s1".into(),
                    description: "Failed step".into(),
                    status: StepStatus::Failed,
                    result: Some("failed".into()),
                    attempts: 1,
                },
                Step {
                    id: "s2".into(),
                    description: "Blocked step".into(),
                    status: StepStatus::Blocked,
                    result: None,
                    attempts: 0,
                },
                Step {
                    id: "s3".into(),
                    description: "Fresh pending".into(),
                    status: StepStatus::Pending,
                    result: None,
                    attempts: 0,
                },
            ],
            context: String::new(),
            last_error: None,
        };

        let prompt = GoalEngine::build_reflection_prompt(&goal);

        assert!(prompt.contains("[blocked] Failed step: failed"));
        assert!(prompt.contains("[blocked] Blocked step: (no result)"));
        assert!(prompt.contains("[pending] Fresh pending: (no result)"));
    }
}

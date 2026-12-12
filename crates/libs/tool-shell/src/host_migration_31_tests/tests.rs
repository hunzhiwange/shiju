use super::*;

#[allow(dead_code)]
mod cases {
    use super::*;

    use config_security::{AuditConfig, SyscallAnomalyConfig};
    use agent_runtime::native::NativeRuntime;
    use runtime_types::RuntimeAdapter;
    use agent_security::{
        AutonomyLevel, SecurityPolicy, ShellRedirectPolicy,
    };
    use tempfile::TempDir;
    use syscall_anomaly::SyscallAnomalyDetector;

    fn test_security(autonomy: AutonomyLevel) -> Arc<SecurityPolicy> {
        Arc::new(SecurityPolicy {
            autonomy,
            workspace_dir: std::env::temp_dir(),
            ..SecurityPolicy::default()
        })
    }

    #[tokio::test]
    async fn shell_call_preserves_real_exit_code_without_parsing_output() {
        let context = Arc::new(ToolUseContext::new(
            uuid::Uuid::new_v4().to_string(),
            Some(std::env::temp_dir().to_string_lossy().to_string()),
        ));
        scope_tool_use_context(context, async {
        for (command, expected) in
            [("grep '[' missing-recovery-fixture", 2), ("echo exit_code=2", 0)]
        {
            let security = Arc::new(SecurityPolicy {
                autonomy: AutonomyLevel::Full,
                workspace_only: false,
                workspace_dir: std::env::temp_dir(),
                ..SecurityPolicy::default()
            });
            let tool = ShellTool::new(security, test_runtime());
            let result = tool.call(json!({ "command": command, "description": "verify process status", "approved": true })).await.unwrap();
            assert_eq!(result.data["exit_code"], expected, "{:?}", result.data);
            assert_eq!(result.render_metadata()["exit_code"], expected);
            assert_eq!(result.is_success(), expected == 0);
        }
        let tool = ShellTool::new(test_security(AutonomyLevel::ReadOnly), test_runtime());
        let result = tool
            .call(json!({ "command": "touch denied", "description": "verify denied operation" }))
            .await
            .unwrap();
        assert!(!result.is_success());
        assert!(result.data.get("exit_code").is_none());
        assert!(result.render_metadata().get("exit_code").is_none());
        }).await
    }

    #[test]
    fn workspace_scope_does_not_select_a_platform_sandbox() {
        let tool = ShellTool::new(test_security(AutonomyLevel::Full), test_runtime());
        assert!(tool.docker_sandbox.is_none());
    }

    fn test_security_with_redirect_policy(
        autonomy: AutonomyLevel,
        shell_redirect_policy: ShellRedirectPolicy,
    ) -> Arc<SecurityPolicy> {
        Arc::new(SecurityPolicy {
            autonomy,
            workspace_dir: std::env::temp_dir(),
            shell_redirect_policy,
            ..SecurityPolicy::default()
        })
    }

    fn test_runtime() -> Arc<dyn RuntimeAdapter> {
        Arc::new(NativeRuntime::new())
    }

    fn test_syscall_detector(tmp: &TempDir) -> Arc<SyscallAnomalyDetector> {
        let log_path = tmp.path().join("shell-syscall-anomalies.log");
        let cfg = SyscallAnomalyConfig {
            enabled: true,
            alert_on_unknown_syscall: true,
            baseline_syscalls: vec!["read".into(), "write".into()],
            log_path: log_path.to_string_lossy().to_string(),
            alert_cooldown_secs: 1,
            max_alerts_per_minute: 50,
            ..SyscallAnomalyConfig::default()
        };
        let audit = AuditConfig { enabled: false, ..AuditConfig::default() };
        Arc::new(SyscallAnomalyDetector::new(cfg, tmp.path(), audit))
    }

    #[test]
    fn shell_tool_name() {
        let tool = ShellTool::new(test_security(AutonomyLevel::Supervised), test_runtime());
        assert_eq!(tool.name(), "shell");
    }

    #[test]
    fn shell_tool_spec_uses_bash_id() {
        let tool = ShellTool::new(test_security(AutonomyLevel::Supervised), test_runtime());
        let spec = tool.spec();

        assert_eq!(spec.id, "bash");
        assert!(spec.aliases.iter().any(|alias| alias == "shell"));
    }

    #[test]
    fn shell_tool_description() {
        let tool = ShellTool::new(test_security(AutonomyLevel::Supervised), test_runtime());
        assert!(!tool.description().is_empty());
    }

    #[test]
    fn shell_tool_schema_has_command() {
        let tool = ShellTool::new(test_security(AutonomyLevel::Supervised), test_runtime());
        let schema = tool.parameters_schema();
        assert!(schema["properties"]["command"].is_object());
        assert!(schema["properties"]["description"].is_object());
        assert!(schema["properties"]["timeout"].is_object());
        assert!(schema["properties"]["workdir"].is_object());
        assert!(
            schema["required"]
                .as_array()
                .expect("schema required field should be an array")
                .contains(&json!("command"))
        );
        assert!(
            schema["required"]
                .as_array()
                .expect("schema required field should be an array")
                .contains(&json!("description"))
        );
        assert!(schema["properties"]["approved"].is_object());
    }

    #[test]
    fn extract_command_argument_supports_aliases() {
        assert_eq!(
            extract_command_argument(&json!({"cmd": "echo from-cmd"})).as_deref(),
            Some("echo from-cmd")
        );
        assert_eq!(
            extract_command_argument(&json!({"script": "echo from-script"})).as_deref(),
            Some("echo from-script")
        );
        assert_eq!(
            extract_command_argument(&json!("echo from-string")).as_deref(),
            Some("echo from-string")
        );
    }

    #[test]
    fn shell_argument_helpers_trim_defaults_and_reject_invalid_timeouts() {
        assert_eq!(
            extract_description_argument(&json!({"description": "  inspect files  "})).as_deref(),
            Some("inspect files")
        );
        assert_eq!(extract_description_argument(&json!({"description": "  "})), None);
        assert_eq!(parse_timeout_ms(&json!({})).unwrap(), None);
        assert_eq!(parse_timeout_ms(&json!({"timeout": 17})).unwrap(), Some(17));
        assert!(
            parse_timeout_ms(&json!({"timeout": 0}))
                .unwrap_err()
                .to_string()
                .contains("greater than 0")
        );
        assert!(parse_timeout_ms(&json!({"timeout": -1})).is_err());
        assert!(parse_timeout_ms(&json!({"timeout": "17"})).is_err());
    }

    #[test]
    fn output_helpers_normalize_merge_and_append_notes_without_extra_blank_lines() {
        assert_eq!(normalize_line_endings("one\r\ntwo\rthree".into()), "one\ntwo\nthree");
        assert_eq!(merge_shell_output("", ""), "");
        assert_eq!(merge_shell_output("out\n", ""), "out\n");
        assert_eq!(merge_shell_output("", "err\n"), "err\n");
        assert_eq!(merge_shell_output("out", "err"), "out\nerr");
        assert_eq!(append_note(String::new(), "[note]"), "[note]");
        assert_eq!(append_note("output".into(), "[note]"), "output\n[note]");
        assert_eq!(append_note("output\n".into(), "[note]"), "output\n[note]");
    }

    #[test]
    fn interpretation_results_keep_semantic_success_and_error_details() {
        for interpretation in [
            ExitInterpretation::Success,
            ExitInterpretation::ConditionTrue,
            ExitInterpretation::DifferencesFound,
        ] {
            let result =
                tool_result_from_interpretation(interpretation, "stdout".into(), String::new());
            assert!(result.success);
            assert_eq!(result.output, "stdout");
            assert!(result.error.is_none());
        }

        for (interpretation, note) in [
            (ExitInterpretation::NoMatches, "[No matches found]"),
            (ExitInterpretation::PartialSuccess, "[Command completed with partial success]"),
            (ExitInterpretation::ConditionFalse, "[Condition evaluated to false]"),
        ] {
            let result =
                tool_result_from_interpretation(interpretation, String::new(), String::new());
            assert!(result.success);
            assert_eq!(result.output, note);
            assert!(result.error.is_none());
        }

        let without_stderr = tool_result_from_interpretation(
            ExitInterpretation::Error { message: "failed".into() },
            String::new(),
            String::new(),
        );
        assert!(!without_stderr.success);
        assert_eq!(without_stderr.error.as_deref(), Some("failed"));

        let with_stderr = tool_result_from_interpretation(
            ExitInterpretation::Error { message: "failed".into() },
            String::new(),
            "details".into(),
        );
        assert!(!with_stderr.success);
        assert_eq!(with_stderr.output, "details");
        assert_eq!(with_stderr.error.as_deref(), Some("failed: details"));
    }

    #[test]
    fn dedupe_paths_preserves_first_occurrence_order() {
        let paths = vec![
            PathBuf::from("/workspace"),
            PathBuf::from("/allowed"),
            PathBuf::from("/workspace"),
        ];

        assert_eq!(
            dedupe_paths(paths),
            vec![PathBuf::from("/workspace"), PathBuf::from("/allowed")]
        );
    }

    #[tokio::test]
    async fn shell_executes_allowed_command() {
        let context = Arc::new(ToolUseContext::new(
            uuid::Uuid::new_v4().to_string(),
            Some(std::env::temp_dir().to_string_lossy().to_string()),
        ));
        scope_tool_use_context(context, async {
            let tool = ShellTool::new(test_security(AutonomyLevel::Supervised), test_runtime());
            let result = tool
                .execute(json!({"command": "echo hello"}))
                .await
                .expect("echo command execution should succeed");
            assert!(result.success);
            assert!(result.output.trim().contains("hello"));
            assert!(result.error.is_none());
        })
        .await
    }

    #[tokio::test]
    async fn shell_executes_command_from_cmd_alias() {
        let context = Arc::new(ToolUseContext::new(
            uuid::Uuid::new_v4().to_string(),
            Some(std::env::temp_dir().to_string_lossy().to_string()),
        ));
        scope_tool_use_context(context, async {
            let tool = ShellTool::new(test_security(AutonomyLevel::Supervised), test_runtime());
            let result = tool
                .execute(json!({"cmd": "echo alias"}))
                .await
                .expect("cmd alias execution should succeed");
            assert!(result.success);
            assert!(result.output.trim().contains("alias"));
        })
        .await
    }

    #[tokio::test]
    async fn shell_workdir_blocks_external_absolute_path_without_allowlist() {
        let context = Arc::new(ToolUseContext::new(
            uuid::Uuid::new_v4().to_string(),
            Some(std::env::temp_dir().to_string_lossy().to_string()),
        ));
        scope_tool_use_context(context, async {
            let root = tempfile::tempdir().expect("temp root should be created");
            let workspace = root.path().join("workspace");
            let outside = root.path().join("outside");
            std::fs::create_dir_all(&workspace).expect("workspace should exist");
            std::fs::create_dir_all(&outside).expect("outside dir should exist");

            let security = Arc::new(SecurityPolicy {
                autonomy: AutonomyLevel::Full,
                workspace_dir: workspace,
                ..SecurityPolicy::default()
            });
            let tool = ShellTool::new(security, test_runtime());

            let result = tool
                .execute(json!({
                    "command": "pwd",
                    "description": "print current directory",
                    "workdir": outside.to_string_lossy().to_string()
                }))
                .await;

            let err = result.expect_err("external workdir must be rejected");
            assert!(
                err.to_string().contains("allowed_roots") || err.to_string().contains("workspace")
            );
        })
        .await
    }

    #[tokio::test]
    async fn shell_workdir_allows_absolute_path_in_allowed_roots() {
        let context = Arc::new(ToolUseContext::new(
            uuid::Uuid::new_v4().to_string(),
            Some(std::env::temp_dir().to_string_lossy().to_string()),
        ));
        scope_tool_use_context(context, async {
            let root = tempfile::tempdir().expect("temp root should be created");
            let workspace = root.path().join("workspace");
            let outside = root.path().join("outside");
            std::fs::create_dir_all(&workspace).expect("workspace should exist");
            std::fs::create_dir_all(&outside).expect("outside dir should exist");

            let security = Arc::new(SecurityPolicy {
                autonomy: AutonomyLevel::Full,
                workspace_dir: workspace,
                allowed_roots: vec![outside.clone()],
                ..SecurityPolicy::default()
            });
            let tool = ShellTool::new(security, test_runtime());

            let result = tool
                .execute(json!({
                    "command": "pwd",
                    "description": "print current directory",
                    "workdir": outside.to_string_lossy().to_string()
                }))
                .await
                .expect("allowed absolute workdir should succeed");

            assert!(result.success);
            assert!(result.output.contains(outside.to_string_lossy().as_ref()));
        })
        .await
    }

    #[tokio::test]
    async fn shell_blocks_disallowed_command() {
        let context = Arc::new(ToolUseContext::new(
            uuid::Uuid::new_v4().to_string(),
            Some(std::env::temp_dir().to_string_lossy().to_string()),
        ));
        scope_tool_use_context(context, async {
            let tool = ShellTool::new(test_security(AutonomyLevel::Supervised), test_runtime());
            let result = tool
                .execute(json!({"command": "rm -rf /"}))
                .await
                .expect("disallowed command execution should return a result");
            assert!(!result.success);
            let error = result.error.as_deref().unwrap_or("");
            assert!(error.contains("not allowed") || error.contains("high-risk"));
        })
        .await
    }

    #[tokio::test]
    async fn shell_allows_readonly_command_in_readonly_mode() {
        let context = Arc::new(ToolUseContext::new(
            uuid::Uuid::new_v4().to_string(),
            Some(std::env::temp_dir().to_string_lossy().to_string()),
        ));
        scope_tool_use_context(context, async {
            let tool = ShellTool::new(test_security(AutonomyLevel::ReadOnly), test_runtime());
            let result = tool
                .execute(json!({"command": "ls", "description": "list files"}))
                .await
                .expect("readonly command execution should return a result");
            assert!(result.success);
        })
        .await
    }

    #[tokio::test]
    async fn shell_blocks_non_readonly_command_in_readonly_mode() {
        let context = Arc::new(ToolUseContext::new(
            uuid::Uuid::new_v4().to_string(),
            Some(std::env::temp_dir().to_string_lossy().to_string()),
        ));
        scope_tool_use_context(context, async {
            let tool = ShellTool::new(test_security(AutonomyLevel::ReadOnly), test_runtime());
            let result = tool
                .execute(json!({"command": "touch created-by-test", "description": "create file"}))
                .await
                .expect("write command should return a result");
            assert!(!result.success);
            assert!(result.error.as_deref().unwrap_or("").contains("not allowed"));
        })
        .await
    }

    #[tokio::test]
    async fn shell_missing_command_param() {
        let context = Arc::new(ToolUseContext::new(
            uuid::Uuid::new_v4().to_string(),
            Some(std::env::temp_dir().to_string_lossy().to_string()),
        ));
        scope_tool_use_context(context, async {
            let tool = ShellTool::new(test_security(AutonomyLevel::Supervised), test_runtime());
            let result = tool.execute(json!({})).await;
            assert!(result.is_err());
            assert!(result.unwrap_err().to_string().contains("command"));
        })
        .await
    }

    #[tokio::test]
    async fn shell_wrong_type_param() {
        let context = Arc::new(ToolUseContext::new(
            uuid::Uuid::new_v4().to_string(),
            Some(std::env::temp_dir().to_string_lossy().to_string()),
        ));
        scope_tool_use_context(context, async {
            let tool = ShellTool::new(test_security(AutonomyLevel::Supervised), test_runtime());
            let result = tool.execute(json!({"command": 123})).await;
            assert!(result.is_err());
        })
        .await
    }

    #[tokio::test]
    async fn shell_captures_exit_code() {
        let context = Arc::new(ToolUseContext::new(
            uuid::Uuid::new_v4().to_string(),
            Some(std::env::temp_dir().to_string_lossy().to_string()),
        ));
        scope_tool_use_context(context, async {
            let tool = ShellTool::new(test_security(AutonomyLevel::Supervised), test_runtime());
            let result = tool
                .execute(json!({"command": "ls /nonexistent_dir_xyz"}))
                .await
                .expect("command with nonexistent path should return a result");
            assert!(!result.success);
        })
        .await
    }

    #[tokio::test]
    async fn shell_blocks_absolute_path_argument() {
        let context = Arc::new(ToolUseContext::new(
            uuid::Uuid::new_v4().to_string(),
            Some(std::env::temp_dir().to_string_lossy().to_string()),
        ));
        scope_tool_use_context(context, async {
            let tool = ShellTool::new(test_security(AutonomyLevel::Supervised), test_runtime());
            let result = tool
                .execute(json!({"command": "cat /etc/passwd"}))
                .await
                .expect("absolute path argument should be blocked");
            assert!(!result.success);
            assert!(result.error.as_deref().unwrap_or("").contains("Path blocked"));
        })
        .await
    }

    #[tokio::test]
    async fn shell_blocks_option_assignment_path_argument() {
        let context = Arc::new(ToolUseContext::new(
            uuid::Uuid::new_v4().to_string(),
            Some(std::env::temp_dir().to_string_lossy().to_string()),
        ));
        scope_tool_use_context(context, async {
            let tool = ShellTool::new(test_security(AutonomyLevel::Supervised), test_runtime());
            let result = tool
                .execute(json!({"command": "grep --file=/etc/passwd root ./src"}))
                .await
                .expect("option-assigned forbidden path should be blocked");
            assert!(!result.success);
            assert!(result.error.as_deref().unwrap_or("").contains("Path blocked"));
        })
        .await
    }

    #[tokio::test]
    async fn shell_blocks_short_option_attached_path_argument() {
        let context = Arc::new(ToolUseContext::new(
            uuid::Uuid::new_v4().to_string(),
            Some(std::env::temp_dir().to_string_lossy().to_string()),
        ));
        scope_tool_use_context(context, async {
            let tool = ShellTool::new(test_security(AutonomyLevel::Supervised), test_runtime());
            let result = tool
                .execute(json!({"command": "grep -f/etc/passwd root ./src"}))
                .await
                .expect("short option attached forbidden path should be blocked");
            assert!(!result.success);
            assert!(result.error.as_deref().unwrap_or("").contains("Path blocked"));
        })
        .await
    }

    #[tokio::test]
    async fn shell_blocks_tilde_user_path_argument() {
        let context = Arc::new(ToolUseContext::new(
            uuid::Uuid::new_v4().to_string(),
            Some(std::env::temp_dir().to_string_lossy().to_string()),
        ));
        scope_tool_use_context(context, async {
            let tool = ShellTool::new(test_security(AutonomyLevel::Supervised), test_runtime());
            let result = tool
                .execute(json!({"command": "cat ~root/.ssh/id_rsa"}))
                .await
                .expect("tilde-user path should be blocked");
            assert!(!result.success);
            assert!(result.error.as_deref().unwrap_or("").contains("Path blocked"));
        })
        .await
    }

    #[tokio::test]
    async fn shell_blocks_input_redirection_path_bypass() {
        let context = Arc::new(ToolUseContext::new(
            uuid::Uuid::new_v4().to_string(),
            Some(std::env::temp_dir().to_string_lossy().to_string()),
        ));
        scope_tool_use_context(context, async {
            let tool = ShellTool::new(test_security(AutonomyLevel::Supervised), test_runtime());
            let result = tool
                .execute(json!({"command": "cat </etc/passwd"}))
                .await
                .expect("input redirection bypass should be blocked");
            assert!(!result.success);
            assert!(result.error.as_deref().unwrap_or("").contains("not allowed"));
        })
        .await
    }

    #[tokio::test]
    async fn shell_strip_policy_allows_common_stderr_redirects() {
        let context = Arc::new(ToolUseContext::new(
            uuid::Uuid::new_v4().to_string(),
            Some(std::env::temp_dir().to_string_lossy().to_string()),
        ));
        scope_tool_use_context(context, async {
            let tool = ShellTool::new(
                test_security_with_redirect_policy(
                    AutonomyLevel::Supervised,
                    ShellRedirectPolicy::Strip,
                ),
                test_runtime(),
            );

            let merged = tool
                .execute(json!({"command": "echo redirect-ok 2>&1"}))
                .await
                .expect("2>&1 should be normalized under strip policy");
            assert!(merged.success);
            assert!(merged.output.contains("redirect-ok"));

            let devnull = tool
                .execute(json!({"command": "ls definitely_missing_shell_redirect 2>/dev/null"}))
                .await
                .expect("2>/dev/null should be normalized under strip policy");
            assert!(!devnull.success);
            assert!(
                devnull
                    .error
                    .as_deref()
                    .unwrap_or("")
                    .contains("definitely_missing_shell_redirect")
            );
        })
        .await
    }

    #[tokio::test]
    async fn shell_strip_policy_still_blocks_unsupported_redirects() {
        let context = Arc::new(ToolUseContext::new(
            uuid::Uuid::new_v4().to_string(),
            Some(std::env::temp_dir().to_string_lossy().to_string()),
        ));
        scope_tool_use_context(context, async {
            let tool = ShellTool::new(
                test_security_with_redirect_policy(
                    AutonomyLevel::Supervised,
                    ShellRedirectPolicy::Strip,
                ),
                test_runtime(),
            );
            let result = tool
                .execute(json!({"command": "echo blocked > out.txt"}))
                .await
                .expect("unsupported redirect should still be blocked");
            assert!(!result.success);
            assert!(result.error.as_deref().unwrap_or("").contains("not allowed"));
        })
        .await
    }

    #[tokio::test]
    async fn shell_allow_policy_executes_file_redirect() {
        let context = Arc::new(ToolUseContext::new(
            uuid::Uuid::new_v4().to_string(),
            Some(std::env::temp_dir().to_string_lossy().to_string()),
        ));
        scope_tool_use_context(context, async {
            let tmp = TempDir::new().unwrap();
            let output_path = tmp.path().join("allow-output.txt");
            let security = Arc::new(SecurityPolicy {
                autonomy: AutonomyLevel::Full,
                workspace_dir: tmp.path().to_path_buf(),
                allowed_commands: vec!["printf".into()],
                forbidden_paths: Vec::new(),
                require_approval_for_medium_risk: false,
                block_high_risk_commands: false,
                allow_unsafe_shell_patterns: true,
                shell_redirect_policy: ShellRedirectPolicy::Allow,
                ..SecurityPolicy::default()
            });
            let tool = ShellTool::new(security, test_runtime());
            let command = format!("printf redirected > {}", output_path.display());

            let result = tool
                .execute(json!({"command": command}))
                .await
                .expect("allow redirect command should execute");

            assert!(result.success, "{result:?}");
            assert_eq!(std::fs::read_to_string(output_path).unwrap(), "redirected");
        })
        .await
    }

    fn test_security_with_env_cmd() -> Arc<SecurityPolicy> {
        Arc::new(SecurityPolicy {
            autonomy: AutonomyLevel::Supervised,
            workspace_dir: std::env::temp_dir(),
            allowed_commands: vec!["env".into(), "echo".into()],
            ..SecurityPolicy::default()
        })
    }

    fn test_security_with_env_passthrough(vars: &[&str]) -> Arc<SecurityPolicy> {
        Arc::new(SecurityPolicy {
            autonomy: AutonomyLevel::Supervised,
            workspace_dir: std::env::temp_dir(),
            allowed_commands: vec!["env".into()],
            shell_env_passthrough: vars.iter().map(|v| (*v).to_string()).collect(),
            ..SecurityPolicy::default()
        })
    }

    struct EnvGuard {
        key: &'static str,
        original: Option<String>,
    }

    impl EnvGuard {
        fn set(key: &'static str, value: &str) -> Self {
            let original = std::env::var(key).ok();
            unsafe { std::env::set_var(key, value) };
            Self { key, original }
        }
    }

    impl Drop for EnvGuard {
        fn drop(&mut self) {
            match &self.original {
                Some(val) => unsafe { std::env::set_var(self.key, val) },
                None => unsafe { std::env::remove_var(self.key) },
            }
        }
    }

    #[tokio::test(flavor = "current_thread")]
    async fn shell_does_not_leak_api_key() {
        let context = Arc::new(ToolUseContext::new(
            uuid::Uuid::new_v4().to_string(),
            Some(std::env::temp_dir().to_string_lossy().to_string()),
        ));
        scope_tool_use_context(context, async {
            let _lock = global_env_lock().lock().await;
            let _g1 = EnvGuard::set("API_KEY", "sk-test-secret-12345");
            let _g2 = EnvGuard::set("VIBEWINDOW_API_KEY", "sk-test-secret-67890");

            let tool = ShellTool::new(test_security_with_env_cmd(), test_runtime());
            let result = tool
                .execute(json!({"command": "env"}))
                .await
                .expect("env command execution should succeed");
            assert!(result.success);
            assert!(
                !result.output.contains("sk-test-secret-12345"),
                "API_KEY leaked to shell command output"
            );
            assert!(
                !result.output.contains("sk-test-secret-67890"),
                "VIBEWINDOW_API_KEY leaked to shell command output"
            );
        })
        .await
    }

    #[tokio::test]
    async fn shell_preserves_path_and_home_for_env_command() {
        let context = Arc::new(ToolUseContext::new(
            uuid::Uuid::new_v4().to_string(),
            Some(std::env::temp_dir().to_string_lossy().to_string()),
        ));
        scope_tool_use_context(context, async {
            let tool = ShellTool::new(test_security_with_env_cmd(), test_runtime());

            let result =
                tool.execute(json!({"command": "env"})).await.expect("env command should succeed");
            assert!(result.success);
            assert!(
                result.output.contains("HOME="),
                "HOME should be available in shell environment"
            );
            assert!(
                result.output.contains("PATH="),
                "PATH should be available in shell environment"
            );
        })
        .await
    }

    #[tokio::test]
    async fn shell_blocks_plain_variable_expansion() {
        let context = Arc::new(ToolUseContext::new(
            uuid::Uuid::new_v4().to_string(),
            Some(std::env::temp_dir().to_string_lossy().to_string()),
        ));
        scope_tool_use_context(context, async {
            let tool = ShellTool::new(test_security_with_env_cmd(), test_runtime());
            let result = tool
                .execute(json!({"command": "echo $HOME"}))
                .await
                .expect("plain variable expansion should be blocked");
            assert!(!result.success);
            assert!(result.error.as_deref().unwrap_or("").contains("not allowed"));
        })
        .await
    }

    #[tokio::test(flavor = "current_thread")]
    async fn shell_allows_configured_env_passthrough() {
        let context = Arc::new(ToolUseContext::new(
            uuid::Uuid::new_v4().to_string(),
            Some(std::env::temp_dir().to_string_lossy().to_string()),
        ));
        scope_tool_use_context(context, async {
            let _lock = global_env_lock().lock().await;
            let _guard = EnvGuard::set("VIBEWINDOW_TEST_PASSTHROUGH", "db://unit-test");
            let tool = ShellTool::new(
                test_security_with_env_passthrough(&["VIBEWINDOW_TEST_PASSTHROUGH"]),
                test_runtime(),
            );

            let result = tool
                .execute(json!({"command": "env"}))
                .await
                .expect("env command execution should succeed");
            assert!(result.success);
            assert!(result.output.contains("VIBEWINDOW_TEST_PASSTHROUGH=db://unit-test"));
        })
        .await
    }

    #[test]
    fn invalid_shell_env_passthrough_names_are_filtered() {
        let security = SecurityPolicy {
            shell_env_passthrough: vec![
                "VALID_NAME".into(),
                "BAD-NAME".into(),
                "1NOPE".into(),
                "ALSO_VALID".into(),
            ],
            ..SecurityPolicy::default()
        };
        let vars = collect_allowed_shell_env_vars(&security);
        assert!(vars.contains(&"VALID_NAME".to_string()));
        assert!(vars.contains(&"ALSO_VALID".to_string()));
        assert!(!vars.contains(&"BAD-NAME".to_string()));
        assert!(!vars.contains(&"1NOPE".to_string()));
    }

    #[tokio::test(flavor = "current_thread")]
    async fn apply_allowed_shell_environment_injects_effective_path() {
        let context = Arc::new(ToolUseContext::new(
            uuid::Uuid::new_v4().to_string(),
            Some(std::env::temp_dir().to_string_lossy().to_string()),
        ));
        scope_tool_use_context(context, async {
            let _lock = global_env_lock().lock().await;
            let path_guard = EnvGuard::set("PATH", "/usr/bin:/bin");
            let expected = allowed_shell_env_value("PATH").expect("effective PATH should resolve");

            let security = test_security_with_env_cmd();
            let mut cmd = tokio::process::Command::new("env");
            apply_allowed_shell_environment(&mut cmd, &security);
            let output = cmd.output().await.expect("env command should execute");
            let stdout = String::from_utf8_lossy(&output.stdout);

            drop(path_guard);

            let path_line = stdout
                .lines()
                .find(|line| line.starts_with("PATH="))
                .expect("PATH should be present in command environment");
            assert_eq!(path_line, format!("PATH={expected}"));
        })
        .await
    }

    #[tokio::test]
    async fn shell_requires_approval_for_medium_risk_command() {
        let context = Arc::new(ToolUseContext::new(
            uuid::Uuid::new_v4().to_string(),
            Some(std::env::temp_dir().to_string_lossy().to_string()),
        ));
        scope_tool_use_context(context, async {
            let security = Arc::new(SecurityPolicy {
                autonomy: AutonomyLevel::Supervised,
                allowed_commands: vec!["touch".into()],
                workspace_dir: std::env::temp_dir(),
                ..SecurityPolicy::default()
            });

            let tool = ShellTool::new(security.clone(), test_runtime());

            let denied = tool
                .execute(json!({"command": "touch vibewindow_shell_approval_test"}))
                .await
                .expect("unapproved command should return a result");
            assert!(!denied.success);
            assert!(denied.error.as_deref().unwrap_or("").contains("explicit approval"));

            let allowed = tool
                .execute(json!({
                    "command": "touch vibewindow_shell_approval_test",
                    "approved": true
                }))
                .await
                .expect("approved command execution should succeed");
            assert!(allowed.success);

            let _ =
                tokio::fs::remove_file(std::env::temp_dir().join("vibewindow_shell_approval_test"))
                    .await;
        })
        .await
    }

    #[test]
    fn shell_initial_wait_defaults_to_thirty_seconds() {
        let tool = ShellTool::new(test_security(AutonomyLevel::Full), test_runtime());
        let args = tool.parse_args(&json!({"command": "echo ready"})).unwrap();
        assert_eq!(args.yield_time_ms, 30_000);
        assert_eq!(tool.parameters_schema()["properties"]["yield_time_ms"]["default"], 30_000);
    }

    #[test]
    fn shell_yield_rejects_out_of_range_values() {
        assert!(parse_yield_time_ms(&json!({"yield_time_ms": 249}), 30_000).is_err());
        assert!(parse_yield_time_ms(&json!({"yield_time_ms": 30001}), 30_000).is_err());
    }

    #[test]
    fn shell_safe_env_vars_excludes_secrets() {
        for var in SAFE_ENV_VARS {
            let lower = var.to_lowercase();
            assert!(
                !lower.contains("key") && !lower.contains("secret") && !lower.contains("token"),
                "SAFE_ENV_VARS must not include sensitive variable: {var}"
            );
        }
    }

    #[test]
    fn shell_safe_env_vars_includes_essentials() {
        assert!(SAFE_ENV_VARS.contains(&"PATH"), "PATH must be in safe env vars");
        assert!(SAFE_ENV_VARS.contains(&"HOME"), "HOME must be in safe env vars");
        assert!(SAFE_ENV_VARS.contains(&"TERM"), "TERM must be in safe env vars");
    }

    #[tokio::test]
    async fn shell_handles_nonexistent_command() {
        let context = Arc::new(ToolUseContext::new(
            uuid::Uuid::new_v4().to_string(),
            Some(std::env::temp_dir().to_string_lossy().to_string()),
        ));
        scope_tool_use_context(context, async {
            let security = Arc::new(SecurityPolicy {
                autonomy: AutonomyLevel::Full,
                workspace_dir: std::env::temp_dir(),
                ..SecurityPolicy::default()
            });
            let tool = ShellTool::new(security, test_runtime());
            let result =
                tool.execute(json!({"command": "nonexistent_binary_xyz_12345"})).await.unwrap();
            assert!(!result.success);
        })
        .await
    }

    #[tokio::test]
    async fn shell_captures_stderr_output() {
        let context = Arc::new(ToolUseContext::new(
            uuid::Uuid::new_v4().to_string(),
            Some(std::env::temp_dir().to_string_lossy().to_string()),
        ));
        scope_tool_use_context(context, async {
            let tool = ShellTool::new(test_security(AutonomyLevel::Full), test_runtime());
            let result = tool
                .execute(json!({
                    "command": "printf 'out\\r\\n'; printf 'err\\r\\n' >&2",
                    "description": "emit stdout and stderr"
                }))
                .await
                .unwrap();
            assert!(result.success);
            assert!(result.output.contains("out\n"));
            assert!(result.output.contains("err\n"));
            assert!(result.error.is_none());
        })
        .await
    }

    #[tokio::test]
    async fn shell_syscall_detector_writes_anomaly_log() {
        let context = Arc::new(ToolUseContext::new(
            uuid::Uuid::new_v4().to_string(),
            Some(std::env::temp_dir().to_string_lossy().to_string()),
        ));
        scope_tool_use_context(context, async {
            let tmp = tempfile::tempdir().expect("temp dir should be created");
            let log_path = tmp.path().join("shell-syscall-anomalies.log");
            let detector = test_syscall_detector(&tmp);
            let tool = ShellTool::new_with_syscall_detector(
                test_security(AutonomyLevel::Full),
                test_runtime(),
                Some(detector),
            );

            let result = tool
                .execute(json!({"command": "echo seccomp denied syscall=openat"}))
                .await
                .expect("command execution should return result");
            assert!(result.success);
            assert!(result.output.contains("openat"));

            let log = tokio::fs::read_to_string(&log_path)
                .await
                .expect("syscall anomaly log should be written");
            assert!(log.contains("\"kind\":\"unknown_syscall\""));
            assert!(log.contains("\"syscall\":\"openat\""));
        })
        .await
    }
}

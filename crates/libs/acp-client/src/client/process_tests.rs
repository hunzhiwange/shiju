//! 验证代理子进程启动、环境合并、错误包装与退出信息收集。
//!
//! 子进程与内存 I/O fixture 只暴露可观察的字节、退出状态和清理结果。

use std::collections::HashMap;
use std::path::PathBuf;
#[cfg(unix)]
use std::time::Instant;
use std::time::{SystemTime, UNIX_EPOCH};

use tokio::time::{Duration, sleep};

use crate::types::AcpAgentConfig;

use super::{AcpClient, AcpError, ProcessHandles};

#[cfg(all(
    target_os = "linux",
    target_env = "gnu",
    any(target_arch = "x86_64", target_arch = "aarch64")
))]
#[test]
fn acp_linux_vtcode_read_only_desktop_requires_the_reviewed_private_supervisor() {
    use crate::{PermissionMode, VtcodeLinuxSandbox};

    let root = tempfile::tempdir().unwrap();
    let config = AcpAgentConfig {
        command: root.path().join("unreviewed-vtcode").to_str().unwrap().into(),
        args: vec!["acp".into()],
        env: HashMap::from([("VW_ACP_LAUNCH_REFERENCE".into(), "vw-session-model:fixture".into())]),
    };
    let review_error =
        acp_agent_registry::verify_reviewed_agent_executable("vtcode", &config.command)
            .unwrap_err();
    let client = AcpClient::new("vtcode", config)
        .with_desktop_workspace(Some(root.path().into()))
        .with_permission_mode(PermissionMode::ApproveReads);
    assert!(matches!(
        client.spawn_child(),
        Err(AcpError::Initialize(reason)) if reason.contains("requires its private sandbox")
    ));
    let client = client.with_vtcode_linux_sandbox(Some(VtcodeLinuxSandbox {
        relay_socket: root.path().join("relay.sock"),
        model_config: root.path().join("vtcode.toml"),
    }));
    assert!(matches!(
        client.spawn_child(),
        Err(AcpError::Initialize(reason)) if reason == review_error
    ));
    let client = client.with_permission_mode(PermissionMode::ApproveAll).with_full_access(true);
    assert!(matches!(
        client.spawn_child(),
        Err(AcpError::Initialize(reason)) if reason.contains("Invalid managed VT Code Linux launch")
    ));
}

fn client_with_config(config: AcpAgentConfig) -> AcpClient {
    AcpClient::new("test-agent", config)
}

fn shell_client(args: Vec<String>) -> AcpClient {
    client_with_config(AcpAgentConfig { command: "sh".to_string(), args, env: HashMap::new() })
}

fn unique_test_path(name: &str) -> PathBuf {
    let nanos = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_nanos();
    std::env::temp_dir().join(format!("vw-acp-process-{name}-{}-{nanos}", std::process::id()))
}

fn shell_args(script: &str, extra_args: Vec<String>) -> Vec<String> {
    let mut args = vec!["-c".to_string(), script.to_string(), "vw-acp-process-test".to_string()];
    args.extend(extra_args);
    args
}

#[cfg(unix)]
fn process_exists(process_id: u32) -> bool {
    #[cfg(target_os = "linux")]
    if let Ok(stat) = std::fs::read(format!("/proc/{process_id}/stat"))
        && let Some(command_end) = stat.iter().rposition(|&byte| byte == b')')
        && stat.get(command_end + 2) == Some(&b'Z')
    {
        return false;
    }
    let result = unsafe { libc::kill(process_id as i32, 0) };
    if result == 0 {
        return true;
    }
    !matches!(std::io::Error::last_os_error().raw_os_error(), Some(libc::ESRCH))
}

// 下列行为用例覆盖成功转发、挂起或失败 I/O 以及进程终止边界。
#[test]
fn spawn_child_rejects_empty_command() {
    let client = client_with_config(AcpAgentConfig {
        command: " \t ".to_string(),
        args: Vec::new(),
        env: HashMap::new(),
    });

    let err = match client.spawn_child() {
        Ok(_) => panic!("empty command should fail"),
        Err(err) => err,
    };

    assert!(matches!(err, AcpError::EmptyCommand));
}

#[test]
fn spawn_child_wraps_spawn_error() {
    let client = client_with_config(AcpAgentConfig {
        command: "/definitely/missing/vw-acp-agent".to_string(),
        args: Vec::new(),
        env: HashMap::new(),
    });

    let err = match client.spawn_child() {
        Ok(_) => panic!("missing command should fail"),
        Err(err) => err,
    };

    assert!(matches!(err, AcpError::Spawn(_)));
}

#[tokio::test]
async fn spawn_child_trims_command_passes_args_and_merges_environment() {
    let output_path = unique_test_path("env.txt");
    let script = r#"
{
    printf 'arg=%s\n' "$2"
    printf 'config=%s\n' "$CONFIG_ONLY"
    printf 'auth_raw=%s\n' "$openai_api_key_raw"
    printf 'auth_normalized=%s\n' "$OPENAI_API_KEY_RAW"
    printf 'auth_prefixed=%s\n' "$VWACP_AUTH_OPENAI_API_KEY_RAW"
} > "$1"
"#;
    let mut env = HashMap::new();
    env.insert("CONFIG_ONLY".to_string(), "configured".to_string());
    env.insert("OPENAI_API_KEY_RAW".to_string(), "config-wins".to_string());
    let auth_credentials =
        HashMap::from([("openai_api_key_raw".to_string(), "auth-secret".to_string())]);
    let client = client_with_config(AcpAgentConfig {
        command: " sh ".to_string(),
        args: shell_args(
            script,
            vec![output_path.to_string_lossy().into_owned(), "child-arg".to_string()],
        ),
        env,
    })
    .with_auth_credentials(auth_credentials);

    let ProcessHandles { child, stderr_task } = client.spawn_child().expect("spawn should succeed");
    let finalized = client.finalize_child(child, stderr_task).await;
    let output = tokio::fs::read_to_string(&output_path).await.expect("env output");
    let _ = tokio::fs::remove_file(&output_path).await;

    assert_eq!(finalized.summary.exit_code, Some(0));
    assert_eq!(finalized.stderr_output, "");
    assert!(output.contains("arg=child-arg\n"));
    assert!(output.contains("config=configured\n"));
    #[cfg(not(windows))]
    assert!(output.contains("auth_raw=auth-secret\n"));
    #[cfg(windows)]
    assert!(output.contains("auth_raw=config-wins\n"));
    assert!(output.contains("auth_normalized=config-wins\n"));
    assert!(output.contains("auth_prefixed=auth-secret\n"));
}

#[tokio::test]
async fn finalize_child_returns_exit_summary_and_stderr_for_quiet_client() {
    let client =
        shell_client(shell_args("printf 'first line\\nsecond line\\n' >&2; exit 7", vec![]));

    let ProcessHandles { child, stderr_task } = client.spawn_child().expect("spawn should succeed");
    let finalized = client.finalize_child(child, stderr_task).await;

    assert_eq!(finalized.summary.exit_code, Some(7));
    assert_eq!(finalized.summary.signal, None);
    assert_eq!(finalized.stderr_output, "first line\nsecond line\n");
}

#[cfg(unix)]
#[tokio::test]
async fn managed_acp_bound_connection_admission_child_only_receives_relay_auth() {
    const CHILD: &str = "SHIJU_TEST_CONNECTION_RELAY_CHILD";
    if std::env::var_os(CHILD).is_none() {
        let status = tokio::process::Command::new(std::env::current_exe().unwrap())
            .args([
                "--exact",
                "client::process_tests::managed_acp_bound_connection_admission_child_only_receives_relay_auth",
            ])
            .env(CHILD, "1")
            .env("OPENAI_API_KEY", "fixture-inherited")
            .status()
            .await
            .unwrap();
        assert!(status.success());
        return;
    }

    let script = r#"
test -z "${OPENAI_API_KEY+x}" &&
test -z "${VWACP_AUTH_OPENAI_API_KEY+x}" &&
test -z "${VW_ACP_CONNECTION_RELAY+x}" &&
test "$SHIJU_TEST_RELAY_TOKEN" = "fixture-relay-token"
"#;
    let client = client_with_config(AcpAgentConfig {
        command: "/bin/sh".into(),
        args: shell_args(script, vec![]),
        env: HashMap::from([
            ("VW_ACP_LAUNCH_REFERENCE".into(), "fixture-reference".into()),
            (crate::CONNECTION_RELAY_ENV.into(), "1".into()),
            ("SHIJU_TEST_RELAY_TOKEN".into(), "fixture-relay-token".into()),
        ]),
    })
    .with_auth_credentials(HashMap::from([("openai_api_key".into(), "fixture-client".into())]));
    let ProcessHandles { child, stderr_task } = client.spawn_child().unwrap();
    let finalized = client.finalize_child(child, stderr_task).await;
    assert_eq!(finalized.summary.exit_code, Some(0));
}

#[tokio::test]
async fn finalize_child_returns_stderr_for_verbose_client() {
    let client = shell_client(shell_args("printf 'verbose stderr\\n' >&2; exit 3", vec![]))
        .with_verbose(true);

    let ProcessHandles { child, stderr_task } = client.spawn_child().expect("spawn should succeed");
    let finalized = client.finalize_child(child, stderr_task).await;

    assert_eq!(finalized.summary.exit_code, Some(3));
    assert_eq!(finalized.stderr_output, "verbose stderr\n");
}

#[tokio::test]
async fn finalize_child_handles_missing_stderr_task() {
    let client = shell_client(shell_args("exit 0", vec![]));

    let ProcessHandles { child, stderr_task: _ } =
        client.spawn_child().expect("spawn should succeed");
    let finalized = client.finalize_child(child, None).await;

    assert_eq!(finalized.summary.exit_code, Some(0));
    assert_eq!(finalized.stderr_output, "");
}

#[tokio::test]
async fn finalize_child_ignores_cancelled_stderr_task() {
    let client = shell_client(shell_args("exit 0", vec![]));
    // Cancellation supplies a real JoinError without depending on panic unwinding.
    let stderr_task = tokio::spawn(std::future::pending::<String>());
    stderr_task.abort();

    let ProcessHandles { child, stderr_task: _ } =
        client.spawn_child().expect("spawn should succeed");
    let finalized = client.finalize_child(child, Some(stderr_task)).await;

    assert_eq!(finalized.summary.exit_code, Some(0));
    assert_eq!(finalized.stderr_output, "");
}

#[cfg(unix)]
#[tokio::test]
async fn finalize_child_times_out_then_terminates_process_group() {
    let client = client_with_config(AcpAgentConfig {
        command: "perl".to_string(),
        args: vec![
            "-e".to_string(),
            "$SIG{TERM} = sub { exit 13 }; select undef, undef, undef, 10 while 1;".to_string(),
        ],
        env: HashMap::new(),
    });

    let ProcessHandles { child, stderr_task } = client.spawn_child().expect("spawn should succeed");
    let finalized = client.finalize_child(child, stderr_task).await;

    assert_eq!(finalized.summary.exit_code, Some(13));
    assert_eq!(finalized.stderr_output, "");
}

#[cfg(unix)]
#[tokio::test]
async fn finalize_child_cleans_previously_captured_reparented_process_group() {
    let child_pid_path = unique_test_path("reparented-child.pid");
    let script = r#"
my $path = $ARGV[0];
my $pid = fork();
die "fork failed" unless defined $pid;
if ($pid == 0) {
    setpgrp(0, 0) or die "setpgrp failed: $!";
    open my $fh, '>', $path or die $!;
    print $fh $$;
    close $fh;
    $SIG{TERM} = 'IGNORE';
    select undef, undef, undef, 10 while 1;
    exit 0;
}
while (! -s $path) {
    select undef, undef, undef, 0.01;
}
select undef, undef, undef, 0.4;
exit 0;
"#;
    let client = client_with_config(AcpAgentConfig {
        command: "perl".to_string(),
        args: vec!["-e".to_string(), script.to_string(), child_pid_path.to_string_lossy().into()],
        env: HashMap::new(),
    });
    let ProcessHandles { child, stderr_task } = client.spawn_child().expect("spawn should succeed");

    let deadline = Instant::now() + Duration::from_secs(2);
    while !child_pid_path.exists() {
        if Instant::now() >= deadline {
            let _ = client.finalize_child(child, stderr_task).await;
            panic!("child pid file was not written");
        }
        sleep(Duration::from_millis(10)).await;
    }
    let cleanup_targets = super::process_cleanup_targets(child.id());
    let child_process_id = tokio::fs::read_to_string(&child_pid_path)
        .await
        .expect("child pid")
        .trim()
        .parse::<u32>()
        .expect("child pid should parse");

    sleep(Duration::from_millis(700)).await;
    let finalized =
        client.finalize_child_with_cleanup_targets(child, stderr_task, cleanup_targets).await;
    assert_eq!(finalized.summary.exit_code, Some(0));

    let deadline = Instant::now() + Duration::from_secs(2);
    while process_exists(child_process_id) {
        if Instant::now() >= deadline {
            unsafe {
                libc::kill(child_process_id as i32, libc::SIGKILL);
            }
            panic!("pre-captured process group was not cleaned up");
        }
        sleep(Duration::from_millis(10)).await;
    }
    let _ = tokio::fs::remove_file(&child_pid_path).await;
}

#[tokio::test]
async fn finalize_child_discards_slow_stderr_task() {
    let client = shell_client(shell_args("exit 0", vec![]));
    let stderr_task = tokio::spawn(async move {
        sleep(Duration::from_secs(1)).await;
        "late stderr".to_string()
    });

    let ProcessHandles { child, stderr_task: _ } =
        client.spawn_child().expect("spawn should succeed");
    let finalized = client.finalize_child(child, Some(stderr_task)).await;

    assert_eq!(finalized.summary.exit_code, Some(0));
    assert_eq!(finalized.stderr_output, "");
}

#[tokio::test]
async fn acp_model_source_launch_profile_child_stderr_never_becomes_diagnostics() {
    let client = client_with_config(AcpAgentConfig {
        command: "sh".into(),
        args: vec!["-c".into(), "printf '%s' \"$TASK9_SECRET\" >&2".into()],
        env: HashMap::from([
            ("VW_ACP_LAUNCH_REFERENCE".into(), "vw-session-model:reference".into()),
            ("TASK9_SECRET".into(), "stderr-secret-9".into()),
        ]),
    });
    let handles = client.spawn_child().unwrap();
    assert!(handles.stderr_task.is_none());
    let result = client.finalize_child(handles.child, handles.stderr_task).await;
    assert!(result.stderr_output.is_empty());
    let restored = AcpClient::new("vw-session-model:reference", client.config.clone());
    let error = restored.spawn_child().err().unwrap().to_string();
    assert!(error.contains("reissued by its session owner"));
    assert!(!error.contains("stderr-secret-9"));
}

#[cfg(unix)]
#[tokio::test]
async fn acp_model_source_claude_managed_child_does_not_merge_account_credentials() {
    let output_path = unique_test_path("claude-managed-env");
    let config = AcpAgentConfig {
        command: "sh".into(),
        args: shell_args(
            "test -n \"$PATH\" && test -z \"$CARGO_TARGET_DIR\" && test -z \"$ACCOUNT_SECRET\" && test -z \"$VW_AUTH_ACCOUNT_SECRET\" && test \"$ANTHROPIC_AUTH_TOKEN\" = relay-only && printf isolated > \"$1\"",
            vec![output_path.to_string_lossy().into_owned()],
        ),
        env: HashMap::from([
            ("VW_ACP_LAUNCH_REFERENCE".into(), "vw-session-model:opaque".into()),
            ("VW_ACP_CLAUDE_SETTINGS".into(), "/private/settings.json".into()),
            ("ANTHROPIC_AUTH_TOKEN".into(), "relay-only".into()),
        ]),
    };
    let client = client_with_config(config).with_auth_credentials(HashMap::from([(
        "account-secret".into(),
        "account-must-not-leak".into(),
    )]));
    let ProcessHandles { child, stderr_task } = client.spawn_child().unwrap();
    let finalized = client.finalize_child(child, stderr_task).await;
    assert_eq!(finalized.summary.exit_code, Some(0));
    assert_eq!(std::fs::read_to_string(&output_path).unwrap(), "isolated");
    std::fs::remove_file(output_path).unwrap();
}

#[cfg(unix)]
#[test]
fn claude_managed_child_resolves_shebang_with_augmented_path() {
    const CHILD: &str = "VW_ACP_TEST_MANAGED_PATH_CHILD";
    if std::env::var_os(CHILD).is_some() {
        let runtime = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
        runtime.block_on(async {
            use tokio::io::AsyncReadExt;

            let client = client_with_config(AcpAgentConfig {
                command: "vw-acp-adapter-fixture".into(),
                args: vec![],
                env: HashMap::from([
                    ("VW_ACP_LAUNCH_REFERENCE".into(), "vw-session-model:opaque".into()),
                    ("VW_ACP_CLAUDE_SETTINGS".into(), "/private/settings.json".into()),
                ]),
            });
            let ProcessHandles { mut child, stderr_task } = client.spawn_child().unwrap();
            let mut output = String::new();
            child.stdout.take().unwrap().read_to_string(&mut output).await.unwrap();
            let finalized = client.finalize_child(child, stderr_task).await;
            assert_eq!(finalized.summary.exit_code, Some(0));
            assert_eq!(output, "runtime-found");
        });
        return;
    }

    use std::os::unix::fs::PermissionsExt;
    let home = tempfile::tempdir().unwrap();
    let bin = home.path().join("profile-bin");
    std::fs::create_dir(&bin).unwrap();
    for (name, source) in [
        ("vw-acp-adapter-fixture", "#!/usr/bin/env vw-acp-runtime-fixture\n"),
        ("vw-acp-runtime-fixture", "#!/bin/sh\nprintf runtime-found\n"),
    ] {
        let path = bin.join(name);
        std::fs::write(&path, source).unwrap();
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o755)).unwrap();
    }
    std::fs::write(
        home.path().join(".profile"),
        format!("export PATH=\"{}:$PATH\"\n", bin.display()),
    )
    .unwrap();
    // A separate process gives the PATH cache a fresh desktop-like environment
    // without changing global environment variables in the test runner.
    let output = std::process::Command::new(std::env::current_exe().unwrap())
        .args([
            "--exact",
            "client::process_tests::claude_managed_child_resolves_shebang_with_augmented_path",
            "--nocapture",
        ])
        .env(CHILD, "1")
        .env("HOME", home.path())
        .env("PATH", "/usr/bin:/bin")
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "isolated PATH regression failed: {}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
}

#[tokio::test]
async fn acp_full_access_launch_custom_bypass_requires_current_unrestricted_grant() {
    for args in [
        vec!["--approval-mode", "yolo"],
        vec!["--permission-mode=bypass_permissions"],
        vec!["--yolo"],
        vec!["--skip-trust"],
    ] {
        for (full, mode) in [
            (false, crate::PermissionMode::ApproveAll),
            (true, crate::PermissionMode::DenyAll),
            (true, crate::PermissionMode::ApproveReads),
        ] {
            let client = AcpClient::new(
                "custom",
                AcpAgentConfig {
                    command: "sh".into(),
                    args: args.iter().map(|s| (*s).into()).collect(),
                    env: HashMap::new(),
                },
            )
            .with_full_access(full)
            .with_permission_mode(mode);
            match client.spawn_child() {
                Err(AcpError::Initialize(message)) => assert!(message.contains("full access")),
                Ok(ProcessHandles { child, stderr_task }) => {
                    client.finalize_child(child, stderr_task).await;
                    panic!("conflicting custom bypass must be rejected");
                }
                Err(error) => panic!("unexpected error: {error}"),
            }
        }
    }
}

#[test]
fn acp_full_access_launch_official_and_managed_shapes_follow_current_grant() {
    for (agent, command, base, expected) in [
        ("gemini", "gemini", vec!["--experimental-acp"], vec![]),
        ("gemini", "npx", vec!["@google/gemini-cli@latest", "--experimental-acp"], vec![]),
        ("qwen", "qwen", vec!["--acp"], vec![]),
        ("qwen", "qwen", vec!["--acp", "--experimental-skills"], vec![]),
        ("qoder", "qodercli", vec!["--acp"], Vec::<&str>::new()),
    ] {
        let config = AcpAgentConfig {
            command: command.into(),
            args: base.iter().map(|s| (*s).into()).collect(),
            env: HashMap::new(),
        };
        for (full, mode) in [
            (false, crate::PermissionMode::ApproveAll),
            (true, crate::PermissionMode::ApproveAll),
            (true, crate::PermissionMode::DenyAll),
            (true, crate::PermissionMode::ApproveReads),
        ] {
            let client = AcpClient::new(agent, config.clone())
                .with_full_access(full)
                .with_permission_mode(mode);
            let mut wanted = config.args.clone();
            if full && mode == crate::PermissionMode::ApproveAll {
                wanted.extend(expected.iter().map(|s| (*s).into()));
            }
            assert_eq!(client.launch_args().unwrap(), wanted, "{agent} {full} {mode:?}");
            assert_eq!(client.config.args, config.args);
        }
    }
}

#[tokio::test]
async fn acp_full_access_launch_custom_arguments_and_environment_reach_child_unchanged() {
    let client = shell_client(shell_args(
        "printf '%s|%s' \"$1\" \"$CUSTOM_VALUE\" >&2",
        vec!["unknown --option=值".into()],
    ))
    .with_full_access(true);
    let mut client = client;
    client.config.env.insert("CUSTOM_VALUE".into(), "preserved".into());
    let ProcessHandles { child, stderr_task } = client.spawn_child().unwrap();
    let result = client.finalize_child(child, stderr_task).await;
    assert_eq!(result.summary.exit_code, Some(0));
    assert_eq!(result.stderr_output, "unknown --option=值|preserved");
}

#[cfg(unix)]
#[tokio::test]
async fn acp_full_access_launch_current_grant_is_materialized_at_process_boundary() {
    use std::os::unix::fs::PermissionsExt;
    let temp = tempfile::tempdir().unwrap();
    let command = temp.path().join("gemini");
    std::fs::write(&command, "#!/bin/sh\nprintf '%s\\n' \"$@\" >&2\n").unwrap();
    std::fs::set_permissions(&command, std::fs::Permissions::from_mode(0o755)).unwrap();
    let config = AcpAgentConfig {
        command: command.to_string_lossy().into_owned(),
        args: vec!["--experimental-acp".into()],
        env: HashMap::new(),
    };
    for full in [true, false] {
        let client = AcpClient::new("gemini", config.clone()).with_full_access(full);
        let ProcessHandles { child, stderr_task } = client.spawn_child().unwrap();
        let result = client.finalize_child(child, stderr_task).await;
        assert_eq!(result.summary.exit_code, Some(0));
        assert_eq!(result.stderr_output, "--experimental-acp\n");
    }
}

#[test]
fn acp_full_access_launch_managed_routing_suffix_is_preserved_with_current_grant() {
    for (agent, base, suffix) in [
        ("gemini", vec!["--experimental-acp"], vec!["--shiju-model-source"]),
        (
            "qwen",
            vec!["--acp"],
            vec![
                "--shiju-model-source",
                "--auth-type",
                "openai",
                "--model",
                "alias",
                "--openai-base-url",
                "http://127.0.0.1:12345/v1",
            ],
        ),
    ] {
        let args: Vec<String> = base.iter().chain(&suffix).map(|s| (*s).into()).collect();
        let config = AcpAgentConfig {
            command: agent.into(),
            args: args.clone(),
            env: HashMap::from([
                ("VW_ACP_LAUNCH_REFERENCE".into(), format!("vw-session-model:{}", "a".repeat(64))),
                ("OPENAI_MODEL".into(), "alias".into()),
                ("OPENAI_BASE_URL".into(), "http://127.0.0.1:12345/v1".into()),
            ]),
        };
        for full in [false, true] {
            let client = AcpClient::new(agent, config.clone()).with_full_access(full);
            let actual = client.launch_args().unwrap();
            assert_eq!(&actual[..args.len()], &args);
            assert!(!actual.iter().any(|arg| arg == "yolo"));
            assert_eq!(client.config.env, config.env);
        }
    }
}

#[test]
fn acp_full_access_opencode_desktop_requires_current_grant() {
    use crate::PermissionMode;

    let config = AcpAgentConfig {
        command: "opencode".into(),
        args: vec!["acp".into()],
        ..Default::default()
    };
    let workspace = unique_test_path("opencode-workspace");
    for (mode, grant, allowed) in [
        (PermissionMode::ApproveReads, false, false),
        (PermissionMode::ApproveAll, true, true),
        (PermissionMode::ApproveAll, false, false),
        (PermissionMode::DenyAll, true, false),
    ] {
        let client = AcpClient::new("opencode", config.clone())
            .with_desktop_workspace(Some(workspace.clone()))
            .with_permission_mode(mode)
            .with_full_access(grant);
        assert_eq!(client.launch_args().is_ok(), allowed, "{mode:?} grant={grant}");
    }

    assert_eq!(AcpClient::new("opencode", config).launch_args().unwrap(), ["acp"]);
}

#[test]
fn acp_full_access_unconfined_desktop_adapters_require_current_grant() {
    use crate::PermissionMode;

    for backend in ["auggie", "hermes", "kilocode", "openclaw", "pi"] {
        let config = AcpAgentConfig { command: backend.into(), ..Default::default() };
        let workspace = unique_test_path("unconfined-workspace");
        for (mode, grant, allowed) in [
            (PermissionMode::ApproveReads, false, false),
            (PermissionMode::ApproveAll, true, true),
            (PermissionMode::ApproveAll, false, false),
            (PermissionMode::DenyAll, true, false),
        ] {
            let client = AcpClient::new(backend, config.clone())
                .with_desktop_workspace(Some(workspace.clone()))
                .with_permission_mode(mode)
                .with_full_access(grant);
            assert_eq!(client.launch_args().is_ok(), allowed, "{backend} {mode:?} grant={grant}");
        }
        assert!(AcpClient::new(backend, config).launch_args().is_ok());
    }
}

#[test]
fn glm_managed_runtime_rejects_unreviewed_npm_shim_before_spawn() {
    let root = tempfile::tempdir().unwrap();
    let directory = root.path().join("GLM 受管/node_modules/.bin");
    std::fs::create_dir_all(&directory).unwrap();
    let shim = directory.join(if cfg!(windows) { "glm-acp-agent.cmd" } else { "glm-acp-agent" });
    std::fs::write(&shim, "@echo unreviewed").unwrap();
    let client = AcpClient::new(
        "glm-acp-agent",
        AcpAgentConfig {
            command: shim.to_str().unwrap().into(),
            args: Vec::new(),
            env: HashMap::new(),
        },
    );
    match client.spawn_child() {
        Err(AcpError::Initialize(error)) => assert!(error.contains("reviewed entry"), "{error}"),
        Err(error) => panic!("Expected review failure before spawning: {error}"),
        Ok(_) => panic!("The npm shim was launched"),
    }
}

#[tokio::test]
async fn glm_managed_runtime_probe_executes_only_fixed_node_arguments() {
    use crate::ConnectionDiagnostic;

    struct RestoreRoot(Option<std::ffi::OsString>);
    impl Drop for RestoreRoot {
        fn drop(&mut self) {
            unsafe {
                match &self.0 {
                    Some(value) => std::env::set_var("VIBEWINDOW_CONFIG_DIR", value),
                    None => std::env::remove_var("VIBEWINDOW_CONFIG_DIR"),
                }
            }
        }
    }
    let root = tempfile::tempdir().unwrap();
    let workspace = root.path().join("GLM 受管");
    let _restore = RestoreRoot(std::env::var_os("VIBEWINDOW_CONFIG_DIR"));
    unsafe { std::env::set_var("VIBEWINDOW_CONFIG_DIR", &workspace) };
    acp_agent_registry::install_builtin_agent("glm-acp-agent").await.unwrap();
    let spec = acp_agent_registry::resolve_agent_spec("glm-acp-agent").unwrap();
    let home = workspace.to_str().unwrap();
    let mut config = AcpAgentConfig {
        command: spec.command,
        args: spec.args,
        env: ["HOME", "USERPROFILE", "APPDATA", "LOCALAPPDATA", "XDG_CONFIG_HOME", "XDG_STATE_HOME"]
            .into_iter()
            .map(|key| (key.to_owned(), home.to_owned()))
            .collect(),
    };
    // An invalid preload would fail initialization if the environment were inherited by Node.
    config.env.insert("NODE_OPTIONS".into(), "--require=missing-glm-fixture".into());
    let client = AcpClient::new("diagnostic", config.clone());
    assert!(matches!(
        client.diagnose_connection(tokio_util::sync::CancellationToken::new()).await,
        ConnectionDiagnostic::Connected | ConnectionDiagnostic::AuthenticationRequired
    ));
    config.args.push("--help".into());
    let client = AcpClient::new("glm-acp-agent", config);
    match client.spawn_child() {
        Err(AcpError::Initialize(error)) => assert!(error.contains("launch arguments"), "{error}"),
        Err(error) => panic!("Expected argument rejection before spawning: {error}"),
        Ok(_) => panic!("GLM launched with unreviewed arguments"),
    }
}

#[cfg(target_os = "linux")]
#[tokio::test]
async fn acp_linux_process_cleanup_reaches_eof_and_closes_stalled_stderr_reader() {
    let client = shell_client(shell_args("read -r _ && exit 1; exit 0", vec![]));
    let ProcessHandles { child, stderr_task } = client.spawn_child().unwrap();
    stderr_task.unwrap().abort();

    let (closed_tx, mut closed_rx) = tokio::sync::oneshot::channel::<()>();
    let reader = tokio::spawn(async move {
        let _pipe_guard = closed_tx;
        std::future::pending::<String>().await
    });
    let finalized = client.finalize_child(child, Some(reader)).await;
    assert_eq!(finalized.summary.exit_code, Some(0));
    assert!(matches!(
        closed_rx.try_recv(),
        Err(tokio::sync::oneshot::error::TryRecvError::Closed)
    ));
}

#[cfg(target_os = "linux")]
#[tokio::test]
async fn acp_linux_process_cleanup_cancels_diagnostic_after_child_starts() {
    let fixture = tempfile::tempdir().unwrap();
    let ready = fixture.path().join("ready");
    let client = shell_client(shell_args(
        r#"
trap '' TERM
/bin/sleep 30 &
printf '%s\n' "$!" > "$1.new"
/bin/mv "$1.new" "$1"
wait
"#,
        vec![ready.to_str().unwrap().into()],
    ));
    let cancel = tokio_util::sync::CancellationToken::new();
    let diagnose = client.diagnose_connection(cancel.clone());
    let cancel_after_ready = async {
        let pid = tokio::time::timeout(Duration::from_secs(2), async {
            loop {
                if let Ok(value) = tokio::fs::read_to_string(&ready).await {
                    break value.trim().parse::<u32>().unwrap();
                }
                sleep(Duration::from_millis(10)).await;
            }
        })
        .await
        .expect("diagnostic child never started");
        cancel.cancel();
        pid
    };

    let (result, pid) = tokio::time::timeout(Duration::from_secs(4), async {
        tokio::join!(diagnose, cancel_after_ready)
    })
    .await
    .expect("diagnostic did not finish cleanup");
    assert_eq!(result, super::ConnectionDiagnostic::Cancelled);
    tokio::time::timeout(Duration::from_secs(2), async {
        while process_exists(pid) {
            sleep(Duration::from_millis(10)).await;
        }
    })
    .await
    .expect("diagnostic helper survived cancellation");
}

#[cfg(target_os = "linux")]
#[tokio::test]
async fn acp_linux_process_cleanup_reaps_reparented_group_and_preserves_second_session() {
    use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};

    let client = client_with_config(AcpAgentConfig {
        command: "perl".into(),
        args: vec![
            "-e".into(),
            r#"
my $child = fork();
die "fork: $!" unless defined $child;
if ($child == 0) {
    setpgrp(0, 0) or die "setpgrp: $!";
    $SIG{TERM} = 'IGNORE';
    $| = 1;
    print "$$\n";
    sleep 15;
    exit 1;
}
<STDIN>;
kill 'KILL', $$;
"#
            .into(),
        ],
        env: HashMap::new(),
    });
    let peer = shell_client(shell_args(
        "while IFS= read -r line; do printf '%s\\n' \"$line\"; done",
        vec![],
    ));
    async fn peer_round(
        input: &mut tokio::process::ChildStdin,
        output: &mut tokio::io::Lines<BufReader<tokio::process::ChildStdout>>,
        message: &str,
    ) {
        input.write_all(format!("{message}\n").as_bytes()).await.unwrap();
        let reply = tokio::time::timeout(Duration::from_secs(2), output.next_line())
            .await
            .unwrap()
            .unwrap();
        assert_eq!(reply.as_deref(), Some(message));
    }

    let ProcessHandles { mut child, stderr_task } = client.spawn_child().unwrap();
    let ProcessHandles { child: mut peer_child, stderr_task: peer_stderr } =
        peer.spawn_child().unwrap();
    let mut output = BufReader::new(child.stdout.take().unwrap()).lines();
    let mut peer_output = BufReader::new(peer_child.stdout.take().unwrap()).lines();
    peer_round(peer_child.stdin.as_mut().unwrap(), &mut peer_output, "before cleanup").await;
    let pid = tokio::time::timeout(Duration::from_secs(2), output.next_line())
        .await
        .unwrap()
        .unwrap()
        .unwrap()
        .parse::<u32>()
        .unwrap();
    let leader = child.id().unwrap();
    // Cause a crash and observe it without reaping or taking a prior tree snapshot.
    child.stdin.as_mut().unwrap().write_all(b"crash\n").await.unwrap();
    tokio::time::timeout(Duration::from_secs(2), async {
        while !super::linux_child_has_exited(leader).unwrap() {
            sleep(Duration::from_millis(10)).await;
        }
    })
    .await
    .unwrap();
    assert_eq!(unsafe { libc::getsid(pid as i32) }, leader as i32);
    assert_eq!(unsafe { libc::getpgid(pid as i32) }, pid as i32);

    let finalized = client.finalize_child(child, stderr_task).await;
    assert_eq!(finalized.summary.signal.as_deref(), Some("SIG9"));
    assert_eq!(
        tokio::time::timeout(Duration::from_secs(2), output.next_line())
            .await
            .expect("helper did not close inherited stdout")
            .unwrap(),
        None,
    );
    tokio::time::timeout(Duration::from_secs(2), async {
        while process_exists(pid) {
            sleep(Duration::from_millis(10)).await;
        }
    })
    .await
    .expect("helper survived cleanup");
    peer_round(peer_child.stdin.as_mut().unwrap(), &mut peer_output, "after cleanup").await;
    assert_eq!(peer.finalize_child(peer_child, peer_stderr).await.summary.exit_code, Some(0));
}

#[cfg(windows)]
mod windows_process {
    use super::*;
    use crate::ConnectionDiagnostic;
    use crate::types::PromptRequest;
    use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
    use std::process::Stdio;
    use tokio::process::Command;
    use tokio::time::timeout;
    use tokio_util::sync::CancellationToken;
    use windows_sys::Win32::Foundation::{WAIT_OBJECT_0, WAIT_TIMEOUT};
    use windows_sys::Win32::System::Threading::{
        OpenProcess, PROCESS_SYNCHRONIZE, WaitForSingleObject,
    };

    #[test]
    fn windows_reviewed_node_filters_loader_environment_case_insensitively() {
        use crate::client::process::windows_node_loader_environment;
        use std::ffi::OsStr;

        for key in ["NODE_OPTIONS", "node_path", "OpenSSL_Conf", "OPENSSL_MODULES"] {
            assert!(windows_node_loader_environment(OsStr::new(key)), "{key}");
        }
        for key in ["PATH", "MY_NODE_OPTIONS", "SHIJU_ACP_LAUNCH_REFERENCE"] {
            assert!(!windows_node_loader_environment(OsStr::new(key)), "{key}");
        }
    }

    #[test]
    fn windows_acp_process_mimo_desktop_route_requires_full_access() {
        assert!(super::AcpClient::ensure_desktop_native_access("mimo-code", false).is_err());
        assert!(super::AcpClient::ensure_desktop_native_access("mimo-code", true).is_ok());
    }

    const FIXTURE: &str = r#"
$ErrorActionPreference = 'Stop'
$start = New-Object System.Diagnostics.ProcessStartInfo
$start.FileName = [System.Diagnostics.Process]::GetCurrentProcess().MainModule.FileName
$start.Arguments = '-NoProfile -NonInteractive -Command Start-Sleep -Seconds 60'
$start.UseShellExecute = $false
$start.CreateNoWindow = $true
$child = [System.Diagnostics.Process]::Start($start)
$pidPath = Join-Path $env:SHIJU_ACP_FIXTURE_DIR 'pids'
[IO.File]::WriteAllText($pidPath + '.tmp', ('{0} {1}' -f $PID, $child.Id))
[IO.File]::Move($pidPath + '.tmp', $pidPath)

function Reply($requestId, $result) {
    [Console]::WriteLine((@{jsonrpc='2.0';id=$requestId;result=$result} | ConvertTo-Json -Compress -Depth 8))
}
while ($null -ne ($line = [Console]::ReadLine())) {
    $message = ConvertFrom-Json $line
    switch ($message.method) {
        'initialize' {
            if ($env:SHIJU_ACP_FIXTURE_MODE -eq 'timeout') {
                Start-Sleep -Seconds 60
            } elseif ($env:SHIJU_ACP_FIXTURE_MODE -eq 'reject') {
                $reject = Join-Path $env:SHIJU_ACP_FIXTURE_DIR 'reject'
                while (!(Test-Path -LiteralPath $reject)) { Start-Sleep -Milliseconds 20 }
                [Console]::WriteLine((@{jsonrpc='2.0';id=$message.id;error=@{code=-32603;message='fixture rejected initialize'}} | ConvertTo-Json -Compress))
            } else {
                Reply $message.id @{protocolVersion=1;agentCapabilities=@{};authMethods=@()}
            }
        }
        'session/new' { Reply $message.id @{sessionId=$env:SHIJU_ACP_FIXTURE_MODE} }
        'session/prompt' {
            $promptId = $message.id
            [IO.File]::WriteAllText((Join-Path $env:SHIJU_ACP_FIXTURE_DIR 'prompt'), 'ready')
        }
        'session/cancel' {
            if ($env:SHIJU_ACP_FIXTURE_MODE -eq 'cooperative') {
                Reply $promptId @{stopReason='cancelled'}
            }
        }
    }
}
"#;

    fn fixture_client(dir: &std::path::Path, mode: &str) -> AcpClient {
        let powershell = PathBuf::from(std::env::var_os("SystemRoot").expect("SystemRoot"))
            .join("System32/WindowsPowerShell/v1.0/powershell.exe");
        client_with_config(AcpAgentConfig {
            command: powershell.to_str().unwrap().into(),
            args: ["-NoProfile", "-NonInteractive", "-Command", FIXTURE]
                .into_iter()
                .map(str::to_owned)
                .collect(),
            env: HashMap::from([
                ("SHIJU_ACP_FIXTURE_DIR".into(), dir.to_str().unwrap().into()),
                ("SHIJU_ACP_FIXTURE_MODE".into(), mode.into()),
            ]),
        })
    }

    struct ObservedProcess {
        pid: u32,
        handle: OwnedHandle,
    }

    impl ObservedProcess {
        fn open(pid: u32) -> Self {
            // SAFETY: the process ID came from the private fixture; use the same handle
            // for all observations, including those after the process exits.
            let handle = unsafe { OpenProcess(PROCESS_SYNCHRONIZE, 0, pid) };
            assert!(!handle.is_null(), "open PID {pid}: {}", std::io::Error::last_os_error());
            let handle = unsafe { OwnedHandle::from_raw_handle(handle) };
            Self { pid, handle }
        }

        fn expect_alive(&self) {
            let result = unsafe { WaitForSingleObject(self.handle.as_raw_handle(), 0) };
            eprintln!("fixture PID {} live observation: {result}", self.pid);
            assert_eq!(result, WAIT_TIMEOUT, "PID {} should still be running", self.pid);
        }

        fn expect_exited(&self) {
            let result = unsafe { WaitForSingleObject(self.handle.as_raw_handle(), 5000) };
            eprintln!("fixture PID {} exit observation: {result}", self.pid);
            assert_eq!(result, WAIT_OBJECT_0, "PID {} should have exited", self.pid);
        }
    }

    async fn wait_for_file(path: &std::path::Path) {
        timeout(Duration::from_secs(8), async {
            while !path.is_file() {
                sleep(Duration::from_millis(20)).await;
            }
        })
        .await
        .unwrap_or_else(|_| panic!("missing fixture file {path:?}"));
    }

    async fn observe_tree(dir: &std::path::Path) -> [ObservedProcess; 2] {
        let path = dir.join("pids");
        wait_for_file(&path).await;
        let pids = std::fs::read_to_string(path).unwrap();
        let pids: Vec<_> = pids
            .split_whitespace()
            .map(|pid| ObservedProcess::open(pid.parse().unwrap()))
            .collect();
        let [root, child] = pids.try_into().ok().expect("two fixture process IDs");
        root.expect_alive();
        child.expect_alive();
        [root, child]
    }

    #[tokio::test]
    async fn windows_acp_process_prompt_cancel_isolates_two_sessions() {
        let cancelled_dir = tempfile::tempdir().unwrap();
        let cooperative_dir = tempfile::tempdir().unwrap();
        let cancelled = fixture_client(cancelled_dir.path(), "unresponsive");
        let cooperative = fixture_client(cooperative_dir.path(), "cooperative");

        let a = tokio::spawn({
            let client = cancelled.clone();
            let request = PromptRequest::new(cancelled_dir.path().into(), "wait");
            async move { client.run_prompt(request, &mut |_| {}).await }
        });
        let b = tokio::spawn({
            let client = cooperative.clone();
            let request = PromptRequest::new(cooperative_dir.path().into(), "wait");
            async move { client.run_prompt(request, &mut |_| {}).await }
        });
        wait_for_file(&cancelled_dir.path().join("prompt")).await;
        wait_for_file(&cooperative_dir.path().join("prompt")).await;
        let cancelled_tree = observe_tree(cancelled_dir.path()).await;
        let cooperative_tree = observe_tree(cooperative_dir.path()).await;

        assert!(!cancelled.cancel("cooperative").await.unwrap());
        assert!(cancelled.cancel("unresponsive").await.unwrap());
        let result = timeout(Duration::from_secs(8), a).await.unwrap().unwrap();
        assert!(matches!(result, Err(AcpError::Cancel(_))));
        cancelled_tree.iter().for_each(ObservedProcess::expect_exited);
        cooperative_tree.iter().for_each(ObservedProcess::expect_alive);

        assert!(cooperative.cancel("cooperative").await.unwrap());
        let result = timeout(Duration::from_secs(8), b).await.unwrap().unwrap().unwrap();
        assert_eq!(result.finish_reason.as_deref(), Some("cancelled"));
        cooperative_tree.iter().for_each(ObservedProcess::expect_alive);
        cooperative.close().await.unwrap();
        cooperative_tree.iter().for_each(ObservedProcess::expect_exited);
        cancelled.close().await.unwrap();
    }

    #[tokio::test]
    async fn windows_acp_process_diagnostic_timeout_reaps_tree() {
        let dir = tempfile::tempdir().unwrap();
        let diagnostic = tokio::spawn({
            let client = fixture_client(dir.path(), "timeout");
            async move { client.diagnose_connection(CancellationToken::new()).await }
        });
        let tree = observe_tree(dir.path()).await;
        let result = timeout(Duration::from_secs(15), diagnostic).await.unwrap().unwrap();
        assert_eq!(result, ConnectionDiagnostic::TimedOut);
        tree.iter().for_each(ObservedProcess::expect_exited);
    }

    #[tokio::test]
    async fn windows_acp_process_unavailable_executable_reports_spawn_failure() {
        let dir = tempfile::tempdir().unwrap();
        let client = client_with_config(AcpAgentConfig {
            command: dir.path().join("missing.exe").to_str().unwrap().into(),
            args: Vec::new(),
            env: HashMap::new(),
        });
        assert!(matches!(client.spawn_child(), Err(AcpError::Spawn(_))));
    }

    #[tokio::test]
    async fn windows_acp_process_initialize_failure_reaps_tree() {
        let dir = tempfile::tempdir().unwrap();
        let client = fixture_client(dir.path(), "reject");
        let run = tokio::spawn({
            let client = client.clone();
            let request = PromptRequest::new(dir.path().into(), "wait");
            async move { client.run_prompt(request, &mut |_| {}).await }
        });
        let tree = observe_tree(dir.path()).await;
        std::fs::write(dir.path().join("reject"), "").unwrap();
        let result = timeout(Duration::from_secs(8), run).await.unwrap().unwrap();
        assert!(matches!(result, Err(AcpError::Initialize(_))));
        tree.iter().for_each(ObservedProcess::expect_exited);
        client.close().await.unwrap();
    }

    #[tokio::test]
    async fn windows_process_fixture_host() {
        let Some(dir) = std::env::var_os("SHIJU_ACP_TEST_HOST_DIR") else {
            return;
        };
        let client = fixture_client(std::path::Path::new(&dir), "unresponsive");
        let handles = client.spawn_child().expect("start ACP inside test host");
        // The parent test kills this host without running destructors.
        sleep(Duration::from_secs(30)).await;
        drop(handles);
    }

    #[tokio::test]
    async fn windows_acp_process_host_crash_closes_job() {
        let dir = tempfile::tempdir().unwrap();
        let (_, module) = module_path!().split_once("::").unwrap();
        let mut host = Command::new(std::env::current_exe().unwrap())
            .arg("--exact")
            .arg(format!("{module}::windows_process_fixture_host"))
            .env("SHIJU_ACP_TEST_HOST_DIR", dir.path())
            .stdin(Stdio::null())
            .kill_on_drop(true)
            .spawn()
            .unwrap();
        let host_process = ObservedProcess::open(host.id().unwrap());
        let tree = observe_tree(dir.path()).await;
        host.kill().await.unwrap();
        host_process.expect_exited();
        tree.iter().for_each(ObservedProcess::expect_exited);
    }
}

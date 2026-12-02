//! 队列所有者进程参数与启动逻辑的单元测试。

use std::collections::HashMap;
use std::path::Path;

use super::queue_owner_process::resolve_queue_owner_spawn_args_with_override;
use crate::{
    QUEUE_OWNER_PROCESS_MARKER, QueueOwnerProcessError, QueueOwnerRuntimeOptions,
    QueueOwnerRuntimeSendOptions, build_queue_owner_arg_override,
    queue_owner_runtime_options_from_send, resolve_queue_owner_spawn_command,
    sanitize_queue_owner_exec_argv, spawn_queue_owner_process,
};
use acp_types::{AuthPolicy, NonInteractivePermissionPolicy, PermissionMode};

#[test]
fn sanitize_queue_owner_exec_argv_removes_test_and_inspect_flags() {
    let exec_argv = vec![
        "--conditions=dev".to_string(),
        "--test".to_string(),
        "--test-name-pattern".to_string(),
        "queue".to_string(),
        "--inspect".to_string(),
        "127.0.0.1:9229".to_string(),
        "--inspect-port=9333".to_string(),
        "--debug-port".to_string(),
        "9444".to_string(),
        "--loader=tsx".to_string(),
    ];

    let sanitized = sanitize_queue_owner_exec_argv(&exec_argv);

    assert_eq!(sanitized, vec!["--conditions=dev".to_string(), "--loader=tsx".to_string()]);
}

#[test]
fn sanitize_queue_owner_exec_argv_removes_test_reporter_and_coverage_flags() {
    let exec_argv = vec![
        "--experimental-test-coverage".to_string(),
        "--test-reporter".to_string(),
        "spec".to_string(),
        "--test-reporter-destination".to_string(),
        "/tmp/report.txt".to_string(),
        "--test-only".to_string(),
        "--inspect-brk".to_string(),
        "127.0.0.1:9229".to_string(),
        "--inspect-publish-uid=stderr".to_string(),
        "--debug-port=9444".to_string(),
        "--conditions=dev".to_string(),
    ];

    let sanitized = sanitize_queue_owner_exec_argv(&exec_argv);

    assert_eq!(sanitized, vec!["--conditions=dev".to_string()]);
}

#[test]
fn build_queue_owner_arg_override_returns_none_without_exec_args() {
    let override_args = build_queue_owner_arg_override(Path::new("/tmp/vwacp"), &[]);

    assert_eq!(override_args, None);
}

#[test]
fn build_queue_owner_arg_override_includes_executable_and_marker() {
    let exec_argv = vec!["--conditions=dev".to_string(), "--inspect=127.0.0.1:9229".to_string()];

    let override_args =
        build_queue_owner_arg_override(Path::new("/tmp/vwacp"), &exec_argv).expect("override");

    assert_eq!(override_args, "[\"/tmp/vwacp\",\"--conditions=dev\",\"__queue-owner\"]");
}

#[test]
fn resolve_queue_owner_spawn_args_uses_override_when_present() {
    let args = resolve_queue_owner_spawn_args_with_override(
        Some(Path::new("/tmp/ignored")),
        Some("[\"/tmp/vwacp\",\"--conditions=dev\",\"__queue-owner\"]"),
    )
    .expect("args");

    assert_eq!(
        args,
        vec![
            "/tmp/vwacp".to_string(),
            "--conditions=dev".to_string(),
            QUEUE_OWNER_PROCESS_MARKER.to_string(),
        ]
    );
}

#[test]
fn resolve_queue_owner_spawn_args_rejects_invalid_override() {
    let error =
        resolve_queue_owner_spawn_args_with_override(Some(Path::new("/tmp/ignored")), Some("[]"))
            .expect_err("invalid override should fail");

    assert_eq!(error.to_string(), "vwacp self-spawn failed: invalid VWACP_QUEUE_OWNER_ARGS");
}

#[test]
fn resolve_queue_owner_spawn_args_rejects_non_array_override() {
    let error = resolve_queue_owner_spawn_args_with_override(
        Some(Path::new("/tmp/ignored")),
        Some("{\"args\":[]}"),
    )
    .expect_err("non-array override should fail");

    assert!(matches!(error, QueueOwnerProcessError::InvalidArgsOverride));
}

#[test]
fn resolve_queue_owner_spawn_args_rejects_blank_override_arg() {
    let error = resolve_queue_owner_spawn_args_with_override(
        Some(Path::new("/tmp/ignored")),
        Some("[\"/tmp/vwacp\",\" \"]"),
    )
    .expect_err("blank override arg should fail");

    assert!(matches!(error, QueueOwnerProcessError::InvalidArgsOverride));
}

#[test]
fn resolve_queue_owner_spawn_args_rejects_empty_current_executable() {
    let error = resolve_queue_owner_spawn_args_with_override(Some(Path::new("")), None)
        .expect_err("empty current executable should fail");

    assert!(matches!(error, QueueOwnerProcessError::MissingCurrentExecutable));
}

#[test]
fn resolve_queue_owner_spawn_args_rejects_missing_current_executable_path() {
    let error = resolve_queue_owner_spawn_args_with_override(
        Some(Path::new("/tmp/vwacp-missing-bin")),
        None,
    )
    .expect_err("missing executable should fail");

    assert!(matches!(error, QueueOwnerProcessError::CanonicalizeExecutable(_)));
}

#[test]
fn resolve_queue_owner_spawn_command_splits_executable_and_args() {
    let command = resolve_queue_owner_spawn_command(Some(Path::new("."))).expect("command");

    assert!(command.executable_path.is_absolute());
    assert_eq!(command.args, vec![QUEUE_OWNER_PROCESS_MARKER.to_string()]);
}

#[test]
fn spawn_queue_owner_process_returns_resolve_error_before_spawning() {
    let options = QueueOwnerRuntimeOptions {
        session_id: "session-1".to_string(),
        mcp_servers: None,
        permission_mode: PermissionMode::ApproveAll,
        non_interactive_permissions: None,
        auth_credentials: None,
        auth_policy: None,
        suppress_sdk_console_errors: None,
        verbose: None,
        ttl_ms: None,
        max_queue_depth: None,
        prompt_retries: None,
    };

    let error = spawn_queue_owner_process(&options, Some(Path::new("")))
        .expect_err("invalid executable should fail before spawning");

    assert!(matches!(error, QueueOwnerProcessError::MissingCurrentExecutable));
}

#[test]
fn resolve_queue_owner_spawn_args_uses_canonicalized_current_executable() {
    let args =
        resolve_queue_owner_spawn_args_with_override(Some(Path::new(".")), None).expect("args");

    assert_eq!(args.len(), 2);
    assert_eq!(args[1], QUEUE_OWNER_PROCESS_MARKER);
    assert!(Path::new(&args[0]).is_absolute());
}

#[test]
fn queue_owner_runtime_options_from_send_copies_all_fields() {
    let mut auth_credentials = HashMap::new();
    auth_credentials.insert("token".to_string(), "secret".to_string());
    let send_options = QueueOwnerRuntimeSendOptions {
        session_id: "session-1".to_string(),
        mcp_servers: None,
        permission_mode: PermissionMode::ApproveReads,
        non_interactive_permissions: Some(NonInteractivePermissionPolicy::Fail),
        auth_credentials: Some(auth_credentials.clone()),
        auth_policy: Some(AuthPolicy::Fail),
        suppress_sdk_console_errors: Some(true),
        verbose: Some(true),
        ttl_ms: Some(30_000),
        max_queue_depth: Some(8),
        prompt_retries: Some(3),
    };

    let runtime_options = queue_owner_runtime_options_from_send(&send_options);

    assert_eq!(runtime_options.session_id, "session-1");
    assert_eq!(runtime_options.mcp_servers, None);
    assert_eq!(runtime_options.permission_mode, PermissionMode::ApproveReads);
    assert_eq!(
        runtime_options.non_interactive_permissions,
        Some(NonInteractivePermissionPolicy::Fail)
    );
    assert_eq!(runtime_options.auth_credentials, Some(auth_credentials));
    assert_eq!(runtime_options.auth_policy, Some(AuthPolicy::Fail));
    assert_eq!(runtime_options.suppress_sdk_console_errors, Some(true));
    assert_eq!(runtime_options.verbose, Some(true));
    assert_eq!(runtime_options.ttl_ms, Some(30_000));
    assert_eq!(runtime_options.max_queue_depth, Some(8));
    assert_eq!(runtime_options.prompt_retries, Some(3));
}

#[cfg(windows)]
mod windows_owner {
    use super::*;
    use crate::{QUEUE_OWNER_ARGS_ENV, QUEUE_OWNER_PAYLOAD_ENV};
    use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
    use std::process::{Command, Stdio};
    use std::time::{Duration, Instant};
    use windows_sys::Win32::Foundation::{WAIT_OBJECT_0, WAIT_TIMEOUT};
    use windows_sys::Win32::System::JobObjects::{
        AssignProcessToJobObject, CreateJobObjectW, JOB_OBJECT_LIMIT_BREAKAWAY_OK,
        JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE, JOBOBJECT_EXTENDED_LIMIT_INFORMATION,
        JobObjectExtendedLimitInformation, SetInformationJobObject,
    };
    use windows_sys::Win32::System::Threading::{
        OpenProcess, PROCESS_SYNCHRONIZE, PROCESS_TERMINATE, TerminateProcess, WaitForSingleObject,
    };

    const FIXTURE_DIR: &str = "SHIJU_ACP_OWNER_FIXTURE_DIR";

    fn wait_for_file(path: &Path) {
        let deadline = Instant::now() + Duration::from_secs(8);
        while !path.is_file() {
            assert!(Instant::now() < deadline, "missing fixture file {path:?}");
            std::thread::sleep(Duration::from_millis(20));
        }
    }

    fn publish_fixture_result(dir: &Path, name: &str, content: &str) {
        let temporary = dir.join(format!("{name}.tmp"));
        std::fs::write(&temporary, content).unwrap();
        std::fs::rename(temporary, dir.join(name)).unwrap();
    }

    #[test]
    fn windows_owner_fixture_process() {
        let Some(dir) = std::env::var_os(FIXTURE_DIR) else {
            return;
        };
        let dir = Path::new(&dir);
        if let Some(payload) = std::env::var_os(QUEUE_OWNER_PAYLOAD_ENV) {
            let options: QueueOwnerRuntimeOptions =
                serde_json::from_str(payload.to_str().unwrap()).unwrap();
            assert_eq!(options.session_id, "windows-owner-fixture");
            publish_fixture_result(dir, "owner", &std::process::id().to_string());
        } else {
            wait_for_file(&dir.join("start"));
            let options = QueueOwnerRuntimeOptions {
                session_id: "windows-owner-fixture".into(),
                mcp_servers: None,
                permission_mode: PermissionMode::DenyAll,
                non_interactive_permissions: None,
                auth_credentials: None,
                auth_policy: None,
                suppress_sdk_console_errors: None,
                verbose: None,
                ttl_ms: None,
                max_queue_depth: None,
                prompt_retries: None,
            };
            let outcome = match spawn_queue_owner_process(&options, None) {
                Ok(()) => "spawned",
                Err(QueueOwnerProcessError::Spawn(_)) => "rejected",
                Err(error) => panic!("could not prepare queue owner: {error}"),
            };
            publish_fixture_result(dir, "submitter", outcome);
        }
        std::thread::sleep(Duration::from_secs(45));
    }

    fn submitter_job(allow_breakaway: bool) -> OwnedHandle {
        let job = unsafe { CreateJobObjectW(std::ptr::null(), std::ptr::null()) };
        assert!(!job.is_null(), "create submitter job");
        // SAFETY: CreateJobObjectW transferred ownership of the new handle.
        let job = unsafe { OwnedHandle::from_raw_handle(job) };
        let mut limits = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
        limits.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
        if allow_breakaway {
            limits.BasicLimitInformation.LimitFlags |= JOB_OBJECT_LIMIT_BREAKAWAY_OK;
        }
        let configured = unsafe {
            SetInformationJobObject(
                job.as_raw_handle(),
                JobObjectExtendedLimitInformation,
                std::ptr::addr_of!(limits).cast(),
                std::mem::size_of_val(&limits) as u32,
            )
        };
        assert_ne!(configured, 0, "configure submitter job");
        job
    }

    fn start_submitter(job: &OwnedHandle, dir: &Path) -> std::process::Child {
        let executable = std::env::current_exe().unwrap();
        let (_, module) = module_path!().split_once("::").unwrap();
        let fixture = format!("{module}::windows_owner_fixture_process");
        let args = serde_json::json!([executable, "--exact", fixture]).to_string();
        let mut submitter = Command::new(executable)
            .args(["--exact", &fixture])
            .env(FIXTURE_DIR, dir)
            .env(QUEUE_OWNER_ARGS_ENV, args)
            .env_remove(QUEUE_OWNER_PAYLOAD_ENV)
            .stdin(Stdio::null())
            .spawn()
            .unwrap();
        // The fixture waits for the marker before submitting to the queue.
        let assigned =
            unsafe { AssignProcessToJobObject(job.as_raw_handle(), submitter.as_raw_handle()) };
        if assigned == 0 {
            let error = std::io::Error::last_os_error();
            let _ = submitter.kill();
            let _ = submitter.wait();
            panic!("assign submitter to job: {error}");
        }
        std::fs::write(dir.join("start"), "").unwrap();
        submitter
    }

    #[test]
    fn windows_acp_owner_survives_submitter_job_shutdown() {
        let dir = tempfile::tempdir().unwrap();
        let job = submitter_job(true);
        let mut submitter = start_submitter(&job, dir.path());
        let outcome = dir.path().join("submitter");
        wait_for_file(&outcome);
        assert_eq!(std::fs::read_to_string(outcome).unwrap(), "spawned");
        let owner_file = dir.path().join("owner");
        wait_for_file(&owner_file);
        let pid = std::fs::read_to_string(owner_file).unwrap().parse::<u32>().unwrap();
        let owner = unsafe { OpenProcess(PROCESS_SYNCHRONIZE | PROCESS_TERMINATE, 0, pid) };
        assert!(!owner.is_null(), "open queue owner PID {pid}");
        // SAFETY: OpenProcess transferred ownership of the new handle.
        let owner = unsafe { OwnedHandle::from_raw_handle(owner) };

        drop(job);
        let submitter_wait = unsafe { WaitForSingleObject(submitter.as_raw_handle(), 5000) };
        let owner_wait = unsafe { WaitForSingleObject(owner.as_raw_handle(), 0) };
        // Always clean up the detached fixture before asserting.
        let _ = unsafe { TerminateProcess(owner.as_raw_handle(), 0) };
        let owner_exit = unsafe { WaitForSingleObject(owner.as_raw_handle(), 5000) };

        eprintln!("submitter PID {} exit observation: {submitter_wait}", submitter.id());
        eprintln!("owner PID {pid}, live observation: {owner_wait}, fixture exit: {owner_exit}");
        assert_eq!(submitter_wait, WAIT_OBJECT_0);
        assert!(!submitter.wait().unwrap().success());
        assert_eq!(owner_wait, WAIT_TIMEOUT);
        assert_eq!(owner_exit, WAIT_OBJECT_0);
    }

    #[test]
    fn windows_acp_owner_rejects_host_job_that_forbids_breakaway() {
        let dir = tempfile::tempdir().unwrap();
        let job = submitter_job(false);
        let mut submitter = start_submitter(&job, dir.path());
        let outcome = dir.path().join("submitter");
        wait_for_file(&outcome);
        assert_eq!(std::fs::read_to_string(outcome).unwrap(), "rejected");
        assert!(!dir.path().join("owner").exists());
        drop(job);
        let observed = unsafe { WaitForSingleObject(submitter.as_raw_handle(), 5000) };
        eprintln!("submitter PID {} exit observation: {observed}", submitter.id());
        assert_eq!(observed, WAIT_OBJECT_0);
        let _ = submitter.wait().unwrap();
    }
}

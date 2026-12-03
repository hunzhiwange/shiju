use super::*;
use vw_api_transport::{TenantScope, UserId};

fn owner(user: &str) -> Owner {
    Owner {
        tenant: TenantScope::new("platform", "company")
            .unwrap()
            .with_user_id(UserId::new(user).unwrap()),
        principal: user.into(),
        host: "local".into(),
    }
}

#[test]
fn windows_kimi_login_exact_command_cannot_inherit_model_credentials() {
    let home = Path::new(r"C:\private\login");
    let executable = Path::new(r"C:\private\kimi.exe");
    let bash = Path::new(r"C:\Git\bin\bash.exe");
    for (region, name) in [(AuthRegion::Global, "global"), (AuthRegion::MainlandCn, "mainland-cn")]
    {
        let cmd = command(executable, bash, home, Path::new(r"C:\Windows"), region).unwrap();
        let cmd = cmd.as_std();
        assert_eq!(cmd.get_program(), executable.as_os_str());
        assert_eq!(cmd.get_args().collect::<Vec<_>>(), ["acp", "--login", "--region", name]);
        assert_eq!(cmd.get_current_dir(), Some(home));
        let env = cmd
            .get_envs()
            .filter_map(|(key, value)| value.map(|value| (key, value)))
            .collect::<std::collections::HashMap<_, _>>();
        assert_eq!(env[std::ffi::OsStr::new("KIMI_SHELL_PATH")], bash.as_os_str());
        assert_eq!(env[std::ffi::OsStr::new("KIMI_CODE_NO_AUTO_UPDATE")], "1");
        assert_eq!(env[std::ffi::OsStr::new("KIMI_CODE_HOME")], home.join("kimi").as_os_str());
        assert!(!env.keys().any(|key| key.to_string_lossy().contains("TOKEN")));
        assert!(!env.contains_key(std::ffi::OsStr::new("VW_ACP_LAUNCH_REFERENCE")));
        assert!(!env.contains_key(std::ffi::OsStr::new("BASH_ENV")));
        assert!(!env.contains_key(std::ffi::OsStr::new("NODE_OPTIONS")));
    }
}

#[test]
fn windows_kimi_login_state_is_stable_and_separate_by_user_tenant_host_and_region() {
    let alice = state_id(&owner("alice"), AuthRegion::Global).unwrap();
    assert_eq!(alice, state_id(&owner("alice"), AuthRegion::Global).unwrap());
    assert_ne!(alice, state_id(&owner("bob"), AuthRegion::Global).unwrap());
    assert_ne!(alice, state_id(&owner("alice"), AuthRegion::MainlandCn).unwrap());
    let mut company = owner("alice");
    company.tenant = TenantScope::new("platform", "other").unwrap();
    assert_ne!(alice, state_id(&company, AuthRegion::Global).unwrap());
    let mut host = owner("alice");
    host.host = "other".into();
    assert_ne!(alice, state_id(&host, AuthRegion::Global).unwrap());
}

#[test]
fn windows_kimi_login_bash_requires_the_host_digest_and_native_pe_architecture() {
    let root = tempfile::tempdir().unwrap();
    let path = root.path().join("bash.exe");
    let mut image = vec![0u8; 128];
    image[..2].copy_from_slice(b"MZ");
    image[60..64].copy_from_slice(&64u32.to_le_bytes());
    image[64..68].copy_from_slice(b"PE\0\0");
    image[68..70].copy_from_slice(&0x8664u16.to_le_bytes());
    image[86..88].copy_from_slice(&2u16.to_le_bytes());
    image[88..90].copy_from_slice(&0x20bu16.to_le_bytes());
    std::fs::write(&path, &image).unwrap();
    let digest = hex::encode(Sha256::digest(&image));
    verify_bash(&mut File::open(&path).unwrap(), &digest, "x86_64").unwrap();
    assert!(verify_bash(&mut File::open(&path).unwrap(), &digest, "aarch64").is_err());
    assert!(verify_bash(&mut File::open(&path).unwrap(), &"0".repeat(64), "x86_64").is_err());
    assert!(verify_bash(&mut File::open(&path).unwrap(), "not-a-digest", "x86_64").is_err());
}

#[test]
fn windows_kimi_login_output_is_bounded_and_cannot_return_after_cancellation() {
    let mut state = Snapshot::running("fixture".into());
    append(&mut state, "用户授权".repeat(OUTPUT_LIMIT).as_bytes());
    assert!(state.output.len() <= OUTPUT_LIMIT);
    assert!(state.truncated);
    state.clear_challenge();
    append(&mut state, b"late-private-device-code");
    assert!(state.output.is_empty());
}

#[tokio::test]
async fn windows_kimi_login_capture_preserves_split_utf8() {
    use tokio::io::AsyncWriteExt;
    let state = Arc::new(Mutex::new(Snapshot::running("fixture".into())));
    let (mut input, output) = tokio::io::duplex(8);
    let capture = tokio::spawn(capture(output, state.clone()));
    for byte in "用户授权".as_bytes() {
        input.write_all(&[*byte]).await.unwrap();
        tokio::task::yield_now().await;
    }
    drop(input);
    capture.await.unwrap();
    assert_eq!(state.lock().output, "用户授权");
}

#[tokio::test]
async fn windows_kimi_login_job_clears_output_and_reports_only_after_cleanup() {
    let parent = PathBuf::from(std::env::var_os("LOCALAPPDATA").unwrap());
    let home = config_runtime_paths::windows_private_dir::PrivateTempDir::new_in(
        &parent,
        "kimi-login-test-",
    )
    .unwrap();
    let system = PathBuf::from(std::env::var_os("SystemRoot").unwrap());
    let mut cmd = Command::new(system.join("System32/cmd.exe"));
    cmd.args(["/d", "/c", "echo private-device-code"])
        .env_clear()
        .env("SystemRoot", &system)
        .current_dir(home.path())
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let state = Arc::new(Mutex::new(Snapshot::running("fixture".into())));
    let prepared = Prepared {
        command: cmd,
        _images: vec![],
        _home: DirectoryGuard::open_private(home.path(), false).unwrap(),
        _lock: login_lock(home.path()).unwrap(),
    };
    let (_cancel, cancelled) = oneshot::channel();
    // The harmless process exercises the real Job lifecycle, not Kimi authentication.
    spawn(prepared, state.clone(), cancelled).unwrap();
    tokio::time::timeout(Duration::from_secs(20), async {
        while state.lock().finished.is_none() {
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    })
    .await
    .unwrap();
    let state = state.lock();
    assert_eq!(state.phase, Phase::Completed);
    assert_eq!(state.exit_code, Some(0));
    assert!(state.output.is_empty());
}

#[tokio::test]
async fn windows_kimi_login_timeout_and_cancel_reap_the_job_and_clear_the_challenge() {
    for timed_out in [false, true] {
        let parent = PathBuf::from(std::env::var_os("LOCALAPPDATA").unwrap());
        let home = config_runtime_paths::windows_private_dir::PrivateTempDir::new_in(
            &parent,
            "kimi-login-test-",
        )
        .unwrap();
        let system = PathBuf::from(std::env::var_os("SystemRoot").unwrap());
        let mut cmd = Command::new(system.join("System32/WindowsPowerShell/v1.0/powershell.exe"));
        cmd.args([
            "-NoLogo",
            "-NoProfile",
            "-NonInteractive",
            "-Command",
            "Write-Output 'private-challenge'; Start-Sleep -Seconds 60",
        ])
        .env_clear()
        .env("SystemRoot", &system)
        .current_dir(home.path())
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
        let state = Arc::new(Mutex::new(Snapshot::running("fixture".into())));
        let prepared = Prepared {
            command: cmd,
            _images: vec![],
            _home: DirectoryGuard::open_private(home.path(), false).unwrap(),
            _lock: login_lock(home.path()).unwrap(),
        };
        let (cancel, cancelled) = oneshot::channel();
        spawn_with_timeout(
            prepared,
            state.clone(),
            cancelled,
            if timed_out { Duration::from_millis(50) } else { LOGIN_TIMEOUT },
        )
        .unwrap();
        if !timed_out {
            cancel.send(()).unwrap();
        }
        tokio::time::timeout(Duration::from_secs(20), async {
            while state.lock().finished.is_none() {
                tokio::time::sleep(Duration::from_millis(10)).await;
            }
        })
        .await
        .unwrap();
        let state = state.lock();
        assert_eq!(state.phase, if timed_out { Phase::TimedOut } else { Phase::Cancelled });
        assert!(state.hide_output);
        assert!(state.output.is_empty());
    }
}

#[test]
fn windows_kimi_login_lock_excludes_other_gateway_processes_without_overwriting_state() {
    let parent = PathBuf::from(std::env::var_os("LOCALAPPDATA").unwrap());
    let home = config_runtime_paths::windows_private_dir::PrivateTempDir::new_in(
        &parent,
        "kimi-login-test-",
    )
    .unwrap();
    let first = login_lock(home.path()).unwrap();
    assert!(matches!(login_lock(home.path()), Err(AuthErrorCode::Conflict)));
    assert_eq!(std::fs::metadata(home.path().join(".login-lock")).unwrap().len(), 0);
    drop(first);
    let _next = login_lock(home.path()).unwrap();
}

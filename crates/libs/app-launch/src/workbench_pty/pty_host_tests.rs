use std::{
    process::Command,
    thread,
    time::{Duration, Instant},
};

use serde_json::json;

use super::{HostPaths, PtyHostClient, PtySize, serve_with_options};

#[test]
fn pty_host_preserves_live_process_and_replay_cursor_across_client_reconnect() {
    let temp = tempfile::tempdir().unwrap();
    let state_root = temp.path().canonicalize().unwrap();
    let workspace = state_root.join("workspace");
    std::fs::create_dir_all(&workspace).unwrap();

    let (client_1, _server) =
        PtyHostClient::in_process(state_root.clone(), Duration::from_secs(30)).unwrap();

    let mut cmd = Command::new("/bin/sh");
    cmd.current_dir(&workspace).args([
        "-c",
        r#"stty -echo; printf 'BOOT:%s\n' "$$"; while IFS= read -r line; do printf 'REPLY:%s:%s\n' "$$" "$line"; done"#,
    ]);

    let pty_1 = client_1
        .spawn(
            "ses-shell-1".into(),
            &cmd,
            PtySize { rows: 24, cols: 80 },
            json!({"kind": "shell", "cwd": workspace}),
        )
        .unwrap();
    let original_pid = pty_1.pid();
    assert!(original_pid > 0);

    let mut cursor = 0;
    let mut initial = Vec::new();
    let expected_boot = format!("BOOT:{original_pid}");
    let deadline = Instant::now() + Duration::from_secs(3);
    while Instant::now() < deadline {
        let out = pty_1.read(cursor, Duration::from_millis(200)).unwrap();
        cursor = out.next;
        initial.extend_from_slice(&out.bytes);
        if String::from_utf8_lossy(&initial).contains(&expected_boot) {
            break;
        }
    }
    assert!(String::from_utf8_lossy(&initial).contains(&expected_boot));

    // Write input right before dropping the first gateway client handle.
    pty_1.write_and_resize(None, b"across-restart\n").unwrap();
    drop(pty_1);
    drop(client_1);

    // Reconnect a brand-new client instance to the same state_root (simulating restarted gateway).
    let client_2 = PtyHostClient::daemon(state_root.clone(), "/nonexistent/shiju".into());
    let listed = client_2.list_if_running().unwrap();
    assert_eq!(listed.len(), 1);
    assert_eq!(listed[0].id, "ses-shell-1");
    assert_eq!(listed[0].pid, original_pid);
    assert_eq!(listed[0].exit_raw, None);
    assert_eq!(listed[0].metadata["kind"], "shell");

    let pty_2 = client_2.attach_existing("ses-shell-1".into(), listed[0].pid, listed[0].exit_raw);
    let expected_reply = format!("REPLY:{original_pid}:across-restart");
    let mut resumed = Vec::new();
    let deadline = Instant::now() + Duration::from_secs(3);
    while Instant::now() < deadline {
        let out = pty_2.read(cursor, Duration::from_millis(200)).unwrap();
        assert_eq!(out.start, cursor);
        assert!(!out.truncated);
        cursor = out.next;
        resumed.extend_from_slice(&out.bytes);
        if String::from_utf8_lossy(&resumed).contains(&expected_reply) {
            break;
        }
    }
    assert!(String::from_utf8_lossy(&resumed).contains(&expected_reply));

    // Explicit user stop terminates and removes the hosted session.
    let _ = pty_2.stop().unwrap();
    assert!(client_2.list_if_running().unwrap().is_empty());
}

#[test]
fn pty_host_singleton_flock_and_idle_auto_exit_clean_up_resources() {
    let temp = tempfile::tempdir().unwrap();
    let state_root = temp.path().canonicalize().unwrap();
    let workspace = state_root.join("workspace");
    std::fs::create_dir_all(&workspace).unwrap();

    let server_root = state_root.clone();
    let server =
        thread::spawn(move || serve_with_options(&server_root, Duration::from_millis(250), None));

    let client = PtyHostClient::daemon(state_root.clone(), "/nonexistent/shiju".into());
    let deadline = Instant::now() + Duration::from_secs(3);
    while client.ping().is_err() {
        assert!(Instant::now() < deadline, "PTY host did not start in time");
        thread::sleep(Duration::from_millis(10));
    }

    // A competing server on the same state_root must exit cleanly via flock without disrupting the primary.
    assert!(serve_with_options(&state_root, Duration::from_secs(5), None).is_ok());
    assert!(client.ping().is_ok());

    // Keep one live session longer than the 250ms idle timeout: server must NOT exit while non-empty.
    let mut cmd = Command::new("/bin/cat");
    cmd.current_dir(&workspace);
    let pty = client
        .spawn("ses-keepalive".into(), &cmd, PtySize { rows: 24, cols: 80 }, json!({}))
        .unwrap();
    thread::sleep(Duration::from_millis(450));
    assert!(client.ping().is_ok());

    // Once stopped and empty, the server automatically exits and unlinks socket & auth token.
    let _ = pty.stop().unwrap();
    server.join().unwrap().unwrap();

    let paths = HostPaths::resolve(&state_root).unwrap();
    assert!(!paths.auth_path.exists());
    assert!(!paths.socket_path.exists());
}

#[test]
fn hosted_pty_combined_status_populates_cached_exit_after_process_finishes() {
    let temp = tempfile::tempdir().unwrap();
    let state_root = temp.path().canonicalize().unwrap();
    let workspace = state_root.join("workspace");
    std::fs::create_dir_all(&workspace).unwrap();

    let (client, _server) = PtyHostClient::in_process(state_root, Duration::from_secs(30)).unwrap();

    let mut cmd = Command::new("/bin/sh");
    cmd.current_dir(&workspace).args(["-c", "exit 0"]);
    let pty =
        client.spawn("ses-short".into(), &cmd, PtySize { rows: 24, cols: 80 }, json!({})).unwrap();

    let deadline = Instant::now() + Duration::from_secs(3);
    loop {
        let status = pty.status(Some("agy")).unwrap();
        if let Some(exit) = status.exit_status() {
            assert!(exit.success());
            assert_eq!(pty.cached_exit_status(), Some(exit));
            break;
        }
        assert!(Instant::now() < deadline, "hosted process did not exit in time");
        thread::sleep(Duration::from_millis(15));
    }
}

use super::*;

#[cfg(target_os = "macos")]
#[test]
fn bundled_computer_use_is_discovered_after_moving_the_app() {
    let temp = tempfile::tempdir().unwrap();
    let old_contents = temp.path().join("ShiJu.app/Contents");
    let new_contents = temp.path().join("Moved ShiJu.app/Contents");
    let app = Path::new("Helpers/ShiJu Computer Use.app");
    let binary = app.join("Contents/MacOS/shiju-computer-use");
    let source = old_contents.join(&binary);
    fs::create_dir_all(source.parent().unwrap()).unwrap();
    fs::write(&source, "helper").unwrap();

    let old_app = installed_package_helper(&old_contents.join("MacOS/shiju")).unwrap();
    assert_eq!(old_app, old_contents.join(app));

    fs::rename(old_contents.parent().unwrap(), new_contents.parent().unwrap()).unwrap();
    let new_app = installed_package_helper(&new_contents.join("MacOS/shiju")).unwrap();
    assert_eq!(new_app, new_contents.join(app));
    assert!(installed_package_helper(&old_contents.join("MacOS/shiju")).is_none());
}

#[cfg(unix)]
fn write_test_cli(path: &Path) {
    use std::os::unix::fs::PermissionsExt;

    fs::write(
        path,
        r#"#!/bin/sh
if [ "$1" = "--version" ]; then
  printf '%s\n' 'vibewindow test'
  exit 0
fi
case "$*" in
  *fail-stderr*) printf '%s\n' 'stderr failure' >&2; exit 7 ;;
  *fail-stdout*) printf '%s\n' 'stdout failure'; exit 8 ;;
  *) printf '%s\n' "ok:$*"; exit 0 ;;
esac
"#,
    )
    .expect("write test cli");
    fs::set_permissions(path, fs::Permissions::from_mode(0o755)).expect("chmod test cli");
}

#[test]
fn gateway_runtime_endpoint_normalizes_blank_host_and_zero_port() {
    let endpoint = GatewayRuntimeEndpoint::new("  ", 0);

    assert_eq!(endpoint.host, "127.0.0.1");
    assert_eq!(endpoint.port, 1);
    assert_eq!(endpoint.connect_host(), "127.0.0.1");
    assert_eq!(endpoint.describe(), "127.0.0.1:1");
}

#[test]
fn gateway_runtime_endpoint_maps_unspecified_hosts_for_local_connections() {
    for (host, expected) in [
        ("0.0.0.0", "127.0.0.1"),
        ("::", "::1"),
        ("[::]", "::1"),
        ("[::1]", "::1"),
        ("localhost", "localhost"),
    ] {
        let endpoint = GatewayRuntimeEndpoint::new(host, 42617);
        assert_eq!(endpoint.connect_host(), expected, "host={host}");
    }
}

#[test]
fn local_gateway_host_recognizes_normalized_loopback_forms_only() {
    for host in ["", " 127.0.0.1 ", "LOCALHOST", "[::1]", "0.0.0.0", "[::]"] {
        assert!(is_local_gateway_host(host), "host={host}");
    }
    for host in ["127.0.0.2", "gateway.internal", "localhost.example.com"] {
        assert!(!is_local_gateway_host(host), "host={host}");
    }
}

#[test]
fn format_cli_command_keeps_argument_order_and_empty_argument_list() {
    let cli = Path::new("/opt/Vibe Window/vibewindow");

    assert_eq!(format_cli_command(cli, &[]), "/opt/Vibe Window/vibewindow");
    assert_eq!(
        format_cli_command(cli, &["service", "install"]),
        "/opt/Vibe Window/vibewindow service install",
    );
}

#[test]
fn same_file_contents_distinguishes_equal_length_and_different_length_files() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let left = tmp.path().join("left");
    let right = tmp.path().join("right");
    fs::write(&left, b"same").expect("write left");
    fs::write(&right, b"same").expect("write right");

    assert!(same_file_contents(&left, &right).expect("compare equal files"));

    fs::write(&right, b"diff").expect("rewrite right with equal length");
    assert!(!same_file_contents(&left, &right).expect("compare unequal bytes"));

    fs::write(&right, b"longer").expect("rewrite right with different length");
    assert!(!same_file_contents(&left, &right).expect("compare unequal lengths"));
}

#[test]
fn same_file_contents_reports_missing_metadata_path() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let missing = tmp.path().join("missing");
    let present = tmp.path().join("present");
    fs::write(&present, b"content").expect("write present file");

    let error = same_file_contents(&missing, &present).expect_err("missing file should fail");

    assert!(error.contains("读取文件元数据失败"));
    assert!(error.contains(missing.to_string_lossy().as_ref()));
}

#[cfg(all(target_os = "macos", target_arch = "aarch64"))]
#[test]
fn sync_aionrs_bridge_backfills_and_updates_installed_gateway() {
    use std::os::unix::fs::PermissionsExt;

    let temp = tempfile::tempdir().unwrap();
    let source_cli = temp.path().join("shiju");
    let target_cli = temp.path().join("bin/shiju");
    fs::create_dir_all(target_cli.parent().unwrap()).unwrap();
    fs::write(&target_cli, b"existing gateway").unwrap();
    let source = source_cli.with_file_name("aionrs-acp");
    let target = target_cli.with_file_name("aionrs-acp");

    fs::write(&source, b"bridge v1").unwrap();
    sync_aionrs_bridge(&source_cli, &target_cli).unwrap();
    assert_eq!(fs::read(&target).unwrap(), b"bridge v1");
    assert_ne!(fs::metadata(&target).unwrap().permissions().mode() & 0o100, 0);

    fs::write(&source, b"bridge v2").unwrap();
    sync_aionrs_bridge(&source_cli, &target_cli).unwrap();
    assert_eq!(fs::read(&target).unwrap(), b"bridge v2");
    assert_eq!(fs::read(&target_cli).unwrap(), b"existing gateway");
}

#[cfg(unix)]
#[test]
fn install_cli_from_source_atomically_replaces_running_target() {
    use std::io::{Read, Seek, SeekFrom};

    let tmp = tempfile::tempdir().expect("tempdir");
    let source = tmp.path().join("source-shiju");
    let target = tmp.path().join("shiju");
    write_test_cli(&source);
    fs::write(&target, b"old running executable").expect("write old target");
    let mut running_file = fs::File::open(&target).expect("open running target");

    install_cli_from_source(&source, &target).expect("install cli atomically");

    assert!(same_file_contents(&source, &target).expect("compare installed cli"));
    running_file.seek(SeekFrom::Start(0)).expect("rewind old target");
    let mut old_contents = String::new();
    running_file.read_to_string(&mut old_contents).expect("read old target handle");
    assert_eq!(old_contents, "old running executable");
    assert!(!tmp.path().join(format!(".shiju.installing-{}", std::process::id())).exists());
}

#[test]
fn ensure_profile_contains_path_creates_parent_and_is_idempotent() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let profile = tmp.path().join("nested").join("profile");
    let install_dir = tmp.path().join("bin");

    assert!(ensure_profile_contains_path(&profile, &install_dir).expect("first profile update"));
    assert!(profile.exists());
    assert!(!ensure_profile_contains_path(&profile, &install_dir).expect("second profile update"));

    let content = fs::read_to_string(&profile).expect("read profile");
    assert_eq!(content.matches(install_dir.to_string_lossy().as_ref()).count(), 1);
    assert!(content.ends_with('\n'));
}

#[test]
fn ensure_profile_contains_path_adds_separator_after_existing_content() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let profile = tmp.path().join("profile");
    let install_dir = tmp.path().join("bin");
    fs::write(&profile, "existing setting").expect("write existing profile");

    assert!(ensure_profile_contains_path(&profile, &install_dir).expect("profile update"));

    let content = fs::read_to_string(&profile).expect("read profile");
    assert!(content.starts_with("existing setting\n"));
    assert!(content.ends_with('\n'));
}

#[test]
fn ensure_profile_contains_path_accepts_existing_install_path_reference() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let profile = tmp.path().join("profile");
    let install_dir = tmp.path().join("bin");
    let existing = format!("tool_path={}\n", install_dir.display());
    fs::write(&profile, &existing).expect("write existing profile");

    assert!(!ensure_profile_contains_path(&profile, &install_dir).expect("existing path check"));
    assert_eq!(fs::read_to_string(&profile).expect("read profile"), existing);
}

#[test]
fn resolve_gateway_socket_address_accepts_numeric_loopback() {
    let endpoint = GatewayRuntimeEndpoint::new("127.0.0.1", 42617);
    let address = resolve_gateway_socket_address(&endpoint).expect("numeric address");

    assert_eq!(address.ip().to_string(), "127.0.0.1");
    assert_eq!(address.port(), 42617);
}

#[test]
fn resolve_gateway_socket_address_rejects_malformed_host_text() {
    let endpoint = GatewayRuntimeEndpoint::new("invalid\0host", 42617);

    assert_eq!(resolve_gateway_socket_address(&endpoint), None);
}

#[test]
fn cli_binary_name_matches_current_platform() {
    let expected = if cfg!(windows) { "shiju.exe" } else { "shiju" };
    assert_eq!(cli_binary_name(), expected);
}

#[test]
fn service_install_is_required_for_outdated_or_missing_service() {
    let old = serde_json::json!({"status":"ok", "build_id":"old"});
    let current = serde_json::json!({"status":"ok", "build_id":"current"});
    assert!(service_install_required(false, false, None, "current", false));
    assert!(service_install_required(true, true, Some(&old), "current", false));
    assert!(!service_install_required(true, true, Some(&current), "current", false));
    assert!(!service_install_required(true, false, None, "current", false));
}

#[test]
fn unresponsive_service_can_be_replaced_once_while_startup_is_pending() {
    assert!(service_install_required(true, true, None, "current", false));
    assert!(!service_install_required(true, true, None, "current", true));
    assert!(service_install_required(false, false, None, "current", true));
    let old = serde_json::json!({"status":"ok", "build_id":"old"});
    assert!(service_install_required(true, true, Some(&old), "current", true));
}

#[cfg(target_os = "macos")]
#[test]
fn launchd_matches_the_exact_job_even_between_processes() {
    assert!(launchd_service_loaded("PID\tStatus\tLabel\n42\t0\tcom.vibewindow.daemon\n"));
    assert!(launchd_service_loaded("-\t1\tcom.vibewindow.daemon"));
    assert!(!launchd_service_loaded("42\t0\tcom.vibewindow.daemon.dev"));
}

#[cfg(unix)]
#[test]
fn cli_command_helpers_return_trimmed_stdout_and_prefer_stderr_failures() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let cli = tmp.path().join("shiju");
    let config_dir = tmp.path().join("config");
    fs::create_dir_all(&config_dir).expect("config dir");
    write_test_cli(&cli);

    assert_eq!(cli_version(&cli).as_deref(), Ok("vibewindow test"));
    assert_eq!(
        run_cli_command(&cli, &config_dir, &["service", "install"]).expect("success"),
        format!("ok:--config-dir {} service install", config_dir.display())
    );

    let stderr_error =
        run_cli_command(&cli, &config_dir, &["fail-stderr"]).expect_err("stderr failure");
    assert!(stderr_error.contains("fail-stderr"));
    assert!(stderr_error.contains("stderr failure"));

    let stdout_error =
        run_cli_command(&cli, &config_dir, &["fail-stdout"]).expect_err("stdout failure");
    assert!(stdout_error.contains("stdout failure"));
}

#[test]
fn load_gateway_runtime_endpoint_prefers_local_server_and_defaults_missing_port() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let config_dir = config_runtime_paths::home_config_dir(tmp.path());
    fs::create_dir_all(&config_dir).expect("config dir");
    let config = GatewayClientSystemSettingsConfig {
        host: "gateway.internal".to_string(),
        port: 5000,
        servers: vec![
            GatewayClientServerConfig {
                id: "remote".to_string(),
                host: "gateway.internal".to_string(),
                port: 5000,
                ..GatewayClientServerConfig::default()
            },
            GatewayClientServerConfig {
                id: "local".to_string(),
                host: "::".to_string(),
                port: 0,
                platform_id: "20000".to_string(),
                company_id: "200000001".to_string(),
                ..GatewayClientServerConfig::default()
            },
        ],
        ..GatewayClientSystemSettingsConfig::default()
    };
    fs::write(
        config_dir.join("gateway-client-bootstrap.json"),
        serde_json::to_string(&config).expect("serialize config"),
    )
    .expect("write config");

    let endpoint = load_gateway_runtime_endpoint(tmp.path()).expect("endpoint");

    assert_eq!(endpoint.host, "::");
    assert_eq!(endpoint.connect_host(), "::1");
    assert_eq!(endpoint.port, DEFAULT_GATEWAY_PORT);
    assert_eq!(endpoint.tenant_scope.platform_id().as_ref(), "20000");
    assert_eq!(endpoint.tenant_scope.company_id().as_ref(), "200000001");
}

#[test]
fn load_gateway_runtime_endpoint_uses_defaults_for_missing_or_invalid_cache() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let endpoint = load_gateway_runtime_endpoint(tmp.path()).expect("default endpoint");
    assert_eq!(endpoint.host, "127.0.0.1");
    assert_eq!(endpoint.port, DEFAULT_GATEWAY_PORT);

    let config_dir = config_runtime_paths::home_config_dir(tmp.path());
    fs::create_dir_all(&config_dir).expect("config dir");
    fs::write(config_dir.join("gateway-client-bootstrap.json"), "{bad json").expect("bad config");
    let invalid_endpoint = load_gateway_runtime_endpoint(tmp.path()).expect("invalid endpoint");
    assert_eq!(invalid_endpoint.host, "127.0.0.1");
    assert_eq!(invalid_endpoint.port, DEFAULT_GATEWAY_PORT);
}

#[test]
fn gateway_health_ready_rejects_non_ok_http_responses() {
    use std::net::TcpListener;

    for response in [
        b"HTTP/1.1 500 ERROR\r\nContent-Length: 15\r\nConnection: close\r\n\r\n{\"status\":\"ok\"}"
            .as_slice(),
        b"HTTP/1.1 200 OK\r\nContent-Length: 18\r\nConnection: close\r\n\r\n{\"status\":\"bad\"}"
            .as_slice(),
        b"\r\n".as_slice(),
    ] {
        let listener = TcpListener::bind("127.0.0.1:0").expect("bind health stub");
        let port = listener.local_addr().expect("address").port();
        let response = response.to_vec();
        let server = std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().expect("accept health probe");
            let _ = stream.write_all(&response);
        });
        let endpoint = GatewayRuntimeEndpoint::new("127.0.0.1", port);

        assert!(!gateway_health_ready(&endpoint));
        server.join().expect("health stub should finish");
    }
}

#[test]
fn wait_for_gateway_build_respects_zero_timeout() {
    let endpoint = GatewayRuntimeEndpoint::new("127.0.0.1", 1);

    assert!(!wait_for_gateway_build(&endpoint, "expected-build", Duration::ZERO));
}

#[test]
fn gateway_build_id_reads_running_executable_identity() {
    use std::net::TcpListener;

    let listener = TcpListener::bind("127.0.0.1:0").expect("bind health stub");
    let port = listener.local_addr().expect("address").port();
    let body = r#"{"status":"ok","build_id":"build-123"}"#;
    let response = format!(
        "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    );
    let server = std::thread::spawn(move || {
        let (mut stream, _) = listener.accept().expect("accept health probe");
        let mut request = [0_u8; 2048];
        assert!(stream.read(&mut request).expect("read health request") > 0);
        stream.write_all(response.as_bytes()).expect("write health response");
    });
    let endpoint = GatewayRuntimeEndpoint::new("127.0.0.1", port);

    assert_eq!(gateway_build_id(&endpoint).as_deref(), Some("build-123"));
    server.join().expect("health stub should finish");
}

#[test]
fn same_file_contents_streams_multi_chunk_files_and_detects_trailing_byte_diff() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let left = tmp.path().join("left.bin");
    let right = tmp.path().join("right.bin");

    // Larger than 3 * 64KB chunks to exercise multi-block streaming.
    let mut payload = vec![0x5a_u8; FILE_STREAM_BUFFER_SIZE * 3 + 137];
    for (idx, byte) in payload.iter_mut().enumerate() {
        *byte = (idx % 251) as u8;
    }
    fs::write(&left, &payload).expect("write left");
    fs::write(&right, &payload).expect("write right");
    assert!(same_file_contents(&left, &right).expect("equal large files"));

    // Mutate only the final byte of the file.
    let mut modified = payload.clone();
    *modified.last_mut().expect("non-empty") ^= 0x01;
    fs::write(&right, &modified).expect("write modified right");
    assert!(!same_file_contents(&left, &right).expect("trailing byte diff detected"));

    // Unequal length short-circuits before reading.
    modified.push(0x42);
    fs::write(&right, &modified).expect("write longer right");
    assert!(!same_file_contents(&left, &right).expect("length mismatch detected"));

    // Empty files match.
    fs::write(&left, b"").expect("write empty left");
    fs::write(&right, b"").expect("write empty right");
    assert!(same_file_contents(&left, &right).expect("empty files match"));
}

#[test]
fn streaming_compare_and_copy_hashes_match_build_identity_across_boundaries() {
    let tmp = tempfile::tempdir().expect("tempdir");
    for size in [0_usize, 1, 55, 56, 63, 64, 65, 128, FILE_STREAM_BUFFER_SIZE * 2 + 37] {
        let data: Vec<u8> = (0..size).map(|i| ((i * 31 + 17) & 0xff) as u8).collect();
        let src = tmp.path().join(format!("src-{size}.bin"));
        let dst = tmp.path().join(format!("dst-{size}.bin"));
        fs::write(&src, &data).expect("write src");

        let expected = build_identity::executable_build_id(&src).expect("build_identity hash");
        let copied_hash = copy_file_and_hash(&src, &dst).expect("copy and hash");
        assert_eq!(copied_hash, expected, "copy_file_and_hash mismatch for size={size}");

        let compared_hash = compare_files_and_hash_left(&dst, &src)
            .expect("compare and hash")
            .expect("identical files should return hash");
        assert_eq!(compared_hash, expected, "compare_files_and_hash_left mismatch for size={size}");
    }
}

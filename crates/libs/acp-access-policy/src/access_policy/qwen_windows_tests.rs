use super::*;

#[test]
fn windows_qwen_node_and_script_must_share_the_fixed_layout() {
    let command = r"C:\private\Qwen 中文\qwen-code\node\node.exe";
    let script = r"C:\private\Qwen 中文\qwen-code\lib\cli-entry.js";
    assert_eq!(runtime_root(command, script), Some(PathBuf::from(r"C:\private\Qwen 中文")));
    assert!(runtime_root("node.exe", script).is_none());
    assert!(runtime_root(command, r"C:\other\cli-entry.js").is_none());
    assert!(runtime_root(r"C:\private\..\qwen-code\node\node.exe", script).is_none());
}

#[test]
fn windows_qwen_permission_route_accepts_only_owned_loopback() {
    assert!(loopback_url("http://127.0.0.1:12345/v1"));
    for endpoint in [
        "http://127.0.0.1:0/v1",
        "http://127.0.0.1:65536/v1",
        "http://localhost:12345/v1",
        "https://127.0.0.1:12345/v1",
        "http://127.0.0.1:12345/v1?key=other",
    ] {
        assert!(!loopback_url(endpoint));
    }
}

#[test]
#[ignore = "requires the prepared full x64 runtime on native Windows"]
fn windows_qwen_permission_identity_matches_reviewed_tree() {
    let root = PathBuf::from(
        std::env::var_os("SHIJU_QWEN_WINDOWS_REVIEWED_RUNTIME")
            .expect("set the prepared runtime directory"),
    );
    let command = root.join("qwen-code/node/node.exe");
    let args = vec![
        root.join("qwen-code/lib/cli-entry.js").to_str().unwrap().into(),
        "--acp".into(),
        "--experimental-skills".into(),
        "--shiju-model-source".into(),
        "--auth-type".into(),
        "openai".into(),
        "--model".into(),
        "shiju-0123456789abcdef0123456789abcdef".into(),
        "--openai-base-url".into(),
        "http://127.0.0.1:12345/v1".into(),
    ];
    assert_eq!(fingerprint(&root).as_deref(), Some(FINGERPRINT));
    assert!(verified_entry(command.to_str().unwrap(), &args));
    let mut changed = args.clone();
    changed[0] = root.join("qwen-code/lib/cli.js").to_str().unwrap().into();
    assert!(!verified_entry(command.to_str().unwrap(), &changed));
    changed = args.clone();
    changed.push("--approval-mode".into());
    changed.push("yolo".into());
    assert!(!verified_entry(command.to_str().unwrap(), &changed));
}

use super::*;

#[test]
fn windows_qwen_node_and_script_must_share_the_fixed_layout() {
    let command = PathBuf::from(r"C:\private\Qwen 中文").join(NODE_ENTRY);
    let command = command.to_str().unwrap();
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
#[ignore = "requires the current architecture's complete runtime on native Windows"]
fn windows_qwen_permission_identity_matches_reviewed_tree() {
    let root = PathBuf::from(
        std::env::var_os("SHIJU_QWEN_WINDOWS_REVIEWED_RUNTIME")
            .expect("set the prepared runtime directory"),
    );
    let command = root.join(NODE_ENTRY);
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

#[test]
fn windows_qwen_local_and_managed_arguments_have_separate_permission_identities() {
    let local = vec![
        r"C:\private\qwen-code\lib\cli-entry.js".into(),
        "--acp".into(),
        "--experimental-skills".into(),
    ];
    assert_eq!(launch_source(&local), Some(LaunchSource::CliLocal));
    let mut managed = local.clone();
    managed.extend([
        "--shiju-model-source".into(),
        "--auth-type".into(),
        "openai".into(),
        "--model".into(),
        "shiju-0123456789abcdef0123456789abcdef".into(),
        "--openai-base-url".into(),
        "http://127.0.0.1:12345/v1".into(),
    ]);
    assert_eq!(launch_source(&managed), Some(LaunchSource::SessionModel));
    assert!(accepts_fingerprint(LaunchSource::CliLocal, NATIVE_FINGERPRINT));
    assert!(accepts_fingerprint(LaunchSource::CliLocal, FINGERPRINT));
    assert!(accepts_fingerprint(LaunchSource::SessionModel, FINGERPRINT));
    assert!(!accepts_fingerprint(LaunchSource::SessionModel, NATIVE_FINGERPRINT));
    assert!(!accepts_fingerprint(LaunchSource::CliLocal, &"0".repeat(64)));
    for flags in
        [vec!["--approval-mode", "yolo"], vec!["--resume", "foreign"], vec!["--model", "other"]]
    {
        let mut changed = local.clone();
        changed.extend(flags.into_iter().map(str::to_owned));
        assert_eq!(launch_source(&changed), None);
    }
}

#[test]
fn windows_qwen_permission_fingerprints_cover_the_compiled_installation_contract() {
    let contract: serde_json::Value = serde_json::from_str(include_str!(
        "../../../acp-agent-registry/src/managed_runtime/windows/qwen.json"
    ))
    .unwrap();
    let target = &contract[if cfg!(target_arch = "aarch64") { "aarch64" } else { "x86_64" }];
    let files = target["files"].as_object().unwrap();
    let original = target["original"].as_object().unwrap();
    let mut managed = Sha256::new();
    let mut native = Sha256::new();
    let mut entries = files.iter().collect::<Vec<_>>();
    entries.sort_by_key(|(name, _)| *name);
    for (name, value) in entries {
        for (digest, value) in
            [(&mut managed, value), (&mut native, original.get(name).unwrap_or(value))]
        {
            digest.update(name.as_bytes());
            digest.update([0]);
            digest.update(hex::decode(value.as_str().unwrap()).unwrap());
        }
    }
    assert_eq!(files.len(), FILE_COUNT);
    assert_eq!(hex::encode(managed.finalize()), FINGERPRINT);
    assert_eq!(hex::encode(native.finalize()), NATIVE_FINGERPRINT);
}

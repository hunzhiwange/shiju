use super::*;
use config_runtime_paths::windows_private_dir::{PrivateTempDir, create_or_verify};

fn fixture() -> (PrivateTempDir, Configuration, HashMap<String, String>) {
    let parent = PathBuf::from(std::env::var_os("LOCALAPPDATA").unwrap());
    let root = PrivateTempDir::new_in(&parent, "shiju-acp-launch-").unwrap();
    let reference = format!("vw-session-model:{}", "a".repeat(64));
    let data = Configuration {
        reference: reference.clone(),
        model: "fixture/model".into(),
        endpoint: "http://127.0.0.1:32101".into(),
        token: "fixture-request-token".into(),
        context: 32000,
        workspace: root.path().join("workspace"),
    };
    for name in ["models", "state", "workspace"] {
        create_or_verify(&root.path().join(name)).unwrap();
    }
    std::fs::write(
        root.path().join("junie.json"),
        serde_json::to_vec(&serde_json::json!({
            "reference": data.reference, "model": data.model, "endpoint": data.endpoint,
            "token": data.token, "context": data.context, "workspace": data.workspace,
        }))
        .unwrap(),
    )
    .unwrap();
    std::fs::write(
        root.path().join("models/shiju.json"),
        serde_json::to_vec(&model_profile(&data)).unwrap(),
    )
    .unwrap();
    let env = [
        (REFERENCE_ENV.into(), reference),
        (CONFIG_ENV.into(), root.path().join("junie.json").display().to_string()),
    ]
    .into();
    (root, data, env)
}

#[test]
fn windows_junie_builds_fixed_official_java_launch_and_pins_private_files() {
    let (root, data, env) = fixture();
    // Material validation is independent of real supplier installation; the
    // public verifier additionally attests every pinned payload before spawn.
    let lease =
        verify_material(r"C:\pinned\junie\junie.exe", &["--acp=true".into()], &env).unwrap();
    assert_eq!(lease.command(), Path::new(r"C:\pinned\junie\runtime\bin\java.exe"));
    assert_eq!(lease.workspace(), data.workspace);
    let args = lease.arguments();
    assert!(args.contains(&MAIN.to_owned()));
    assert!(args.contains(&"--model=custom:shiju".into()));
    assert!(args.contains(&format!("-Duser.home={}", root.path().join("state").display())));
    assert!(args.contains(&"--mcp-default-locations=false".into()));
    assert!(args.contains(&"--skill-default-locations=false".into()));
    assert!(!args.iter().any(|arg| arg.contains(&data.token)));
    assert!(std::fs::write(root.path().join("models/shiju.json"), b"changed").is_err());
    assert!(std::fs::write(root.path().join("junie.json"), b"changed").is_err());
    drop(lease);
    assert!(std::fs::write(root.path().join("models/shiju.json"), b"changed").is_ok());
}

#[test]
fn windows_junie_rejects_profile_redirection_or_mismatched_reference() {
    let (root, _, mut env) = fixture();
    std::fs::write(root.path().join("models/shiju.json"), b"{}").unwrap();
    assert_eq!(
        verify_material(r"C:\pinned\junie.exe", &["--acp=true".into()], &env).err().unwrap(),
        "Junie model profile differs from its binding"
    );
    env.insert(REFERENCE_ENV.into(), format!("vw-session-model:{}", "b".repeat(64)));
    assert_eq!(
        verify_material(r"C:\pinned\junie.exe", &["--acp=true".into()], &env).err().unwrap(),
        "Invalid Junie model binding"
    );
}

#[test]
fn windows_junie_only_full_access_without_mounts_can_use_native_java() {
    use acp_types::PermissionMode::{ApproveAll, ApproveReads, DenyAll};
    assert!(validate_access(true, ApproveAll, true, false, false).is_ok());
    for (grant, mode, workspace, mcp, skills) in [
        (false, ApproveAll, true, false, false),
        (true, ApproveReads, true, false, false),
        (true, DenyAll, true, false, false),
        (true, ApproveAll, false, false, false),
        (true, ApproveAll, true, true, false),
        (true, ApproveAll, true, false, true),
    ] {
        assert!(validate_access(grant, mode, workspace, mcp, skills).is_err());
    }
}

#[test]
fn windows_junie_does_not_publish_the_candidate_before_native_acceptance() {
    assert_eq!(crate::windows_acp_model_sources("junie"), (false, false));
    assert_eq!(
        verify("junie.exe", &["--acp=true".into()], &HashMap::new()).err().unwrap(),
        "Windows ACP has no reviewed launch for the selected model source"
    );
}

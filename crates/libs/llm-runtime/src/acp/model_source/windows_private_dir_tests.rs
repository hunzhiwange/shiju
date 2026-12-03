use super::super::profile::AcpLaunchProfile;
use super::{create_or_verify, secure_new_temporary_directory, verify_credential_file};
use agent_config::schema::AcpAgentConfig;
use model_transport::RelayIdentity;
use std::{
    fs,
    path::{Path, PathBuf},
    process::Command,
    sync::Barrier,
};

fn local_app_data() -> PathBuf {
    PathBuf::from(std::env::var_os("LOCALAPPDATA").unwrap())
}

fn state_root() -> tempfile::TempDir {
    tempfile::Builder::new().prefix("shiju-acp-private-test-").tempdir_in(local_app_data()).unwrap()
}

fn kimi_identity() -> RelayIdentity {
    RelayIdentity {
        tenant: vw_api_transport::TenantScope::default(),
        project: "kimi-fixture-project".into(),
        session: "kimi-fixture-session".into(),
        provider: "fixture-provider".into(),
        model: "fixture-model".into(),
        generation: 0,
    }
}

fn kimi_model() -> model_types::Model {
    crate::convert_test_support::test_model(
        "fixture-provider", "openai-compatible", "https://example.test/v1",
        "fixture-model", "Fixture Model",
    )
}

#[test]
fn windows_acp_private_kimi_binds_existing_dacl_state_without_persisting_the_token() {
    let fixture = state_root();
    let root = fixture.path().join("状态");
    fs::create_dir(&root).unwrap();
    let renamed = fixture.path().join("renamed");
    let config = AcpAgentConfig { args: vec!["acp".into()], ..Default::default() };
    let prepare = |generation| {
        let mut identity = kimi_identity();
        identity.generation = generation;
        let mut profile = AcpLaunchProfile::new_for_agent("kimi", &config, identity).unwrap();
        profile.bind_state_root("kimi", root.clone()).unwrap();
        profile.apply_model(&kimi_model());
        super::super::drivers::kimi::configure(&mut profile, "http://127.0.0.1:3456").unwrap();
        profile
    };

    let first = prepare(0);
    let request_directory = first.directory().to_owned();
    let home = PathBuf::from(&first.config().env["KIMI_CODE_HOME"]);
    assert!(home.starts_with(root.join("acp-kimi-state")));
    assert!(fs::rename(&root, &renamed).is_err());
    let path = home.join("config.toml");
    let settings = fs::read_to_string(&path).unwrap();
    verify_credential_file(&fs::File::open(&path).unwrap()).unwrap();
    assert!(settings.contains("VW_KIMI_RELAY_TOKEN"));
    let token = first.binding.bearer_token().to_owned();
    assert!(!settings.contains(token.as_str()));
    drop(first);
    assert!(!request_directory.exists());
    assert!(path.is_file());

    let next = prepare(1);
    assert_eq!(PathBuf::from(&next.config().env["KIMI_CODE_HOME"]), home);
    assert_ne!(next.binding.bearer_token(), token.as_str());
    drop(next);
    fs::rename(&root, &renamed).unwrap();
}

#[test]
fn windows_acp_private_kimi_rejects_configured_environment_and_redirected_state() {
    let mut config = AcpAgentConfig::default();
    config.env.insert("kimi_code_home".into(), "fixture".into());
    assert!(AcpLaunchProfile::new_for_agent("kimi", &config, kimi_identity()).is_err());
    config.env.clear();
    let root = state_root();
    let target = root.path().join("target");
    fs::create_dir(&target).unwrap();
    let link = root.path().join("junction");
    fixture_script(
        "New-Item -ItemType Junction -Path $env:SHIJU_TEST_PRIVATE_PATH -Target $env:SHIJU_TEST_PRIVATE_TARGET | Out-Null",
        &link,
        &target,
    );
    let mut profile = AcpLaunchProfile::new_for_agent("kimi", &config, kimi_identity()).unwrap();
    assert!(profile.bind_state_root("kimi", link).is_err());
    assert!(profile.state_root.is_none());
    assert_eq!(fs::read_dir(target).unwrap().count(), 0);
}

#[test]
fn windows_acp_private_kimi_preparation_still_requires_reviewed_model_source() {
    let config = AcpAgentConfig {
        command: "kimi.exe".into(),
        args: vec!["acp".into()],
        ..Default::default()
    };
    let result = super::super::prepare_profile("kimi", &config, &kimi_model(), kimi_identity(), || {
        panic!("state must not be accessed before the Windows model-source gate")
    });
    let error = result.err().unwrap();
    assert!(error.to_string().contains("no reviewed launch for the selected model source"));
}

fn fixture_script(script: &str, path: &Path, target: &Path) -> Vec<u8> {
    let powershell = PathBuf::from(std::env::var_os("SystemRoot").unwrap())
        .join("System32/WindowsPowerShell/v1.0/powershell.exe");
    let output = Command::new(powershell)
        .args(["-NoLogo", "-NoProfile", "-NonInteractive", "-Command"])
        .arg(format!("$ErrorActionPreference = 'Stop'; {script}"))
        .env("SHIJU_TEST_PRIVATE_PATH", path)
        .env("SHIJU_TEST_PRIVATE_TARGET", target)
        .output()
        .unwrap();
    assert!(output.status.success(), "failed to create Windows ACL fixture: {}", output.status);
    output.stdout
}

#[test]
fn windows_acp_private_reuses_concurrently_created_directory() {
    let root = state_root();
    let state = root.path().join("状态");
    let barrier = Barrier::new(2);
    std::thread::scope(|scope| {
        let first = scope.spawn(|| {
            barrier.wait();
            create_or_verify(&state).unwrap();
        });
        barrier.wait();
        create_or_verify(&state).unwrap();
        first.join().unwrap();
    });
    let marker = state.join("marker");
    fs::write(&marker, b"existing").unwrap();
    create_or_verify(&state).unwrap();
    assert_eq!(fs::read(marker).unwrap(), b"existing");
}

#[test]
fn windows_acp_private_rejects_inheritance_and_a_different_sid_without_repairing() {
    let root = state_root();
    let state = root.path().join("state");
    create_or_verify(&state).unwrap();
    let inherited = state.join("inherited");
    fs::create_dir(&inherited).unwrap();
    assert!(create_or_verify(&inherited).is_err());
    assert_eq!(fs::read_dir(&inherited).unwrap().count(), 0);

    let foreign = state.join("foreign");
    create_or_verify(&foreign).unwrap();
    let before = fixture_script(
        r#"
        $acl = Get-Acl -LiteralPath $env:SHIJU_TEST_PRIVATE_PATH
        $sid = [Security.Principal.WindowsIdentity]::GetCurrent().User.Value
        $other = if ($sid -eq 'S-1-5-18') { 'S-1-5-19' } else { 'S-1-5-18' }
        $acl.SetSecurityDescriptorSddlForm("D:P(A;OICI;FA;;;${sid})(A;OICI;FA;;;${other})", 'Access')
        Set-Acl -LiteralPath $env:SHIJU_TEST_PRIVATE_PATH -AclObject $acl
        (Get-Acl -LiteralPath $env:SHIJU_TEST_PRIVATE_PATH).Sddl
        "#,
        &foreign,
        root.path(),
    );
    assert!(create_or_verify(&foreign).is_err());
    let after = fixture_script(
        "(Get-Acl -LiteralPath $env:SHIJU_TEST_PRIVATE_PATH).Sddl",
        &foreign,
        root.path(),
    );
    assert_eq!(before, after);
    // Restore the descriptor so the test fixture can be removed.
    fixture_script(
        r#"
        $acl = Get-Acl -LiteralPath $env:SHIJU_TEST_PRIVATE_PATH
        $sid = [Security.Principal.WindowsIdentity]::GetCurrent().User.Value
        $acl.SetSecurityDescriptorSddlForm("D:P(A;OICI;FA;;;${sid})", 'Access')
        Set-Acl -LiteralPath $env:SHIJU_TEST_PRIVATE_PATH -AclObject $acl
        "#,
        &foreign,
        root.path(),
    );
}

#[test]
fn windows_acp_private_rejects_missing_and_non_directory_parents() {
    let root = state_root();
    let missing = root.path().join("missing");
    assert!(create_or_verify(&missing.join("state")).is_err());
    assert!(secure_new_temporary_directory(&missing, "launch-").is_err());
    assert!(!missing.exists());

    let file = root.path().join("file");
    fs::write(&file, b"unchanged").unwrap();
    assert!(create_or_verify(&file.join("state")).is_err());
    assert_eq!(fs::read(file).unwrap(), b"unchanged");
}

#[test]
fn windows_acp_private_rejects_leaf_and_parent_junctions_without_touching_targets() {
    let root = state_root();
    let target = root.path().join("target");
    create_or_verify(&target).unwrap();
    let link = root.path().join("junction");
    fixture_script(
        "New-Item -ItemType Junction -Path $env:SHIJU_TEST_PRIVATE_PATH -Target $env:SHIJU_TEST_PRIVATE_TARGET | Out-Null",
        &link,
        &target,
    );
    assert!(create_or_verify(&link).is_err());
    assert!(create_or_verify(&link.join("state")).is_err());
    assert!(secure_new_temporary_directory(&link, "launch-").is_err());
    assert_eq!(fs::read_dir(&target).unwrap().count(), 0);
}

#[test]
fn windows_acp_private_cleans_a_temporary_tree_without_following_junctions() {
    let root = state_root();
    let marker = root.path().join("marker");
    fs::write(&marker, b"outside").unwrap();
    let directory = secure_new_temporary_directory(root.path(), "launch-").unwrap();
    let path = directory.path().to_owned();
    fixture_script(
        "New-Item -ItemType Junction -Path $env:SHIJU_TEST_PRIVATE_PATH -Target $env:SHIJU_TEST_PRIVATE_TARGET | Out-Null",
        &path.join("outside"),
        root.path(),
    );
    drop(directory);
    assert!(!path.try_exists().unwrap());
    assert_eq!(fs::read(marker).unwrap(), b"outside");
}

#[test]
fn windows_acp_private_launch_credentials_are_private_and_removed_with_the_profile() {
    let profile = AcpLaunchProfile::new_for_agent(
        "glm-acp-agent",
        &AcpAgentConfig::default(),
        RelayIdentity {
            tenant: vw_api_transport::TenantScope::default(),
            project: "fixture-project".into(),
            session: "fixture-session".into(),
            provider: "fixture-provider".into(),
            model: "fixture-model".into(),
            generation: 0,
        },
    )
    .unwrap();
    let directory = profile.directory().to_owned();
    let credentials = profile.write_config("credentials.json", b"fixture").unwrap();
    assert!(profile.write_config("credentials.json", b"replacement").is_err());
    assert!(profile.write_config("credentials.json:stream", b"fixture").is_err());
    assert!(profile.write_config("NUL.json", b"fixture").is_err());
    assert_eq!(fs::read(&credentials).unwrap(), b"fixture");
    assert_eq!(fs::read_dir(&directory).unwrap().count(), 1);
    verify_credential_file(&fs::File::open(&credentials).unwrap()).unwrap();

    let other = directory.join("hard-link");
    fs::hard_link(&credentials, &other).unwrap();
    assert!(verify_credential_file(&fs::File::open(&credentials).unwrap()).is_err());

    let subdirectory = directory.join("subdirectory");
    fs::create_dir(&subdirectory).unwrap();
    fs::write(subdirectory.join("nested"), b"fixture").unwrap();
    drop(profile);
    assert!(!directory.try_exists().unwrap());
}

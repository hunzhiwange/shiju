use super::*;
use agent_config::schema::AcpAgentConfig;
use model_transport::RelayIdentity;
use std::path::{Path, PathBuf};

const ENDPOINT: &str = "http://127.0.0.1:12345";

#[test]
fn acp_platform_glm_projected_tool_identity() {
    assert_eq!(projected_mcp_tool_name("a-b", "read_file").unwrap(), "mcp__a-b__read_file");
    assert!(projected_mcp_tool_name("a/b", "read_file").is_err());
    assert!(projected_mcp_tool_name("a", "---").is_err());
    assert_eq!(projected_mcp_tool_name("a", &"b".repeat(56)).unwrap().len(), 64);
    assert!(projected_mcp_tool_name("a", &"b".repeat(57)).is_err());
}

fn state_root() -> tempfile::TempDir {
    let mut builder = tempfile::Builder::new();
    builder.prefix("shiju-glm-state-test-");
    #[cfg(windows)]
    return builder.tempdir_in(std::env::var_os("LOCALAPPDATA").unwrap()).unwrap();
    #[cfg(unix)]
    return builder.tempdir().unwrap();
}

fn profile(root: &Path) -> AcpLaunchProfile {
    let mut profile = AcpLaunchProfile::new_for_agent(
        "glm-acp-agent",
        &AcpAgentConfig {
            command: "glm-acp-agent".into(),
            env: HashMap::from([("GLM_TEST_TOKEN".into(), "placeholder-token".into())]),
            ..Default::default()
        },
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
    profile.state_root = Some(root.to_owned());
    profile.model_supports_tool_call = true;
    profile
}

fn configured_home(mut profile: AcpLaunchProfile) -> PathBuf {
    configure(&mut profile, ENDPOINT).unwrap();
    let env = &profile.config().env;
    assert_eq!(env["XDG_CONFIG_HOME"], env["ACP_GLM_SESSION_DIR"]);
    assert!(env["Z_AI_API_KEY"] == profile.binding.bearer_token());
    PathBuf::from(&env["ACP_GLM_SESSION_DIR"])
}

#[test]
fn glm_state_directory_concurrent_binding_reuse() {
    let root = state_root();
    let (first, second) = std::thread::scope(|scope| {
        let first = scope.spawn(|| configured_home(profile(root.path())));
        let second = scope.spawn(|| configured_home(profile(root.path())));
        (first.join().unwrap(), second.join().unwrap())
    });
    assert_eq!(first, second);
    assert_eq!(first.parent().unwrap(), root.path().join("acp-glm-state"));
    assert!(first.is_dir());
    #[cfg(windows)]
    assert!(first.join("glm-acp-agent").is_dir());
    assert_eq!(configured_home(profile(root.path())), first);
}

#[cfg(target_os = "macos")]
#[test]
fn acp_macos_glm_uses_a_private_binding_directory_and_chat_relay() {
    use std::os::unix::fs::{MetadataExt, PermissionsExt};

    let root = state_root();
    let mut launch = profile(root.path());
    configure(&mut launch, ENDPOINT).unwrap();

    let config = launch.config();
    assert!(config.args.is_empty());
    assert_eq!(config.env["ACP_GLM_BASE_URL"], format!("{ENDPOINT}/v1"));
    assert_eq!(config.env["ACP_GLM_MODEL"], "fixture-model");
    assert_eq!(config.env["ACP_GLM_AVAILABLE_MODELS"], "fixture-model");
    assert!(config.env["Z_AI_API_KEY"] == launch.binding.bearer_token());
    let private = binding_directory(&launch);
    assert_eq!(Path::new(&config.env["ACP_GLM_SESSION_DIR"]), private);
    assert_eq!(config.env["XDG_CONFIG_HOME"], config.env["ACP_GLM_SESSION_DIR"]);
    for directory in [private.parent().unwrap(), private.as_path()] {
        let metadata = directory.symlink_metadata().unwrap();
        assert!(metadata.is_dir());
        assert_eq!(metadata.permissions().mode() & 0o777, 0o700);
        assert_eq!(metadata.uid(), unsafe { libc::geteuid() });
    }
}

fn assert_unpublished(mut profile: AcpLaunchProfile) {
    let initial_env = profile.config().env.clone();
    let initial_args = profile.config().args.clone();
    let result = configure(&mut profile, ENDPOINT);
    assert!(result.is_err());
    assert!(profile.config().env == initial_env);
    assert_eq!(profile.config().args, initial_args);
    assert_eq!(profile.config().command, "glm-acp-agent");
}

#[cfg(target_os = "macos")]
#[test]
fn acp_macos_glm_rejects_legacy_arguments_before_creating_state() {
    let root = state_root();
    let mut launch = profile(root.path());
    launch.append_arguments(&["-y".into(), "glm-acp-agent@1.17.1".into()]).unwrap();
    assert_unpublished(launch);
    assert!(!root.path().join("acp-glm-state").exists());
}

#[cfg(windows)]
#[test]
fn windows_glm_acp_agent_rejects_legacy_npx_arguments_before_creating_state() {
    let root = state_root();
    let mut launch = profile(root.path());
    launch.append_arguments(&["-y".into(), "glm-acp-agent@1.17.1".into()]).unwrap();
    assert_unpublished(launch);
    assert!(!root.path().join("acp-glm-state").exists());
}

#[cfg(windows)]
#[test]
fn windows_glm_acp_agent_keeps_chat_wire_for_both_upstream_protocols() {
    for adapter in ["openai-compatible", "openai-responses"] {
        let api = model_types::ApiInfo {
            id: "fixture-provider".into(),
            url: "https://example.test/v1".into(),
            adapter: adapter.into(),
            protocols: None,
        };
        assert_eq!(
            super::super::source_protocol("glm-acp-agent", &api).unwrap(),
            model_protocols::ModelProtocol::Chat,
        );
    }
}

#[cfg(windows)]
#[test]
fn windows_glm_acp_agent_uses_private_credentials_and_chat_relay() {
    use config_runtime_paths::windows_private_dir::DirectoryGuard;

    let root = state_root();
    let mut launch = profile(root.path());
    configure(&mut launch, ENDPOINT).unwrap();

    let config = launch.config();
    assert!(config.args.is_empty());
    assert_eq!(config.env["ACP_GLM_BASE_URL"], format!("{ENDPOINT}/v1"));
    assert_eq!(config.env["ACP_GLM_MODEL"], "fixture-model");
    assert_eq!(config.env["ACP_GLM_AVAILABLE_MODELS"], "fixture-model");
    assert!(config.env["Z_AI_API_KEY"] == launch.binding.bearer_token());
    let private = binding_directory(&launch);
    assert_eq!(Path::new(&config.env["ACP_GLM_SESSION_DIR"]), private);
    assert_eq!(config.env["XDG_CONFIG_HOME"], config.env["ACP_GLM_SESSION_DIR"]);
    for directory in [
        private.parent().unwrap().to_owned(),
        private.clone(),
        private.join("glm-acp-agent"),
    ] {
        DirectoryGuard::open_private(&directory, false).unwrap();
    }
}

fn binding_directory(profile: &AcpLaunchProfile) -> PathBuf {
    use super::super::super::profile::REFERENCE_ENV;
    let reference = profile.config().env[REFERENCE_ENV].strip_prefix("vw-session-model:").unwrap();
    profile.state_root.as_ref().unwrap().join("acp-glm-state").join(reference)
}

#[cfg(all(target_os = "linux", target_env = "gnu", any(target_arch = "x86_64", target_arch = "aarch64")))]
#[test]
fn acp_linux_glm_client_protocol_stays_chat_with_a_responses_api() {
    let upstream = model_types::ApiInfo {
        id: "fixture-provider".into(),
        url: "https://example.test/v1".into(),
        adapter: "openai-responses".into(),
        protocols: None,
    };
    assert_eq!(
        super::super::source_protocol("glm-acp-agent", &upstream).unwrap(),
        model_protocols::ModelProtocol::Chat,
    );
}

#[cfg(all(target_os = "linux", target_env = "gnu", any(target_arch = "x86_64", target_arch = "aarch64")))]
#[test]
fn acp_linux_glm_rejects_redirected_binding_state_before_publishing_the_relay() {
    let root = state_root();
    let target = state_root();
    let launch = profile(root.path());
    let binding = binding_directory(&launch);
    ensure_private_directory(binding.parent().unwrap()).unwrap();
    std::os::unix::fs::symlink(target.path(), &binding).unwrap();

    assert_unpublished(launch);
    assert_eq!(std::fs::read_dir(target.path()).unwrap().count(), 0);
}

#[test]
fn glm_state_directory_rejects_insecure_existing_directory() {
    let root = state_root();
    let parent = root.path().join("acp-glm-state");
    ensure_private_directory(&parent).unwrap();
    let launch = profile(root.path());
    let binding = binding_directory(&launch);
    std::fs::create_dir(&binding).unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&binding, std::fs::Permissions::from_mode(0o755)).unwrap();
    }
    assert_unpublished(launch);
    assert_eq!(std::fs::read_dir(&binding).unwrap().count(), 0);
}

#[test]
fn glm_state_directory_rejects_redirected_directory() {
    let root = state_root();
    let target = state_root();
    let link = root.path().join("acp-glm-state");
    #[cfg(unix)]
    std::os::unix::fs::symlink(target.path(), &link).unwrap();
    #[cfg(windows)]
    create_junction(&link, target.path());
    assert_unpublished(profile(root.path()));
    assert_eq!(std::fs::read_dir(target.path()).unwrap().count(), 0);
}

#[cfg(windows)]
#[test]
fn glm_state_directory_rejects_redirected_credentials_directory() {
    let root = state_root();
    let target = state_root();
    let launch = profile(root.path());
    let binding = binding_directory(&launch);
    ensure_private_directory(binding.parent().unwrap()).unwrap();
    ensure_private_directory(&binding).unwrap();
    create_junction(&binding.join("glm-acp-agent"), target.path());
    assert_unpublished(launch);
    assert_eq!(std::fs::read_dir(target.path()).unwrap().count(), 0);
}

#[cfg(windows)]
fn create_junction(link: &Path, target: &Path) {
    let powershell = PathBuf::from(std::env::var_os("SystemRoot").unwrap())
        .join("System32/WindowsPowerShell/v1.0/powershell.exe");
    assert!(
        std::process::Command::new(powershell)
            .args([
                "-NoProfile",
                "-NonInteractive",
                "-Command",
                "$ErrorActionPreference = 'Stop'; New-Item -ItemType Junction -Path $env:GLM_TEST_LINK -Target $env:GLM_TEST_TARGET | Out-Null",
            ])
            .env("GLM_TEST_LINK", link)
            .env("GLM_TEST_TARGET", target)
            .status()
            .unwrap()
            .success()
    );
}

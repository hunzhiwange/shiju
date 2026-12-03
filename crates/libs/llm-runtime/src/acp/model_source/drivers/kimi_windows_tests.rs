use super::{append_skill_root, private_directory, write_settings};
use super::AcpLaunchProfile;
use agent_config::schema::AcpAgentConfig;
use config_runtime_paths::windows_private_dir::{PrivateTempDir, verify_credential_file};
use model_transport::RelayIdentity;
use std::{fs, path::PathBuf};
use vw_api_acp_model::acp_model_source::{
    AcpModelSource as Source, AcpModelSourceCapability as Capability,
    AcpModelSourceRejectionReason as Reason,
};

fn private_root() -> PrivateTempDir {
    let parent = PathBuf::from(std::env::var_os("LOCALAPPDATA").unwrap());
    PrivateTempDir::new_in(&parent, "shiju-kimi-windows-test-").unwrap()
}

const SETTINGS: &str = r#"default_model = "session-selected"
[providers.session-provider]
api_key_env = "VW_KIMI_RELAY_TOKEN"
[models.session-selected]
model = "selected-model"
max_context_size = 1000000
max_output_size = 384000
"#;

#[test]
fn windows_kimi_private_state_reuses_unicode_directory_without_removing_history() {
    let root = private_root();
    let home = root.path().join("会话状态");
    private_directory(&home).unwrap();
    fs::write(home.join("history"), b"session history").unwrap();
    private_directory(&home).unwrap();
    assert_eq!(fs::read(home.join("history")).unwrap(), b"session history");
}

#[test]
fn windows_kimi_rejects_inherited_directory_without_changing_it() {
    let root = private_root();
    let home = root.path().join("inherited");
    fs::create_dir(&home).unwrap();
    assert!(private_directory(&home).is_err());
    assert!(write_settings(&home, SETTINGS).is_err());
    assert_eq!(fs::read_dir(home).unwrap().count(), 0);
}

#[test]
fn windows_kimi_private_toml_replacement_and_skill_append_preserve_model_binding() {
    let home = private_root();
    let path = home.path().join("config.toml");
    write_settings(home.path(), "old = true\n").unwrap();
    write_settings(home.path(), SETTINGS).unwrap();
    verify_credential_file(&fs::File::open(&path).unwrap()).unwrap();
    let skills = home.path().join("技能");
    fs::create_dir(&skills).unwrap();
    append_skill_root(home.path(), &skills).unwrap();
    verify_credential_file(&fs::File::open(&path).unwrap()).unwrap();
    let contents = fs::read_to_string(&path).unwrap();
    let settings: toml::Table = contents.parse().unwrap();
    assert_eq!(settings["default_model"].as_str(), Some("session-selected"));
    assert_eq!(
        settings["providers"]["session-provider"]["api_key_env"].as_str(),
        Some("VW_KIMI_RELAY_TOKEN")
    );
    let model = &settings["models"]["session-selected"];
    assert_eq!(model["model"].as_str(), Some("selected-model"));
    assert_eq!(model["max_context_size"].as_integer(), Some(1_000_000));
    assert_eq!(model["max_output_size"].as_integer(), Some(384_000));
    assert_eq!(settings["extra_skill_dirs"][0].as_str(), skills.to_str());
    assert!(append_skill_root(home.path(), &skills).is_err());
    assert_eq!(fs::read_to_string(&path).unwrap(), contents);
    assert_eq!(fs::read_dir(home.path()).unwrap().count(), 2);
}

#[test]
fn windows_kimi_rejects_hard_linked_toml_before_read_or_replacement() {
    let home = private_root();
    let path = home.path().join("config.toml");
    write_settings(home.path(), SETTINGS).unwrap();
    let alias = home.path().join("alias.toml");
    fs::hard_link(&path, &alias).unwrap();
    assert!(append_skill_root(home.path(), home.path()).is_err());
    assert!(write_settings(home.path(), "replacement = true").is_err());
    assert_eq!(fs::read_to_string(&path).unwrap(), SETTINGS);
    assert_eq!(fs::read_to_string(&alias).unwrap(), SETTINGS);
    assert_eq!(fs::read_dir(home.path()).unwrap().count(), 2);
}

#[test]
fn windows_kimi_rejects_directory_in_place_of_toml_without_temp_files() {
    let home = private_root();
    let path = home.path().join("config.toml");
    fs::create_dir(&path).unwrap();
    assert!(write_settings(home.path(), SETTINGS).is_err());
    assert!(append_skill_root(home.path(), home.path()).is_err());
    assert!(path.is_dir());
    assert_eq!(fs::read_dir(home.path()).unwrap().count(), 1);
}

#[test]
fn windows_kimi_private_state_does_not_enable_unreviewed_model_sources() {
    assert_eq!(acp_agent_registry::windows_acp_model_sources("kimi"), (false, false));
    let capabilities = super::super::capabilities("kimi");
    for source in [Source::CliLocal, Source::SessionModel] {
        assert!(capabilities.contains(&Capability::Unsupported {
            source,
            reason: Reason::UnsupportedCli,
        }));
    }
}

#[test]
fn windows_kimi_rejects_junction_home_without_changing_target_config() {
    let root = private_root();
    let target = root.path().join("target");
    private_directory(&target).unwrap();
    write_settings(&target, SETTINGS).unwrap();
    let link = root.path().join("junction");
    let powershell = PathBuf::from(std::env::var_os("SystemRoot").unwrap())
        .join("System32/WindowsPowerShell/v1.0/powershell.exe");
    let status = std::process::Command::new(powershell)
        .args(["-NoLogo", "-NoProfile", "-NonInteractive", "-Command"])
        .arg(concat!(
            "$ErrorActionPreference = 'Stop'; ",
            "New-Item -ItemType Junction -Path $env:SHIJU_KIMI_TEST_LINK ",
            "-Target $env:SHIJU_KIMI_TEST_TARGET | Out-Null"
        ))
        .env("SHIJU_KIMI_TEST_LINK", &link)
        .env("SHIJU_KIMI_TEST_TARGET", &target)
        .status()
        .unwrap();
    assert!(status.success(), "failed to create junction fixture");
    assert!(private_directory(&link).is_err());
    assert!(write_settings(&link, "replacement = true").is_err());
    assert!(append_skill_root(&link, root.path()).is_err());
    assert_eq!(fs::read_to_string(target.join("config.toml")).unwrap(), SETTINGS);
    assert_eq!(fs::read_dir(&target).unwrap().count(), 1);
    fs::remove_dir(link).unwrap();
}

fn launch_profile(config: AcpAgentConfig) -> AcpLaunchProfile {
    AcpLaunchProfile::new_for_agent(
        "kimi",
        &config,
        RelayIdentity {
            tenant: Default::default(),
            project: "kimi-windows-project".into(),
            session: "kimi-windows-session".into(),
            provider: "fixture".into(),
            model: "selected-model".into(),
            generation: 0,
        },
    )
    .unwrap()
}

#[test]
fn windows_kimi_configure_rejects_path_lookup_and_foreign_exe_before_creating_state() {
    let root = private_root();
    // None of these are the installed, digest-checked Kimi entry. In particular,
    // the driver must not defer identity validation until after writing TOML.
    for command in [
        "kimi".to_owned(),
        "kimi.exe".to_owned(),
        root.path().join("foreign.exe").to_string_lossy().into_owned(),
    ] {
        let mut profile = launch_profile(AcpAgentConfig {
            command,
            args: vec!["acp".into()],
            ..Default::default()
        });
        profile.model_api = Some(model_types::ApiInfo {
            id: "fixture".into(),
            url: "https://example.invalid/v1".into(),
            adapter: "openai-compatible".into(),
            protocols: None,
        });
        assert!(super::configure(&mut profile, "http://127.0.0.1:12345").is_err());
        assert!(!profile.directory().join("acp-kimi-state").exists());
        assert!(!profile.config().env.contains_key("KIMI_CODE_HOME"));
        assert!(!profile.config().env.contains_key("VW_KIMI_RELAY_TOKEN"));
    }
}

#[test]
fn windows_kimi_login_or_update_arguments_cannot_enter_managed_configuration() {
    for args in [
        vec!["acp".into(), "--login".into()],
        vec!["login".into()],
        vec!["update".into(), "--yes".into()],
    ] {
        let mut profile = launch_profile(AcpAgentConfig {
            command: "kimi.exe".into(),
            args,
            ..Default::default()
        });
        let error = super::configure(&mut profile, "http://127.0.0.1:12345").unwrap_err();
        assert_eq!(error.to_string(), "Kimi requires the native ACP entry without overrides");
        assert!(!profile.directory().join("acp-kimi-state").exists());
    }
}

#[test]
fn windows_kimi_gateway_profile_rejects_shell_or_update_overrides() {
    for key in ["KIMI_SHELL_PATH", "kimi_code_no_auto_update", "PATH", "BASH_ENV"] {
        let config = AcpAgentConfig {
            command: "kimi.exe".into(),
            args: vec!["acp".into()],
            env: std::collections::HashMap::from([(key.into(), "untrusted".into())]),
            ..Default::default()
        };
        let result = AcpLaunchProfile::new_for_agent(
            "kimi",
            &config,
            RelayIdentity {
                tenant: Default::default(),
                project: "project".into(),
                session: "session".into(),
                provider: "fixture".into(),
                model: "model".into(),
                generation: 0,
            },
        );
        assert_eq!(
            result.err().unwrap().to_string(),
            "Windows Kimi requires a gateway-owned launch environment"
        );
    }
}

use std::{fs, path::PathBuf};
use vw_api_acp_model::acp_model_source::{
    AcpModelSource as Source, AcpModelSourceCapability as Capability,
    AcpModelSourceRejectionReason as Reason,
};

fn arguments() -> Vec<String> {
    ["acp", "--hostname", "127.0.0.1", "--port", "0", "--no-mdns"].map(str::to_owned).into()
}

#[test]
fn windows_opencode_rejects_unbound_and_overridden_http_listeners() {
    let expected = arguments();
    super::validate_launch_arguments(&expected).unwrap();
    let contract: serde_json::Value = serde_json::from_str(include_str!(
        "../../../../../acp-agent-registry/src/managed_runtime/windows/opencode.json"
    ))
    .unwrap();
    for arch in ["x86_64", "aarch64"] {
        assert_eq!(contract[arch]["args"], serde_json::json!(expected));
    }
    let mut cases = vec![vec![], vec!["acp".into()]];
    for (index, value) in [(2, "0.0.0.0"), (4, "4096"), (5, "--mdns")] {
        let mut args = expected.clone();
        args[index] = value.into();
        cases.push(args);
    }
    let mut duplicate = expected;
    duplicate.extend(["--hostname".into(), "0.0.0.0".into()]);
    cases.push(duplicate);
    for args in cases {
        assert!(super::validate_launch_arguments(&args).is_err());
    }
}

fn fixture() -> tempfile::TempDir {
    let parent = PathBuf::from(std::env::var_os("LOCALAPPDATA").unwrap());
    tempfile::tempdir_in(parent).unwrap()
}

#[test]
fn windows_opencode_private_state_reuses_protected_directory_without_losing_history() {
    let root = fixture();
    let state = root.path().join("state");
    super::private_directory(&state).unwrap();
    fs::write(state.join("history"), b"private fixture").unwrap();
    super::private_directory(&state).unwrap();
    assert_eq!(fs::read(state.join("history")).unwrap(), b"private fixture");
}

#[test]
fn windows_opencode_private_state_rejects_inherited_acl_without_repair() {
    let root = fixture();
    let state = root.path().join("state");
    fs::create_dir(&state).unwrap();
    fs::write(state.join("history"), b"unchanged").unwrap();
    assert!(super::private_directory(&state).is_err());
    assert!(super::private_directory(&state).is_err());
    assert_eq!(fs::read(state.join("history")).unwrap(), b"unchanged");
}

#[test]
fn windows_opencode_private_state_rejects_file_instead_of_directory() {
    let root = fixture();
    let state = root.path().join("state");
    fs::write(&state, b"unchanged").unwrap();
    assert!(super::private_directory(&state).is_err());
    assert_eq!(fs::read(state).unwrap(), b"unchanged");
}

#[test]
fn windows_opencode_model_sources_stay_closed_until_authenticated_host_and_policy_are_ready() {
    assert_eq!(acp_agent_registry::windows_acp_model_sources("opencode"), (false, false));
    let capabilities = super::super::capabilities("opencode");
    for source in [Source::CliLocal, Source::SessionModel] {
        assert!(
            capabilities
                .contains(&Capability::Unsupported { source, reason: Reason::UnsupportedCli })
        );
    }
    assert!(
        super::reject_managed_configuration("opencode", "OPENCODE_TEST_MANAGED_CONFIG_DIR")
            .is_err()
    );
    for session_model in [false, true] {
        assert_eq!(
            acp_agent_registry::verify_windows_acp_launch(
                "opencode",
                "opencode.exe",
                &arguments(),
                session_model,
            )
            .unwrap_err(),
            "Windows ACP has no reviewed launch for the selected model source"
        );
    }
}

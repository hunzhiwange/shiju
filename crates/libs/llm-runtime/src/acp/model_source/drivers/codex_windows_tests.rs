use super::ensure_windows_private_history;
use model_protocols::ModelProtocol;
use model_types::ApiInfo;
use std::{fs, path::PathBuf};
use vw_api_acp_model::acp_model_source::{
    AcpModelSource as Source, AcpModelSourceCapability as Capability,
    AcpModelSourceRejectionReason as Reason,
};

#[test]
fn windows_codex_uses_responses_independently_of_the_upstream_protocol() {
    for (adapter, endpoint) in
        [("openai-responses", "/v1/responses"), ("openai-compatible", "/v1/chat/completions")]
    {
        let api = ApiInfo {
            id: "fixture-codex-model".into(),
            adapter: adapter.into(),
            url: format!("https://example.invalid{endpoint}"),
            protocols: None,
        };
        assert_eq!(super::super::source_protocol("codex", &api).unwrap(), ModelProtocol::Responses,);
    }
}

#[test]
fn windows_codex_keeps_model_sources_gated_until_native_acceptance() {
    let capabilities = super::super::capabilities("codex");
    for (source, session_model) in [(Source::SessionModel, true), (Source::CliLocal, false)] {
        assert!(
            capabilities
                .contains(&Capability::Unsupported { source, reason: Reason::UnsupportedCli })
        );
        assert_eq!(
            acp_agent_registry::verify_windows_acp_launch("codex", "codex", &[], session_model)
                .unwrap_err(),
            "Windows ACP has no reviewed launch for the selected model source"
        );
    }
}

fn private_fixture_parent() -> tempfile::TempDir {
    let local_app_data = PathBuf::from(std::env::var_os("LOCALAPPDATA").unwrap());
    tempfile::tempdir_in(local_app_data).unwrap()
}

#[test]
fn windows_codex_history_reuses_session_state_and_rejects_an_inherited_acl() {
    let parent = private_fixture_parent();
    let root = parent.path().join("history");
    let session = root.join("会话");
    ensure_windows_private_history(&session).unwrap();
    let marker = session.join("marker");
    fs::write(&marker, b"saved").unwrap();
    ensure_windows_private_history(&session).unwrap();
    assert_eq!(fs::read(marker).unwrap(), b"saved");

    let inherited = root.join("inherited");
    fs::create_dir(&inherited).unwrap();
    assert!(ensure_windows_private_history(&inherited).is_err());
}

#[test]
fn windows_codex_history_rejects_an_inherited_root_before_creating_session_state() {
    let parent = private_fixture_parent();
    let root = parent.path().join("history");
    fs::create_dir(&root).unwrap();
    let session = root.join("session");
    assert!(ensure_windows_private_history(&session).is_err());
    assert!(!session.exists());
}

fn codex_identity() -> model_transport::RelayIdentity {
    model_transport::RelayIdentity {
        tenant: vw_api_transport::TenantScope::default(),
        project: "codex-windows-fixture-project".into(),
        session: "codex-windows-fixture-session".into(),
        provider: "codex-fixture-provider".into(),
        model: "codex-fixture-model".into(),
        generation: 0,
    }
}

#[test]
fn windows_codex_private_lease_rejects_configured_loader_environment_before_creation() {
    let mut config = agent_config::schema::AcpAgentConfig::default();
    config.env.insert("NODE_OPTIONS".into(), "--require=unreviewed.cjs".into());
    assert!(
        super::super::super::profile::AcpLaunchProfile::new_for_agent(
            "codex",
            &config,
            codex_identity(),
        )
        .is_err()
    );
}

#[test]
#[ignore = "requires the formally installed Codex runtime on the native Windows host"]
fn windows_codex_installed_profile_binds_private_history_and_exact_managed_suffix() {
    let (command, args) = acp_agent_registry::reviewed_agent_command("codex")
        .unwrap()
        .expect("install the reviewed Codex runtime first");
    let config =
        agent_config::schema::AcpAgentConfig { command, args: args.clone(), ..Default::default() };
    let mut profile = super::super::super::profile::AcpLaunchProfile::new_for_agent(
        "codex",
        &config,
        codex_identity(),
    )
    .unwrap();
    profile.model_api = Some(ApiInfo {
        id: "codex-fixture-model".into(),
        adapter: "openai-responses".into(),
        url: "https://example.invalid/v1/responses".into(),
        protocols: None,
    });
    profile.model_supports_tool_call = true;
    super::configure(&mut profile, "http://127.0.0.1:3456").unwrap();
    let mut expected = args;
    expected.extend(["cli".into(), "--shiju-model-source".into()]);
    assert_eq!(profile.config().args, expected);
    let history = PathBuf::from(&profile.config().env["SHIJU_CODEX_HISTORY_HOME"]);
    assert!(history.is_dir());
    let settings = fs::read_to_string(profile.directory().join("config.toml")).unwrap();
    let token = profile.binding.bearer_token();
    assert!(!settings.contains(token));
    assert!(!profile.config().args.iter().any(|arg| arg.contains(token)));
    let request = profile.directory().to_owned();
    drop(profile);
    assert!(!request.exists());
    assert!(history.is_dir());
}

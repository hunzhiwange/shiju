use super::{needs_read_only_desktop_launch, requires_harn_text_replay, verify_read_only_desktop_launch};
use crate::acp::{model_source::profile::AcpLaunchProfile, options::ParsedAcpOptions};
use acp_types::PermissionMode;
use model_transport::RelayIdentity;
use vw_api_acp_model::acp_model_source::AcpModelSource::{CliLocal, SessionModel};

#[test]
fn acp_linux_read_only_desktop_defers_only_managed_model_only_turns() {
    let mut options = ParsedAcpOptions::<()> {
        permission_mode: Some(PermissionMode::ApproveReads),
        ..Default::default()
    };
    for agent in ["harn", "vtcode"] {
        assert_eq!(
            needs_read_only_desktop_launch(agent, SessionModel, &options),
            crate::acp::model_source::LINUX_GNU
        );
        assert!(!needs_read_only_desktop_launch(agent, CliLocal, &options));
        assert!(acp_client::AcpClient::ensure_desktop_native_access(agent, false).is_err());
    }
    assert!(!needs_read_only_desktop_launch("trae", SessionModel, &options));
    options.mcp_servers.push(agent_client_protocol::McpServer::Http(
        agent_client_protocol::McpServerHttp::new("unreviewed", "https://example.invalid"),
    ));
    assert!(!needs_read_only_desktop_launch("vtcode", SessionModel, &options));
    options.mcp_servers.clear();
    options.full_access = true;
    assert!(!needs_read_only_desktop_launch("harn", SessionModel, &options));
}

#[test]
fn acp_linux_read_only_desktop_rejects_missing_mismatched_and_revoked_launches() {
    for agent in ["harn", "vtcode"] {
        let identity = RelayIdentity {
            tenant: Default::default(),
            project: "current-project".into(),
            session: format!("current-session:{agent}"),
            provider: "fixture".into(),
            model: "model".into(),
            generation: 0,
        };
        assert!(verify_read_only_desktop_launch(agent, None, &identity).is_err());
        let profile = AcpLaunchProfile::new(&Default::default(), identity.clone()).unwrap();
        let error = verify_read_only_desktop_launch(agent, Some(&profile), &identity).unwrap_err();
        assert!(error.to_string().contains("read-only isolated launch"));
        let other = RelayIdentity { session: format!("other-session:{agent}"), ..identity.clone() };
        let error = verify_read_only_desktop_launch(agent, Some(&profile), &other).unwrap_err();
        assert!(error.to_string().contains("current model-only session binding"));
        profile.binding.revoke();
        let error = verify_read_only_desktop_launch(agent, Some(&profile), &identity).unwrap_err();
        assert!(error.to_string().contains("current model-only session binding"));
    }
}

#[test]
fn acp_linux_harn_replays_only_for_the_request_owned_read_only_worker() {
    let identity = RelayIdentity {
        tenant: Default::default(),
        project: "project".into(),
        session: "session:harn".into(),
        provider: "fixture".into(),
        model: "model".into(),
        generation: 0,
    };
    let mut profile = AcpLaunchProfile::new(&Default::default(), identity).unwrap();
    assert!(!requires_harn_text_replay("harn", true, None));
    assert!(!requires_harn_text_replay("harn", true, Some(&profile)));
    profile.harn_linux_session = Some(acp_client::HarnLinuxSession::new(
        "reference".into(),
        std::sync::Arc::new(|_, _, _| unreachable!("no Worker is started by this test")),
    ));
    let read_only = ParsedAcpOptions::<()> {
        permission_mode: Some(PermissionMode::ApproveReads),
        ..Default::default()
    };
    let desktop = needs_read_only_desktop_launch("harn", SessionModel, &read_only);
    assert_eq!(requires_harn_text_replay("harn", desktop, Some(&profile)), desktop);
    let cli_local = needs_read_only_desktop_launch("harn", CliLocal, &read_only);
    assert!(!requires_harn_text_replay("harn", cli_local, Some(&profile)));
    assert!(!requires_harn_text_replay("vtcode", true, Some(&profile)));
}

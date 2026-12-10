use super::*;
use crate::acp::{options::ParsedAcpOptions, session::bind_desktop_access};
use acp_types::{NonInteractivePermissionPolicy, PermissionMode, SessionSkillMount};
use vw_api_acp_model::acp_model_source::AcpModelSource::{CliLocal, SessionModel};

#[test]
fn antigravity_session_model_and_skills_require_current_full_access() {
    let workspace = std::env::temp_dir();
    let mut options = ParsedAcpOptions::<()> {
        full_access: true,
        skill_mounts: vec![SessionSkillMount {
            name: "demo".into(),
            path: workspace.join("demo").to_str().unwrap().into(),
        }],
        ..Default::default()
    };
    assert!(validate_antigravity_access(SessionModel, &options, false).is_err());
    let mut denied = options.clone();
    bind_desktop_access(&mut denied, workspace.clone(), false);
    assert!(validate_antigravity_access(SessionModel, &denied, false).is_err());

    bind_desktop_access(&mut options, workspace, true);
    assert!(validate_antigravity_access(SessionModel, &options, false).is_ok());
    assert!(validate_antigravity_access(SessionModel, &options, true).is_err());
    assert!(validate_antigravity_access(CliLocal, &options, false).is_err());
    options.permission_mode = Some(PermissionMode::ApproveReads);
    assert!(validate_antigravity_access(SessionModel, &options, false).is_err());
    options.permission_mode = Some(PermissionMode::ApproveAll);
    options.non_interactive_permissions = Some(NonInteractivePermissionPolicy::Deny);
    assert!(validate_antigravity_access(SessionModel, &options, false).is_err());
}

#[test]
fn antigravity_applies_workspace_grant_to_selected_and_workflow_mcp() {
    use agent_client_protocol::{McpServer, McpServerHttp};
    let mut options = ParsedAcpOptions::<()>::default();
    let server = McpServerHttp::new("fixture", "http://127.0.0.1:12345/mcp");

    options.mcp_servers = vec![McpServer::Http(server.clone())];
    assert!(validate_antigravity_access(CliLocal, &options, false).is_err());
    options.mcp_servers.clear();
    assert!(validate_antigravity_access(CliLocal, &options, false).is_ok());
    options.workflow_mcp = Some(server);
    assert!(validate_antigravity_access(CliLocal, &options, false).is_err());
    options.full_access = true;
    bind_desktop_access(&mut options, std::env::temp_dir(), true);
    assert!(validate_antigravity_access(CliLocal, &options, false).is_ok());
    assert!(validate_antigravity_access(CliLocal, &options, true).is_err());
}

#[cfg(any(target_os = "linux", windows))]
#[test]
fn antigravity_platform_dispatch_accepts_managed_skills_and_mcp_on_supported_targets() {
    let supported = acp_agent_registry::ANTIGRAVITY_SESSION_MODEL_TARGET;
    assert_eq!(crate::acp::skill_mounts::validate("antigravity", true).is_ok(), supported);
    #[cfg(target_os = "linux")]
    {
        assert_eq!(
            crate::acp::model_source::validate_linux_session_model_target("antigravity").is_ok(),
            supported
        );
        assert_eq!(
            validate_linux_session_mcp("antigravity", SessionModel, true).is_ok(),
            supported
        );
        assert!(validate_linux_session_mcp("antigravity", CliLocal, true).is_err());
    }
}

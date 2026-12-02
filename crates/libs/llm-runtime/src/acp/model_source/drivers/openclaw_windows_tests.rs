use super::{AcpModelSource, McpServer, project_mcp};
use crate::acp::options::ParsedAcpOptions;
use acp_types::{AcpSessionOptions, PermissionMode};
use agent_client_protocol::McpServerStdio;

#[test]
fn windows_openclaw_native_mcp_rejects_unenforceable_tool_allowlists() {
    const COMMAND: &str = r"C:\fixture\mcp.exe";
    let mut options = ParsedAcpOptions::<()> {
        full_access: true,
        mcp_servers: vec![McpServer::Stdio(McpServerStdio::new("fixture", COMMAND))],
        ..Default::default()
    };
    let source = AcpModelSource::SessionModel;
    let projected = project_mcp(&options, source).unwrap();
    assert_eq!(projected["fixture"]["command"], COMMAND);

    for allowed_tools in [vec![], vec!["fixture__read".into()]] {
        options.session_options =
            Some(AcpSessionOptions { allowed_tools: Some(allowed_tools), ..Default::default() });
        let error = project_mcp(&options, source).unwrap_err();
        assert!(error.to_string().contains("session tool allowlist"));
    }

    options.session_options = None;
    options.full_access = false;
    options.permission_mode = Some(PermissionMode::ApproveReads);
    assert!(project_mcp(&options, source).is_err());

    options.full_access = true;
    options.permission_mode = None;
    assert!(project_mcp(&options, AcpModelSource::CliLocal).is_err());
}

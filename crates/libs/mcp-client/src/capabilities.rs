use anyhow::{Result, bail};
use rmcp::model::{ClientCapabilities, ClientInfo, ProtocolVersion, ServerInfo};

pub fn client_info() -> ClientInfo {
    ClientInfo {
        protocol_version: ProtocolVersion::V_2025_06_18,
        capabilities: ClientCapabilities::default(),
        client_info: Default::default(),
    }
}

pub fn validate_server_protocol(info: Option<&ServerInfo>) -> Result<()> {
    let Some(info) = info else {
        bail!("MCP server did not provide negotiated protocol information");
    };
    if ![
        ProtocolVersion::V_2024_11_05,
        ProtocolVersion::V_2025_03_26,
        ProtocolVersion::V_2025_06_18,
    ]
    .contains(&info.protocol_version)
    {
        bail!("MCP server negotiated an unsupported protocol version");
    }
    Ok(())
}

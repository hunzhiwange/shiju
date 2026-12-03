//! Keep native graph workers behind the existing host-reviewed, revocable selection.
use super::{ReviewValidity, profile::AcpLaunchProfile};
use acp_types::AcpMcpServer;
use sha2::{Digest, Sha256};
use std::{collections::HashSet, fs::File, io::Read, path::Path, sync::Arc};

pub(super) struct Plan {
    servers: Vec<AcpMcpServer>,
    allowed: HashSet<String>,
    current: ReviewValidity,
}

fn digest(path: &Path) -> anyhow::Result<Vec<u8>> {
    let mut file = File::open(path)?;
    anyhow::ensure!(file.metadata()?.is_file(), "Invalid reviewed graph executable");
    let mut digest = Sha256::new();
    let mut buffer = [0; 65536];
    loop {
        let count = file.read(&mut buffer)?;
        if count == 0 {
            break;
        }
        digest.update(&buffer[..count]);
    }
    Ok(digest.finalize().to_vec())
}

pub(super) async fn prepare(
    profile: &AcpLaunchProfile,
    cwd: &Path,
    servers: &[AcpMcpServer],
) -> anyhow::Result<Plan> {
    use crate::agent_apps::mcp::acp_mount::reviewed_linux_stdio_list;
    let (entry, _) = acp_agent_registry::reviewed_agent_command("aionrs")
        .map_err(anyhow::Error::msg)?
        .ok_or_else(|| anyhow::anyhow!("Missing reviewed AionRS installation"))?;
    let graph = Path::new(&entry).with_file_name("rustcodegraph");
    let expected = digest(&graph)?;
    let selected = reviewed_linux_stdio_list(profile.binding.clone(), cwd, servers).await?;
    anyhow::ensure!(
        !selected.is_empty() && selected.len() >= servers.len() && selected.len() <= 16,
        "Missing AionRS reviewed MCP selection"
    );
    let mut declarations = Vec::new();
    let mut allowed = HashSet::new();
    let mut guards = Vec::new();
    for selection in selected {
        let AcpMcpServer::Stdio(mut server) = selection.server else {
            anyhow::bail!("AionRS Linux requires reviewed native stdio");
        };
        anyhow::ensure!(
            server.env.is_empty()
                && server.command.file_name().is_some_and(|name| name == "rustcodegraph")
                && digest(&selection.review.executable())? == expected,
            "AionRS Linux graph revision differs from the installed, exec-locked entry"
        );
        let mut policy = acp_config::McpServerManagement::default_for_server(&server.name);
        if let Some(value) =
            server.meta.as_ref().and_then(|meta| meta.get("shiju.aionrs.toolPolicy"))
        {
            policy.allowed_tools = serde_json::from_value(value["allow"].clone())?;
            policy.denied_tools = serde_json::from_value(value["deny"].clone())?;
        }
        let names = selection
            .review
            .allowed_tools()
            .iter()
            .filter_map(|name| {
                let id = tool_mcp::mcp_tool::mcp_tool_id(&server.name, name).ok()?;
                mcp_client::mcp_tool_allowed(&policy, name, &id).then(|| name.clone())
            })
            .collect::<Vec<_>>();
        anyhow::ensure!(!names.is_empty(), "No reviewed AionRS graph tools remain selected");
        for name in &names {
            allowed.insert(format!("mcp__{}__{name}", server.name));
        }
        server
            .meta
            .get_or_insert_default()
            .insert("shiju.aionrs.toolPolicy".into(), serde_json::json!({"allow":names,"deny":[]}));
        // Execute the selected bytes from the current installation; the session
        // factory subsequently binds the same complete runtime to its private tree.
        server.command = graph.clone();
        declarations.push(AcpMcpServer::Stdio(server));
        guards.push(selection.current);
    }
    let binding = profile.binding.clone();
    let current: ReviewValidity = Arc::new(move || {
        if guards.iter().all(|guard| guard()) {
            true
        } else {
            binding.revoke();
            false
        }
    });
    anyhow::ensure!(current(), "AionRS MCP selection was revoked");
    Ok(Plan { servers: declarations, allowed, current })
}

impl Plan {
    pub(super) fn current(&self) -> ReviewValidity {
        self.current.clone()
    }
    pub(super) fn bind(self, profile: &mut AcpLaunchProfile) -> anyhow::Result<()> {
        anyhow::ensure!((self.current)(), "AionRS MCP selection was revoked");
        let approve = approval(self.allowed, self.current.clone());
        profile.managed_mcp = Some((self.servers, approve));
        profile.managed_mcp_current = Some(self.current);
        Ok(())
    }
}

fn approval(allowed: HashSet<String>, current: ReviewValidity) -> acp_client::ManagedMcpApproval {
    Arc::new(move |name, call_id, _args, valid| {
        !call_id.trim().is_empty() && allowed.contains(name) && current() && valid()
    })
}

#[cfg(test)]
#[path = "aionrs_linux_mcp_tests.rs"]
mod tests;

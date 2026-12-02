//! Import compatible Claude Code providers into the Claude Desktop catalog.
use super::*;
use serde_json::Value;
use vw_agent_apps::providers::claude_desktop_import;
impl AppProviderStore {
    pub fn desktop_import_claude(&self, tenant: &TenantScope) -> Result<usize, String> {
        let prefix = format!("{}:", serde_json::to_string(&AppId::Claude).unwrap());
        let mut imported = 0;
        for entry in
            self.settings.list(tenant, NAMESPACE).map_err(|_| "provider storage unavailable")?
        {
            let Some(id) = entry.config_key.strip_prefix(&prefix) else { continue };
            let key = Self::key(AppId::ClaudeDesktop, id)?;
            if self
                .settings
                .get(tenant, NAMESPACE, &key)
                .map_err(|_| "provider storage unavailable")?
                .is_some()
            {
                continue;
            }
            let source: Value =
                serde_json::from_str(&entry.payload_json).map_err(|_| "invalid provider record")?;
            let Some(row) = claude_desktop_import::import_row(&source)? else { continue };
            if self
                .settings
                .insert_if_absent(tenant, NAMESPACE, &key, &row.to_string())
                .map_err(|_| "provider storage unavailable")?
            {
                imported += 1;
            }
        }
        Ok(imported)
    }
}

use super::mcp_connections::{McpSessionConnections, configuration_key};
use agent_client_protocol::McpServer;
use anyhow::{Result, bail};
use mcp_client::{ToolCatalogBinding, server_name};
use std::collections::HashSet;
use std::sync::Arc;
use std::time::Instant;
use tool_catalog::catalog::ToolCatalog;
use tool_types::Tool;

#[derive(Clone)]
pub(super) struct Source {
    server: McpServer,
    management: acp_config::McpServerManagement,
    binding: Option<ToolCatalogBinding>,
    last_refreshed: Instant,
    dirty: bool,
}

enum SourceRefreshPlan {
    Enabled,
    Disabled,
    #[cfg(not(target_arch = "wasm32"))]
    Revoked,
    Fresh,
    Stale,
}

impl McpSessionConnections {
    fn source_is_fresh(&self, source: &Source, now: Instant) -> bool {
        if source.dirty {
            return false;
        }
        let Some(binding) = source.binding.as_ref() else {
            return false;
        };
        let Some(live) = self.live_catalogs(&source.server) else {
            return false;
        };
        if !binding.is_same_connection(&live) || !binding.is_live_revision_unchanged() {
            return false;
        }
        if binding.supports_list_changed() {
            return true;
        }
        now.saturating_duration_since(source.last_refreshed) < self.tool_refresh_ttl
    }

    pub fn register_tool_source(
        &self,
        server: McpServer,
        management: acp_config::McpServerManagement,
    ) {
        let binding = self.tool_binding(&server);
        if binding.is_none() {
            return;
        }
        let mut state = self.state.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        match state.tool_sources.entry(server_name(&server).to_owned()) {
            std::collections::hash_map::Entry::Occupied(mut entry) => {
                let changed = entry.get().management != management
                    || configuration_key(&entry.get().server).ok()
                        != configuration_key(&server).ok();
                entry.get_mut().server = server;
                entry.get_mut().management = management;
                if changed {
                    entry.get_mut().dirty = true;
                }
            }
            std::collections::hash_map::Entry::Vacant(entry) => {
                entry.insert(Source {
                    server,
                    management,
                    binding,
                    last_refreshed: Instant::now(),
                    dirty: false,
                });
            }
        }
    }

    pub async fn discover_catalog_tools(
        self: &Arc<Self>,
        server: &McpServer,
        management: acp_config::McpServerManagement,
        existing_ids: &[&str],
    ) -> Result<Vec<Arc<dyn Tool>>> {
        let discovered = self
            .host
            .discover(server.clone(), management.clone(), existing_ids, self.clone())
            .await?;
        self.register_tool_source(server.clone(), management);
        Ok(discovered)
    }

    pub async fn refresh_tool_catalog(self: &Arc<Self>, catalog: &ToolCatalog) -> Result<()> {
        let _refresh = self.tool_refresh.lock().await;
        self.ensure_ready()?;
        let sources = self
            .state
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .tool_sources
            .clone();
        if sources.is_empty() {
            return Ok(());
        }

        let now = Instant::now();
        let mut source_states = Vec::with_capacity(sources.len());
        let mut any_stale = false;
        {
            let state = self.state.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
            for (name, source) in &sources {
                let enabled = state.allowed.as_ref().is_none_or(|allowed| {
                    allowed.get(name) == configuration_key(&source.server).ok().as_ref()
                });
                if !enabled {
                    any_stale = true;
                    source_states.push((name.as_str(), source, SourceRefreshPlan::Disabled));
                } else {
                    source_states.push((name.as_str(), source, SourceRefreshPlan::Enabled));
                }
            }
        }
        for (_, source, plan) in &mut source_states {
            if !matches!(plan, SourceRefreshPlan::Enabled) {
                continue;
            }
            #[cfg(not(target_arch = "wasm32"))]
            if !self.managed_selection_is_current(&source.server)? {
                any_stale = true;
                *plan = SourceRefreshPlan::Revoked;
                continue;
            }
            if self.source_is_fresh(source, now) {
                *plan = SourceRefreshPlan::Fresh;
            } else {
                any_stale = true;
                *plan = SourceRefreshPlan::Stale;
            }
        }

        if !any_stale {
            return Ok(());
        }

        let stale_or_removed: HashSet<&str> = source_states
            .iter()
            .filter_map(|(name, _, plan)| {
                (!matches!(plan, SourceRefreshPlan::Fresh)).then_some(*name)
            })
            .collect();
        let previous = catalog.snapshot();
        let mut tools: Vec<_> = previous
            .tools()
            .iter()
            .filter(|tool| {
                let spec = tool.spec();
                spec.source != vw_api_tools::ToolSource::Mcp
                    || !spec
                        .identity
                        .namespace
                        .as_ref()
                        .is_some_and(|name| stale_or_removed.contains(name.as_str()))
            })
            .cloned()
            .collect();

        let mut bindings = Vec::new();
        #[cfg(not(target_arch = "wasm32"))]
        let mut revoked = Vec::new();
        let mut changed = false;

        for (name, source, plan) in source_states {
            match plan {
                SourceRefreshPlan::Disabled => {
                    changed = true;
                }
                #[cfg(not(target_arch = "wasm32"))]
                SourceRefreshPlan::Revoked => {
                    revoked.push(&source.server);
                    changed = true;
                }
                SourceRefreshPlan::Fresh => {
                    bindings.push((name.to_owned(), source.binding.clone(), false));
                }
                SourceRefreshPlan::Stale => {
                    let ids: Vec<_> = tools.iter().map(|tool| tool.spec().id).collect();
                    let refs: Vec<_> = ids.iter().map(String::as_str).collect();
                    let discovered = self
                        .host
                        .discover(
                            source.server.clone(),
                            source.management.clone(),
                            &refs,
                            self.clone(),
                        )
                        .await?;
                    let binding = self.tool_binding(&source.server);
                    changed |= !source
                        .binding
                        .as_ref()
                        .zip(binding.as_ref())
                        .is_some_and(|(before, after)| before.same_catalog(after));
                    tools.extend(discovered.into_iter().filter(|tool| {
                        let spec = tool.spec();
                        previous.authorizes(&spec.id)
                            || (!source.management.allowed_tools.is_empty()
                                && mcp_client::mcp_tool_allowed(
                                    &source.management,
                                    &spec.identity.name,
                                    &spec.id,
                                ))
                    }));
                    bindings.push((name.to_owned(), binding, true));
                }
                SourceRefreshPlan::Enabled => unreachable!(),
            }
        }

        if !changed {
            let before: std::collections::BTreeMap<_, _> =
                previous.specs().into_iter().map(|spec| (spec.id.clone(), spec.to_dto())).collect();
            let after: std::collections::BTreeMap<_, _> = tools
                .iter()
                .map(|tool| tool.spec())
                .map(|spec| (spec.id.clone(), spec.to_dto()))
                .collect();
            if before == after {
                let refreshed_at = Instant::now();
                let mut state =
                    self.state.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
                for (name, binding, refreshed) in bindings {
                    if refreshed && let Some(source) = state.tool_sources.get_mut(&name) {
                        source.binding = binding;
                        source.last_refreshed = refreshed_at;
                        if sources
                            .get(&name)
                            .is_some_and(|snapshot| snapshot.management == source.management)
                        {
                            source.dirty = false;
                        }
                    }
                }
                return Ok(());
            }
        }

        let ids = tools.iter().map(|tool| tool.spec().id).collect::<Vec<_>>();
        let mut state = self.state.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        if state.closed {
            bail!("MCP session is closed");
        }
        for (name, binding, _) in &bindings {
            let source = sources.get(name).expect("registered MCP source");
            if state.allowed.as_ref().is_some_and(|allowed| {
                allowed.get(name) != configuration_key(&source.server).ok().as_ref()
            }) || !binding.as_ref().is_some_and(|binding| binding.same_catalog(binding))
            {
                bail!("MCP connection changed during refresh; retry at the next request");
            }
        }
        catalog.replace_if_current(&previous, tools, ids)?;
        #[cfg(not(target_arch = "wasm32"))]
        for server in revoked {
            state.retire_managed_server(server);
        }
        state.tool_sources.retain(|name, _| bindings.iter().any(|(enabled, _, _)| enabled == name));
        let refreshed_at = Instant::now();
        for (name, binding, refreshed) in bindings {
            if refreshed && let Some(source) = state.tool_sources.get_mut(&name) {
                source.binding = binding;
                source.last_refreshed = refreshed_at;
                if sources
                    .get(&name)
                    .is_some_and(|snapshot| snapshot.management == source.management)
                {
                    source.dirty = false;
                }
            }
        }
        Ok(())
    }
}

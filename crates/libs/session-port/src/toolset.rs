use std::{fmt, sync::Arc};
use tool_types::Tool;

pub trait SessionCatalog: Default {
    fn from_runtime_tools(tools: Vec<Arc<dyn Tool>>) -> Self;
    fn tools(&self) -> &[Arc<dyn Tool>];
}

pub trait SessionConnections {
    fn shutdown(&self);
}

pub struct SessionToolset<C: SessionCatalog, M: SessionConnections> {
    catalog: Arc<C>,
    mcp_lease: Option<Arc<McpSessionLease<M>>>,
}

struct McpSessionLease<M: SessionConnections>(Arc<M>);
impl<M: SessionConnections> Drop for McpSessionLease<M> {
    fn drop(&mut self) {
        self.0.shutdown();
    }
}

impl<C: SessionCatalog, M: SessionConnections> fmt::Debug for SessionToolset<C, M> {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.debug_struct("SessionToolset").field("len", &self.catalog.tools().len()).finish()
    }
}

impl<C: SessionCatalog, M: SessionConnections> SessionToolset<C, M> {
    pub fn new(tools: Vec<Arc<dyn Tool>>) -> Self {
        Self {
            catalog: Arc::new(C::from_runtime_tools(tools)),
            mcp_lease: None,
        }
    }

    pub fn with_mcp_connections(
        mut self,
        connections: Arc<M>,
    ) -> Self {
        self.mcp_lease = Some(Arc::new(McpSessionLease(connections)));
        self
    }

    pub fn mcp_connections(&self) -> Option<Arc<M>> {
        self.mcp_lease.as_ref().map(|lease| lease.0.clone())
    }

    pub fn tools(&self) -> &[Arc<dyn Tool>] {
        self.catalog.tools()
    }

    pub fn with_catalog(
        mut self,
        catalog: Arc<C>,
    ) -> Self {
        self.catalog = catalog;
        self
    }

    pub fn catalog(&self) -> &Arc<C> {
        &self.catalog
    }

    pub fn len(&self) -> usize {
        self.catalog.tools().len()
    }

    pub fn is_empty(&self) -> bool {
        self.catalog.tools().is_empty()
    }
}

impl<C: SessionCatalog, M: SessionConnections> Clone for SessionToolset<C, M> {
    fn clone(&self) -> Self {
        Self { catalog: self.catalog.clone(), mcp_lease: self.mcp_lease.clone() }
    }
}

impl<C: SessionCatalog, M: SessionConnections> Default for SessionToolset<C, M> {
    fn default() -> Self {
        Self { catalog: Arc::new(C::default()), mcp_lease: None }
    }
}

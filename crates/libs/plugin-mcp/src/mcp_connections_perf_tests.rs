use super::*;
use crate::catalog_test_support::{Fixture, Service};
use crate::connection_host::{ConnectionHost, HostFuture};
use crate::mcp_connection_settings::{ConnectionSettings, bind};
use agent_client_protocol::{McpServer, McpServerHttp, McpServerStdio};
use mcp_client::{FormOwner, RunningMcpPeer};
use rmcp::model::CallToolRequestParam;
use std::borrow::Cow;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use tool_catalog::catalog::ToolCatalog;
use tool_types::{Tool, ToolResult, ToolSpec};
use vw_api_tools::{ToolIdentity, ToolSource};

struct DummyMcpTool {
    spec: ToolSpec,
}

impl Tool for DummyMcpTool {
    fn name(&self) -> &str {
        &self.spec.id
    }

    fn description(&self) -> &str {
        &self.spec.description
    }

    fn parameters_schema(&self) -> serde_json::Value {
        self.spec.input_schema.clone()
    }

    fn spec(&self) -> ToolSpec {
        self.spec.clone()
    }

    fn execute<'life0, 'async_trait>(
        &'life0 self,
        _args: serde_json::Value,
    ) -> Pin<Box<dyn Future<Output = anyhow::Result<ToolResult>> + Send + 'async_trait>>
    where
        'life0: 'async_trait,
        Self: 'async_trait,
    {
        Box::pin(async { Ok(ToolResult { success: true, output: "ok".into(), error: None }) })
    }
}

struct TestClientHost;

impl mcp_client::client::ClientHost for TestClientHost {
    fn runtime_stdio_cwd(&self, _: &McpServerStdio) -> anyhow::Result<Option<PathBuf>> {
        Ok(None)
    }

    fn http_headers<'a>(
        &'a self,
        _: &'a McpServerHttp,
        _: Option<&'a FormOwner>,
    ) -> HostFuture<'a, Option<reqwest_012::header::HeaderMap>> {
        Box::pin(async { Ok(None) })
    }

    fn request_elicitation(
        &self,
        _: FormOwner,
        _: String,
        _: rmcp::model::CreateElicitationRequestParam,
        _: CancellationToken,
        _: CancellationToken,
        _: Option<serde_json::Value>,
    ) -> Pin<
        Box<
            dyn Future<
                    Output = std::result::Result<
                        rmcp::model::CreateElicitationResult,
                        rmcp::model::ErrorData,
                    >,
                > + Send
                + '_,
        >,
    > {
        Box::pin(async { panic!("test host does not support elicitation") })
    }
}

struct TestConnectionHost {
    discover_calls: Arc<AtomicUsize>,
}

impl TestConnectionHost {
    fn new(discover_calls: Arc<AtomicUsize>) -> Arc<dyn ConnectionHost> {
        Arc::new(Self { discover_calls })
    }
}

impl ConnectionHost for TestConnectionHost {
    fn request_abort(&self) -> anyhow::Result<Option<CancellationToken>> {
        Ok(None)
    }

    fn runtime_stdio_cwd(&self, _: &McpServerStdio) -> anyhow::Result<Option<PathBuf>> {
        Ok(None)
    }

    fn runtime_headers(
        &self,
        _: &McpServerHttp,
        _: Option<&str>,
    ) -> anyhow::Result<Option<reqwest_012::header::HeaderMap>> {
        anyhow::bail!("test host only uses stdio")
    }

    fn oauth_access<'a>(
        &'a self,
        _: &'a McpServerHttp,
        _: &'a FormOwner,
    ) -> HostFuture<'a, Option<String>> {
        Box::pin(async { anyhow::bail!("test host has no OAuth") })
    }

    fn oauth_cancellation(
        &self,
        _: &McpServerHttp,
        _: &FormOwner,
    ) -> anyhow::Result<CancellationToken> {
        anyhow::bail!("test host has no OAuth")
    }

    fn selection_is_current(
        &self,
        _: &McpServer,
        _: Option<&vw_api_transport::TenantScope>,
    ) -> anyhow::Result<bool> {
        Ok(true)
    }

    fn open_peer(
        &self,
        server: McpServer,
        startup: Duration,
        closed: CancellationToken,
        owner: Option<FormOwner>,
    ) -> HostFuture<'_, RunningMcpPeer> {
        Box::pin(mcp_client::open_server_peer(
            Arc::new(TestClientHost),
            server,
            startup,
            closed,
            owner,
        ))
    }

    fn discover<'a>(
        &'a self,
        server: McpServer,
        _management: acp_config::McpServerManagement,
        _existing_ids: &'a [&'a str],
        pool: Arc<McpSessionConnections>,
    ) -> HostFuture<'a, Vec<Arc<dyn Tool>>> {
        let discover_calls = Arc::clone(&self.discover_calls);
        Box::pin(async move {
            discover_calls.fetch_add(1, Ordering::SeqCst);
            let server_name = mcp_client::server_name(&server).to_owned();
            let listed = pool.list_tools(&server, Some(Duration::from_secs(5))).await?;
            Ok(listed
                .into_iter()
                .map(|tool| {
                    let id = format!("mcp__{server_name}__{}", tool.name);
                    let mut spec = ToolSpec::new(
                        id,
                        tool.description.as_deref().unwrap_or_default(),
                        serde_json::Value::Object(tool.input_schema.as_ref().clone()),
                    );
                    spec.source = ToolSource::Mcp;
                    spec.identity =
                        ToolIdentity::new(Some(server_name.clone()), tool.name.to_string())
                            .expect("valid tool identity");
                    Arc::new(DummyMcpTool { spec }) as Arc<dyn Tool>
                })
                .collect())
        })
    }

    fn revoke_app(&self, _: &vw_api_transport::TenantScope, _: &str, _: &Path) {}
}

#[tokio::test]
async fn same_server_requests_overlap_when_parallel_calls_allowed() {
    let fixture = Fixture::start().await;
    let pool = Arc::new(McpSessionConnections::new(TestConnectionHost::new(Arc::new(
        AtomicUsize::new(0),
    ))));

    let pool_a = Arc::clone(&pool);
    let server_a = fixture.server.clone();
    let slow_call = tokio::spawn(async move {
        pool_a
            .with_peer(&server_a, Some(Duration::from_secs(5)), |peer| {
                Box::pin(async move {
                    let args = serde_json::json!({"wait": true}).as_object().cloned();
                    peer.call_tool(CallToolRequestParam {
                        name: Cow::Borrowed("read"),
                        arguments: args,
                    })
                    .await
                    .map_err(anyhow::Error::from)
                })
            })
            .await
    });

    tokio::time::timeout(Duration::from_secs(5), fixture.service.call_started.notified())
        .await
        .expect("first call should reach MCP server");

    // While call 1 is blocked on the server, call 2 must proceed concurrently on the same server.
    let fast_result = tokio::time::timeout(
        Duration::from_secs(5),
        pool.with_peer(&fixture.server, Some(Duration::from_secs(5)), |peer| {
            Box::pin(async move {
                peer.call_tool(CallToolRequestParam {
                    name: Cow::Borrowed("read"),
                    arguments: Some(serde_json::Map::new()),
                })
                .await
                .map_err(anyhow::Error::from)
            })
        }),
    )
    .await
    .expect("second concurrent call should not block on first call")
    .expect("second concurrent call should succeed");
    assert!(!fast_result.is_error.unwrap_or(false));
    assert_eq!(fixture.service.calls.load(Ordering::SeqCst), 2);

    fixture.service.finish_call.notify_one();
    let slow_result = tokio::time::timeout(Duration::from_secs(5), slow_call)
        .await
        .expect("first call task should finish")
        .expect("first call join should succeed")
        .expect("first call should succeed");
    assert!(!slow_result.is_error.unwrap_or(false));
    pool.shutdown();
}

#[tokio::test]
async fn same_server_requests_serialize_when_parallel_calls_disabled() {
    let fixture = Fixture::start().await;
    let mut server = fixture.server.clone();
    bind(
        &mut server,
        ConnectionSettings { supports_parallel_tool_calls: Some(false), ..Default::default() },
    )
    .unwrap();
    let pool = Arc::new(McpSessionConnections::new(TestConnectionHost::new(Arc::new(
        AtomicUsize::new(0),
    ))));

    let pool_a = Arc::clone(&pool);
    let server_a = server.clone();
    let slow_call = tokio::spawn(async move {
        pool_a
            .with_peer(&server_a, Some(Duration::from_secs(5)), |peer| {
                Box::pin(async move {
                    let args = serde_json::json!({"wait": true}).as_object().cloned();
                    peer.call_tool(CallToolRequestParam {
                        name: Cow::Borrowed("read"),
                        arguments: args,
                    })
                    .await
                    .map_err(anyhow::Error::from)
                })
            })
            .await
    });

    tokio::time::timeout(Duration::from_secs(5), fixture.service.call_started.notified())
        .await
        .expect("first call should reach MCP server");

    let pool_b = Arc::clone(&pool);
    let server_b = server.clone();
    let second_call = tokio::spawn(async move {
        pool_b
            .with_peer(&server_b, Some(Duration::from_secs(5)), |peer| {
                Box::pin(async move {
                    peer.call_tool(CallToolRequestParam {
                        name: Cow::Borrowed("read"),
                        arguments: Some(serde_json::Map::new()),
                    })
                    .await
                    .map_err(anyhow::Error::from)
                })
            })
            .await
    });

    tokio::time::sleep(Duration::from_millis(80)).await;
    assert_eq!(
        fixture.service.calls.load(Ordering::SeqCst),
        1,
        "second call must wait for per-server semaphore when supports_parallel_tool_calls=false"
    );

    fixture.service.finish_call.notify_one();
    slow_call.await.unwrap().unwrap();
    second_call.await.unwrap().unwrap();
    assert_eq!(fixture.service.calls.load(Ordering::SeqCst), 2);
    pool.shutdown();
}

#[tokio::test]
async fn refresh_tool_catalog_skips_rpc_on_unchanged_revision_and_within_ttl() {
    // 1. Server with list_changed=true: skips discover/tools_list while revision is unchanged.
    let fixture = Fixture::start().await;
    let discover_calls = Arc::new(AtomicUsize::new(0));
    let pool =
        Arc::new(McpSessionConnections::new(TestConnectionHost::new(Arc::clone(&discover_calls))));
    let management = acp_config::McpServerManagement::default_for_server("catalog");
    let tools = pool.discover_catalog_tools(&fixture.server, management, &[]).await.unwrap();
    let ids = tools.iter().map(|tool| tool.spec().id).collect::<Vec<_>>();
    let catalog = ToolCatalog::default();
    catalog.replace(tools, ids).unwrap();
    assert_eq!(discover_calls.load(Ordering::SeqCst), 1);
    let initial_lists = fixture.service.lists.load(Ordering::SeqCst);

    pool.refresh_tool_catalog(&catalog).await.unwrap();
    pool.refresh_tool_catalog(&catalog).await.unwrap();
    assert_eq!(
        discover_calls.load(Ordering::SeqCst),
        1,
        "unchanged list_changed revision must not re-discover"
    );
    assert_eq!(fixture.service.lists.load(Ordering::SeqCst), initial_lists);

    let before_rev = pool.tool_revision(&fixture.server).unwrap();
    fixture.changed(false).await;
    tokio::time::timeout(Duration::from_secs(5), async {
        while pool.tool_revision(&fixture.server) == Some(before_rev) {
            tokio::task::yield_now().await;
        }
    })
    .await
    .expect("tool revision should advance after list_changed notification");
    pool.refresh_tool_catalog(&catalog).await.unwrap();
    assert_eq!(discover_calls.load(Ordering::SeqCst), 2);
    assert!(fixture.service.lists.load(Ordering::SeqCst) > initial_lists);
    pool.shutdown();

    // 2. Server without list_changed: skips discover/tools_list within TTL and refreshes after TTL.
    let service = Service::default();
    service.unadvertised.store(1, Ordering::SeqCst);
    let fixture = Fixture::with_service(service).await;
    let discover_calls = Arc::new(AtomicUsize::new(0));
    let pool = Arc::new(
        McpSessionConnections::new(TestConnectionHost::new(Arc::clone(&discover_calls)))
            .with_tool_refresh_ttl(Duration::from_millis(80)),
    );
    let management = acp_config::McpServerManagement::default_for_server("catalog");
    let tools = pool.discover_catalog_tools(&fixture.server, management, &[]).await.unwrap();
    let ids = tools.iter().map(|tool| tool.spec().id).collect::<Vec<_>>();
    let catalog = ToolCatalog::default();
    catalog.replace(tools, ids).unwrap();
    assert_eq!(discover_calls.load(Ordering::SeqCst), 1);
    assert_eq!(fixture.service.lists.load(Ordering::SeqCst), 1);

    pool.refresh_tool_catalog(&catalog).await.unwrap();
    assert_eq!(
        discover_calls.load(Ordering::SeqCst),
        1,
        "non-list_changed server must reuse cached catalog within TTL"
    );
    assert_eq!(fixture.service.lists.load(Ordering::SeqCst), 1);

    tokio::time::sleep(Duration::from_millis(100)).await;
    pool.refresh_tool_catalog(&catalog).await.unwrap();
    assert_eq!(
        discover_calls.load(Ordering::SeqCst),
        2,
        "non-list_changed server must refresh once TTL expires"
    );
    assert_eq!(fixture.service.lists.load(Ordering::SeqCst), 2);

    // TTL resets after refresh even when tools did not change.
    pool.refresh_tool_catalog(&catalog).await.unwrap();
    assert_eq!(discover_calls.load(Ordering::SeqCst), 2);
    assert_eq!(fixture.service.lists.load(Ordering::SeqCst), 2);
    pool.shutdown();
}

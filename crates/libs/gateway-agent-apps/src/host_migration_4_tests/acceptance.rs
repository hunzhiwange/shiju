//! macOS acceptance through the production HTTP router and SDK, without a desktop.
use gateway_app_diagnostics::GatewayAppDiagnosticsClient;
use app_provider_services::AppProviderStore;
use app_diagnostics_runtime::agent_apps_diagnostic_jobs::DiagnosticJobs;
use agent_database::GlobalDatabase;
use axum::{Extension, Router};
use serde_json::{Value, json};
use std::{
    os::unix::fs::PermissionsExt,
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicUsize, Ordering},
    },
    time::Duration,
};
use tokio::{
    io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader},
    net::TcpListener,
};
use vw_api_app_identity::AppId;
use vw_api_app_diagnostics::*;
use vw_api_app_provider_base::AppProviderWrite;
use vw_api_app_provider_base::ProviderProtocol;
use vw_api_transport::id::TenantScope;
use {gateway_endpoint::{GatewayEndpoint}, {gateway_app_settings::AgentAppsSettingsError, vw_gateway_client::GatewayClient}};

const TOKEN: &str = "fixture-macos-diagnostic-member-00001";

struct Servers(Vec<tokio::task::JoinHandle<()>>);
impl Drop for Servers {
    fn drop(&mut self) {
        for task in &self.0 {
            task.abort();
        }
    }
}

async fn terminal(
    client: &GatewayClient,
    scope: &DiagnosticScopeQuery,
    job: &DiagnosticJobIdentity,
) -> DiagnosticJobSnapshot {
    tokio::time::timeout(Duration::from_secs(10), async {
        loop {
            let snapshot = GatewayAppDiagnosticsClient::new(client.transport().clone()).diagnostic_status(scope, &job.task_id, TOKEN).await.unwrap();
            if !matches!(
                snapshot.state,
                DiagnosticJobState::Queued {}
                    | DiagnosticJobState::Running {}
                    | DiagnosticJobState::Cancelling {}
            ) {
                return snapshot;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    })
    .await
    .expect("diagnostic never released its resources")
}

fn rejected(error: AgentAppsSettingsError, status: u16) {
    let code = if status == 404 {
        "not_found"
    } else if status == 401 {
        "unauthenticated"
    } else {
        "forbidden"
    };
    assert!(
        matches!(&error, AgentAppsSettingsError::Http { status: actual, body } if *actual == status && body["error"]["code"] == code),
        "{error:?}"
    );
}

#[tokio::test]
async fn diagnostic_macos_jobs_acceptance() -> anyhow::Result<()> {
    let root = tempfile::tempdir()?;
    std::fs::set_permissions(root.path(), std::fs::Permissions::from_mode(0o700))?;
    let database = GlobalDatabase::for_home(root.path())?;
    let tenant = TenantScope::new("platform", "company")?;
    let scope = DiagnosticScopeQuery {
        project_id: "project".into(),
        target_host_id: "host".into(),
        app_id: AppId::Claude,
    };
    let hang = Arc::new(AtomicBool::new(false));
    let requests = Arc::new(AtomicUsize::new(0));
    let (entered, mut arrivals) = tokio::sync::mpsc::unbounded_channel();
    let (closed, mut disconnects) = tokio::sync::mpsc::unbounded_channel();
    let upstream = TcpListener::bind("127.0.0.1:0").await?;
    let url = format!("http://{}/v1", upstream.local_addr()?);
    let mut servers = Servers(Vec::new());
    let (hanging, counted) = (hang.clone(), requests.clone());
    servers.0.push(tokio::spawn(async move {
        let mut peers = tokio::task::JoinSet::new();
        loop {
            tokio::select! {
                accepted = upstream.accept() => {
                    let (socket, _) = accepted.unwrap();
                    let (entered, closed, hang, requests) = (entered.clone(), closed.clone(), hanging.clone(), counted.clone());
                    peers.spawn(async move {
                        let mut socket = BufReader::new(socket);
                        let mut line = String::new();
                        socket.read_line(&mut line).await.unwrap();
                        let method = line.split_whitespace().next().unwrap().to_owned();
                        let mut length = 0;
                        loop {
                            line.clear();
                            socket.read_line(&mut line).await.unwrap();
                            if line == "\r\n" { break; }
                            if let Some(value) = line.to_ascii_lowercase().strip_prefix("content-length:") {
                                length = value.trim().parse::<usize>().unwrap();
                            }
                        }
                        let mut bytes = vec![0; length];
                        socket.read_exact(&mut bytes).await.unwrap();
                        let body: Value = serde_json::from_slice(&bytes).unwrap_or(Value::Null);
                        requests.fetch_add(1, Ordering::SeqCst);
                        if hang.load(Ordering::SeqCst) {
                            entered.send(()).unwrap();
                            assert_eq!(socket.read(&mut [0]).await.unwrap(), 0, "cancel must close the actual TCP request");
                            closed.send(()).unwrap();
                            return;
                        }
                        let (status, content_type, payload) = if body["stream"] == true {
                            (200, "text/event-stream", super::stream_fixtures::samples().into_iter().find(|(protocol, _, _)| *protocol == "anthropic").unwrap().2.to_owned())
                        } else if method == "POST" {
                            assert!(body.get("tools").is_none(), "model probes cannot carry tools");
                            (200, "application/json", json!({"type":"message","role":"assistant","model":"fixture-model","stop_reason":"end_turn","content":[{"type":"text","text":"OK"}]}).to_string())
                        } else { (200, "text/plain", String::new()) };
                        socket.write_all(format!("HTTP/1.1 {status} Fixture\r\nContent-Type: {content_type}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{payload}", payload.len()).as_bytes()).await.unwrap();
                    });
                }
                result = peers.join_next(), if !peers.is_empty() => { result.unwrap().unwrap(); }
            }
        }
    }));
    AppProviderStore::new(database.clone())
        .map_err(anyhow::Error::msg)?
        .save(
            &tenant,
            AppId::Claude,
            "provider",
            &AppProviderWrite {
                name: "Controlled macOS".into(),
                protocol: ProviderProtocol::Anthropic,
                api_key: "fixture-key".into(),
                base_url: url.clone(),
                model: "fixture-model".into(),
                request_options: None,
            },
        )
        .map_err(anyhow::Error::msg)?;
    let jobs = DiagnosticJobs::open(root.path()).unwrap();
    let router = Router::new()
        .nest("/v1", crate::agent_apps_diagnostics::router_with_policy(None))
        .layer(Extension(tenant.clone()))
        .layer(Extension(database))
        .layer(Extension(jobs.clone()));
    let listener = TcpListener::bind("127.0.0.1:0").await?;
    let client = GatewayClient::new(
        GatewayEndpoint::new("127.0.0.1", listener.local_addr()?.port()).with_tenant_scope(tenant),
    )
    .map_err(anyhow::Error::msg)?;
    servers.0.push(tokio::spawn(async move {
        axum::serve(listener, router).await.unwrap();
    }));
    let candidates = GatewayAppDiagnosticsClient::new(client.transport().clone()).diagnostic_endpoint_candidates(
            &scope,
            &DiagnosticEndpointCandidatesQuery {
                provider_id: "provider".into(),
                draft_urls: vec![],
                preset_name: None,
            },
            TOKEN,
        )
        .await?;
    let endpoint_id = candidates
        .candidates
        .iter()
        .find(|candidate| candidate.display_url == url)
        .expect("saved endpoint must be discoverable through the SDK")
        .id
        .clone();
    let probes = [
        DiagnosticStartRequest::Reachability { provider_id: "provider".into() },
        DiagnosticStartRequest::Speed {
            provider_id: "provider".into(),
            endpoint_ids: vec![endpoint_id],
        },
        DiagnosticStartRequest::Model {
            provider_id: "provider".into(),
            model_id: "fixture-model".into(),
            protocol: None,
        },
        DiagnosticStartRequest::Streaming {
            provider_id: "provider".into(),
            model_id: "fixture-model".into(),
        },
    ];
    let foreign = DiagnosticScopeQuery { project_id: "foreign".into(), ..scope.clone() };
    for probe in &probes {
        let other_app = DiagnosticScopeQuery { app_id: AppId::Codex, ..scope.clone() };
        let error = GatewayAppDiagnosticsClient::new(client.transport().clone())
            .diagnostic_start(&other_app, probe, TOKEN).await.unwrap_err();
        rejected(error, 404);
    }
    assert_eq!(requests.load(Ordering::SeqCst), 0);
    let mut completed = Vec::new();
    for probe in &probes {
        let start_count = requests.load(Ordering::SeqCst);
        let job = GatewayAppDiagnosticsClient::new(client.transport().clone()).diagnostic_start(&scope, probe, TOKEN).await?;
        let done = terminal(&client, &scope, &job).await;
        assert_eq!(done.state, DiagnosticJobState::Succeeded {}, "{probe:?}: {done:?}");
        assert_eq!(done.progress, DiagnosticProgress { completed: 1, total: Some(1) });
        let result = serde_json::to_value(done.results.as_ref().unwrap())?;
        assert_eq!(result[0]["report"]["outcome"]["status"], "succeeded", "{result}");
        assert_eq!(GatewayAppDiagnosticsClient::new(client.transport().clone()).diagnostic_cancel(&scope, &job.task_id, TOKEN).await?, done);
        assert_eq!(
            requests.load(Ordering::SeqCst) - start_count,
            if matches!(probe, DiagnosticStartRequest::Speed { .. }) { 2 } else { 1 }
        );
        eprintln!("controlled {probe:?}: succeeded, completed=1/1");
        completed.push(job);
    }
    hang.store(true, Ordering::SeqCst);
    for probe in &probes {
        let job = GatewayAppDiagnosticsClient::new(client.transport().clone()).diagnostic_start(&scope, probe, TOKEN).await?;
        tokio::time::timeout(Duration::from_secs(5), arrivals.recv()).await?.unwrap();
        let running = GatewayAppDiagnosticsClient::new(client.transport().clone()).diagnostic_status(&scope, &job.task_id, TOKEN).await?;
        assert_eq!(running.state, DiagnosticJobState::Running {});
        assert_eq!(running.progress.completed, 0);
        rejected(GatewayAppDiagnosticsClient::new(client.transport().clone()).diagnostic_cancel(&foreign, &job.task_id, TOKEN).await.unwrap_err(), 404);
        let cancelling = GatewayAppDiagnosticsClient::new(client.transport().clone()).diagnostic_cancel(&scope, &job.task_id, TOKEN).await?;
        assert!(matches!(
            cancelling.state,
            DiagnosticJobState::Cancelling {} | DiagnosticJobState::Cancelled {}
        ));
        let done = terminal(&client, &scope, &job).await;
        assert_eq!(done.state, DiagnosticJobState::Cancelled {});
        assert_eq!(done.progress.completed, 0);
        assert_eq!(done.results, Some(vec![]));
        assert_eq!(GatewayAppDiagnosticsClient::new(client.transport().clone()).diagnostic_cancel(&scope, &job.task_id, TOKEN).await?, done);
        tokio::time::timeout(Duration::from_secs(5), disconnects.recv()).await?.unwrap();
        let checkpoint: Value =
            serde_json::from_slice(&std::fs::read(root.path().join("diagnostics.json"))?)?;
        assert!(
            checkpoint
                .as_array()
                .unwrap()
                .iter()
                .any(|entry| entry["identity"]["taskId"] == job.task_id.as_ref()
                    && entry["state"]["status"] == "cancelled")
        );
        eprintln!(
            "controlled {probe:?}: running -> {:?} -> cancelled, cleanup observed",
            cancelling.state
        );
    }
    // All three production host permits must be reusable after actual cleanup.
    let mut active = Vec::new();
    for _ in 0..3 {
        active.push(GatewayAppDiagnosticsClient::new(client.transport().clone()).diagnostic_start(&scope, &probes[0], TOKEN).await?);
    }
    for _ in 0..3 {
        tokio::time::timeout(Duration::from_secs(5), arrivals.recv()).await?.unwrap();
    }
    let queued = GatewayAppDiagnosticsClient::new(client.transport().clone()).diagnostic_start(&scope, &probes[0], TOKEN).await?;
    assert_eq!(
        GatewayAppDiagnosticsClient::new(client.transport().clone()).diagnostic_status(&scope, &queued.task_id, TOKEN).await?.state,
        DiagnosticJobState::Queued {}
    );
    GatewayAppDiagnosticsClient::new(client.transport().clone()).diagnostic_cancel(&scope, &queued.task_id, TOKEN).await?;
    assert_eq!(terminal(&client, &scope, &queued).await.state, DiagnosticJobState::Cancelled {});
    for job in active {
        GatewayAppDiagnosticsClient::new(client.transport().clone()).diagnostic_cancel(&scope, &job.task_id, TOKEN).await?;
        assert_eq!(terminal(&client, &scope, &job).await.state, DiagnosticJobState::Cancelled {});
        tokio::time::timeout(Duration::from_secs(5), disconnects.recv()).await?.unwrap();
    }
    assert!(arrivals.try_recv().is_err(), "queued cancellation must not issue a request");
    tokio::time::pause();
    tokio::time::advance(Duration::from_secs(601)).await;
    tokio::time::resume();
    rejected(
        GatewayAppDiagnosticsClient::new(client.transport().clone()).diagnostic_status(&scope, &completed[0].task_id, TOKEN).await.unwrap_err(),
        404,
    );
    rejected(
        GatewayAppDiagnosticsClient::new(client.transport().clone()).diagnostic_cancel(&scope, &completed[0].task_id, TOKEN).await.unwrap_err(),
        404,
    );
    eprintln!(
        "controlled acceptance: four successes, four active cancellations, queued cancellation, three permits reusable, expired GET/POST=404"
    );
    for task in servers.0.drain(..) {
        task.abort();
        assert!(task.await.unwrap_err().is_cancelled());
    }
    Ok(())
}

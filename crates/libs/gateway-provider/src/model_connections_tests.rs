use super::*;
use agent_database::GlobalDatabase;
use app_auth_core::flow::{AuthAccountScope, AuthFlowTiming, AuthFlows};
use axum::{
    body::{Body, to_bytes},
    extract::Request,
    http::StatusCode,
    middleware::{self, Next},
    response::{IntoResponse, Response},
};
use model_types::{
    ProviderConnectResult, ProviderConnectionFlow, ProviderConnectionKind, ProviderConnectionMethod,
};
use serde_json::{Value, json};
use std::{
    sync::OnceLock,
    time::{Duration, Instant},
};
use tower::ServiceExt;
use vw_api_app_auth::{
    AuthAccount, AuthCredentialState, AuthErrorCode, AuthFlow, AuthFlowId, AuthLoginMethod,
    AuthService, AuthStartRequest,
};
use vw_api_transport::{COMPANY_ID_HEADER, PLATFORM_ID_HEADER, TimestampMs, UserId};

const SECRET: &str = "fixture-key-never-return";
const ACCOUNT: &str = "fixture-account-private";
const HOST: &str = "desktop-local";

fn app() -> (Router, tempfile::TempDir) {
    let root = tempfile::tempdir().unwrap();
    let db = GlobalDatabase::new(root.path().join("settings.db")).unwrap();
    let router = Router::new()
        .nest("/v1", router::<(), TestHost>())
        .layer(Extension(db))
        .layer(middleware::from_fn(fixture_identity))
        .layer(middleware::from_fn(gateway_types::tenant_scope::tenant_scope_middleware));
    (router, root)
}

async fn fixture_identity(mut request: Request, next: Next) -> Response {
    let mut tenant = request.extensions().get::<TenantScope>().unwrap().clone();
    let user = match (
        tenant.company_id().as_ref(),
        request.headers().get("authorization").and_then(|value| value.to_str().ok()),
    ) {
        ("company-a", Some("Bearer a-alice")) | ("company-b", Some("Bearer b-alice")) => "alice",
        ("company-a", Some("Bearer a-bob")) => "bob",
        _ => return StatusCode::UNAUTHORIZED.into_response(),
    };
    tenant = tenant.with_user_id(UserId::new(user).unwrap());
    request.extensions_mut().insert(tenant);
    next.run(request).await
}

async fn send(
    app: &Router,
    method: &str,
    uri: &str,
    company: &str,
    token: &str,
    body: Value,
) -> (StatusCode, Value) {
    let response = app
        .clone()
        .oneshot(
            Request::builder()
                .method(method)
                .uri(uri)
                .header("content-type", "application/json")
                .header(PLATFORM_ID_HEADER, "platform")
                .header(COMPANY_ID_HEADER, company)
                .header("authorization", format!("Bearer {token}"))
                .body(Body::from(body.to_string()))
                .unwrap(),
        )
        .await
        .unwrap();
    let status = response.status();
    assert_eq!(response.headers()["cache-control"], "no-store");
    let bytes = to_bytes(response.into_body(), 256 * 1024).await.unwrap();
    let text = String::from_utf8_lossy(&bytes);
    assert!(!text.contains(SECRET));
    assert!(!text.contains(ACCOUNT));
    (status, serde_json::from_slice(&bytes).unwrap())
}

async fn alice(app: &Router, method: &str, uri: &str, body: Value) -> (StatusCode, Value) {
    send(app, method, uri, "company-a", "a-alice", body).await
}

struct TestHost;

impl ProviderHost for TestHost {
    fn settings_provider_list(
        _: bool,
        _: bool,
    ) -> HostFuture<Result<SettingsProviderList, SettingsProviderError>> {
        Box::pin(async {
            let io = json!({"text":true,"audio":false,"image":false,"video":false,"pdf":false});
            let info = serde_json::from_value(json!({
                "id":"openai", "name":"OpenAI", "source":"api", "env":[],
                "key":SECRET, "options":{"arbitrary":{"credential":SECRET}},
                "models":{"fixture": {
                    "id":"fixture", "providerID":"openai", "name":"Fixture",
                    "api":{"id":"fixture","url":format!("https://fixture:{SECRET}@example.invalid/v1?key={SECRET}")},
                    "capabilities":{"temperature":true,"reasoning":false,"attachment":false,"toolcall":false,
                        "input":io,"output":io,"interleaved":false},
                    "cost":{"input":0,"output":0,"cache":{"read":0,"write":0}},
                    "limit":{"context":1000,"output":1000},"status":"active","release_date":"",
                    "options":{"config":SECRET},"headers":{"x-credential":SECRET},
                    "variants":{"fast":{"credential":SECRET}}
                }}
            }))
            .unwrap();
            Ok((HashMap::from([("openai".to_owned(), info)]), HashMap::new(), Some("openai/fixture".into())))
        })
    }

    fn resolve_directory(query: &InstanceQuery, _: &HeaderMap) -> String {
        query.directory.clone().unwrap_or_else(|| "/test".into())
    }

    fn with_context<T: Send + 'static>(
        _: TenantScope,
        _: String,
        action: impl FnOnce() -> HostFuture<Result<T, ApiError>> + Send + 'static,
    ) -> HostFuture<Result<T, ApiError>> {
        action()
    }
}

fn lifecycle() -> &'static AuthFlows {
    static FLOWS: OnceLock<AuthFlows> = OnceLock::new();
    FLOWS.get_or_init(AuthFlows::default)
}

fn flow_view(flow: AuthFlow) -> ProviderConnectionFlow {
    match flow {
        AuthFlow::Pending { flow_id, expires_at, retry_after_seconds } => {
            ProviderConnectionFlow::Pending {
                flow_id: flow_id.0,
                expires_at_ms: expires_at.0.try_into().unwrap(),
                retry_after_seconds,
            }
        }
        AuthFlow::Cancelled { .. } => ProviderConnectionFlow::Cancelled,
        other => panic!("unexpected fixture flow: {other:?}"),
    }
}

fn flow_error(error: AuthErrorCode) -> ApiError {
    match error {
        AuthErrorCode::Conflict => ApiError::conflict("authorization is no longer pending"),
        _ => ApiError::not_found("authorization not found"),
    }
}

impl ConnectionHost for TestHost {
    fn connection_request(
        context: ConnectionContext,
        action: ConnectionAction,
    ) -> HostFuture<Result<ConnectionReply, ApiError>> {
        Box::pin(async move {
            let database = context.database.unwrap();
            let root = database.sqlite_path().unwrap().parent().unwrap().to_owned();
            let store = ConnectionStore::new(database, &root)?;
            let owner = ConnectionOwner {
                tenant: &context.tenant,
                host: HOST,
                directory: &context.directory,
            };
            let principal = context.tenant.user_id().as_ref();
            let scope = AuthAccountScope {
                tenant: &context.tenant,
                host: HOST,
                principal,
                service: AuthService::CodexOauth,
            };
            match action {
                ConnectionAction::Methods => Ok(ConnectionReply::Methods(vec![
                    ProviderConnectionMethod {
                        provider_id: "openai".into(),
                        method_id: API_KEY_METHOD_ID.into(),
                        label: "API key".into(),
                        kind: ProviderConnectionKind::ApiKey,
                        trusted_login_hosts: vec![],
                        required_fields: vec![],
                        capabilities: vec![],
                    },
                    ProviderConnectionMethod {
                        provider_id: "openai".into(),
                        method_id: "fixture-account".into(),
                        label: "Fixture account".into(),
                        kind: ProviderConnectionKind::Account,
                        trusted_login_hosts: vec![],
                        required_fields: vec![],
                        capabilities: vec![],
                    },
                ])),
                ConnectionAction::List => store.list(&owner).map(ConnectionReply::List),
                ConnectionAction::Connect { request, select } => {
                    let result = match request.method_id.as_str() {
                        API_KEY_METHOD_ID => {
                            let key = request.input["key"]
                                .as_str()
                                .ok_or_else(|| ApiError::bad_request("invalid API key"))?;
                            let connection = store.save_api_key(
                                &owner,
                                &request.provider_id,
                                API_KEY_METHOD_ID,
                                key,
                                select,
                            )?;
                            ProviderConnectResult::Connected { connection }
                        }
                        "fixture-account"
                            if request.input["account_id"] == ACCOUNT && principal == "alice" =>
                        {
                            let connection = store.save_managed(
                                &owner,
                                &request.provider_id,
                                "fixture-account",
                                principal.into(),
                                ACCOUNT.into(),
                            )?;
                            ProviderConnectResult::Connected { connection }
                        }
                        "fixture-browser" => {
                            let flow = lifecycle()
                                .start(
                                    scope,
                                    AuthStartRequest {
                                        method: AuthLoginMethod::Browser,
                                        github_domain: None,
                                        region: None,
                                        target_account_id: None,
                                    },
                                    AuthFlowTiming {
                                        expires_at: TimestampMs(10_000),
                                        deadline: Instant::now() + Duration::from_secs(60),
                                        retry_after_seconds: 1,
                                    },
                                )
                                .map_err(flow_error)?;
                            ProviderConnectResult::Pending {
                                flow: flow_view(flow),
                                challenge: None,
                            }
                        }
                        "fixture-completion" => {
                            let id = AuthFlowId(request.input["flow_id"].as_str().unwrap().into());
                            let account = AuthAccount {
                                account_id: ACCOUNT.into(),
                                service: scope.service,
                                label: "Fixture".into(),
                                credential_state: AuthCredentialState::Ready,
                                is_default: false,
                                authenticated_at: None,
                                login_expires_at: None,
                                github_domain: None,
                                region: None,
                            };
                            lifecycle()
                                .complete(scope, &id, Instant::now, Ok(account), |_, _, _| {
                                    panic!("cancelled authorization attempted a credential commit")
                                })
                                .map_err(flow_error)?;
                            unreachable!()
                        }
                        _ => {
                            return Err(ApiError::not_found(
                                "connection method or account unavailable",
                            ));
                        }
                    };
                    Ok(ConnectionReply::Connect(result))
                }
                ConnectionAction::Select(id) => {
                    store.select(&owner, &id).map(ConnectionReply::Selected)
                }
                ConnectionAction::Disconnect(id) => {
                    store.disconnect(&owner, &id).map(ConnectionReply::Removed)
                }
                ConnectionAction::FlowStatus { method_id, flow_id }
                    if method_id == "fixture-browser" =>
                {
                    let flow = lifecycle()
                        .snapshot(scope, &AuthFlowId(flow_id), Instant::now)
                        .map_err(flow_error)?;
                    Ok(ConnectionReply::Flow(flow_view(flow)))
                }
                ConnectionAction::CancelFlow { method_id, flow_id }
                    if method_id == "fixture-browser" =>
                {
                    lifecycle()
                        .cancel(scope, &AuthFlowId(flow_id), Instant::now)
                        .map_err(flow_error)?;
                    Ok(ConnectionReply::Flow(ProviderConnectionFlow::Cancelled))
                }
                _ => Err(ApiError::not_implemented("connection method unsupported")),
            }
        })
    }
}

#[tokio::test]
async fn model_connections_management_discovers_current_methods() {
    let (app, _root) = app();
    let (status, summaries) = alice(&app, "GET", "/v1/provider/connections", Value::Null).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(summaries, json!([]));

    let (status, methods) =
        alice(&app, "GET", "/v1/provider/connection-methods", Value::Null).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(methods[0]["method_id"], API_KEY_METHOD_ID);
    assert_eq!(methods[1]["method_id"], "fixture-account");
}

#[tokio::test]
async fn local_legacy_catalog_requires_default_direct_gateway_scope() {
    let root = tempfile::tempdir().unwrap();
    let database = GlobalDatabase::new(root.path().join("settings.db")).unwrap();
    for (local, peer, host, forwarded, tenant, expected) in [
        (true, "127.0.0.1:10000", "localhost:3000", false, TenantScope::default(), true),
        (false, "127.0.0.1:10000", "localhost:3000", false, TenantScope::default(), false),
        (true, "192.0.2.1:10000", "localhost:3000", false, TenantScope::default(), false),
        (true, "127.0.0.1:10000", "remote.example", false, TenantScope::default(), false),
        (true, "127.0.0.1:10000", "localhost:3000", true, TenantScope::default(), false),
        (true, "127.0.0.1:10000", "localhost:3000", false,
            TenantScope::default().with_user_id(UserId::new("foreign-user").unwrap()), false),
        (true, "127.0.0.1:10000", "localhost:3000", false,
            TenantScope::new("fixture", "foreign-company").unwrap(), false),
    ] {
        let app = router::<(), TestHost>()
            .layer(Extension(tenant))
            .layer(Extension(database.clone()))
            .layer(Extension(ConnectInfo(peer.parse::<SocketAddr>().unwrap())));
        let app = if local { app.layer(Extension(LocalProviderCatalog)) } else { app };
        let mut request = Request::builder().uri("/provider").header(header::HOST, host);
        if forwarded {
            request = request.header(header::FORWARDED, "for=192.0.2.1");
        }
        let response = app.oneshot(request.body(Body::empty()).unwrap()).await.unwrap();
        assert_eq!(response.status(), StatusCode::OK);
        let body = to_bytes(response.into_body(), 256 * 1024).await.unwrap();
        assert!(!String::from_utf8_lossy(&body).contains(SECRET));
        let catalog: Value = serde_json::from_slice(&body).unwrap();
        assert_eq!(catalog["connected"], if expected { json!(["openai"]) } else { json!([]) });
    }
}

#[tokio::test]
async fn model_connections_management_selection_is_scoped_and_methods_coexist() {
    let (app, root) = app();
    let path = "/v1/provider/connections";
    let (_, catalog) = alice(&app, "GET", "/v1/provider", Value::Null).await;
    assert_eq!(catalog["connected"], json!([]));
    assert_eq!(catalog["all"][0]["key"], Value::Null);
    assert_eq!(catalog["all"][0]["models"]["fixture"]["api"]["url"], "https://example.invalid/v1");
    let (status, _) = alice(&app, "POST", path, json!({
        "provider_id":"openai", "method_id":API_KEY_METHOD_ID, "input":{"key":SECRET}, "principal":"bob"
    })).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    let (status, key) = alice(
        &app,
        "POST",
        path,
        json!({
            "provider_id":"openai", "method_id":API_KEY_METHOD_ID, "input":{"key":SECRET}
        }),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let key_id = key["connection"]["connection_id"].as_str().unwrap();
    let (status, account) = alice(
        &app,
        "POST",
        path,
        json!({
            "provider_id":"openai", "method_id":"fixture-account", "input":{"account_id":ACCOUNT}
        }),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let db = GlobalDatabase::new(root.path().join("settings.db")).unwrap();
    let store = ConnectionStore::new(db, root.path()).unwrap();
    let tenant = TenantScope::new("platform", "company-a")
        .unwrap()
        .with_user_id(UserId::new("alice").unwrap());
    let owner = ConnectionOwner { tenant: &tenant, host: HOST, directory: "/test" };
    let ConnectionCredential::ApiKey { encrypted, .. } =
        store.credential(&owner, "openai", key_id).unwrap()
    else {
        panic!("API key did not use encrypted storage");
    };
    assert!(encrypted.starts_with("enc2:"));
    assert!(!encrypted.contains(SECRET));
    assert_eq!(store.open_api_key(&encrypted).unwrap(), SECRET);
    let other_host = ConnectionOwner { host: "other-host", ..owner };
    assert_eq!(
        store.credential(&other_host, "openai", key_id).err().unwrap().status,
        StatusCode::NOT_FOUND
    );
    let account_id = account["connection"]["connection_id"].as_str().unwrap();
    assert_ne!(key_id, account_id);

    let select = format!("{path}/{account_id}/select");
    assert_eq!(
        send(&app, "POST", &select, "company-a", "a-bob", Value::Null).await.0,
        StatusCode::NOT_FOUND
    );
    assert_eq!(
        send(&app, "POST", &select, "company-b", "b-alice", Value::Null).await.0,
        StatusCode::NOT_FOUND
    );
    let (status, selected) = alice(&app, "POST", &select, Value::Null).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(selected["selected"], true);
    let (_, elsewhere) =
        alice(&app, "GET", &format!("{path}?directory=/elsewhere"), Value::Null).await;
    assert!(elsewhere.as_array().unwrap().iter().all(|summary| summary["selected"] == false));
    let (_, catalog) = alice(&app, "GET", "/v1/provider", Value::Null).await;
    assert_eq!(catalog["connected"], json!(["openai"]));
    let (_, separate) = send(&app, "GET", "/v1/provider", "company-a", "a-bob", Value::Null).await;
    assert_eq!(separate["connected"], json!([]));

    let (_, removed) = alice(&app, "DELETE", &format!("{path}/{account_id}"), Value::Null).await;
    assert_eq!(removed, true);
    let (_, remaining) = alice(&app, "GET", path, Value::Null).await;
    assert_eq!(remaining.as_array().unwrap().len(), 1);
    assert_eq!(remaining[0]["connection_id"], key_id);
    let (_, removed) = alice(&app, "DELETE", &format!("{path}/{key_id}"), Value::Null).await;
    assert_eq!(removed, true);
    assert_eq!(alice(&app, "GET", path, Value::Null).await.1, json!([]));
}

#[test]
fn api_key_selection_survives_reopen_with_directory_overrides() {
    let root = tempfile::tempdir().unwrap();
    let path = root.path().join("settings.db");
    let open = || ConnectionStore::new(GlobalDatabase::new(&path).unwrap(), root.path()).unwrap();
    let tenant = TenantScope::default();
    let first = ConnectionOwner { tenant: &tenant, host: HOST, directory: "/before-restart" };
    let restored = ConnectionOwner { directory: "/after-restart", ..first };
    let overridden = ConnectionOwner { directory: "/override", ..first };
    let store = open();
    let target =
        ApiKeyTarget { url: "https://api.example.test/v1".into(), adapter: "openai".into() };
    let key = store
        .save_api_key_for_target(&first, "deepseek", API_KEY_METHOD_ID, SECRET, Some(target), false)
        .unwrap();
    assert!(!store.list(&restored).unwrap()[0].selected);
    store.select(&first, &key.connection_id).unwrap();
    let original = store.catalog_connections(&first).unwrap().remove("deepseek").unwrap().unwrap();
    let alternate = store.save_environment(&overridden, "deepseek", "env", true).unwrap();
    drop(store);

    let store = open();
    assert!(store.connection(&restored, &key.connection_id).unwrap().0.selected);
    assert!(store.catalog_connections(&restored).unwrap()["deepseek"].as_ref() == Some(&original));
    assert!(store.connection(&overridden, &alternate.connection_id).unwrap().0.selected);
    store.with_current_selection(&restored, &original, |_| Ok(())).unwrap();
    let other_host = ConnectionOwner { host: "other-host", ..restored };
    assert!(store.catalog_connections(&other_host).unwrap().is_empty());

    store.disconnect(&overridden, &alternate.connection_id).unwrap();
    assert!(store.catalog_connections(&overridden).unwrap()["deepseek"].is_none());
    store.disconnect(&first, &key.connection_id).unwrap();
    drop(store);

    let store = open();
    assert!(store.catalog_connections(&restored).unwrap()["deepseek"].is_none());
    assert!(store.with_current_selection(&restored, &original, |_| Ok(())).is_err());
}

#[test]
fn api_key_defaults_restore_only_unambiguous_legacy_choices_with_bound_targets() {
    use app_settings_store::settings_store::GatewaySettingsStore;

    let root = tempfile::tempdir().unwrap();
    let database = GlobalDatabase::new(root.path().join("settings.db")).unwrap();
    let store = ConnectionStore::new(database.clone(), root.path()).unwrap();
    let settings = GatewaySettingsStore::new(database).unwrap();
    let tenant = TenantScope::default();
    let owner = ConnectionOwner { tenant: &tenant, host: HOST, directory: "/after-restart" };
    let key = serde_json::to_string(&(tenant.user_id().as_ref(), HOST)).unwrap();
    let bound_key = |provider: &str| {
        json!({
            "id": provider, "provider_id": provider, "method_id": API_KEY_METHOD_ID,
            "credential": {
                "kind": "api_key", "encrypted": "enc2:fixture",
                "target": {"url": "https://api.example.test/v1", "adapter": "openai"},
            },
        })
    };
    let mut unbound = bound_key("unbound");
    unbound["credential"]["target"] = Value::Null;
    let legacy = json!({
        "connections": [bound_key("deepseek"), bound_key("edge0"), bound_key("revoked"), unbound],
        "selections": {
            "/before-restart": {"deepseek": "deepseek", "revoked": "revoked", "unbound": "unbound"},
            "/previous": {"deepseek": "deepseek", "revoked": ""},
        },
    });
    settings.upsert(&tenant, "model_provider.connections", &key, &legacy.to_string()).unwrap();

    let connections = store.list_with_credentials(&owner).unwrap();
    assert!(
        connections
            .iter()
            .all(|(summary, _)| summary.selected == (summary.provider_id == "deepseek"))
    );
    let selections = store.catalog_connections(&owner).unwrap();
    assert_eq!(selections.len(), 1);
    assert_eq!(selections["deepseek"].as_ref().unwrap().summary.connection_id, "deepseek");
}

#[test]
fn chatgpt_selection_survives_reopen_and_respects_directory_overrides() {
    let root = tempfile::tempdir().unwrap();
    let path = root.path().join("settings.db");
    let open = || ConnectionStore::new(GlobalDatabase::new(&path).unwrap(), root.path()).unwrap();
    let tenant = TenantScope::default();
    let first = ConnectionOwner { tenant: &tenant, host: HOST, directory: "/first" };
    let next = ConnectionOwner { directory: "/next", ..first };
    let fresh = ConnectionOwner { directory: "/fresh", ..first };
    let restored = ConnectionOwner { directory: "/restored", ..first };
    let store = open();
    let chatgpt = store
        .save_managed(&first, "openai", CHATGPT_METHOD_ID, "fixture".into(), ACCOUNT.into())
        .unwrap();
    let target =
        ApiKeyTarget { url: "https://api.example.test/v1".into(), adapter: "openai".into() };
    let key = store
        .save_api_key_for_target(&next, "openai", API_KEY_METHOD_ID, SECRET, Some(target), true)
        .unwrap();
    let managed = store
        .save_managed_connection(
            &restored,
            "openai",
            MANAGED_ACCOUNT_METHOD_ID,
            "fixture".into(),
            "managed-fixture".into(),
            true,
        )
        .unwrap();
    assert!(managed.selected);
    assert!(store.select(&first, &chatgpt.connection_id).unwrap().selected);
    drop(store);

    let store = open();
    assert!(store.list(&fresh).unwrap()[0].selected);
    let selections = store.catalog_connections(&fresh).unwrap();
    let inherited = selections["openai"].as_ref().unwrap();
    assert_eq!(inherited.summary.connection_id, chatgpt.connection_id);
    assert!(inherited.summary.selected);
    // Desktop selection refreshes and pinning an inherited account keep active relays valid.
    store.select(&first, &chatgpt.connection_id).unwrap();
    store.select(&fresh, &chatgpt.connection_id).unwrap();
    assert!(store.catalog_connections(&fresh).unwrap()["openai"] == selections["openai"]);
    assert!(store.catalog_connections(&first).unwrap()["openai"] == selections["openai"]);
    assert!(store.catalog_connections(&restored).unwrap()["openai"] == selections["openai"]);
    assert!(store.connection(&restored, &chatgpt.connection_id).unwrap().0.selected);
    assert!(!store.connection(&restored, &managed.connection_id).unwrap().0.selected);
    let other_host = ConnectionOwner { host: "other-host", ..first };
    assert!(store.catalog_connections(&other_host).unwrap().is_empty());

    assert_eq!(
        store.catalog_connections(&next).unwrap()["openai"].as_ref().unwrap().summary.connection_id,
        key.connection_id,
    );
    assert!(store.disconnect(&next, &key.connection_id).unwrap());
    assert!(store.catalog_connections(&next).unwrap()["openai"].is_none());
    assert!(store.list(&fresh).unwrap()[0].selected);

    assert!(store.select(&restored, &managed.connection_id).unwrap().selected);
    drop(store);

    let store = open();
    let restored_catalog = store.catalog_connections(&restored).unwrap();
    assert_eq!(
        restored_catalog["openai"].as_ref().unwrap().summary.connection_id,
        managed.connection_id,
    );
    assert!(store.disconnect(&first, &chatgpt.connection_id).unwrap());
    assert!(store.catalog_connections(&fresh).unwrap()["openai"].is_none());
}

#[test]
fn chatgpt_selection_restores_only_an_unambiguous_legacy_choice() {
    use app_settings_store::settings_store::GatewaySettingsStore;

    let root = tempfile::tempdir().unwrap();
    let database = GlobalDatabase::new(root.path().join("settings.db")).unwrap();
    let store = ConnectionStore::new(database.clone(), root.path()).unwrap();
    let settings = GatewaySettingsStore::new(database).unwrap();
    let tenant = TenantScope::default();
    let owner = ConnectionOwner { tenant: &tenant, host: HOST, directory: "/after-restart" };
    let key = serde_json::to_string(&(tenant.user_id().as_ref(), HOST)).unwrap();
    let namespace = "model_provider.connections";
    let legacy = json!({
        "connections": [{
            "id": "chatgpt", "provider_id": "openai", "method_id": CHATGPT_METHOD_ID,
            "credential": {"kind": "managed", "principal": "fixture", "account_id": ACCOUNT},
        }],
        "selections": {
            "/before-restart": {"openai": "chatgpt"},
            "/previous": {"openai": "chatgpt"},
        },
    });
    settings.upsert(&tenant, namespace, &key, &legacy.to_string()).unwrap();
    assert!(store.list_with_credentials(&owner).unwrap()[0].0.selected);
    assert!(store.connection(&owner, "chatgpt").unwrap().0.selected);
    assert_eq!(
        store.catalog_connections(&owner).unwrap()["openai"]
            .as_ref()
            .unwrap()
            .summary
            .connection_id,
        "chatgpt",
    );

    let mut revoked = legacy;
    revoked["selections"]["/previous"]["openai"] = json!("");
    settings.upsert(&tenant, namespace, &key, &revoked.to_string()).unwrap();
    assert!(!store.list(&owner).unwrap()[0].selected);
    assert!(store.catalog_connections(&owner).unwrap().is_empty());
}

#[tokio::test]
async fn model_connections_management_cancelled_flow_cannot_publish() {
    let (app, _root) = app();
    let path = "/v1/provider/connections";
    let (status, pending) = alice(
        &app,
        "POST",
        path,
        json!({
            "provider_id":"openai", "method_id":"fixture-browser"
        }),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let flow_id = pending["flow"]["flow_id"].as_str().unwrap();
    let flow = format!("{path}/flows/fixture-browser/{flow_id}");
    assert_eq!(
        send(&app, "DELETE", &flow, "company-a", "a-bob", Value::Null).await.0,
        StatusCode::NOT_FOUND
    );
    assert_eq!(alice(&app, "DELETE", &flow, Value::Null).await.1, json!({"state":"cancelled"}));
    let (status, _) = alice(
        &app,
        "POST",
        path,
        json!({
            "provider_id":"openai", "method_id":"fixture-completion", "input":{"flow_id":flow_id}
        }),
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(alice(&app, "GET", &flow, Value::Null).await.1, json!({"state":"cancelled"}));
    assert_eq!(alice(&app, "GET", path, Value::Null).await.1, json!([]));
}

#[test]
fn model_connection_poe_oauth_storage_preserves_selection_and_expiry() {
    let root = tempfile::tempdir().unwrap();
    let db = GlobalDatabase::new(root.path().join("settings.db")).unwrap();
    let store = ConnectionStore::new(db, root.path()).unwrap();
    let tenant = TenantScope::default();
    let owner = ConnectionOwner { tenant: &tenant, host: HOST, directory: "/test" };
    let manual = store.save_api_key(&owner, "poe", API_KEY_METHOD_ID, SECRET, false).unwrap();
    let browser = store.save_poe_oauth(&owner, SECRET, None, true).unwrap();
    assert_ne!(manual.connection_id, browser.connection_id);
    assert_eq!(manual.billing_unit, None);
    assert_eq!(browser.billing_unit.as_deref(), Some("points"));
    assert_eq!(browser.account_provider.as_deref(), Some("poe"));
    assert_eq!(browser.inference_available, Some(true));

    let selected = store.catalog_connections(&owner).unwrap().remove("poe").unwrap().unwrap();
    let ConnectionCredential::PoeOAuth { encrypted, expires_at_ms } = &selected.credential else {
        panic!("expected a stored Poe account key");
    };
    assert_eq!(*expires_at_ms, None);
    assert!(encrypted.starts_with("enc2:"));
    assert_eq!(store.open_api_key(encrypted).unwrap(), SECRET);
    assert!(!serde_json::to_string(&browser).unwrap().contains(SECRET));

    let expired = store.save_poe_oauth(&owner, SECRET, Some(0), false).unwrap();
    assert_eq!(browser.connection_id, expired.connection_id);
    assert!(expired.selected);
    assert_eq!(expired.inference_available, Some(false));
    let new_selection = store.catalog_connections(&owner).unwrap().remove("poe").unwrap().unwrap();
    assert_ne!(selected.revision, new_selection.revision);
    assert_eq!(new_selection.summary, expired);

    let other_host = ConnectionOwner { host: "other-host", ..owner };
    assert!(store.list(&other_host).unwrap().is_empty());
    assert!(store.select(&owner, &manual.connection_id).unwrap().selected);
}

#[test]
fn model_connection_snowflake_pat_storage_keeps_accounts_and_browser_separate() {
    let root = tempfile::tempdir().unwrap();
    let database = GlobalDatabase::new(root.path().join("settings.db")).unwrap();
    let store = ConnectionStore::new(database, root.path()).unwrap();
    let tenant = TenantScope::default();
    let owner = ConnectionOwner { tenant: &tenant, host: HOST, directory: "/test" };
    let save = |account, key| {
        let target = ApiKeyTarget {
            url: format!("https://{account}.snowflakecomputing.com/api/v2/cortex/v1"),
            adapter: "openai-compatible".into(),
        };
        store.save_api_key_for_target(
            &owner, "snowflake-cortex", "snowflake-pat", key, Some(target), false,
        ).unwrap()
    };

    let browser = store.save_snowflake_oauth(&owner, "browser".into(), SECRET, true).unwrap();
    let alpha = save("org-alpha", SECRET);
    let beta = save("org-beta", SECRET);
    assert_eq!(alpha.account_scope.as_deref(), Some("org-alpha"));
    assert_eq!(beta.account_scope.as_deref(), Some("org-beta"));
    let rotated = save("org-alpha", "fixture-replacement");
    assert_eq!(rotated.connection_id, alpha.connection_id);
    assert_ne!(alpha.connection_id, beta.connection_id);
    assert!(!serde_json::to_string(&alpha).unwrap().contains(SECRET));

    let selected = store.catalog_connections(&owner).unwrap().remove("snowflake-cortex").unwrap();
    assert_eq!(selected.unwrap().summary, browser);
    assert_eq!(store.list_with_credentials(&owner).unwrap().len(), 3);
    assert!(store.disconnect(&owner, &alpha.connection_id).unwrap());
    let selected = store.select(&owner, &beta.connection_id).unwrap();
    assert_eq!(selected.account_scope.as_deref(), Some("org-beta"));
    assert_eq!(store.list_with_credentials(&owner).unwrap().len(), 2);
}

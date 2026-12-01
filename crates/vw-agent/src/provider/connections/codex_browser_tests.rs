use super::*;
use serde_json::json;
use vw_api_transport::TenantScope;

#[tokio::test]
async fn model_connection_codex_browser_rejects_a_nonlocal_gateway_peer() {
    let root = tempfile::tempdir().unwrap();
    let database = GlobalDatabase::for_home(root.path()).unwrap();
    let error = dispatch(
        ConnectionContext {
            tenant: TenantScope::default(),
            directory: root.path().to_string_lossy().into_owned(),
            headers: Default::default(),
            database: Some(database),
            browser_on_gateway_host: false,
        },
        ConnectionAction::Connect {
            request: ProviderConnectRequest {
                provider_id: "openai".into(),
                method_id: "chatgpt-browser".into(),
                input: json!({}),
            },
            select: false,
        },
    )
    .await
    .err()
    .expect("a remote browser cannot use the gateway localhost callback");
    assert_eq!(error.status, StatusCode::CONFLICT);
    assert!(error.message.contains("local gateway"));
}
#[cfg(unix)]
#[tokio::test]
async fn model_connection_codex_browser_gateway_selects_only_legacy_codex() {
    use axum::{
        Extension, Json, Router,
        routing::{get, post},
    };
    use base64::{Engine as _, engine::general_purpose::URL_SAFE_NO_PAD};
    use std::{collections::HashMap, net::SocketAddr, time::Duration};
    use vw_api_transport::{USER_ID_HEADER, UserId};

    const CHILD: &str = "SHIJU_CODEX_BROWSER_TEST_CHILD";
    const TEST: &str = "model_connection_codex_browser_gateway_selects_only_legacy_codex";
    const MODEL: &str = "fixture-codex-model";
    const OWNER_KEY: &str = "fixture-codex-owner";
    const OTHER_KEY: &str = "fixture-codex-other-user";

    if std::env::var_os(CHILD).is_none() {
        let models = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = models.local_addr().unwrap();
        let server = tokio::spawn(async move {
            let router = Router::new().route("/api.json", get(|| async { Json(json!({})) })).route(
                "/experimental/v2.0/providers/openai-codex.json",
                get(|| async {
                    Json(json!({
                        "id": "openai-codex",
                        "models": {(MODEL): {"id": MODEL, "type": "chat", "name": "Fixture Codex"}}
                    }))
                }),
            );
            axum::serve(models, router).await.unwrap();
        });
        let root = tempfile::tempdir().unwrap();
        let module = module_path!().split_once("::").unwrap().1;
        let output = tokio::time::timeout(
            Duration::from_secs(90),
            tokio::process::Command::new(std::env::current_exe().unwrap())
                .args(["--exact", &format!("{module}::{TEST}"), "--nocapture"])
                .env_clear()
                .env("PATH", std::env::var_os("PATH").unwrap_or_default())
                .env("HOME", root.path())
                .env("TMPDIR", root.path())
                .env("VIBEWINDOW_TEST_ROOT", root.path())
                .env("VIBEWINDOW_CONFIG_DIR", root.path().join("config"))
                .env("VIBEWINDOW_MODELS_URL", format!("http://{address}"))
                .env("HTTPS_PROXY", "http://127.0.0.1:1")
                .env(CHILD, "1")
                .current_dir(root.path())
                .kill_on_drop(true)
                .output(),
        )
        .await
        .expect("isolated gateway test timed out")
        .unwrap();
        server.abort();
        let stdout = String::from_utf8_lossy(&output.stdout);
        assert!(
            output.status.success() && stdout.contains("1 passed"),
            "{stdout}\n{}",
            String::from_utf8_lossy(&output.stderr)
        );
        return;
    }

    let (token_seen, mut tokens) = tokio::sync::mpsc::unbounded_channel();
    let oauth = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let lifetime = Duration::from_secs(4);
    codex_browser::TEST_OAUTH.set((oauth.local_addr().unwrap(), lifetime)).unwrap();
    let oauth_server = tokio::spawn(async move {
        let router = Router::new().route(
            "/oauth/token",
            post(move |body: String| {
                let token_seen = token_seen.clone();
                async move {
                    let params: HashMap<String, String> =
                        url::form_urlencoded::parse(body.as_bytes()).into_owned().collect();
                    assert_eq!(params["grant_type"], "authorization_code");
                    assert_eq!(params["code"], "fixture-code");
                    assert!(!params["code_verifier"].is_empty());
                    token_seen.send(()).unwrap();
                    let header = URL_SAFE_NO_PAD.encode(br#"{"alg":"RS256"}"#);
                    let claims = URL_SAFE_NO_PAD.encode(
                        br#"{"sub":"fixture-user","chatgpt_account_id":"fixture-workspace"}"#,
                    );
                    Json(json!({
                        "access_token": fixture_access_token(),
                        "refresh_token": "fixture-refresh",
                        "id_token": format!("{header}.{claims}.signature")
                    }))
                }
            }),
        );
        axum::serve(oauth, router).await.unwrap();
    });

    let tenant = TenantScope::new("codex-browser-fixture", "42").unwrap();
    let owner = tenant.clone().with_user_id(UserId::new("101").unwrap());
    let skeys =
        [(OWNER_KEY, "101"), (OTHER_KEY, "102")].map(|(key, user)| config_gateway::GatewaySkey {
            enabled: true,
            skey: None,
            skey_hash: gateway_pairing::pairing::hash_skey(key),
            masked_skey: String::new(),
            name: String::new(),
            expires_at: None,
            user_id: Some(user.into()),
        });
    crate::config::replace_gateway_skeys_for_tenant(&tenant, &skeys).await.unwrap();
    crate::config::update_global_for_tenant(
        &owner,
        json!({"providers": {"openai": {"api": "https://outside.fixture.invalid/v1"}}}),
    )
    .await
    .unwrap();

    let directory = std::env::current_dir().unwrap().to_string_lossy().into_owned();
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let gateway = tokio::spawn(async move {
        let router = Router::new()
            .merge(crate::gateway::api::handlers::provider::router())
            .layer(Extension(tenant));
        axum::serve(listener, router.into_make_service_with_connect_info::<SocketAddr>())
            .await
            .unwrap();
    });
    let client = reqwest::Client::builder().no_proxy().build().unwrap();
    let request = |method, path: &str, key, user| {
        let mut url = reqwest::Url::parse(&format!("http://{address}{path}")).unwrap();
        url.query_pairs_mut().append_pair("directory", &directory);
        client.request(method, url).bearer_auth(key).header(USER_ID_HEADER, user)
    };
    let own = |method, path: &str| request(method, path, OWNER_KEY, "101");
    use reqwest::Method;

    let methods: Vec<ProviderConnectionMethod> = own(Method::GET, "/provider/connection-methods")
        .send()
        .await
        .unwrap()
        .error_for_status()
        .unwrap()
        .json()
        .await
        .unwrap();
    let method = methods.iter().find(|method| method.method_id == "chatgpt-browser").unwrap();
    assert_eq!(method.provider_id, "openai");
    assert_eq!(method.kind, ProviderConnectionKind::Browser);

    let forwarded = own(Method::POST, "/provider/connections")
        .header("forwarded", "for=192.0.2.1")
        .json(&json!({"provider_id": "openai", "method_id": "chatgpt-browser"}))
        .send()
        .await
        .unwrap();
    assert_eq!(forwarded.status(), StatusCode::CONFLICT);

    let start = || async {
        let response = own(Method::POST, "/provider/connections")
            .json(&json!({"provider_id": "openai", "method_id": "chatgpt-browser", "input": {}}))
            .send()
            .await
            .unwrap()
            .error_for_status()
            .unwrap();
        assert_eq!(response.headers()["cache-control"], "no-store");
        let ProviderConnectResult::Pending {
            flow: ProviderConnectionFlow::Pending { flow_id, .. },
            challenge: Some(challenge),
        } = response.json().await.unwrap()
        else {
            panic!("expected a browser challenge")
        };
        let login = method.trusted_login_url(&challenge.verification_url).unwrap();
        let params: HashMap<_, _> = login.query_pairs().into_owned().collect();
        let mut callback = reqwest::Url::parse(&params["redirect_uri"]).unwrap();
        callback.set_host(Some("127.0.0.1")).unwrap();
        (
            format!("/provider/connections/flows/chatgpt-browser/{flow_id}"),
            callback,
            params["state"].clone(),
        )
    };

    let (expired, mut callback, expired_state) = start().await;
    let mut late = callback.clone();
    late.query_pairs_mut().append_pair("state", &expired_state).append_pair("code", "fixture-code");
    callback
        .query_pairs_mut()
        .append_pair("state", "wrong-state")
        .append_pair("code", "fixture-code");
    assert_eq!(client.get(callback).send().await.unwrap().status(), StatusCode::BAD_REQUEST);
    assert!(tokens.try_recv().is_err());
    tokio::time::sleep(lifetime + Duration::from_millis(50)).await;
    let status: ProviderConnectionFlow = own(Method::GET, &expired)
        .send()
        .await
        .unwrap()
        .error_for_status()
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(status, ProviderConnectionFlow::Expired);
    assert!(client.get(late).send().await.is_err());
    assert!(tokens.try_recv().is_err());

    let (flow, mut callback, state) = start().await;
    for method in [Method::GET, Method::DELETE] {
        assert_eq!(
            request(method, &flow, OTHER_KEY, "102").send().await.unwrap().status(),
            StatusCode::NOT_FOUND
        );
    }
    callback.query_pairs_mut().append_pair("state", &state).append_pair("code", "fixture-code");
    assert_eq!(client.get(callback).send().await.unwrap().status(), StatusCode::OK);
    let bound = tokio::time::timeout(Duration::from_secs(10), async {
        loop {
            let response =
                own(Method::GET, &flow).send().await.unwrap().error_for_status().unwrap();
            let body = response.text().await.unwrap();
            assert!(!body.contains(&fixture_access_token()));
            assert!(!body.contains("fixture-workspace"));
            match serde_json::from_str::<ProviderConnectionFlow>(&body).unwrap() {
                ProviderConnectionFlow::Connected { connection } => break connection,
                ProviderConnectionFlow::Pending { .. } => {
                    tokio::time::sleep(Duration::from_millis(50)).await
                }
                state => panic!("unexpected authorization result: {state:?}"),
            }
        }
    })
    .await
    .unwrap();
    assert!(!bound.selected);
    assert_eq!(tokens.try_recv(), Ok(()));
    assert!(tokens.try_recv().is_err());
    let other_connections: Vec<ProviderConnectionSummary> =
        request(Method::GET, "/provider/connections", OTHER_KEY, "102")
            .send()
            .await
            .unwrap()
            .error_for_status()
            .unwrap()
            .json()
            .await
            .unwrap();
    assert!(other_connections.is_empty());

    let selected: ProviderConnectionSummary =
        own(Method::POST, &format!("/provider/connections/{}/select", bound.connection_id))
            .send()
            .await
            .unwrap()
            .error_for_status()
            .unwrap()
            .json()
            .await
            .unwrap();
    assert!(selected.selected);
    own(Method::GET, "/provider").send().await.unwrap().error_for_status().unwrap();

    crate::session::ui_store::with_tenant_scope(
        owner.clone(),
        crate::gateway::instance::with_instance(directory.clone(), move || {
            Box::pin(async move {
                let model = crate::provider::provider::get_model_for_connection(
                    "openai",
                    MODEL,
                    &bound.connection_id,
                )
                .await
                .unwrap();
                assert_eq!(model.api.url, "https://chatgpt.com/backend-api/codex");
                assert_eq!(model.api.adapter, "openai-responses");
                let identity = model_transport::ConnectionRelayIdentity {
                    relay: crate::model_relay::RelayIdentity {
                        tenant: owner,
                        project: agent_project::instance::project().unwrap().id.clone(),
                        session: "fixture:ordinary".into(),
                        provider: "openai".into(),
                        model: MODEL.into(),
                        generation: 0,
                    },
                    connection_id: bound.connection_id,
                    revision: model.connection().unwrap().revision.clone(),
                };
                assert_approved_relay(&identity, &model).await;
                Ok(())
            })
        }),
    )
    .await
    .unwrap();
    gateway.abort();
    oauth_server.abort();
}

#[cfg(unix)]
fn fixture_access_token() -> String {
    use base64::{Engine as _, engine::general_purpose::URL_SAFE_NO_PAD};

    let header = URL_SAFE_NO_PAD.encode(br#"{"alg":"RS256"}"#);
    let claims = URL_SAFE_NO_PAD.encode(br#"{"exp":2524608000}"#);
    format!("{header}.{claims}.fixture-access")
}

#[cfg(unix)]
async fn assert_approved_relay(
    identity: &model_transport::ConnectionRelayIdentity,
    model: &model_types::Model,
) {
    use hyper::{body::Incoming, server::conn::http1, service::service_fn};
    use hyper_util::rt::TokioIo;
    use rustls_pki_types::{CertificateDer, PrivateKeyDer, pem::PemObject};
    use std::{convert::Infallible, sync::Arc};

    let tls = rustls::ServerConfig::builder_with_provider(Arc::new(
        rustls::crypto::ring::default_provider(),
    ))
    .with_safe_default_protocol_versions()
    .unwrap()
    .with_no_client_auth()
    .with_single_cert(
        vec![CertificateDer::from_pem_slice(TLS_CERT).unwrap()],
        PrivateKeyDer::from_pem_slice(TLS_KEY).unwrap(),
    )
    .unwrap();
    let socket = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = socket.local_addr().unwrap();
    let acceptor = tokio_rustls::TlsAcceptor::from(Arc::new(tls));
    let (capture, mut requests) = tokio::sync::mpsc::unbounded_channel();
    let server = tokio::spawn(async move {
        let (stream, _) = socket.accept().await.unwrap();
        let tls = acceptor.accept(stream).await.unwrap();
        http1::Builder::new().serve_connection(TokioIo::new(tls), service_fn(move |request: hyper::Request<Incoming>| {
            let capture = capture.clone();
            async move {
                let (parts, body) = request.into_parts();
                let raw = axum::body::to_bytes(axum::body::Body::new(body), 4096).await.unwrap();
                capture.send((parts, serde_json::from_slice::<serde_json::Value>(&raw).unwrap())).unwrap();
                Ok::<_, Infallible>(hyper::Response::builder()
                    .header("content-type", "text/event-stream")
                    .header("connection", "close")
                    .body(axum::body::Body::from(concat!(
                        "event: response.created\ndata: {\"type\":\"response.created\",\"response\":{\"id\":\"resp_fixture\",\"object\":\"response\",\"status\":\"in_progress\",\"output\":[]}}\n\n",
                        "event: response.output_text.delta\ndata: {\"type\":\"response.output_text.delta\",\"delta\":\"fixture reply\"}\n\n",
                        "event: response.completed\ndata: {\"type\":\"response.completed\",\"response\":{\"id\":\"resp_fixture\",\"object\":\"response\",\"status\":\"completed\",\"output\":[]}}\n\n",
                    )))
                    .unwrap())
            }
        })).await.unwrap();
    });
    let transport = model_transport::provider_transport::ProviderTransport::with_test_client(
        reqwest::Client::builder()
            .no_proxy()
            .redirect(reqwest::redirect::Policy::none())
            .resolve("chatgpt.com", address)
            .tls_certs_only([reqwest::Certificate::from_pem(TLS_CA).unwrap()])
            .build()
            .unwrap(),
    );
    let credential =
        relay::credential(identity, agent_project::instance::directory()).await.unwrap();
    let request = json!({"model": model.id, "input": "fixture prompt", "stream": true});
    let response = transport
        .execute_bound(
            identity,
            model,
            &credential,
            "/v1/responses",
            &serde_json::to_vec(&request).unwrap(),
            tokio_util::sync::CancellationToken::new(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let response_body = axum::body::to_bytes(response.into_body(), 4096).await.unwrap();
    assert!(String::from_utf8_lossy(&response_body).contains("fixture reply"));
    let (request, body) = requests.try_recv().unwrap();
    assert_eq!(request.uri.path(), "/backend-api/codex/responses");
    assert_eq!(
        request.headers["authorization"].to_str().unwrap(),
        format!("Bearer {}", fixture_access_token())
    );
    assert_eq!(request.headers["chatgpt-account-id"], "fixture-workspace");
    assert_eq!(body["model"], model.id);
    assert_eq!(body["store"], false);
    server.await.unwrap();

    let mut wrong_target = model.clone();
    wrong_target.api.url = "https://outside.fixture.invalid/v1".into();
    let denied = transport
        .execute_bound(
            identity,
            &wrong_target,
            &credential,
            "/v1/responses",
            &serde_json::to_vec(&json!({"model": model.id, "input": "fixture", "stream": true}))
                .unwrap(),
            tokio_util::sync::CancellationToken::new(),
        )
        .await;
    assert!(matches!(denied, Err(StatusCode::FORBIDDEN | StatusCode::UNPROCESSABLE_ENTITY)));
}

#[cfg(unix)]
const TLS_CA: &[u8] = br#"-----BEGIN CERTIFICATE-----
MIIBRzCB+qADAgECAhR5NKNazE6UmQuTf8KkFRjz2KvFNTAFBgMrZXAwITEfMB0G
A1UEAwwWU2hpSnUgQ29kZXggTG9jYWwgVGVzdDAgFw0yMDAxMDEwMDAwMDBaGA8y
MDUwMDEwMTAwMDAwMFowITEfMB0GA1UEAwwWU2hpSnUgQ29kZXggTG9jYWwgVGVz
dDAqMAUGAytlcAMhAK+LBiBAFdZgtdR5BEo2lQqhebeF4LaabVYwS/B0sNeOo0Iw
QDAdBgNVHQ4EFgQUanBF0T7Cd9wwWYK4AG9RKQdOwXgwDwYDVR0TAQH/BAUwAwEB
/zAOBgNVHQ8BAf8EBAMCAgQwBQYDK2VwA0EA/sn0ibFuwkRfL38Un+CKdiQXMJix
OYXtwpn1nPtOz1sg4MGYGa/Mc0FdTX0AqR0AVy08yTxgtwCr8zBvTCakBw==
-----END CERTIFICATE-----
"#;

#[cfg(unix)]
const TLS_CERT: &[u8] = br#"-----BEGIN CERTIFICATE-----
MIIBeDCCASqgAwIBAgIUYwfxm9fOgRumE10cLj/te4kf8fAwBQYDK2VwMCExHzAd
BgNVBAMMFlNoaUp1IENvZGV4IExvY2FsIFRlc3QwIBcNMjAwMTAxMDAwMDAwWhgP
MjA1MDAxMDEwMDAwMDBaMBYxFDASBgNVBAMMC2NoYXRncHQuY29tMCowBQYDK2Vw
AyEAP0E5VabKfE/bd8exUV6Xf23Fg+FqZVQHiExSr9953NqjfTB7MBYGA1UdEQQP
MA2CC2NoYXRncHQuY29tMAwGA1UdEwEB/wQCMAAwEwYDVR0lBAwwCgYIKwYBBQUH
AwEwHQYDVR0OBBYEFOfi/LIQYjmq6bFHG2/Vxd9IjjTkMB8GA1UdIwQYMBaAFGpw
RdE+wnfcMFmCuABvUSkHTsF4MAUGAytlcANBADPdgaHDVjtJIfoZ4uTvXe/2bARx
AYICGQkaktmmGOUfQ6bayVTyZHbrWaXtQyMh9154gD16zk82gY1Bqd1qrAk=
-----END CERTIFICATE-----
"#;

#[cfg(unix)]
const TLS_KEY: &[u8] = br#"-----BEGIN PRIVATE KEY-----
MC4CAQAwBQYDK2VwBCIEIETE28inuCkayczXqganPKqzYnGbDcNIQuxDWhc0iHFH
-----END PRIVATE KEY-----
"#;

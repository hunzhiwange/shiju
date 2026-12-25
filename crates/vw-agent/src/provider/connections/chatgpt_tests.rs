use super::*;

#[cfg(test)]
#[test]
fn model_connection_chatgpt_registers_an_independent_browser_flow() {
    let method = Method::resolve("chatgpt-token-sharing").expect("ChatGPT sign-in is registered");
    assert_eq!(method.kind, ProviderConnectionKind::Browser);
    assert!(method.flow.is_some());
    assert_eq!(method.trusted_login_hosts, &["auth.openai.com"]);
}

#[cfg(any(unix, all(windows, test)))]
pub(super) mod local {
    use super::*;
    #[cfg(all(test, unix))]
    use axum::body::to_bytes;
    use axum::{
        Json, Router,
        extract::State,
        http::HeaderMap,
        response::IntoResponse,
        routing::{get, post},
    };
    use base64::{Engine as _, engine::general_purpose::URL_SAFE_NO_PAD};
    #[cfg(all(test, unix))]
    use model_transport::{
        ConnectionRelayIdentity, RelayIdentity,
        provider_transport::{ProviderTransport, with_loopback_chatgpt},
    };
    use ring::{
        rand::SystemRandom,
        signature::{RSA_PKCS1_SHA256, RsaKeyPair},
    };
    use serde_json::{Value, json};
    use sha2::{Digest, Sha256};
    use std::{
        collections::HashMap,
        sync::{Arc, Mutex},
    };
    #[cfg(all(test, unix))]
    use tokio_util::sync::CancellationToken;
    use vw_api_transport::TenantScope;

    const ID: &str = "oaiapp_shiju_fixture";
    const SECOND_ID: &str = "oaiapp_shiju_second_fixture";
    const MODEL: &str = "fixture-plan-model";
    const PLAN: &str = "openid offline_access resource.invoke chatgpt.tokens.use.direct";

    struct Upstream {
        issuer: String,
        callback: Mutex<HashMap<String, String>>,
        calls: Mutex<Vec<String>>,
        key: RsaKeyPair,
        ordinary: bool,
        model: String,
    }

    async fn token(State(upstream): State<Arc<Upstream>>, body: String) -> Json<Value> {
        let form: HashMap<_, _> = url::form_urlencoded::parse(body.as_bytes()).collect();
        let client_id =
            if form.get("code").is_some_and(|code| code == "second-plan") { SECOND_ID } else { ID };
        assert_eq!(form["client_id"], client_id);
        assert_eq!(form["resource"], chatgpt::API_BASE);
        let grant = form["grant_type"].as_ref();
        if grant == "refresh_token" {
            assert_eq!(form["refresh_token"], "fixture-refresh");
            assert!(!form.contains_key("scope"));
            upstream.calls.lock().unwrap().push("refresh".into());
            let mut response = json!({"access_token":"fixture-rotated",
                "scope": PLAN, "token_type":"Bearer","expires_in":3600});
            if !upstream.ordinary {
                response["refresh_token"] = json!("fixture-new-refresh");
            }
            return Json(response);
        }
        assert_eq!(grant, "authorization_code");
        let callback = upstream.callback.lock().unwrap();
        assert_eq!(form["redirect_uri"], callback["redirect_uri"]);
        assert_eq!(
            URL_SAFE_NO_PAD.encode(Sha256::digest(form["code_verifier"].as_bytes())),
            callback["code_challenge"]
        );
        let code = form["code"].as_ref();
        let now = chrono::Utc::now().timestamp();
        let issuer =
            if code == "wrong-issuer" { "https://invalid.example" } else { &upstream.issuer };
        let nonce = if code == "wrong-nonce" { "incorrect" } else { &callback["nonce"] };
        let audience = if code == "wrong-audience" { "oaiapp_other" } else { client_id };
        let subject =
            if code == "second-plan" { "fixture-second-account" } else { "fixture-account" };
        let claims = URL_SAFE_NO_PAD.encode(
            json!({"sub":subject,"aud":audience,
            "nonce":nonce,"iss":issuer,"iat":now,"exp":now+1800})
            .to_string(),
        );
        let header = URL_SAFE_NO_PAD.encode(br#"{"alg":"RS256","kid":"fixture"}"#);
        let message = format!("{header}.{claims}");
        let mut signature = vec![0; upstream.key.public().modulus_len()];
        upstream
            .key
            .sign(&RSA_PKCS1_SHA256, &SystemRandom::new(), message.as_bytes(), &mut signature)
            .unwrap();
        if code == "wrong-signature" {
            signature[0] ^= 1;
        }
        Json(json!({
            "id_token": format!("{message}.{}", URL_SAFE_NO_PAD.encode(signature)),
            "refresh_token": if code == "second-plan" { "fixture-second-refresh" } else { "fixture-refresh" },
            "access_token": if code == "second-plan" { "fixture-second-access" } else { "fixture-access" },
            "token_type":"Bearer", "expires_in": if code == "plan" { 1 } else { 3600 },
            "scope": if code == "identity-only" { "openid profile" } else { PLAN },
        }))
    }

    async fn revoke(State(upstream): State<Arc<Upstream>>, body: String) -> StatusCode {
        let form: HashMap<_, _> = url::form_urlencoded::parse(body.as_bytes()).collect();
        assert_eq!(form["client_id"], ID);
        let expected = if upstream.ordinary { "fixture-refresh" } else { "fixture-new-refresh" };
        assert_eq!(form["token"], expected);
        assert_eq!(form["token_type_hint"], "refresh_token");
        upstream.calls.lock().unwrap().push("revoke".into());
        StatusCode::OK
    }

    async fn responses(
        State(upstream): State<Arc<Upstream>>,
        headers: HeaderMap,
        Json(body): Json<Value>,
    ) -> axum::response::Response {
        assert_eq!(headers["authorization"], "Bearer fixture-rotated");
        assert!(!headers.contains_key("api-key"));
        assert_eq!(body["model"], MODEL);
        assert_eq!(body["stream"], true);
        assert_eq!(body["store"], false);
        if upstream.ordinary {
            return ordinary_response(&upstream, &body);
        }
        assert_eq!(body["input"][0]["role"], "user");
        assert_eq!(body["input"][0]["content"], "hello");
        let mut calls = upstream.calls.lock().unwrap();
        let quota_exhausted = calls.iter().any(|call| call == "responses");
        calls.push("responses".into());
        if quota_exhausted {
            return StatusCode::TOO_MANY_REQUESTS.into_response();
        }
        ([("content-type", "text/event-stream")], concat!(
            "event: response.created\ndata: {\"type\":\"response.created\",\"response\":{\"id\":\"resp_fixture\",\"object\":\"response\",\"status\":\"in_progress\",\"model\":\"fixture-plan-model\"}}\n\n",
            "event: response.completed\ndata: {\"type\":\"response.completed\",\"response\":{\"id\":\"resp_fixture\",\"object\":\"response\",\"status\":\"completed\",\"model\":\"fixture-plan-model\",\"output\":[]}}\n\n"
        )).into_response()
    }

    fn ordinary_response(upstream: &Upstream, body: &Value) -> axum::response::Response {
        let input = body["input"].as_array().unwrap();
        let mut calls = upstream.calls.lock().unwrap();
        if input.iter().any(|item| item.to_string().contains("fixture quota")) {
            calls.push("quota".into());
            return StatusCode::TOO_MANY_REQUESTS.into_response();
        }
        let returned = input.iter().any(|item| {
            item["type"] == "function_call_output"
                && item["call_id"] == "call_fixture"
                && item["output"].to_string().contains("fixture value")
        });
        let title_request =
            input.iter().any(|item| item.to_string().contains("Generate a concise title"));
        let text = if title_request {
            assert!(body["tools"].is_null() || body["tools"].as_array().is_some_and(Vec::is_empty));
            Some("Fixture subscription title")
        } else if returned {
            calls.push("tool output".into());
            Some("fixture complete")
        } else {
            None
        };
        let item = if let Some(text) = text {
            json!({"type":"message","id":"msg_fixture","role":"assistant","status":"completed",
                "content":[{"type":"output_text","text":text,"annotations":[],"logprobs":[]}]})
        } else {
            calls.push("tool call".into());
            assert!(body["tools"].as_array().unwrap().iter().any(|group| {
                group["type"] == "namespace"
                    && group["name"] == "shiju"
                    && group["tools"].as_array().is_some_and(|tools| {
                        tools
                            .iter()
                            .any(|tool| tool["name"] == "lookup" && tool["type"] == "function")
                    })
            }));
            json!({"type":"function_call","id":"fc_fixture","call_id":"call_fixture",
                "status":"completed","namespace":"shiju","name":"lookup","arguments":"{}"})
        };
        let mut events = vec![
            json!({"type":"response.created","response":{"id":"resp_fixture","object":"response",
                "status":"in_progress","model":MODEL,"output":[]}}),
            json!({"type":"response.in_progress","response":{"id":"resp_fixture","object":"response",
                "status":"in_progress","model":MODEL,"output":[]}}),
            json!({"type":"response.output_item.added","output_index":0,"item":item}),
        ];
        if let Some(text) = text {
            events.extend([
                json!({"type":"response.content_part.added","item_id":item["id"],
                    "output_index":0,"content_index":0,"part":{"type":"output_text","text":""}}),
                json!({"type":"response.output_text.delta","item_id":item["id"],
                    "output_index":0,"content_index":0,"delta":text}),
                json!({"type":"response.content_part.done","item_id":item["id"],
                    "output_index":0,"content_index":0,"part":item["content"][0]}),
            ]);
        } else {
            events
                .push(json!({"type":"response.function_call_arguments.delta","item_id":item["id"],
                "output_index":0,"delta":"{}"}));
            events
                .push(json!({"type":"response.function_call_arguments.done","item_id":item["id"],
                "output_index":0,"arguments":"{}"}));
        }
        events.push(json!({"type":"response.output_item.done","output_index":0,"item":item}));
        events.push(
            json!({"type":"response.completed","response":{"id":"resp_fixture","object":"response",
            "status":"completed","model":MODEL,"output":[item]}}),
        );
        let body = events
            .into_iter()
            .enumerate()
            .map(|(index, mut event)| {
                event["sequence_number"] = json!(index);
                format!("event: {}\ndata: {event}\n\n", event["type"].as_str().unwrap())
            })
            .collect::<String>();
        ([("content-type", "text/event-stream")], body).into_response()
    }

    #[cfg(test)]
    fn context(
        database: &GlobalDatabase,
        directory: &str,
        tenant: &TenantScope,
    ) -> ConnectionContext {
        ConnectionContext {
            tenant: tenant.clone(),
            directory: directory.into(),
            database: Some(database.clone()),
            ..Default::default()
        }
    }

    #[cfg(test)]
    async fn begin(context: ConnectionContext, input: Value) -> (String, HashMap<String, String>) {
        let ConnectionReply::Connect(ProviderConnectResult::Pending {
            flow: ProviderConnectionFlow::Pending { flow_id, .. },
            challenge: Some(challenge),
        }) = dispatch(context, start(input)).await.unwrap()
        else {
            panic!("expected browser authorization")
        };
        let url = reqwest::Url::parse(&challenge.verification_url).unwrap();
        assert_eq!(url.path(), "/api/accounts/authorize");
        let query: HashMap<_, _> = url.query_pairs().into_owned().collect();
        assert_eq!(query["code_challenge_method"], "S256");
        assert!(query["redirect_uri"].starts_with("http://127.0.0.1:"));
        (flow_id, query)
    }

    #[cfg(test)]
    fn start(input: Value) -> ConnectionAction {
        ConnectionAction::Connect {
            request: ProviderConnectRequest {
                provider_id: "openai".into(),
                method_id: chatgpt::METHOD_ID.into(),
                input,
            },
            select: false,
        }
    }

    #[cfg(test)]
    fn status(id: &str) -> ConnectionAction {
        ConnectionAction::FlowStatus { method_id: chatgpt::METHOD_ID.into(), flow_id: id.into() }
    }

    async fn callback(
        upstream: &Upstream,
        query: &HashMap<String, String>,
        state: &str,
        code: &str,
        client_id: Option<&str>,
    ) -> reqwest::StatusCode {
        let mut url = reqwest::Url::parse(&query["redirect_uri"]).unwrap();
        url.query_pairs_mut().extend_pairs([("state", state), ("code", code)]);
        if let Some(id) = client_id {
            url.query_pairs_mut().append_pair("client_id", id);
        }
        *upstream.callback.lock().unwrap() = query.clone();
        reqwest::Client::builder()
            .no_proxy()
            .build()
            .unwrap()
            .get(url)
            .send()
            .await
            .unwrap()
            .status()
    }

    #[cfg(all(test, unix))]
    fn bound_model(binding: &ConnectionRelayIdentity) -> model_types::Model {
        let mut capabilities = agent_provider::provider::default_model_capabilities();
        capabilities.catalog_execution = Some(model_types::CatalogExecutionCapabilities {
            input: Some(capabilities.input.clone()),
            tool_calls_unsupported: false,
            connection: Some(model_types::ModelConnectionRef {
                id: binding.connection_id.clone(),
                revision: binding.revision.clone(),
            }),
        });
        model_types::Model {
            id: MODEL.into(),
            provider_id: "openai".into(),
            name: "Fixture plan model".into(),
            api: model_types::ApiInfo {
                id: MODEL.into(),
                url: chatgpt::API_BASE.into(),
                adapter: "openai-responses".into(),
                protocols: None,
            },
            family: None,
            capabilities,
            cost: serde_json::from_value(
                json!({"input":0,"output":0,"cache":{"read":0,"write":0}}),
            )
            .unwrap(),
            limit: model_types::ModelLimit { context: 2048, input: None, output: 1024 },
            status: "active".into(),
            options: Default::default(),
            headers: Default::default(),
            release_date: String::new(),
            variants: Default::default(),
        }
    }

    async fn spawn_fixture(
        ordinary: bool,
    ) -> (Arc<Upstream>, std::net::SocketAddr, String, tokio_util::task::AbortOnDropHandle<()>)
    {
        spawn_fixture_for_model(ordinary, MODEL).await
    }

    async fn spawn_fixture_for_model(
        ordinary: bool,
        model: &str,
    ) -> (Arc<Upstream>, std::net::SocketAddr, String, tokio_util::task::AbortOnDropHandle<()>)
    {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        let issuer = format!("http://{address}");
        let upstream = Arc::new(Upstream {
            issuer: issuer.clone(),
            ordinary,
            model: model.into(),
            callback: Default::default(),
            calls: Default::default(),
            key: RsaKeyPair::from_pkcs8(&URL_SAFE_NO_PAD.decode(PRIVATE_KEY).unwrap()).unwrap(),
        });
        let router = Router::new()
            .route("/api/accounts/oauth/token", post(token))
            .route("/api/accounts/oauth/revoke", post(revoke))
            .route(
                "/.well-known/jwks.json",
                get(|| async {
                    Json(json!({"keys":[{"kid":"fixture","kty":"RSA","alg":"RS256",
                    "use":"sig","n": MODULUS,"e":"AQAB"}]}))
                }),
            )
            .route(
                "/v1/models",
                get(|State(upstream): State<Arc<Upstream>>, headers: HeaderMap| async move {
                    assert_eq!(headers["authorization"], "Bearer fixture-rotated");
                    if upstream.ordinary {
                        let mut calls = upstream.calls.lock().unwrap();
                        if calls.iter().any(|call| call == "deny models") {
                            calls.push("models denied".into());
                            return StatusCode::UNAUTHORIZED.into_response();
                        }
                        if !calls.iter().any(|call| call == "models transient failure") {
                            calls.push("models transient failure".into());
                            return StatusCode::SERVICE_UNAVAILABLE.into_response();
                        }
                        calls.push("models".into());
                    }
                    Json(
                        json!({"models":[{"slug":upstream.model,"visibility":"list","supported_in_api":true},
                    {"slug":"excluded","visibility":"hide"},
                    {"slug":"unavailable","visibility":"list","supported_in_api":false}]}),
                    ).into_response()
                }),
            )
            .route("/v1/responses", post(responses))
            .with_state(upstream.clone());
        let server = tokio::spawn(async move { axum::serve(listener, router).await.unwrap() });
        (upstream, address, issuer, tokio_util::task::AbortOnDropHandle::new(server))
    }

    #[cfg(all(test, unix))]
    #[tokio::test]
    async fn model_connection_chatgpt_scopes_routing_refresh_and_revocation() {
        let home = tempfile::tempdir().unwrap();
        let database = GlobalDatabase::for_home(home.path()).unwrap();
        let directory = home.path().to_str().unwrap();
        let tenant = TenantScope::default();
        let request_context = || context(&database, directory, &tenant);
        let (upstream, address, issuer, server) = spawn_fixture(false).await;
        let remote = dispatch(request_context(), start(json!({}))).await.err().unwrap();
        assert_eq!(remote.status, StatusCode::NOT_IMPLEMENTED);
        chatgpt::with_local(
            chatgpt::fixture_scope(chatgpt::Fixture {
                root: home.path().into(),
                database: database.clone(),
                issuer: issuer.clone(),
                api: format!("{issuer}/v1"),
                inference: None,
            }),
            async {
                let owner = ConnectionOwner { tenant: &tenant, host: LOCAL_HOST_ID, directory };
                let store = ConnectionStore::new(database.clone(), home.path()).unwrap();
                store
                    .save_api_key(&owner, "openai", API_KEY_METHOD_ID, "must-not-fallback", false)
                    .unwrap();
                let (id, query) = begin(request_context(), json!({})).await;
                assert_eq!(query["client_id"], "dynamic_agent_client");
                assert_eq!(query["agent_name_hint"], "ShiJu");
                let host_id = query["ext_agent_host_id"].clone();
                assert_eq!(
                    callback(&upstream, &query, "wrong", "identity-only", Some(ID)).await,
                    StatusCode::BAD_REQUEST
                );
                let other =
                    tenant.clone().with_user_id(vw_api_transport::UserId::new("other").unwrap());
                let foreign = dispatch(context(&database, directory, &other), status(&id))
                    .await
                    .err()
                    .unwrap();
                assert_eq!(foreign.status, StatusCode::NOT_FOUND);
                assert_eq!(
                    callback(&upstream, &query, &query["state"], "identity-only", Some(ID)).await,
                    StatusCode::OK
                );
                let ConnectionReply::Flow(ProviderConnectionFlow::Connected { connection }) =
                    dispatch(request_context(), status(&id)).await.unwrap()
                else {
                    panic!("identity should be saved")
                };
                assert_eq!(connection.inference_available, Some(false));
                assert!(!connection.selected);
                assert!(!format!("{connection:?}").contains("fixture-access"));
                let reference = connection.connection_id;
                let denied =
                    dispatch(request_context(), ConnectionAction::Select(reference.clone()))
                        .await
                        .err()
                        .unwrap();
                assert_eq!(denied.status, StatusCode::CONFLICT);

                for rejected in ["wrong-nonce", "wrong-audience", "wrong-issuer", "wrong-signature"]
                {
                    let (id, query) =
                        begin(request_context(), json!({"connection_id":reference})).await;
                    assert_eq!(
                        callback(&upstream, &query, &query["state"], rejected, None).await,
                        StatusCode::OK
                    );
                    assert!(matches!(
                        dispatch(request_context(), status(&id)).await.unwrap(),
                        ConnectionReply::Flow(ProviderConnectionFlow::Denied)
                    ));
                }

                let (id, query) =
                    begin(request_context(), json!({"connection_id":reference})).await;
                assert_eq!(query["ext_agent_host_id"], host_id);
                assert_eq!(query["client_id"], ID);
                assert!(!query.contains_key("agent_name_hint"));
                assert_eq!(query["prompt"], "consent");
                assert_eq!(
                    callback(&upstream, &query, &query["state"], "plan", None).await,
                    StatusCode::OK
                );
                assert!(matches!(dispatch(request_context(), status(&id)).await.unwrap(),
                ConnectionReply::Flow(ProviderConnectionFlow::Connected { connection })
                    if !connection.selected && connection.inference_available == Some(true)
                        && connection.connection_id == reference));
                assert!(matches!(
                    dispatch(request_context(), ConnectionAction::Select(reference.clone())).await.unwrap(),
                    ConnectionReply::Selected(connection) if connection.selected
                ));
                let selected =
                    store.catalog_connections(&owner).unwrap().remove("openai").unwrap().unwrap();
                let registry = on_storage_thread({
                    let tenant = tenant.clone();
                    let directory = directory.to_owned();
                    move || chatgpt::open_registry(&tenant, &directory)
                })
                .await
                .unwrap();
                let account = chatgpt::selected_account(&registry, &selected.summary, &selected.credential).unwrap();
                let token = account.access_token().await.unwrap();
                assert_eq!(
                    chatgpt::models(&token).await.unwrap().into_iter().collect::<Vec<_>>(),
                    [MODEL]
                );

                let binding = ConnectionRelayIdentity {
                    connection_id: reference.clone(),
                    revision: selected.revision,
                    relay: RelayIdentity {
                        tenant: tenant.clone(),
                        project: "fixture-project".into(),
                        session: "ordinary".into(),
                        provider: "openai".into(),
                        model: MODEL.into(),
                        generation: 1,
                    },
                };
                let transport = ProviderTransport::new().unwrap();
                let mut model = bound_model(&binding);
                let body =
                    br#"{"model":"fixture-plan-model","input":"hello","stream":true,"store":true}"#;
                let credential = relay::credential(&binding, directory.into()).await.unwrap();
                let request = || {
                    transport.execute_bound(
                        &binding,
                        &model,
                        &credential,
                        "/v1/responses",
                        body,
                        CancellationToken::new(),
                    )
                };
                let reply = with_loopback_chatgpt(address, request()).await.unwrap();
                let bytes = to_bytes(reply.into_body(), 16_384).await.unwrap();
                assert!(std::str::from_utf8(&bytes).unwrap().contains("response.completed"));
                let error = with_loopback_chatgpt(address, request()).await.err().unwrap();
                assert_eq!(error, StatusCode::TOO_MANY_REQUESTS);
                model.api.url = format!("http://{address}/v1");
                assert!(
                    transport
                        .execute_bound(
                            &binding,
                            &model,
                            &credential,
                            "/v1/responses",
                            body,
                            CancellationToken::new()
                        )
                        .await
                        .is_err()
                );
                assert!(matches!(
                    dispatch(request_context(), ConnectionAction::Disconnect(reference))
                        .await
                        .unwrap(),
                    ConnectionReply::Removed(true)
                ));
                assert!(relay::credential(&binding, directory.into()).await.is_err());
                let calls = upstream.calls.lock().unwrap();
                assert_eq!(calls.iter().filter(|call| *call == "refresh").count(), 1);
                assert_eq!(calls.iter().filter(|call| *call == "responses").count(), 2);
                assert_eq!(calls.iter().filter(|call| *call == "revoke").count(), 1);
            },
        )
        .await;
        server.abort();
    }

    #[cfg(windows)]
    #[tokio::test]
    async fn model_connection_chatgpt_windows_local_scope() {
        use axum::{Extension, body::Body, extract::ConnectInfo, middleware};
        use config_runtime_paths::windows_private_dir::open_credential_file;
        use std::net::SocketAddr;
        use tower::ServiceExt;

        let home = tempfile::tempdir().unwrap();
        let database = GlobalDatabase::for_home(home.path()).unwrap();
        let directory = home.path().to_str().unwrap();
        let tenant = TenantScope::default();
        let other = tenant.clone().with_user_id(vw_api_transport::UserId::new("other").unwrap());
        let owner = || context(&database, directory, &tenant);
        let (upstream, _, issuer, _server) = spawn_fixture(false).await;
        let scope = chatgpt::fixture_scope(chatgpt::Fixture {
            root: home.path().into(),
            database: database.clone(),
            issuer: issuer.clone(),
            api: format!("{issuer}/v1"),
            inference: None,
        });
        let routes = Router::new()
            .route(
                "/",
                get(|| async {
                    if chatgpt::available_locally() {
                        StatusCode::OK
                    } else {
                        StatusCode::NOT_FOUND
                    }
                }),
            )
            .layer(middleware::from_fn(chatgpt::local_gateway));
        for (peer, host, forwarded, has_fixture, expected) in [
            ("127.0.0.1:1234", "127.0.0.1:443", None, true, StatusCode::OK),
            ("127.0.0.1:1234", "localhost", None, false, StatusCode::NOT_FOUND),
            ("192.0.2.1:1234", "localhost", None, true, StatusCode::NOT_FOUND),
            ("127.0.0.1:1234", "gateway.example", None, true, StatusCode::NOT_FOUND),
            ("127.0.0.1:1234", "localhost", Some("forwarded"), true, StatusCode::NOT_FOUND),
            ("127.0.0.1:1234", "localhost", Some("x-forwarded-for"), true, StatusCode::NOT_FOUND),
        ] {
            let mut request = axum::http::Request::builder()
                .header("host", host)
                .extension(ConnectInfo(peer.parse::<SocketAddr>().unwrap()));
            if let Some(header) = forwarded {
                request = request.header(header, "for=192.0.2.1");
            }
            let route = if has_fixture {
                routes.clone().layer(Extension(scope.clone()))
            } else {
                routes.clone()
            };
            assert_eq!(
                route.oneshot(request.body(Body::empty()).unwrap()).await.unwrap().status(),
                expected
            );
        }
        assert_eq!(
            dispatch(owner(), start(json!({}))).await.err().unwrap().status,
            StatusCode::NOT_IMPLEMENTED
        );

        chatgpt::with_local(scope, async {
            let (id, query) = begin(owner(), json!({})).await;
            assert_eq!(
                dispatch(context(&database, directory, &other), status(&id))
                    .await
                    .err()
                    .unwrap()
                    .status,
                StatusCode::NOT_FOUND
            );
            assert_eq!(
                callback(&upstream, &query, "wrong-state", "identity-only", Some(ID)).await,
                StatusCode::BAD_REQUEST
            );
            assert!(matches!(
                dispatch(owner(), status(&id)).await.unwrap(),
                ConnectionReply::Flow(ProviderConnectionFlow::Pending { .. })
            ));
            assert_eq!(
                callback(&upstream, &query, &query["state"], "identity-only", Some(ID)).await,
                StatusCode::OK
            );
            let ConnectionReply::Flow(ProviderConnectionFlow::Connected { connection }) =
                dispatch(owner(), status(&id)).await.unwrap()
            else {
                panic!("expected identity-only registration");
            };
            assert_eq!(connection.inference_available, Some(false));
            let reference = connection.connection_id;
            assert_eq!(
                dispatch(owner(), ConnectionAction::Select(reference.clone()))
                    .await
                    .err()
                    .unwrap()
                    .status,
                StatusCode::CONFLICT
            );

            let (id, next) = begin(owner(), json!({"connection_id": reference})).await;
            assert_eq!(next["ext_agent_host_id"], query["ext_agent_host_id"]);
            assert_eq!(
                callback(&upstream, &next, &next["state"], "plan", None).await,
                StatusCode::OK
            );
            assert!(matches!(
                dispatch(owner(), status(&id)).await.unwrap(),
                ConnectionReply::Flow(ProviderConnectionFlow::Connected { connection })
                    if connection.inference_available == Some(true)
            ));
            assert!(matches!(
                dispatch(owner(), ConnectionAction::Select(reference.clone())).await.unwrap(),
                ConnectionReply::Selected(connection) if connection.selected
            ));
            assert!(
                chatgpt::catalog_account(&other, directory, &reference).is_err(),
                "a different gateway user cannot use the selected account"
            );
            let account = chatgpt::catalog_account(&tenant, directory, &reference).unwrap();
            let token = account.access_token().await.unwrap();
            assert_eq!(
                chatgpt::models(&token).await.unwrap().into_iter().collect::<Vec<_>>(),
                [MODEL]
            );

            let root = home.path().join("chatgpt-accounts");
            assert!(open_credential_file(&root.join("host-id"), false).is_ok());
            let account_id = hex::encode(Sha256::digest(ID));
            let name = hex::encode(Sha256::digest(account_id.as_bytes()));
            let material = walkdir::WalkDir::new(&root)
                .into_iter()
                .map(Result::unwrap)
                .find(|entry| entry.file_name() == std::ffi::OsStr::new(&name))
                .expect("scoped material")
                .into_path();
            assert!(open_credential_file(&material, false).is_ok());
            let lock =
                open_credential_file(&material.with_extension("session-lock"), true).unwrap();
            lock.try_lock().unwrap();
            assert!(chatgpt::catalog_account(&tenant, directory, &reference).is_err());
            drop(lock);

            assert!(matches!(
                dispatch(owner(), ConnectionAction::Disconnect(reference.clone())).await.unwrap(),
                ConnectionReply::Removed(true)
            ));
            assert!(chatgpt::catalog_account(&tenant, directory, &reference).is_err());
            assert_eq!(upstream.calls.lock().unwrap().as_slice(), ["refresh", "revoke"]);

            let result = std::process::Command::new("icacls.exe")
                .arg(std::fs::canonicalize(&material).unwrap())
                .args(["/grant", "*S-1-1-0:(R)"])
                .output()
                .unwrap();
            assert!(result.status.success());
            assert_eq!(
                open_credential_file(&material, false).unwrap_err().kind(),
                std::io::ErrorKind::PermissionDenied
            );
        })
        .await;
    }

    #[cfg(all(test, unix))]
    async fn assert_subscription_child_launches(gateway: &super::super::end_to_end_tests::Gateway) {
        use crate::session::{
            llm::{StreamEvent, ToolCall, ToolCallKind},
            processor::{
                enqueue_test_llm_stream, take_test_llm_messages, test_llm_stream_guard_async,
            },
        };
        use session_port::child_agent::ChildAgentTaskState;

        let _stream_guard = test_llm_stream_guard_async().await;
        let directory = std::env::current_dir().unwrap().to_str().unwrap().to_owned();
        let parent = gateway_session::child_acceptance::create_collaboration_parent::<
            crate::session::session_io::NativeSessionIo,
        >(directory)
        .await;
        let model = format!("openai/{MODEL}");
        let calls = ["launch", "launch", "run"]
            .into_iter()
            .enumerate()
            .map(|(index, action)| ToolCall {
                kind: ToolCallKind::Function,
                namespace: None,
                id: format!("delegate-{index}"),
                name: "AgentTool".into(),
                arguments: json!({
                    "action": action, "agent": "researcher", "fork_turns": "none",
                    "prompt": format!("Write a separate note for task {index}")
                })
                .to_string(),
            })
            .collect();
        let done =
            || StreamEvent::Done { finish_reason: Some("stop".into()), usage: Default::default() };
        enqueue_test_llm_stream(vec![StreamEvent::ToolCalls(calls), done()]);
        for _ in 0..5 {
            enqueue_test_llm_stream(vec![StreamEvent::Delta("fixture handoff".into()), done()]);
        }

        let stream = gateway
            .send(axum::http::Method::POST, "/chat/stream")
            .json(&json!({
                "session_id": parent.id,
                "agent": "main",
                "model": model,
                "allowed_tools": ["AgentTool"],
                "messages": [{"role": "user", "content": "Delegate three notes independently."}]
            }))
            .send()
            .await
            .unwrap()
            .error_for_status()
            .unwrap()
            .text()
            .await
            .unwrap();
        assert!(stream.contains("chat.done") && !stream.contains("chat.error"), "{stream}");
        let coordinator =
            crate::session::child_agent::coordinator::global_child_agent_coordinator();
        let tasks = coordinator.snapshots(&parent.id, &[]).unwrap();
        assert_eq!(tasks.len(), 3, "{stream}");
        for task in &tasks {
            assert_eq!(task.state, ChildAgentTaskState::Succeeded, "{task:?}");
            let requests = take_test_llm_messages(&task.child_session_id);
            assert!(!requests.is_empty(), "{task:?}");
            assert!(
                requests.iter().all(|request| request.model.as_deref() == Some(model.as_str()))
            );
        }

        let child = &tasks[0].child_session_id;
        let path = format!("/session/{}/subagents/{child}/followup", parent.id);
        let submit_followup = async |turn, forwarded| {
            let mut request = gateway
                .send(axum::http::Method::POST, &path)
                .json(&json!({"prompt": format!("Follow-up {turn}")}));
            if forwarded {
                request = request.header("forwarded", "for=192.0.2.1");
            }
            request.send().await.unwrap().error_for_status().unwrap();
            tokio::time::timeout(std::time::Duration::from_secs(10), async {
                loop {
                    let current = coordinator.snapshot(&parent.id, child).unwrap();
                    if current.turn == turn && current.state.is_terminal() {
                        return current;
                    }
                    tokio::time::sleep(std::time::Duration::from_millis(10)).await;
                }
            })
            .await
            .expect("child follow-up must reach its own terminal state")
        };
        enqueue_test_llm_stream(vec![StreamEvent::Delta("fixture follow-up".into()), done()]);
        let local = submit_followup(2, false).await;
        assert_eq!(local.state, ChildAgentTaskState::Succeeded, "{local:?}");
        let requests = take_test_llm_messages(child);
        assert!(!requests.is_empty());
        assert!(requests.iter().all(|request| request.model.as_deref() == Some(model.as_str())));

        let forwarded = submit_followup(3, true).await;
        assert_eq!(forwarded.state, ChildAgentTaskState::Failed, "{forwarded:?}");
        assert!(forwarded.error.as_deref().is_some_and(|error| error.contains("未找到模型")));
        assert!(take_test_llm_messages(child).is_empty());
        for task in tasks {
            coordinator.cancel(&parent.id, &task.child_session_id).unwrap();
        }
    }

    #[cfg(all(test, unix))]
    async fn assert_subscription_plan_admission(gateway: &super::super::end_to_end_tests::Gateway) {
        use crate::session::{
            llm::StreamEvent,
            processor::{enqueue_test_llm_stream, test_llm_stream_guard_async},
        };

        let _stream_guard = test_llm_stream_guard_async().await;
        enqueue_test_llm_stream(vec![
            StreamEvent::Delta("fixture planner reply".into()),
            StreamEvent::Done { finish_reason: Some("stop".into()), usage: Default::default() },
        ]);
        let payload = json!({
            "root": std::env::current_dir().unwrap(),
            "query": "Draft a plan for the fixture.",
            "model": format!("openai/{MODEL}")
        });
        let start =
            || gateway.send(axum::http::Method::POST, "/task-plan-run/stream").json(&payload);

        let local = start().send().await.unwrap().error_for_status().unwrap().text().await.unwrap();
        assert!(
            local.contains("session_delta") && local.contains("fixture planner reply"),
            "{local}"
        );
        let forwarded = start()
            .header("forwarded", "for=192.0.2.1")
            .send()
            .await
            .unwrap()
            .error_for_status()
            .unwrap()
            .text()
            .await
            .unwrap();
        assert!(
            forwarded.contains("规划会话失败") && forwarded.contains("未找到模型"),
            "{forwarded}"
        );
    }

    #[cfg(all(test, unix))]
    async fn assert_subscription_session_title(gateway: &super::super::end_to_end_tests::Gateway) {
        use crate::session::{
            llm::StreamEvent,
            processor::{enqueue_test_llm_stream, test_llm_stream_guard_async},
        };
        use axum::http::Method;
        use std::time::Duration;

        let _stream_guard = test_llm_stream_guard_async().await;
        enqueue_test_llm_stream(vec![
            StreamEvent::Delta("Here are two constellations.".into()),
            StreamEvent::Done { finish_reason: Some("stop".into()), usage: Default::default() },
        ]);
        let response = gateway
            .send(Method::POST, "/chat/stream")
            .json(&json!({
                "model": format!("openai/{MODEL}"),
                "messages": [{"role": "user", "content": "Name two constellations."}]
            }))
            .send()
            .await
            .unwrap()
            .error_for_status()
            .unwrap();
        let session_id = response.headers()["x-vw-session-id"].to_str().unwrap().to_owned();
        let stream = response.text().await.unwrap();
        assert!(stream.contains("chat.done") && !stream.contains("chat.error"), "{stream}");

        let session_path = format!("/session/{session_id}");
        tokio::time::timeout(Duration::from_secs(10), async {
            loop {
                let (status, session) =
                    gateway.request(Method::GET, &session_path, Value::Null).await;
                assert_eq!(status, StatusCode::OK, "{session}");
                let title = session["title"].as_str().unwrap();
                if !title.is_empty() {
                    assert_eq!(title, "Fixture subscription title");
                    break;
                }
                tokio::time::sleep(Duration::from_millis(25)).await;
            }
        })
        .await
        .expect("gateway must save the title from the subscription model");
    }

    #[cfg(unix)]
    pub(in crate::provider::connections) async fn ordinary_session_through_gateway() {
        use super::super::end_to_end_tests::{
            Gateway, UPSTREAM, assert_quota_exhausted, tool_round_trip,
        };
        use axum::http::Method;

        let tenant = TenantScope::default();
        let root = std::env::current_dir().unwrap();
        let database = GlobalDatabase::for_home(&root).unwrap();
        let (upstream, address, issuer, _server) = spawn_fixture(true).await;
        crate::config::update_global_for_tenant(
            &tenant,
            json!({"providers":{
                "openai":{"api":format!("{issuer}/paid/v1"),"adapter":"openai-compatible",
                    "models":{MODEL:{"name":"Fixture plan","tool_call":true,"status":"active"}}}
            }}),
        )
        .await
        .unwrap();
        let scope = chatgpt::fixture_scope(chatgpt::Fixture {
            root: root.clone(),
            database,
            issuer: issuer.clone(),
            api: format!("{issuer}/v1"),
            inference: Some(address),
        });
        let gateway = chatgpt::with_local(scope.clone(), Gateway::start(tenant.clone())).await;
        let other = gateway
            .for_tenant(TenantScope::new("fixture-other-subscription-tenant", "fixture").unwrap());
        let stable_host = Mutex::new(None::<String>);
        let reauthorize = async |input: Value, code: &str, client_id: Option<&str>| {
            let (status, reply) = gateway
                .request(
                    Method::POST,
                    "/provider/connections",
                    json!({
                        "provider_id":"openai","method_id":chatgpt::METHOD_ID,"input":input
                    }),
                )
                .await;
            assert_eq!(status, StatusCode::OK, "{reply}");
            let ProviderConnectResult::Pending {
                flow: ProviderConnectionFlow::Pending { flow_id, .. },
                challenge: Some(challenge),
            } = serde_json::from_value(reply).unwrap()
            else {
                panic!("expected browser authorization")
            };
            let path = format!("/provider/connections/flows/{}/{flow_id}", chatgpt::METHOD_ID);
            let query: HashMap<_, _> = reqwest::Url::parse(&challenge.verification_url)
                .unwrap()
                .query_pairs()
                .into_owned()
                .collect();
            assert_eq!(
                other.request(Method::GET, &path, Value::Null).await.0,
                StatusCode::NOT_FOUND
            );
            {
                let mut host = stable_host.lock().unwrap();
                let current = &query["ext_agent_host_id"];
                assert!(current.starts_with("urn:uuid:"));
                assert_eq!(host.get_or_insert_with(|| current.clone()).as_str(), current);
            }
            if code == "identity-only" {
                assert_eq!(query["client_id"], "dynamic_agent_client");
                assert_eq!(query["agent_name_hint"], "ShiJu");
                assert_eq!(
                    callback(&upstream, &query, "incorrect-state", code, client_id).await,
                    StatusCode::BAD_REQUEST
                );
            }
            assert_eq!(
                callback(&upstream, &query, &query["state"], code, client_id).await,
                StatusCode::OK
            );
            let (status, result) = gateway.request(Method::GET, &path, Value::Null).await;
            assert_eq!(status, StatusCode::OK, "{code}: {result}");
            serde_json::from_value::<ProviderConnectionFlow>(result).unwrap()
        };
        let connected = |flow| {
            let ProviderConnectionFlow::Connected { connection } = flow else {
                panic!("expected completed subscription flow, got {flow:?}")
            };
            connection
        };
        chatgpt::with_local(scope, async {
            let (_, methods) =
                gateway.request(Method::GET, "/provider/connection-methods", Value::Null).await;
            assert!(
                methods.as_array().unwrap().iter().any(|method| method["provider_id"] == "openai"
                    && method["method_id"] == chatgpt::METHOD_ID)
            );
            let paid = gateway
                .connect("openai", API_KEY_METHOD_ID, json!({"key":"fixture-paid-key"}))
                .await;
            assert_eq!(gateway.select(&paid.connection_id).await.0, StatusCode::OK);
            let first = connected(reauthorize(json!({}), "identity-only", Some(ID)).await);
            assert_eq!(first.inference_available, Some(false));
            assert_eq!(gateway.select(&first.connection_id).await.0, StatusCode::CONFLICT);
            let returning = json!({"connection_id":first.connection_id});
            for rejected in ["wrong-nonce", "wrong-audience", "wrong-issuer", "wrong-signature"] {
                assert_eq!(
                    reauthorize(returning.clone(), rejected, None).await,
                    ProviderConnectionFlow::Denied,
                    "{rejected}"
                );
            }
            assert_eq!(
                reauthorize(returning.clone(), "wrong-client", Some(SECOND_ID)).await,
                ProviderConnectionFlow::Denied
            );
            let plan = connected(reauthorize(returning, "plan", None).await);
            assert_eq!(first.connection_id, plan.connection_id);
            assert!(!plan.selected);
            assert_eq!(other.select(&plan.connection_id).await.0, StatusCode::NOT_FOUND);
            assert_eq!(gateway.select(&plan.connection_id).await.0, StatusCode::OK);
            let second = connected(reauthorize(json!({}), "second-plan", Some(SECOND_ID)).await);
            assert_ne!(second.connection_id, plan.connection_id);
            assert_eq!(second.inference_available, Some(true));
            assert!(!second.selected);
            let (_, catalog) = gateway.request(Method::GET, "/provider", Value::Null).await;
            assert!(catalog["all"].as_array().unwrap().iter().any(|provider| {
                provider["id"] == "openai" && provider["models"][MODEL]["status"] == "active"
            }));
            let id = plan.connection_id;
            UPSTREAM
                .scope(
                    address,
                    crate::session::ui_store::with_tenant_scope(
                        tenant.clone(),
                        agent_project::instance::provide(root, None, {
                            let id = id.clone();
                            move || {
                                Box::pin(async move {
                                    let model =
                                        crate::provider::provider::get_model_for_connection(
                                            "openai", MODEL, &id,
                                        )
                                        .await
                                        .unwrap();
                                    assert_eq!(model.api.url, chatgpt::API_BASE);
                                    tool_round_trip(model.clone(), async {
                                        #[cfg(test)]
                                        crate::provider::model_catalog::expire_grant_for_test(
                                            &model,
                                        )
                                        .await;
                                    })
                                    .await;
                                    assert_quota_exhausted(model).await;
                                })
                            }
                        }),
                    ),
                )
                .await
                .unwrap();
            #[cfg(test)]
            {
                assert_subscription_session_title(&gateway).await;
                assert_subscription_plan_admission(&gateway).await;
                assert_subscription_child_launches(&gateway).await;
            }
            upstream.calls.lock().unwrap().push("deny models".into());
            let (status, catalog) =
                gateway.request(Method::GET, "/provider?refresh=true", Value::Null).await;
            assert_eq!(status, StatusCode::OK, "{catalog}");
            let openai = catalog["all"]
                .as_array()
                .unwrap()
                .iter()
                .find(|provider| provider["id"] == "openai")
                .expect("the selected account stays visible when discovery fails");
            assert_eq!(openai["source"], "api");
            assert_ne!(openai["models"][MODEL]["status"], "active");
            let stream = gateway
                .send(Method::POST, "/chat/stream")
                .json(&json!({
                    "model": format!("openai/{MODEL}"),
                    "messages": [{"role": "user", "content": "Check model availability."}],
                }))
                .send()
                .await
                .unwrap()
                .error_for_status()
                .unwrap()
                .text()
                .await
                .unwrap();
            assert!(stream.contains("chat.error") && stream.contains("HTTP 401"), "{stream}");
            assert_eq!(
                upstream
                    .calls
                    .lock()
                    .unwrap()
                    .iter()
                    .filter(|call| *call == "models denied")
                    .count(),
                1,
                "authentication rejection must not be retried",
            );
            let (status, reply) = gateway
                .request(Method::DELETE, &format!("/provider/connections/{id}"), Value::Null)
                .await;
            assert_eq!((status, reply), (StatusCode::OK, json!(true)));
            let (_, connections) =
                gateway.request(Method::GET, "/provider/connections", Value::Null).await;
            let rows = connections.as_array().unwrap();
            let revoked = rows.iter().find(|connection| connection["connection_id"] == id).unwrap();
            assert_eq!(revoked["inference_available"], false);
            assert_eq!(revoked["selected"], true);
            assert_eq!(gateway.select(&id).await.0, StatusCode::CONFLICT);
            for standby in [&paid.connection_id, &second.connection_id] {
                assert!(rows.iter().any(|connection| {
                    connection["connection_id"] == *standby && connection["selected"] == false
                }));
            }
            let (status, catalog) = gateway.request(Method::GET, "/provider", Value::Null).await;
            assert_eq!(status, StatusCode::OK, "{catalog}");
            assert!(catalog["all"].as_array().unwrap().iter().all(|provider| {
                provider["id"] != "openai" || provider["models"][MODEL]["status"] != "active"
            }));
            let calls = upstream.calls.lock().unwrap();
            assert!(
                calls.windows(2).any(|calls| calls == ["models transient failure", "models"]),
                "a temporary catalog failure must be retried before inference: {calls:?}"
            );
            #[cfg(test)]
            assert!(
                calls.windows(3).any(|calls| calls == ["tool call", "models", "tool output"]),
                "the second model request must renew the grant once: {calls:?}"
            );
            for expected in ["refresh", "tool call", "tool output", "quota", "revoke"] {
                assert_eq!(calls.iter().filter(|call| *call == expected).count(), 1, "{expected}");
            }
        })
        .await;
    }

    #[cfg(all(unix, feature = "model-connection-test-support"))]
    pub(in crate::provider::connections) async fn acp_subscription(
        model: &str,
        inference: std::net::SocketAddr,
    ) -> (
        super::super::end_to_end_tests::Gateway,
        ProviderConnectionSummary,
        tokio_util::task::AbortOnDropHandle<()>,
        chatgpt::Local,
    ) {
        use super::super::end_to_end_tests::Gateway;
        use axum::http::Method;

        let root = std::env::current_dir().unwrap();
        let (oauth, _, issuer, server) = spawn_fixture_for_model(false, model).await;
        let scope = chatgpt::fixture_scope(chatgpt::Fixture {
            database: GlobalDatabase::for_home(&root).unwrap(),
            root,
            issuer: issuer.clone(),
            api: format!("{issuer}/v1"),
            inference: Some(inference),
        });
        let gateway =
            chatgpt::with_local(scope.clone(), Gateway::start(TenantScope::default())).await;
        let (status, body) = gateway
            .request(
                Method::POST,
                "/provider/connections",
                json!({
                    "provider_id":"openai", "method_id":chatgpt::METHOD_ID, "input":{}
                }),
            )
            .await;
        assert_eq!(status, StatusCode::OK, "ChatGPT fixture authorization start");
        let ProviderConnectResult::Pending {
            flow: ProviderConnectionFlow::Pending { flow_id, .. },
            challenge: Some(challenge),
        } = serde_json::from_value(body).unwrap()
        else {
            panic!("ChatGPT fixture expected a browser challenge");
        };
        let query = reqwest::Url::parse(&challenge.verification_url)
            .unwrap()
            .query_pairs()
            .into_owned()
            .collect::<HashMap<_, _>>();
        assert_eq!(
            callback(&oauth, &query, &query["state"], "plan", Some(ID)).await,
            StatusCode::OK,
            "ChatGPT loopback callback failed"
        );
        let (status, body) = gateway
            .request(
                Method::GET,
                &format!("/provider/connections/flows/{}/{flow_id}", chatgpt::METHOD_ID),
                Value::Null,
            )
            .await;
        assert_eq!(status, StatusCode::OK, "ChatGPT fixture authorization completion");
        let ProviderConnectionFlow::Connected { connection } =
            serde_json::from_value(body).unwrap()
        else {
            panic!("ChatGPT fixture authorization did not yield a connection");
        };
        (gateway, connection, server, scope)
    }

    const MODULUS: &str = "z6GI_z7lrHy3mgCu3ZswB3xEDvhUUlZDSw9alJD9DB-4dN9VhaRQybqNAInmDrNAUp-eAIUo74OsxPHooTYR1BN7xnU3uRurvVJIecuSRtHw8ugq-ZYuBC5EGyNg2hyH21UMRU8gdAM4Bcn4SjHFzMlupmskVBOobjfB8nvu06P14Ux_26kNudl_Zs8NsfB96KYkXKAKQVeddvZRsr2rfNTNNEGQSLBL8KdQCqSRQkbo7xoXnIa1Jud-prWvqaFKx6B5k6mZFrWFBHbJNLI9Y79C6yQoFaM60lmkVjvedRqOLcnfNGLmeIHHlOHBD2A0aamWJp1YSbsHXmmM74tIhw";
    const PRIVATE_KEY: &str = concat!(
        "MIIEvgIBADANBgkqhkiG9w0BAQEFAASCBKgwggSkAgEAAoIBAQDPoYj_PuWsfLeaAK7dmzAHfEQO-FRSVkNLD1qUkP0MH7h0",
        "31WFpFDJuo0AieYOs0BSn54AhSjvg6zE8eihNhHUE3vGdTe5G6u9Ukh5y5JG0fDy6Cr5li4ELkQbI2DaHIfbVQxFTyB0AzgF",
        "yfhKMcXMyW6mayRUE6huN8Hye-7To_XhTH_bqQ252X9mzw2x8H3opiRcoApBV5129lGyvat81M00QZBIsEvwp1AKpJFCRujv",
        "GhechrUm536mta-poUrHoHmTqZkWtYUEdsk0sj1jv0LrJCgVozrSWaRWO951Go4tyd80YuZ4gceU4cEPYDRpqZYmnVhJuwde",
        "aYzvi0iHAgMBAAECggEAY2AWGMx60taSbaQcDbbEAyEn1d5nRU1CQf-kQ-0tIAtilpV58k_V1udxqytVL_39ME5zKh6RnCly",
        "nISH6fjeCZoVqMPbmr4ysZdbVufnJ_w9jZUvVGvbtGaMdEy3g00afRC0ocugZcZQnvyu2Jv_5ucWDZLEPXV3LOGE81D72tEG",
        "L-OsyANa493CDHDq-3ZTpYQKHz8_fRXdlmAsLcXCqyih2ypcl3UFJkMiN9LGZjNjRB6QpNff2zPsVHSqjmCnnJYUtXHk8dYT",
        "-_X0xo7m9-bA85qZ4xGEVY6vZKkFul96BPG6Evfl1Cx13QlaYqAQDSOXXBnI3S1aoVkUOp2QgQKBgQD84eDvoOmpqg_bbYTh",
        "e3_kysF8BUI5kyMkW_g7o9lyx8pCaer0maE1HaxpuZH9VWnrSfB1_Gi9hxXQemd4iEm1k1jSLOKOaRlrj7PNH5s-JjqOUn31",
        "oIPwFiqXSCFswq7_q0rNYhEUI095XLN_zOqa8B9ZvOGLX0kunExkG4TPQQKBgQDSMNa9_kUsjcuI4Ey3Mu2Kb4SywtdsPjgK",
        "03e0FrG_XyXPNZxM-fF_vLi02bxqaH6ZktVZnRwC0CDiANiLJuX5wmfhjCbpN-vreWXZNE9bDMv9G5hVwBLZwXCJ8E1vBEtI",
        "eythzEv0h1aKw-DbRCc-f1ysu7r-JVxC4knnaq_txwKBgFMjR7pAYtGe0XvIc8lVuuRTLG1DpVQcZY9MlT22ToUH3h0biV1F",
        "LNSznr1bfv2UmS_7rQx9IUo-IRPbSi08UU9a0_a1Pv6m2u6b3fbwDy_Nja7AvByG2xmRkAsQcby5_KKdhAgl14uRWE2EBpdb",
        "nT229_eeu2AAwaSLSioXSgCBAoGBAJm2O6Sv6Xh-raUImzGyXcLKcRmloZK4IZXRNg4ONqjD9UuGYips8q4-njkrrj2G82Zt",
        "2fZyDcUE3bdJdRK2PKKdCAkKzH3rdm061z-zoIDuZ9NOteWn1GFItHs7r_ULB98WrBAWLknCG4jZXHwdaDGtRGHR3Br1yXXk",
        "NLW28LeLAoGBAI_FIejUFiHaVjhieVbStPNcn3plbvZlPt_d_D4GoCwT6Ih4durqtJhCx5CLWYeqstmhGCN4UfMVMxZjZUtz",
        "iHMFyTmWNPzgCaMLeH9IAN0Jg8nVKi3smO9jpMmAO3rsY6dwoL30UehGop_vfQS4SLwd067IKY9I6s2pOUXjP4yF",
    );
}

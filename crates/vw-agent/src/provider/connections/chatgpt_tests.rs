use super::*;

#[test]
fn model_connection_chatgpt_registers_an_independent_browser_flow() {
    let method = Method::resolve("chatgpt-token-sharing").expect("ChatGPT sign-in is registered");
    assert_eq!(method.kind, ProviderConnectionKind::Browser);
    assert!(method.flow.is_some());
    assert_eq!(method.trusted_login_hosts, &["auth.openai.com"]);
}

#[cfg(unix)]
mod local {
    use super::*;
    use axum::{
        Json, Router,
        body::to_bytes,
        extract::State,
        http::HeaderMap,
        response::IntoResponse,
        routing::{get, post},
    };
    use base64::{Engine as _, engine::general_purpose::URL_SAFE_NO_PAD};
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
    use tokio_util::sync::CancellationToken;
    use vw_api_transport::TenantScope;

    const ID: &str = "oaiapp_shiju_fixture";
    const MODEL: &str = "fixture-plan-model";
    const PLAN: &str = "openid offline_access resource.invoke chatgpt.tokens.use.direct";

    struct Upstream {
        issuer: String,
        callback: Mutex<HashMap<String, String>>,
        calls: Mutex<Vec<String>>,
        key: RsaKeyPair,
    }

    async fn token(State(upstream): State<Arc<Upstream>>, body: String) -> Json<Value> {
        let form: HashMap<_, _> = url::form_urlencoded::parse(body.as_bytes()).collect();
        assert_eq!(form["client_id"], ID);
        assert_eq!(form["resource"], chatgpt::API_BASE);
        let grant = form["grant_type"].as_ref();
        if grant == "refresh_token" {
            assert_eq!(form["refresh_token"], "fixture-refresh");
            assert!(!form.contains_key("scope"));
            upstream.calls.lock().unwrap().push("refresh".into());
            return Json(
                json!({"access_token":"fixture-rotated","refresh_token":"fixture-new-refresh",
                "scope": PLAN, "token_type":"Bearer","expires_in":3600}),
            );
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
        let audience = if code == "wrong-audience" { "oaiapp_other" } else { ID };
        let claims = URL_SAFE_NO_PAD.encode(
            json!({"sub":"fixture-account","aud":audience,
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
            "refresh_token": "fixture-refresh", "access_token": "fixture-access",
            "token_type":"Bearer", "expires_in": if code == "plan" { 1 } else { 3600 },
            "scope": if code == "identity-only" { "openid profile" } else { PLAN },
        }))
    }

    async fn revoke(State(upstream): State<Arc<Upstream>>, body: String) -> StatusCode {
        let form: HashMap<_, _> = url::form_urlencoded::parse(body.as_bytes()).collect();
        assert_eq!(form["client_id"], ID);
        assert_eq!(form["token"], "fixture-new-refresh");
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

    #[tokio::test]
    async fn model_connection_chatgpt_scopes_routing_refresh_and_revocation() {
        let home = tempfile::tempdir().unwrap();
        let database = GlobalDatabase::for_home(home.path()).unwrap();
        let directory = home.path().to_str().unwrap();
        let tenant = TenantScope::default();
        let request_context = || context(&database, directory, &tenant);
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        let issuer = format!("http://{address}");
        let upstream = Arc::new(Upstream {
            issuer: issuer.clone(),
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
                get(|headers: HeaderMap| async move {
                    assert_eq!(headers["authorization"], "Bearer fixture-rotated");
                    Json(
                        json!({"models":[{"slug":MODEL,"visibility":"list","supported_in_api":true},
                    {"slug":"excluded","visibility":"hide"},
                    {"slug":"unavailable","visibility":"list","supported_in_api":false}]}),
                    )
                }),
            )
            .route("/v1/responses", post(responses))
            .with_state(upstream.clone());
        let server = tokio::spawn(async move { axum::serve(listener, router).await.unwrap() });
        let remote = dispatch(request_context(), start(json!({}))).await.err().unwrap();
        assert_eq!(remote.status, StatusCode::NOT_IMPLEMENTED);
        chatgpt::with_local(
            chatgpt::fixture_scope(chatgpt::Fixture {
                root: home.path().into(),
                database: database.clone(),
                issuer: issuer.clone(),
                api: format!("{issuer}/v1"),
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

    // Synthetic RSA key used only to sign the local OAuth fixture.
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

use axum::{
    Extension,
    body::Body,
    extract::ConnectInfo,
    http::{Request, StatusCode},
};
use std::net::SocketAddr;
use tower::ServiceExt;
use vw_api_transport::TenantScope;

#[tokio::test]
async fn model_connection_snowflake_oauth_requires_local_browser() {
    let home = tempfile::tempdir().unwrap();
    let database = agent_database::GlobalDatabase::for_home(home.path()).unwrap();
    let app = crate::gateway::api::handlers::provider::router::<()>()
        .layer(Extension(TenantScope::default()))
        .layer(Extension(database))
        .layer(Extension(ConnectInfo(SocketAddr::from(([192, 0, 2, 1], 4343)))));
    let response = app
        .oneshot(
            Request::post("/provider/connections")
                .header("content-type", "application/json")
                .header("x-directory", home.path().to_str().unwrap())
                .body(Body::from(
                    r#"{"provider_id":"snowflake-cortex","method_id":"snowflake-browser","input":{"account":"fixture"}} "#,
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::CONFLICT);
}

pub(super) mod integration {
    use super::*;
    use axum::{Json, Router, body::to_bytes, response::IntoResponse};
    use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
    use model_transport::{
        ConnectionRelayIdentity, RelayIdentity, provider_transport::ProviderTransport,
    };
    use model_types::{ProviderConnectResult, ProviderConnectionFlow, ProviderConnectionMethod};
    use serde_json::{Value, json};
    use sha2::{Digest, Sha256};
    use std::{collections::BTreeMap, time::Duration};
    use tokio_util::{sync::CancellationToken, task::AbortOnDropHandle};
    use url::Url;
    use vw_api_transport::id::UserId;

    const TEST: &str = "model_connection_snowflake_oauth_gateway_scopes_refresh_and_stream";
    const CHILD: &str = "SHIJU_SNOWFLAKE_TEST_CHILD";
    const MODELS: [&str; 3] = ["role-one-model", "role-two-model", "other-account-model"];

    fn tenant(name: &str) -> TenantScope {
        TenantScope::new("platform", "company").unwrap().with_user_id(UserId::new(name).unwrap())
    }

    use super::super::end_to_end_tests::Gateway;

    async fn gateway(
        gateway: &Gateway,
        verb: &str,
        path: &str,
        body: Value,
    ) -> (StatusCode, String) {
        let response = gateway.send(verb.parse().unwrap(), path).json(&body).send().await.unwrap();
        let status = response.status();
        (status, response.text().await.unwrap())
    }

    async fn connect(user: &Gateway, account: &str, role: Option<&str>) -> (StatusCode, String) {
        gateway(
            user,
            "POST",
            "/provider/connections",
            json!({
                "provider_id":"snowflake-cortex",
                "method_id":"snowflake-browser",
                "input":{"account":account,"role":role}
            }),
        )
        .await
    }

    async fn login(
        user: &Gateway,
        other: &Gateway,
        account: &str,
        role: Option<&str>,
        scope: &str,
        outcome: &str,
    ) -> Result<String, String> {
        let (status, result) = connect(user, account, role).await;
        assert_eq!(status, StatusCode::OK, "{result}");
        let ProviderConnectResult::Pending {
            flow: ProviderConnectionFlow::Pending { flow_id, .. },
            challenge: Some(challenge),
        } = serde_json::from_str(&result).unwrap()
        else {
            panic!("expected pending browser login")
        };
        let authorization = Url::parse(&challenge.verification_url).unwrap();
        assert_eq!(authorization.path(), "/oauth/authorize");
        let params: BTreeMap<_, _> = authorization.query_pairs().into_owned().collect();
        assert_eq!(params["client_id"], format!("{account}-client"));
        assert_eq!(params["code_challenge_method"], "S256");
        assert_eq!(params["scope"], scope);
        let path = format!("/provider/connections/flows/snowflake-browser/{flow_id}");
        for verb in ["GET", "DELETE"] {
            assert_eq!(
                gateway(other, verb, &path, Value::Null).await.0,
                StatusCode::NOT_FOUND
            );
        }
        let client = reqwest::Client::new();
        let callback = Url::parse(&params["redirect_uri"]).unwrap();
        let call = |state: &str, issuer: &str| {
            let mut uri = callback.clone();
            uri.query_pairs_mut().extend_pairs([
                ("state", state),
                ("iss", issuer),
                ("code", &format!("{outcome}.{}", params["code_challenge"])),
            ]);
            client.get(uri).send()
        };
        let issuer = authorization.origin().ascii_serialization();
        assert_eq!(
            call("incorrect-state", &issuer).await.unwrap().status(),
            StatusCode::BAD_REQUEST
        );
        assert_eq!(
            call(&params["state"], "https://wrong.example").await.unwrap().status(),
            StatusCode::BAD_REQUEST
        );
        assert_eq!(call(&params["state"], &issuer).await.unwrap().status(), StatusCode::OK);
        tokio::time::timeout(Duration::from_secs(5), async {
            loop {
                let (status, body) = gateway(user, "GET", &path, Value::Null).await;
                if status != StatusCode::OK {
                    assert_eq!(status, StatusCode::UNAUTHORIZED);
                    return Err(body);
                }
                match serde_json::from_str(&body).unwrap() {
                    ProviderConnectionFlow::Pending { .. } => {
                        tokio::time::sleep(Duration::from_millis(25)).await
                    }
                    ProviderConnectionFlow::Connected { connection } => {
                        assert!(!body.contains("fixture-secret"));
                        return Ok(connection.connection_id);
                    }
                    other => panic!("unexpected OAuth flow {other:?}"),
                }
            }
        })
        .await
        .unwrap()
    }

    async fn upstream(req: Request<Body>, account: &'static str) -> axum::response::Response {
        let (parts, body) = req.into_parts();
        let auth = parts.headers["authorization"].to_str().unwrap();
        match parts.uri.path() {
            "/oauth/token-request" => {
                use base64::engine::general_purpose::STANDARD;
                let expected = format!("{account}-client:fixture-secret%3A%2B");
                assert_eq!(auth, format!("Basic {}", STANDARD.encode(expected)));
                let body = to_bytes(body, 32768).await.unwrap();
                let form: BTreeMap<_, _> =
                    url::form_urlencoded::parse(&body).into_owned().collect();
                if form["grant_type"] == "refresh_token" {
                    if form["refresh_token"] == "rejected-refresh-fixture-secret" {
                        return (StatusCode::BAD_REQUEST, "rejected-refresh-fixture-secret")
                            .into_response();
                    }
                    assert_eq!(account, "account-one");
                    assert_eq!(form["refresh_token"], "role-one-model-refresh-fixture-secret");
                    return Json(json!({
                        "token_type":"Bearer","access_token":"role-one-model-access-fixture-secret",
                        "refresh_token":"role-one-model-rotated-fixture-secret","expires_in":600
                    }))
                    .into_response();
                }
                assert_eq!(form["grant_type"], "authorization_code");
                let (model, challenge) = form["code"].split_once('.').unwrap();
                assert_eq!(
                    URL_SAFE_NO_PAD.encode(Sha256::digest(form["code_verifier"].as_bytes())),
                    challenge
                );
                assert!(form["redirect_uri"].ends_with("/oauth/snowflake/callback"));
                if model == "bad-code" {
                    return (StatusCode::BAD_REQUEST, "echoed-code-fixture-secret").into_response();
                }
                let valid = match account {
                    "account-one" => [MODELS[0], MODELS[1], "rejected"].contains(&model),
                    _ => model == MODELS[2],
                };
                assert!(valid);
                let expires = if [MODELS[0], "rejected"].contains(&model) { 1 } else { 600 };
                Json(json!({
                    "token_type":"Bearer",
                    "access_token": format!("{model}-{}-fixture-secret", if expires == 1 { "expired" } else { "access" }),
                    "refresh_token": format!("{model}-refresh-fixture-secret"),
                    "username": "fixture-user",
                    "expires_in":expires
                })).into_response()
            }
            "/api/v2/cortex/models" | "/api/v2/cortex/v1/chat/completions" => {
                let model = auth
                    .strip_prefix("Bearer ")
                    .unwrap()
                    .strip_suffix("-access-fixture-secret")
                    .unwrap();
                assert_eq!(parts.headers["x-snowflake-authorization-token-type"], "OAUTH");
                if account == "account-one" {
                    assert!(MODELS[..2].contains(&model));
                } else {
                    assert_eq!(model, MODELS[2]);
                }
                if parts.uri.path().ends_with("/models") {
                    return Json(json!({"models":[model]})).into_response();
                }
                let body: Value =
                    serde_json::from_slice(&to_bytes(body, 32768).await.unwrap()).unwrap();
                assert_eq!(body["model"], model);
                assert_eq!(body["stream"], true);
                assert_eq!(body["max_completion_tokens"], 32);
                assert!(body.get("max_tokens").is_none());
                (
                    [("content-type", "text/event-stream")],
                    format!("data: {{\"id\":\"fixture\",\"object\":\"chat.completion.chunk\",\"model\":\"{model}\",\"choices\":[{{\"index\":0,\"delta\":{{\"content\":\"fixture-response\"}},\"finish_reason\":null}}]}}\n\ndata: {{\"choices\":[{{\"index\":0,\"delta\":{{}},\"finish_reason\":\"stop\"}}]}}\n\ndata: [DONE]\n\n"),
                ).into_response()
            }
            path => panic!("unexpected fixture request {path}"),
        }
    }

    async fn start_upstream(account: &'static str) -> AbortOnDropHandle<()> {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        super::super::snowflake_oauth::FIXTURES
            .lock()
            .unwrap()
            .insert(account.into(), Url::parse(&format!("http://{address}/")).unwrap());
        let app = Router::new().fallback(move |req| upstream(req, account));
        AbortOnDropHandle::new(tokio::spawn(
            async move { axum::serve(listener, app).await.unwrap() },
        ))
    }

    async fn isolated_fixture() {
        let home = tempfile::tempdir().unwrap();
        let root = home.path();
        let catalog = root.join("models.json");
        let models: serde_json::Map<String, Value> = MODELS
            .into_iter()
            .map(|model| {
                (
                    model.into(),
                    json!({"id":model,"name":model,"limit":{"context":4096,"output":1024},
                "modalities":{"input":["text"],"output":["text"]}}),
                )
            })
            .collect();
        std::fs::write(&catalog, json!({"snowflake-cortex":{"id":"snowflake-cortex",
            "name":"Snowflake Cortex", "env":[], "npm":"@ai-sdk/openai-compatible", "models":models
        }}).to_string()).unwrap();
        let callbacks = ["account-one", "account-two"].map(|account| {
            let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
            (account, listener)
        });
        let registrations: serde_json::Map<String, Value> = callbacks
            .iter()
            .map(|(account, listener)| {
                (
                    (*account).into(),
                    json!({
                        "client_id":format!("{account}-client"),"client_secret":"fixture-secret:+",
                        "callback_port":listener.local_addr().unwrap().port()
                    }),
                )
            })
            .collect();
        drop(callbacks);
        let output = super::super::end_to_end_tests::run_fixture(
                tokio::process::Command::new(std::env::current_exe().unwrap())
                .args([TEST, "--nocapture"])
                .env_clear()
                .env("HOME", root)
                .env("TMPDIR", root)
                .env("NO_PROXY", "127.0.0.1,localhost")
                .env("VIBEWINDOW_TEST_ROOT", root)
                .env("VIBEWINDOW_CONFIG_DIR", root.join("config"))
                .env("VIBEWINDOW_MODELS_PATH", catalog)
                .env("VIBEWINDOW_DISABLE_MODELS_FETCH", "1")
                .env("SHIJU_SNOWFLAKE_OAUTH_REGISTRATIONS", json!(registrations).to_string())
                .env(CHILD, "1")
                .current_dir(root),
                root,
                Duration::from_secs(90),
            ).await;
        assert!(
            output.status.success() && String::from_utf8_lossy(&output.stdout).contains("1 passed"),
            "{}\n{}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        );
    }

    #[cfg_attr(test, tokio::test)]
    pub async fn model_connection_snowflake_oauth_gateway_scopes_refresh_and_stream() {
        if std::env::var_os(CHILD).is_none() {
            isolated_fixture().await;
            return;
        }
        let _upstream = [start_upstream("account-one").await, start_upstream("account-two").await];
        let user = tenant("snowflake-user");
        let keys = [
            ("snowflake-user", "fixture-gateway-owner"),
            ("other-user", "fixture-gateway-other"),
        ];
        let credentials = keys.map(|(user, key)| config_gateway::GatewaySkey {
            enabled: true,
            skey: None,
            skey_hash: gateway_pairing::pairing::hash_skey(key),
            masked_skey: String::new(),
            name: String::new(),
            expires_at: None,
            user_id: Some(user.into()),
        });
        crate::config::replace_gateway_skeys_for_tenant(&user, &credentials).await.unwrap();
        let server = Gateway::start(user.clone()).await;
        let gateway_user = server.with_user(keys[0]);
        let gateway_other = server.with_user(keys[1]);
        let (_, methods) =
            gateway(&gateway_user, "GET", "/provider/connection-methods", Value::Null).await;
        let method = serde_json::from_str::<Vec<ProviderConnectionMethod>>(&methods)
            .unwrap()
            .into_iter()
            .find(|method| method.method_id == "snowflake-browser")
            .unwrap();
        assert!(method.required_fields.iter().any(|field| field.id == "role" && field.optional));
        assert!(
            method
                .trusted_login_url("https://account-one.snowflakecomputing.com/oauth/authorize")
                .is_some()
        );
        assert!(
            method
                .trusted_login_url("https://unregistered.snowflakecomputing.com/oauth/authorize")
                .is_none()
        );
        assert_eq!(connect(&gateway_user, "unregistered", None).await.0, StatusCode::FORBIDDEN);
        assert_eq!(
            connect(&gateway_user, "https://account-one.snowflakecomputing.com@other.com", None)
                .await
                .0,
            StatusCode::BAD_REQUEST
        );
        let error =
            login(&gateway_user, &gateway_other, "account-one", None, "refresh_token", "bad-code").await.unwrap_err();
        assert!(!error.contains("fixture-secret"));
        let mut previous = None;
        for (position, (account, role, scope)) in [
            ("account-one", Some("READ"), "refresh_token session:role:READ"),
            (
                "account-one",
                Some("Write Models"),
                "refresh_token session:role-encoded:Write%20Models",
            ),
            ("account-two", None, "refresh_token"),
        ]
        .into_iter()
        .enumerate()
        {
            let id = login(&gateway_user, &gateway_other, account, role, scope, MODELS[position]).await.unwrap();
            let path = format!("/provider/connections/{id}/select");
            assert_eq!(
                gateway(&gateway_other, "POST", &path, Value::Null).await.0,
                StatusCode::NOT_FOUND
            );
            assert_eq!(gateway(&gateway_user, "POST", &path, Value::Null).await.0, StatusCode::OK);
            previous = with_project(user.clone(), move || async move {
                let directory = agent_project::instance::directory();
                if let Some(previous) = previous {
                    assert!(matches!(
                        super::super::relay::credential(&previous, directory.clone()).await,
                        Err(StatusCode::CONFLICT)
                    ));
                }
                let catalog = crate::provider::provider::list().await.unwrap();
                let provider = &catalog["snowflake-cortex"];
                // Available only through the current Snowflake role and account.
                assert_eq!(provider.models.len(), 1);
                let model_id = MODELS[position];
                assert!(provider.models.contains_key(model_id));
                let model = crate::provider::provider::get_model_for_connection(
                    "snowflake-cortex",
                    model_id,
                    &id,
                )
                .await
                .unwrap();
                let connection = model.connection().unwrap();
                let binding = ConnectionRelayIdentity {
                    relay: RelayIdentity {
                        tenant: tenant("snowflake-user"),
                        project: "fixture".into(),
                        session: "fixture-session".into(),
                        provider: "snowflake-cortex".into(),
                        model: model_id.into(),
                        generation: 0,
                    },
                    connection_id: connection.id.clone(),
                    revision: connection.revision.clone(),
                };
                let credential =
                    super::super::relay::credential(&binding, directory).await.unwrap();
                let response = ProviderTransport::new()
                    .unwrap()
                    .execute_bound(
                        &binding,
                        &model,
                        &credential,
                        "/v1/chat/completions",
                        json!({"model":model_id,"messages":[{"role":"user","content":"hello"}],
                           "max_tokens":32,"stream":true})
                        .to_string()
                        .as_bytes(),
                        CancellationToken::new(),
                    )
                    .await
                    .unwrap();
                assert_eq!(response.headers()["content-type"], "text/event-stream");
                let output = to_bytes(response.into_body(), 32768).await.unwrap();
                assert!(String::from_utf8_lossy(&output).contains("fixture-response"));
                Some(binding)
            })
            .await;
        }
        let id = login(
            &gateway_user,
            &gateway_other,
            "account-one",
            Some("EXPIRED"),
            "refresh_token session:role:EXPIRED",
            "rejected",
        )
        .await
        .unwrap();
        assert_eq!(
            gateway(
                &gateway_user,
                "POST",
                &format!("/provider/connections/{id}/select"),
                Value::Null
            )
            .await
            .0,
            StatusCode::OK
        );
        with_project(user, move || async move {
            let catalog = crate::provider::provider::list().await.unwrap();
            assert!(
                catalog.get("snowflake-cortex").is_none_or(|provider| provider.models.is_empty())
            );
        })
        .await;
    }

    async fn with_project<T, F, Fut>(user: TenantScope, action: F) -> T
    where
        T: Send + 'static,
        F: FnOnce() -> Fut + Send + 'static,
        Fut: Future<Output = T> + Send + 'static,
    {
        crate::session::ui_store::with_tenant_scope(
            user,
            agent_project::instance::provide(std::env::current_dir().unwrap(), None, move || {
                Box::pin(action())
            }),
        )
        .await
        .unwrap()
    }
}

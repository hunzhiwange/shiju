use super::*;

#[test]
fn model_connection_bedrock_profile_registers_host_identity_separately_from_keys() {
    let home = tempfile::tempdir().unwrap();
    let database = GlobalDatabase::for_home(home.path()).unwrap();
    let store = ConnectionStore::new(database.clone(), home.path()).unwrap();
    let mut registry = Registry {
        context: ConnectionContext {
            tenant: vw_api_transport::TenantScope::default(),
            directory: home.path().to_string_lossy().into_owned(),
            headers: Default::default(),
            database: None,
            browser_on_gateway_host: true,
        },
        database,
        store,
        providers: vec!["amazon-bedrock".into()],
    };
    agent_env::provide_with([("AWS_REGION".into(), "us-west-2".into())].into(), || {
        let method = Method::resolve("bedrock-aws-profile").expect("AWS host profile method");
        assert_eq!(method.kind, ProviderConnectionKind::Local);
        assert!(!registry.methods().iter().any(|method| {
            method.provider_id == "amazon-bedrock" && method.method_id == "environment-key"
        }));
        registry.context.tenant = registry
            .context
            .tenant
            .clone()
            .with_user_id(vw_api_transport::UserId::new("other-user").unwrap());
        assert!((method.available)(&registry).is_empty());
    });
}

#[test]
fn model_connection_bedrock_profile_signs_regional_runtime_and_session_token() {
    let payload = br#"{"model":"openai.gpt-oss-120b-1:0","stream":false}"#;
    let date = "2026-01-01T00:00:00Z".parse().unwrap();
    let request = bedrock_profile::fixture_signed_request(payload.to_vec(), date);
    assert_eq!(request.headers()["x-amz-security-token"], "fixture-token");
    assert_eq!(request.headers()["x-amz-date"], "20260101T000000Z");
    assert_eq!(
        request.headers()["authorization"],
        "AWS4-HMAC-SHA256 Credential=fixture-key/20260101/us-west-2/bedrock/aws4_request, SignedHeaders=host;x-amz-content-sha256;x-amz-date;x-amz-security-token, Signature=45b8f1aa34f8b674af68f22a75b4de94f6c83c80d7d2d7ecd66b508cff8fdde7",
    );
    assert_eq!(request.body().unwrap().as_bytes(), Some(payload.as_slice()));
}

#[cfg(unix)]
#[tokio::test]
async fn model_connection_bedrock_profile_gateway_routes_profile_and_rejects_cross_user() {
    use axum::{
        Extension,
        body::{Body, to_bytes},
        http::{Request, header},
    };
    use bedrock_profile::{METHOD_ID, PROVIDER, UPSTREAM_FIXTURE};
    use model_transport::{ConnectionRelayIdentity, RelayIdentity};
    use serde_json::{Value, json};
    use std::{os::unix::fs::PermissionsExt, time::Duration};
    use tokio_util::sync::CancellationToken;
    use tower::ServiceExt;
    use vw_api_transport::{DEFAULT_USER_ID, TenantScope, USER_ID_HEADER, UserId};

    const CHILD: &str = "SHIJU_BEDROCK_PROFILE_TEST_CHILD";
    const TEST: &str =
        "model_connection_bedrock_profile_gateway_routes_profile_and_rejects_cross_user";
    const OTHER_GATEWAY_KEY: &str = "fixture-other-gateway-key";
    const MODEL: &str = "openai.gpt-oss-120b-1:0";
    const PROFILE: &str =
        "arn:aws:bedrock:us-west-2:123456789012:application-inference-profile/fixture";

    if std::env::var_os(CHILD).is_none() {
        let home = tempfile::tempdir().unwrap();
        let bin = home.path().join("bin");
        std::fs::create_dir(&bin).unwrap();
        let aws = bin.join("aws");
        std::fs::write(&aws, r#"#!/bin/sh
case "$1 $2" in
  'configure export-credentials')
    case " $* " in *' --profile=fixture-profile '* ) ;; *) exit 8 ;; esac
    case " $* " in *' --region us-west-2 '* ) ;; *) exit 9 ;; esac
    expiry=2099-01-01T00:00:00Z
    if [ -f "$HOME/expired" ]; then expiry=2000-01-01T00:00:00Z; fi
    printf '{"Version":1,"AccessKeyId":"fixture-key","SecretAccessKey":"fixture-secret","SessionToken":"fixture-token","Expiration":"%s"}' "$expiry"
    ;;
  'sts get-caller-identity')
    [ "$AWS_ACCESS_KEY_ID" = fixture-key ] && [ "$AWS_SESSION_TOKEN" = fixture-token ] || exit 7
    role=fixture-role
    if [ -f "$HOME/identity-changed" ]; then role=other-role; fi
    printf '{"UserId":"%s:rotated-session","Arn":"arn:aws:sts::123456789012:assumed-role/fixture-role/rotated-session"}' "$role"
    ;;
  *) exit 6 ;;
esac
"#).unwrap();
        std::fs::set_permissions(aws, std::fs::Permissions::from_mode(0o700)).unwrap();

        let path = std::env::join_paths(
            std::iter::once(bin)
                .chain(std::env::split_paths(&std::env::var_os("PATH").unwrap_or_default())),
        )
        .unwrap();
        let module = module_path!().split_once("::").unwrap().1;
        let output = tokio::time::timeout(
            Duration::from_secs(90),
            tokio::process::Command::new(std::env::current_exe().unwrap())
                .args(["--exact", &format!("{module}::{TEST}"), "--nocapture"])
                .env_clear()
                .env("PATH", path)
                .env("HOME", home.path())
                .env("TMPDIR", home.path())
                .env("AWS_PROFILE", "fixture-profile")
                .env("AWS_REGION", "us-west-2")
                .env("VIBEWINDOW_TEST_ROOT", home.path())
                .env("VIBEWINDOW_CONFIG_DIR", home.path().join("config"))
                .env("VIBEWINDOW_DISABLE_MODELS_FETCH", "1")
                .env(CHILD, "1")
                .current_dir(home.path())
                .kill_on_drop(true)
                .output(),
        )
        .await
        .expect("isolated Bedrock test timed out")
        .unwrap();
        let stdout = String::from_utf8_lossy(&output.stdout);
        assert!(
            output.status.success() && stdout.contains("1 passed"),
            "{stdout}\n{}",
            String::from_utf8_lossy(&output.stderr)
        );
        return;
    }

    fn upstream(request: reqwest::Request) -> reqwest::Response {
        let auth = request.headers()["authorization"].to_str().unwrap();
        assert!(auth.contains("/us-west-2/bedrock/aws4_request"));
        assert_eq!(request.headers()["x-amz-security-token"], "fixture-token");
        let data = match (
            request.url().host_str().unwrap(),
            request.url().path(),
            request.url().query(),
        ) {
            ("bedrock.us-west-2.amazonaws.com", "/foundation-models", None) => {
                assert_eq!(request.method(), "GET");
                json!({"modelSummaries":[
                    {"modelId": MODEL, "inferenceTypesSupported": ["ON_DEMAND"]},
                    {"modelId": "unsupported.by-chat", "inferenceTypesSupported": ["ON_DEMAND"]}
                ]})
            }
            ("bedrock.us-west-2.amazonaws.com", "/inference-profiles", None) => {
                json!({"inferenceProfileSummaries": [], "nextToken": "fixture +/~*"})
            }
            (
                "bedrock.us-west-2.amazonaws.com",
                "/inference-profiles",
                Some("nextToken=fixture%20%2B%2F~%2A"),
            ) => {
                json!({"inferenceProfileSummaries": [{
                    "inferenceProfileArn": PROFILE,
                    "inferenceProfileId": "fixture",
                    "status": "ACTIVE",
                    "type": "APPLICATION",
                    "models": [{"modelArn": format!("arn:aws:bedrock:us-west-2::foundation-model/{MODEL}")}]
                }]})
            }
            ("bedrock-runtime.us-west-2.amazonaws.com", "/openai/v1/chat/completions", None) => {
                assert_eq!(request.method(), "POST");
                let input: Value =
                    serde_json::from_slice(request.body().unwrap().as_bytes().unwrap()).unwrap();
                assert_eq!(input["model"], PROFILE);
                assert_eq!(input["messages"][0]["content"], "verify profile");
                json!({"choices":[{"message":{"role":"assistant","content":"signed profile"}}]})
            }
            other => panic!("unexpected AWS operation {other:?}"),
        };
        axum::http::Response::builder()
            .header(header::CONTENT_TYPE, "application/json")
            .body(data.to_string())
            .unwrap()
            .into()
    }

    async fn gateway(
        tenant: TenantScope,
        method: &str,
        path: &str,
        body: Value,
    ) -> (StatusCode, String) {
        let mut request = Request::builder()
            .method(method)
            .uri(path)
            .header(header::CONTENT_TYPE, "application/json");
        if tenant.user_id().as_ref() != DEFAULT_USER_ID {
            request = request
                .header(USER_ID_HEADER, tenant.user_id().as_ref())
                .header(header::AUTHORIZATION, format!("Bearer {OTHER_GATEWAY_KEY}"));
        }
        let response = crate::gateway::api::handlers::provider::router()
            .layer(Extension(tenant))
            .layer(Extension(axum::extract::ConnectInfo(std::net::SocketAddr::from((
                [127, 0, 0, 1],
                12345,
            )))))
            .oneshot(request.body(Body::from(body.to_string())).unwrap())
            .await
            .unwrap();
        let status = response.status();
        let body = to_bytes(response.into_body(), 1024 * 1024).await.unwrap();
        (status, String::from_utf8(body.to_vec()).unwrap())
    }

    let tenant = TenantScope::default();
    let other = tenant.clone().with_user_id(UserId::new("other-user").unwrap());
    let directory = std::env::current_dir().unwrap();
    crate::session::ui_store::with_tenant_scope(
        tenant.clone(),
        agent_project::instance::provide(directory.clone(), None, move || Box::pin(
            UPSTREAM_FIXTURE.scope(upstream, async move {
                crate::config::replace_gateway_skeys_for_tenant(
                    &tenant,
                    &[config_gateway::GatewaySkey {
                        enabled: true,
                        skey: None,
                        skey_hash: gateway_pairing::pairing::hash_skey(OTHER_GATEWAY_KEY),
                        masked_skey: String::new(),
                        name: "bedrock other user fixture".into(),
                        expires_at: None,
                        user_id: Some(other.user_id().as_ref().to_owned()),
                    }],
                ).await.unwrap();
                let (status, methods) = gateway(tenant.clone(), "GET", "/provider/connection-methods", Value::Null).await;
                assert_eq!(status, StatusCode::OK);
                assert!(methods.contains(METHOD_ID));

                let connect = |input| json!({"provider_id": PROVIDER, "method_id": METHOD_ID, "input": input});
                let (status, _) = gateway(tenant.clone(), "POST", "/provider/connections",
                    connect(json!({"profile": "not-delegated"}))).await;
                assert_eq!(status, StatusCode::FORBIDDEN);
                let (status, _) = gateway(other.clone(), "POST", "/provider/connections",
                    connect(json!({}))).await;
                assert_eq!(status, StatusCode::FORBIDDEN);
                let (status, body) = gateway(tenant.clone(), "POST", "/provider/connections",
                    connect(json!({"profile": "fixture-profile"}))).await;
                assert!(status.is_success(), "{status}: {body}");
                assert!(!body.contains("fixture-profile") && !body.contains("fixture-key") && !body.contains("fixture-secret"));
                let ProviderConnectResult::Connected { connection } = serde_json::from_str(&body).unwrap()
                else { panic!("expected connection") };
                let select = format!("/provider/connections/{}/select", connection.connection_id);
                let (status, _) = gateway(other.clone(), "POST", &select, Value::Null).await;
                assert_eq!(status, StatusCode::NOT_FOUND);
                let (status, body) = gateway(tenant.clone(), "POST", &select, Value::Null).await;
                assert!(status.is_success(), "{status}: {body}");

                crate::config::update_global_for_tenant(
                    &tenant,
                    json!({"providers": {(PROVIDER): {"api": "https://untrusted.invalid/v1"}}}),
                ).await.unwrap();

                use crate::provider::provider;
                provider::list().await.unwrap();
                let model = provider::get_model_for_connection(PROVIDER, PROFILE, &connection.connection_id).await.unwrap();
                assert_eq!(model.api.id, PROFILE);
                assert_eq!(model.api.url, "https://bedrock-runtime.us-west-2.amazonaws.com/openai/v1/chat/completions");
                assert!(provider::get_model_for_connection(PROVIDER, MODEL, &connection.connection_id).await.is_ok());
                assert!(provider::get_model_for_connection(PROVIDER, "unsupported.by-chat", &connection.connection_id).await.is_err());

                let selection = model.connection().unwrap();
                let binding = ConnectionRelayIdentity {
                    relay: RelayIdentity { tenant, project: agent_project::instance::project().unwrap().id.clone(), session: "fixture-session".into(),
                        provider: PROVIDER.into(), model: model.id.clone(), generation: 0 },
                    connection_id: selection.id.clone(),
                    revision: selection.revision.clone(),
                };
                let run = |binding: ConnectionRelayIdentity| {
                    let directory = directory.to_string_lossy().into_owned();
                    let model = &model;
                    async move { bedrock_profile::relay(
                    &binding, directory, model,
                    crate::model_relay::RelayRequest { path: "/v1/chat/completions",
                        body: serde_json::to_vec(&json!({"model": model.id, "messages": [
                            {"role":"user","content":"verify profile"}
                        ]})).unwrap().into() },
                    CancellationToken::new(),
                    ).await }
                };
                let response = run(binding.clone()).await.unwrap();
                assert_eq!(response.status(), StatusCode::OK);
                let result = to_bytes(response.into_body(), 8192).await.unwrap();
                assert!(std::str::from_utf8(&result).unwrap().contains("signed profile"));

                std::fs::write(directory.join("identity-changed"), "").unwrap();
                let response = run(binding.clone()).await.unwrap();
                assert_eq!(response.status(), StatusCode::CONFLICT);
                std::fs::remove_file(directory.join("identity-changed")).unwrap();
                std::fs::write(directory.join("expired"), "").unwrap();
                let (status, body) = gateway(binding.relay.tenant.clone(), "POST", &select, Value::Null).await;
                assert_eq!(status, StatusCode::UNAUTHORIZED);
                assert!(body.contains("aws sso login"));
                let response = run(binding.clone()).await.unwrap();
                assert_eq!(response.status(), StatusCode::UNAUTHORIZED);
                let error = to_bytes(response.into_body(), 8192).await.unwrap();
                assert!(std::str::from_utf8(&error).unwrap().contains("aws sso login"));

                let mut other_binding = binding.clone();
                other_binding.relay.tenant = other;
                assert_eq!(run(other_binding).await.unwrap_err(), StatusCode::FORBIDDEN);
            })
        )),
    ).await.unwrap();
}

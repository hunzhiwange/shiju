use super::*;

#[test]
fn model_connection_vertex_adc_registers_project_location_without_secret_fields() {
    let method = Method::resolve("vertex-adc").expect("Vertex ADC gateway connection method");
    assert_eq!(method.kind, ProviderConnectionKind::Local);
    assert_eq!(
        method.fields,
        &[("project", "Google Cloud project", false), ("location", "Vertex location", false)]
    );
}

#[cfg(unix)]
pub(super) mod integration {
    use std::{os::unix::fs::PermissionsExt, path::Path, time::Duration};

    use axum::{
        Extension, Json, Router,
        body::{Body, to_bytes},
        extract::OriginalUri,
        http::{HeaderMap, Request},
        response::{IntoResponse, Response},
    };
    use model_transport::{
        ConnectionRelayIdentity, RelayIdentity, provider_transport::ProviderTransport,
    };
    use serde_json::{Value, json};
    use tokio_util::{sync::CancellationToken, task::AbortOnDropHandle};
    use tower::ServiceExt;
    use vw_api_transport::{TenantScope, id::UserId};

    use super::*;

    const TEST: &str = "model_connection_vertex_adc_gateway_identity_permissions_and_protocols";
    const CHILD: &str = "SHIJU_VERTEX_ADC_TEST_CHILD";
    const USER: &str = "vertex-user";
    const PROJECT: &str = "vertex-project";
    const ACCOUNT: &str = "gateway@vertex-project.iam.gserviceaccount.com";
    const GEMINI: &str = "gemini-fixture";
    const CLAUDE: &str = "claude-fixture@20250514";
    const CHAT: &str = "openai/gpt-fixture-maas";

    fn scope(user: &str) -> TenantScope {
        TenantScope::new("platform", "company").unwrap().with_user_id(UserId::new(user).unwrap())
    }

    async fn gateway(
        tenant: TenantScope,
        method: &str,
        path: &str,
        body: Value,
    ) -> (StatusCode, String) {
        let mut request =
            Request::builder().method(method).uri(path).header("content-type", "application/json");
        if tenant.user_id().as_ref() != DEFAULT_USER_ID {
            request =
                request.header(vw_api_transport::USER_ID_HEADER, tenant.user_id().as_ref()).header(
                    "authorization",
                    format!("Bearer fixture-vertex-{}", tenant.user_id().as_ref()),
                );
        }
        let response = crate::gateway::api::handlers::provider::router()
            .layer(Extension(tenant))
            .oneshot(request.body(Body::from(body.to_string())).unwrap())
            .await
            .unwrap();
        let status = response.status();
        let bytes = to_bytes(response.into_body(), 32 * 1024).await.unwrap();
        (status, String::from_utf8(bytes.to_vec()).unwrap())
    }

    async fn connect(tenant: TenantScope, project: &str, location: &str) -> (StatusCode, String) {
        gateway(tenant, "POST", "/provider/connections", json!({
            "provider_id":"google-vertex","method_id":"vertex-adc","input":{"project":project,"location":location}
        })).await
    }

    async fn fixture_process(root: &Path) {
        let gcloud = root.join("gcloud");
        std::fs::write(&gcloud, "#!/bin/sh\n[ \"$1 $2 $3\" = 'auth application-default print-access-token' ] || exit 1\n[ ! -f signed-out ] || exit 1\nprintf 'fixture-host-adc\\n'\n").unwrap();
        std::fs::set_permissions(&gcloud, std::fs::Permissions::from_mode(0o700)).unwrap();
        let model = |id, npm| {
            json!({
                "id":id,"name":id,"limit":{"context":4096,"output":1024},"tool_call":true,
                "provider":{"npm":npm},"modalities":{"input":["text"],"output":["text"]}
            })
        };
        let catalog = root.join("models.json");
        std::fs::write(
            &catalog,
            json!({"google-vertex":{"id":"google-vertex","name":"Vertex",
            "env":["GOOGLE_CLOUD_PROJECT","GOOGLE_APPLICATION_CREDENTIALS"],
            "npm":"@ai-sdk/google-vertex","models":{
                (GEMINI):model(GEMINI, "@ai-sdk/google-vertex"),
                (CLAUDE):model(CLAUDE, "@ai-sdk/google-vertex/anthropic"),
                (CHAT):model(CHAT, "@ai-sdk/openai-compatible")
            }}})
            .to_string(),
        )
        .unwrap();
        let grants = ["us-central1", "global"].map(|location| {
            json!({
                "platform_id":"platform", "company_id":"company","user_id":USER,"project":PROJECT,
                "location":location,"service_account":ACCOUNT,"models":[GEMINI, CLAUDE, CHAT]
            })
        });
        let mut grants = grants.to_vec();
        let mut denied = grants[0].clone();
        denied["project"] = "denied-project".into();
        grants.push(denied);
        let output = tokio::time::timeout(
            Duration::from_secs(90),
            tokio::process::Command::new(std::env::current_exe().unwrap())
                .args([TEST, "--nocapture"])
                .env_clear()
                .env("PATH", root)
                .env("HOME", root)
                .env("TMPDIR", root)
                .env("NO_PROXY", "127.0.0.1,localhost")
                .env("VIBEWINDOW_TEST_ROOT", root)
                .env("VIBEWINDOW_CONFIG_DIR", root.join("config"))
                .env("VIBEWINDOW_MODELS_PATH", &catalog)
                .env("VIBEWINDOW_DISABLE_MODELS_FETCH", "1")
                .env("GOOGLE_CLOUD_PROJECT", PROJECT)
                .env("GOOGLE_APPLICATION_CREDENTIALS", root.join("private-adc.json"))
                .env("SHIJU_VERTEX_ADC_GRANTS", json!(grants).to_string())
                .env(CHILD, "1")
                .current_dir(root)
                .kill_on_drop(true)
                .output(),
        )
        .await
        .expect("isolated Vertex test timed out")
        .unwrap();
        assert!(
            output.status.success() && String::from_utf8_lossy(&output.stdout).contains("1 passed"),
            "{}\n{}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        );
    }

    #[cfg_attr(test, tokio::test)]
    pub async fn model_connection_vertex_adc_gateway_identity_permissions_and_protocols() {
        if std::env::var_os(CHILD).is_none() {
            fixture_process(tempfile::tempdir().unwrap().path()).await;
            return;
        }
        let tenant = scope(USER);
        let credentials = [USER, "other-user"].map(|user| config_gateway::GatewaySkey {
            enabled: true,
            skey: None,
            skey_hash: gateway_pairing::pairing::hash_skey(&format!("fixture-vertex-{user}")),
            masked_skey: String::new(),
            name: String::new(),
            expires_at: None,
            user_id: Some(user.into()),
        });
        let foreign = TenantScope::new("platform", "other-company").unwrap();
        for owner in [&tenant, &foreign] {
            crate::config::replace_gateway_skeys_for_tenant(owner, &credentials).await.unwrap();
        }
        let directory = std::env::current_dir().unwrap();
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        let upstream = Router::new().fallback(upstream);
        let _upstream = AbortOnDropHandle::new(tokio::spawn(async move {
            axum::serve(listener, upstream).await.unwrap();
        }));

        model_transport::vertex::with_loopback(address, async {
            let (_, methods) =
                gateway(tenant.clone(), "GET", "/provider/connection-methods", Value::Null).await;
            let methods: Vec<ProviderConnectionMethod> = serde_json::from_str(&methods).unwrap();
            assert!(
                methods
                    .iter()
                    .any(|e| e.method_id == "vertex-adc" && e.provider_id == "google-vertex")
            );
            assert!(
                !methods
                    .iter()
                    .any(|e| e.method_id == "environment-key" && e.provider_id == "google-vertex")
            );

            let (status, _) = gateway(
                tenant.clone(),
                "POST",
                "/provider/connections",
                json!({
                    "provider_id":"google-vertex","method_id":"vertex-adc",
                    "input":{"project":PROJECT,"location":"us-central1","adc":"untrusted-upload"}
                }),
            )
            .await;
            assert_eq!(status, StatusCode::BAD_REQUEST);
            assert_eq!(
                connect(scope(DEFAULT_USER_ID), PROJECT, "us-central1").await.0,
                StatusCode::FORBIDDEN
            );
            let (status, _) = connect(scope("other-user"), PROJECT, "us-central1").await;
            assert_eq!(status, StatusCode::FORBIDDEN);
            let foreign_tenant = TenantScope::new("platform", "other-company")
                .unwrap()
                .with_user_id(UserId::new(USER).unwrap());
            let (status, _) = connect(foreign_tenant, PROJECT, "us-central1").await;
            assert_eq!(status, StatusCode::FORBIDDEN);
            for (project, location) in [
                ("foreign-project", "us-central1"),
                (PROJECT, "europe-west4"),
                ("denied-project", "us-central1"),
            ] {
                assert_eq!(
                    connect(tenant.clone(), project, location).await.0,
                    StatusCode::FORBIDDEN
                );
            }
            std::fs::write("signed-out", "").unwrap();
            assert_eq!(
                connect(tenant.clone(), PROJECT, "us-central1").await.0,
                StatusCode::UNAUTHORIZED
            );
            std::fs::remove_file("signed-out").unwrap();
            std::fs::write("expired", "").unwrap();
            assert_eq!(
                connect(tenant.clone(), PROJECT, "us-central1").await.0,
                StatusCode::UNAUTHORIZED
            );
            std::fs::remove_file("expired").unwrap();

            let mut previous = None;
            for location in ["us-central1", "global"] {
                let (status, response) = connect(tenant.clone(), PROJECT, location).await;
                assert!(status.is_success(), "{status} {response}");
                assert!(
                    !response.contains("fixture-")
                        && !response.contains(ACCOUNT)
                        && !response.contains("private-adc.json")
                );
                let ProviderConnectResult::Connected { connection } =
                    serde_json::from_str(&response).unwrap()
                else {
                    panic!("expected a Vertex connection")
                };
                let id = connection.connection_id;
                let select = format!("/provider/connections/{id}/select");
                let (status, _) = gateway(scope("other-user"), "POST", &select, Value::Null).await;
                assert_eq!(status, StatusCode::NOT_FOUND);
                let (status, response) =
                    gateway(tenant.clone(), "POST", &select, Value::Null).await;
                assert!(status.is_success(), "{status} {response}");

                let session_tenant = tenant.clone();
                previous = crate::session::ui_store::with_tenant_scope(
                    tenant.clone(),
                    agent_project::instance::provide(directory.clone(), None, move || {
                        Box::pin(
                            async move { exercise(session_tenant, id, location, previous).await },
                        )
                    }),
                )
                .await
                .expect("fixture project instance");
            }
        })
        .await;
    }

    async fn exercise(
        tenant: TenantScope,
        id: String,
        location: &str,
        previous: Option<ConnectionRelayIdentity>,
    ) -> Option<ConnectionRelayIdentity> {
        use crate::provider::provider;
        let directory = agent_project::instance::directory();
        if let Some(previous) = previous {
            assert!(matches!(
                super::super::relay::credential(&previous, directory.clone()).await,
                Err(StatusCode::CONFLICT)
            ));
        }
        let _ = provider::list().await.unwrap();
        let transport = ProviderTransport::new().unwrap();
        let host = if location == "global" {
            "aiplatform.googleapis.com".to_owned()
        } else {
            format!("{location}-aiplatform.googleapis.com")
        };
        let mut latest = None;
        for (model_id, suffix, operation, body) in [
            (
                GEMINI,
                format!("publishers/google/models/{GEMINI}:generateContent"),
                "/v1beta/generateContent",
                json!({"contents":[{"role":"user","parts":[{"text":"hello"}]}]}),
            ),
            (
                CLAUDE,
                format!("publishers/anthropic/models/{CLAUDE}:rawPredict"),
                "/v1/messages",
                json!({"model":CLAUDE,"messages":[{"role":"user","content":"hello"}],"max_tokens":64}),
            ),
            (
                CHAT,
                "endpoints/openapi/chat/completions".into(),
                "/v1/chat/completions",
                json!({"model":CHAT,"messages":[{"role":"user","content":"hello"}]}),
            ),
        ] {
            let model =
                provider::get_model_for_connection("google-vertex", model_id, &id).await.unwrap();
            assert_eq!(
                model.api.url,
                format!("https://{host}/v1/projects/{PROJECT}/locations/{location}/{suffix}")
            );
            let connection = model.connection().unwrap();
            let binding = ConnectionRelayIdentity {
                relay: RelayIdentity {
                    tenant: tenant.clone(),
                    project: "fixture-project".into(),
                    session: "vertex-session:ordinary".into(),
                    provider: model.provider_id.clone(),
                    model: model.id.clone(),
                    generation: 0,
                },
                connection_id: connection.id.clone(),
                revision: connection.revision.clone(),
            };
            let credential =
                super::super::relay::credential(&binding, directory.clone()).await.unwrap();
            let response = transport
                .execute_bound(
                    &binding,
                    &model,
                    &credential,
                    operation,
                    body.to_string().as_bytes(),
                    CancellationToken::new(),
                )
                .await
                .unwrap();
            assert_eq!(response.status(), StatusCode::OK);
            let output = to_bytes(response.into_body(), 32 * 1024).await.unwrap();
            assert!(String::from_utf8_lossy(&output).contains("fixture"));
            if model_id == CLAUDE {
                let mut stream_body = body.clone();
                stream_body["stream"] = true.into();
                let response = transport
                    .execute_bound(
                        &binding,
                        &model,
                        &credential,
                        operation,
                        stream_body.to_string().as_bytes(),
                        CancellationToken::new(),
                    )
                    .await
                    .unwrap();
                assert_eq!(response.headers()["content-type"], "text/event-stream");
                let output = to_bytes(response.into_body(), 32 * 1024).await.unwrap();
                assert!(String::from_utf8_lossy(&output).contains("message_stop"));
            }
            std::fs::write("expired", "").unwrap();
            assert!(matches!(
                super::super::relay::credential(&binding, directory.clone()).await,
                Err(StatusCode::UNAUTHORIZED)
            ));
            std::fs::remove_file("expired").unwrap();
            latest = Some(binding);
        }
        latest
    }

    async fn upstream(
        OriginalUri(uri): OriginalUri,
        headers: HeaderMap,
        Json(body): Json<Value>,
    ) -> Response {
        let path = uri.path();
        if path.ends_with(":generateAccessToken") {
            assert_eq!(headers["authorization"], "Bearer fixture-host-adc");
            assert_eq!(
                path,
                format!("/v1/projects/-/serviceAccounts/{ACCOUNT}:generateAccessToken")
            );
            assert_eq!(body["scope"], json!(["https://www.googleapis.com/auth/cloud-platform"]));
            assert_eq!(body["lifetime"], "600s");
            let expiry = if Path::new("expired").exists() {
                chrono::Utc::now() - chrono::TimeDelta::minutes(5)
            } else {
                chrono::Utc::now() + chrono::TimeDelta::minutes(5)
            };
            return Json(json!({"accessToken":"fixture-vertex-token","expireTime":expiry}))
                .into_response();
        }
        assert_eq!(headers["authorization"], "Bearer fixture-vertex-token");
        if path.ends_with(":testIamPermissions") {
            assert_eq!(body, json!({"permissions":["aiplatform.endpoints.predict"]}));
            let allowed = path == format!("/v3/projects/{PROJECT}:testIamPermissions");
            return Json(json!({"permissions": if allowed { vec!["aiplatform.endpoints.predict"] } else { vec![] }})).into_response();
        }
        assert!(path.starts_with(&format!("/v1/projects/{PROJECT}/locations/")));
        if path.ends_with(":streamRawPredict") {
            assert_eq!(body["stream"], true);
            assert!(body["model"].is_null());
            assert_eq!(body["anthropic_version"], "vertex-2023-10-16");
            return ([("content-type", "text/event-stream")],
                "event: message_start\ndata: {\"type\":\"message_start\",\"message\":{\"id\":\"fixture\",\"type\":\"message\",\"role\":\"assistant\",\"model\":\"claude-fixture\",\"content\":[],\"usage\":{\"input_tokens\":1,\"output_tokens\":0}}}\n\nevent: content_block_start\ndata: {\"type\":\"content_block_start\",\"index\":0,\"content_block\":{\"type\":\"text\",\"text\":\"\"}}\n\nevent: content_block_delta\ndata: {\"type\":\"content_block_delta\",\"index\":0,\"delta\":{\"type\":\"text_delta\",\"text\":\"fixture\"}}\n\nevent: content_block_stop\ndata: {\"type\":\"content_block_stop\",\"index\":0}\n\nevent: message_delta\ndata: {\"type\":\"message_delta\",\"delta\":{\"stop_reason\":\"end_turn\",\"stop_sequence\":null},\"usage\":{\"output_tokens\":1}}\n\nevent: message_stop\ndata: {\"type\":\"message_stop\"}\n\n"
            ).into_response();
        }
        let result = if path.ends_with(":rawPredict") {
            assert!(body["model"].is_null());
            assert_eq!(body["anthropic_version"], "vertex-2023-10-16");
            json!({"id":"fixture","type":"message","role":"assistant","content":[{"type":"text","text":"fixture"}],"usage":{"input_tokens":1,"output_tokens":1}})
        } else if path.ends_with(":generateContent") {
            assert_eq!(body["contents"][0]["parts"][0]["text"], "hello");
            json!({"candidates":[{"content":{"role":"model","parts":[{"text":"fixture"}]},"finishReason":"STOP"}]})
        } else {
            assert!(path.ends_with("/endpoints/openapi/chat/completions"));
            assert_eq!(body["model"], CHAT);
            json!({"id":"fixture","choices":[{"index":0,"message":{"content":"fixture","role":"assistant"},"finish_reason":"stop"}]})
        };
        Json(result).into_response()
    }
}

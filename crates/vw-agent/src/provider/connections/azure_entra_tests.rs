use super::*;

#[test]
fn model_connection_azure_entra_registers_explicit_local_scope() {
    let method = Method::resolve("azure-cli").expect("Azure CLI gateway connection method");
    assert_eq!(method.kind, ProviderConnectionKind::Local);
    assert_eq!(
        method.fields.iter().map(|field| field.0).collect::<Vec<_>>(),
        ["tenant_id", "subscription_id", "resource_id"]
    );
}

#[cfg(unix)]
pub(super) mod integration {
    use std::{net::SocketAddr, os::unix::fs::PermissionsExt, time::Duration};

    use axum::response::IntoResponse;
    use axum::{Json, Router, extract::OriginalUri, http::HeaderMap, routing::post};
    use model_transport::{
        ConnectionRelayIdentity, RelayIdentity,
        provider_transport::{ProviderTransport, with_loopback_azure_entra},
    };
    use serde_json::{Value, json};
    use tokio_util::{sync::CancellationToken, task::AbortOnDropHandle};
    use vw_api_transport::TenantScope;

    use super::*;

    const TENANT: &str = "aaaaaaaa-aaaa-aaaa-aaaa-aaaaaaaaaaaa";
    const OTHER_TENANT: &str = "dddddddd-dddd-dddd-dddd-dddddddddddd";
    const SUB_A: &str = "bbbbbbbb-bbbb-bbbb-bbbb-bbbbbbbbbbbb";
    const SUB_B: &str = "cccccccc-cccc-cccc-cccc-cccccccccccc";
    const TEST: &str = "model_connection_azure_entra_gateway_routes_selected_deployments";
    const CHILD: &str = "SHIJU_AZURE_ENTRA_TEST_CHILD";

    fn resource(subscription: &str, name: &str) -> String {
        format!(
            "/subscriptions/{subscription}/resourceGroups/test-rg/providers/Microsoft.CognitiveServices/accounts/{name}"
        )
    }

    #[cfg_attr(test, tokio::test)]
    pub async fn model_connection_azure_entra_gateway_routes_selected_deployments() {
        if std::env::var_os(CHILD).is_none() {
            let root = tempfile::tempdir().unwrap();
            let az = root.path().join("az");
            std::fs::write(&az, command_fixture()).unwrap();
            std::fs::set_permissions(&az, std::fs::Permissions::from_mode(0o700)).unwrap();
            let catalog = root.path().join("models.json");
            std::fs::write(
                &catalog,
                json!({"azure": {
                    "id": "azure", "name": "Azure", "npm": "@ai-sdk/openai-compatible",
                    "models": {
                        "gpt-fixture": {
                            "id":"gpt-fixture", "name":"GPT", "limit":{"context":8192,"output":1024},
                            "tool_call":true, "modalities":{"input":["text"],"output":["text"]}
                        },
                        "response-fixture": {
                            "id":"response-fixture", "name":"Responses", "limit":{"context":8192,"output":1024},
                            "provider":{"npm":"@ai-sdk/azure"},
                            "modalities":{"input":["text"],"output":["text"]}
                        },
                        "claude-fixture": {
                            "id":"claude-fixture", "name":"Claude", "limit":{"context":16384,"output":2048},
                            "modality": "text", "modalities":{"input":["text"],"output":["text"]}
                        }
                    }
                }})
                .to_string(),
            )
            .unwrap();
            let inherited_path = std::env::var_os("PATH").unwrap_or_default();
            let search_path = std::env::join_paths(
                std::iter::once(root.path().to_path_buf())
                    .chain(std::env::split_paths(&inherited_path)),
            )
            .unwrap();
            let output = super::super::end_to_end_tests::run_fixture(
                tokio::process::Command::new(std::env::current_exe().unwrap())
                    .args([TEST, "--nocapture"])
                    .env_clear()
                    .env("PATH", search_path)
                    .env("HOME", root.path())
                    .env("TMPDIR", root.path())
                    .env("NO_PROXY", "127.0.0.1,localhost")
                    .env("VIBEWINDOW_TEST_ROOT", root.path())
                    .env("VIBEWINDOW_CONFIG_DIR", root.path().join("config"))
                    .env("VIBEWINDOW_MODELS_PATH", &catalog)
                    .env("VIBEWINDOW_DISABLE_MODELS_FETCH", "1")
                    .env(CHILD, "1")
                    .current_dir(root.path()),
                root.path(),
                Duration::from_secs(90),
            )
            .await;
            let stdout = String::from_utf8_lossy(&output.stdout);
            assert!(
                output.status.success() && stdout.contains("1 passed"),
                "{stdout}\n{}",
                String::from_utf8_lossy(&output.stderr)
            );
            return;
        }

        let tenant = TenantScope::default();
        let _gateway = super::super::end_to_end_tests::Gateway::start(tenant.clone()).await;
        let (client, gateway) = _gateway.fixture_http();
        let directory = std::env::current_dir().unwrap();
        let methods: Vec<ProviderConnectionMethod> = client
            .get(format!("{gateway}/provider/connection-methods"))
            .send()
            .await
            .unwrap()
            .error_for_status()
            .unwrap()
            .json()
            .await
            .unwrap();
        assert!(
            methods
                .iter()
                .any(|method| method.provider_id == "azure" && method.method_id == "azure-cli")
        );
        let connect = |tenant_id, subscription_id, resource_id: String| {
            client.post(format!("{gateway}/provider/connections")).json(&json!({
                "provider_id":"azure","method_id":"azure-cli",
                "input":{"tenant_id":tenant_id,"subscription_id":subscription_id,"resource_id":resource_id}
            })).send()
        };

        std::fs::write(directory.join("signed-out"), "").unwrap();
        let response = connect(TENANT, SUB_A, resource(SUB_A, "resource-a")).await.unwrap();
        assert_eq!(response.status(), StatusCode::UNAUTHORIZED);
        assert!(response.text().await.unwrap().contains("sign-in required"));
        std::fs::remove_file(directory.join("signed-out")).unwrap();
        let response = connect(OTHER_TENANT, SUB_A, resource(SUB_A, "resource-a")).await.unwrap();
        assert_eq!(response.status(), StatusCode::FORBIDDEN);
        let response = connect(TENANT, SUB_A, resource(SUB_B, "resource-b")).await.unwrap();
        assert_eq!(response.status(), StatusCode::BAD_REQUEST);
        let response = connect(TENANT, SUB_A, resource(SUB_A, "denied")).await.unwrap();
        assert_eq!(response.status(), StatusCode::FORBIDDEN);
        assert!(response.text().await.unwrap().contains("lacks access"));

        let mut ids = Vec::new();
        for (subscription, name) in [(SUB_A, "resource-a"), (SUB_B, "resource-b")] {
            let saved = connect(TENANT, subscription, resource(subscription, name))
                .await
                .unwrap()
                .error_for_status()
                .unwrap()
                .text()
                .await
                .unwrap();
            assert!(!saved.contains(subscription) && !saved.contains("alice"));
            let ProviderConnectResult::Connected { connection } =
                serde_json::from_str(&saved).unwrap()
            else {
                panic!("expected Azure connection")
            };
            ids.push(connection.connection_id);
        }
        assert_ne!(ids[0], ids[1]);

        let (capture, mut captured) = tokio::sync::mpsc::unbounded_channel();
        let handler = move |OriginalUri(uri): OriginalUri,
                            headers: HeaderMap,
                            Json(body): Json<Value>| {
            let capture = capture.clone();
            async move {
                let path = uri.path();
                let stream = body["stream"] == true;
                capture.send((path.to_owned(), headers, body)).unwrap();
                if path == "/openai/v1/chat/completions" && stream {
                    return ([("content-type", "text/event-stream")], concat!(
                        "data: {\"id\":\"fixture\",\"object\":\"chat.completion.chunk\",\"created\":1,\"model\":\"primary-blue\",\"choices\":[{\"index\":0,\"delta\":{\"role\":\"assistant\",\"content\":\"Entra fixture delta\"},\"finish_reason\":null}]}\n\n",
                        "data: {\"id\":\"fixture\",\"object\":\"chat.completion.chunk\",\"created\":1,\"model\":\"primary-blue\",\"choices\":[{\"index\":0,\"delta\":{},\"finish_reason\":\"stop\"}]}\n\n",
                        "data: [DONE]\n\n",
                    )).into_response();
                }
                Json(match path {
                    "/anthropic/v1/messages" => {
                        json!({"id":"fixture","type":"message","content":[]})
                    }
                    "/openai/v1/responses" => {
                        json!({"id":"fixture","object":"response","status":"completed","output":[]})
                    }
                    _ => json!({"id":"fixture","choices":[]}),
                })
                .into_response()
            }
        };
        let (address, _upstream) = serve(
            Router::new()
                .route("/openai/v1/chat/completions", post(handler.clone()))
                .route("/openai/v1/responses", post(handler.clone()))
                .route("/anthropic/v1/messages", post(handler)),
        )
        .await;
        let cases = [
            (
                0,
                "primary-blue",
                "resource-a.openai.azure.com",
                "/openai/v1/chat/completions",
                "a",
                "/v1/chat/completions",
            ),
            (
                1,
                "primary-green",
                "resource-b.openai.azure.com",
                "/openai/v1/chat/completions",
                "b",
                "/v1/chat/completions",
            ),
            (
                1,
                "responses-deployment",
                "resource-b.openai.azure.com",
                "/openai/v1/responses",
                "b",
                "/v1/responses",
            ),
            (
                1,
                "sonnet-deployment",
                "resource-b.services.ai.azure.com",
                "/anthropic/v1/messages",
                "claude",
                "/v1/messages",
            ),
        ];

        let mut previous = None;
        for (index, name, host, upstream_path, token, operation) in cases {
            let id = ids[index].clone();
            client
                .post(format!("{gateway}/provider/connections/{id}/select"))
                .send()
                .await
                .unwrap()
                .error_for_status()
                .unwrap();
            let other = if index == 0 { "primary-green" } else { "primary-blue" };
            let scope = tenant.clone();
            let outdated = previous.take();
            previous = crate::session::ui_store::with_tenant_scope(
                tenant.clone(),
                agent_project::instance::provide(directory.clone(), None, move || {
                    Box::pin(async move {
                        use crate::provider::provider;
                        let _ = provider::list().await.unwrap();
                        if let Some(outdated) = outdated {
                            assert!(matches!(
                                super::super::relay::credential(&outdated, agent_project::instance::directory()).await,
                                Err(StatusCode::CONFLICT)
                            ));
                        }
                        assert!(provider::get_model_for_connection("azure", "gpt-fixture", &id).await.is_err());
                        assert!(provider::get_model_for_connection("azure", other, &id).await.is_err());
                        assert!(provider::get_model_for_connection("azure", "foreign", &id).await.is_err());
                        let model = provider::get_model_for_connection("azure", name, &id).await.unwrap();
                        assert_eq!(model.api.id, name);
                        assert_eq!(model.api.url, format!("https://{host}{upstream_path}"));
                        let connection = model.connection().unwrap();
                        let binding = ConnectionRelayIdentity {
                            relay: RelayIdentity {
                                tenant: scope,
                                project: "azure-fixture-project".into(),
                                session: "azure-fixture-session:ordinary".into(),
                                provider: model.provider_id.clone(),
                                model: model.id.clone(),
                                generation: 0,
                            },
                            connection_id: connection.id.clone(),
                            revision: connection.revision.clone(),
                        };
                        let credential = super::super::relay::credential(&binding, agent_project::instance::directory()).await.unwrap();
                        let transport = ProviderTransport::new().unwrap();
                        let stream = name == "primary-blue";
                        let payload = if operation == "/v1/responses" {
                            json!({"model":name,"input":"hello","max_output_tokens":32,"stream":false,"store":false})
                        } else {
                            json!({"model":name,"messages":[{"role":"user","content":"hello"}],"max_tokens":32,"stream":stream})
                        }.to_string();
                        let result = with_loopback_azure_entra(address, transport.execute_bound(
                            &binding, &model, &credential, operation, payload.as_bytes(), CancellationToken::new()
                        )).await.unwrap();
                        assert_eq!(result.status(), StatusCode::OK);
                        if stream {
                            assert_eq!(result.headers()["content-type"], "text/event-stream");
                            let output = axum::body::to_bytes(result.into_body(), 4096).await.unwrap();
                            let output = std::str::from_utf8(&output).unwrap();
                            assert!(output.contains("Entra fixture delta"));
                            assert!(output.contains("data: [DONE]"));
                        }
                        if index == 0 { Some(binding) } else { None }
                    })
                }),
            ).await.unwrap();
            let (path, headers, body) = captured.try_recv().unwrap();
            assert_eq!(path, upstream_path);
            assert_eq!(
                headers[axum::http::header::AUTHORIZATION],
                format!("Bearer fixture-token-{token}")
            );
            assert_eq!(body["model"], name);
            assert_eq!(body["stream"], name == "primary-blue");
            if token == "claude" {
                assert_eq!(headers["anthropic-version"], "2023-06-01");
            }
        }

        std::fs::write(directory.join("changed-user"), "").unwrap();
        crate::session::ui_store::with_tenant_scope(
            tenant,
            agent_project::instance::provide(directory, None, move || {
                Box::pin(async move {
                    assert!(
                        crate::provider::provider::get_model_for_connection(
                            "azure",
                            "primary-green",
                            &ids[1]
                        )
                        .await
                        .is_err()
                    );
                })
            }),
        )
        .await
        .unwrap();
    }

    async fn serve(router: Router) -> (SocketAddr, AbortOnDropHandle<()>) {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        let task = tokio::spawn(async move {
            axum::serve(listener, router.into_make_service_with_connect_info::<SocketAddr>())
                .await
                .unwrap();
        });
        (address, AbortOnDropHandle::new(task))
    }

    fn command_fixture() -> String {
        let a = resource(SUB_A, "resource-a");
        let b = resource(SUB_B, "resource-b");
        format!(
            r#"#!/bin/sh
user=alice@example.invalid
if [ -f "$HOME/signed-out" ]; then printf '[]\n'; exit; fi
if [ -f "$HOME/changed-user" ]; then user=bob@example.invalid; fi
case "$*" in
  'account list --all --output json --only-show-errors')
    printf '[{{"id":"{SUB_A}","tenantId":"{TENANT}","cloudName":"AzureCloud","state":"Enabled","user":{{"name":"%s","type":"user"}}}},{{"id":"{SUB_B}","tenantId":"{TENANT}","cloudName":"AzureCloud","state":"Enabled","user":{{"name":"%s","type":"user"}}}}]\n' "$user" "$user";;
  'cognitiveservices account list --subscription {SUB_A} --output json --only-show-errors')
    printf '%s\n' '[{{"id":"{a}","kind":"OpenAI","properties":{{"customSubDomainName":"resource-a"}}}}]';;
  'cognitiveservices account list --subscription {SUB_B} --output json --only-show-errors')
    printf '%s\n' '[{{"id":"{b}","kind":"AIServices","properties":{{"customSubDomainName":"resource-b"}}}}]';;
  'cognitiveservices account deployment list --resource-group=test-rg --name=resource-a --subscription {SUB_A} --output json --only-show-errors')
    printf '%s\n' '[{{"id":"{a}/deployments/primary-blue","name":"primary-blue","properties":{{"provisioningState":"Succeeded","model":{{"format":"OpenAI","name":"gpt-fixture"}}}}}},{{"id":"{b}/deployments/foreign","name":"foreign","properties":{{"provisioningState":"Succeeded","model":{{"format":"OpenAI","name":"gpt-fixture"}}}}}}]';;
  'cognitiveservices account deployment list --resource-group=test-rg --name=resource-b --subscription {SUB_B} --output json --only-show-errors')
    printf '%s\n' '[{{"id":"{b}/deployments/primary-green","name":"primary-green","properties":{{"provisioningState":"Succeeded","model":{{"format":"OpenAI","name":"gpt-fixture"}}}}}},{{"id":"{b}/deployments/responses-deployment","name":"responses-deployment","properties":{{"provisioningState":"Succeeded","model":{{"format":"OpenAI","name":"response-fixture"}}}}}},{{"id":"{b}/deployments/sonnet-deployment","name":"sonnet-deployment","properties":{{"provisioningState":"Succeeded","model":{{"format":"Anthropic","name":"claude-fixture"}}}}}}]';;
  'account get-access-token --scope https://cognitiveservices.azure.com/.default --subscription {SUB_A} --output json --only-show-errors')
    printf '%s\n' '{{"accessToken":"fixture-token-a","subscription":"{SUB_A}","tenant":"{TENANT}","tokenType":"Bearer","expires_on":4102444800}}';;
  'account get-access-token --scope https://cognitiveservices.azure.com/.default --subscription {SUB_B} --output json --only-show-errors')
    printf '%s\n' '{{"accessToken":"fixture-token-b","subscription":"{SUB_B}","tenant":"{TENANT}","tokenType":"Bearer","expires_on":4102444800}}';;
  'account get-access-token --scope https://ai.azure.com/.default --subscription {SUB_B} --output json --only-show-errors')
    printf '%s\n' '{{"accessToken":"fixture-token-claude","subscription":"{SUB_B}","tenant":"{TENANT}","tokenType":"Bearer","expires_on":4102444800}}';;
  *) printf 'Unexpected arguments\n' >&2; exit 1;;
esac
"#
        )
    }
}

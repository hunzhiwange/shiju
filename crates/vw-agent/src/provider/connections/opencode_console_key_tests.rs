use std::time::Duration;

use axum::{
    Json, Router,
    body::to_bytes,
    extract::OriginalUri,
    http::{HeaderMap, StatusCode},
    response::IntoResponse,
    routing::{get, post},
};
use model_transport::{
    ConnectionRelayIdentity, RelayIdentity,
    provider_transport::{ProviderTransport, with_loopback_opencode_console},
};
use model_types::{Model, ProviderConnectResult, ProviderConnectionKind, ProviderConnectionMethod};
use serde_json::{Value, json};
use tokio_util::{sync::CancellationToken, task::AbortOnDropHandle};
use vw_api_transport::TenantScope;

use crate::provider::provider;

const PROVIDER: &str = "opencode";
const METHOD: &str = "opencode-console-key";
const KEY: &str = "oc_sk_fixture_workspace";
const CATALOG: &str = "/console/api/v1/models";
const CHAT: &str = "/inference/openai/v1/chat/completions";
const MESSAGES: &str = "/inference/anthropic/v1/messages";
const CHAT_MODEL: &str = "workspace-chat-fixture";
const MESSAGES_MODEL: &str = "workspace-messages-fixture";

#[test]
fn model_connection_opencode_console_key_registers_workspace_credentials() {
    let method = super::Method::resolve(METHOD).unwrap();
    let descriptor = method.describe(PROVIDER.into());
    assert!(matches!(descriptor.kind, ProviderConnectionKind::ApiKey));
    assert_eq!(descriptor.required_fields.len(), 1);
}

fn model(id: &str, protocol: &str, base: &str) -> Value {
    json!({
        "type": "chat", "id": id, "name": id,
        "modalities": {"input": ["text", "image/png"], "output": ["text"]},
        "capabilities": {"tools": {"supported": true}},
        "limit": {"context": 8192, "output": 1024},
        "api": {(protocol): {"base_url": base}}
    })
}

#[cfg_attr(test, tokio::test)]
pub async fn model_connection_opencode_console_key_gateway_workspace_and_stream() {
    const CHILD: &str = "SHIJU_OPENCODE_CONSOLE_KEY_TEST_CHILD";
    const TEST: &str = "model_connection_opencode_console_key_gateway_workspace_and_stream";
    if std::env::var_os(CHILD).is_none() {
        let root = tempfile::tempdir().unwrap();
        let output = tokio::time::timeout(
            Duration::from_secs(90),
            tokio::process::Command::new(std::env::current_exe().unwrap())
                .args([TEST, "--nocapture"])
                .env_clear()
                .env("PATH", std::env::var_os("PATH").unwrap_or_default())
                .env("HOME", root.path())
                .env("TMPDIR", root.path())
                .env("VIBEWINDOW_TEST_ROOT", root.path())
                .env("VIBEWINDOW_CONFIG_DIR", root.path().join("config"))
                .env("VIBEWINDOW_DISABLE_MODELS_FETCH", "1")
                .env(CHILD, "1")
                .current_dir(root.path())
                .kill_on_drop(true)
                .output(),
        )
        .await
        .expect("isolated gateway test timed out")
        .unwrap();
        let stdout = String::from_utf8_lossy(&output.stdout);
        assert!(
            output.status.success() && stdout.contains("1 passed"),
            "{stdout}\n{}",
            String::from_utf8_lossy(&output.stderr)
        );
        return;
    }

    let (send, mut requests) = tokio::sync::mpsc::unbounded_channel();
    let catalog_send = send.clone();
    let inference = move |OriginalUri(uri): OriginalUri,
                          headers: HeaderMap,
                          Json(body): Json<Value>| {
        let send = send.clone();
        async move {
            send.send((uri.path().to_owned(), headers, body)).unwrap();
            if uri.path() == MESSAGES {
                return (StatusCode::TOO_MANY_REQUESTS, "workspace limit").into_response();
            }
            (
                [("content-type", "text/event-stream")],
                concat!(
                    "data: {\"id\":\"fixture\",\"object\":\"chat.completion.chunk\",\"created\":1,\"model\":\"workspace-chat-fixture\",\"choices\":[{\"index\":0,\"delta\":{\"role\":\"assistant\",\"content\":\"console verified\"},\"finish_reason\":null}]}\n\n",
                    "data: {\"id\":\"fixture\",\"object\":\"chat.completion.chunk\",\"created\":1,\"model\":\"workspace-chat-fixture\",\"choices\":[{\"index\":0,\"delta\":{},\"finish_reason\":\"stop\"}]}\n\n",
                    "data: {\"id\":\"fixture\",\"object\":\"chat.completion.chunk\",\"choices\":[],\"usage\":{\"prompt_tokens\":2,\"completion_tokens\":1,\"total_tokens\":3}}\n\n",
                    "data: [DONE]\n\n"
                ),
            )
                .into_response()
        }
    };
    let origin = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = origin.local_addr().unwrap();
    let app = Router::new()
        .route(CATALOG, get(move |headers: HeaderMap| async move {
            let authorized = headers.get("authorization").is_some_and(|value| value.as_bytes() == format!("Bearer {KEY}").as_bytes());
            catalog_send.send((CATALOG.into(), headers, Value::Null)).unwrap();
            if !authorized {
                return StatusCode::FORBIDDEN.into_response();
            }
            let chat = "https://opencode.ai/inference/openai/v1";
            let go = "https://opencode.ai/inference/go/openai/v1";
            Json(json!({
                "opencode": {"models": {
                    (CHAT_MODEL): model(CHAT_MODEL, "chat-completions", chat),
                    (MESSAGES_MODEL): model(MESSAGES_MODEL, "messages", "https://opencode.ai/inference/anthropic/v1"),
                    "spoofed-go": model("spoofed-go", "chat-completions", go),
                    "spoofed-host": model("spoofed-host", "chat-completions", "https://example.invalid/v1"),
                    "internal-free": model("internal-free", "chat-completions", chat)
                }},
                "opencode-go": {"models": {"go-only": model("go-only", "chat-completions", go)}}
            }))
            .into_response()
        }))
        .route(CHAT, post(inference.clone()))
        .route(MESSAGES, post(inference));
    let _upstream =
        AbortOnDropHandle::new(tokio::spawn(
            async move { axum::serve(origin, app).await.unwrap() },
        ));

    let tenant = TenantScope::default();
    let _gateway = super::end_to_end_tests::Gateway::start(tenant.clone()).await;
    let (client, gateway) = _gateway.fixture_http();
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
        methods.iter().any(|method| method.provider_id == PROVIDER && method.method_id == METHOD)
    );
    assert!(
        !methods
            .iter()
            .any(|method| method.provider_id == "opencode-go" && method.method_id == METHOD)
    );
    let saved = client
        .post(format!("{gateway}/provider/connections"))
        .json(&json!({"provider_id": PROVIDER, "method_id": METHOD, "input": {"key": KEY}}))
        .send()
        .await
        .unwrap()
        .error_for_status()
        .unwrap()
        .text()
        .await
        .unwrap();
    assert!(!saved.contains(KEY));
    let ProviderConnectResult::Connected { connection } = serde_json::from_str(&saved).unwrap()
    else {
        panic!("expected saved workspace connection")
    };
    let connection_id = connection.connection_id;
    client
        .post(format!("{gateway}/provider/connections/{connection_id}/select"))
        .send()
        .await
        .unwrap()
        .error_for_status()
        .unwrap();

    let scope = tenant.clone();
    with_loopback_opencode_console(address, crate::session::ui_store::with_tenant_scope(
        tenant, agent_project::instance::provide(std::env::current_dir().unwrap(), None, move || {
            Box::pin(async move {
                provider::list().await.unwrap();
                for id in ["go-only", "spoofed-go", "spoofed-host", "internal-free", "ungranted"] {
                    assert!(provider::get_model_for_connection(PROVIDER, id, &connection_id).await.is_err());
                }
                let chat = provider::get_model_for_connection(PROVIDER, CHAT_MODEL, &connection_id).await.unwrap();
                let messages = provider::get_model_for_connection(PROVIDER, MESSAGES_MODEL, &connection_id).await.unwrap();
                assert_eq!(messages.api.adapter, "anthropic");
                assert!(chat.capabilities.toolcall && chat.capabilities.input.image);
                assert_eq!(chat.limit.output, 1024);
                let transport = ProviderTransport::new().unwrap();
                let execute = |model: Model, session: &'static str| {
                    let scope = scope.clone();
                    let transport = &transport;
                    async move {
                        let connection = model.connection().unwrap();
                        let binding = ConnectionRelayIdentity {
                            relay: RelayIdentity {
                                tenant: scope,
                                project: agent_project::instance::project().unwrap().id,
                                session: session.into(),
                                provider: PROVIDER.into(),
                                model: model.id.clone(),
                                generation: 0,
                            },
                            connection_id: connection.id.clone(),
                            revision: connection.revision.clone(),
                        };
                        let directory = agent_project::instance::directory();
                        assert!(super::relay::credential(&binding, format!("{directory}/other")).await.is_err());
                        let credential = super::relay::credential(&binding, directory).await.unwrap();
                        let body = json!({"model":model.id,"messages":[{"role":"user","content":"hello"}],"stream":true});
                        transport.execute_bound(
                            &binding, &model, &credential, "/v1/chat/completions",
                            &serde_json::to_vec(&body).unwrap(), CancellationToken::new(),
                        ).await
                    }
                };
                for _ in 0..2 {
                    let response = execute(chat.clone(), "session-one:ordinary").await.unwrap();
                    let stream = to_bytes(response.into_body(), 4096).await.unwrap();
                    assert!(String::from_utf8_lossy(&stream).contains("console verified"));
                }
                assert_eq!(execute(messages, "session-two:ordinary").await.unwrap_err(), StatusCode::TOO_MANY_REQUESTS);
                let mut go = chat;
                go.api.url = "https://opencode.ai/inference/go/openai/v1".into();
                assert_eq!(execute(go, "session-one:ordinary").await.unwrap_err(), StatusCode::FORBIDDEN);
            })
        }),
    )).await.unwrap();

    let (path, headers, _) = requests.try_recv().unwrap();
    assert_eq!(path, CATALOG);
    assert_eq!(headers["authorization"], format!("Bearer {KEY}"));
    assert!(!headers.contains_key("x-opencode-session"));
    let mut sessions = Vec::new();
    for (path, model) in [(CHAT, CHAT_MODEL), (CHAT, CHAT_MODEL), (MESSAGES, MESSAGES_MODEL)] {
        let (actual_path, headers, body) = requests.try_recv().unwrap();
        assert_eq!(actual_path, path);
        assert_eq!(body["model"], model);
        assert_eq!(headers["authorization"], format!("Bearer {KEY}"));
        assert_eq!(headers["x-opencode-client"], "shiju");
        assert_eq!(headers["user-agent"], crate::installation::user_agent());
        if path == MESSAGES {
            assert!(headers.contains_key("anthropic-version"));
            assert_eq!(body["max_tokens"], 1024);
        }
        let session = headers["x-opencode-session"].to_str().unwrap();
        assert!(session.starts_with("ses_") && session.len() == 68);
        sessions.push(session.to_owned());
    }
    assert_eq!(sessions[0], sessions[1]);
    assert_ne!(sessions[0], sessions[2]);
    assert!(requests.try_recv().is_err());
}

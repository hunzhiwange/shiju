use super::*;

#[test]
fn model_connection_copilot_device_registers_device_flow_with_exact_login_authority() {
    let public = Method::resolve("copilot-device").unwrap().describe("github-copilot".into());
    assert_eq!(public.kind, ProviderConnectionKind::DeviceCode);
    assert!(public.trusted_login_url("https://github.com/login/device").is_some());
    assert!(public.trusted_login_url("https://github.com:8443/login/device").is_none());
    assert!(public.trusted_login_url("https://outside.fixture.invalid/login/device").is_none());

    let mut enterprise =
        Method::resolve("copilot-enterprise-device").unwrap().describe("github-copilot".into());
    enterprise.trusted_login_hosts = vec!["company.ghe.com:8443".into()];
    assert!(enterprise.trusted_login_url("https://company.ghe.com:8443/login/device").is_some());
    assert!(enterprise.trusted_login_url("https://company.ghe.com/login/device").is_none());
    assert!(
        enterprise.trusted_login_url("https://another.company.ghe.com:8443/login/device").is_none()
    );
}

use std::{sync::Arc, time::Duration};

use axum::{
    body::{Body, to_bytes},
    response::{IntoResponse, Response},
};
use model_transport::{
    ConnectionRelayIdentity, RelayIdentity, provider_transport::ProviderTransport,
};
use serde_json::{Value, json};
use tokio_util::sync::CancellationToken;
use vw_api_transport::TenantScope;

use super::copilot_device::{ENTERPRISE_METHOD_ID, METHOD_ID, PROVIDER, TEST_ADAPTER};

const PUBLIC: &str = "github.com";
const PUBLIC_MODEL_HOST: &str = "api.business.githubcopilot.com";
const PUBLIC_SESSION: &str = "fixture-public-session";
const INSTANCE_ONE: &str = "ghe-one.fixture.test";
const INSTANCE_TWO: &str = "ghe-two.fixture.test";
const INSTANCE_DENIED: &str = "ghe-denied.fixture.test";
const INSTANCE_EXPIRED: &str = "ghe-expired.fixture.test";
const INSTANCES: [&str; 4] = [INSTANCE_ONE, INSTANCE_TWO, INSTANCE_DENIED, INSTANCE_EXPIRED];

#[cfg_attr(test, tokio::test)]
pub async fn model_connection_copilot_device_gateway_routes_enterprise_models_and_isolates_accounts() {
    const CHILD: &str = "SHIJU_COPILOT_DEVICE_TEST_CHILD";
    const TEST: &str =
        "model_connection_copilot_device_gateway_routes_enterprise_models_and_isolates_accounts";
    if std::env::var_os(CHILD).is_none() {
        let home = tempfile::tempdir().unwrap();
        let policy = fixture_policy(home.path());
        let output = tokio::time::timeout(
            Duration::from_secs(60),
            tokio::process::Command::new(std::env::current_exe().unwrap())
                .args([TEST, "--nocapture"])
                .env_clear()
                .env("PATH", std::env::var_os("PATH").unwrap_or_default())
                .env("HOME", home.path())
                .env("TMPDIR", home.path())
                .env("VIBEWINDOW_TEST_ROOT", home.path())
                .env("VIBEWINDOW_CONFIG_DIR", home.path().join("config"))
                .env("VIBEWINDOW_DISABLE_MODELS_FETCH", "1")
                .env("SHIJU_AGENT_APPS_ACCESS_FILE", policy)
                .env(CHILD, "1")
                .current_dir(home.path())
                .kill_on_drop(true)
                .output(),
        )
        .await
        .expect("isolated Copilot gateway test timed out")
        .unwrap();
        let stdout = String::from_utf8_lossy(&output.stdout);
        assert!(
            output.status.success() && stdout.contains("1 passed"),
            "{stdout}\n{}",
            String::from_utf8_lossy(&output.stderr)
        );
        return;
    }

    let (client, server) = fixture_upstream().await;
    let mut adapter = vw_agent_apps::auth::copilot::CopilotAuth::new().unwrap();
    adapter.client = client.clone();
    TEST_ADAPTER.scope(Arc::new(adapter), async move {
        use super::end_to_end_tests::Gateway;
        use reqwest::Method;
        let tenant = TenantScope::default();
        let foreign_credentials = ("copilot-other", "fixture-copilot-other-gateway-key");
        crate::config::replace_gateway_skeys_for_tenant(&tenant, &[config_gateway::GatewaySkey {
            enabled: true, skey: None, skey_hash: gateway_pairing::pairing::hash_skey(foreign_credentials.1),
            masked_skey: String::new(), name: String::new(), expires_at: None,
            user_id: Some(foreign_credentials.0.into()),
        }]).await.unwrap();
        let gateway = Gateway::start(tenant.clone()).await;
        let foreign = gateway.with_user(foreign_credentials);
        let (status, methods) = gateway.request(Method::GET, "/provider/connection-methods", Value::Null).await;
        assert_eq!(status, StatusCode::OK);
        let methods: Vec<ProviderConnectionMethod> = serde_json::from_value(methods).unwrap();
        let enterprise = methods.iter().find(|method| method.method_id == ENTERPRISE_METHOD_ID).unwrap();
        assert!(enterprise.trusted_login_url(&format!("https://{INSTANCE_ONE}/login/device")).is_some());
        let rejected = gateway.request(Method::POST, "/provider/connections", json!({
            "provider_id":PROVIDER, "method_id":ENTERPRISE_METHOD_ID,
            "input":{"github_domain":"outside.fixture.invalid"}
        })).await;
        assert_eq!(rejected.0, StatusCode::BAD_REQUEST);
        let public = start(&gateway, PUBLIC).await;
        let first = start(&gateway, INSTANCE_ONE).await;
        let second = start(&gateway, INSTANCE_TWO).await;
        let denied = start(&gateway, INSTANCE_DENIED).await;
        let expired = start(&gateway, INSTANCE_EXPIRED).await;
        assert!(matches!(poll(&foreign, &first).await, Err(StatusCode::NOT_FOUND)));
        tokio::time::sleep(Duration::from_millis(1050)).await;
        let first_connection = approved(&gateway, poll(&gateway, &first).await.unwrap()).await;
        assert!(first_connection.selected);
        assert!(matches!(poll(&gateway, &denied).await, Ok(ProviderConnectionFlow::Denied)));
        assert!(matches!(poll(&gateway, &expired).await, Ok(ProviderConnectionFlow::Expired)));
        let directory = std::env::current_dir().unwrap();
        crate::session::ui_store::with_tenant_scope(tenant.clone(),
            agent_project::instance::provide(directory, None, move || Box::pin(async move {
            use crate::provider::provider::{get_model_for_connection, settings_provider_list};
            let (settings, _) = settings_provider_list(false).await.unwrap();
            let denied_tools = &settings[PROVIDER].models["fixture-no-tools"];
            assert!(!denied_tools.capabilities.toolcall);
            assert!(!denied_tools.capabilities.attachment);
            let model = get_model_for_connection(PROVIDER, "fixture-messages", &first_connection.connection_id)
                .await.unwrap();
            assert_eq!(model.api.adapter, "anthropic");
            assert_eq!(model.api.protocols.as_ref().unwrap()[0].protocol, model_protocols::ModelProtocol::Messages);
            assert_eq!(settings[PROVIDER].models["fixture-responses"].api.adapter, "openai-responses");
            assert_eq!(settings[PROVIDER].models["fixture-chat"].api.adapter, "openai-compatible");
            assert!(settings[PROVIDER].models["fixture-unknown-protocol"].api.url.is_empty());
            assert_eq!(model.limit.input, Some(16_384));
            assert_eq!(model.limit.output, 4096);

            let connection = model.connection().unwrap();
            let binding = ConnectionRelayIdentity {
                relay: RelayIdentity {
                    tenant: tenant.clone(),
                    project: "fixture-project".into(),
                    session: "copilot-fixture".into(),
                    provider: PROVIDER.into(),
                    model: model.id.clone(),
                    generation: 0,
                },
                connection_id: connection.id.clone(),
                revision: connection.revision.clone(),
            };
            let credential = relay::credential(&binding, agent_project::instance::directory()).await.unwrap();
            let transport = ProviderTransport::with_test_client(client);
            let body = json!({
                "model": model.id, "stream": true,
                "tools": [{"type":"function","function":{"name":"lookup","parameters":{"type":"object"}}}],
                "messages": [
                    {"role":"user","content":"find a record"},
                    {"role":"assistant","tool_calls":[{"id":"call_previous","type":"function","function":{"name":"lookup","arguments":"{}"}}]},
                    {"role":"tool","tool_call_id":"call_previous","content":"record"}
                ]
            });
            let response = transport.execute_bound(
                &binding, &model, &credential, "/v1/chat/completions",
                body.to_string().as_bytes(), CancellationToken::new(),
            ).await.unwrap();
            let bytes = to_bytes(response.into_body(), 64 * 1024).await.unwrap();
            let wire = String::from_utf8(bytes.to_vec()).unwrap();
            assert!(wire.contains("call_fixture") && wire.contains("tool_calls") && wire.contains("[DONE]"), "{wire}");

            let responses = get_model_for_connection(PROVIDER, "fixture-responses", &first_connection.connection_id)
                .await.unwrap();
            assert_eq!(responses.limit.context, 32_768);
            assert_eq!(responses.limit.input, Some(28_672));
            assert_eq!(
                settings[PROVIDER].models["fixture-responses"].limit.input,
                responses.limit.input,
            );
            assert_native_stream(
                &transport, &binding, &responses, "/v1/responses",
                json!({"model":"fixture-responses","input":"find a record","stream":true}),
                "response.completed",
            ).await;

            let next = approved(&gateway, poll(&gateway, &second).await.unwrap()).await;
            assert_ne!(next.connection_id, first_connection.connection_id);
            assert!(matches!(relay::credential(&binding, agent_project::instance::directory()).await, Err(StatusCode::CONFLICT)));
            settings_provider_list(false).await.unwrap();
            let selected = get_model_for_connection(PROVIDER, "fixture-messages", &next.connection_id)
                .await.unwrap();
            assert_eq!(reqwest::Url::parse(&selected.api.url).unwrap().host_str(), Some("copilot-api.ghe-two.fixture.test"));
            assert!(get_model_for_connection(PROVIDER, "fixture-responses", &next.connection_id).await.is_err());
            let selected_connection = selected.connection().unwrap();
            let new_binding = ConnectionRelayIdentity {
                relay: binding.relay.clone(),
                connection_id: selected_connection.id.clone(),
                revision: selected_connection.revision.clone(),
            };
            let next_credential = relay::credential(&new_binding, agent_project::instance::directory()).await.unwrap();
            assert!(matches!(transport.execute_bound(
                &binding, &model, &next_credential, "/v1/chat/completions",
                body.to_string().as_bytes(), CancellationToken::new(),
            ).await, Err(StatusCode::FORBIDDEN)));

            let messages = json!({
                "model": "fixture-messages", "stream": true, "max_tokens": 128,
                "tools": [{"name":"lookup","input_schema":{"type":"object"}}],
                "messages": [
                    {"role":"user","content":"find a record"},
                    {"role":"assistant","content":[{"type":"tool_use","id":"call_previous","name":"lookup","input":{}}]},
                    {"role":"user","content":[{"type":"tool_result","tool_use_id":"call_previous","content":"record"}]}
                ]
            });
            let response = transport.execute_bound(
                &new_binding, &selected, &next_credential, "/v1/messages",
                messages.to_string().as_bytes(), CancellationToken::new(),
            ).await.unwrap();
            let wire = to_bytes(response.into_body(), 64 * 1024).await.unwrap();
            assert!(String::from_utf8_lossy(&wire).contains("call_fixture"));

            let public = approved(&gateway, poll(&gateway, &public).await.unwrap()).await;
            let (settings, _) = settings_provider_list(false).await.unwrap();
            let selected = get_model_for_connection(PROVIDER, "fixture-public", &public.connection_id)
                .await.unwrap();
            let expected_efforts = Some(vec![model_types::ReasoningOption::Effort {
                values: vec!["medium".into(), "high".into()],
            }]);
            assert_eq!(selected.capabilities.reasoning_options, expected_efforts);
            assert_eq!(
                settings[PROVIDER].models["fixture-public"].capabilities.reasoning_options,
                expected_efforts,
            );
            assert_eq!(reqwest::Url::parse(&selected.api.url).unwrap().host_str(), Some(PUBLIC_MODEL_HOST));
            assert!(matches!(relay::credential(&new_binding, agent_project::instance::directory()).await, Err(StatusCode::CONFLICT)));
            assert_native_stream(
                &transport, &new_binding, &selected, "/v1/chat/completions",
                json!({"model":"fixture-public","messages":[{"role":"user","content":"find a record"}],"stream":true}),
                "[DONE]",
            ).await;
            })),
        ).await.unwrap();
    }).await;
    server.abort();
}

async fn assert_native_stream(
    transport: &ProviderTransport,
    previous: &ConnectionRelayIdentity,
    model: &model_types::Model,
    path: &str,
    body: Value,
    terminal: &str,
) {
    let connection = model.connection().unwrap();
    let mut binding = previous.clone();
    binding.relay.model.clone_from(&model.id);
    binding.connection_id.clone_from(&connection.id);
    binding.revision.clone_from(&connection.revision);
    let credential =
        relay::credential(&binding, agent_project::instance::directory()).await.unwrap();
    let response = transport
        .execute_bound(
            &binding,
            model,
            &credential,
            path,
            body.to_string().as_bytes(),
            CancellationToken::new(),
        )
        .await
        .unwrap();
    let bytes = to_bytes(response.into_body(), 64 * 1024).await.unwrap();
    let wire = String::from_utf8_lossy(&bytes);
    assert!(wire.contains("verified") && wire.contains(terminal), "{wire}");
}

async fn start(gateway: &super::end_to_end_tests::Gateway, instance: &str) -> (&'static str, String) {
    let (method, input) = if instance == PUBLIC {
        (METHOD_ID, Value::Null)
    } else {
        (ENTERPRISE_METHOD_ID, json!({"github_domain": instance}))
    };
    let (status, response) = gateway.request(reqwest::Method::POST, "/provider/connections", json!({
        "provider_id":PROVIDER,"method_id":method,"input":input,
    })).await;
    assert_eq!(status, StatusCode::OK, "{response}");
    let ProviderConnectResult::Pending {
        flow: ProviderConnectionFlow::Pending { flow_id, .. },
        challenge: Some(challenge),
    } = serde_json::from_value(response).unwrap()
    else {
        panic!("expected device code")
    };
    assert_eq!(challenge.verification_url, format!("https://{instance}/login/device"));
    assert_eq!(challenge.user_code.as_deref(), Some("ABCD-EFGH"));
    (method, flow_id)
}

async fn poll(
    gateway: &super::end_to_end_tests::Gateway,
    (method, flow_id): &(&str, String),
) -> Result<ProviderConnectionFlow, StatusCode> {
    let (status, result) = gateway.request(reqwest::Method::GET,
        &format!("/provider/connections/flows/{method}/{flow_id}"), Value::Null).await;
    if status == StatusCode::OK {
        Ok(serde_json::from_value(result).unwrap())
    } else {
        Err(status)
    }
}

async fn approved(gateway: &super::end_to_end_tests::Gateway, flow: ProviderConnectionFlow) -> ProviderConnectionSummary {
    let ProviderConnectionFlow::Connected { connection } = flow else {
        panic!("expected approved Copilot account");
    };
    assert!(!connection.selected);
    let (status, result) = gateway.select(&connection.connection_id).await;
    assert_eq!(status, StatusCode::OK, "{result}");
    serde_json::from_value(result).unwrap()
}

fn fixture_policy(home: &std::path::Path) -> std::path::PathBuf {
    use std::io::Write as _;
    use std::os::unix::fs::OpenOptionsExt as _;

    let tenant = TenantScope::default();
    let path = home.join("copilot-access.json");
    let policy = json!({
        "hosts": [{
            "id": LOCAL_HOST_ID, "online": true, "binding": "local",
            "home": home, "applications": home, "search_paths": [],
            "github_enterprise_authorities": INSTANCES,
        }],
        "principals": [{
            "id":"fixture-administrator", "token_sha256":"a".repeat(64), "grants":[{
                "host_id": LOCAL_HOST_ID,
                "platform_id": tenant.platform_id().as_ref(),
                "company_id": tenant.company_id().as_ref(),
                "auth_flow_start": ["github_copilot"]
            }]
        }]
    });
    std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(&path)
        .unwrap()
        .write_all(policy.to_string().as_bytes())
        .unwrap();
    path
}

async fn fixture_upstream() -> (reqwest::Client, tokio::task::JoinHandle<()>) {
    use base64::{Engine as _, engine::general_purpose::STANDARD};
    use hyper::server::conn::http1;
    use hyper_util::rt::TokioIo;
    use rustls::pki_types::{CertificateDer, PrivateKeyDer, PrivatePkcs8KeyDer};

    // Existing development fixture key and certificate. The local client resolves
    // only the fixture names to this listener and verifies the exact target/credential pair.
    let pem = |value: &str| {
        STANDARD
            .decode(value.lines().filter(|line| !line.starts_with("-----")).collect::<String>())
            .unwrap()
    };
    let tls = rustls::ServerConfig::builder_with_provider(Arc::new(
        rustls::crypto::ring::default_provider(),
    ))
    .with_safe_default_protocol_versions()
    .unwrap()
    .with_no_client_auth()
    .with_single_cert(
        vec![CertificateDer::from(pem(FIXTURE_CERT))],
        PrivateKeyDer::Pkcs8(PrivatePkcs8KeyDer::from(pem(FIXTURE_KEY))),
    )
    .unwrap();
    let acceptor = tokio_rustls::TlsAcceptor::from(Arc::new(tls));
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let mut builder = reqwest::Client::builder()
        .no_proxy()
        .danger_accept_invalid_certs(true)
        .redirect(reqwest::redirect::Policy::none());
    for host in INSTANCES {
        builder = builder.resolve(host, address).resolve(&format!("copilot-api.{host}"), address);
    }
    for host in [PUBLIC, "api.github.com", PUBLIC_MODEL_HOST, "api.githubcopilot.com"] {
        builder = builder.resolve(host, address);
    }
    let server = tokio::spawn(async move {
        while let Ok((socket, _)) = listener.accept().await {
            let acceptor = acceptor.clone();
            tokio::spawn(async move {
                let tls = acceptor.accept(socket).await.unwrap();
                http1::Builder::new()
                    .serve_connection(
                        TokioIo::new(tls),
                        hyper::service::service_fn(|request| async {
                            Ok::<_, std::convert::Infallible>(upstream_response(request).await)
                        }),
                    )
                    .await
                    .unwrap();
            });
        }
    });
    (builder.build().unwrap(), server)
}

async fn upstream_response(request: hyper::Request<hyper::body::Incoming>) -> Response {
    let host = request.headers()["host"].to_str().unwrap().to_owned();
    let authority = match host.as_str() {
        "api.github.com" | PUBLIC_MODEL_HOST => PUBLIC,
        host => host.strip_prefix("copilot-api.").unwrap_or(host),
    };
    assert!(
        authority == PUBLIC || INSTANCES.contains(&authority),
        "unexpected fixture authority {host}"
    );
    let token = format!("fixture-oauth-{authority}");
    let path = request.uri().path();
    let reply = match path {
        "/login/device/code" => json!({
            "verification_uri": format!("https://{authority}/login/device"),
            "user_code":"ABCD-EFGH", "device_code": format!("private-code-{authority}"),
            "expires_in":60, "interval":1
        }),
        "/login/oauth/access_token" if authority == INSTANCE_EXPIRED => {
            json!({"error":"expired_token"})
        }
        "/login/oauth/access_token" => {
            let body = to_bytes(Body::new(request.into_body()), 4096).await.unwrap();
            assert!(
                String::from_utf8_lossy(&body)
                    .contains(&format!("device_code=private-code-{authority}"))
            );
            return axum::Json(json!({"access_token":token,"token_type":"bearer"})).into_response();
        }
        "/copilot_internal/v2/token" => {
            assert_eq!(host, "api.github.com");
            assert_eq!(request.headers()["authorization"], format!("token {token}"));
            json!({"token":PUBLIC_SESSION, "expires_at":chrono::Utc::now().timestamp() + 900})
        }
        "/copilot_internal/user" => {
            assert_eq!(host, "api.github.com");
            assert_eq!(request.headers()["authorization"], format!("token {token}"));
            json!({"chat_enabled":true,"endpoints":{"api":format!("https://{PUBLIC_MODEL_HOST}")}})
        }
        "/user" | "/api/v3/user" => {
            assert_eq!(request.headers()["authorization"], format!("token {token}"));
            json!({"id":42,"login":"fixture-user"})
        }
        "/api/v3/copilot_internal/user" => {
            assert_eq!(request.headers()["authorization"], format!("token {token}"));
            json!({"chat_enabled": authority != INSTANCE_DENIED,
                "endpoints":{"api":format!("https://copilot-api.{authority}")}})
        }
        "/models" if host == PUBLIC_MODEL_HOST => {
            assert_eq!(request.headers()["authorization"], format!("Bearer {PUBLIC_SESSION}"));
            let mut public = fixture_model("fixture-public", "/chat/completions", true);
            public["capabilities"]["supports"]["reasoning_effort"] =
                json!(["medium", "high", "unrecognized-effort"]);
            json!({"data":[public]})
        }
        "/models" => {
            assert!(host.starts_with("copilot-api."));
            assert_eq!(request.headers()["authorization"], format!("Bearer {token}"));
            let mut rows = vec![fixture_model("fixture-messages", "/v1/messages", true)];
            if authority == INSTANCE_ONE {
                let mut responses = fixture_model("fixture-responses", "/responses", true);
                responses["capabilities"]["limits"] =
                    json!({"max_context_window_tokens":32768,"max_output_tokens":4096});
                rows.extend([
                    responses,
                    fixture_model("fixture-chat", "/chat/completions", true),
                    fixture_model("fixture-no-tools", "/chat/completions", false),
                    fixture_model("fixture-unknown-protocol", "/unknown", true),
                ]);
            }
            json!({"data":rows})
        }
        "/responses" => {
            assert_eq!(host, format!("copilot-api.{INSTANCE_ONE}"));
            assert_eq!(request.headers()["authorization"], format!("Bearer {token}"));
            let bytes = to_bytes(Body::new(request.into_body()), 64 * 1024).await.unwrap();
            let body: Value = serde_json::from_slice(&bytes).unwrap();
            assert_eq!(body["model"], "fixture-responses");
            let item = json!({"id":"msg_fixture","type":"message","role":"assistant","status":"completed",
                "content":[{"type":"output_text","text":"verified","annotations":[]}]});
            let wire = [
                json!({"type":"response.created","response":{"id":"resp_fixture","object":"response","model":"fixture-responses","status":"in_progress","output":[]}}),
                json!({"type":"response.output_item.added","output_index":0,
                    "item":{"id":"msg_fixture","type":"message","role":"assistant","status":"in_progress","content":[]}}),
                json!({"type":"response.content_part.added","item_id":"msg_fixture","output_index":0,
                    "content_index":0,"part":{"type":"output_text","text":"","annotations":[]}}),
                json!({"type":"response.output_text.delta","item_id":"msg_fixture","output_index":0,
                    "content_index":0,"delta":"verified"}),
                json!({"type":"response.content_part.done","item_id":"msg_fixture","output_index":0,
                    "content_index":0,"part":item["content"][0]}),
                json!({"type":"response.output_item.done","output_index":0,"item":item}),
                json!({"type":"response.completed","response":{"id":"resp_fixture","object":"response",
                    "model":"fixture-responses","status":"completed","output":[item]}}),
            ].into_iter().enumerate().map(|(index, mut event)| {
                event["sequence_number"] = json!(index);
                format!("event: {}\ndata: {event}\n\n", event["type"].as_str().unwrap())
            }).collect::<String>();
            return ([("content-type", "text/event-stream")], wire).into_response();
        }
        "/chat/completions" => {
            assert_eq!(host, PUBLIC_MODEL_HOST);
            assert_eq!(request.headers()["authorization"], format!("Bearer {PUBLIC_SESSION}"));
            let bytes = to_bytes(Body::new(request.into_body()), 64 * 1024).await.unwrap();
            let body: Value = serde_json::from_slice(&bytes).unwrap();
            assert_eq!(body["model"], "fixture-public");
            let wire = concat!(
                "data: {\"id\":\"fixture\",\"object\":\"chat.completion.chunk\",\"created\":1,\"model\":\"fixture-public\",\"choices\":[{\"index\":0,\"delta\":{\"role\":\"assistant\",\"content\":\"verified\"},\"finish_reason\":null}]}\n\n",
                "data: {\"id\":\"fixture\",\"object\":\"chat.completion.chunk\",\"created\":1,\"model\":\"fixture-public\",\"choices\":[{\"index\":0,\"delta\":{},\"finish_reason\":\"stop\"}]}\n\n",
                "data: [DONE]\n\n",
            );
            return ([("content-type", "text/event-stream")], wire).into_response();
        }
        "/v1/messages" => {
            assert!(host.starts_with("copilot-api."));
            assert!(matches!(authority, INSTANCE_ONE | INSTANCE_TWO));
            assert_eq!(request.headers()["authorization"], format!("Bearer {token}"));
            assert_eq!(request.headers()["x-initiator"], "agent");
            assert_eq!(request.headers()["anthropic-version"], "2023-06-01");
            let bytes = to_bytes(Body::new(request.into_body()), 64 * 1024).await.unwrap();
            let body: Value = serde_json::from_slice(&bytes).unwrap();
            assert_eq!(body["model"], "fixture-messages");
            assert_eq!(body["tools"][0]["name"], "lookup");
            assert!(body["messages"].to_string().contains("tool_result"));
            return ([("content-type", "text/event-stream")], tool_stream()).into_response();
        }
        _ => panic!("unexpected fixture endpoint {path}"),
    };
    axum::Json(reply).into_response()
}

fn fixture_model(id: &str, endpoint: &str, tools: bool) -> Value {
    json!({"id":id,"model_picker_enabled":true,"supported_endpoints":[endpoint],
    "capabilities":{
        "supports":{"tool_calls":tools,"streaming":true,"vision":false},
        "limits":{"max_prompt_tokens":16384,"max_output_tokens":4096}
    }})
}

fn tool_stream() -> String {
    [
        json!({"type":"message_start","message":{"id":"fixture-response","type":"message","role":"assistant","model":"fixture-messages","usage":{"input_tokens":2,"output_tokens":0},"content":[]}}),
        json!({"type":"content_block_start","index":0,"content_block":{"type":"tool_use","id":"call_fixture","name":"lookup","input":{}}}),
        json!({"type":"content_block_delta","index":0,"delta":{"type":"input_json_delta","partial_json":"{}"}}),
        json!({"type":"content_block_stop","index":0}),
        json!({"type":"message_delta","delta":{"stop_reason":"tool_use"},"usage":{"output_tokens":1}}),
        json!({"type":"message_stop"}),
    ].into_iter().map(|event| format!("event: {}\ndata: {event}\n\n", event["type"].as_str().unwrap())).collect()
}

const FIXTURE_CERT: &str = r#"-----BEGIN CERTIFICATE-----
MIIBcjCCARigAwIBAgIBATAKBggqhkjOPQQDAjAeMRwwGgYDVQQDDBNTaGlKdSBU
ZXN0IFByb3h5IENBMB4XDTIwMDEwMTAwMDAwMFoXDTQ1MDEwMTAwMDAwMFowFDES
MBAGA1UEAwwJbG9jYWxob3N0MFkwEwYHKoZIzj0CAQYIKoZIzj0DAQcDQgAE5yPv
TWMu+Z3lKFvNIEvjTJ02e+3VRVNf2tLoSALdeDZPH9RuhvzvqCyrAuHVGowlMrt6
ROhjCCiurmy3ivE0GaNRME8wDAYDVR0TAQH/BAIwADAOBgNVHQ8BAf8EBAMCB4Aw
EwYDVR0lBAwwCgYIKwYBBQUHAwEwGgYDVR0RBBMwEYIJbG9jYWxob3N0hwR/AAAB
MAoGCCqGSM49BAMCA0gAMEUCICjy5cqOnYdFUI8yXU3IY01Y9uemtjIGyHJQ4cXw
NRaoAiEA4T3WgOzeahGbyBYAaQ6Ue3GIqqe1Cpr/DeYhRj74MhI=
-----END CERTIFICATE-----
"#;

const FIXTURE_KEY: &str = r#"-----BEGIN PRIVATE KEY-----
MIGHAgEAMBMGByqGSM49AgEGCCqGSM49AwEHBG0wawIBAQQgU04FltSpN8mTy0ts
9weYVuj527KPBgDZYM6tObtsUgqhRANCAATnI+9NYy75neUoW80gS+NMnTZ77dVF
U1/a0uhIAt14Nk8f1G6G/O+oLKsC4dUajCUyu3pE6GMIKK6ubLeK8TQZ
-----END PRIVATE KEY-----
"#;

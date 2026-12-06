use crate::credential::BoundCredential;
use crate::provider_transport::{
    BoundRequest, CODEX_OAUTH_RESPONSES_URL, ProviderTransport, with_loopback_chatgpt,
};
use crate::{ConnectionRelayIdentity, RelayIdentity};
use agent_provider::provider;
use axum::body::{Bytes, to_bytes};
use axum::http::{HeaderMap, StatusCode};
use axum::response::Response;
use axum::{Router, routing::post};
use model_types::{ApiInfo, CatalogExecutionCapabilities, Model, ModelConnectionRef, ModelLimit};
use serde_json::{Value, json};
use tokio_util::sync::CancellationToken;
use tokio_util::task::AbortOnDropHandle;

const MODEL: &str = "selected";
const UPSTREAM_MODEL: &str = "account-model";
const CALL_ID: &str = "call_from_upstream";

fn reasoning_item() -> Value {
    json!({"type":"reasoning","id":"rs_fixture","summary":[],
        "encrypted_content":"fixture-encrypted-reasoning"})
}

fn account_model(binding: &ConnectionRelayIdentity) -> Model {
    let mut capabilities = provider::default_model_capabilities();
    capabilities.temperature = false;
    capabilities.toolcall = true;
    capabilities.reasoning = true;
    capabilities.catalog_execution = Some(CatalogExecutionCapabilities {
        input: Some(capabilities.input.clone()),
        tool_calls_unsupported: false,
        connection: Some(ModelConnectionRef {
            id: binding.connection_id.clone(),
            revision: binding.revision.clone(),
        }),
    });
    Model {
        id: MODEL.into(),
        provider_id: binding.relay.provider.clone(),
        api: ApiInfo {
            id: UPSTREAM_MODEL.into(),
            url: "https://api.openai.com/v1".into(),
            adapter: "openai-responses".into(),
            protocols: None,
        },
        name: "Selected model".into(),
        family: None,
        capabilities,
        cost: serde_json::from_value(json!({"input":0,"output":0,"cache":{"read":0,"write":0}}))
            .unwrap(),
        limit: ModelLimit { context: 2048, input: None, output: 128 },
        status: "active".into(),
        options: Default::default(),
        headers: Default::default(),
        release_date: String::new(),
        variants: Default::default(),
    }
}

fn messages_request() -> Value {
    json!({
        "model": MODEL,
        "max_tokens": 128,
        "temperature": 1,
        "stream": true,
        "system": "Use lookup.",
        "messages": [{"role":"user","content":[{"type":"text","text":"Find the value."}]}],
        "tools": [{"name":"lookup","description":"Find a value","input_schema":{
            "type":"object","properties":{"key":{"type":"string"}},"required":["key"]
        }}],
    })
}

fn responses_frames(request: &Value) -> String {
    let mut frames = vec![json!({"type":"response.created","response":{"id":"resp_fixture"}})];
    let continuation = request["input"]
        .as_array()
        .unwrap()
        .iter()
        .any(|item| item["type"] == "function_call_output");
    let output = if request["text"]["format"]["type"] == "json_schema" {
        vec![json!({"type":"message","id":"msg_json","role":"assistant","status":"completed",
            "content":[{"type":"output_text","text":r#"{"key":"value"}"#,"annotations":[]}]})]
    } else if continuation {
        vec![json!({"type":"message","id":"msg_reply","role":"assistant","status":"completed",
            "content":[{"type":"output_text","text":"Found the value.","annotations":[]}]})]
    } else {
        let reasoning = reasoning_item();
        frames.push(json!({"type":"response.output_item.added","output_index":0,
            "item":{"type":"reasoning","id":"rs_fixture","summary":[]}}));
        frames.push(json!({"type":"response.output_item.done","output_index":0,"item":reasoning}));
        frames.push(json!({"type":"response.output_item.added","output_index":1,
            "item":{"type":"function_call","id":"fc_lookup","call_id":CALL_ID,
                "name":"lookup","arguments":"","status":"in_progress"}}));
        frames.push(json!({"type":"response.function_call_arguments.delta","output_index":1,
            "item_id":"fc_lookup","delta":r#"{"key":"value"}"#}));
        vec![reasoning, json!({"type":"function_call","id":"fc_lookup","call_id":CALL_ID,"name":"lookup",
            "arguments":r#"{"key":"value"}"#,"status":"completed"})]
    };
    frames.push(json!({"type":"response.completed","response":{
        "id":"resp_fixture","status":"completed","model":UPSTREAM_MODEL,"output":output,
        "usage":{"input_tokens":2,"output_tokens":3,"total_tokens":5}
    }}));
    frames.into_iter().map(|frame| format!("data: {frame}\n\n")).collect()
}

async fn messages_events(response: Response) -> Vec<Value> {
    assert_eq!(response.headers()["content-type"], "text/event-stream");
    let bytes = to_bytes(response.into_body(), 16 * 1024).await.unwrap();
    std::str::from_utf8(&bytes)
        .unwrap()
        .lines()
        .filter_map(|line| line.strip_prefix("data: "))
        .map(|data| serde_json::from_str(data).unwrap())
        .collect()
}

#[tokio::test]
async fn claude_chatgpt_relay_streams_tools_within_the_bound_responses_contract() {
    let (capture, mut requests) = tokio::sync::mpsc::unbounded_channel();
    let upstream = move |headers: HeaderMap, bytes: Bytes| {
        let capture = capture.clone();
        async move {
            let bytes = if headers.get("content-encoding").is_some_and(|v| v == "zstd") {
                zstd::bulk::decompress(&bytes, 16 * 1024).unwrap().into()
            } else {
                bytes
            };
            let request = serde_json::from_slice::<Value>(&bytes).unwrap();
            let stream = responses_frames(&request);
            capture.send((headers, request)).unwrap();
            ([("content-type", "text/event-stream")], stream)
        }
    };
    let router = Router::new()
        .route("/v1/responses", post(upstream.clone()))
        .route("/backend-api/codex/responses", post(upstream));
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let _server = AbortOnDropHandle::new(tokio::spawn(async move {
        axum::serve(listener, router).await.unwrap();
    }));
    let binding = ConnectionRelayIdentity {
        relay: RelayIdentity {
            tenant: Default::default(),
            project: "project".into(),
            session: "session:claude".into(),
            provider: "openai".into(),
            model: MODEL.into(),
            generation: 1,
        },
        connection_id: "subscription".into(),
        revision: "selected-revision".into(),
    };
    let model = account_model(&binding);
    let credential = BoundCredential::chatgpt("fixture-subscription").unwrap();
    let transport = ProviderTransport::new().unwrap();
    let execute = |binding, model, body: Value| {
        let transport = &transport;
        let credential = &credential;
        async move {
            with_loopback_chatgpt(
                address,
                transport.execute_bound(
                    binding,
                    model,
                    credential,
                    "/v1/messages",
                    body.to_string().as_bytes(),
                    CancellationToken::new(),
                ),
            )
            .await
        }
    };

    let mut request = messages_request();
    let first = messages_events(execute(&binding, &model, request.clone()).await.unwrap()).await;
    let (headers, outgoing) = requests.try_recv().unwrap();
    assert_eq!(headers["authorization"], "Bearer fixture-subscription");
    assert!(!headers.contains_key("x-api-key"));
    assert_eq!(outgoing["model"], UPSTREAM_MODEL);
    assert_eq!(outgoing["instructions"], "Use lookup.");
    assert_eq!(outgoing["store"], false);
    assert_eq!(outgoing["stream"], true);
    assert_eq!(outgoing["tools"][0]["type"], "function");
    assert_eq!(outgoing["tools"][0]["name"], "lookup");
    assert!(outgoing.get("max_output_tokens").is_none());
    assert!(outgoing.get("temperature").is_none());
    assert_eq!(first[first.len() - 2]["delta"]["stop_reason"], "tool_use");
    assert_eq!(first.last().unwrap()["type"], "message_stop");
    let tool = &first.iter().find(|event| event["content_block"]["type"] == "tool_use").unwrap()["content_block"];
    assert_eq!(tool["id"], CALL_ID);
    let arguments: String =
        first.iter().filter_map(|event| event["delta"]["partial_json"].as_str()).collect();
    let input: Value = serde_json::from_str(&arguments).unwrap();
    assert_eq!(input, json!({"key":"value"}));

    let signature = first.iter().find_map(|event| event["delta"]["signature"].as_str()).unwrap();
    request["messages"].as_array_mut().unwrap().extend([
        json!({"role":"assistant","content":[{"type":"thinking","thinking":"","signature":signature},
            {"type":"tool_use","id":tool["id"],
            "name":tool["name"],"input":input}]}),
        json!({"role":"user","content":[{"type":"tool_result","tool_use_id":tool["id"],
            "content":"found"}]}),
    ]);
    let mut invalid_replay = request.clone();
    invalid_replay["messages"][1]["content"][0]["signature"] = "foreign-signature".into();
    assert_eq!(
        execute(&binding, &model, invalid_replay).await.unwrap_err(),
        StatusCode::UNPROCESSABLE_ENTITY
    );
    assert!(requests.try_recv().is_err());

    let second = messages_events(execute(&binding, &model, request).await.unwrap()).await;
    let (headers, outgoing) = requests.try_recv().unwrap();
    assert_eq!(headers["authorization"], "Bearer fixture-subscription");
    let input = outgoing["input"].as_array().unwrap();
    assert_eq!(input[1], reasoning_item());
    assert_eq!(input[2]["type"], "function_call");
    assert_eq!(input[2]["call_id"], CALL_ID);
    assert_eq!(input[3], json!({"type":"function_call_output","call_id":CALL_ID,"output":"found"}));
    assert!(second.iter().any(|event| event["delta"]["text"] == "Found the value."));
    assert_eq!(second[second.len() - 2]["delta"]["stop_reason"], "end_turn");
    assert_eq!(second.last().unwrap()["type"], "message_stop");

    let mut structured = messages_request();
    let schema = json!({"type":"object","properties":{"key":{"type":"string"}},
        "required":["key"],"additionalProperties":false});
    structured["stream"] = false.into();
    structured["output_config"] = json!({"format":{"type":"json_schema","schema":schema}});
    let json_response = execute(&binding, &model, structured).await.unwrap();
    assert_eq!(json_response.headers()["content-type"], "application/json");
    let (_, outgoing) = requests.try_recv().unwrap();
    assert_eq!(outgoing["stream"], true);
    assert_eq!(outgoing["text"]["format"]["schema"], schema);
    let response = to_bytes(json_response.into_body(), 8192).await.unwrap();
    let response: Value = serde_json::from_slice(&response).unwrap();
    assert_eq!(response["model"], MODEL);
    assert_eq!(response["content"][0]["text"], r#"{"key":"value"}"#);
    assert_eq!(response["stop_reason"], "end_turn");

    let mut oauth_model = model.clone();
    oauth_model.api.url = "https://chatgpt.com/backend-api/codex".into();
    oauth_model.capabilities.input.image = true;
    oauth_model.capabilities.catalog_execution.as_mut().unwrap().input =
        Some(oauth_model.capabilities.input.clone());
    oauth_model.capabilities.reasoning = true;
    oauth_model.capabilities.reasoning_options = Some(vec![model_types::ReasoningOption::Effort {
        values: vec!["high".into(), "max".into()],
    }]);
    let mut headers = HeaderMap::new();
    headers.insert("authorization", "Bearer fixture-oauth".parse().unwrap());
    let oauth = BoundCredential::codex(
        CODEX_OAUTH_RESPONSES_URL.parse().unwrap(),
        headers,
        crate::quota_gate::Account(Default::default(), "claude".into(), "fixture".into(), "account".into()),
    ).unwrap();
    let mut screenshot = messages_request();
    screenshot["messages"][0]["content"].as_array_mut().unwrap().push(json!({
        "type":"image","source":{"type":"base64","media_type":"image/png","data":"AAAA"}
    }));
    let screenshot = screenshot.to_string();
    for effort in [Some("max"), None, Some("low")] {
        let result = with_loopback_chatgpt(address, transport.execute_bound_request(
            &binding,
            &oauth_model,
            &oauth,
            BoundRequest {
                path: "/v1/messages",
                body: screenshot.as_bytes(),
                claude_responses_effort: effort,
            },
            CancellationToken::new(),
        )).await;
        if effort == Some("low") {
            assert_eq!(result.unwrap_err(), StatusCode::UNPROCESSABLE_ENTITY);
            continue;
        }
        let events = messages_events(result.unwrap()).await;
        let (headers, outgoing) = requests.try_recv().unwrap();
        assert_eq!(headers["authorization"], "Bearer fixture-oauth");
        assert_eq!(outgoing["reasoning"]["effort"].as_str(), effort);
        assert_eq!(outgoing["input"][0]["content"][1], json!({
            "type":"input_image","image_url":"data:image/png;base64,AAAA"
        }));
        assert_eq!(outgoing["model"], UPSTREAM_MODEL);
        assert_eq!(outgoing["store"], false);
        assert_eq!(events[events.len() - 2]["delta"]["stop_reason"], "tool_use");
    }

    for (field, value) in [
        ("temperature", json!(0.2)),
        ("top_p", json!(0.5)),
        ("thinking", json!({"type":"disabled"})),
        ("max_tokens", json!(129)),
        ("output_config", json!({"effort":"high"})),
        (
            "messages",
            json!([{"role":"user","content":[{"type":"image","source":{
                "type":"base64","media_type":"image/png","data":"AAAA"
            }}]}]),
        ),
    ] {
        let mut invalid = messages_request();
        invalid[field] = value;
        assert_eq!(
            execute(&binding, &model, invalid).await.unwrap_err(),
            StatusCode::UNPROCESSABLE_ENTITY,
            "accepted {field}"
        );
    }

    let mut ordinary = binding.clone();
    ordinary.relay.session = "session:ordinary".into();
    assert_eq!(
        execute(&ordinary, &model, messages_request()).await.unwrap_err(),
        StatusCode::UNPROCESSABLE_ENTITY
    );
    let mut revoked = binding.clone();
    revoked.revision = "old-revision".into();
    assert_eq!(
        execute(&revoked, &model, messages_request()).await.unwrap_err(),
        StatusCode::FORBIDDEN
    );
    let mut wrong_endpoint = model.clone();
    wrong_endpoint.api.url = "https://example.invalid/v1".into();
    assert_eq!(
        execute(&binding, &wrong_endpoint, messages_request()).await.unwrap_err(),
        StatusCode::FORBIDDEN
    );
    assert!(requests.try_recv().is_err());
}

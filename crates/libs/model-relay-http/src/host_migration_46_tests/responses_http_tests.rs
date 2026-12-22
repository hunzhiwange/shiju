use super::*;
use axum::{
    Router,
    body::{Body, Bytes},
    http::HeaderMap,
    response::Response,
    routing::post,
};
use futures_util::StreamExt;
use serde_json::{Value, json};
use std::{sync::Arc, time::Duration};
use tokio_util::sync::CancellationToken;

struct EnvGuard(Option<std::ffi::OsString>, Option<std::ffi::OsString>);
impl Drop for EnvGuard {
    fn drop(&mut self) {
        unsafe {
            agent_env::remove("SHIJU_RELAY_RESPONSES_TEST_KEY");
            match self.1.take() {
                Some(v) => {
                    agent_env::set(
                        "SHIJU_RELAY_RESPONSES_TEST_KEY",
                        v.to_string_lossy().to_string(),
                    );
                    std::env::set_var("SHIJU_RELAY_RESPONSES_TEST_KEY", v);
                }
                None => std::env::remove_var("SHIJU_RELAY_RESPONSES_TEST_KEY"),
            }
            match self.0.take() {
                Some(v) => std::env::set_var("VIBEWINDOW_CONFIG_DIR", v),
                None => std::env::remove_var("VIBEWINDOW_CONFIG_DIR"),
            }
        }
    }
}
fn reply(value: Value) -> Response {
    Response::builder()
        .header("content-type", "application/json")
        .body(Body::from(value.to_string()))
        .unwrap()
}
fn sse(wire: String, wait: bool) -> Response {
    let chunks = wire
        .as_bytes()
        .chunks(7)
        .map(|v| Ok::<_, std::io::Error>(Bytes::copy_from_slice(v)))
        .collect::<Vec<_>>();
    let stream = futures_util::stream::iter(chunks);
    let body = if wait {
        Body::from_stream(stream.chain(futures_util::stream::pending()))
    } else {
        Body::from_stream(stream)
    };
    Response::builder().header("content-type", "text/event-stream").body(body).unwrap()
}

#[tokio::test]
async fn aggregation_t25_authorized_codex_chat_replays_compaction_over_http() {
    let _lock = super::global_async_env_lock().lock().await;
    let dir = tempfile::tempdir().unwrap();
    let _env = EnvGuard(
        std::env::var_os("VIBEWINDOW_CONFIG_DIR"),
        std::env::var_os("SHIJU_RELAY_RESPONSES_TEST_KEY"),
    );
    unsafe {
        std::env::set_var("VIBEWINDOW_CONFIG_DIR", dir.path().join("config"));
        std::env::set_var("SHIJU_RELAY_RESPONSES_TEST_KEY", "fixture-secret");
        agent_env::set("SHIJU_RELAY_RESPONSES_TEST_KEY", "fixture-secret");
    }
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let (record, mut requests) = tokio::sync::mpsc::unbounded_channel();
    let router = Router::new().route(
        "/v1/chat/completions",
        post(move |axum::Json(body): axum::Json<Value>| async move {
            record.send(body).unwrap();
            reply(json!({"id":"chat-id","choices":[{"message":{
                "role":"assistant","content":"continued"
            },"finish_reason":"stop"}],"usage":{"prompt_tokens":2,"completion_tokens":1}}))
        }),
    );
    let stop = CancellationToken::new();
    let upstream = tokio::spawn({
        let stop = stop.clone();
        async move {
            axum::serve(listener, router).with_graceful_shutdown(stop.cancelled_owned()).await.unwrap();
        }
    });
    let tenant = vw_api_transport::TenantScope::new("compaction", "fixture").unwrap();
    let root = dir.path().join("project");
    std::fs::create_dir(&root).unwrap();
    let (project, _) = agent_project::from_directory(&tenant, &root).await.unwrap();
    agent_config::runtime::update_project_for_tenant(
        &tenant,
        &root,
        json!({"providers":{"relay-responses":{
            "api":format!("http://{address}/v1/chat/completions"),
            "env":["SHIJU_RELAY_RESPONSES_TEST_KEY"],
            "models":{"selected":{"id":"wire-model","status":"active"}}
        }}}),
    )
    .await
    .unwrap();
    let context = agent_project::instance::Context {
        directory: root.to_string_lossy().into(),
        worktree: project.worktree.clone(),
        project: project.clone(),
    };
    let binding = RelayBinding::new(
        RelayIdentity {
            tenant,
            project: project.id,
            session: "fixture:codex".into(),
            provider: "relay-responses".into(),
            model: "selected".into(),
            generation: 1,
        },
        Duration::from_secs(60),
    )
    .unwrap();
    let backend = Arc::new(ProviderRelayBackend::new().unwrap());
    let server = RelayServer::start(binding.clone(), backend, context).await.unwrap();
    let client =
        reqwest::Client::builder().no_proxy().timeout(Duration::from_secs(10)).build().unwrap();
    let url = format!("http://{}/v1/responses", server.address());
    let body = json!({"model":"selected","input":[
        {"type":"compaction","encrypted_content":"ccswitch-compaction-v1:5bey5L-d5a2Y"},
        {"type":"compaction","encrypted_content":"foreign-fixture"}
    ]});
    assert_eq!(
        client.post(&url).json(&body).send().await.unwrap().status(),
        reqwest::StatusCode::UNAUTHORIZED
    );
    assert!(requests.try_recv().is_err());
    let response: Value = client
        .post(&url)
        .bearer_auth(binding.bearer_token())
        .json(&body)
        .send()
        .await
        .unwrap()
        .error_for_status()
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(response["output"][0]["content"][0]["text"], "continued");
    let sent = requests.try_recv().unwrap();
    assert_eq!(sent["model"], "wire-model");
    assert!(sent["messages"][0]["content"].as_str().unwrap().ends_with("\n已保存"));
    assert!(sent["messages"][1]["content"].as_str().unwrap().contains("cannot read"));
    assert!(!sent.to_string().contains("foreign-fixture"));
    stop.cancel();
    upstream.await.unwrap();
    let response =
        client.post(&url).bearer_auth(binding.bearer_token()).json(&body).send().await.unwrap();
    assert_eq!(response.status(), 502);
    assert_eq!(
        response.json::<Value>().await.unwrap()["error"]["code"],
        "upstream_connection_failed"
    );
    server.shutdown().await.unwrap();
}

#[tokio::test]
async fn model_protocol_017_responses_http_roundtrip_stream_errors_cancel_and_ownership() {
    let _lock = super::global_async_env_lock().lock().await;
    let dir = tempfile::tempdir().unwrap();
    let _env = EnvGuard(
        std::env::var_os("VIBEWINDOW_CONFIG_DIR"),
        std::env::var_os("SHIJU_RELAY_RESPONSES_TEST_KEY"),
    );
    unsafe {
        std::env::set_var("VIBEWINDOW_CONFIG_DIR", dir.path().join("config"));
        std::env::set_var("SHIJU_RELAY_RESPONSES_TEST_KEY", "fixture-secret");
        agent_env::set("SHIJU_RELAY_RESPONSES_TEST_KEY", "fixture-secret");
    }
    let captured = Arc::new(parking_lot::Mutex::new(Vec::new()));
    let calls = captured.clone();
    let router = Router::new().route("/v1/chat/completions", post(move |headers: HeaderMap, bytes: Bytes| {
        let calls = calls.clone();
        async move {
            let body: Value = serde_json::from_slice(&bytes).unwrap();
            calls.lock().push((headers,body.clone()));
            let prompt = body["messages"].as_array().unwrap().last().unwrap()["content"].as_str().unwrap_or("").to_owned();
            if prompt == "error" { return Response::builder().status(500).body(Body::from("private upstream secret")).unwrap(); }
            if matches!(prompt.as_str(), "long stream" | "oversized output" | "oversized event") {
                let (text, count) = match prompt.as_str() {
                    "long stream" => ("x".into(), 24_000),
                    "oversized output" => ("x".repeat(2 * 1024 * 1024 + 1), 2),
                    _ => ("x".repeat(4 * 1024 * 1024), 1),
                };
                let frame = json!({"id":"chatcmpl-fixture","object":"chat.completion.chunk",
                    "created":123,"model":"wire-model","choices":[{"index":0,
                    "delta":{"content":text},"logprobs":null,"finish_reason":null}],"usage":null});
                let terminal = json!({"choices":[{"index":0,"delta":{},"finish_reason":"stop"}],
                    "usage":{"prompt_tokens":8,"completion_tokens":count}});
                let wire = format!("{}data: {terminal}\n\ndata: [DONE]\n\n",
                    format!("data: {frame}\n\n").repeat(count));
                assert!(wire.len() > 4 * 1024 * 1024);
                return Response::builder().header("content-type", "text/event-stream")
                    .body(Body::from(wire)).unwrap();
            }
            if body["tools"].as_array().is_some_and(|tools| {
                tools.iter().any(|tool| tool["function"]["name"] == "apply_patch")
            }) {
                let frames = [
                    json!({"choices":[{"index":0,"delta":{"role":"assistant","reasoning_content":"Inspect "}}]}),
                    json!({"choices":[{"index":0,"delta":{"reasoning_content":"the file."}}]}),
                    json!({"choices":[{"index":0,"delta":{"content":"I found it."}}]}),
                    json!({"choices":[{"index":0,"delta":{"reasoning_content":" Apply the patch."}}]}),
                    json!({"choices":[{"index":0,"delta":{"tool_calls":[{"index":0,"id":"patch-1","type":"function","function":{"name":"apply_patch","arguments":"{\"input\":"}}]}}]}),
                    json!({"choices":[{"index":0,"delta":{"tool_calls":[{"index":0,"function":{"arguments":"\"*** Begin Patch\\n*** End Patch\"}"}}]},"finish_reason":"tool_calls"}]}),
                    json!({"choices":[],"usage":{"prompt_tokens":8,"completion_tokens":5}})
                ];
                if prompt == "wait for reasoning" {
                    return sse(format!("data: {}\n\n", frames[0]), true);
                }
                let mut wire = frames.iter().map(|frame| format!("data: {frame}\n\n")).collect::<String>();
                wire.push_str("data: [DONE]\n\n");
                return sse(wire, false);
            }
            if body["stream"] == true {
                let values = [
                    json!({"id":"chat-id","choices":[{"index":0,"delta":{"role":"assistant","content":"你"}}]}),
                    json!({"id":"chat-id","choices":[{"index":0,"delta":{"content":"好","tool_calls":[{"index":0,"id":"call-a","type":"function","function":{"name":"lookup","arguments":"{\"city\":"}},{"index":1,"id":"call-b","type":"function","function":{"name":"other","arguments":"{}"}}]}}]}),
                    json!({"id":"chat-id","choices":[{"index":0,"delta":{"tool_calls":[{"index":0,"function":{"arguments":"\"杭州\"}"}}]},"finish_reason":"tool_calls"}]}),
                    json!({"id":"chat-id","choices":[],"usage":{"prompt_tokens":7,"completion_tokens":3,"total_tokens":10}})
                ];
                let mut wire = values.iter().map(|v| format!("data: {v}\r\n\r\n")).collect::<String>();
                if prompt != "wait" && prompt != "truncated" { wire.push_str("data: [DONE]\r\n\r\n"); }
                return sse(wire, prompt == "wait");
            }
            reply(json!({"id":"chat-id","choices":[{"message":{"role":"assistant","content":"answer","tool_calls":[{"id":"call-a","type":"function","function":{"name":"lookup","arguments":"{\"city\":\"杭州\"}"}}]},"finish_reason":if prompt=="length" {"length"} else {"tool_calls"}}],"usage":{"prompt_tokens":7,"completion_tokens":3,"total_tokens":10}}))
        }
    }));
    let calls = captured.clone();
    let router=router.route("/v1/responses",post(move |headers:HeaderMap,bytes:Bytes| {
        let calls=calls.clone();
        async move {
            let body:Value=serde_json::from_slice(&bytes).unwrap();
            calls.lock().push((headers,body.clone()));
            if let Some(code @ ("model_not_found" | "context_length_exceeded" | "private-code")) =
                body["input"].as_str()
            {
                return Response::builder()
                    .status(400)
                    .header("content-type", "application/json")
                    .header("x-upstream-secret", "private header")
                    .body(Body::from(json!({"error": {
                        "code": code, "message": "private upstream message", "param": "private field"
                    }}).to_string()))
                    .unwrap();
            }
            let response=json!({"id":"resp-native","object":"response","model":"wire-model","status":"completed","previous_response_id":body.get("previous_response_id").cloned().unwrap_or(Value::Null),"output":[{"type":"reasoning","id":"rs-a","encrypted_content":"native-signature","summary":[]}],"usage":{"input_tokens":2,"output_tokens":1,"total_tokens":3},"vendor_extension":{"kept":true}});
            if body["stream"]==true {
                let frames=[json!({"type":"response.created","sequence_number":0,"response":{"id":"resp-native","object":"response","model":"wire-model","status":"in_progress","output":[]}}),json!({"type":"response.completed","sequence_number":1,"response":response})];
                sse(frames.iter().map(|v|format!("event: {}\ndata: {v}\n\n",v["type"].as_str().unwrap())).collect(),false)
            } else { reply(response) }
        }
    }));
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let stop = CancellationToken::new();
    let stopping = stop.clone();
    let upstream = tokio::spawn(async move {
        axum::serve(listener, router)
            .with_graceful_shutdown(stopping.cancelled_owned())
            .await
            .unwrap();
    });
    let tenant = vw_api_transport::TenantScope::new("responses", "one").unwrap();
    let root = dir.path().join("project");
    std::fs::create_dir(&root).unwrap();
    let (project, _) = agent_project::from_directory(&tenant, &root).await.unwrap();
    agent_config::runtime::update_project_for_tenant(&tenant,&root,json!({"providers":{"relay-responses":{"api":format!("http://{address}/v1/chat/completions"),"env":["SHIJU_RELAY_RESPONSES_TEST_KEY"],"models":{"selected":{"id":"wire-model","status":"active","tool_call":true,"reasoning":true}}}}})).await.unwrap();
    let context = agent_project::instance::Context {
        directory: root.to_string_lossy().into(),
        worktree: project.worktree.clone(),
        project: project.clone(),
    };
    let identity = RelayIdentity {
        tenant: tenant.clone(),
        project: project.id,
        session: "one".into(),
        provider: "relay-responses".into(),
        model: "selected".into(),
        generation: 1,
    };
    let backend = Arc::new(ProviderRelayBackend::new().unwrap());
    let binding = RelayBinding::new(identity.clone(), Duration::from_secs(60)).unwrap();
    let server =
        RelayServer::start(binding.clone(), backend.clone(), context.clone()).await.unwrap();
    let url = format!("http://{}/v1/responses", server.address());
    let client = reqwest::Client::builder().no_proxy().build().unwrap();
    let mut body = json!({"model":"selected","instructions":"Be concise","input":[{"role":"user","content":[{"type":"input_text","text":"hello"}]},{"type":"function_call","call_id":"call-a","name":"lookup","arguments":"{\"city\":\"杭州\"}"},{"type":"function_call_output","call_id":"call-a","output":"sunny"}],"tools":[{"type":"function","name":"lookup","parameters":{"type":"object"}}],"max_output_tokens":64,"store":false});
    let result =
        client.post(&url).bearer_auth(binding.bearer_token()).json(&body).send().await.unwrap();
    assert_eq!(result.status(), 200);
    let result: Value = result.json().await.unwrap();
    assert_eq!(result["model"], "selected");
    assert_eq!(result["output"][0]["content"][0]["text"], "answer");
    assert_eq!(result["output"][1]["call_id"], "call-a");
    assert_eq!(
        serde_json::from_str::<Value>(result["output"][1]["arguments"].as_str().unwrap()).unwrap(),
        json!({"city":"杭州"})
    );
    assert_eq!(result["usage"]["input_tokens"], 7);
    {
        let calls = captured.lock();
        assert_eq!(calls.len(), 1);
        assert_eq!(calls[0].0["authorization"], "Bearer fixture-secret");
        assert_eq!(calls[0].1["model"], "wire-model");
        assert_eq!(
            calls[0].1["messages"][3],
            json!({"role":"tool","tool_call_id":"call-a","content":"sunny"})
        );
    }
    body["stream"] = true.into();
    let wire = client
        .post(&url)
        .bearer_auth(binding.bearer_token())
        .json(&body)
        .send()
        .await
        .unwrap()
        .text()
        .await
        .unwrap();
    let events = parse_events(&wire);
    assert_eq!(events[0]["type"], "response.created");
    assert_eq!(events.last().unwrap()["type"], "response.completed");
    for (n, event) in events.iter().enumerate() {
        assert_eq!(event["sequence_number"], n);
    }
    assert_eq!(
        events
            .iter()
            .filter(|e| e["type"] == "response.output_text.delta")
            .map(|e| e["delta"].as_str().unwrap())
            .collect::<String>(),
        "你好"
    );
    let completed = &events.last().unwrap()["response"];
    assert_eq!(completed["output"].as_array().unwrap().len(), 3);
    assert_eq!(completed["output"][1]["arguments"], "{\"city\":\"杭州\"}");
    assert_eq!(completed["output"][2]["call_id"], "call-b");
    assert_eq!(completed["usage"]["total_tokens"], 10);
    assert!(!wire.contains("wire-model"));
    for bad in [
        json!({"previous_response_id":"resp-another-session"}),
        json!({"tools":[{"type":"web_search"}]}),
        json!({"input":[{"type":"reasoning","encrypted_content":"signature"}]}),
        json!({"input":[{"role":"user","content":[{"type":"input_image","image_url":"https://example.invalid"}]}]}),
    ] {
        let mut request = body.clone();
        request.as_object_mut().unwrap().extend(bad.as_object().unwrap().clone());
        let response = client
            .post(&url)
            .bearer_auth(binding.bearer_token())
            .json(&request)
            .send()
            .await
            .unwrap();
        assert_eq!(response.status(), 422);
        assert!(response.json::<Value>().await.unwrap()["error"]["message"].is_string());
    }
    assert_eq!(captured.lock().len(), 2);
    body["input"] = json!("error");
    body["stream"] = false.into();
    let response =
        client.post(&url).bearer_auth(binding.bearer_token()).json(&body).send().await.unwrap();
    assert_eq!(response.status(), 502);
    let error = response.text().await.unwrap();
    assert!(!error.contains("private"));
    assert_eq!(serde_json::from_str::<Value>(&error).unwrap()["error"]["code"], "relay_error");
    body["input"] = json!("length");
    let result: Value = client
        .post(&url)
        .bearer_auth(binding.bearer_token())
        .json(&body)
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(result["status"], "incomplete");
    assert_eq!(result["incomplete_details"]["reason"], "max_output_tokens");
    body["input"] = json!("truncated");
    body["stream"] = true.into();
    let wire = client
        .post(&url)
        .bearer_auth(binding.bearer_token())
        .json(&body)
        .send()
        .await
        .unwrap()
        .text()
        .await
        .unwrap();
    let events = parse_events(&wire);
    assert_eq!(events.last().unwrap()["type"], "response.failed");
    assert_eq!(
        events.last().unwrap()["response"]["error"]["message"],
        "Upstream Responses stream ended without a completion event"
    );
    let codex = RelayBinding::new(
        RelayIdentity { session: "one:codex".into(), ..identity.clone() },
        Duration::from_secs(60),
    )
    .unwrap();
    let codex_server =
        RelayServer::start(codex.clone(), backend.clone(), context.clone()).await.unwrap();
    let codex_url = format!("http://{}/v1/responses", codex_server.address());
    for prompt in ["long stream", "oversized output", "oversized event"] {
        let wire = client
            .post(&codex_url)
            .bearer_auth(codex.bearer_token())
            .json(&json!({"model":"selected","input":prompt,"stream":true,"store":false}))
            .send()
            .await
            .unwrap()
            .error_for_status()
            .unwrap()
            .text()
            .await
            .unwrap();
        let events = parse_events(&wire);
        let terminal = events.last().unwrap();
        if prompt == "long stream" {
            assert_eq!(terminal["type"], "response.completed");
            assert_eq!(terminal["response"]["output"][0]["content"][0]["text"], "x".repeat(24_000));
        } else {
            assert_eq!(terminal["type"], "response.failed");
            assert_eq!(
                terminal["response"]["error"]["message"],
                "Upstream Responses event or output exceeded the relay size limit"
            );
        }
    }
    let request = json!({"model":"selected","input":[
        {"type":"message","id":"dev-1","role":"developer","content":"policy"},
        {"type":"message","role":"user","content":"edit the file"}
    ],"stream":true,"store":false,"tools":[
        {"type":"custom","name":"apply_patch","format":{"type":"text"}}
    ],"reasoning":{"effort":"medium","summary":"auto"},
    "include":["reasoning.encrypted_content"],"client_metadata":{"client":"private"},
    "prompt_cache_key":"private-session"});
    let mut waiting_request = request.clone();
    waiting_request["input"][1]["content"] = "wait for reasoning".into();
    let mut pending = client
        .post(&codex_url)
        .bearer_auth(codex.bearer_token())
        .json(&waiting_request)
        .send()
        .await
        .unwrap()
        .error_for_status()
        .unwrap()
        .bytes_stream();
    tokio::time::timeout(Duration::from_secs(2), async {
        let mut wire = String::new();
        while let Some(chunk) = pending.next().await {
            wire.push_str(std::str::from_utf8(&chunk.unwrap()).unwrap());
            let Some((complete, _)) = wire.rsplit_once("\n\n") else {
                continue;
            };
            if parse_events(complete).iter().any(|event| {
                event["type"] == "response.reasoning_summary_text.delta"
                    && event["delta"] == "Inspect "
            }) {
                return;
            }
        }
        panic!("stream ended before emitting a reasoning delta");
    })
    .await
    .expect("reasoning delta must arrive while the upstream stream is open");
    drop(pending);
    let wire = client
        .post(&codex_url)
        .bearer_auth(codex.bearer_token())
        .json(&request)
        .send()
        .await
        .unwrap()
        .error_for_status()
        .unwrap()
        .text()
        .await
        .unwrap();
    let events = parse_events(&wire);
    let item_events = events
        .iter()
        .filter(|event| {
            matches!(
                event["type"].as_str(),
                Some("response.output_item.added" | "response.output_item.done")
            )
        })
        .map(|event| (event["output_index"].as_u64().unwrap(), event["type"].as_str().unwrap()))
        .collect::<Vec<_>>();
    assert_eq!(
        item_events,
        (0..4)
            .flat_map(|index| {
                [(index, "response.output_item.added"), (index, "response.output_item.done")]
            })
            .collect::<Vec<_>>()
    );
    let deltas = events
        .iter()
        .filter(|event| event["type"] == "response.reasoning_summary_text.delta")
        .map(|event| {
            assert_eq!(event["summary_index"], 0);
            (event["output_index"].as_u64().unwrap(), event["delta"].as_str().unwrap())
        })
        .collect::<Vec<_>>();
    assert_eq!(deltas, [(0, "Inspect "), (0, "the file."), (2, " Apply the patch.")]);
    assert!(events.iter().any(|event| event["type"] == "response.custom_tool_call_input.delta"
        && event["delta"] == "*** Begin Patch\n*** End Patch"));
    let result = &events.last().unwrap()["response"];
    assert_eq!(result["status"], "completed");
    assert_eq!(result["output"][0]["type"], "reasoning");
    assert_eq!(result["output"][1]["content"][0]["text"], "I found it.");
    assert_eq!(result["output"][2]["summary"][0]["text"], " Apply the patch.");
    assert_eq!(result["output"][3]["call_id"], "patch-1");
    let mut replay = request.clone();
    let items = replay["input"].as_array_mut().unwrap();
    let mut reasoning = result["output"][0].clone();
    reasoning["content"] = Value::Null;
    reasoning["encrypted_content"] = Value::Null;
    items.push(reasoning);
    items.extend(result["output"].as_array().unwrap()[1..].iter().cloned());
    items.push(json!({"type":"custom_tool_call_output","call_id":"patch-1","output":"done"}));
    client
        .post(&codex_url)
        .bearer_auth(codex.bearer_token())
        .json(&replay)
        .send()
        .await
        .unwrap()
        .error_for_status()
        .unwrap()
        .bytes()
        .await
        .unwrap();
    {
        let calls = captured.lock();
        let sent = &calls.last().unwrap().1;
        assert!(sent.get("prompt_cache_key").is_none());
        assert!(sent.get("client_metadata").is_none());
        assert_eq!(sent["messages"][0]["role"], "system");
        assert_eq!(sent["messages"][2]["reasoning_content"], "Inspect the file. Apply the patch.");
        assert_eq!(sent["messages"][2]["content"], "I found it.");
        assert_eq!(sent["messages"][2]["tool_calls"][0]["id"], "patch-1");
        assert_eq!(sent["messages"][3]["tool_call_id"], "patch-1");
    }
    let next_turn = json!({"model":"selected","input":[
        {"type":"message","role":"user","content":"previous turn"},
        {"type":"message","role":"assistant","content":[
            {"type":"output_text","text":"finished","annotations":[],"logprobs":[]}
        ]},
        {"type":"message","role":"user","content":"next turn"}
    ]});
    client
        .post(&codex_url)
        .bearer_auth(codex.bearer_token())
        .json(&next_turn)
        .send()
        .await
        .unwrap()
        .error_for_status()
        .unwrap();
    drop(codex_server);
    agent_config::runtime::update_project_for_tenant(&tenant,&root,json!({"providers":{"relay-responses":{"api":format!("http://{address}/v1/responses"),"adapter":"openai-responses","models":{"selected":{"reasoning":true,"tool_call":true}}}}})).await.unwrap();
    body = json!({"model":"selected","input":"hello","store":true,"include":["reasoning.encrypted_content"]});
    let result: Value = client
        .post(&url)
        .bearer_auth(binding.bearer_token())
        .json(&body)
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(result["output"][0]["encrypted_content"], "native-signature");
    assert_eq!(result["vendor_extension"]["kept"], true);
    assert_eq!(result["model"], "selected");
    for (input, code) in [
        ("model_not_found", "model_not_found"),
        ("context_length_exceeded", "context_length_exceeded"),
        ("private-code", "relay_error"),
    ] {
        let rejection = client
            .post(&url)
            .bearer_auth(binding.bearer_token())
            .json(&json!({"model":"selected","input":input,"stream":true}))
            .send()
            .await
            .unwrap();
        assert_eq!(rejection.status(), 400);
        assert!(!rejection.headers().contains_key("x-upstream-secret"));
        let error: Value = rejection.json().await.unwrap();
        assert_eq!(error["error"]["type"], "invalid_request_error");
        assert_eq!(error["error"]["code"], code);
        assert!(error["error"]["param"].is_null());
        assert!(!error.to_string().contains("private"));
    }
    let inline = json!({"model":"selected","input":[
        {"type":"message","id":"client-developer","role":"developer","content":[{"type":"input_text","text":"policy"}]},
        {"type":"message","id":"client-user","role":"user","content":[{"type":"input_text","text":"hello"}]},
        {"type":"function_call","id":"prior-lease-call","call_id":"a","name":"read","arguments":"{}"},
        {"type":"function_call_output","id":"client-output","call_id":"a","output":"contents"}
    ]});
    let response =
        client.post(&url).bearer_auth(binding.bearer_token()).json(&inline).send().await.unwrap();
    assert_eq!(response.status(), 200);
    let sent = captured.lock().last().unwrap().1.clone();
    let mut expected = inline["input"].clone();
    for item in expected.as_array_mut().unwrap() {
        item.as_object_mut().unwrap().remove("id");
    }
    assert_eq!(sent["input"], expected);
    let before = captured.lock().len();
    for item in [
        json!({"type":"item_reference","id":"client-user","role":"user","content":"not an inline item"}),
        json!({"type":"reasoning","id":"client-reasoning","encrypted_content":"opaque","summary":[]}),
    ] {
        let response = client
            .post(&url)
            .bearer_auth(binding.bearer_token())
            .json(&json!({"model":"selected","input":[item]}))
            .send()
            .await
            .unwrap();
        assert_eq!(response.status(), 403);
    }
    assert_eq!(captured.lock().len(), before);
    let reference = result["id"].as_str().unwrap().to_owned();
    let item_request = json!({"model":"selected","input":[{"type":"item_reference","id":"rs-a"}]});
    assert_eq!(
        client
            .post(&url)
            .bearer_auth(binding.bearer_token())
            .json(&item_request)
            .send()
            .await
            .unwrap()
            .status(),
        200
    );
    let raw_reference =
        json!({"model":"selected","input":"hello","previous_response_id":"resp-native"});
    assert_eq!(
        client
            .post(&url)
            .bearer_auth(binding.bearer_token())
            .json(&raw_reference)
            .send()
            .await
            .unwrap()
            .status(),
        403
    );
    body["previous_response_id"] = reference.clone().into();
    assert_eq!(
        client
            .post(&url)
            .bearer_auth(binding.bearer_token())
            .json(&body)
            .send()
            .await
            .unwrap()
            .status(),
        200
    );
    assert_eq!(captured.lock().last().unwrap().1["previous_response_id"], "resp-native");
    let other_tenant = vw_api_transport::TenantScope::new("responses", "two").unwrap();
    let other_root = dir.path().join("other-project");
    std::fs::create_dir(&other_root).unwrap();
    let (other_project, _) =
        agent_project::from_directory(&other_tenant, &other_root).await.unwrap();
    agent_config::runtime::update_project_for_tenant(&other_tenant,&other_root,json!({"providers":{"relay-responses":{"api":format!("http://{address}/v1/responses"),"adapter":"openai-responses","env":["SHIJU_RELAY_RESPONSES_TEST_KEY"],"models":{"selected":{"id":"wire-model","status":"active","tool_call":true,"reasoning":true}}}}})).await.unwrap();
    let other_context = agent_project::instance::Context {
        directory: other_root.to_string_lossy().into(),
        worktree: other_project.worktree.clone(),
        project: other_project.clone(),
    };
    let mut other_id = identity.clone();
    other_id.tenant = other_tenant;
    other_id.project = other_project.id;
    let other = RelayBinding::new(other_id, Duration::from_secs(60)).unwrap();
    let other_server =
        RelayServer::start(other.clone(), backend.clone(), other_context).await.unwrap();
    let other_url = format!("http://{}/v1/responses", other_server.address());
    assert_eq!(
        client
            .post(&other_url)
            .bearer_auth(other.bearer_token())
            .json(&body)
            .send()
            .await
            .unwrap()
            .status(),
        403
    );
    assert_eq!(
        client
            .post(&other_url)
            .bearer_auth(other.bearer_token())
            .json(&item_request)
            .send()
            .await
            .unwrap()
            .status(),
        403
    );
    assert_eq!(
        client
            .post(&other_url)
            .bearer_auth(binding.bearer_token())
            .json(&body)
            .send()
            .await
            .unwrap()
            .status(),
        401
    );
    body["stream"] = true.into();
    let wire = client
        .post(&url)
        .bearer_auth(binding.bearer_token())
        .json(&body)
        .send()
        .await
        .unwrap()
        .text()
        .await
        .unwrap();
    assert!(!wire.contains("wire-model"));
    assert!(wire.contains("native-signature"));
    let events = parse_events(&wire);
    let completed = events.last().unwrap();
    assert_eq!(completed["type"], "response.completed");
    let stream_reference = completed["response"]["id"].as_str().unwrap();
    assert_ne!(stream_reference, reference);
    body["stream"] = false.into();
    body["previous_response_id"] = stream_reference.into();
    use tokio::io::AsyncWriteExt;
    let mut child=tokio::process::Command::new("python3").arg("-c").arg("import sys,json,urllib.request; v=json.load(sys.stdin); r=urllib.request.urlopen(urllib.request.Request(v['url'],data=json.dumps(v['body']).encode(),headers={'Authorization':'Bearer '+v['token'],'Content-Type':'application/json'})); print(json.load(r)['model'])").stdin(std::process::Stdio::piped()).stdout(std::process::Stdio::piped()).spawn().unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(
            json!({"url":url,"token":binding.bearer_token(),"body":body}).to_string().as_bytes(),
        )
        .await
        .unwrap();
    let output = child.wait_with_output().await.unwrap();
    assert!(output.status.success());
    assert_eq!(String::from_utf8(output.stdout).unwrap().trim(), "selected");
    assert_eq!(captured.lock().last().unwrap().1["previous_response_id"], "resp-native");
    agent_config::runtime::update_project_for_tenant(&tenant,&root,json!({"providers":{"relay-responses":{"api":format!("http://{address}/v1/chat/completions"),"adapter":"openai"}}})).await.unwrap();
    body = json!({"model":"selected","input":"wait","stream":true});
    let response =
        client.post(&url).bearer_auth(binding.bearer_token()).json(&body).send().await.unwrap();
    assert_eq!(response.status(), 200);
    let mut stream = response.bytes_stream();
    assert!(stream.next().await.unwrap().unwrap().starts_with(b"event: response.created"));
    binding.revoke();
    tokio::time::timeout(Duration::from_secs(2), async {
        while let Some(chunk) = stream.next().await {
            if chunk.is_err() {
                break;
            }
        }
    })
    .await
    .unwrap();
    drop(stream);
    server.shutdown().await.unwrap();
    other_server.shutdown().await.unwrap();
    stop.cancel();
    upstream.await.unwrap();
}
fn parse_events(wire: &str) -> Vec<Value> {
    wire.lines()
        .filter_map(|s| s.strip_prefix("data: "))
        .map(|s| serde_json::from_str(s).unwrap())
        .collect()
}

#[tokio::test]
async fn model_protocol_017_responses_chat_preserves_reasoning_tools_json_and_sse() {
    let _lock = super::global_async_env_lock().lock().await;
    let dir = tempfile::tempdir().unwrap();
    let _env = EnvGuard(
        std::env::var_os("VIBEWINDOW_CONFIG_DIR"),
        std::env::var_os("SHIJU_RELAY_RESPONSES_TEST_KEY"),
    );
    unsafe {
        std::env::set_var("VIBEWINDOW_CONFIG_DIR", dir.path().join("config"));
        std::env::set_var("SHIJU_RELAY_RESPONSES_TEST_KEY", "fixture-secret");
        agent_env::set("SHIJU_RELAY_RESPONSES_TEST_KEY", "fixture-secret");
    }
    let (record, mut requests) = tokio::sync::mpsc::unbounded_channel();
    let router = Router::new().route("/v1/chat/completions", post(move |headers: HeaderMap, axum::Json(body): axum::Json<Value>| {
        record.send((headers, body.clone())).unwrap();
        async move {
            if body["stream"] == true {
                let frames = [
                    json!({"choices":[{"index":0,"delta":{"role":"assistant","reasoning_content":"Inspect first"}}]}),
                    json!({"choices":[{"index":0,"delta":{"content":"{\"ok\":true}"}}]}),
                    json!({"choices":[{"index":0,"delta":{"tool_calls":[{"index":0,"id":"call-next","type":"function","function":{"name":"lookup","arguments":"{}"}}]},"finish_reason":"tool_calls"}]}),
                    json!({"choices":[],"usage":{"prompt_tokens":3,"completion_tokens":2}}),
                ];
                return sse(format!("{}data: [DONE]\n\n", frames.iter().map(|frame| format!("data: {frame}\n\n")).collect::<String>()), false);
            }
            reply(json!({"id":"chat-upstream","choices":[{"message":{"role":"assistant","reasoning_content":"Inspect first","content":"{\"ok\":true}","tool_calls":[{"id":"call-next","type":"function","function":{"name":"lookup","arguments":"{}"}}]},"finish_reason":"tool_calls"}],"usage":{"prompt_tokens":3,"completion_tokens":2}}))
        }
    }));
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let upstream = tokio::spawn(async move { axum::serve(listener, router).await.unwrap() });
    let tenant = vw_api_transport::TenantScope::new("responses-017", "fixture").unwrap();
    let root = dir.path().join("project");
    std::fs::create_dir(&root).unwrap();
    let (project, _) = agent_project::from_directory(&tenant, &root).await.unwrap();
    agent_config::runtime::update_project_for_tenant(&tenant, &root, json!({"providers":{"relay-responses":{
        "api":format!("http://{address}/v1/chat/completions"),"env":["SHIJU_RELAY_RESPONSES_TEST_KEY"],
        "models":{"selected":{"id":"gpt-5","status":"active","reasoning":true,"tool_call":true}}
    }}})).await.unwrap();
    let context = agent_project::instance::Context {
        directory: root.to_string_lossy().into(),
        worktree: project.worktree.clone(),
        project: project.clone(),
    };
    let binding = RelayBinding::new(
        RelayIdentity {
            tenant,
            project: project.id,
            session: "ordinary-session".into(),
            provider: "relay-responses".into(),
            model: "selected".into(),
            generation: 1,
        },
        Duration::from_secs(60),
    )
    .unwrap();
    let server = RelayServer::start(
        binding.clone(),
        Arc::new(ProviderRelayBackend::new().unwrap()),
        context,
    )
    .await
    .unwrap();
    let client =
        reqwest::Client::builder().no_proxy().timeout(Duration::from_secs(10)).build().unwrap();
    let url = format!("http://{}/v1/responses", server.address());
    let mut body = json!({"model":"selected","input":[
        {"role":"user","content":"continue"},
        {"type":"reasoning","summary":[{"type":"summary_text","text":"Prior thought"}]},
        {"type":"function_call","name":"lookup","call_id":"call-prior","arguments":"{}"},
        {"type":"function_call_output","call_id":"call-prior","output":"found"}
    ],"tools":[{"type":"function","name":"lookup","parameters":{"type":"object"}}],"reasoning":{"effort":"high"},"text":{"format":{"type":"json_object"}},"store":false});
    for streaming in [false, true] {
        body["stream"] = streaming.into();
        let response =
            client.post(&url).bearer_auth(binding.bearer_token()).json(&body).send().await.unwrap();
        assert_eq!(
            response.status(),
            200,
            "Responses to Chat must support ordinary-session reasoning"
        );
        let result = if streaming {
            let wire = response.text().await.unwrap();
            let events = wire
                .lines()
                .filter_map(|line| line.strip_prefix("data: "))
                .map(|data| serde_json::from_str::<Value>(data).unwrap())
                .collect::<Vec<_>>();
            assert_eq!(events[0]["type"], "response.created");
            assert!(
                events.iter().any(|event| event["type"] == "response.reasoning_summary_text.delta"
                    && event["delta"] == "Inspect first")
            );
            assert_eq!(events.last().unwrap()["type"], "response.completed");
            for (index, event) in events.iter().enumerate() {
                assert_eq!(event["sequence_number"], index);
            }
            events.last().unwrap()["response"].clone()
        } else {
            response.json::<Value>().await.unwrap()
        };
        let output = result["output"].as_array().unwrap();
        assert_eq!(
            output.iter().find(|item| item["type"] == "reasoning").unwrap()["summary"][0]["text"],
            "Inspect first"
        );
        assert_eq!(
            output.iter().find(|item| item["type"] == "message").unwrap()["content"][0]["text"],
            "{\"ok\":true}"
        );
        assert_eq!(
            output.iter().find(|item| item["type"] == "function_call").unwrap()["call_id"],
            "call-next"
        );
        assert_eq!(result["status"], "completed");
        assert_eq!(result["usage"]["total_tokens"], 5);
        let (headers, sent) = requests.try_recv().unwrap();
        assert_eq!(headers["authorization"], "Bearer fixture-secret");
        assert_eq!(sent["model"], "gpt-5");
        assert_eq!(sent["reasoning_effort"], "high");
        assert_eq!(sent["messages"][1]["reasoning_content"], "Prior thought");
        assert_eq!(sent["messages"][1]["tool_calls"][0]["id"], "call-prior");
        assert_eq!(sent["messages"][2]["tool_call_id"], "call-prior");
        assert_eq!(sent["response_format"], json!({"type":"json_object"}));
    }
    for extra in [
        json!({"previous_response_id":"foreign"}),
        json!({"input":[{"type":"reasoning","summary":[],"encrypted_content":"opaque"}]}),
        json!({"reasoning":{"effort":"max"}}),
    ] {
        let mut rejected = body.clone();
        rejected.as_object_mut().unwrap().extend(extra.as_object().unwrap().clone());
        assert_eq!(
            client
                .post(&url)
                .bearer_auth(binding.bearer_token())
                .json(&rejected)
                .send()
                .await
                .unwrap()
                .status(),
            422
        );
        assert!(requests.try_recv().is_err());
    }
    server.shutdown().await.unwrap();
    upstream.abort();
    assert!(upstream.await.unwrap_err().is_cancelled());
}

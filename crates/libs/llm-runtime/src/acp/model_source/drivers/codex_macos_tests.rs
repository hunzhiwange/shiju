#[test]
fn acp_macos_codex_uses_responses_for_the_client_protocol() {
    let api = model_types::ApiInfo {
        id: "codex-messages-fixture".into(),
        url: "https://example.invalid/v1/messages".into(),
        adapter: "anthropic".into(),
        protocols: None,
    };

    assert_eq!(
        super::super::source_protocol("codex", &api).unwrap(),
        model_protocols::ModelProtocol::Responses,
    );
}

#[test]
fn acp_macos_codex_native_relay_keeps_namespace_and_call_id_on_replay() {
    use serde_json::json;

    let text = json!({"text":true,"image":false,"audio":false,"video":false,"pdf":false});
    let model = serde_json::from_value(json!({
        "id":"selected-model", "providerID":"provider", "name":"Fixture", "status":"active",
        "release_date":"",
        "api":{"id":"wire-model","url":"https://example.invalid/v1/responses","adapter":"openai-responses"},
        "capabilities":{
            "temperature":false,"reasoning":false,"attachment":false,"toolcall":true,
            "input":text,"output":text,"interleaved":false
        },
        "cost":{"input":0,"output":0,"cache":{"read":0,"write":0}},
        "limit":{"context":8192,"output":1024}
    }))
    .unwrap();
    let identity = model_transport::RelayIdentity {
        tenant: Default::default(),
        project: "project".into(),
        session: "session:codex".into(),
        provider: "provider".into(),
        model: "selected-model".into(),
        generation: 0,
    };
    let references = Default::default();
    let mut body = json!({"model":"selected-model","stream":true,"store":false,"input":[
        {"type":"function_call","id":"local-call-item","namespace":"workspace",
         "name":"read","arguments":"{}","call_id":"call_read"},
        {"type":"function_call_output","id":"local-output-item","call_id":"call_read","output":"fixture"}
    ]});
    let forwarded = model_protocol::responses::native(
        &model, &identity, &serde_json::to_vec(&body).unwrap(), &references,
    )
    .unwrap();

    assert_eq!(forwarded["model"], "wire-model");
    assert_eq!(forwarded["input"], json!([
        {"type":"function_call","namespace":"workspace","name":"read","arguments":"{}","call_id":"call_read"},
        {"type":"function_call_output","call_id":"call_read","output":"fixture"}
    ]));

    body["input"] = json!([{"type":"item_reference","id":"local-call-item"}]);
    let error = model_protocol::responses::native(
        &model, &identity, &serde_json::to_vec(&body).unwrap(), &references,
    )
    .unwrap_err();
    assert_eq!(error.as_u16(), 403);
}

#[cfg(target_arch = "x86_64")]
#[test]
fn acp_macos_codex_intel_keeps_only_cli_local() {
    use vw_api_acp_model::acp_model_source::{
        AcpModelSource as Source, AcpModelSourceCapability as Capability,
        AcpModelSourceRejectionReason as Reason,
    };

    assert_eq!(
        super::super::capabilities("codex"),
        [
            Capability::Unsupported {
                source: Source::SessionModel,
                reason: Reason::UnsupportedCli,
            },
            Capability::Supported { source: Source::CliLocal },
        ],
    );
}

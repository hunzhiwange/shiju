use super::chat::{
    ChatContextDto, ChatOptionsDto, ChatRole, GatewayChatStreamEvent, GatewayChatStreamRequest,
    MessagePartDto, MessageStatus, ReasoningEffortDto,
};
use serde_json::json;

#[test]
fn chat_enums_use_snake_case_protocol_names() {
    assert_eq!(serde_json::to_value(ChatRole::Assistant).expect("role"), json!("assistant"));
    assert_eq!(serde_json::to_value(MessageStatus::Streaming).expect("status"), json!("streaming"));
    assert_eq!(
        serde_json::to_value(MessagePartDto::Text { text: "hi".into() }).expect("part"),
        json!({"type": "text", "text": "hi"})
    );
}

#[test]
fn chat_defaults_keep_optional_fields_empty() {
    let request = GatewayChatStreamRequest::default();
    assert!(request.messages.is_empty());
    assert_eq!(ChatOptionsDto::default().model, None);
    assert!(ChatContextDto::default().selected_file_paths.is_empty());
    assert_eq!(
        GatewayChatStreamEvent::Error("bad".into()),
        GatewayChatStreamEvent::Error("bad".into())
    );
}

#[test]
fn reasoning_effort_dto_roundtrips_known_values_and_default() {
    let cases = [
        (None, None),
        (Some(ReasoningEffortDto::None), Some("none")),
        (Some(ReasoningEffortDto::Low), Some("low")),
        (Some(ReasoningEffortDto::Medium), Some("medium")),
        (Some(ReasoningEffortDto::High), Some("high")),
        (Some(ReasoningEffortDto::Xhigh), Some("xhigh")),
        (Some(ReasoningEffortDto::Max), Some("max")),
    ];

    for (reasoning_effort, serialized) in cases {
        let options = ChatOptionsDto { reasoning_effort, ..ChatOptionsDto::default() };
        let options_json = serde_json::to_value(&options).expect("serialize chat options");
        assert_eq!(
            options_json.get("reasoning_effort").cloned(),
            serialized.map(|value| json!(value))
        );
        assert_eq!(
            serde_json::from_value::<ChatOptionsDto>(options_json)
                .expect("deserialize chat options")
                .reasoning_effort,
            reasoning_effort
        );

        let request =
            GatewayChatStreamRequest { reasoning_effort, ..GatewayChatStreamRequest::default() };
        let request_json = serde_json::to_value(&request).expect("serialize gateway request");
        assert_eq!(
            request_json.get("reasoning_effort").cloned(),
            serialized.map(|value| json!(value))
        );
        assert_eq!(
            serde_json::from_value::<GatewayChatStreamRequest>(request_json)
                .expect("deserialize gateway request")
                .reasoning_effort,
            reasoning_effort
        );
    }
}

#[test]
fn chat_stream_request_rejects_direct_acp_backend_selection() {
    let request = json!({"agent": "acp-codex", "messages": []});
    assert!(serde_json::from_value::<GatewayChatStreamRequest>(request.clone()).is_ok());
    for (key, value) in [("acp_agent", json!("codex")), ("acp_test", json!(true))] {
        let mut request = request.clone();
        request[key] = value;
        let error = serde_json::from_value::<GatewayChatStreamRequest>(request).unwrap_err();
        assert!(error.to_string().contains(key));
    }
}

#[test]
fn chat_knowledge_contract() {
    let request: GatewayChatStreamRequest = serde_json::from_value(json!({
        "messages": [], "options": {"other": true, "knowledge_dataset_ids": ["B","a","B","b"]}
    }))
    .unwrap();
    let wire = serde_json::to_value(&request).unwrap();
    assert_eq!(wire["options"], json!({"other":true,"knowledge_dataset_ids":["B","a","b"]}));
}

#[test]
fn chat_knowledge_contract_write() {
    let mut request =
        GatewayChatStreamRequest { options: Some(json!({"other":true})), ..Default::default() };
    request
        .set_knowledge_dataset_ids(vec!["B".into(), "a".into(), "B".into(), "b".into()])
        .unwrap();
    let wire = serde_json::to_value(&request).unwrap();
    assert_eq!(wire["options"]["knowledge_dataset_ids"], json!(["B", "a", "b"]));
    assert_eq!(request.knowledge_dataset_ids().unwrap(), ["B", "a", "b"]);
    assert!(request.set_knowledge_dataset_ids(vec![" ".into()]).is_err());
    assert_eq!(serde_json::to_value(&request).unwrap(), wire);
    request.set_knowledge_dataset_ids(vec![]).unwrap();
    assert_eq!(request.options, Some(json!({"other":true,"knowledge_dataset_ids":[]})));
    assert!(request.knowledge_dataset_ids().unwrap().is_empty());
    assert!(GatewayChatStreamRequest::default().knowledge_dataset_ids().unwrap().is_empty());
}

#[test]
fn chat_knowledge_contract_rejects_invalid_options() {
    for ids in [json!(null), json!("a"), json!({}), json!(["a", 1]), json!([" \t"])] {
        assert!(
            serde_json::from_value::<GatewayChatStreamRequest>(json!({
                "messages": [], "options":{"knowledge_dataset_ids":ids}
            }))
            .is_err()
        );
    }
    assert!(
        serde_json::from_value::<GatewayChatStreamRequest>(json!({
            "messages": [], "options":{"knowledge_sources":[]}
        }))
        .is_err()
    );
}

#[test]
fn chat_knowledge_contract_sources() {
    use super::ChatEvent;
    let wire = json!({"event":"knowledge_sources","data":{
        "message_id":"answer","sources":[{"number":1,"dataset_id":"D","document_id":"doc",
            "chunk_id":"c","title":"标题","location":"p.2"}]
    }});
    let event: ChatEvent = serde_json::from_value(wire.clone()).unwrap();
    assert_eq!(serde_json::to_value(event).unwrap(), wire);
    for (key, value) in [("body", json!("private")), ("number", json!(0)), ("chunk_id", json!(" "))]
    {
        let mut invalid = wire.clone();
        invalid["data"]["sources"][0][key] = value;
        assert!(serde_json::from_value::<ChatEvent>(invalid).is_err());
    }
    let mut duplicate = wire.clone();
    duplicate["data"]["sources"].as_array_mut().unwrap().push(wire["data"]["sources"][0].clone());
    assert!(serde_json::from_value::<ChatEvent>(duplicate).is_err());
}

#[test]
fn chat_knowledge_contract_status() {
    for wire in [
        json!({"event":"knowledge_retrieval","data":{"message_id":"a","status":"no_match"}}),
        json!({"event":"knowledge_retrieval","data":{"message_id":"a","status":"failed"}}),
        json!({"event":"knowledge_index","data":{"job_id":"j","status":"queued"}}),
        json!({"event":"knowledge_index","data":{"job_id":"j","status":"completed"}}),
    ] {
        let event: super::ChatEvent = serde_json::from_value(wire.clone()).unwrap();
        assert_eq!(serde_json::to_value(event).unwrap(), wire);
    }
}

#[test]
fn acp_native_05_selection_round_trip_clear_and_inherit() {
    let mut body = GatewayChatStreamRequest::default();
    assert_eq!(body.acp_native_selection().unwrap(), None);
    let selection = serde_json::from_value(json!({
        "backend":"local", "values":[{"address":"model","value":"组织/模型 A"}]
    })).unwrap();
    body.set_acp_native_selection(Some(&selection)).unwrap();
    let mut body: GatewayChatStreamRequest =
        serde_json::from_value(serde_json::to_value(body).unwrap()).unwrap();
    assert_eq!(body.acp_native_selection().unwrap(), Some(Some(selection)));
    assert!(body.model.is_none());
    body.set_acp_native_selection(None).unwrap();
    assert_eq!(body.acp_native_selection().unwrap(), Some(None));
}

#[test]
fn acp_native_05_rejects_forged_permission_and_invalid_write() {
    let mut body = GatewayChatStreamRequest::default();
    body.options = Some(json!({"acp_native_selection":{"backend":"local",
        "values":[{"address":{"config":"approval_policy"},"value":"never"}]}}));
    assert!(body.acp_native_selection().is_err());
    let invalid = vw_api_acp_model::native_options::AcpNativeSelection {
        backend: "local".into(), values: vec![],
    };
    let before = body.clone();
    assert!(body.set_acp_native_selection(Some(&invalid)).is_err());
    assert_eq!(body, before);
}

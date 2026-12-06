use super::*;
use model_relay_state::RelayIdentity;
use serde_json::json;

fn scope() -> ConnectionRelayIdentity {
    ConnectionRelayIdentity {
        relay: RelayIdentity {
            tenant: vw_api_transport::id::TenantScope::new("platform", "company").unwrap(),
            project: "project".into(),
            session: "session:auggie".into(),
            provider: "openai".into(),
            model: "gpt-6.2-sol".into(),
            generation: 0,
        },
        connection_id: "connection".into(),
        revision: "current".into(),
    }
}

#[test]
fn auggie_subscription_replays_only_matching_completed_turns() {
    let replay = Arc::new(Replay::default());
    let mut scope = scope();
    let initial = json!({"input":[{"type":"message","role":"user","content":"edit"}],
        "tools":[{"type":"function","name":"view"}]});
    let mut next = json!({"input":[initial["input"][0].clone(),
        {"type":"message","role":"assistant","content":"checking"},
        {"type":"function_call","call_id":"call","name":"view","arguments":"{\"path\":\"file\"}"},
        {"type":"function_call_output","call_id":"call","output":"result"}]});
    assert_eq!(replay.prepare(scope.clone(), &mut next.clone()).err(), Some(StatusCode::FORBIDDEN));
    let turn = replay.prepare(scope.clone(), &mut initial.clone()).unwrap();
    turn.complete(
        &json!([{"type":"reasoning","id":"rs_1","summary":[],"encrypted_content":"opaque"},
        {"type":"message","role":"assistant","content":[{"type":"output_text","text":"checking"}]},
        {"type":"function_call","call_id":"call","name":"view","arguments":"{\"path\":\"file\"}"}]),
    )
    .unwrap();

    let original = next.clone();
    next["input"][2]["arguments"] = r#"{ "path" : "file" }"#.into();
    replay.prepare(scope.clone(), &mut next).unwrap();
    assert_eq!(next["input"][1]["encrypted_content"], "opaque");
    assert_eq!(next["input"][3]["call_id"], next["input"][4]["call_id"]);
    let mut changed = original.clone();
    changed["input"][0]["content"] = "different prompt".into();
    assert_eq!(replay.prepare(scope.clone(), &mut changed).err(), Some(StatusCode::FORBIDDEN));
    let mut changed_call = original.clone();
    changed_call["input"][2]["arguments"] = r#"{"path":"elsewhere"}"#.into();
    assert_eq!(replay.prepare(scope.clone(), &mut changed_call).err(), Some(StatusCode::FORBIDDEN));
    let foreign_project = ConnectionRelayIdentity {
        relay: RelayIdentity { project: "another project".into(), ..scope.relay.clone() },
        ..scope.clone()
    };
    assert_eq!(
        replay.prepare(foreign_project, &mut original.clone()).err(),
        Some(StatusCode::FORBIDDEN)
    );
    scope.revision = "revoked".into();
    assert_eq!(replay.prepare(scope, &mut original.clone()).err(), Some(StatusCode::FORBIDDEN));
}

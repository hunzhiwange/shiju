use super::gemini_shadow::*;
use model_relay_state::{ReferenceScope, RelayIdentity};
use serde_json::json;

fn context() -> Context {
    Context { store: Default::default(), scope: ReferenceScope(RelayIdentity {
        tenant: Default::default(), project: "project".into(), session: "session".into(),
        provider: "provider".into(), model: "model".into(), generation: 1,
    }), session: "conversation".into(), cancelled: Default::default() }
}

#[test]
fn cc_route_050_gemini_shadow_expected_behavior() {
    let ctx = context();
    let mut response = json!({"candidates":[{"content":{"parts":[{"functionCall":{"name":"search","args":{}},"thoughtSignature":"opaque"}]}}]});
    ctx.capture(&mut response).unwrap();
    let part = response["candidates"][0]["content"]["parts"][0].clone();
    assert!(part.get("thoughtSignature").is_none());
    let mut request = json!({"contents":[{"role":"model","parts":[part]}]});
    ctx.replay(&mut request).unwrap();
    assert_eq!(request["contents"][0]["parts"][0]["thoughtSignature"], "opaque");
    assert!(request["contents"][0]["parts"][0]["functionCall"].get("id").is_none());
}

#[test]
fn cc_route_050_rejects_other_sessions_mutations_and_revocation() {
    let ctx = context();
    let mut response = json!({"candidates":[{"content":{"parts":[{"functionCall":{"name":"search","args":{}},"thoughtSignature":"opaque"}]}}]});
    ctx.capture(&mut response).unwrap();
    let request = json!({"contents":[{"role":"model","parts":response["candidates"][0]["content"]["parts"]}]});
    let mut other = ctx.clone();
    other.session = "other".into();
    assert!(other.replay(&mut request.clone()).is_err());
    other.scope.0.generation += 1;
    assert!(other.replay(&mut request.clone()).is_err());
    let mut changed = request.clone();
    changed["contents"][0]["parts"][0]["functionCall"]["name"] = "other".into();
    assert!(ctx.replay(&mut changed).is_err());
    ctx.cancelled.cancel();
    assert!(ctx.replay(&mut request.clone()).is_err());
}

#[test]
fn gemini_chat_replays_receipts_across_requests_and_recovers_expired_history() {
    let ctx = context();
    let mut response = json!({"candidates":[{"content":{"parts":[{
        "functionCall":{"name":"search","args":{}},"thoughtSignature":"opaque",
    }]}}]});
    ctx.capture(&mut response).unwrap();
    let call = &response["candidates"][0]["content"]["parts"][0];
    let id = &call["functionCall"]["id"];
    let request = json!({"contents":[
        {"role":"user","parts":[{"text":"first question"}]},
        {"role":"model","parts":[call]},
        {"role":"user","parts":[{"functionResponse":{"id":id,"name":"search","response":{}}}]},
    ]});

    let mut next = ctx.clone();
    next.cancelled = Default::default();
    ctx.cancelled.cancel();
    assert!(ctx.replay_chat(&mut request.clone()).is_err());
    let mut replayed = request.clone();
    next.replay_chat(&mut replayed).unwrap();
    assert_eq!(replayed["contents"][1]["parts"][0]["thoughtSignature"], "opaque");
    assert!(replayed["contents"][2]["parts"][0]["functionResponse"].get("id").is_none());

    next.store.clear();
    assert!(next.replay_chat(&mut request.clone()).is_err());
    let mut older_turn = request;
    older_turn["contents"].as_array_mut().unwrap().push(json!({"role":"user","parts":[{"text":"new question"}]}));
    next.replay_chat(&mut older_turn).unwrap();
    assert!(older_turn["contents"][1]["parts"][0]["functionCall"].get("id").is_none());
}

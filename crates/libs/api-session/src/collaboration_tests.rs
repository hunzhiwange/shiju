use crate::*;
use serde_json::{Value, json};

#[test]
fn collab_01_repeated_mentions_and_ordered_keys_round_trip() {
    let mentions = json!([
        {"key":"reviewer","label":"@审 查","start":3,"end":11},
        {"key":"reviewer","label":"@审 查","start":14,"end":22}
    ]);
    for mode in ["direct", "plan"] {
        for selection in
            [json!({"mentions":mentions}), json!({"keys":["reviewer","coder","reviewer"]})]
        {
            let input = json!({"mode":mode,"body":"请@审 查再@审 查","selection":selection});
            let intent: CollaborationIntent = serde_json::from_value(input.clone()).unwrap();
            assert_eq!(serde_json::to_value(intent).unwrap(), input);
        }
    }
    let plan = json!({"mode":"plan","body":"审查上文"});
    let intent: CollaborationIntent = serde_json::from_value(plan.clone()).unwrap();
    assert_eq!(serde_json::to_value(intent).unwrap(), plan);
}

#[test]
fn collab_01_rejects_missing_empty_mixed_or_forged_input() {
    for input in [
        json!({"mode":"direct","body":"审查"}),
        json!({"body":"审查"}),
        json!({"mode":"plan","body":" "}),
        json!({"mode":"plan","body":"审查","selection":null}),
        json!({"mode":"plan","body":"审查","selection":{"keys":[]}}),
        json!({"mode":"plan","body":"审查","selection":{"mentions":[]}}),
        json!({"mode":"direct","body":"审查","selection":{"keys":[" "]}}),
        json!({"mode":"direct","body":"审查","selection":{"keys":["a"],"mentions":[]}}),
    ] {
        assert!(serde_json::from_value::<CollaborationIntent>(input).is_err());
    }
    for field in [
        "status",
        "run_id",
        "steps",
        "task",
        "skip_step",
        "model",
        "approved",
        "tools",
        "child_session_id",
    ] {
        let mut input = json!({"mode":"plan","body":"审查"});
        input[field] = json!("succeeded");
        assert!(serde_json::from_value::<CollaborationIntent>(input).is_err(), "{field}");
    }
}

#[test]
fn collab_01_rejects_invalid_utf8_ranges_overlap_and_label_substitution() {
    let first = json!({"key":"a","label":"@甲","start":0,"end":4});
    let second = json!({"key":"a","label":"@甲","start":4,"end":8});
    for mentions in [
        json!([first, first]),
        json!([second, first]),
        json!([{"key":"a","label":"@甲","start":4,"end":9}]),
        json!([{"key":"a","label":"@甲","start":0,"end":3}]),
        json!([{"key":"a","label":"@乙","start":0,"end":4}]),
        json!([{"key":"a","label":"甲","start":1,"end":4}]),
        json!([{"key":"a","label":"@甲","start":0,"end":4,"task":"write"}]),
    ] {
        let input = json!({"mode":"direct","body":"@甲@甲","selection":{"mentions":mentions}});
        assert!(serde_json::from_value::<CollaborationIntent>(input).is_err());
    }
}

fn snapshot() -> Value {
    json!({
        "parent_session_id":"parent","parent_message_id":"msg","request_id":"req",
        "run_id":"run","seq":8,"plan_version":1,"status":"running",
        "created_at_ms":1,"updated_at_ms":9,"summary":"复审中","actions":["stop"],
        "attempts":[
            {"step_id":"review","attempt":1,"version":1,"phase":"review","dependencies":[],
             "agent_key":"reviewer","actual_model":"m1","child_session_id":"child1","turn":1,
             "started_at_ms":2,"finished_at_ms":4,"status":"returned","summary":"补充边界",
             "evidence_refs":["report1"],"actions":["open_session"]},
            {"step_id":"revise","attempt":1,"version":2,"phase":"revise",
             "dependencies":[{"step_id":"review","attempt":1,"version":1}],
             "agent_key":"main","actual_model":"m2","status":"succeeded","summary":"已修订",
             "started_at_ms":5,"finished_at_ms":7,"evidence_refs":["doc2"],"actions":[]},
            {"step_id":"review","attempt":2,"version":2,"phase":"review",
             "dependencies":[{"step_id":"revise","attempt":1,"version":2}],
             "agent_key":"reviewer","actual_model":"m1","child_session_id":"child2","turn":1,
             "started_at_ms":8,"status":"running","summary":"复审","evidence_refs":[],"actions":[]}
        ]
    })
}

#[test]
fn collab_01_snapshot_preserves_return_history_and_only_public_fields() {
    let request: CollaborationIntent = serde_json::from_value(json!({
        "mode":"plan","body":"请审查方案，退回后由主角色修订并复审",
        "selection":{"keys":["reviewer"]}
    }))
    .unwrap();
    let wire = snapshot();
    let run: CollaborationSnapshot = serde_json::from_value(wire.clone()).unwrap();
    let Some(CollaborationSelection::Keys(keys)) = request.selection else {
        panic!("missing required reviewer")
    };
    let [first, revision, retry] = run.attempts.as_slice() else {
        panic!("missing review history")
    };
    assert_eq!(first.agent_key, keys[0]);
    assert_eq!(first.step_id, retry.step_id);
    assert_ne!(first.attempt, retry.attempt);
    assert_ne!(first.child_session_id, retry.child_session_id);
    assert_eq!(retry.dependencies[0].version, revision.version);
    assert_eq!(serde_json::to_value(run).unwrap(), wire);
    for field in ["access_token", "context", "reasoning", "prompt", "report"] {
        let mut extra = wire.clone();
        extra["attempts"][0][field] = json!("private");
        assert!(serde_json::from_value::<CollaborationSnapshot>(extra).is_err());
    }
}

#[test]
fn collab_01_delta_distinguishes_terminal_outcomes() {
    for (status, reason) in [
        ("failed", "missing_evidence"),
        ("cancelled", "cancelled"),
        ("interrupted", "ownership_lost"),
    ] {
        let mut wire = snapshot();
        wire["seq"] = json!(9);
        wire["status"] = json!(status);
        wire["error"] = json!(reason);
        wire["actions"] = json!([]);
        wire["summary"] = json!(status);
        wire["finished_at_ms"] = json!(9);
        let mut last = wire["attempts"][2].take();
        last["status"] = json!(status);
        last["error"] = json!(reason);
        last["finished_at_ms"] = json!(9);
        last["summary"] = json!(status);
        wire.as_object_mut().unwrap().remove("attempts");
        wire["changed_attempts"] = json!([last]);
        let delta: CollaborationDelta = serde_json::from_value(wire.clone()).unwrap();
        assert_eq!(serde_json::to_value(delta).unwrap(), wire);
    }
}

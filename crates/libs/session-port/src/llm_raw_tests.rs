use serde_json::{Value, json};

use super::llm_raw::{LlmRawArtifact, LlmRawArtifactBuilder};

fn raw_round(step_index: u32, messages: Vec<Value>, config: Value, output: Value) -> Value {
    let message_sources =
        messages.iter().map(|message| json!({"source": message["role"]})).collect::<Vec<_>>();
    json!({
        "session_id": "session-a",
        "step_index": step_index,
        "model": "requested-model",
        "system": ["System instruction"],
        "messages": messages,
        "message_sources": message_sources,
        "request": {
            "config": config,
            "tools": [{"id": "shell", "description": "Run a command"}],
        },
        "output": output,
    })
}

#[test]
fn raw_turn_key_distinguishes_reused_step_indices() {
    let raw = raw_round(
        0,
        vec![json!({"role": "user", "content": "hello"})],
        json!({"model": "provider/model-a"}),
        json!({"text": "first"}),
    );
    let first_turn =
        LlmRawArtifact::from_full_raw_rounds("turn-a", std::slice::from_ref(&raw)).unwrap();
    let second_turn = LlmRawArtifact::from_full_raw_rounds("turn-b", &[raw]).unwrap();

    assert_eq!(first_turn.rounds[0].step_index, second_turn.rounds[0].step_index);
    assert_ne!(first_turn.rounds[0].turn_id, second_turn.rounds[0].turn_id);
}

#[test]
fn raw_rounds_reconstruct_provider_messages_after_tools() {
    let first = raw_round(
        0,
        vec![json!({"role": "user", "content": "inspect the workspace"})],
        json!({"model": "provider/model-a", "temperature": 0.1}),
        json!({"text": "", "tool_calls": [{"id": "call-1", "name": "shell"}]}),
    );
    let second = raw_round(
        1,
        vec![
            json!({"role": "user", "content": "inspect the workspace"}),
            json!({"role": "assistant", "tool_calls": [{"id": "call-1", "name": "shell"}]}),
            json!({"role": "tool", "tool_call_id": "call-1", "content": "Cargo.toml"}),
        ],
        json!({"model": "provider/model-a", "temperature": 0.4}),
        json!({"text": "done", "tool_calls": []}),
    );

    let artifact =
        LlmRawArtifact::from_full_raw_rounds("turn-a", &[first.clone(), second.clone()]).unwrap();

    assert_eq!(artifact.rounds[1].provider_message_prefix_len, 1);
    assert_eq!(artifact.rounds[1].provider_message_suffix.len(), 2);
    assert_eq!(artifact.reconstruct_round(1).unwrap(), second);
    assert_eq!(artifact.reconstruct_round(0).unwrap(), first);
}

#[test]
fn raw_rounds_reconstruct_final_step_system_and_tool_changes() {
    let first = raw_round(
        0,
        vec![json!({"role": "user", "content": "inspect the workspace"})],
        json!({"model": "provider/model-a"}),
        json!({"text": "", "tool_calls": [{"id": "call-1", "name": "shell"}]}),
    );
    let mut final_round = raw_round(
        1,
        vec![
            json!({"role": "user", "content": "inspect the workspace"}),
            json!({"role": "tool", "tool_call_id": "call-1", "content": "Cargo.toml"}),
        ],
        json!({"model": "provider/model-a"}),
        json!({"text": "done", "tool_calls": []}),
    );
    final_round["system"] = json!(["Final answer only"]);
    final_round["request"]["tools"] = json!([]);

    let artifact =
        LlmRawArtifact::from_full_raw_rounds("turn-a", &[first, final_round.clone()]).unwrap();

    assert_eq!(artifact.rounds[1].system_delta, Some(json!(["Final answer only"])));
    assert_eq!(artifact.rounds[1].tools_delta, Some(json!([])));
    assert_eq!(artifact.reconstruct_round(1).unwrap(), final_round);
}

#[test]
fn raw_round_delta_handles_compacted_prefix() {
    let before_compaction = raw_round(
        0,
        vec![
            json!({"role": "system", "content": "keep"}),
            json!({"role": "user", "content": "old request"}),
            json!({"role": "assistant", "content": "old response"}),
        ],
        json!({"model": "provider/model-a"}),
        json!({"text": "tool call"}),
    );
    let after_compaction = raw_round(
        1,
        vec![
            json!({"role": "system", "content": "keep"}),
            json!({"role": "system", "content": "summary of old request and response"}),
            json!({"role": "user", "content": "new request"}),
        ],
        json!({"model": "provider/model-a"}),
        json!({"text": "final"}),
    );

    let artifact = LlmRawArtifact::from_full_raw_rounds(
        "turn-a",
        &[before_compaction, after_compaction.clone()],
    )
    .unwrap();

    assert_eq!(artifact.rounds[1].provider_message_prefix_len, 1);
    assert_eq!(artifact.rounds[1].provider_message_suffix.len(), 2);
    assert_eq!(artifact.reconstruct_round(1).unwrap(), after_compaction);
}

#[test]
fn incremental_builder_matches_from_full_raw_rounds_and_reconstruct_all() {
    let round_0 = raw_round(
        0,
        vec![json!({"role": "user", "content": "step 0"})],
        json!({"model": "provider/model-a", "temperature": 0.1}),
        json!({"text": "", "tool_calls": [{"id": "c1", "name": "shell"}]}),
    );
    let mut round_1 = raw_round(
        1,
        vec![
            json!({"role": "user", "content": "step 0"}),
            json!({"role": "assistant", "tool_calls": [{"id": "c1", "name": "shell"}]}),
            json!({"role": "tool", "tool_call_id": "c1", "content": "ok"}),
        ],
        json!({"model": "provider/model-a", "temperature": 0.3}),
        json!({"text": "", "tool_calls": [{"id": "c2", "name": "read"}]}),
    );
    round_1["system"] = json!(["System v2"]);

    let mut round_2 = raw_round(
        2,
        vec![
            json!({"role": "user", "content": "step 0"}),
            json!({"role": "system", "content": "compacted summary"}),
            json!({"role": "tool", "tool_call_id": "c2", "content": "done"}),
        ],
        json!({"model": "provider/model-a", "temperature": 0.3}),
        json!({"text": "final answer", "tool_calls": []}),
    );
    round_2["system"] = json!(["System v2"]);
    round_2["request"]["tools"] = json!([]);

    let full_rounds = [round_0, round_1, round_2];
    let expected = LlmRawArtifact::from_full_raw_rounds("turn-inc", &full_rounds).unwrap();

    let mut builder = LlmRawArtifactBuilder::new("turn-inc").unwrap();
    assert_eq!(builder.turn_id(), "turn-inc");
    assert!(builder.context().is_none());

    let mut built_rounds = Vec::new();
    for raw in &full_rounds {
        let single = builder.push_raw_round_artifact(raw).unwrap();
        assert_eq!(single.context, expected.context);
        assert_eq!(single.rounds.len(), 1);
        built_rounds.push(single.rounds.into_iter().next().unwrap());
    }

    let built = LlmRawArtifact {
        context: builder.context().cloned().expect("builder context"),
        rounds: built_rounds,
    };
    assert_eq!(built, expected);

    let all_reconstructed = built.reconstruct_all_rounds().unwrap();
    assert_eq!(all_reconstructed.len(), 3);
    for (index, (step_index, value)) in all_reconstructed.into_iter().enumerate() {
        assert_eq!(step_index, index as u32);
        assert_eq!(value, full_rounds[index]);
        assert_eq!(value, built.reconstruct_round(step_index).unwrap());
    }
}

#[test]
fn incremental_builder_rejects_mismatched_round_without_corrupting_state() {
    let mut builder = LlmRawArtifactBuilder::new("turn-atomic").unwrap();
    let round_0 = raw_round(
        0,
        vec![json!({"role": "user", "content": "first"})],
        json!({"model": "provider/model-a"}),
        json!({"text": "r0"}),
    );
    builder.push_raw_round(&round_0).unwrap();

    let mut mismatched = raw_round(
        1,
        vec![json!({"role": "user", "content": "bad"})],
        json!({"model": "provider/model-a"}),
        json!({"text": "bad"}),
    );
    mismatched["session_id"] = json!("other-session");
    assert!(builder.push_raw_round(&mismatched).is_err());

    let round_1 = raw_round(
        1,
        vec![
            json!({"role": "user", "content": "first"}),
            json!({"role": "assistant", "content": "r0"}),
        ],
        json!({"model": "provider/model-a"}),
        json!({"text": "r1"}),
    );
    let built_round_1 = builder.push_raw_round(&round_1).unwrap();
    assert_eq!(built_round_1.provider_message_prefix_len, 1);
    assert_eq!(built_round_1.provider_message_suffix.len(), 1);
}

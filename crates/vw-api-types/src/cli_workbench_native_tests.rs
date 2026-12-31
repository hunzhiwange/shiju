use super::*;
use serde_json::json;

fn launch() -> StartCliWorkbenchSession {
    serde_json::from_value(json!({
        "target":{"kind":"acp","agent":"custom-profile"},
        "acp":{"model_source":"cli_local","acp_native_selection":{
            "backend":"codex","values":[
                {"address":"model","value":"org/模型 Pro"},
                {"address":{"config":"effort"},"value":"high"}
            ]
        }}
    }))
    .unwrap()
}

#[test]
fn acp_native_09_launch_round_trip_and_safe_summary() {
    let request = launch();
    assert!(request.valid_acp_options());
    let wire = serde_json::to_value(&request).unwrap();
    assert_eq!(wire["acp"]["acp_native_selection"]["values"][0]["value"], "org/模型 Pro");
    assert!(wire["acp"].get("model").is_none());
    assert_eq!(serde_json::from_value::<StartCliWorkbenchSession>(wire).unwrap(), request);
    let summary = CliWorkbenchNativeSummary::from(
        request.acp.as_ref().unwrap().acp_native_selection.as_ref().unwrap(),
    );
    assert_eq!(summary.option_count, 2);
    assert!(summary.has_model);
    assert!(!format!("{summary:?}").contains("Pro"));
}

#[test]
fn acp_native_09_terminal_targets_never_take_acp_options() {
    for target in [
        CliWorkbenchTarget::Shell,
        CliWorkbenchTarget::NativeCli { app_id: "codex".into() },
        CliWorkbenchTarget::Ssh { connection_id: "remote".into() },
        CliWorkbenchTarget::ManagedCodex { model: "managed".into() },
    ] {
        let mut request = launch();
        request.target = target;
        assert!(!request.valid_acp_options());
        request.acp = None;
        assert!(request.valid_acp_options());
        let wire = serde_json::to_value(&request).unwrap();
        assert!(wire.get("acp").is_none());
        assert_eq!(serde_json::from_value::<StartCliWorkbenchSession>(wire).unwrap(), request);
    }
}

#[test]
fn acp_native_09_reject_mixed_sources_and_private_fields() {
    let wire = serde_json::to_value(launch()).unwrap();
    for (key, value) in [
        ("model_source", json!("session_model")),
        ("model", json!("provider/model")),
        ("reasoning_effort", json!("high")),
        ("employee_target", json!({"employee_id":"alice","kind":"private"})),
    ] {
        let mut mixed = wire.clone();
        mixed["acp"][key] = value;
        let request: StartCliWorkbenchSession = serde_json::from_value(mixed).unwrap();
        assert!(!request.valid_acp_options());
    }
    for field in ["token", "draft", "catalog"] {
        let mut invalid = wire.clone();
        invalid["acp"]["acp_native_selection"][field] = json!("private");
        assert!(serde_json::from_value::<StartCliWorkbenchSession>(invalid).is_err());
    }
}

#[test]
fn acp_native_09_history_and_session_share_intent_and_read_legacy_records() {
    let request = launch();
    let mut wire = json!({
        "id":"first", "project_id":"project", "directory":"/workspace",
        "target":request.target, "acp_model_source":"cli_local",
        "state":"ready", "capabilities":{"available":true,"terminal":false,"delivery":"structured"},
        "status":"ready", "auto_resume":true, "previous_turn_interrupted":false
    });
    let legacy: CliWorkbenchSession = serde_json::from_value(wire.clone()).unwrap();
    assert_eq!(legacy.native_summary(), None);
    let legacy: CliWorkbenchRecoverySession = serde_json::from_value(wire.clone()).unwrap();
    assert_eq!(legacy.native_summary(), None);
    wire["acp_native_selection"] = json!(request.acp.unwrap().acp_native_selection);
    let session: CliWorkbenchSession = serde_json::from_value(wire.clone()).unwrap();
    let history: CliWorkbenchRecoverySession = serde_json::from_value(wire).unwrap();
    assert_eq!(session.native_summary(), history.native_summary());
    assert_eq!(session.native_summary().unwrap().option_count, 2);
    assert_eq!(session.acp_native_selection, history.acp_native_selection);
}

#[test]
fn terminal_output_and_input_serialize_compact_base64_and_accept_legacy_byte_arrays() {
    let raw_bytes: Vec<u8> = vec![27, 91, 51, 49, 109, 104, 101, 108, 108, 111, 0, 255];
    let output = CliWorkbenchTerminalOutput {
        bytes: raw_bytes.clone(),
        start: 10,
        next: 22,
        truncated: false,
        finished: false,
    };

    let wire = serde_json::to_value(&output).expect("serialize output");
    let encoded = wire["bytes"].as_str().expect("bytes should serialize as compact base64 string");
    assert_eq!(encoded, "G1szMW1oZWxsbwD/");

    let decoded_b64: CliWorkbenchTerminalOutput =
        serde_json::from_value(wire).expect("deserialize base64 output");
    assert_eq!(decoded_b64.bytes, raw_bytes);
    assert_eq!(decoded_b64.start, 10);
    assert_eq!(decoded_b64.next, 22);

    let legacy_output: CliWorkbenchTerminalOutput = serde_json::from_value(json!({
        "bytes": [27, 91],
        "start": 0,
        "next": 2,
        "truncated": false,
        "finished": true
    }))
    .expect("deserialize legacy integer-array output");
    assert_eq!(legacy_output.bytes, vec![27, 91]);
    assert!(legacy_output.finished);

    let input = CliWorkbenchTerminalInput {
        bytes: vec![27, 91, 65],
        size: Some(CliWorkbenchTerminalSize { rows: 24, cols: 80 }),
    };
    let input_wire = serde_json::to_value(&input).expect("serialize input");
    assert!(input_wire["bytes"].is_string());
    let decoded_input: CliWorkbenchTerminalInput =
        serde_json::from_value(input_wire).expect("deserialize base64 input");
    assert_eq!(decoded_input.bytes, vec![27, 91, 65]);

    let legacy_input: CliWorkbenchTerminalInput = serde_json::from_value(json!({
        "bytes": [27, 91],
        "size": null
    }))
    .expect("deserialize legacy integer-array input");
    assert_eq!(legacy_input.bytes, vec![27, 91]);

    // Empty and 1/2/3-byte padding edge cases
    for sample in [vec![], vec![b'f'], vec![b'f', b'o'], vec![b'f', b'o', b'o']] {
        let roundtrip: CliWorkbenchTerminalInput = serde_json::from_str(
            &serde_json::to_string(&CliWorkbenchTerminalInput {
                bytes: sample.clone(),
                size: None,
            })
            .unwrap(),
        )
        .unwrap();
        assert_eq!(roundtrip.bytes, sample);
    }

    // Invalid base64 must fail cleanly
    assert!(
        serde_json::from_value::<CliWorkbenchTerminalInput>(json!({
            "bytes": "!!!not-base64!!!",
            "size": null
        }))
        .is_err()
    );
}

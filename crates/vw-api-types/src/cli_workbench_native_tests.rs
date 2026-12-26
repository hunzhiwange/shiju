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

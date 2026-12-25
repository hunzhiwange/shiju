use super::*;
use serde_json::{Value, json};

fn request(action: &str) -> Value {
    let target = if action == "install" {
        json!({"kind":"environment", "environment":{"kind":"wsl", "distribution":"Ubuntu"}})
    } else {
        json!({"kind":"installation", "installationId":"instance-1"})
    };
    json!({"appId":"kimi", "action":action, "target":target})
}

#[test]
fn cc_apps_action_contract_roundtrip_fixed_actions_and_preview() {
    for action in ["install", "update", "uninstall"] {
        let wire = request(action);
        let dto: AppActionPreviewRequest = serde_json::from_value(wire.clone()).unwrap();
        assert_eq!(serde_json::to_value(dto).unwrap(), wire);
        let wire = json!({"previewId":"preview-1", "request":wire, "source":"native",
            "confirmationRequired":true, "summary":"Review installation change",
            "displayCommand":"display only; never submitted"});
        let dto: AppActionPreview = serde_json::from_value(wire.clone()).unwrap();
        assert_eq!(serde_json::to_value(dto).unwrap(), wire);
    }
}

#[test]
fn cc_apps_action_contract_roundtrip_rejects_unknown_and_command_inputs() {
    assert!(serde_json::from_value::<AppActionPreviewRequest>(request("execute")).is_err());
    for field in ["command", "argv", "cwd", "env", "path", "displayCommand"] {
        let mut wire = request("update");
        wire[field] = json!("untrusted");
        assert!(serde_json::from_value::<AppActionPreviewRequest>(wire).is_err(), "{field}");
        let mut wire = json!({"previewId":"preview-1", "confirmed":true});
        wire[field] = json!("untrusted");
        assert!(serde_json::from_value::<AppActionSubmitRequest>(wire).is_err(), "{field}");
    }
    for target in [
        json!({"kind":"installation"}),
        json!({"kind":"path","path":"/bin/sh"}),
        json!({"kind":"environment","environment":{"kind":"wsl"}}),
        json!({"kind":"installation","installationId":"i", "command":"sh"}),
    ] {
        let mut wire = request("update");
        wire["target"] = target;
        assert!(serde_json::from_value::<AppActionPreviewRequest>(wire).is_err());
    }
    assert!(serde_json::from_value::<AppActionSubmitRequest>(json!({"previewId":"p"})).is_err());
}

#[test]
fn cc_apps_action_contract_roundtrip_submission_and_existing_task_result() {
    for confirmed in [true, false] {
        let wire = json!({"previewId":"p", "confirmed":confirmed});
        let dto: AppActionSubmitRequest = serde_json::from_value(wire.clone()).unwrap();
        assert_eq!(serde_json::to_value(dto).unwrap(), wire);
    }
    for status in ["queued", "running", "completed", "failed", "cancelled"] {
        let wire = json!({"operationId":"task-1", "status":status});
        let dto: AppActionExecutionResult = serde_json::from_value(wire.clone()).unwrap();
        let _: vw_api_transport::TaskId = dto.operation_id.clone();
        let _: vw_api_task::TaskStatus = dto.status.clone();
        assert_eq!(serde_json::to_value(dto).unwrap(), wire);
    }
}

#[test]
fn cc_apps_action_contract_roundtrip_native_cli_versions() {
    for (app, kind, action, installation) in [
        ("codex", "native_cli_version", "install", None),
        ("gemini", "native_cli_version", "update", Some("instance-1")),
        ("opencode", "open_code_cli_version", "update", Some("instance-2")),
    ] {
        let mut target = json!({"kind":kind, "version":"2.5.1"});
        if let Some(installation) = installation {
            target["installationId"] = json!(installation);
        }
        let wire = json!({"appId":app, "action":action, "target":target});
        let dto: AppActionPreviewRequest = serde_json::from_value(wire.clone()).unwrap();
        assert_eq!(serde_json::to_value(dto).unwrap(), wire);
        let mut extra = wire;
        extra["target"]["package"] = json!("untrusted");
        assert!(serde_json::from_value::<AppActionPreviewRequest>(extra).is_err());
    }
}

#[test]
fn native_cli_registration_contract_round_trips() {
    let with_path =
        NativeCliRegistrationRequest { path: Some("/Users/demo/.local/bin/agy".into()) };
    let wire = json!({"path": "/Users/demo/.local/bin/agy"});
    assert_eq!(serde_json::to_value(&with_path).unwrap(), wire);
    assert_eq!(serde_json::from_value::<NativeCliRegistrationRequest>(wire).unwrap(), with_path);

    let reset = NativeCliRegistrationRequest { path: None };
    let reset_wire = json!({"path": null});
    assert_eq!(serde_json::to_value(&reset).unwrap(), reset_wire);
    assert_eq!(serde_json::from_value::<NativeCliRegistrationRequest>(reset_wire).unwrap(), reset);
    assert_eq!(serde_json::from_value::<NativeCliRegistrationRequest>(json!({})).unwrap(), reset);

    for field in ["command", "argv", "cwd", "env", "installationId", "extra"] {
        let mut bad = json!({"path": "/Users/demo/.local/bin/agy"});
        bad[field] = json!("untrusted");
        assert!(serde_json::from_value::<NativeCliRegistrationRequest>(bad).is_err(), "{field}");
    }

    let base_status = json!({
        "entry": {
            "id": "agy",
            "name": "Antigravity",
            "cliCommand": "agy",
            "runtimeKinds": ["native_cli"]
        },
        "installations": [],
        "managedInstallation": null,
        "environment": {"kind": "macos"},
        "versionMode": "in_place",
        "canInstall": true,
        "canUpdate": false,
        "manualGuidance": []
    });
    let omitted: NativeCliStatus = serde_json::from_value(base_status.clone()).unwrap();
    assert_eq!(omitted.registered_path, None);
    assert_eq!(omitted.registered_installation, None);
    assert_eq!(serde_json::to_value(&omitted).unwrap(), base_status);

    let mut registered_wire = base_status;
    registered_wire["registeredPath"] = json!("/Users/demo/.local/bin/agy");
    registered_wire["registeredInstallation"] = json!("inst-agy-1");
    let registered: NativeCliStatus = serde_json::from_value(registered_wire.clone()).unwrap();
    assert_eq!(registered.registered_path.as_deref(), Some("/Users/demo/.local/bin/agy"));
    assert_eq!(
        registered.registered_installation,
        Some(vw_api_app_identity::AppInstallationId("inst-agy-1".into()))
    );
    assert_eq!(serde_json::to_value(&registered).unwrap(), registered_wire);
}

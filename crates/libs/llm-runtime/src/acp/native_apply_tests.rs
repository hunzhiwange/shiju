use super::*;
use serde_json::json;

fn record(root: &std::path::Path) -> SessionRecord {
    acp_storage::parse_session_record(&json!({
        "schema": acp_types::SESSION_RECORD_SCHEMA, "vwacp_record_id":"s",
        "acp_session_id":"s", "agent_command":"python3", "cwd":root,
        "created_at":"2026-11-03T00:00:00Z", "last_used_at":"2026-11-03T00:00:00Z",
        "last_seq":0, "messages":[], "updated_at":"2026-11-03T00:00:00Z",
    }))
    .unwrap()
}

#[test]
fn acp_native_10_migration_keeps_tools_and_prefers_raw_model_channel() {
    let mut r = record(std::path::Path::new("/fixture"));
    preference::set_desired_model_id(&mut r, Some("old"));
    let state = r.vwacp.as_mut().unwrap();
    state.session_options.as_mut().unwrap().allowed_tools = Some(vec!["read".into()]);
    state.config_options = Some(serde_json::from_value(json!([
        {"id":"engine /模型","name":"Engine","category":"model","type":"select","currentValue":"new","options":[{"value":"new","name":"New"}]},
        {"id":"effort","name":"Effort","category":"thought_level","type":"select","currentValue":"low","options":[{"value":"low","name":"Low"}]}
    ])).unwrap());
    for (id, value) in [
        ("engine /模型", "new"),
        ("reasoning_effort", "obsolete"),
        ("effort", "low"),
        ("mode", "ask"),
    ] {
        preference::set_desired_config_option(&mut r, id, value);
    }
    migrate(&mut r, "fixture");
    let restored =
        acp_storage::parse_session_record(&acp_storage::serialize_session_record_for_disk(&r))
            .unwrap();
    let values = &saved(&restored).unwrap().acp_native_selection.as_ref().unwrap().values;
    assert_eq!(values.len(), 2);
    assert!(values.iter().any(|e| e.address == AcpNativeAddress::Config("engine /模型".into())
        && e.value == AcpNativeValue::Select("new".into())));
    let state = restored.vwacp.unwrap();
    assert_eq!(state.desired_config_options.unwrap()["mode"], "ask");
    let tools = state.session_options.unwrap();
    assert_eq!(tools.allowed_tools.unwrap(), ["read"]);
    assert!(tools.model.is_none());
}

#[cfg(unix)]
#[tokio::test]
async fn acp_native_10_failed_save_restores_model_and_dependent_or_blocks_resend() {
    use std::cell::Cell;
    let dir = tempfile::tempdir().unwrap();
    let script = dir.path().join("peer.py");
    std::fs::write(&script, include_str!("native_peer_test.py")).unwrap();
    let client = AcpClient::new(
        "fixture",
        acp_types::AcpAgentConfig {
            command: "python3".into(),
            args: vec![script.display().to_string()],
            env: Default::default(),
        },
    );
    client.create_session(dir.path()).await.unwrap();
    let mut r = record(dir.path());
    let change = || {
        Some(Some(
            serde_json::from_value(json!({
                "backend":"fixture","values":[
                    {"address":{"config":"effort"},"value":"max"},
                    {"address":{"config":"engine /模型"},"value":"B"}
                ]
            }))
            .unwrap(),
        ))
    };
    let attempts = Cell::new(0);
    let save = |_: SessionRecord, applying: bool| {
        attempts.set(attempts.get() + 1);
        std::future::ready(!applying)
    };
    assert_eq!(
        transact(&client, &mut r, "fixture", change(), save).await,
        Err(AcpNativeError::Rejected)
    );
    assert_eq!(attempts.get(), 3);
    let values = snapshot(&catalog(&client, &r, "fixture").unwrap());
    assert_eq!(values[0].value, AcpNativeValue::Select("A".into()));
    assert_eq!(values[1].value, AcpNativeValue::Select("low".into()));
    assert!(saved(&r).is_none());
    std::fs::write(dir.path().join("deny-rollback"), "").unwrap();
    assert_eq!(
        transact(&client, &mut r, "fixture", change(), |_, applying| std::future::ready(!applying))
            .await,
        Err(AcpNativeError::Stale)
    );
    assert!(saved(&r).unwrap().needs_resync);
    assert_eq!(transact(&client, &mut r, "fixture", None, save).await, Err(AcpNativeError::Stale));
}

#[test]
fn acp_native_10_legacy_ack_and_async_invalidation_are_distinct() {
    let mut r = record(std::path::Path::new("/fixture"));
    preference::set_desired_model_id(&mut r, Some("B"));
    preference::set_desired_config_option(&mut r, "effort", "high");
    migrate(&mut r, "fixture");
    let info = acp_types::SessionCapabilities {
        session_id:"s".into(), modes:None,
        models:Some(serde_json::from_value(json!({"currentModelId":"A","availableModels":[
            {"modelId":"A","name":"A"},{"modelId":"B","name":"B"}
        ]})).unwrap()),
        config_options:Some(serde_json::from_value(json!([
            {"id":"effort","name":"Effort","category":"thought_level","type":"select","currentValue":"low","options":[{"value":"low","name":"Low"},{"value":"high","name":"High"}]}
        ])).unwrap()),
    };
    let live =
        project_native_catalog("fixture", NativeAccess::Custom, AcpModelSource::CliLocal, &info)
            .unwrap();
    assert_eq!(
        confirm(&live, &saved(&r).unwrap().acp_native_selection.as_ref().unwrap().values),
        Err(AcpNativeError::Stale)
    );
    let shown = display(live, &r);
    assert_eq!(shown.options[0].state, AcpNativeState::Invalidated);
    assert_eq!(shown.options[1].state, AcpNativeState::Acknowledged);
    assert_eq!(shown.options[1].current, Some(AcpNativeValue::Select("B".into())));
    assert_eq!(info.models.unwrap().current_model_id.to_string(), "A");
}

#[test]
fn native_effort_default_uses_live_choices_without_overriding_explicit_selection() {
    let info = acp_types::SessionCapabilities {
        session_id: "s".into(),
        models: None,
        modes: None,
        config_options: Some(serde_json::from_value(json!([{
            "id":"custom", "name":"Reasoning", "category":"thought_level", "type":"select",
            "currentValue":"high", "options":[{"value":"high","name":"High"},
            {"value":"low","name":"Low"},{"value":"minimal","name":"Minimal"}]
        }])).unwrap()),
    };
    let mut cat = project_native_catalog("fixture", NativeAccess::Custom, AcpModelSource::CliLocal, &info).unwrap();
    assert_eq!(default_effort(&cat, &[]).unwrap().value, AcpNativeValue::Select("minimal".into()));
    assert_eq!(default_effort(&cat, &snapshot(&cat)), None);
    let AcpNativeKind::Select(choices) = &mut cat.options[0].kind else { panic!() };
    choices.pop();
    assert_eq!(default_effort(&cat, &[]).unwrap().value, AcpNativeValue::Select("low".into()));
    cat.options[0].read_only = Some(AcpNativeReadOnly::Policy);
    assert_eq!(default_effort(&cat, &[]), None);
}

#[test]
fn acp_native_18_live_default_is_not_an_explicit_choice() {
    let record = record(std::path::Path::new("/fixture"));
    let catalog = AcpNativeCatalog {
        backend: "fixture".into(),
        options: vec![AcpNativeOption {
            address: AcpNativeAddress::Config("fast".into()),
            category: Some("speed".into()),
            name: "Fast".into(),
            description: None,
            kind: AcpNativeKind::Boolean,
            current: Some(AcpNativeValue::Boolean(false)),
            state: AcpNativeState::Confirmed,
            read_only: None,
        }],
    };
    let shown = display(catalog, &record);
    assert_eq!(shown.options[0].state, AcpNativeState::Default);
    assert_eq!(shown.options[0].current, Some(AcpNativeValue::Boolean(false)));
}

#[test]
fn codex_speed_accepts_only_advertised_tiers_and_preserves_old_fast_mode() {
    let info = acp_types::SessionCapabilities {
        session_id: "s".into(),
        models: None,
        modes: None,
        config_options: Some(serde_json::from_value(json!([{
            "id":"fast-mode", "name":"Speed", "category":"speed", "type":"select",
            "currentValue":"fast", "options":[
                {"value":"standard","name":"Standard"},
                {"value":"fast","name":"Fast"},
                {"value":"ultrafast","name":"Ultrafast"}
            ]
        }])).unwrap()),
    };
    let mut cat = project_native_catalog(
        "codex", NativeAccess::VerifiedBuiltin, AcpModelSource::CliLocal, &info,
    ).unwrap();
    let speed = |value| [AcpNativeEntry {
        address: AcpNativeAddress::Config("fast-mode".into()),
        value,
    }];
    assert_eq!(confirm(&cat, &speed(AcpNativeValue::Boolean(true))), Ok(()));
    let ultra = AcpNativeValue::Select("ultrafast".into());
    assert_eq!(confirm(&cat, &speed(ultra.clone())), Err(AcpNativeError::Stale));
    cat.options[0].current = Some(ultra.clone());
    assert_eq!(confirm(&cat, &speed(ultra.clone())), Ok(()));
    cat.options[0].current = Some(AcpNativeValue::Select("standard".into()));
    assert_eq!(confirm(&cat, &speed(AcpNativeValue::Boolean(false))), Ok(()));
    let AcpNativeKind::Select(items) = &mut cat.options[0].kind else { panic!() };
    items.pop();
    assert_eq!(confirm(&cat, &speed(ultra)), Err(AcpNativeError::InvalidChoice));
}

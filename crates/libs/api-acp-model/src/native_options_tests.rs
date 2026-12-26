use crate::native_options::*;
use serde_json::{Value, json};

fn saved() -> Value {
    json!({"backend":"local","values":[
        {"address":"model","value":"组织/模型 A"},
        {"address":"mode","value":"extra high"},
        {"address":{"config":"model"},"value":false},
        {"address":{"config":"mode"},"value":"超高/扩展"}
    ]})
}

#[test]
fn acp_native_01_saved_intent_preserves_channels_and_false_only() {
    let selection: AcpNativeSelection = serde_json::from_value(saved()).unwrap();
    assert_eq!(selection.values[2].value, AcpNativeValue::Boolean(false));
    assert_eq!(serde_json::to_value(selection).unwrap(), saved());
}

#[test]
fn acp_native_01_patch_distinguishes_absent_clear_and_replace() {
    let mut current = None;
    for (wire, expected) in [
        (json!({"acp_native_selection":saved()}), Some(saved())),
        (json!({}), Some(saved())),
        (json!({"acp_native_selection":null}), None),
    ] {
        let patch: AcpNativePatch = serde_json::from_value(wire.clone()).unwrap();
        assert_eq!(serde_json::to_value(&patch).unwrap(), wire);
        patch.apply(&mut current);
        assert_eq!(current.as_ref().map(|s| serde_json::to_value(s).unwrap()), expected);
    }
}

#[test]
fn acp_native_01_rejects_untrusted_payloads() {
    for field in
        ["command", "writable", "elevated_level", "api_key", "token", "options", "provider_id"]
    {
        let mut input = saved();
        input[field] = json!(true);
        assert!(serde_json::from_value::<AcpNativeSelection>(input).is_err());
        let mut input = saved();
        input["values"][0][field] = json!(true);
        assert!(serde_json::from_value::<AcpNativeSelection>(input).is_err());
    }
    for entry in [
        json!({"address":"model","value":false}),
        json!({"address":"mode","value":5}),
        json!({"address":{"config":"permissionMode"},"value":"full"}),
        json!({"address":{"config":"elevated_level"},"value":"full"}),
        json!({"address":{"config":"foo","command":"x"},"value":"x"}),
        json!({"address":{"config":"a\nb"},"value":"x"}),
        json!({"address":"model","value":" "}),
        json!({"address":"model","value":"x".repeat(513)}),
    ] {
        assert!(
            serde_json::from_value::<AcpNativeSelection>(json!({"backend":"a","values":[entry]}))
                .is_err()
        );
    }
    assert!(
        serde_json::from_str::<AcpNativeSelection>(
            r#"{"backend":"a","values":[{"address":"model","value":"a","value":"b"}]}"#
        )
        .is_err()
    );
}

#[test]
fn acp_native_01_rejects_duplicate_empty_and_oversized_selections() {
    for count in [0, 2, 65] {
        let values: Vec<_> = (0..count)
            .map(|i| {
                json!({
                    "address":{"config":(if count==2 {0} else {i}).to_string()}, "value":true
                })
            })
            .collect();
        assert!(
            serde_json::from_value::<AcpNativeSelection>(json!({"backend":"a","values":values}))
                .is_err()
        );
    }
}

#[test]
fn acp_native_01_catalog_keeps_groups_and_checks_latest_declaration() {
    let wire = json!({"backend":"local","options":[{
        "address":{"config":"effort"},"category":"vendor/new","name":"强度","description":"推理预算",
        "kind":{"select":[{"id":"x/high","name":"超高","description":"更多时间","group":{"id":"advanced","name":"高级"}}]},
        "current":"x/high","state":"confirmed","read_only":null
    }]});
    let mut catalog: AcpNativeCatalog = serde_json::from_value(wire.clone()).unwrap();
    assert_eq!(serde_json::to_value(&catalog).unwrap(), wire);
    let mut selection: AcpNativeSelection = serde_json::from_value(json!({
        "backend":"local","values":[{"address":{"config":"effort"},"value":"x/high"}]
    }))
    .unwrap();
    assert_eq!(catalog.validate_selection(&selection), Ok(()));
    selection.values[0].value = AcpNativeValue::Boolean(false);
    assert_eq!(catalog.validate_selection(&selection), Err(AcpNativeError::InvalidType));
    selection.values[0].value = AcpNativeValue::Select("gone".into());
    assert_eq!(catalog.validate_selection(&selection), Err(AcpNativeError::InvalidChoice));
    catalog.options[0].read_only = Some(AcpNativeReadOnly::Permission);
    assert_eq!(catalog.validate_selection(&selection), Err(AcpNativeError::ReadOnly));
}

#[test]
fn acp_native_01_draft_and_session_accept_only_intent() {
    let draft = json!({"project_id":"p","agent":"local"});
    let query = json!({"query":draft});
    let preview = json!({"preview":{"draft":draft,"acp_native_selection":saved()}});
    for request in [query, preview] {
        let parsed: AcpNativeDraftRequest = serde_json::from_value(request.clone()).unwrap();
        assert_eq!(serde_json::to_value(parsed).unwrap(), request);
    }
    assert!(
        serde_json::from_value::<AcpNativeDraftRequest>(
            json!({"query":{"project_id":"p","agent":"a","directory":"/"}})
        )
        .is_err()
    );
    assert!(
        serde_json::from_value::<AcpNativeSessionUpdate>(
            json!({"set":{"acp_native_selection":saved(),"writable":true}})
        )
        .is_err()
    );
    assert_eq!(
        serde_json::from_value::<AcpNativeSessionUpdate>(json!("clear")).unwrap(),
        AcpNativeSessionUpdate::Clear
    );
    assert_ne!(
        AcpNativeResponse::NoCapability,
        AcpNativeResponse::Failed(AcpNativeError::LoginRequired)
    );
}

#[test]
fn acp_native_01_catalog_rejects_invalid_types_duplicates_and_limits() {
    let option = json!({"address":{"config":"thinking"},"name":"思考","kind":"boolean","current":false,"state":"default"});
    let parse = |options: Value| {
        serde_json::from_value::<AcpNativeCatalog>(json!({"backend":"local","options":options}))
    };
    let catalog = parse(json!([option])).unwrap();
    let selection = serde_json::from_value(
        json!({"backend":"local","values":[{"address":{"config":"thinking"},"value":false}]}),
    )
    .unwrap();
    assert_eq!(catalog.validate_selection(&selection), Ok(()));
    assert!(parse(json!([option, option])).is_err());
    for (key, value) in [
        ("current", json!("false")),
        ("name", json!("x\u{0}y")),
        ("description", json!("a".repeat(4097))),
        ("kind", json!({"unsupported":"future"})),
    ] {
        let mut bad = option.clone();
        bad[key] = value;
        assert!(parse(json!([bad])).is_err());
    }
}

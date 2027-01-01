use super::*;
use serde_json::json;
#[cfg(unix)]
#[tokio::test]
async fn acp_session_options_follow_capabilities_protocol_and_persistence() {
    let temp = tempfile::tempdir().unwrap();
    let script = temp.path().join("agent.py");
    std::fs::write(&script, r#"
import json, sys
options = [{'id':'effort','name':'思考强度','category':'thought_level','type':'select','currentValue':'low','options':[{'value':'low','name':'低'},{'value':'high','name':'高'},{'value':'reject','name':'拒绝'}]}]
for line in sys.stdin:
    req=json.loads(line)
    if 'id' not in req: continue
    method=req['method']; p=req.get('params',{})
    error=None
    if method=='initialize': result={'protocolVersion':1,'agentCapabilities':{},'authMethods':[]}
    elif method=='session/new': result={'sessionId':'fixture-session','modes':{'currentModeId':'ask','availableModes':[{'id':'ask','name':'询问'},{'id':'code','name':'编码'}]},'models':{'currentModelId':'small','availableModels':[{'modelId':'small','name':'小模型'},{'modelId':'large','name':'大模型'}]},'configOptions':options}
    elif method=='session/set_mode':
        print(json.dumps({'jsonrpc':'2.0','id':900,'method':'fs/write_text_file','params':{'sessionId':'fixture-session','path':sys.argv[1]+'/must-not-exist','content':'denied'}}),flush=True)
        permission=json.loads(sys.stdin.readline())
        if 'error' not in permission: error={'code':-32603,'message':'mode changed local permissions'}
        result={}
    elif method=='session/set_model': result={}
    elif method=='session/set_config_option':
        if p['value']=='reject': error={'code':-32602,'message':'rejected'}
        else: options[0]['currentValue']=p['value']; result={'configOptions':options}
    else: error={'code':-32601,'message':'unexpected request '+method}
    out={'jsonrpc':'2.0','id':req['id']}
    if error: out['error']=error
    else: out['result']=result
    print(json.dumps(out),flush=True)
"#).unwrap();
    let client = acp_client::AcpClient::new(
        "fixture",
        acp_types::AcpAgentConfig {
            command: "python3".into(),
            args: vec![
                script.to_string_lossy().into_owned(),
                temp.path().to_string_lossy().into_owned(),
            ],
            env: Default::default(),
        },
    )
    .with_permission_mode(acp_types::PermissionMode::DenyAll);
    assert!(client.session_capabilities("fixture-session").is_none());
    let info = client.create_session(temp.path()).await.unwrap();
    let options = native_advertised(client.session_capabilities(&info.session_id).unwrap());
    assert_eq!(options.options.len(), 3);
    assert_eq!(options.options[2].choices[1].name, "高");
    let mut record = acp_storage::parse_session_record(&json!({
        "schema": acp_types::SESSION_RECORD_SCHEMA, "vwacp_record_id":"fixture-session",
        "acp_session_id":"fixture-session", "agent_command":"python3", "cwd":temp.path(),
        "created_at":"2026-11-03T00:00:00Z", "last_used_at":"2026-11-03T00:00:00Z", "last_seq":0, "messages":[], "updated_at":"2026-11-03T00:00:00Z",
    })).unwrap();
    for (kind, value) in [
        (AcpOptionKind::Mode, "code"),
        (AcpOptionKind::Model, "large"),
        (AcpOptionKind::Config { id: "effort".into() }, "high"),
    ] {
        apply_selection(&client, &mut record, AcpSessionSelection { kind, value: value.into() })
            .await
            .unwrap();
    }
    assert!(has_saved_config_category(&record, SessionConfigOptionCategory::ThoughtLevel));
    assert!(!has_saved_config_category(&record, SessionConfigOptionCategory::Model));
    assert!(!temp.path().join("must-not-exist").exists());
    let saved = acp_storage::serialize_session_record_for_disk(&record);
    let file = temp.path().join("session.json");
    std::fs::write(&file, serde_json::to_vec(&saved).unwrap()).unwrap();
    let loaded = acp_storage::parse_session_record(
        &serde_json::from_slice(&std::fs::read(file).unwrap()).unwrap(),
    )
    .unwrap();
    assert_eq!(acp_access_policy::session_mode_preference::get_desired_mode_id(loaded.vwacp.as_ref()).as_deref(), Some("code"));
    assert_eq!(acp_access_policy::session_mode_preference::get_desired_model_id(loaded.vwacp.as_ref()).as_deref(), Some("large"));
    assert_eq!(
        acp_access_policy::session_mode_preference::get_desired_config_options(loaded.vwacp.as_ref()).get("effort").map(String::as_str),
        Some("high")
    );
    for value in ["reject", "unadvertised"] {
        assert!(
            apply_selection(
                &client,
                &mut record,
                AcpSessionSelection {
                    kind: AcpOptionKind::Config { id: "effort".into() },
                    value: value.into()
                }
            )
            .await
            .is_err()
        );
        assert_eq!(acp_storage::serialize_session_record_for_disk(&record), saved);
        assert_eq!(
            native_advertised(client.session_capabilities(&info.session_id).unwrap()).options[2]
                .current,
            "high"
        );
    }
    client.close().await.unwrap();
    assert!(client.session_capabilities(&info.session_id).is_none());
}

#[test]
fn acp_session_options_follow_capabilities_config_categories_replace_legacy_selectors() {
    let info = acp_types::SessionCapabilities {
        session_id: "session".into(),
        modes: serde_json::from_value(json!({"currentModeId":"ask","availableModes":[{"id":"ask","name":"Ask"}]})).ok(),
        models: None,
        config_options: Some(serde_json::from_value(json!([{
            "id":"workflow","name":"工作模式","category":"mode","type":"select","currentValue":"plan",
            "options":[{"group":"work","name":"工作","options":[{"value":"plan","name":"计划"},{"value":"code","name":"编码"}]}]
        }])).unwrap()),
    };
    let options = native_advertised(info);
    assert_eq!(options.options.len(), 1);
    assert_eq!(options.options[0].kind, AcpOptionKind::Config { id: "workflow".into() });
    assert_eq!(options.options[0].choices.len(), 2);
    assert_eq!(options.options[0].current, "plan");
}

#[test]
fn acp_model_source_session_controls_managed_models_are_not_native_choices() {
    let info = acp_types::SessionCapabilities {
        session_id: "managed".into(), modes: None,
        models: serde_json::from_value(json!({"currentModelId":"native","availableModels":[{"modelId":"native","name":"Native"}]})).ok(),
        config_options: None,
    };
    let options = advertised(info);
    assert!(
        !options.options.iter().any(|option| option.kind == AcpOptionKind::Model),
        "managed Provider selection must not be replaced by a native CLI model"
    );
}

#[test]
fn acp_model_source_defaults_follow_verified_cli_capabilities() {
    use vw_api_acp_model::acp_model_source::{AcpModelSource, AcpModelSourceCapability};
    for agent in ["cursor", "trae", "unknown-custom-driver", "claude", "codex"] {
        let mut options = AcpSessionOptions::default();
        annotate_model_source(&host(), &mut options, agent);
        let supports_client = options.model_source_capabilities.iter().any(|capability| {
            matches!(
                capability,
                AcpModelSourceCapability::Supported { source: AcpModelSource::SessionModel }
            )
        });
        assert_eq!(
            options.acp_model_source,
            if supports_client { AcpModelSource::SessionModel } else { AcpModelSource::CliLocal }
        );
        if matches!(agent, "cursor" | "unknown-custom-driver") {
            assert!(!supports_client);
        }
    }
}

#[test]
fn acp_native_10_model_config_keeps_raw_id_only_for_bound_local_session() {
    let info = acp_types::SessionCapabilities {
        session_id: "managed".into(), models: None, modes: None,
        config_options: Some(serde_json::from_value(json!([
            {"id":"llm","name":"Model","category":"model","type":"select","currentValue":"native","options":[{"value":"native","name":"Native"},{"value":"other","name":"Other"}]},
            {"id":"mode","name":"Mode","category":"mode","type":"select","currentValue":"ask","options":[{"value":"ask","name":"Ask"},{"value":"plan","name":"Plan"}]}
        ])).unwrap()),
    };
    assert_eq!(native_advertised(info.clone()).options.len(), 2);
    let native = project_options(&host(), Some(info.clone()), None);
    assert_eq!(native.options[0].kind, AcpOptionKind::Model);
    assert_eq!(native.options[0].choices.len(), 1);
    assert_eq!(native.options[0].choices[0].id, "native");
    assert_eq!(native.options.len(), 1);
    let mut selection = super::super::lifecycle::Selection {
        agent: "fixture".into(),
        model: vw_api_acp_model::acp_model_source::AcpSessionModelSelection {
            source: AcpModelSource::CliLocal, provider_id: None, model: None,
        },
        generation: 1, record_id: "bound".into(),
    };
    let editable = project_options(&host(), Some(info.clone()), Some(&selection));
    assert_eq!(editable.options.len(), 1);
    assert_eq!(editable.options[0].kind, AcpOptionKind::Config { id: "llm".into() });
    assert_eq!(editable.options[0].choices.len(), 2);
    selection.model.source = AcpModelSource::SessionModel;
    assert!(project_options(&host(), Some(info.clone()), Some(&selection)).options.is_empty());
    assert!(advertised(info).options.is_empty());
}

#[test]
fn acp_model_source_session_controls_disconnected_keeps_provider_identity() {
    use vw_api_acp_model::acp_model_source::{AcpModelSource, AcpSessionModelSelection};
    let selection = super::super::lifecycle::Selection {
        agent: "unknown-custom-driver".into(),
        model: AcpSessionModelSelection {
            source: AcpModelSource::SessionModel,
            provider_id: Some("provider".into()),
            model: Some("provider/nested/model".into()),
        },
        generation: 2,
        record_id: "recoverable-record".into(),
    };
    let options = project_options(&host(), None, Some(&selection));
    assert!(!options.connected);
    assert_eq!(
        options.selected_model.and_then(|selection| selection.model).as_deref(),
        Some("provider/provider/nested/model")
    );
    assert!(matches!(
        options.model_source_capabilities[0],
        vw_api_acp_model::acp_model_source::AcpModelSourceCapability::Unsupported { .. }
    ));
}

#[test]
fn acp_public_permission_options_only_expose_host_modes() {
    let mut info = acp_types::SessionCapabilities {
        session_id: "public-controls".into(),
        modes: serde_json::from_value(json!({
            "currentModeId":"ask",
            "availableModes":[{"id":"ask","name":"Ask"},{"id":"bypass","name":"Bypass"}]
        })).unwrap(),
        models: serde_json::from_value(json!({
            "currentModelId":"small",
            "availableModels":[{"modelId":"small","name":"Small"}]
        })).unwrap(),
        config_options: Some(serde_json::from_value(json!([
            {"id":"custom-control","name":"Custom","category":"mode","type":"select","currentValue":"ask","options":[{"value":"ask","name":"Ask"}]},
            {"id":"edit_approval_policy","name":"Edit","type":"select","currentValue":"ask","options":[{"value":"ask","name":"Ask"}]},
            {"id":"another-control","name":"Permission","category":"permission","type":"select","currentValue":"ask","options":[{"value":"ask","name":"Ask"}]},
            {"id":"effort","name":"Thought","category":"thought_level","type":"select","currentValue":"low","options":[{"value":"low","name":"Low"}]}
        ])).unwrap()),
    };
    for kind in [
        AcpOptionKind::Mode,
        AcpOptionKind::Config { id: "mode".into() },
        AcpOptionKind::Config { id: "edit_approval_policy".into() },
        AcpOptionKind::Config { id: "custom-control".into() },
        AcpOptionKind::Config { id: "another-control".into() },
    ] {
        assert!(reject_public_permission_selection(&kind, Some(&info)).is_err());
    }
    let model = AcpOptionKind::Model;
    let effort = AcpOptionKind::Config { id: "effort".into() };
    assert!(reject_public_permission_selection(&effort, Some(&info)).is_ok());
    let kinds = |options: AcpSessionOptions| {
        options.options.into_iter().map(|option| option.kind).collect::<Vec<_>>()
    };
    let projected = project_options(&host(), Some(info.clone()), None);
    assert_eq!(kinds(projected), [model.clone(), effort.clone()]);
    assert_eq!(kinds(advertised(info.clone())), std::slice::from_ref(&effort));
    assert!(project_options(&host(), None, None).options.is_empty());
    info.config_options.as_mut().unwrap().remove(0);
    assert_eq!(kinds(project_options(&host(), Some(info), None)), [model, effort]);
}

#[cfg(windows)]
#[test]
fn windows_acp_model_source_does_not_project_historical_release() {
    let mut options = AcpSessionOptions {
        verified_cli_release: Some("historical release".into()),
        verified_platform: Some("Darwin arm64".into()),
        ..Default::default()
    };
    annotate_model_source(&host(), &mut options, "vtcode");
    assert!(options.verified_cli_release.is_none());
    assert!(options.verified_platform.is_none());
}

fn host() -> Host {
    Host {
        tenant: vw_api_transport::TenantScope::default,
        open: |_, _| unreachable!("projection does not open storage"),
        session_name: super::super::session::acp_session_name,
        verified_release: super::super::model_source::drivers::verified_release,
        capabilities: super::super::model_source::drivers::capabilities,
    }
}

use super::super::native_options::{
    NativeAccess, project_native_catalog, validate_native_selection,
};
use vw_api_acp_model::{acp_model_source::AcpModelSource, native_options::*};

fn native_info(config: serde_json::Value) -> acp_types::SessionCapabilities {
    acp_types::SessionCapabilities {
        session_id: "fixture".into(),
        models: serde_json::from_value(json!({"currentModelId":"old","availableModels":[{"modelId":"old","name":"Old"}]})).unwrap(),
        modes: serde_json::from_value(json!({"currentModeId":"low","availableModes":[{"id":"low","name":"Low"},{"id":"high","name":"High"}]})).unwrap(),
        config_options: Some(serde_json::from_value(config).unwrap()),
    }
}

fn native_select(id: &str, category: &str) -> serde_json::Value {
    json!({"id":id,"category":category,"name":"Option","type":"select","currentValue":"low","options":[{"value":"low","name":"Low"},{"value":"high","name":"High"}]})
}

#[test]
fn managed_default_effort_uses_lowest_common_live_level() {
    for (agent, id, category, low) in [
        ("codex", "reasoning_effort", "thought_level", "none"),
        ("claude", "effort", "effort", "high"),
        ("copilot", "reasoning_effort", "thought_level", "minimal"),
        ("opencode", "effort", "thought_level", "low"),
    ] {
        let mut option = native_select(id, category);
        option["currentValue"] = json!("max");
        option["options"] = json!([
            {"group":"a","name":"A","options":[{"value":"max","name":"Max"}]},
            {"group":"b","name":"B","options":[{"value":low,"name":"Lowest"}]}
        ]);
        let options = native_info(json!([option])).config_options.unwrap();
        assert_eq!(managed_default_effort(agent, &options, |_| true), Some((id.into(), low.into())));
        assert_eq!(managed_default_effort(agent, &options, |level| level == "max"), None);
        assert_eq!(managed_default_effort(agent, &options, |_| false), None);
        assert_eq!(managed_default_effort("unknown", &options, |_| true), None);
    }
}

#[test]
fn acp_native_04_grouped_model_and_typed_settings() {
    let info = native_info(json!([
        {"id":"engine","category":"model","name":"Model","description":"Details","type":"select","currentValue":"",
         "options":[{"group":"g","name":"Group","options":[{"value":"vendor/模型 A/high","name":"A","description":"First"},{"value":"b","name":"B"}]}]},
        native_select("thinking","thought_level"),native_select("tier","speed"),
        native_select("context_window","model_config"),
        {"id":"stream","type":"boolean","name":"Stream","currentValue":false},
        native_select("unknown","_vendor")
    ]));
    let catalog = project_native_catalog(
        "project-demo",
        NativeAccess::Custom,
        AcpModelSource::CliLocal,
        &info,
    )
    .unwrap();
    let options = &catalog.options;
    assert!(!options.iter().any(|o| o.address == AcpNativeAddress::Model));
    assert_eq!(options[0].current, None);
    let AcpNativeKind::Select(items) = &options[0].kind else { panic!() };
    assert_eq!(items[0].group.as_ref().unwrap().id, "g");
    assert_eq!(items[0].description.as_deref(), Some("First"));
    assert_eq!(items[1].id, "b");
    assert!(options[..5].iter().all(|o| o.read_only.is_none()));
    assert_eq!(options[4].current, Some(AcpNativeValue::Boolean(false)));
    assert_eq!(options[5].read_only, Some(AcpNativeReadOnly::UnknownSemantics));
    let mut selection = AcpNativeSelection {
        backend: "project-demo".into(),
        values: vec![
            AcpNativeEntry {
                address: AcpNativeAddress::Config("engine".into()),
                value: AcpNativeValue::Select("vendor/模型 A/high".into()),
            },
            AcpNativeEntry {
                address: AcpNativeAddress::Config("stream".into()),
                value: AcpNativeValue::Boolean(true),
            },
        ],
    };
    let validate = |selection: &AcpNativeSelection| {
        validate_native_selection(
            "project-demo",
            NativeAccess::Custom,
            AcpModelSource::CliLocal,
            &info,
            selection,
        )
    };
    validate(&selection).unwrap();
    selection.values[1].value = AcpNativeValue::Select("true".into());
    assert_eq!(validate(&selection), Err(AcpNativeError::InvalidType));
}

#[test]
fn acp_native_04_mode_requires_trusted_binding_and_safe_values() {
    let mut info = native_info(json!([
        native_select("elevated_level", "thought_level"),
        native_select("sandbox", "model"),
        native_select("custom", "approval")
    ]));
    let project = |backend, access, info: &acp_types::SessionCapabilities| {
        project_native_catalog(backend, access, AcpModelSource::CliLocal, info).unwrap()
    };
    let trusted = project("pi", NativeAccess::VerifiedBuiltin, &info);
    assert!(trusted.options[..3].iter().all(|o| o.read_only.is_some()));
    let mode = trusted.options.last().unwrap();
    assert_eq!(mode.category.as_deref(), Some("thought_level"));
    assert!(mode.read_only.is_none());
    for (backend, access) in [
        ("pi", NativeAccess::Custom),
        ("unknown", NativeAccess::Custom),
        ("opencode", NativeAccess::VerifiedBuiltin),
    ] {
        assert!(project(backend, access, &info).options.last().unwrap().read_only.is_some());
    }
    info.config_options.as_mut().unwrap().push(native_select("thinking", "thought_level"));
    assert!(
        !project("pi", NativeAccess::VerifiedBuiltin, &info)
            .options
            .iter()
            .any(|o| o.address == AcpNativeAddress::Mode)
    );
    info.config_options = None;
    info.modes.as_mut().unwrap().available_modes[1].id = "full".into();
    assert!(
        project("openclaw", NativeAccess::VerifiedBuiltin, &info)
            .options
            .last()
            .unwrap()
            .read_only
            .is_some()
    );
}

#[test]
fn acp_native_04_source_employee_and_process_locks() {
    let info = native_info(json!([native_select("effort", "effort")]));
    for (backend, access) in
        [("employee-acp", NativeAccess::VerifiedBuiltin), ("pi", NativeAccess::Restricted)]
    {
        let catalog =
            project_native_catalog(backend, access, AcpModelSource::CliLocal, &info).unwrap();
        assert!(catalog.options.iter().all(|o| o.read_only.is_some()));
    }
    assert_eq!(
        project_native_catalog(
            "claude",
            NativeAccess::VerifiedBuiltin,
            AcpModelSource::SessionModel,
            &info
        ),
        Err(AcpNativeError::SourceMismatch)
    );
    assert_eq!(advertised(info).options.len(), 1);
}

#[test]
fn acp_native_04_role_and_approval_are_separate() {
    let mut info = native_info(json!([native_select("approval_policy", "speed")]));
    info.modes = serde_json::from_value(json!({"currentModeId":"plan","availableModes":[{"id":"agent","name":"Agent"},{"id":"plan","name":"Plan"}]})).unwrap();
    let catalog = project_native_catalog(
        "deepagents",
        NativeAccess::VerifiedBuiltin,
        AcpModelSource::CliLocal,
        &info,
    )
    .unwrap();
    assert_eq!(catalog.options[0].read_only, Some(AcpNativeReadOnly::Permission));
    assert!(catalog.options[0].current.is_none());
    assert_eq!(catalog.options[1].address, AcpNativeAddress::Model);
    assert_eq!(catalog.options[2].address, AcpNativeAddress::Mode);
    assert!(catalog.options[2].read_only.is_none());
}

#[test]
fn acp_native_04_unknown_wire_kind_and_duplicate_ids_fail_closed() {
    // The pinned schema rejects unknown kinds before SessionCapabilities is constructed.
    let mut unknown = native_select("thinking", "thought_level");
    unknown["type"] = json!("range");
    assert!(serde_json::from_value::<agent_client_protocol::SessionConfigOption>(unknown).is_err());
    let info =
        native_info(json!([native_select("engine", "model"), native_select("engine", "speed")]));
    assert_eq!(
        project_native_catalog("demo", NativeAccess::Custom, AcpModelSource::CliLocal, &info),
        Err(AcpNativeError::Duplicate)
    );
}

#[test]
fn acp_native_04_empty_catalog_and_missing_categories() {
    let mut info = native_info(json!([]));
    info.models = None;
    info.modes = None;
    let project = |info: &acp_types::SessionCapabilities| {
        project_native_catalog("demo", NativeAccess::Custom, AcpModelSource::CliLocal, info)
            .unwrap()
    };
    assert!(project(&info).options.is_empty());
    let mut thinking = native_select("thinking", "thought_level");
    thinking.as_object_mut().unwrap().remove("category");
    info.config_options =
        Some(serde_json::from_value(json!([thinking, native_select("effort", "speed")])).unwrap());
    let catalog = project(&info);
    assert_eq!(catalog.options[0].category.as_deref(), Some("thought_level"));
    assert_eq!(catalog.options[1].category.as_deref(), Some("speed"));
    assert_eq!(catalog.options[0].current, Some(AcpNativeValue::Select("low".into())));
}

#[test]
fn native_mode_projection_preserves_access_locks_and_wire_values() {
    let info = native_info(json!([
        {"id":"fast-mode","name":"Fast","type":"boolean","currentValue":false,"category":"speed"},
        {"id":"ultracode","name":"Ultracode","type":"boolean","currentValue":true},
        {"id":"ultra-code","name":"Private","type":"boolean","currentValue":true,"category":"permission"}
    ]));
    let project = |access| project_native_catalog("claude", access, AcpModelSource::CliLocal, &info).unwrap();
    let live = project(NativeAccess::VerifiedBuiltin);
    assert_eq!(live.options[0].current, Some(AcpNativeValue::Boolean(false)));
    assert_eq!(live.options[1].category.as_deref(), Some("ultracode"));
    assert_eq!(live.options[1].read_only, None);
    assert_eq!(live.options[2].read_only, Some(AcpNativeReadOnly::Permission));
    assert_eq!(live.options[2].current, None);
    assert_eq!(project(NativeAccess::Custom).options[1].read_only, Some(AcpNativeReadOnly::UnknownSemantics));
    assert_eq!(project(NativeAccess::Restricted).options[0].read_only, Some(AcpNativeReadOnly::Policy));
}

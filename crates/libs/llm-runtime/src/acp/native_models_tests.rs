use super::*;

#[test]
fn acp_native_11_draft_presets_keep_defaults_and_validate_model_intent() {
    for (backend, models, id, other) in [
        ("codex", CODEX, "gpt-6.3-astra", "opus"),
        ("codex", CODEX, "gpt-6.2-sol", "opus"),
        ("claude", CLAUDE, "claude-opus-5-5", "opus"),
    ] {
        let AcpNativeResponse::Catalog(initial) =
            preview(backend, models, None, &Default::default()).unwrap()
        else {
            panic!()
        };
        assert_eq!(initial.options.len(), if backend == "claude" { 4 } else { 3 });
        let option = &initial.options[0];
        assert_eq!(option.state, AcpNativeState::Preset);
        assert_eq!(option.current, None);
        assert_eq!(option.read_only, None);
        assert_eq!(option.address, AcpNativeAddress::Config("model".into()));
        let mut intent = AcpNativeSelection {
            backend: backend.into(),
            values: vec![AcpNativeEntry {
                address: option.address.clone(),
                value: AcpNativeValue::Select(id.into()),
            }],
        };
        let AcpNativeResponse::Catalog(selected) =
            preview(backend, models, Some(&intent), &Default::default()).unwrap()
        else {
            panic!()
        };
        assert_eq!(selected.options[0].current.as_ref(), Some(&intent.values[0].value));
        assert_eq!(selected.options[0].state, AcpNativeState::Preset);
        assert_eq!(
            preview(backend, models, None, &Default::default()),
            Ok(AcpNativeResponse::Catalog(initial))
        );
        intent.values[0].value = AcpNativeValue::Select(other.into());
        assert_eq!(
            preview(backend, models, Some(&intent), &Default::default()),
            Err(AcpNativeError::InvalidChoice)
        );
        intent.values[0].address = AcpNativeAddress::Config("effort".into());
        assert_eq!(
            preview(backend, models, Some(&intent), &Default::default()),
            Err(AcpNativeError::Stale)
        );
    }
}

#[test]
fn drafts_offer_a_preset_reasoning_effort() {
    for (backend, models, id, top) in
        [("codex", CODEX, "reasoning_effort", "xhigh"), ("claude", CLAUDE, "effort", "max")]
    {
        let address = AcpNativeAddress::Config(id.into());
        let AcpNativeResponse::Catalog(initial) =
            preview(backend, models, None, &Default::default()).unwrap()
        else {
            panic!()
        };
        let effort = initial.options.iter().find(|o| o.address == address).unwrap();
        assert_eq!(effort.category.as_deref(), Some("thought_level"));
        assert_eq!(effort.state, AcpNativeState::Preset);
        assert_eq!((effort.current.as_ref(), effort.read_only), (None, None));
        let mut intent = AcpNativeSelection {
            backend: backend.into(),
            values: vec![AcpNativeEntry {
                address: address.clone(),
                value: AcpNativeValue::Select(top.into()),
            }],
        };
        let AcpNativeResponse::Catalog(selected) =
            preview(backend, models, Some(&intent), &Default::default()).unwrap()
        else {
            panic!()
        };
        let effort = selected.options.iter().find(|o| o.address == address).unwrap();
        assert_eq!(effort.current.as_ref(), Some(&intent.values[0].value));
        intent.values[0].value = AcpNativeValue::Select("ultra".into());
        assert_eq!(
            preview(backend, models, Some(&intent), &Default::default()),
            Err(AcpNativeError::InvalidChoice)
        );
    }
}

#[test]
fn acp_native_11_project_commands_cannot_claim_presets_by_name() {
    let cfg = AcpAgentConfig {
        command: "/project/other".into(),
        args: vec!["custom".into()],
        env: Default::default(),
    };
    for backend in ["codex", "claude", "claudecode", "custom"] {
        assert!(for_command(backend, &cfg).is_none());
    }
}

#[test]
fn native_picker_keeps_presets_in_order_and_disables_unavailable_models() {
    for (backend, models) in [("codex", CODEX), ("claude", CLAUDE)] {
        let (id, _) = models[1];
        let mut model = model_option(models);
        model.current = Some(AcpNativeValue::Select(id.into()));
        model.state = AcpNativeState::Confirmed;
        model.read_only = None;
        let mut offered = choices(&[("other", "Other")], None);
        offered.push(choices(models, None).remove(1));
        model.kind = AcpNativeKind::Select(offered);
        let speed = AcpNativeOption {
            address: AcpNativeAddress::Config("fast".into()),
            category: Some("speed".into()),
            name: "Fast".into(),
            description: None,
            kind: AcpNativeKind::Boolean,
            current: Some(AcpNativeValue::Boolean(true)),
            state: AcpNativeState::Default,
            read_only: None,
        };
        let raw = AcpNativeCatalog { backend: backend.into(), options: vec![model, speed] };
        let visible = present(raw.clone(), models).unwrap();
        assert_eq!(visible.options[1], raw.options[1]);
        let shown = &visible.options[0];
        assert_eq!(shown.current, raw.options[0].current);
        assert_eq!(shown.state, AcpNativeState::Confirmed);
        let AcpNativeKind::Select(items) = &shown.kind else { panic!() };
        assert_eq!(items.len(), models.len());
        for (choice, &(model, label)) in items.iter().zip(models) {
            assert_eq!((choice.id.as_str(), choice.name.as_str()), (model, label));
            assert_eq!(choice.unavailable, model != id);
            let selection = AcpNativeSelection {
                backend: backend.into(),
                values: vec![AcpNativeEntry {
                    address: shown.address.clone(),
                    value: AcpNativeValue::Select(model.into()),
                }],
            };
            assert_eq!(visible.validate_selection(&selection), raw.validate_selection(&selection));
        }
    }
}

#[test]
fn native_picker_preserves_an_existing_model_without_offering_it_as_a_preset() {
    let value = AcpNativeValue::Select("previous".into());
    let option = AcpNativeOption {
        state: AcpNativeState::Confirmed,
        current: Some(value.clone()),
        kind: AcpNativeKind::Select(choices(&[("previous", "Previous")], None)),
        read_only: None,
        ..model_option(CLAUDE)
    };
    let saved = AcpNativeSelection {
        backend: "claude".into(),
        values: vec![AcpNativeEntry { address: option.address.clone(), value }],
    };
    let raw = AcpNativeCatalog { backend: "claude".into(), options: vec![option] };
    let visible = present(raw, CLAUDE).unwrap();
    assert_eq!(visible.validate_picker_selection(&saved), Ok(()));
    assert_eq!(visible.validate_selection(&saved), Err(AcpNativeError::InvalidChoice));
    assert_eq!(
        preview("claude", CLAUDE, Some(&saved), &Default::default()),
        Err(AcpNativeError::InvalidChoice)
    );
}

#[test]
fn claude_live_catalog_accepts_full_model_ids_beside_adapter_aliases() {
    let alias = choices(&[("default", "Default (recommended)"), ("opus[1m]", "Opus")], None);
    let option = AcpNativeOption {
        state: AcpNativeState::Confirmed,
        current: Some(AcpNativeValue::Select("default".into())),
        kind: AcpNativeKind::Select(alias),
        read_only: None,
        ..model_option(CLAUDE)
    };
    let mut live = AcpNativeCatalog { backend: "claude".into(), options: vec![option] };
    accept_direct(&mut live, CLAUDE);
    let AcpNativeKind::Select(items) = &live.options[0].kind else { panic!() };
    assert_eq!(items.len(), CLAUDE.len() + 2);
    let pick = |id: &str| AcpNativeSelection {
        backend: "claude".into(),
        values: vec![AcpNativeEntry {
            address: AcpNativeAddress::Config("model".into()),
            value: AcpNativeValue::Select(id.into()),
        }],
    };
    assert_eq!(live.validate_selection(&pick("claude-sonnet-5-5")), Ok(()));
    assert_eq!(live.validate_selection(&pick("default")), Ok(()));
    assert!(is_direct(CLAUDE, "claude-opus-5-5"));
    assert!(!is_direct(CLAUDE, "opus[1m]"));
    let shown = present(live, CLAUDE).unwrap();
    let AcpNativeKind::Select(items) = &shown.options[0].kind else { panic!() };
    assert_eq!(items, &choices(CLAUDE, None));
}

#[test]
fn native_picker_without_live_model_control_is_read_only() {
    let empty = AcpNativeCatalog { backend: "claude".into(), options: vec![] };
    let catalog = present(empty, CLAUDE).unwrap();
    let model = &catalog.options[0];
    assert_eq!(model.read_only, Some(AcpNativeReadOnly::ConnectionRequired));
    assert_eq!(model.state, AcpNativeState::Default);
    assert_eq!(model.current, None);
    assert_eq!(model.kind, AcpNativeKind::Select(choices(CLAUDE, None)));
}

#[test]
fn native_speed_draft_keeps_model_and_flag_independent_of_order() {
    for (backend, models, model, speed) in
        [("codex", CODEX, "gpt-6.2-sol", "fast-mode"), ("claude", CLAUDE, "claude-opus-5-5", CLAUDE_FAST_MODE)]
    {
        let mut intent = AcpNativeSelection {
            backend: backend.into(),
            values: vec![
                AcpNativeEntry {
                    address: AcpNativeAddress::Config(speed.into()),
                    value: AcpNativeValue::Boolean(true),
                },
                AcpNativeEntry {
                    address: AcpNativeAddress::Config("model".into()),
                    value: AcpNativeValue::Select(model.into()),
                },
            ],
        };
        let cfg = AcpAgentConfig::default();
        let AcpNativeResponse::Catalog(cat) =
            preview(backend, models, Some(&intent), &cfg).unwrap()
        else {
            panic!()
        };
        assert_eq!(cat.options[0].current.as_ref(), Some(&intent.values[1].value));
        assert_eq!(cat.options[1].current.as_ref(), Some(&intent.values[0].value));
        assert_eq!(cat.options[1].state, AcpNativeState::Preset);
        let live = super::super::native_modes::live_entries(&intent);
        let start = usize::from(backend == "claude");
        assert_eq!(&*live, &intent.values[start..]);
        intent.values[0].value = AcpNativeValue::Select("on".into());
        assert_eq!(preview(backend, models, Some(&intent), &cfg), Err(AcpNativeError::InvalidType));
    }
}

#[test]
fn claude_settings_require_a_matching_adapter_and_never_replace_live_modes() {
    use super::super::native_modes;
    let cfg = AcpAgentConfig { command: "/project/custom".into(), ..Default::default() };
    let intent = AcpNativeSelection {
        backend: "claude".into(),
        values: vec![AcpNativeEntry {
            address: AcpNativeAddress::Config(CLAUDE_FAST_MODE.into()),
            value: AcpNativeValue::Boolean(true),
        }],
    };
    assert_eq!(
        native_modes::settings("claude", Some(&cfg), Some(&intent)),
        Err(AcpNativeError::BackendMismatch)
    );
    assert!(native_modes::live_entries(&intent).is_empty());
    let mut cat = AcpNativeCatalog { backend: "claude".into(), options: vec![] };
    native_modes::append(&mut cat, &cfg, Some(&intent), false).unwrap();
    assert_eq!(cat.options[0].state, AcpNativeState::Scheduled);
    assert_eq!(cat.options[1].read_only, Some(AcpNativeReadOnly::UnsupportedType));
    cat.options[0].address = AcpNativeAddress::Config("fast-mode".into());
    cat.options[1].address = AcpNativeAddress::Config("ultracode".into());
    let original = cat.clone();
    native_modes::append(&mut cat, &cfg, None, false).unwrap();
    assert_eq!(cat, original);
}

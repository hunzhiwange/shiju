use crate::agent_binding::AgentBinding;
use config_agent::AgentDefinitionConfig;
use config_agent_profile::{AgentDefault,AgentDefaults};

#[test]
fn legacy_agent_binding_ignores_temperature_without_rewriting_it() {
    let binding = AgentBinding::from_definition("main".into(), &AgentDefinitionConfig::default());
    let mut legacy = serde_json::to_value(binding).unwrap();
    legacy["temperature"] = serde_json::json!(0.2);
    let restored: AgentBinding = serde_json::from_value(legacy).unwrap();
    assert!(serde_json::to_value(restored).unwrap().get("temperature").is_none());
}

#[tokio::test]
async fn agent_session_identity_storage_round_trip_is_scoped_and_secret_free() {
    let home = tempfile::tempdir().unwrap();
    let tenant = vw_api_transport::TenantScope::new("binding-platform", "binding-company").unwrap();
    session_store::ui_store::with_tenant_scope(tenant, async {
        let project = format!("project-{}", uuid::Uuid::new_v4());
        let definition = AgentDefinitionConfig {
            options: std::collections::HashMap::from([(
                "token".into(),
                serde_json::json!("SECRET_SENTINEL"),
            )]),
            system_prompt: Some("original rule".into()),
            defaults: AgentDefaults { skills: AgentDefault::Fixed(vec![]), ..Default::default() },
            ..Default::default()
        };
        let binding = AgentBinding::from_definition("main".into(), &definition);
        crate::binding_store::save_scoped(home.path().to_path_buf(), session_store::ui_store::current_tenant_scope(), &project, "session", &binding).await.unwrap();
        let restored = crate::binding_store::load_scoped(home.path().to_path_buf(), session_store::ui_store::current_tenant_scope(), &project, "session").await.unwrap().unwrap();
        let serialized = serde_json::to_string(&restored).unwrap();
        assert!(!serialized.contains("SECRET_SENTINEL"));
        assert!(!serialized.contains("api_key"));
        assert_eq!(restored.system_prompt.as_deref(), Some("original rule"));
        assert!(matches!(restored.defaults.skills, AgentDefault::Fixed(ids) if ids.is_empty()));
        assert!(crate::binding_store::load_scoped(home.path().to_path_buf(), session_store::ui_store::current_tenant_scope(), "other-project", "session").await.unwrap().is_none());
        session_store::ui_store::with_tenant_scope(
            vw_api_transport::TenantScope::new("other-platform", "binding-company").unwrap(),
            async {
                assert!(crate::binding_store::load_scoped(home.path().to_path_buf(), session_store::ui_store::current_tenant_scope(), &project, "session").await.unwrap().is_none());
            },
        )
        .await;
    })
    .await;
}

#[tokio::test]
async fn agent_config_cleanup_full_access_session_state_preserves_explicit_false() {
    let home = tempfile::tempdir().unwrap();
    let project = format!("full-access-{}", uuid::Uuid::new_v4());
    assert_eq!(crate::binding_store::SessionSettings::load(home.path().to_path_buf(), session_store::ui_store::current_tenant_scope(), &project, "new").await.unwrap().full_access, None);
    assert!(crate::binding_store::resolve_full_access_scoped(home.path().to_path_buf(), session_store::ui_store::current_tenant_scope(), &project, "new", None, true).await.unwrap());
    assert_eq!(crate::binding_store::SessionSettings::load(home.path().to_path_buf(), session_store::ui_store::current_tenant_scope(), &project, "new").await.unwrap().full_access, Some(true));
    assert!(!crate::binding_store::resolve_full_access_scoped(home.path().to_path_buf(), session_store::ui_store::current_tenant_scope(), &project, "new", Some(false), true).await.unwrap());
    assert_eq!(crate::binding_store::SessionSettings::load(home.path().to_path_buf(), session_store::ui_store::current_tenant_scope(), &project, "new").await.unwrap().full_access, Some(false));
    assert!(!crate::binding_store::resolve_full_access_scoped(home.path().to_path_buf(), session_store::ui_store::current_tenant_scope(), &project, "new", None, true).await.unwrap());
    assert!(crate::binding_store::resolve_full_access_scoped(home.path().to_path_buf(), session_store::ui_store::current_tenant_scope(), &project, "other", None, true).await.unwrap());
    assert!(!crate::binding_store::resolve_full_access_scoped(home.path().to_path_buf(), session_store::ui_store::current_tenant_scope(), &project, "off", None, false).await.unwrap());
    assert!(!crate::binding_store::resolve_full_access_scoped(home.path().to_path_buf(), session_store::ui_store::current_tenant_scope(), "other-project", "new", None, false).await.unwrap());
}

#[tokio::test]
async fn employee_binding_ignores_legacy_extensions_and_full_access() {
    use crate::binding_store::{SessionSettings, confirmed_full_access, resolve_full_access_scoped};
    let home = tempfile::tempdir().unwrap();
    let path = home.path().to_path_buf();
    let tenant = session_store::ui_store::current_tenant_scope();
    let definition = AgentDefinitionConfig {
        runtime: config_agent_profile::AgentRuntime::Acp { backend: "employee-acp".into() },
        defaults: AgentDefaults {
            full_access: true,
            skills: AgentDefault::Fixed(vec!["legacy".into()]),
            mcp: AgentDefault::Fixed(vec!["external".into()]),
            ..Default::default()
        },
        allowed_tools: vec!["mcp__external__read".into()],
        allowed_skills: vec!["legacy".into()],
        ..Default::default()
    };
    let binding = AgentBinding::from_definition("acp-employee-acp".into(), &definition);
    SessionSettings { binding: Some(binding), full_access: Some(true) }
        .save(path.clone(), tenant.clone(), "project", "employee").await.unwrap();
    let settings = SessionSettings::load(path.clone(), tenant.clone(), "project", "employee")
        .await.unwrap();
    assert_eq!(settings.full_access, Some(false));
    let binding = settings.binding.unwrap();
    assert!(!binding.defaults.full_access);
    assert!(binding.allowed_tools.is_empty() && binding.allowed_skills.is_empty());
    assert_eq!(binding.defaults.skills, AgentDefault::Fixed(vec![]));
    assert_eq!(binding.defaults.mcp, AgentDefault::Fixed(vec![]));
    assert!(!confirmed_full_access(path.clone(), tenant.clone(), "project", "employee").await.unwrap());
    assert!(!resolve_full_access_scoped(path, tenant, "project", "employee", Some(true), true)
        .await.unwrap());
}

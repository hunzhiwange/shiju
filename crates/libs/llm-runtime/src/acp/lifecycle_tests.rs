use super::*;
use agent_database::GlobalDatabase;
use vw_api_acp_model::acp_model_source::AcpModelSource;

#[test]
fn acp_model_source_session_controls_failed_commit_preserves_recovery_anchor() {
    let root = tempfile::tempdir().unwrap();
    let database = GlobalDatabase::for_home(root.path()).unwrap();
    let store = Store {
        store: GatewaySettingsStore::new(database).unwrap(),
        tenant: TenantScope::default(),
        key: session_identity(&TenantScope::default(), "session", "/workspace"),
    };
    let previous = Selection {
        agent: "codex".into(),
        model: AcpSessionModelSelection {
            source: AcpModelSource::SessionModel,
            provider_id: Some("selected-provider".into()),
            model: Some("nested/model".into()),
        },
        generation: 0,
        record_id: "previous-anchor".into(),
    };
    store.commit(&previous).unwrap();
    let failed =
        Store { store: store.store.clone(), tenant: store.tenant.clone(), key: String::new() };
    let mut replacement = previous.clone();
    replacement.record_id = "uncommitted-anchor".into();
    replacement.model.model = Some("replacement".into());
    assert!(failed.commit(&replacement).is_err());
    let recovered = store.read().unwrap().unwrap();
    assert_eq!(recovered.record_id, "previous-anchor");
    assert_eq!(recovered.model, previous.model);
    let other = Store {
        store: store.store.clone(),
        tenant: TenantScope::new("platform", "other").unwrap(),
        key: store.key.clone(),
    };
    assert!(other.read().unwrap().is_none());
    let raw = store.store.get(&store.tenant, NAMESPACE, &store.key).unwrap().unwrap();
    assert!(!raw.contains("token"));
}

#[test]
fn acp_native_10_edit_and_prompt_are_exclusive_but_forks_are_independent() {
    let tenant = TenantScope::default();
    let guard = try_lock(&tenant,"original","/workspace").unwrap();
    assert!(try_lock(&tenant,"original","/workspace").is_err());
    assert!(try_lock(&tenant,"fork","/workspace").is_ok());
    assert!(try_lock(&tenant,"original","/elsewhere").is_ok());
    drop(guard);
    assert!(try_lock(&tenant,"original","/workspace").is_ok());
}

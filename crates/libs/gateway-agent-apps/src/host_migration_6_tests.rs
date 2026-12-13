use vw_api_app_provider_profiles::agy::*;
use vw_api_transport::id::TenantScope;

use axum::{Extension, Router, middleware};
use serde_json::json;
use sha2::{Digest, Sha256};
use std::os::unix::fs::PermissionsExt;
use {gateway_endpoint::{GatewayEndpoint}, {vw_gateway_client::GatewayClient}};
const TOKEN: &str = "fixture-agy-authorized-token-32-characters";
#[tokio::test]
async fn cc04_agy_sdk_api_protects_profile_updates_and_denies_before_writes() {
    let root = tempfile::tempdir().unwrap();
    let home = root.path();
    std::fs::set_permissions(home, std::fs::Permissions::from_mode(0o700)).unwrap();
    let private = home.join("private");
    std::fs::create_dir(&private).unwrap();
    std::fs::set_permissions(&private, std::fs::Permissions::from_mode(0o700)).unwrap();
    let bin = home.join("bin");
    std::fs::create_dir(&bin).unwrap();
    std::fs::create_dir_all(home.join(".gemini/config")).unwrap();
    std::fs::create_dir_all(home.join(".gemini/antigravity-cli")).unwrap();
    std::fs::write(home.join(".gemini/antigravity-cli/settings.json"), b"native-settings").unwrap();
    std::fs::write(home.join("login"), b"native-login").unwrap();
    let policy = home.join("policy.json");
    let mut pv = json!({"principals":[{"id":"principal","token_sha256":hex::encode(Sha256::digest(TOKEN)),"grants":[{"platform_id":"p","company_id":"a","host_id":"host","provider_config_read":true,"provider_config_write":true}]}],"hosts":[{"id":"host","online":true,"binding":"local","home":home,"credential_root":private,"search_paths":[bin],"applications":home.join("Applications")}]});
    std::fs::write(&policy, pv.to_string()).unwrap();
    std::fs::set_permissions(&policy, std::fs::Permissions::from_mode(0o600)).unwrap();
    let db = agent_database::GlobalDatabase::for_home(home).unwrap();
    let router = Router::new()
        .merge(gateway_app_providers::agy::router_with_policy(Some(
            policy.clone(),
        )))
        .layer(Extension(db.clone()))
        .layer(middleware::from_fn(gateway_types::tenant_scope::tenant_scope_middleware));
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    let server = tokio::spawn(async move {
        axum::serve(listener, Router::new().nest("/v1", router)).await.unwrap()
    });
    let tenant = TenantScope::new("p", "a").unwrap();
    let client = GatewayClient::new(
        GatewayEndpoint::new("127.0.0.1", port).with_tenant_scope(tenant.clone()),
    )
    .unwrap();
    let providers = gateway_app_provider::GatewayAppProviderClient::new(client.transport().clone());
    let request = AgyWrite {
        target_host_id: "host".into(),
        profile: AgyProfile {
            name: "Relay".into(),
            model: Some("Display Name".into()),
            api_key: Some("fake-key".into()),
            base_url: Some("https://example.com".into()),
        },
    };
    assert!(providers.agy_provider_save("one", &request, "wrong-token").await.is_err());
    assert!(!private.join("agy-profiles").exists());
    let saved = providers.agy_provider_save("one", &request, TOKEN).await.unwrap();
    assert!(saved.catalog_saved);
    assert!(!private.join("agy-profiles").exists());
    assert!(
        providers
            .agy_provider_switch("one", &AgyTarget { target_host_id: "host".into() }, TOKEN)
            .await
            .is_err()
    );
    assert!(!private.join("agy-profiles").exists());

    use vw_api_app_provider_base::basic::ProviderBasic;
    use vw_api_app_provider_base::create::ProviderSecretWrite;
    let target = AgyTarget { target_host_id: "host".into() };
    let public = providers.agy_form_read("one", &target, TOKEN).await.unwrap();
    let public_json = serde_json::to_string(&public).unwrap();
    assert!(!public_json.contains("fake-key"));
    let mut edit = AgyFormWrite {
        target_host_id: "host".into(),
        fields: ProviderBasic {
            name: "中文档案".into(),
            category: Some("工作".into()),
            notes: Some("保留会话".into()),
            website_url: None,
        },
        model: Some("新的中文模型".into()),
        base_url: public.base_url.clone(),
        api_key: ProviderSecretWrite::Keep,
        revision: Some(public.revision.clone()),
    };
    let before = app_provider_services::AppProviderStore::new(db.clone())
        .unwrap()
        .agy_record(&tenant, "one")
        .unwrap();
    edit.api_key = ProviderSecretWrite::Clear;
    assert!(providers.agy_form_update("one", &edit, TOKEN).await.is_err());
    assert_eq!(
        app_provider_services::AppProviderStore::new(db.clone())
            .unwrap()
            .agy_record(&tenant, "one")
            .unwrap(),
        before
    );
    edit.api_key = ProviderSecretWrite::Keep;
    edit.base_url = Some("https://other.example.test".into());
    assert!(providers.agy_form_update("one", &edit, TOKEN).await.is_err());
    edit.base_url = public.base_url.clone();
    assert!(providers.agy_form_update("one", &edit, TOKEN).await.unwrap().catalog_saved);
    assert!(
        providers.agy_form_update("one", &edit, TOKEN).await.is_err(),
        "stale revision must not overwrite"
    );
    let public = providers.agy_form_read("one", &target, TOKEN).await.unwrap();
    assert_eq!(public.model.as_deref(), Some("新的中文模型"));
    assert!(public.has_saved_key);
    assert_eq!(public.fields.notes.as_deref(), Some("保留会话"));
    assert!(providers.agy_form_delete("one", &target, TOKEN).await.unwrap().deleted);
    assert!(providers.agy_form_read("one", &target, TOKEN).await.is_err());
    assert_eq!(std::fs::read(home.join("login")).unwrap(), b"native-login");
    edit.revision = None;
    edit.base_url = None;
    edit.api_key = ProviderSecretWrite::Clear;
    assert!(providers.agy_form_create("native", &edit, TOKEN).await.unwrap().catalog_saved);
    let native = providers.agy_form_read("native", &target, TOKEN).await.unwrap();
    assert!(!native.has_saved_key);
    assert!(providers.agy_form_delete("native", &target, "wrong-token").await.is_err());
    assert!(providers.agy_form_delete("native", &target, TOKEN).await.unwrap().deleted);
    assert!(providers.agy_form_create("read-only", &edit, TOKEN).await.unwrap().catalog_saved);
    pv["principals"][0]["grants"][0]["provider_config_write"] = json!(false);
    std::fs::write(&policy, pv.to_string()).unwrap();
    assert!(providers.agy_form_read("read-only", &target, TOKEN).await.is_ok());
    assert!(providers.agy_form_delete("read-only", &target, TOKEN).await.is_err());
    assert!(providers.agy_provider_save("two", &request, TOKEN).await.is_err());
    assert!(providers.agy_form_create("two", &edit, TOKEN).await.is_err());
    assert!(providers.agy_form_delete("two", &target, TOKEN).await.is_err());
    assert!(
        app_provider_services::AppProviderStore::new(db)
            .unwrap()
            .agy_record(&tenant, "two")
            .unwrap()
            .is_none()
    );
    server.abort();
}

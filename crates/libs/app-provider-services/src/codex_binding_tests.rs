use super::*;
use agent_app_services::auth_accounts::{AuthAccountMetadata, AuthAccountScope, AuthAccountStore};
use base64::{Engine as _, engine::general_purpose::URL_SAFE_NO_PAD};
use serde_json::json;
use std::{fs, os::unix::fs::PermissionsExt};
use vw_agent_apps::auth::credential_file::{AccountCredential, CredentialFileStore};
use {
    vw_api_transport::TimestampMs,
    vw_api_app_auth::AuthErrorCode,
    vw_api_app_auth::AuthService,
};

#[test]
fn provider_codex_managed_binding_rejects_foreign_scope_and_custom_endpoint() {
    let home = tempfile::tempdir().unwrap();
    let root = home.path().join("private");
    fs::create_dir(&root).unwrap();
    fs::set_permissions(&root, fs::Permissions::from_mode(0o700)).unwrap();
    let db = GlobalDatabase::for_home(home.path()).unwrap();
    let store = AppProviderStore::new(db.clone()).unwrap();
    let accounts = AuthAccountStore::new(db, &root).unwrap();
    let tenant = TenantScope::new("p", "c").unwrap();
    let scope = AuthAccountScope {
        tenant: &tenant,
        principal: "owner",
        host: "host",
        service: AuthService::CodexOauth,
    };
    let id = "managed";
    let owner = CredentialFileStore::new(&root).unwrap().for_owner(scope.principal).unwrap();
    let credential = AccountCredential::CodexAuth(json!({
        "auth_mode":"chatgpt",
        "tokens":{"access_token":"fixture-access", "refresh_token":"fixture-refresh", "account_id":"workspace",
                  "id_token":format!("{}.{}.signature", URL_SAFE_NO_PAD.encode(br#"{"alg":"none"}"#), URL_SAFE_NO_PAD.encode(br#"{"sub":"subject","chatgpt_account_id":"workspace"}"#))}
    }));
    owner.lease(&tenant, scope.host, AppId::Codex, id, true).unwrap().save(&credential).unwrap();
    let metadata = AuthAccountMetadata::new(r#"["workspace","subject"]"#, TimestampMs(1)).unwrap();
    accounts.insert_metadata(&scope, id, &metadata).unwrap();

    let native = home.path().join(".codex");
    fs::create_dir(&native).unwrap();
    fs::write(native.join("config.toml"), "model_provider='openai'\nmodel='fixture-model'\n")
        .unwrap();
    fs::write(native.join("auth.json"), "{}").unwrap();
    let profile = vw_agent_apps::providers::codex_catalog::import(
        Some(&fs::read(native.join("config.toml")).unwrap()),
        Some(b"{}"),
    )
    .unwrap();
    store.codex_save(&tenant, "official", &profile, None, None).unwrap();

    let seed_binding = |provider: &str| {
        let key = AppProviderStore::key(AppId::Codex, provider).unwrap();
        let settings = GatewaySettingsStore::new(store.database().clone()).unwrap();
        let raw = settings.get(&tenant, NAMESPACE, &key).unwrap().unwrap();
        let mut row: serde_json::Value = serde_json::from_str(&raw).unwrap();
        row["managedCodexLogin"] = json!({
            "host": scope.host, "principal": scope.principal, "account_id": id
        });
        settings.upsert(&tenant, NAMESPACE, &key, &row.to_string()).unwrap();
    };
    seed_binding("official");
    assert_eq!(store.codex_account_binding(scope, "official"), Ok(Some(id.into())));
    assert_eq!(
        store.codex_account_binding(AuthAccountScope { principal: "foreign", ..scope }, "official"),
        Err(AuthErrorCode::Forbidden)
    );
    assert!(accounts.read_metadata(&scope, id).is_ok());
    assert_eq!(fs::read(native.join("auth.json")).unwrap(), b"{}");
    let mut custom = profile;
    custom.config = "openai_base_url='https://untrusted.invalid'".into();
    store.codex_save(&tenant, "custom", &custom, None, None).unwrap();
    seed_binding("custom");
    assert_eq!(store.codex_account_binding(scope, "custom"), Err(AuthErrorCode::Unsupported));
}

use app_settings_store::settings_store::GatewaySettingsStore;
use agent_database::GlobalDatabase;
use axum::{Extension, Router, middleware, routing::post};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{os::unix::fs::PermissionsExt, path::PathBuf};
use vw_api_app_identity::AppId;
use vw_api_app_provider_base::claude::*;
use vw_api_transport::id::TenantScope;
use {gateway_endpoint::{GatewayEndpoint}, {vw_gateway_client::GatewayClient}};
const TOKEN: &str = "fixture-claude-token-with-at-least-32-chars";
struct Fixture {
    root: tempfile::TempDir,
    db: GlobalDatabase,
    client: GatewayClient,
    server: tokio::task::JoinHandle<()>,
    policy: PathBuf,
}
impl Drop for Fixture {
    fn drop(&mut self) {
        self.server.abort();
    }
}
impl Fixture {
    async fn new() -> Self {
        Self::new_with_keychain(None).await
    }
    async fn new_with_keychain(
        keychain: Option<std::sync::Arc<dyn vw_agent_apps::auth::claude_keychain::ClaudeKeychain>>,
    ) -> Self {
        let root = tempfile::tempdir().unwrap();
        std::fs::set_permissions(root.path(), std::fs::Permissions::from_mode(0o700)).unwrap();
        let private = root.path().join("private");
        std::fs::create_dir(&private).unwrap();
        std::fs::set_permissions(&private, std::fs::Permissions::from_mode(0o700)).unwrap();
        std::fs::create_dir(root.path().join(".claude")).unwrap();
        std::fs::write(root.path().join(".claude/settings.json"),br#"{ "hooks": {"x":true}, "env":{"USER_FLAG":"yes","AWS_SECRET_ACCESS_KEY":"old-secret","ANTHROPIC_AUTH_TOKEN":"old-key"}}"#).unwrap();
        let db = GlobalDatabase::for_home(root.path()).unwrap();
        let policy = root.path().join("access.json");
        std::fs::write(&policy,json!({"principals":[{"id":"claude","token_sha256":hex::encode(Sha256::digest(TOKEN)),"grants":[{"platform_id":"p","company_id":"a","host_id":"host","provider_config_read":true,"provider_config_write":true}]}],"hosts":[{"id":"host","online":true,"binding":"local","home":root.path(),"credential_root":private,"search_paths":[],"applications":root.path().join("Applications")}]}).to_string()).unwrap();
        std::fs::set_permissions(&policy, std::fs::Permissions::from_mode(0o600)).unwrap();
        let mut context = super::claude::Policy::new(Some(policy.clone()));
        if let Some(keychain) = keychain {
            context.1 = keychain;
        }
        let router = Router::new()
            .merge(super::claude::router_with_context(context.clone()))
            .merge(crate::path_routes::router_with_policy(Some(policy.clone())))
            .route(
                "/app-providers/{app}/{id}",
                post(super::create::create).put(super::save).patch(super::update::update),
            )
            .layer(Extension(context))
            .layer(Extension(db.clone()))
            .layer(middleware::from_fn(gateway_types::tenant_scope::tenant_scope_middleware));
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        let server = tokio::spawn(async move {
            axum::serve(listener, Router::new().nest("/v1", router)).await.unwrap()
        });
        let client = GatewayClient::new(
            GatewayEndpoint::new("127.0.0.1", port)
                .with_tenant_scope(TenantScope::new("p", "a").unwrap()),
        )
        .unwrap();
        Self { root, db, client, server, policy }
    }
    fn file(&self) -> PathBuf {
        self.root.path().join(".claude/settings.json")
    }
    fn live(&self) -> Value {
        serde_json::from_slice(&std::fs::read(self.file()).unwrap()).unwrap()
    }
    fn request(&self, config: ClaudeConfig, activation: ClaudeActivation) -> ClaudeWrite {
        ClaudeWrite {
            target_host_id: "host".into(),
            claude: ClaudeProfile { name: "Fixture".into(), config, model: None },
            activation,
        }
    }
    fn target(&self) -> ClaudeTarget {
        ClaudeTarget { target_host_id: "host".into() }
    }
    fn state(&self) -> Value {
        serde_json::from_slice(
            &std::fs::read(self.root.path().join("private/provider-live/aG9zdA/claude.state.json"))
                .unwrap(),
        )
        .unwrap()
    }
    fn record(&self, id: &str) -> Option<String> {
        GatewaySettingsStore::new(self.db.clone())
            .unwrap()
            .get(
                &TenantScope::new("p", "a").unwrap(),
                "app_providers.records",
                &format!("\"claude\":{id}"),
            )
            .unwrap()
    }
}

#[tokio::test]
async fn claude_switch_without_login_policy_applies_settings_and_preserves_login_journal() {
    use axum::{
        body::{Body, to_bytes},
        http::{Request, StatusCode},
    };
    use tower::ServiceExt;

    const CHILD: &str = "SHIJU_CLAUDE_SWITCH_TEST_CHILD";
    let Some(home) = std::env::var_os(CHILD) else {
        let root = tempfile::tempdir().unwrap();
        let home = root.path().canonicalize().unwrap();
        let status = std::process::Command::new(std::env::current_exe().unwrap())
            .args(["--exact", std::thread::current().name().unwrap(), "--nocapture"])
            .env(CHILD, &home)
            .env("VIBEWINDOW_TEST_ROOT", &home)
            .env_remove("SHIJU_AGENT_APPS_ACCESS_FILE")
            .status()
            .unwrap();
        assert!(status.success());
        return;
    };
    let home = PathBuf::from(home);
    assert_eq!(agent_paths::paths().home, home);
    let directory = home.join(".claude");
    std::fs::create_dir(&directory).unwrap();
    let file = directory.join("settings.json");
    std::fs::write(&file, br#"{"env":{"USER_FLAG":"yes"}}"#).unwrap();

    let tenant = TenantScope::new("p", "a").unwrap();
    let db = GlobalDatabase::for_home(&home).unwrap();
    let store = app_provider_services::AppProviderStore::new(db.clone()).unwrap();
    store.ensure_official_preset(&tenant, AppId::Claude).unwrap();
    let profile = ClaudeProfile {
        name: "Fixture".into(),
        config: ClaudeConfig::ThirdParty {
            base_url: "https://fixture.example".into(),
            api_key: "fake-claude-key".into(),
            api_key_header: false,
        },
        model: None,
    };
    store.claude_save(&tenant, "custom", &profile, None, true).unwrap();
    let app = super::claude::router_with_policy(None).layer(Extension(tenant)).layer(Extension(db));
    let switch = |id: &str| {
        let request = Request::post(format!("/app-providers/claude/{id}/switch"))
            .header("content-type", "application/json")
            .body(Body::from(r#"{"targetHostId":"desktop-local"}"#))
            .unwrap();
        let app = app.clone();
        async move {
            let response = app.oneshot(request).await.unwrap();
            assert_eq!(response.status(), StatusCode::OK);
            let body = to_bytes(response.into_body(), 1024).await.unwrap();
            serde_json::from_slice::<ClaudeResult>(&body).unwrap().live
        }
    };
    assert_eq!(switch("custom").await, ClaudeLiveResult::Applied);
    let applied = std::fs::read(&file).unwrap();
    let live: Value = serde_json::from_slice(&applied).unwrap();
    assert_eq!(live["env"]["ANTHROPIC_BASE_URL"], "https://fixture.example");
    assert_eq!(live["env"]["ANTHROPIC_AUTH_TOKEN"], "fake-claude-key");
    assert_eq!(live["env"]["USER_FLAG"], "yes");

    let journal = directory.join(".shiju-login.json");
    let journal_bytes = b"unfinished login fixture";
    std::fs::write(&journal, journal_bytes).unwrap();
    std::fs::set_permissions(&journal, std::fs::Permissions::from_mode(0o600)).unwrap();
    assert_eq!(switch("claude-official").await, ClaudeLiveResult::RecoveryRequired);
    assert_eq!(std::fs::read(&journal).unwrap(), journal_bytes);
    assert_eq!(std::fs::read(&file).unwrap(), applied);

    std::fs::remove_file(journal).unwrap();
    assert_eq!(switch("claude-official").await, ClaudeLiveResult::Applied);
    let live: Value = serde_json::from_slice(&std::fs::read(file).unwrap()).unwrap();
    assert_eq!(live["env"], json!({"USER_FLAG":"yes"}));
}

#[tokio::test]
async fn cc04_ui_paths_saved_directory_is_used_by_native_activation_and_import() {
use vw_api_app_provider_environment::paths::*;
    use gateway_http::AgentAppsReadError;

    let f = Fixture::new().await;
    let original = std::fs::read(f.file()).unwrap();
    let directory = f.root.path().join("供应商配置");
    std::fs::create_dir(&directory).unwrap();
    let host = ProviderDirectoryQuery { target_host_id: "host".into() };
    let update = ProviderDirectoryUpdate {
        target_host_id: host.target_host_id.clone(),
        action: DirectoryOverride::Set { directory: "~/供应商配置".into() },
    };
    let mut denied = update.clone();
    denied.target_host_id = "other-host".into();
    assert!(matches!(
        gateway_app_provider::GatewayAppProviderClient::new(f.client.transport().clone()).app_provider_directory_save(AppId::Claude, &denied, TOKEN).await,
        Err(AgentAppsReadError::Http { status: 403, .. })
    ));
    assert!(!f.root.path().join("private/provider-live").exists());
    let stored = gateway_app_provider::GatewayAppProviderClient::new(f.client.transport().clone()).app_provider_directory_save(AppId::Claude, &update, TOKEN).await.unwrap();
    assert_eq!(stored.paths.directory, directory.to_str().unwrap());
    assert_eq!(stored.paths.files[0].state, ConfigPathState::Absent);

    let new_client = GatewayClient::new(f.client.endpoint().clone()).unwrap();
    let stored = gateway_app_provider::GatewayAppProviderClient::new(new_client.transport().clone()).app_provider_directory(AppId::Claude, &host, TOKEN).await.unwrap();
    assert_eq!(stored.directory_override.as_deref(), directory.to_str());
    let first = f.request(
        ClaudeConfig::ThirdParty {
            base_url: "https://fixture.example".into(),
            api_key: "fake-override-key".into(),
            api_key_header: false,
        },
        ClaudeActivation::First,
    );
    assert_eq!(
        gateway_app_provider::GatewayAppProviderClient::new(new_client.transport().clone()).claude_provider_create("override", &first, TOKEN).await.unwrap().live,
        ClaudeLiveResult::Applied
    );
    let live: Value =
        serde_json::from_slice(&std::fs::read(directory.join("settings.json")).unwrap()).unwrap();
    assert_eq!(live["env"]["ANTHROPIC_AUTH_TOKEN"], "fake-override-key");
    gateway_app_provider::GatewayAppProviderClient::new(new_client.transport().clone())
        .claude_provider_import(
            "imported",
            &ClaudeImport { target_host_id: "host".into(), name: "Imported".into() },
            TOKEN,
        )
        .await
        .unwrap();
    assert_eq!(
        serde_json::from_str::<Value>(&f.record("imported").unwrap()).unwrap()["settingsConfig"]["env"]
            ["ANTHROPIC_AUTH_TOKEN"],
        "fake-override-key"
    );
    let reset = ProviderDirectoryUpdate {
        target_host_id: host.target_host_id.clone(),
        action: DirectoryOverride::Reset {},
    };
    assert!(matches!(
        gateway_app_provider::GatewayAppProviderClient::new(new_client.transport().clone()).app_provider_directory_save(AppId::Claude, &reset, TOKEN).await,
        Err(AgentAppsReadError::Http { status: 409, .. })
    ));
    assert_eq!(std::fs::read(f.file()).unwrap(), original);
}
#[tokio::test]
async fn cc04_claude_sdk_api_switches_supported_variants_and_cleans_credentials() {
    let f = Fixture::new().await;
    let variants = [
        (
            "third",
            ClaudeConfig::ThirdParty {
                base_url: "https://fixture.example".into(),
                api_key: "fake-third-key".into(),
                api_key_header: false,
            },
        ),
        (
            "vertex",
            ClaudeConfig::Vertex {
                project: "fixture-project".into(),
                region: "us-east5".into(),
                credentials_file: Some("/fake/never-opened.json".into()),
            },
        ),
        ("official", ClaudeConfig::Official { account: None }),
    ];
    for (index, (id, config)) in variants.into_iter().enumerate() {
        let activation =
            if index == 0 { ClaudeActivation::First } else { ClaudeActivation::CatalogOnly };
        let result = gateway_app_provider::GatewayAppProviderClient::new(f.client.transport().clone())
            .claude_provider_create(id, &f.request(config.clone(), activation), TOKEN)
            .await
            .unwrap();
        assert!(result.catalog_saved);
        if index > 0 {
            assert_eq!(result.live, ClaudeLiveResult::NotAttempted);
            assert_eq!(
                gateway_app_provider::GatewayAppProviderClient::new(f.client.transport().clone()).claude_provider_switch(id, &f.target(), TOKEN).await.unwrap().live,
                ClaudeLiveResult::Applied
            );
        } else {
            assert_eq!(result.live, ClaudeLiveResult::Applied);
        }
        let expected = vw_agent_apps::providers::claude::settings(&ClaudeProfile {
            name: "Fixture".into(),
            config,
            model: None,
        })
        .unwrap();
        assert_eq!(
            f.live()["env"]
                .as_object()
                .unwrap()
                .iter()
                .filter(|(k, _)| k.as_str() != "USER_FLAG")
                .map(|(k, v)| (k.clone(), v.clone()))
                .collect::<serde_json::Map<_, _>>(),
            expected["env"].as_object().unwrap().clone()
        );
        assert_eq!(f.state()["pointer"]["id"], id);
        assert_eq!(f.live()["hooks"], json!({"x":true}));
        assert_eq!(std::fs::metadata(f.file()).unwrap().permissions().mode() & 0o777, 0o600);
    }
    assert!(
        app_provider_services::AppProviderStore::new(f.db.clone())
            .unwrap()
            .list(&TenantScope::new("p", "a").unwrap(), AppId::Claude)
            .unwrap()
            .len()
            == 3
    );
}
#[tokio::test]
async fn cc04_claude_current_edit_reapply_import_and_inactive_edit_share_adapter() {
    let f = Fixture::new().await;
    let official = f.request(ClaudeConfig::Official { account: None }, ClaudeActivation::First);
    assert_eq!(
        gateway_app_provider::GatewayAppProviderClient::new(f.client.transport().clone()).claude_provider_create("saved", &official, TOKEN).await.unwrap().live,
        ClaudeLiveResult::Applied
    );
    let third = f.request(
        ClaudeConfig::ThirdParty {
            base_url: "https://new.example".into(),
            api_key: "fake-new".into(),
            api_key_header: true,
        },
        ClaudeActivation::IfCurrent,
    );
    assert_eq!(
        gateway_app_provider::GatewayAppProviderClient::new(f.client.transport().clone()).claude_provider_update("saved", &third, TOKEN).await.unwrap().live,
        ClaudeLiveResult::Applied
    );
    assert_eq!(f.live()["env"]["ANTHROPIC_API_KEY"], "fake-new");
    let bytes = std::fs::read(f.file()).unwrap();
    assert_eq!(
        gateway_app_provider::GatewayAppProviderClient::new(f.client.transport().clone()).claude_provider_save("inactive", &third, TOKEN).await.unwrap().live,
        ClaudeLiveResult::NotAttempted
    );
    assert_eq!(std::fs::read(f.file()).unwrap(), bytes);
    let imported = gateway_app_provider::GatewayAppProviderClient::new(f.client.transport().clone())
        .claude_provider_import(
            "imported",
            &ClaudeImport { target_host_id: "host".into(), name: "Imported".into() },
            TOKEN,
        )
        .await
        .unwrap();
    assert_eq!(imported.live, ClaudeLiveResult::NotAttempted);
    assert_eq!(std::fs::read(f.file()).unwrap(), bytes);
    assert!(f.record("imported").is_some());
    std::fs::write(f.file(), br#"{"outside":true,"env":{"AWS_SECRET_ACCESS_KEY":"stray"}}"#)
        .unwrap();
    assert_eq!(
        gateway_app_provider::GatewayAppProviderClient::new(f.client.transport().clone()).claude_provider_reapply("saved", &f.target(), TOKEN).await.unwrap().live,
        ClaudeLiveResult::Applied
    );
    assert_eq!(
        f.live()["env"],
        json!({"ANTHROPIC_BASE_URL":"https://new.example","ANTHROPIC_API_KEY":"fake-new"})
    );
    assert_eq!(f.live()["outside"], true);
}
#[tokio::test]
async fn cc04_claude_denied_and_invalid_requests_leave_database_and_files_untouched() {
    let f = Fixture::new().await;
    let before = std::fs::read(f.file()).unwrap();
    let request = f.request(ClaudeConfig::Official { account: None }, ClaudeActivation::First);
    assert!(gateway_app_provider::GatewayAppProviderClient::new(f.client.transport().clone()).claude_provider_create("denied", &request, "wrong-token").await.is_err());
    assert!(f.record("denied").is_none());
    let mut invalid = request.clone();
    invalid.claude.name.clear();
    assert!(gateway_app_provider::GatewayAppProviderClient::new(f.client.transport().clone()).claude_provider_create("invalid", &invalid, TOKEN).await.is_err());
    assert!(f.record("invalid").is_none());
    let mut wrong_host = request.clone();
    wrong_host.target_host_id = "other-host".into();
    assert!(gateway_app_provider::GatewayAppProviderClient::new(f.client.transport().clone()).claude_provider_create("wrong-host", &wrong_host, TOKEN).await.is_err());
    assert!(f.record("wrong-host").is_none());
    let mut policy: Value = serde_json::from_slice(&std::fs::read(&f.policy).unwrap()).unwrap();
    policy["principals"][0]["grants"][0]["provider_config_write"] = json!(false);
    std::fs::write(&f.policy, policy.to_string()).unwrap();
    assert!(gateway_app_provider::GatewayAppProviderClient::new(f.client.transport().clone()).claude_provider_create("denied", &request, TOKEN).await.is_err());
    assert!(f.record("denied").is_none());
    assert_eq!(std::fs::read(f.file()).unwrap(), before);
    assert!(!f.root.path().join("private/provider-live").exists());
}
#[tokio::test]
async fn cc04_claude_sync_projects_existing_universal_owner_and_applies_current_child() {
use vw_api_app_provider_base::create::ProviderSecretWrite;
    use vw_api_app_provider_edit::universal::*;
    let f = Fixture::new().await;
    let store = app_provider_services::AppProviderStore::new(f.db.clone()).unwrap();
    let tenant = TenantScope::new("p", "a").unwrap();
    let mut write = UniversalProviderWrite {
        config: UniversalConfig {
            name: "Parent".into(),
            provider_type: "custom".into(),
            apps: UniversalApps { claude: true, ..Default::default() },
            base_url: "https://parent.example".into(),
            models: Default::default(),
            website_url: None,
            notes: None,
            icon: None,
            icon_color: None,
            sort_index: None,
        },
        api_key: ProviderSecretWrite::Replace { value: "fake-parent-key".into() },
    };
    store.universal_save(&tenant, "parent", &write).unwrap();
    let mut request =
        ClaudeSync { target_host_id: "host".into(), activation: ClaudeActivation::CatalogOnly };
    let before = std::fs::read(f.file()).unwrap();
    assert_eq!(
        gateway_app_provider::GatewayAppProviderClient::new(f.client.transport().clone()).claude_provider_sync("parent", &request, TOKEN).await.unwrap().live,
        ClaudeLiveResult::NotAttempted
    );
    assert_eq!(std::fs::read(f.file()).unwrap(), before);
    assert_eq!(
        gateway_app_provider::GatewayAppProviderClient::new(f.client.transport().clone())
            .claude_provider_switch("universal-claude-parent", &f.target(), TOKEN)
            .await
            .unwrap()
            .live,
        ClaudeLiveResult::Applied
    );
    let edit = f.request(
        ClaudeConfig::Vertex {
            project: "fixture-project".into(),
            region: "us-east5".into(),
            credentials_file: None,
        },
        ClaudeActivation::IfCurrent,
    );
    assert_eq!(
        gateway_app_provider::GatewayAppProviderClient::new(f.client.transport().clone())
            .claude_provider_update("universal-claude-parent", &edit, TOKEN)
            .await
            .unwrap()
            .live,
        ClaudeLiveResult::Applied
    );
    write.api_key = ProviderSecretWrite::Replace { value: "fake-updated-key".into() };
    store.universal_save(&tenant, "parent", &write).unwrap();
    request.activation = ClaudeActivation::IfCurrent;
    let result = gateway_app_provider::GatewayAppProviderClient::new(f.client.transport().clone()).claude_provider_sync("parent", &request, TOKEN).await.unwrap();
    assert!(result.catalog_saved);
    assert_eq!(result.live, ClaudeLiveResult::Applied);
    assert_eq!(f.live()["env"]["ANTHROPIC_AUTH_TOKEN"], "fake-updated-key");
    assert!(f.live()["env"].get("ANTHROPIC_VERTEX_PROJECT_ID").is_none());
    assert!(f.live()["env"].get("CLAUDE_CODE_USE_VERTEX").is_none());
    assert_eq!(f.state()["pointer"]["id"], "universal-claude-parent");
    assert!(f.record("universal-codex-parent").is_none());
}
#[tokio::test]
async fn cc04_claude_live_failure_reports_saved_catalog_and_reapply_repairs_it() {
    let f = Fixture::new().await;
    let request = f.request(ClaudeConfig::Official { account: None }, ClaudeActivation::First);
    assert_eq!(
        gateway_app_provider::GatewayAppProviderClient::new(f.client.transport().clone()).claude_provider_create("saved", &request, TOKEN).await.unwrap().live,
        ClaudeLiveResult::Applied
    );
    std::fs::write(f.file(), b"invalid configuration").unwrap();
    let request = f.request(
        ClaudeConfig::ThirdParty {
            base_url: "https://retry.example".into(),
            api_key: "fake-retry".into(),
            api_key_header: false,
        },
        ClaudeActivation::IfCurrent,
    );
    let result = gateway_app_provider::GatewayAppProviderClient::new(f.client.transport().clone()).claude_provider_update("saved", &request, TOKEN).await.unwrap();
    assert!(result.catalog_saved);
    assert_eq!(result.live, ClaudeLiveResult::Failed);
    assert_eq!(std::fs::read(f.file()).unwrap(), b"invalid configuration");
    assert_eq!(f.state()["pointer"]["id"], "saved");
    std::fs::write(f.file(), b"{}").unwrap();
    assert_eq!(
        gateway_app_provider::GatewayAppProviderClient::new(f.client.transport().clone()).claude_provider_reapply("saved", &f.target(), TOKEN).await.unwrap().live,
        ClaudeLiveResult::Applied
    );
    assert_eq!(f.live()["env"]["ANTHROPIC_AUTH_TOKEN"], "fake-retry");
}
#[tokio::test]
async fn cc04_claude_legacy_path_first_activation_and_symlink_rejection() {
    let f = Fixture::new().await;
    std::fs::rename(f.file(), f.root.path().join(".claude/claude.json")).unwrap();
    let request = f.request(ClaudeConfig::Official { account: None }, ClaudeActivation::First);
    assert_eq!(
        gateway_app_provider::GatewayAppProviderClient::new(f.client.transport().clone()).claude_provider_create("legacy", &request, TOKEN).await.unwrap().live,
        ClaudeLiveResult::Applied
    );
    assert!(!f.file().exists());
    assert!(f.root.path().join(".claude/claude.json").exists());
    let original = f.root.path().join(".claude/claude.json");
    let before = std::fs::read(&original).unwrap();
    std::os::unix::fs::symlink(&original, f.file()).unwrap();
    assert!(gateway_app_provider::GatewayAppProviderClient::new(f.client.transport().clone()).claude_provider_switch("legacy", &f.target(), TOKEN).await.is_err());
    assert_eq!(std::fs::read(original).unwrap(), before);
}
#[tokio::test]
async fn cc04_claude_first_activation_creates_missing_config_and_catalog_defaults_do_not() {
    let f = Fixture::new().await;
    std::fs::remove_dir_all(f.root.path().join(".claude")).unwrap();
    assert!(gateway_app_provider::GatewayAppProviderClient::new(f.client.transport().clone()).claude_provider_switch("missing", &f.target(), TOKEN).await.is_err());
    assert!(!f.root.path().join(".claude").exists());
    assert!(!f.root.path().join("private/provider-live").exists());
    let mut request = f.request(
        ClaudeConfig::ThirdParty {
            base_url: "https://fixture.example".into(),
            api_key: "fake-provider-key".into(),
            api_key_header: false,
        },
        ClaudeActivation::CatalogOnly,
    );
    assert_eq!(
        gateway_app_provider::GatewayAppProviderClient::new(f.client.transport().clone()).claude_provider_create("saved", &request, TOKEN).await.unwrap().live,
        ClaudeLiveResult::NotAttempted
    );
    assert!(!f.file().exists());
    assert!(!f.root.path().join("private/provider-live").exists());
    request.activation = ClaudeActivation::First;
    assert_eq!(
        gateway_app_provider::GatewayAppProviderClient::new(f.client.transport().clone()).claude_provider_save("saved", &request, TOKEN).await.unwrap().live,
        ClaudeLiveResult::Applied
    );
    assert_eq!(f.live()["env"]["ANTHROPIC_AUTH_TOKEN"], "fake-provider-key");
}
#[tokio::test]
async fn cc04_claude_committed_exclusives_survive_catalog_edits_until_switch_cleans_them() {
    let f = Fixture::new().await;
    let tenant = TenantScope::new("p", "a").unwrap();
    let store = GatewaySettingsStore::new(f.db.clone()).unwrap();
    // Existing saved rows are consumed by the same projection adapter, not a second storage owner.
    store.upsert(&tenant,"app_providers.records","\"claude\":legacy",&json!({"name":"Legacy","settingsConfig":{"env":{"ANTHROPIC_BASE_URL":"https://legacy.example","ANTHROPIC_AUTH_TOKEN":"fake-legacy","CLAUDE_CODE_DISABLE_ARTIFACT":"1"}}}).to_string()).unwrap();
    assert_eq!(
        gateway_app_provider::GatewayAppProviderClient::new(f.client.transport().clone()).claude_provider_switch("legacy", &f.target(), TOKEN).await.unwrap().live,
        ClaudeLiveResult::Applied
    );
    assert_eq!(f.live()["env"]["CLAUDE_CODE_DISABLE_ARTIFACT"], "1");
    let request =
        f.request(ClaudeConfig::Official { account: None }, ClaudeActivation::CatalogOnly);
    gateway_app_provider::GatewayAppProviderClient::new(f.client.transport().clone()).claude_provider_save("legacy", &request, TOKEN).await.unwrap();
    assert_eq!(
        gateway_app_provider::GatewayAppProviderClient::new(f.client.transport().clone()).claude_provider_reapply("legacy", &f.target(), TOKEN).await.unwrap().live,
        ClaudeLiveResult::Applied
    );
    assert!(f.live()["env"].get("CLAUDE_CODE_DISABLE_ARTIFACT").is_none());
}

#[path = "claude_login_tests.rs"]
mod claude_login_tests;

#[tokio::test]
async fn cc04_ui_claude_sdk_round_trip_projects_key_fields_on_the_authorized_host() {
use vw_api_app_provider_base::basic::ProviderBasic;
    use vw_api_app_provider_base::create::ProviderSecretWrite;
    let f = Fixture::new().await;
    let mut request = ClaudeFormWrite {
        target_host_id: "host".into(),
        fields: ProviderBasic {
            name: "中文供应商".into(),
            category: Some("团队".into()),
            notes: Some("表单备注".into()),
            website_url: Some("https://docs.example.test".into()),
        },
        config: ClaudeFormConfig::ThirdParty {
            base_url: "https://api.example.test".into(),
            api_key_header: false,
            api_key: ProviderSecretWrite::Replace { value: "fake-claude-key".into() },
        },
        model: Some("fixture-model".into()),
        apply: true,
    };
    let saved = gateway_app_provider::GatewayAppProviderClient::new(f.client.transport().clone()).claude_form_create("form", &request, TOKEN).await.unwrap();
    assert!(saved.catalog_saved);
    assert_eq!(saved.live, ClaudeLiveResult::Applied);
    assert_eq!(f.live()["env"]["ANTHROPIC_BASE_URL"], "https://api.example.test");
    assert_eq!(f.live()["env"]["ANTHROPIC_AUTH_TOKEN"], "fake-claude-key");
    assert_eq!(f.live()["env"]["ANTHROPIC_MODEL"], "fixture-model");
    assert_eq!(f.live()["env"]["USER_FLAG"], "yes");

    let view = gateway_app_provider::GatewayAppProviderClient::new(f.client.transport().clone()).claude_form_read("form", &f.target(), TOKEN).await.unwrap();
    assert_eq!(view.fields, request.fields);
    assert_eq!(view.model, request.model);
    assert!(!serde_json::to_string(&view).unwrap().contains("fake-claude-key"));
    assert!(matches!(view.config, ClaudeFormKind::ThirdParty { api_key_header: false, .. }));

    request.config = ClaudeFormConfig::ThirdParty {
        base_url: "https://api.example.test".into(),
        api_key_header: true,
        api_key: ProviderSecretWrite::Keep,
    };
    let saved = gateway_app_provider::GatewayAppProviderClient::new(f.client.transport().clone()).claude_form_update("form", &request, TOKEN).await.unwrap();
    assert_eq!(saved.live, ClaudeLiveResult::Applied);
    assert_eq!(f.live()["env"]["ANTHROPIC_API_KEY"], "fake-claude-key");
    assert!(f.live()["env"].get("ANTHROPIC_AUTH_TOKEN").is_none());

    request.config = ClaudeFormConfig::Official {};
    request.model = None;
    let saved = gateway_app_provider::GatewayAppProviderClient::new(f.client.transport().clone()).claude_form_update("form", &request, TOKEN).await.unwrap();
    assert_eq!(saved.live, ClaudeLiveResult::Applied);
    for field in ["ANTHROPIC_API_KEY", "ANTHROPIC_BASE_URL", "ANTHROPIC_MODEL"] {
        assert!(f.live()["env"].get(field).is_none());
    }
    assert_eq!(f.live()["hooks"]["x"], true);
    assert!(!f.record("form").unwrap().contains("fake-claude-key"));
    let view = gateway_app_provider::GatewayAppProviderClient::new(f.client.transport().clone()).claude_form_read("form", &f.target(), TOKEN).await.unwrap();
    assert!(matches!(view.config, ClaudeFormKind::Official {}));
    assert_eq!(view.fields.website_url, request.fields.website_url);

    let before = std::fs::read(f.file()).unwrap();
    let saved = gateway_app_provider::GatewayAppProviderClient::new(f.client.transport().clone()).claude_form_create("another", &request, TOKEN).await.unwrap();
    assert_eq!(saved.live, ClaudeLiveResult::NotAttempted);
    assert_eq!(std::fs::read(f.file()).unwrap(), before);
}

#[tokio::test]
async fn cc04_ui_claude_sdk_validation_and_permission_failures_do_not_write() {
use vw_api_app_provider_base::basic::ProviderBasic;
    use vw_api_app_provider_base::create::ProviderSecretWrite;
    use gateway_http::AgentAppsReadError;
    let f = Fixture::new().await;
    let mut request = ClaudeFormWrite {
        target_host_id: "host".into(),
        fields: ProviderBasic {
            name: "fixture".into(),
            category: None,
            notes: None,
            website_url: None,
        },
        config: ClaudeFormConfig::ThirdParty {
            base_url: "https://api.example.test".into(),
            api_key_header: false,
            api_key: ProviderSecretWrite::Replace { value: "fake-claude-key".into() },
        },
        model: None,
        apply: true,
    };
    gateway_app_provider::GatewayAppProviderClient::new(f.client.transport().clone()).claude_form_create("form", &request, TOKEN).await.unwrap();
    let file = std::fs::read(f.file()).unwrap();
    let record = f.record("form");
    let state = f.state();

    request.config = ClaudeFormConfig::ThirdParty {
        base_url: "https://different.example.test".into(),
        api_key_header: false,
        api_key: ProviderSecretWrite::Keep,
    };
    assert!(matches!(
        gateway_app_provider::GatewayAppProviderClient::new(f.client.transport().clone()).claude_form_update("form", &request, TOKEN).await,
        Err(AgentAppsReadError::Http { status: 422, .. })
    ));
    assert!(matches!(
        gateway_app_provider::GatewayAppProviderClient::new(f.client.transport().clone()).claude_form_read("form", &f.target(), "wrong-token").await,
        Err(AgentAppsReadError::Http { status: 401, .. })
    ));
    let foreign = GatewayClient::new(
        f.client.endpoint().clone().with_tenant_scope(TenantScope::new("p", "foreign").unwrap()),
    )
    .unwrap();
    assert!(matches!(
        gateway_app_provider::GatewayAppProviderClient::new(foreign.transport().clone()).claude_form_update("form", &request, TOKEN).await,
        Err(AgentAppsReadError::Http { status: 403, .. })
    ));
    request.config = ClaudeFormConfig::Official {};
    request.fields.website_url = Some("file:///tmp/not-allowed".into());
    assert!(matches!(
        gateway_app_provider::GatewayAppProviderClient::new(f.client.transport().clone()).claude_form_update("form", &request, TOKEN).await,
        Err(AgentAppsReadError::Http { status: 422, .. })
    ));
    assert_eq!(std::fs::read(f.file()).unwrap(), file);
    assert_eq!(f.record("form"), record);
    assert_eq!(f.state(), state);
}

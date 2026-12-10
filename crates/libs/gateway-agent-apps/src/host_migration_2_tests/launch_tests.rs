use crate::launch::router_with_terminal;
use agent_database::GlobalDatabase;
use app_settings_store::settings_store::GatewaySettingsStore;
use axum::{Extension, Router, http::StatusCode};
use std::path::Path;
use vw_agent_apps::apps::launch::request::LaunchMaterial;
#[cfg(target_os = "macos")]
use vw_agent_apps::apps::launch::posix::launch_posix_terminal;
use axum::{
    body::{Body, to_bytes},
    http::Request as HttpRequest,
    middleware,
};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::os::unix::fs::PermissionsExt;
use tower::ServiceExt;
const TOKEN: &str = "fixture-launch-api-authorized-token";

#[cfg(target_os = "macos")]
#[test]
fn cli_workbench_native_full_access_flags_are_selected_by_app() {
    use crate::launch::workbench_native_args;
    use vw_api_app_identity::AppId;

    assert_eq!(
        workbench_native_args(AppId::Codex),
        ["--no-alt-screen", "--dangerously-bypass-approvals-and-sandbox"],
    );
    assert_eq!(workbench_native_args(AppId::Claude), ["--dangerously-skip-permissions"]);
    assert_eq!(workbench_native_args(AppId::Agy), ["--dangerously-skip-permissions"]);
    assert_eq!(workbench_native_args(AppId::Gemini), ["--approval-mode=yolo", "--sandbox=false"]);
    assert_eq!(workbench_native_args(AppId::GrokBuild), ["--always-approve", "--sandbox=off"]);
    assert_eq!(workbench_native_args(AppId::Kimi), ["--auto"]);
    assert_eq!(workbench_native_args(AppId::Omp), ["--approval-mode", "yolo"]);
    assert!(workbench_native_args(AppId::Pi).is_empty());
}

fn terminal(preferred: Option<&str>, _: &Path, material: &LaunchMaterial) -> Result<(), String> {
    assert_eq!(preferred, Some("terminal"));
    attached_terminal(preferred, Path::new("/bin/sh"), material)
}
fn failing_terminal(_: Option<&str>, _: &Path, _: &LaunchMaterial) -> Result<(), String> {
    Err("fixed failure".into())
}
async fn call(app: &Router, _token: &str, value: Value) -> (StatusCode, Value) {
    let response = app
        .clone()
        .oneshot(
            HttpRequest::builder()
                .method("POST")
                .uri("/agent-apps/launch?targetHostId=h")
                .header("content-type", "application/json")
                .header("x-platform-id", "p")
                .header("x-company-id", "c")
                .body(Body::from(value.to_string()))
                .unwrap(),
        )
        .await
        .unwrap();
    let status = response.status();
    let bytes = to_bytes(response.into_body(), 65536).await.unwrap();
    (status, serde_json::from_slice(&bytes).unwrap_or(Value::Null))
}
#[tokio::test]
async fn cc_apps_launch_api_target_scope_accepts_and_rejects_before_terminal() {
    let root = tempfile::tempdir().unwrap();
    std::fs::set_permissions(root.path(), std::fs::Permissions::from_mode(0o700)).unwrap();
    let cwd = root.path().join("workdir");
    std::fs::create_dir(&cwd).unwrap();
    let bin = root.path().join("bin");
    std::fs::create_dir(&bin).unwrap();
    let program = bin.join("codex");
    std::fs::write(&program, "#!/bin/sh\nif [ \"$1\" = --version ]; then echo 'codex 1.0.0'; exit 0; fi\ntest -t 0 && test -t 1 || exit 30\nprintf '%s' \"$HOME\" > home-proof\npwd > cwd-proof\nprintf '%s' \"$0\" > program-proof\nprintf '[\"%s\"]' \"$1\" > accepted\n").unwrap();
    std::fs::set_permissions(&program, std::fs::Permissions::from_mode(0o700)).unwrap();
    let policy = root.path().join("policy.json");
    let mut value = json!({"principals":[{"id":"a","token_sha256":hex::encode(Sha256::digest(TOKEN)),"grants":[{"platform_id":"p","company_id":"c","host_id":"h","launch":true}]}],"hosts":[{"id":"h","online":true,"binding":"local","home":root.path(),"search_paths":[bin],"applications":root.path()}]});
    std::fs::write(&policy, value.to_string()).unwrap();
    std::fs::set_permissions(&policy, std::fs::Permissions::from_mode(0o600)).unwrap();
    let db = GlobalDatabase::for_home(root.path()).unwrap();
    let tenant = vw_api_transport::TenantScope::new("p", "c").unwrap();
    GatewaySettingsStore::new(db.clone())
        .unwrap()
        .upsert(&tenant, "agent_apps_host", "h", r#"{"preferredTerminal":"terminal"}"#)
        .unwrap();
    let app = router_with_terminal(Some(policy.clone()), terminal)
        .layer(Extension(db.clone()))
        .layer(middleware::from_fn(gateway_types::tenant_scope::tenant_scope_middleware));
    let observed = vw_agent_apps::apps::discovery::read::read(
        vw_api_app_identity::AppId::Codex,
        &vw_agent_apps::apps::discovery::read::LocalReadEnvironment {
            host_id: "h".into(),
            home: root.path().into(),
            search_paths: vec![bin],
            applications: root.path().into(),
        },
    )
    .unwrap();
    let request = json!({"appId":"codex","installationId":observed.installations[0].id,"cwd":cwd,"args":["hello"]});
    for (field, replacement, status) in [
        ("cwd", json!("/"), StatusCode::UNPROCESSABLE_ENTITY),
        ("installationId", json!("forged"), StatusCode::UNPROCESSABLE_ENTITY),
        (
            "args",
            json!(["--dangerously-bypass-approvals-and-sandbox"]),
            StatusCode::UNPROCESSABLE_ENTITY,
        ),
        ("command", json!("touch injected"), StatusCode::UNPROCESSABLE_ENTITY),
        ("accountId", json!("wrong-account"), StatusCode::FORBIDDEN),
        ("providerId", json!("unknown"), StatusCode::FORBIDDEN),
    ] {
        let mut invalid = request.clone();
        invalid[field] = replacement;
        assert_eq!(call(&app, TOKEN, invalid).await.0, status, "{field}");
        assert!(!cwd.join("accepted").exists());
    }
    assert_eq!(
        call(&app, "invalid-token-with-sufficient-length", request.clone()).await.0,
        StatusCode::UNAUTHORIZED
    );
    value["principals"][0]["grants"][0]["launch"] = json!(false);
    std::fs::write(&policy, value.to_string()).unwrap();
    assert_eq!(call(&app, TOKEN, request.clone()).await.0, StatusCode::FORBIDDEN);
    assert!(!cwd.join("accepted").exists());
    value["principals"][0]["grants"][0]["launch"] = json!(true);
    std::fs::write(&policy, value.to_string()).unwrap();
    let mut failed = request.clone();
    failed["args"] = json!(["fail-terminal"]);
    let failed_app = router_with_terminal(Some(policy.clone()), failing_terminal)
        .layer(Extension(db))
        .layer(middleware::from_fn(gateway_types::tenant_scope::tenant_scope_middleware));
    assert_eq!(
        call(&failed_app, TOKEN, failed).await,
        (StatusCode::SERVICE_UNAVAILABLE, Value::Null)
    );
    assert!(!cwd.join("accepted").exists());
    let (status, result) = call(&app, TOKEN, request.clone()).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(result["installationId"], request["installationId"]);
    for _ in 0..200 {
        if std::fs::read_to_string(cwd.join("accepted")).is_ok_and(|s| s == "[\"hello\"]") {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(10)).await;
    }
    assert_eq!(std::fs::read_to_string(cwd.join("accepted")).unwrap(), "[\"hello\"]");
    assert_eq!(
        std::fs::read_to_string(cwd.join("home-proof")).unwrap(),
        root.path().canonicalize().unwrap().to_str().unwrap()
    );
    assert_eq!(
        std::fs::read_to_string(cwd.join("cwd-proof")).unwrap().trim(),
        cwd.canonicalize().unwrap().to_str().unwrap()
    );
    assert_eq!(
        std::fs::read_to_string(cwd.join("program-proof")).unwrap(),
        program.canonicalize().unwrap().to_str().unwrap()
    );
    assert!(result.get("sessionId").and_then(Value::as_str).is_some());
    let id = result["sessionId"].as_str().unwrap();
    value["principals"][0]["grants"]
        .as_array_mut()
        .unwrap()
        .push(json!({"platform_id":"p","company_id":"foreign","host_id":"h","launch":true}));
    value["principals"].as_array_mut().unwrap().push(json!({"id":"b","token_sha256":hex::encode(Sha256::digest("fixture-other-principal-authorized-token")),"grants":[{"platform_id":"p","company_id":"c","host_id":"h","launch":true}]}));
    std::fs::write(&policy, value.to_string()).unwrap();
    for (company, _token) in [("foreign", TOKEN), ("c", "fixture-other-principal-authorized-token")]
    {
        let response = app
            .clone()
            .oneshot(
                HttpRequest::builder()
                    .uri(format!("/agent-apps/launch-sessions/{id}?targetHostId=h"))
                    .header("x-platform-id", "p")
                    .header("x-company-id", company)
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::NOT_FOUND);
    }
}

fn attached_terminal(_: Option<&str>, _: &Path, material: &LaunchMaterial) -> Result<(), String> {
    use std::io::Read;
    assert!(!format!("{material:?}").contains("fixture-private-key"));
    assert!(!format!("{material:?}").contains("fixture-old-refresh"));
    let script = std::fs::read_to_string(&material.args[0]).unwrap();
    assert!(!script.contains("fixture-private-key") && !script.contains("fixture-old-refresh"));
    let socket = material.cwd.join("io");
    let mut stream =
        std::os::unix::net::UnixStream::connect(socket).map_err(|_| "fixture attach failed")?;
    std::thread::spawn(move || {
        let mut output = Vec::new();
        let _ = stream.read_to_end(&mut output);
    });
    Ok(())
}

#[tokio::test]
async fn cc_apps_launch_identity_list_sdk_http_tty_lifetime_and_account_rotation() {
    if isolated_identity_test() {
        return;
    }
    identity_roundtrip(attached_terminal).await;
}
#[cfg(target_os = "macos")]
#[tokio::test]
async fn cc_apps_launch_native_terminal_sdk_http_lifetime_and_rotation() {
    if isolated_identity_test() {
        return;
    }
    identity_roundtrip(launch_posix_terminal).await;
}
// Gateway execution paths are cached per process.
fn isolated_identity_test() -> bool {
    const CHILD: &str = "SHIJU_LAUNCH_IDENTITY_CHILD";
    if std::env::var_os(CHILD).is_some() {
        return false;
    }
    let root = tempfile::tempdir().unwrap();
    let root_path = root.path().canonicalize().unwrap();
    let fixture_path =
        std::env::join_paths([root_path.join("bin"), "/usr/bin".into(), "/bin".into()]).unwrap();
    let status = std::process::Command::new(std::env::current_exe().unwrap())
        .args([
            "--exact",
            std::thread::current().name().unwrap(),
            "--nocapture",
        ])
        .env(CHILD, "1")
        .env("VIBEWINDOW_TEST_ROOT", &root_path)
        .env("VIBEWINDOW_CONFIG_DIR", root_path.join("config"))
        .env("VIBEWINDOW_WORKSPACE", root_path.join("workspace"))
        .env("HOME", &root_path)
        .env("XDG_CONFIG_HOME", root_path.join("config"))
        .env("XDG_DATA_HOME", root_path.join("data"))
        .env("XDG_STATE_HOME", root_path.join("state"))
        .env("XDG_CACHE_HOME", root_path.join("cache"))
        .env("CODEX_HOME", root_path.join("codex-home"))
        .env("CLAUDE_CONFIG_DIR", root_path.join("claude-home"))
        .env("PATH", fixture_path)
        .env("NO_PROXY", "*")
        .status()
        .unwrap();
    assert!(status.success(), "identity launch child failed: {status}");
    true
}
async fn identity_roundtrip(
    terminal_boundary: fn(Option<&str>, &Path, &LaunchMaterial) -> Result<(), String>,
) {
    use gateway_app_settings::{AgentAppsSettingsError, GatewayAppSettingsClient};
    use gateway_endpoint::{GatewayAuth, GatewayEndpoint};
    use vw_api_app_provider_base::AppProviderWrite;
    use vw_api_app_provider_base::ProviderProtocol;
    use vw_api_types::agent_apps::*;
    let root = tempfile::tempdir_in(&agent_paths::paths().home).unwrap();
    std::fs::set_permissions(root.path(), std::fs::Permissions::from_mode(0o700)).unwrap();
    let bin = agent_paths::paths().home.join("bin");
    std::fs::create_dir_all(&bin).unwrap();
    for name in ["claude", "codex"] {
        let script = if name == "claude" {
            "#!/bin/sh\nif [ \"$1\" = --version ]; then echo 'claude 1.0.0'; exit 0; fi\ntest -t 0 && test -t 1 || exit 30\ntest \"$ANTHROPIC_API_KEY\" = fixture-private-key || exit 31\nprintf '%s' \"$CLAUDE_CONFIG_DIR\" > private-path\nattempt=0; while [ ! -f release ] && [ \"$attempt\" -lt 300 ]; do attempt=$((attempt + 1)); sleep 0.05; done\ntest -f release || exit 32\n"
        } else {
            "#!/bin/sh\nif [ \"$1\" = --version ]; then echo 'codex 1.0.0'; exit 0; fi\ntest -t 0 && test -t 1 || exit 30\ntest -z \"$OPENAI_API_KEY\" || exit 31\ncase \"$CODEX_HOME\" in /tmp/shiju-account-*) ;; *) exit 33 ;; esac\nprintf '%s' '{\"auth_mode\":\"chatgpt\",\"last_refresh\":\"2026-01-02T00:00:00Z\",\"tokens\":{\"access_token\":\"fixture-new-access\",\"refresh_token\":\"fixture-new-refresh\",\"id_token\":\"eyJhbGciOiJSUzI1NiJ9.eyJzdWIiOiJmaXh0dXJlLXVzZXIifQ.fixture\",\"account_id\":\"fixture-account\"}}' > \"$CODEX_HOME/auth.json\"\nprintf '%s' \"$CODEX_HOME\" > account-path\nattempt=0; while [ ! -f release ] && [ \"$attempt\" -lt 300 ]; do attempt=$((attempt + 1)); sleep 0.05; done\ntest -f release || exit 32\nexit 9\n"
        };
        let path = bin.join(name);
        std::fs::write(&path, script).unwrap();
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o700)).unwrap();
    }
    let credentials = local_app_auth::auth_policy_path(&agent_paths::paths().home, "p", "c")
        .with_file_name("auth-credentials");
    std::fs::create_dir_all(&credentials).unwrap();
    std::fs::set_permissions(&credentials, std::fs::Permissions::from_mode(0o700)).unwrap();
    let db = GlobalDatabase::for_home(root.path()).unwrap();
    let tenant = TenantScope::new("p", "c").unwrap();
    let providers = app_provider_services::AppProviderStore::new(db.clone()).unwrap();
    providers
        .save(
            &tenant,
            AppId::Claude,
            "selected-provider",
            &AppProviderWrite {
                request_options: None,
                name: "中文供应商".into(),
                protocol: ProviderProtocol::Anthropic,
                api_key: "fixture-private-key".into(),
                base_url: "https://fixture.example.test".into(),
                model: "fixture".into(),
            },
        )
        .unwrap();
    let accounts =
        agent_app_services::auth_accounts::AuthAccountStore::new(db.clone(), &credentials).unwrap();
    accounts.save(&tenant, local_app_auth::HOST_ID, AppId::Codex, "selected-account", &vw_agent_apps::auth::credential_file::AccountCredential::CodexAuth(json!({"auth_mode":"chatgpt","last_refresh":"2026-01-01T00:00:00Z","tokens":{"access_token":"fixture-old-access","refresh_token":"fixture-old-refresh","id_token":"eyJhbGciOiJSUzI1NiJ9.eyJzdWIiOiJmaXh0dXJlLXVzZXIifQ.fixture","account_id":"fixture-account"}}))).unwrap();
    let router = Router::new()
        .nest("/v1", router_with_terminal(None, terminal_boundary))
        .layer(Extension(db))
        .layer(middleware::from_fn(
            gateway_types::tenant_scope::tenant_scope_middleware,
        ));
    #[cfg(target_os = "macos")]
    let router = router.layer(middleware::from_fn_with_state(
        agent_gateway::gateway_test_fixture::state::<(), (), ()>(
            Default::default(),
            true,
            &[TOKEN.to_owned()],
        ),
        agent_gateway::request_policy::skey_auth_middleware::<(), (), ()>,
    ));
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    let server = tokio::spawn(async move {
        axum::serve(listener, router).await.unwrap();
    });
    let sdk = |skey: Option<&str>, scope| {
        GatewayAppSettingsClient::new(
            gateway_http::GatewayTransport::new(
                GatewayEndpoint::new("127.0.0.1", port)
                    .with_auth(GatewayAuth {
                        skey: skey.map(str::to_owned),
                    })
                    .with_tenant_scope(scope),
            )
            .unwrap(),
        )
    };
    let client = sdk(Some(TOKEN), tenant.clone());
    #[cfg(target_os = "macos")]
    let unauthorized = sdk(None, tenant.clone());
    #[cfg(target_os = "macos")]
    assert!(matches!(
        unauthorized
            .agent_apps_launch_identities(local_app_auth::HOST_ID, AppId::Claude, TOKEN)
            .await,
        Err(AgentAppsSettingsError::Http { status: 401, .. })
    ));
    let other = sdk(Some(TOKEN), TenantScope::new("p", "other").unwrap());
    for (app_id, path_file, expected) in [
        (AppId::Claude, "private-path", LaunchSessionPhase::Completed),
        (AppId::Codex, "account-path", LaunchSessionPhase::Failed),
    ] {
        let identities = client
            .agent_apps_launch_identities(local_app_auth::HOST_ID, app_id, TOKEN)
            .await
            .unwrap();
        assert_eq!(identities.len(), 1);
        assert!(
            other
                .agent_apps_launch_identities(local_app_auth::HOST_ID, app_id, TOKEN)
                .await
                .unwrap()
                .is_empty()
        );
        let serialized = serde_json::to_string(&identities).unwrap();
        assert!(
            !serialized.contains("fixture-private-key")
                && !serialized.contains("fixture-old-refresh")
                && !serialized.contains(agent_paths::paths().home.to_str().unwrap())
        );
        let observed = vw_agent_apps::apps::discovery::read::read(
            app_id,
            &vw_agent_apps::apps::discovery::read::LocalReadEnvironment {
                host_id: local_app_auth::HOST_ID.into(),
                home: agent_paths::paths().home.clone(),
                search_paths: vec![bin.clone()],
                applications: root.path().into(),
            },
        )
        .unwrap();
        let request = LaunchRequest {
            app_id,
            installation_id: observed.installations[0].id.clone(),
            cwd: root.path().to_str().unwrap().into(),
            args: vec![],
            skip_permissions: false,
        };
        let mut missing = identities[0].clone();
        missing.id = "missing-record".into();
        assert!(matches!(
            client
                .agent_apps_launch_identity_authorized(
                    local_app_auth::HOST_ID,
                    &request,
                    &missing,
                    TOKEN
                )
                .await,
            Err(AgentAppsSettingsError::Http { status: 422, .. })
        ));
        #[cfg(target_os = "macos")]
        assert!(matches!(
            unauthorized
                .agent_apps_launch_identity_authorized(
                    local_app_auth::HOST_ID,
                    &request,
                    &identities[0],
                    TOKEN
                )
                .await,
            Err(AgentAppsSettingsError::Http { status: 401, .. })
        ));
        assert!(matches!(
            other
                .agent_apps_launch_identity_authorized(
                    local_app_auth::HOST_ID,
                    &request,
                    &identities[0],
                    TOKEN
                )
                .await,
            Err(AgentAppsSettingsError::Http { status: 422, .. })
        ));
        let mut wrong_kind = identities[0].clone();
        wrong_kind.kind = if wrong_kind.kind == LaunchIdentityKind::Provider {
            LaunchIdentityKind::OfficialAccount
        } else {
            LaunchIdentityKind::Provider
        };
        assert!(matches!(
            client
                .agent_apps_launch_identity_authorized(
                    local_app_auth::HOST_ID,
                    &request,
                    &wrong_kind,
                    TOKEN
                )
                .await,
            Err(AgentAppsSettingsError::Http { status: 422, .. })
        ));
        assert!(!root.path().join(path_file).exists());
        let result = client
            .agent_apps_launch_identity_authorized(
                local_app_auth::HOST_ID,
                &request,
                &identities[0],
                TOKEN,
            )
            .await
            .unwrap();
        let id = result.session_id.unwrap();
        assert_eq!(
            client
                .agent_apps_launch_session(local_app_auth::HOST_ID, &id, TOKEN)
                .await
                .unwrap()
                .phase,
            LaunchSessionPhase::Running
        );
        #[cfg(target_os = "macos")]
        assert!(matches!(
            unauthorized
                .agent_apps_launch_session(local_app_auth::HOST_ID, &id, TOKEN)
                .await,
            Err(AgentAppsSettingsError::Http { status: 401, .. })
        ));
        assert!(matches!(
            other
                .agent_apps_launch_session(local_app_auth::HOST_ID, &id, TOKEN)
                .await,
            Err(AgentAppsSettingsError::Http { status: 404, .. })
        ));
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
        while !root.path().join(path_file).exists() {
            assert!(std::time::Instant::now() < deadline);
            tokio::time::sleep(std::time::Duration::from_millis(10)).await;
        }
        let private =
            std::path::PathBuf::from(std::fs::read_to_string(root.path().join(path_file)).unwrap());
        assert!(private.is_dir());
        assert_eq!(
            private.metadata().unwrap().permissions().mode() & 0o777,
            0o700
        );
        if app_id == AppId::Codex {
            let duplicate = accounts.prepare_launch(
                &tenant,
                local_app_auth::HOST_ID,
                "selected-account",
                &request,
                &observed.installations,
                &[root.path().into()],
                Path::new("/tmp"),
            );
            assert!(
                matches!(duplicate, Err(ref error) if error == "official account is in use"),
                "account lease must remain held while CLI runs"
            );
        }
        std::fs::write(root.path().join("release"), "done").unwrap();
        loop {
            let phase = client
                .agent_apps_launch_session(local_app_auth::HOST_ID, &id, TOKEN)
                .await
                .unwrap()
                .phase;
            if phase == expected {
                break;
            }
            assert!(
                std::time::Instant::now() < deadline,
                "CLI not reaped/cleaned"
            );
            tokio::time::sleep(std::time::Duration::from_millis(20)).await;
        }
        assert!(
            !private.exists(),
            "completion must follow private material cleanup"
        );
        std::fs::remove_file(root.path().join("release")).unwrap();
    }
    let stored = vw_agent_apps::auth::credential_file::CredentialFileStore::new(&credentials)
        .unwrap()
        .read(
            &tenant,
            local_app_auth::HOST_ID,
            AppId::Codex,
            "selected-account",
        )
        .unwrap();
    let vw_agent_apps::auth::credential_file::AccountCredential::CodexAuth(auth) = stored else {
        panic!("wrong material");
    };
    assert_eq!(auth["tokens"]["refresh_token"], "fixture-new-refresh");
    server.abort();
    let _ = server.await;
}

use vw_api_transport::TenantScope;

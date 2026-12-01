use std::{
    fs,
    os::unix::fs::{PermissionsExt, symlink},
    path::Path,
    process::Command,
};

use super::*;

fn profile(user: &str) -> AcpLaunchProfile {
    let mut profile = AcpLaunchProfile::new(
        &Default::default(),
        model_transport::RelayIdentity {
            tenant: TenantScope::new("fixture", "company")
                .unwrap()
                .with_user_id(vw_api_transport::UserId::new(user).unwrap()),
            project: "project".into(),
            session: "session:codex".into(),
            provider: "fixture".into(),
            model: "selected-model".into(),
            generation: 0,
        },
    )
    .unwrap();
    profile.model_supports_tool_call = true;
    profile.model_api = Some(model_types::ApiInfo {
        protocols: None,
        id: "selected-model".into(),
        url: "https://relay-fixture.invalid/v1/responses".into(),
        adapter: "openai-responses".into(),
    });
    profile
}

fn rollout(root: &Path, directory: &Path, id: Uuid) -> PathBuf {
    let sessions = root.join("sessions");
    fs::create_dir(&sessions).unwrap();
    let path = sessions.join(format!("rollout-2026-12-01T10-20-30-{id}.jsonl"));
    let metadata = serde_json::json!({
        "type": "session_meta",
        "payload": {"id": id, "cwd": directory, "source": "cli"}
    });
    fs::write(&path, format!("{metadata}\n")).unwrap();
    path
}

#[test]
fn workbench_recovery_managed_codex_history_survives_private_launch_and_stays_in_scope() {
    let workspace = tempfile::tempdir().unwrap();
    let directory = workspace.path().canonicalize().unwrap();
    let id = Uuid::new_v4();

    let initial = profile("caller");
    let temporary_config = initial.directory().to_path_buf();
    rollout(&temporary_config, &directory, id);
    let history = history_home(&directory, &initial, Some("selected-connection")).unwrap();
    let expected_path = rollout(&history, &directory, id);
    drop(initial);
    assert!(!temporary_config.exists());
    assert!(native_reference::find(&temporary_config, id, &directory).is_err());

    let reopened = profile("caller");
    assert_eq!(history_home(&directory, &reopened, Some("selected-connection")).unwrap(), history);
    assert_eq!(native_reference::find(&history, id, &directory).unwrap(), expected_path);

    let other =
        history_home(&directory, &profile("other-caller"), Some("selected-connection")).unwrap();
    assert_ne!(history, other);
    assert!(native_reference::find(&other, id, &directory).is_err());
    let switched = history_home(&directory, &reopened, Some("other-connection")).unwrap();
    assert_ne!(history, switched);
    assert!(native_reference::find(&switched, id, &directory).is_err());
    assert_eq!(fs::metadata(&history).unwrap().permissions().mode() & 0o777, 0o700);
    assert_eq!(
        fs::metadata(history.parent().unwrap()).unwrap().permissions().mode() & 0o777,
        0o700
    );

    let config_link = history.join("config.toml");
    symlink(other.join("config.toml"), config_link).unwrap();
    assert!(history_home(&directory, &reopened, Some("selected-connection")).is_err());
}

#[test]
fn workbench_recovery_managed_codex_rebuilds_provider_and_keeps_token_in_memory() {
    let workspace = tempfile::tempdir().unwrap();
    let first = profile("caller");
    let history = history_home(workspace.path(), &first, None).unwrap();
    let first_binding = first.binding.clone();
    let first_token = first_binding.bearer_token().to_owned();
    let mut initial = Command::new("codex");
    apply_relay(&mut initial, &first, "http://127.0.0.1:12345", &history).unwrap();
    let first_args: Vec<_> = initial.get_args().map(|arg| arg.to_str().unwrap()).collect();
    let initial_provider =
        first_args.iter().find(|arg| arg.starts_with("model_provider=")).unwrap();
    drop(first);
    assert!(!first_binding.accepts(&first_token, first_binding.identity()));

    let second = profile("caller");
    let mut reopened = Command::new("codex");
    apply_relay(&mut reopened, &second, "http://127.0.0.1:12346", &history).unwrap();
    let token = second.binding.bearer_token();
    assert_ne!(token, first_token);
    let args: Vec<_> = reopened.get_args().map(|arg| arg.to_str().unwrap()).collect();
    assert_eq!(&args[..2], ["--model", "selected-model"]);
    let provider = args.iter().find(|arg| arg.starts_with("model_provider=")).unwrap();
    assert_ne!(provider, initial_provider);
    let table = args.iter().find(|arg| arg.starts_with("model_providers.")).unwrap();
    assert!(table.contains("http://127.0.0.1:12346/v1"));
    assert!(args.iter().all(|arg| !arg.contains(token) && !arg.contains(&first_token)));
    assert!(reopened.get_envs().any(|(key, value)| {
        key == "SHIJU_CODEX_RELAY_TOKEN" && value == Some(std::ffi::OsStr::new(token))
    }));
    assert_eq!(fs::read_dir(history).unwrap().count(), 0);
    assert_eq!(fs::read_dir(second.directory()).unwrap().count(), 0);
}

#[tokio::test]
async fn workbench_recovery_managed_codex_rejects_a_revoked_catalog_model() {
    struct EnvRestore(&'static str, Option<std::ffi::OsString>);
    impl Drop for EnvRestore {
        fn drop(&mut self) {
            match &self.1 {
                Some(value) => unsafe { std::env::set_var(self.0, value) },
                None => unsafe { std::env::remove_var(self.0) },
            }
        }
    }

    let _guard = crate::test_support::global_async_env_lock().lock().await;
    let home = tempfile::tempdir().unwrap();
    let config = home.path().join("config");
    let _environment = [
        ("HOME", Some(home.path().as_os_str())),
        ("VIBEWINDOW_CONFIG_DIR", Some(config.as_os_str())),
        ("VIBEWINDOW_WORKSPACE", None),
    ]
    .map(|(key, value)| {
        let original = EnvRestore(key, std::env::var_os(key));
        match value {
            Some(value) => unsafe { std::env::set_var(key, value) },
            None => unsafe { std::env::remove_var(key) },
        }
        original
    });
    let tenant = TenantScope::new("managed-codex-fixture", Uuid::new_v4().to_string()).unwrap();
    let directory = home.path().canonicalize().unwrap().join("project");
    fs::create_dir(&directory).unwrap();
    let (project, _) = crate::project::from_directory(&tenant, &directory).await.unwrap();
    for status in ["active", "disabled"] {
        crate::config::update_project_for_tenant(
            &tenant,
            &directory,
            serde_json::json!({
                "providers": {"scoped": {"api": "https://relay-fixture.invalid/v1",
                    "models": {"selected-model": {"status": status}, "fallback": {"status": "active"}}}}
            }),
        )
        .await
        .unwrap();
        let context = agent_project::instance::Context {
            directory: directory.to_str().unwrap().to_owned(),
            worktree: project.worktree.clone(),
            project: project.clone(),
        };
        let current = crate::session::ui_store::with_tenant_scope(
            tenant.clone(),
            agent_project::instance::provide_context(context, async {
                assert!(resolve_launch_model("scoped", "fallback").await.is_ok());
                resolve_launch_model("scoped", "selected-model").await
            }),
        )
        .await;
        if status == "active" {
            assert_eq!(current.unwrap().id, "selected-model");
        } else {
            assert!(current.is_err());
        }
    }
}

use super::*;

#[tokio::test]
async fn installation_rejects_unknown_agents_before_spawning() {
    assert!(
        install_post(Path("custom; echo unsafe".into()), Query(InstallQuery::default()))
            .await
            .is_err()
    );
    assert!(INSTALLING.lock().unwrap().is_none());
}

#[cfg(target_os = "linux")]
#[tokio::test]
async fn acp_linux_install_http_corust_requires_current_reviewed_architecture() {
    let Json(instructions) = install_get(Path("corust-agent".into())).await;
    assert_eq!(instructions.supported, cfg!(all(target_env = "gnu", target_arch = "x86_64")));
    assert!(instructions.commands.is_empty());
    if !instructions.supported {
        let result = install_post(Path("corust-agent".into()), Query(InstallQuery::default())).await;
        assert!(result.is_err());
        assert!(INSTALLING.lock().unwrap().is_none());
    }
}

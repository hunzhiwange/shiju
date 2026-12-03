use super::*;

#[tokio::test]
async fn acp_linux_aionrs_host_fs_is_scoped_to_an_active_session_and_remains_write_only() {
    let root = tempfile::tempdir().unwrap();
    let root_path = root.path().canonicalize().unwrap();
    let (events, _receiver) = mpsc::unbounded_channel();
    let mut client = event_client_with_cwd(events, root_path.clone());
    client.sandboxed_native_io = true;
    client.aionrs_host_write = true;
    client.desktop_workspace = Some(root_path.clone());
    *client.expected_session_id.lock() = Some("owned".into());
    let target = root_path.join("file.txt");
    assert!(
        client
            .write_text_file(acp::WriteTextFileRequest::new("owned", &target, "no prompt"))
            .await
            .is_err()
    );
    let (cancel, _cancelled) = tokio::sync::watch::channel(false);
    let (_completion, completed) = tokio::sync::watch::channel(false);
    *client.active_prompt.lock() =
        Some(super::super::ActivePromptControl::new("owned".into(), cancel.clone(), completed));
    client
        .write_text_file(acp::WriteTextFileRequest::new("owned", &target, "approved"))
        .await
        .unwrap();
    assert!(
        client
            .write_text_file(acp::WriteTextFileRequest::new("other", &target, "cross session"))
            .await
            .is_err()
    );
    assert!(
        client
            .write_text_file(acp::WriteTextFileRequest::new(
                "owned",
                root_path.join(".git/config"),
                "hidden"
            ))
            .await
            .is_err()
    );
    assert!(client.read_text_file(acp::ReadTextFileRequest::new("owned", &target)).await.is_err());
    assert!(
        client.create_terminal(acp::CreateTerminalRequest::new("owned", "true")).await.is_err()
    );
    cancel.send(true).unwrap();
    assert!(
        client
            .write_text_file(acp::WriteTextFileRequest::new("owned", &target, "revoked"))
            .await
            .is_err()
    );
    assert_eq!(fs::read_to_string(target).unwrap(), "approved");
}

#[tokio::test]
async fn acp_linux_aionrs_host_fs_preserves_denial_and_no_follow_policy() {
    let root = tempfile::tempdir().unwrap();
    let root_path = root.path().canonicalize().unwrap();
    let outside = tempfile::tempdir().unwrap();
    let secret = outside.path().join("secret");
    fs::write(&secret, "private").unwrap();
    std::os::unix::fs::symlink(&secret, root_path.join("link.txt")).unwrap();
    let (events, _receiver) = mpsc::unbounded_channel();
    let mut client = event_client_with_cwd(events, root_path.clone());
    client.sandboxed_native_io = true;
    client.aionrs_host_write = true;
    client.desktop_workspace = Some(root_path.clone());
    *client.expected_session_id.lock() = Some("owned".into());
    let (cancel, _cancelled) = tokio::sync::watch::channel(false);
    let (_completion, completed) = tokio::sync::watch::channel(false);
    *client.active_prompt.lock() =
        Some(super::super::ActivePromptControl::new("owned".into(), cancel, completed));
    assert!(
        client
            .write_text_file(acp::WriteTextFileRequest::new(
                "owned",
                root_path.join("link.txt"),
                "escape"
            ))
            .await
            .is_err()
    );
    client.filesystem.update_permission_policy(PermissionMode::DenyAll, None);
    assert!(
        client
            .write_text_file(acp::WriteTextFileRequest::new(
                "owned",
                root_path.join("file.txt"),
                "denied"
            ))
            .await
            .is_err()
    );
    assert!(!root_path.join("file.txt").exists());
    assert_eq!(fs::read_to_string(secret).unwrap(), "private");
}

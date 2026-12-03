use super::*;
use serde_json::json;

fn fixture()
-> (tempfile::TempDir, tempfile::TempDir, Context, mpsc::UnboundedReceiver<BackendHostWrite>) {
    let host = tempfile::tempdir().unwrap();
    let snapshot = tempfile::tempdir().unwrap();
    fs::write(host.path().join("file.txt"), "original").unwrap();
    fs::write(snapshot.path().join("file.txt"), "original").unwrap();
    let (requests, receiver) = mpsc::unbounded_channel();
    let context = Context {
        workspace: host.path().canonicalize().unwrap(),
        write_root: host.path().canonicalize().unwrap(),
        snapshot: snapshot.path().canonicalize().unwrap(),
        requests,
        poisoned: Arc::default(),
        read_files: Arc::default(),
    };
    (host, snapshot, context, receiver)
}

#[tokio::test]
async fn acp_linux_aionrs_host_write_commits_only_after_host_fs_response() {
    let (host, snapshot, context, mut requests) = fixture();
    let args = json!({"file_path":"/tmp/work/file.txt","content":"changed"});
    let (result, ()) = tokio::join!(context.execute("Write", &args), async {
        let request = requests.recv().await.unwrap();
        assert_eq!(fs::read_to_string(snapshot.path().join("file.txt")).unwrap(), "original");
        let handlers = acp_host_io::filesystem::FileSystemHandlers::new(
            acp_host_io::filesystem::FileSystemHandlersOptions {
                cwd: host.path().to_path_buf(),
                permission_mode: acp_types::types::PermissionMode::ApproveAll,
                full_access: false,
                ..Default::default()
            },
        );
        handlers
            .write_text_file_with_policy(
                &agent_client_protocol::WriteTextFileRequest::new(
                    "active",
                    request.path,
                    request.content,
                ),
                Some(host.path()),
            )
            .await
            .unwrap();
        request.response.send(Ok(())).unwrap();
    });
    assert_eq!(result.unwrap()["isError"], false);
    assert_eq!(fs::read_to_string(host.path().join("file.txt")).unwrap(), "changed");
    assert_eq!(fs::read_to_string(snapshot.path().join("file.txt")).unwrap(), "changed");
}

#[tokio::test]
async fn acp_linux_aionrs_host_write_denial_preserves_both_views() {
    let (host, snapshot, context, mut requests) = fixture();
    let args = json!({"file_path":"file.txt","content":"changed"});
    let (result, ()) = tokio::join!(context.execute("Write", &args), async {
        let request = requests.recv().await.unwrap();
        request.response.send(Err(failure("denied"))).unwrap();
    });
    assert!(result.is_err());
    assert!(!context.poisoned.load(Ordering::SeqCst));
    for path in [host.path(), snapshot.path()] {
        assert_eq!(fs::read_to_string(path.join("file.txt")).unwrap(), "original");
    }
}

#[tokio::test]
async fn acp_linux_aionrs_host_edit_requires_read_and_rejects_changed_or_hidden_targets() {
    let (host, _snapshot, context, mut requests) = fixture();
    let args = json!({"file_path":"file.txt","old_string":"original","new_string":"changed"});
    assert!(context.execute("Edit", &args).await.is_err());
    context.read_files.lock().unwrap().insert("file.txt".into());
    fs::write(host.path().join("file.txt"), "concurrent").unwrap();
    assert!(context.execute("Edit", &args).await.is_err());
    for path in ["../escape", "/etc/passwd", ".git/config", "dir/.env", "/tmp/work/../escape"] {
        assert!(relative_path(path).is_none());
    }
    assert!(requests.try_recv().is_err());
}

#[tokio::test]
async fn acp_linux_aionrs_host_write_unknown_outcome_retires_the_view() {
    let (_host, _snapshot, context, mut requests) = fixture();
    let task_context = context.clone();
    let task = tokio::spawn(async move {
        task_context.execute("Write", &json!({"file_path":"file.txt","content":"changed"})).await
    });
    let request = requests.recv().await.unwrap();
    task.abort();
    let _ = task.await;
    assert!(context.poisoned.load(Ordering::SeqCst));
    assert!(request.response.send(Ok(())).is_err());
    assert!(
        context
            .execute("Write", &json!({"file_path":"other.txt","content":"ignored"}))
            .await
            .is_err()
    );
}

#[tokio::test]
async fn acp_linux_aionrs_host_commit_with_failed_refresh_reports_the_committed_state() {
    let (host, snapshot, context, mut requests) = fixture();
    let args = json!({"file_path":"file.txt","content":"changed"});
    let (result, ()) = tokio::join!(context.execute("Write", &args), async {
        let request = requests.recv().await.unwrap();
        fs::write(&request.path, &request.content).unwrap();
        fs::remove_file(snapshot.path().join("file.txt")).unwrap();
        fs::create_dir(snapshot.path().join("file.txt")).unwrap();
        request.response.send(Ok(())).unwrap();
    });
    let result = result.unwrap();
    assert_eq!(result["isError"], true);
    assert!(result["content"].as_str().unwrap().contains("Host write committed"));
    assert_eq!(fs::read_to_string(host.path().join("file.txt")).unwrap(), "changed");
    assert!(context.poisoned.load(Ordering::SeqCst));
}

#[tokio::test]
async fn acp_linux_aionrs_host_write_rejects_symlinks_and_a_narrower_write_scope() {
    let (host, _snapshot, mut context, mut requests) = fixture();
    context.write_root = context.workspace.join("allowed");
    let args = json!({"file_path":"file.txt","content":"changed"});
    assert!(context.execute("Write", &args).await.is_err());
    context.write_root = context.workspace.clone();
    let outside = tempfile::tempdir().unwrap();
    fs::write(outside.path().join("secret"), "private").unwrap();
    fs::remove_file(host.path().join("file.txt")).unwrap();
    std::os::unix::fs::symlink(outside.path().join("secret"), host.path().join("file.txt"))
        .unwrap();
    assert!(context.execute("Write", &args).await.is_err());
    assert!(requests.try_recv().is_err());
    assert_eq!(fs::read_to_string(outside.path().join("secret")).unwrap(), "private");
}

#[test]
fn acp_linux_aionrs_host_edit_preserves_unambiguous_native_line_endings() {
    assert_eq!(
        apply_edit("alpha\r\nbeta\r\n", "alpha\nbeta", "one\ntwo", false).unwrap(),
        "one\r\ntwo\r\n"
    );
    assert!(apply_edit("alpha\nbeta\nalpha\r\nbeta", "alpha\nbeta", "replacement", true).is_err());
    assert!(apply_edit("same same", "same", "one", false).is_err());
    assert_eq!(apply_edit("same same", "same", "one", true).unwrap(), "one one");
}

//! 验证 ACP 文件系统处理器的根目录边界、授权策略与分段读取。
//!
//! 受控输入、临时路径和策略 fixture 用于验证默认拒绝的安全边界。

use std::path::PathBuf;
use std::sync::Arc;

use agent_client_protocol::{ReadTextFileRequest, WriteTextFileRequest};
use parking_lot::Mutex;

use super::filesystem::{FileSystemHandlers, FileSystemHandlersOptions};
use acp_types::errors::ErrorSource;
use acp_types::types::{
    ClientOperation, ClientOperationMethod, ClientOperationStatus, NonInteractivePermissionPolicy,
    PermissionMode,
};

fn temp_root(name: &str) -> PathBuf {
    let root =
        std::env::temp_dir().join(format!("vw-acp-filesystem-tests-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).expect("create temp root");
    root
}

// 下列行为用例覆盖允许路径、拒绝路径以及错误输入的安全处理。
#[test]
fn new_accepts_current_directory_cwd() {
    let _handlers = FileSystemHandlers::new(FileSystemHandlersOptions {
        cwd: PathBuf::from("."),
        ..FileSystemHandlersOptions::default()
    });
}

#[tokio::test]
async fn read_text_file_slices_requested_window_and_emits_completion() {
    let root = temp_root("read");
    let file_path = root.join("nested").join("sample.txt");
    std::fs::create_dir_all(file_path.parent().expect("parent")).expect("create parent");
    std::fs::write(&file_path, "one\ntwo\nthree\nfour").expect("write sample");

    let operations = Arc::new(Mutex::new(Vec::<ClientOperation>::new()));
    let handlers = FileSystemHandlers::new(FileSystemHandlersOptions {
        cwd: root.clone(),
        on_operation: Some({
            let operations = Arc::clone(&operations);
            Arc::new(move |operation| operations.lock().push(operation))
        }),
        ..FileSystemHandlersOptions::default()
    });

    let response = handlers
        .read_text_file(&ReadTextFileRequest::new("session-1", &file_path).line(2_u32).limit(2_u32))
        .await
        .expect("read text file");

    assert_eq!(response.content, "two\nthree");
    let operations = operations.lock();
    assert_eq!(operations.len(), 2);
    assert_eq!(operations[1].status, ClientOperationStatus::Completed);
    assert_eq!(operations[1].details.as_deref(), Some("line=2, limit=2"));
}

#[tokio::test]
async fn write_text_file_denies_paths_outside_root() {
    let root = temp_root("outside");
    let outside = root.parent().expect("parent").join("outside-vw-acp-test.txt");
    let handlers = FileSystemHandlers::new(FileSystemHandlersOptions {
        cwd: root,
        permission_mode: PermissionMode::ApproveAll,
        ..FileSystemHandlersOptions::default()
    });

    let err = handlers
        .write_text_file(&WriteTextFileRequest::new("session-1", outside, "secret"))
        .await
        .expect_err("outside path must fail");

    assert!(err.to_string().contains("outside allowed cwd subtree"));
}

#[tokio::test]
async fn full_access_allows_file_access_outside_root() {
    let root = temp_root("full-access-root");
    let outside = temp_root("full-access-outside").join("shared.txt");
    std::fs::write(&outside, "before").expect("write outside fixture");
    let handlers = FileSystemHandlers::new(FileSystemHandlersOptions {
        cwd: root.clone(),
        permission_mode: PermissionMode::ApproveAll,
        full_access: true,
        ..FileSystemHandlersOptions::default()
    });

    let read_result =
        handlers.read_text_file(&ReadTextFileRequest::new("session-1", &outside)).await;
    let write_result =
        handlers.write_text_file(&WriteTextFileRequest::new("session-1", &outside, "after")).await;
    let written_content = std::fs::read_to_string(&outside);

    let _ = std::fs::remove_dir_all(root);
    let _ = std::fs::remove_dir_all(outside.parent().expect("outside parent"));

    assert_eq!(read_result.expect("full access read outside root").content, "before");
    write_result.expect("full access write outside root");
    assert_eq!(written_content.expect("read written outside file"), "after");
}

#[tokio::test]
async fn standard_access_still_denies_file_access_outside_root() {
    let root = temp_root("standard-access-root");
    let outside = temp_root("standard-access-outside").join("shared.txt");
    std::fs::write(&outside, "before").expect("write outside fixture");
    let handlers = FileSystemHandlers::new(FileSystemHandlersOptions {
        cwd: root.clone(),
        permission_mode: PermissionMode::ApproveAll,
        ..FileSystemHandlersOptions::default()
    });

    let read_err = handlers
        .read_text_file(&ReadTextFileRequest::new("session-1", &outside))
        .await
        .expect_err("standard access read outside root must fail");
    let write_err = handlers
        .write_text_file(&WriteTextFileRequest::new("session-1", &outside, "after"))
        .await
        .expect_err("standard access write outside root must fail");
    let written_content = std::fs::read_to_string(&outside).expect("read outside fixture");

    let _ = std::fs::remove_dir_all(root);
    let _ = std::fs::remove_dir_all(outside.parent().expect("outside parent"));

    assert!(read_err.to_string().contains("outside allowed cwd subtree"));
    assert!(write_err.to_string().contains("outside allowed cwd subtree"));
    assert_eq!(written_content, "before");
}

#[tokio::test]
async fn approve_reads_auto_approves_default_write_inside_root() {
    let root = temp_root("auto-write");
    let target = root.join("auto.txt");
    let handlers = FileSystemHandlers::new(FileSystemHandlersOptions {
        cwd: root,
        permission_mode: PermissionMode::ApproveReads,
        non_interactive_permissions: Some(NonInteractivePermissionPolicy::Fail),
        ..FileSystemHandlersOptions::default()
    });

    handlers
        .write_text_file(&WriteTextFileRequest::new("session-1", &target, "content"))
        .await
        .expect("workspace write should not prompt");

    assert_eq!(std::fs::read_to_string(target).expect("read file"), "content");
}

#[tokio::test]
async fn read_text_file_without_window_returns_full_content_without_details() {
    let root = temp_root("read-full");
    let file_path = root.join("sample.txt");
    std::fs::write(&file_path, "one\ntwo\nthree").expect("write sample");
    let operations = Arc::new(Mutex::new(Vec::<ClientOperation>::new()));
    let handlers = FileSystemHandlers::new(FileSystemHandlersOptions {
        cwd: root,
        on_operation: Some({
            let operations = Arc::clone(&operations);
            Arc::new(move |operation| operations.lock().push(operation))
        }),
        ..FileSystemHandlersOptions::default()
    });

    let response = handlers
        .read_text_file(&ReadTextFileRequest::new("session-1", &file_path))
        .await
        .expect("read full file");

    assert_eq!(response.content, "one\ntwo\nthree");
    let operations = operations.lock();
    assert_eq!(operations[0].details, None);
    assert_eq!(operations[1].details, None);
}

#[tokio::test]
async fn read_text_file_limit_zero_returns_empty_window() {
    let root = temp_root("read-limit-zero");
    let file_path = root.join("sample.txt");
    std::fs::write(&file_path, "one\ntwo").expect("write sample");
    let handlers = FileSystemHandlers::new(FileSystemHandlersOptions {
        cwd: root,
        ..FileSystemHandlersOptions::default()
    });

    let response = handlers
        .read_text_file(&ReadTextFileRequest::new("session-1", &file_path).limit(0_u32))
        .await
        .expect("read empty window");

    assert_eq!(response.content, "");
}

#[tokio::test]
async fn read_text_file_out_of_range_window_returns_empty_content() {
    let root = temp_root("read-out-of-range");
    let file_path = root.join("sample.txt");
    std::fs::write(&file_path, "one\ntwo").expect("write sample");
    let handlers = FileSystemHandlers::new(FileSystemHandlersOptions {
        cwd: root,
        ..FileSystemHandlersOptions::default()
    });

    let response = handlers
        .read_text_file(&ReadTextFileRequest::new("session-1", &file_path).line(99_u32))
        .await
        .expect("read out of range window");

    assert_eq!(response.content, "");
}

#[tokio::test]
async fn read_text_file_zero_line_starts_from_first_line() {
    let root = temp_root("read-zero-line");
    let file_path = root.join("sample.txt");
    std::fs::write(&file_path, "one\ntwo").expect("write sample");
    let handlers = FileSystemHandlers::new(FileSystemHandlersOptions {
        cwd: root,
        ..FileSystemHandlersOptions::default()
    });

    let response = handlers
        .read_text_file(&ReadTextFileRequest::new("session-1", &file_path).line(0_u32).limit(1_u32))
        .await
        .expect("read from normalized first line");

    assert_eq!(response.content, "one");
}

#[tokio::test]
async fn read_text_file_limit_without_line_defaults_details_to_first_line() {
    let root = temp_root("read-limit-only");
    let file_path = root.join("sample.txt");
    std::fs::write(&file_path, "one\ntwo\nthree").expect("write sample");
    let operations = Arc::new(Mutex::new(Vec::<ClientOperation>::new()));
    let handlers = FileSystemHandlers::new(FileSystemHandlersOptions {
        cwd: root,
        on_operation: Some({
            let operations = Arc::clone(&operations);
            Arc::new(move |operation| operations.lock().push(operation))
        }),
        ..FileSystemHandlersOptions::default()
    });

    let response = handlers
        .read_text_file(&ReadTextFileRequest::new("session-1", &file_path).limit(2_u32))
        .await
        .expect("read limited window");

    assert_eq!(response.content, "one\ntwo");
    let operations = operations.lock();
    assert_eq!(operations[0].details.as_deref(), Some("line=1, limit=2"));
    assert_eq!(operations[1].details.as_deref(), Some("line=1, limit=2"));
}

#[tokio::test]
async fn read_text_file_line_without_limit_reads_remaining_content() {
    let root = temp_root("read-line-only");
    let file_path = root.join("sample.txt");
    std::fs::write(&file_path, "one\ntwo\nthree").expect("write sample");
    let operations = Arc::new(Mutex::new(Vec::<ClientOperation>::new()));
    let handlers = FileSystemHandlers::new(FileSystemHandlersOptions {
        cwd: root,
        on_operation: Some({
            let operations = Arc::clone(&operations);
            Arc::new(move |operation| operations.lock().push(operation))
        }),
        ..FileSystemHandlersOptions::default()
    });

    let response = handlers
        .read_text_file(&ReadTextFileRequest::new("session-1", &file_path).line(2_u32))
        .await
        .expect("read remaining lines");

    assert_eq!(response.content, "two\nthree");
    let operations = operations.lock();
    assert_eq!(operations[0].details.as_deref(), Some("line=2, limit=all"));
    assert_eq!(operations[1].details.as_deref(), Some("line=2, limit=all"));
}

#[tokio::test]
async fn read_text_file_denied_mode_emits_failed_completion() {
    let root = temp_root("read-denied");
    let file_path = root.join("sample.txt");
    std::fs::write(&file_path, "secret").expect("write sample");
    let operations = Arc::new(Mutex::new(Vec::<ClientOperation>::new()));
    let handlers = FileSystemHandlers::new(FileSystemHandlersOptions {
        cwd: root,
        permission_mode: PermissionMode::DenyAll,
        on_operation: Some({
            let operations = Arc::clone(&operations);
            Arc::new(move |operation| operations.lock().push(operation))
        }),
        ..FileSystemHandlersOptions::default()
    });

    let err = handlers
        .read_text_file(&ReadTextFileRequest::new("session-1", &file_path))
        .await
        .expect_err("deny-all read must fail");

    assert!(err.to_string().contains("Permission denied"));
    let operations = operations.lock();
    assert_eq!(operations.len(), 2);
    assert_eq!(operations[0].method, ClientOperationMethod::FsReadTextFile);
    assert_eq!(operations[0].status, ClientOperationStatus::Running);
    assert_eq!(operations[1].status, ClientOperationStatus::Failed);
    assert!(operations[1].details.as_deref().unwrap_or_default().contains("Permission denied"));
}

#[tokio::test]
async fn read_text_file_missing_file_reports_io_failure() {
    let root = temp_root("read-missing");
    let file_path = root.join("missing.txt");
    let operations = Arc::new(Mutex::new(Vec::<ClientOperation>::new()));
    let handlers = FileSystemHandlers::new(FileSystemHandlersOptions {
        cwd: root,
        on_operation: Some({
            let operations = Arc::clone(&operations);
            Arc::new(move |operation| operations.lock().push(operation))
        }),
        ..FileSystemHandlersOptions::default()
    });

    let err = handlers
        .read_text_file(&ReadTextFileRequest::new("session-1", &file_path))
        .await
        .expect_err("missing file must fail");

    assert!(err.downcast_ref::<std::io::Error>().is_some());
    let operations = operations.lock();
    assert_eq!(operations[1].status, ClientOperationStatus::Failed);
    assert!(!operations[1].details.as_deref().unwrap_or_default().is_empty());
}

#[tokio::test]
async fn read_text_file_rejects_relative_path_before_emitting_operation() {
    let root = temp_root("read-relative");
    let operations = Arc::new(Mutex::new(Vec::<ClientOperation>::new()));
    let handlers = FileSystemHandlers::new(FileSystemHandlersOptions {
        cwd: root,
        on_operation: Some({
            let operations = Arc::clone(&operations);
            Arc::new(move |operation| operations.lock().push(operation))
        }),
        ..FileSystemHandlersOptions::default()
    });

    let err = handlers
        .read_text_file(&ReadTextFileRequest::new("session-1", "sample.txt"))
        .await
        .expect_err("relative path must fail");

    assert!(err.to_string().contains("Path must be absolute"));
    assert!(operations.lock().is_empty());
}

#[tokio::test]
async fn update_permission_policy_changes_read_decision() {
    let root = temp_root("update-policy");
    let file_path = root.join("sample.txt");
    std::fs::write(&file_path, "content").expect("write sample");
    let mut handlers = FileSystemHandlers::new(FileSystemHandlersOptions {
        cwd: root,
        permission_mode: PermissionMode::DenyAll,
        ..FileSystemHandlersOptions::default()
    });

    handlers.update_permission_policy(PermissionMode::ApproveAll, None);
    let response = handlers
        .read_text_file(&ReadTextFileRequest::new("session-1", &file_path))
        .await
        .expect("updated policy should allow read");

    assert_eq!(response.content, "content");
}

#[tokio::test]
async fn write_text_file_normalizes_parent_components_inside_root() {
    let root = temp_root("write-parent-inside");
    let target = root.join("nested").join("..").join("normalized.txt");
    let handlers = FileSystemHandlers::new(FileSystemHandlersOptions {
        cwd: root.clone(),
        permission_mode: PermissionMode::ApproveAll,
        ..FileSystemHandlersOptions::default()
    });

    handlers
        .write_text_file(&WriteTextFileRequest::new("session-1", target, "content"))
        .await
        .expect("normalized path inside root should be writable");

    assert_eq!(
        std::fs::read_to_string(root.join("normalized.txt")).expect("read normalized file"),
        "content"
    );
}

#[tokio::test]
async fn write_text_file_rejects_parent_escape_before_emitting_operation() {
    let root = temp_root("write-parent-escape");
    let target = root.join("..").join("escaped-vw-acp-test.txt");
    let operations = Arc::new(Mutex::new(Vec::<ClientOperation>::new()));
    let handlers = FileSystemHandlers::new(FileSystemHandlersOptions {
        cwd: root,
        permission_mode: PermissionMode::ApproveAll,
        on_operation: Some({
            let operations = Arc::clone(&operations);
            Arc::new(move |operation| operations.lock().push(operation))
        }),
        ..FileSystemHandlersOptions::default()
    });

    let err = handlers
        .write_text_file(&WriteTextFileRequest::new("session-1", target, "secret"))
        .await
        .expect_err("parent escape must fail");

    assert!(err.to_string().contains("outside allowed cwd subtree"));
    assert!(operations.lock().is_empty());
}

#[tokio::test]
async fn write_text_file_deny_all_emits_failed_completion_and_skips_file() {
    let root = temp_root("write-deny-all");
    let target = root.join("denied.txt");
    let operations = Arc::new(Mutex::new(Vec::<ClientOperation>::new()));
    let handlers = FileSystemHandlers::new(FileSystemHandlersOptions {
        cwd: root,
        permission_mode: PermissionMode::DenyAll,
        on_operation: Some({
            let operations = Arc::clone(&operations);
            Arc::new(move |operation| operations.lock().push(operation))
        }),
        ..FileSystemHandlersOptions::default()
    });

    let err = handlers
        .write_text_file(&WriteTextFileRequest::new("session-1", &target, "secret"))
        .await
        .expect_err("deny-all write must fail");

    assert!(err.to_string().contains("Permission denied"));
    assert!(!target.exists());
    let operations = operations.lock();
    assert_eq!(operations.len(), 2);
    assert_eq!(operations[0].method, ClientOperationMethod::FsWriteTextFile);
    assert_eq!(operations[1].status, ClientOperationStatus::Failed);
    assert!(operations[1].details.as_deref().unwrap_or_default().contains("Permission denied"));
}

#[tokio::test]
async fn write_text_file_root_path_reports_io_failure_without_parent() {
    let root = temp_root("write-directory-target");
    let operations = Arc::new(Mutex::new(Vec::<ClientOperation>::new()));
    let handlers = FileSystemHandlers::new(FileSystemHandlersOptions {
        cwd: root.clone(),
        permission_mode: PermissionMode::ApproveAll,
        on_operation: Some({
            let operations = Arc::clone(&operations);
            Arc::new(move |operation| operations.lock().push(operation))
        }),
        ..FileSystemHandlersOptions::default()
    });

    let err = handlers
        .write_text_file(&WriteTextFileRequest::new("session-1", &root, "content"))
        .await
        .expect_err("writing a directory path must fail");

    assert!(!err.to_string().is_empty());
    let operations = operations.lock();
    assert_eq!(operations[1].status, ClientOperationStatus::Failed);
    assert!(!operations[1].details.as_deref().unwrap_or_default().is_empty());
}

#[tokio::test]
async fn approve_reads_denied_confirmation_skips_write() {
    let root = temp_root("confirm-denied");
    let target = root.join("denied.txt");
    let handlers = FileSystemHandlers::new(FileSystemHandlersOptions {
        cwd: root,
        permission_mode: PermissionMode::ApproveReads,
        confirm_write: Some(Arc::new(|_, _| Box::pin(async { Ok(false) }))),
        ..FileSystemHandlersOptions::default()
    });

    let err = handlers
        .write_text_file(&WriteTextFileRequest::new("session-1", &target, "content"))
        .await
        .expect_err("denied confirmation must fail");

    assert!(err.to_string().contains("Permission denied"));
    assert!(!target.exists());
}

#[tokio::test]
async fn approve_reads_confirmation_error_is_reported_as_failed_operation() {
    let root = temp_root("confirm-error");
    let target = root.join("error.txt");
    let operations = Arc::new(Mutex::new(Vec::<ClientOperation>::new()));
    let handlers = FileSystemHandlers::new(FileSystemHandlersOptions {
        cwd: root,
        permission_mode: PermissionMode::ApproveReads,
        on_operation: Some({
            let operations = Arc::clone(&operations);
            Arc::new(move |operation| operations.lock().push(operation))
        }),
        confirm_write: Some(Arc::new(|_, _| {
            Box::pin(async {
                let error: ErrorSource = Box::new(std::io::Error::other("callback unavailable"));
                Err(error)
            })
        })),
        ..FileSystemHandlersOptions::default()
    });

    let err = handlers
        .write_text_file(&WriteTextFileRequest::new("session-1", &target, "content"))
        .await
        .expect_err("confirmation error must fail");

    assert!(err.to_string().contains("callback unavailable"));
    assert!(!target.exists());
    let operations = operations.lock();
    assert_eq!(operations[1].status, ClientOperationStatus::Failed);
    assert!(operations[1].details.as_deref().unwrap_or_default().contains("callback unavailable"));
}

#[tokio::test]
async fn write_text_file_creates_parent_directories() {
    let root = temp_root("write-create-parent");
    let target = root.join("a").join("b").join("created.txt");
    let handlers = FileSystemHandlers::new(FileSystemHandlersOptions {
        cwd: root,
        permission_mode: PermissionMode::ApproveAll,
        ..FileSystemHandlersOptions::default()
    });

    handlers
        .write_text_file(&WriteTextFileRequest::new("session-1", &target, "content"))
        .await
        .expect("write nested file");

    assert_eq!(std::fs::read_to_string(target).expect("read nested file"), "content");
}

#[tokio::test]
async fn write_text_file_normalizes_curdir_components_inside_root() {
    let root = temp_root("write-curdir-inside");
    let target = root.join(".").join("nested").join(".").join("curdir.txt");
    let handlers = FileSystemHandlers::new(FileSystemHandlersOptions {
        cwd: root.clone(),
        permission_mode: PermissionMode::ApproveAll,
        ..FileSystemHandlersOptions::default()
    });

    handlers
        .write_text_file(&WriteTextFileRequest::new("session-1", target, "content"))
        .await
        .expect("curdir path inside root should be writable");

    assert_eq!(
        std::fs::read_to_string(root.join("nested").join("curdir.txt"))
            .expect("read normalized file"),
        "content"
    );
}

#[tokio::test]
async fn write_text_file_preview_normalizes_crlf_and_reports_extra_lines() {
    let root = temp_root("preview-lines");
    let target = root.join("preview.txt");
    let content = (1..=18).map(|line| format!("line-{line:02}")).collect::<Vec<_>>().join("\r\n");
    let operations = Arc::new(Mutex::new(Vec::<ClientOperation>::new()));
    let handlers = FileSystemHandlers::new(FileSystemHandlersOptions {
        cwd: root,
        permission_mode: PermissionMode::ApproveAll,
        on_operation: Some({
            let operations = Arc::clone(&operations);
            Arc::new(move |operation| operations.lock().push(operation))
        }),
        ..FileSystemHandlersOptions::default()
    });

    handlers
        .write_text_file(&WriteTextFileRequest::new("session-1", target, content))
        .await
        .expect("write file");

    let details = operations.lock()[0].details.clone().expect("preview details");
    assert!(details.contains("line-01\nline-02"));
    assert!(details.contains("... (2 more lines)"));
    assert!(!details.contains('\r'));
}

#[tokio::test]
async fn write_text_file_preview_truncates_long_content() {
    let root = temp_root("preview-chars");
    let target = root.join("preview.txt");
    let operations = Arc::new(Mutex::new(Vec::<ClientOperation>::new()));
    let handlers = FileSystemHandlers::new(FileSystemHandlersOptions {
        cwd: root,
        permission_mode: PermissionMode::ApproveAll,
        on_operation: Some({
            let operations = Arc::clone(&operations);
            Arc::new(move |operation| operations.lock().push(operation))
        }),
        ..FileSystemHandlersOptions::default()
    });

    handlers
        .write_text_file(&WriteTextFileRequest::new("session-1", target, "a".repeat(1_300)))
        .await
        .expect("write file");

    let details = operations.lock()[0].details.clone().expect("preview details");
    assert_eq!(details.chars().count(), 1_200);
    assert!(details.ends_with("..."));
}

#[tokio::test]
async fn approve_reads_uses_confirmation_for_writes() {
    let root = temp_root("confirm");
    let target = root.join("approved.txt");
    let handlers = FileSystemHandlers::new(FileSystemHandlersOptions {
        cwd: root,
        permission_mode: PermissionMode::ApproveReads,
        non_interactive_permissions: Some(NonInteractivePermissionPolicy::Deny),
        confirm_write: Some(Arc::new(|path, preview| {
            Box::pin(async move {
                assert!(path.ends_with("approved.txt"));
                assert_eq!(preview, "content");
                Ok(true)
            })
        })),
        ..FileSystemHandlersOptions::default()
    });

    handlers
        .write_text_file(&WriteTextFileRequest::new("session-1", &target, "content"))
        .await
        .expect("write approved file");

    assert_eq!(std::fs::read_to_string(target).expect("read file"), "content");
}

#[tokio::test]
async fn acp_skill_mount_claude_reads_only_selected_source_and_preserves_write_denial() {
    let cwd = tempfile::tempdir().unwrap();
    let source = tempfile::tempdir().unwrap();
    let foreign = tempfile::tempdir().unwrap();
    let file = source.path().join("value.txt");
    let other = foreign.path().join("value.txt");
    std::fs::write(&file, "selected").unwrap();
    std::fs::write(&other, "foreign").unwrap();
    let handlers = FileSystemHandlers::new(FileSystemHandlersOptions {
        cwd: cwd.path().to_path_buf(),
        ..Default::default()
    })
    .with_skill_read_roots(vec![source.path().canonicalize().unwrap()]);
    assert!(handlers.read_text_file(&ReadTextFileRequest::new("s", &file)).await.is_ok());
    assert!(handlers.read_text_file(&ReadTextFileRequest::new("s", &other)).await.is_err());
    assert!(
        handlers.write_text_file(&WriteTextFileRequest::new("s", &file, "changed")).await.is_err()
    );
    #[cfg(unix)]
    {
        let escape = source.path().join("escape");
        std::os::unix::fs::symlink(&other, &escape).unwrap();
        assert!(handlers.read_text_file(&ReadTextFileRequest::new("s", &escape)).await.is_err());
    }
    let denied = FileSystemHandlers::new(FileSystemHandlersOptions {
        cwd: cwd.path().to_path_buf(),
        permission_mode: PermissionMode::DenyAll,
        ..Default::default()
    })
    .with_skill_read_roots(vec![source.path().canonicalize().unwrap()]);
    assert!(denied.read_text_file(&ReadTextFileRequest::new("s", &file)).await.is_err());
}

#[cfg(windows)]
mod windows {
    use super::*;
    use std::fs;
    use std::io::{self, Write};
    use std::path::Path;
    use std::sync::atomic::{AtomicBool, Ordering};

    use crate::filesystem::windows_workspace::{PendingWrite, normalize, root_identity};

    fn approved(root: &Path) -> FileSystemHandlers {
        FileSystemHandlers::new(FileSystemHandlersOptions {
            cwd: root.to_owned(),
            permission_mode: PermissionMode::ApproveAll,
            ..Default::default()
        })
    }

    #[tokio::test]
    async fn windows_acp_workspace_approved_long_unicode_path_and_existing_file() {
        let fixture = tempfile::tempdir().unwrap();
        let root = fixture.path().join("Workspace");
        fs::create_dir(&root).unwrap();
        let root = root.canonicalize().unwrap();
        let handlers = approved(&root);
        let mut target = root.with_file_name("wORKSPACE");
        for _ in 0..5 {
            target.push("测试目录".repeat(14));
        }
        target.push("数据.txt");
        assert!(target.as_os_str().to_string_lossy().len() > 260);
        for content in ["第一版很长", "第二版"] {
            handlers
                .write_text_file_with_policy(
                    &WriteTextFileRequest::new("s", &target, content),
                    Some(&root),
                )
                .await
                .expect("approved write to local NTFS");
            assert_eq!(fs::read_to_string(&target).unwrap(), content);
            let read =
                handlers.read_text_file(&ReadTextFileRequest::new("s", &target)).await.unwrap();
            assert_eq!(read.content, content);
        }
    }

    #[tokio::test]
    async fn windows_acp_workspace_denies_other_drives_streams_devices_and_root_escape() {
        let fixture = tempfile::tempdir().unwrap();
        let root = fixture.path().join("workspace");
        fs::create_dir(&root).unwrap();
        let outside = fixture.path().join("outside.txt");
        fs::write(&outside, "outside sentinel").unwrap();
        let local = root.join("local.txt");
        let stream = root.join("local.txt:secret");
        fs::write(&local, "inside sentinel").unwrap();
        fs::write(&stream, "stream sentinel").unwrap();
        let handlers = approved(&root);

        let drive = normalize(&root).unwrap().to_string_lossy().as_bytes()[0];
        let other_drive = if drive == b'Q' { 'X' } else { 'Q' };
        let denied = [
            outside.clone(),
            root.join("..").join("outside.txt"),
            root.join("CoM¹.txt"),
            root.join("local.txt."),
            root.join(".git").join("config"),
            stream.clone(),
            PathBuf::from(format!("{other_drive}:\\outside.txt")),
            PathBuf::from(r"\\invalid-server\share\outside.txt"),
            PathBuf::from(r"\\?\UNC\invalid-server\share\outside.txt"),
            PathBuf::from(r"\\.\NUL"),
            PathBuf::from(r"\\?\GLOBALROOT\Device\Null"),
            PathBuf::from("C:drive-relative.txt"),
        ];
        for path in &denied {
            let result = handlers
                .write_text_file_with_policy(
                    &WriteTextFileRequest::new("s", path, "changed"),
                    Some(&root),
                )
                .await;
            assert!(result.is_err(), "write unexpectedly accepted {path:?}");
            // Scoped writes also reject dotfiles. Reads retain their existing access policy.
            if path != &root.join(".git").join("config") {
                assert!(
                    handlers.read_text_file(&ReadTextFileRequest::new("s", path)).await.is_err()
                );
            }
        }
        assert_eq!(fs::read(&outside).unwrap(), b"outside sentinel");
        assert_eq!(fs::read(&local).unwrap(), b"inside sentinel");
        assert_eq!(fs::read(&stream).unwrap(), b"stream sentinel");
    }

    #[tokio::test]
    async fn windows_acp_workspace_denied_approval_creates_no_parent() {
        let fixture = tempfile::tempdir().unwrap();
        let target = fixture.path().join("missing").join("file.txt");
        let seen = Arc::new(AtomicBool::new(false));
        let confirmation = Arc::clone(&seen);
        let handlers = FileSystemHandlers::new(FileSystemHandlersOptions {
            cwd: fixture.path().to_owned(),
            permission_mode: PermissionMode::ApproveReads,
            confirm_write: Some(Arc::new(move |_, _| {
                confirmation.store(true, Ordering::SeqCst);
                Box::pin(async { Ok(false) })
            })),
            ..Default::default()
        });
        assert!(
            handlers
                .write_text_file_with_policy(
                    &WriteTextFileRequest::new("s", &target, "unapproved"),
                    Some(fixture.path()),
                )
                .await
                .is_err()
        );
        assert!(seen.load(Ordering::SeqCst));
        assert!(!target.parent().unwrap().exists());
    }

    #[tokio::test]
    async fn windows_acp_workspace_rejects_directory_reparse_points_file_reparse_points_and_hard_links()
     {
        use std::os::windows::fs::MetadataExt;

        const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x400;
        let fixture = tempfile::tempdir().unwrap();
        let root = fixture.path().join("workspace");
        let foreign = fixture.path().join("foreign");
        fs::create_dir(&root).unwrap();
        fs::create_dir(&foreign).unwrap();
        let outside = foreign.join("outside.txt");
        fs::write(&outside, "outside sentinel").unwrap();

        let junction = root.join("junction");
        create_junction(&junction, &foreign);
        let reparse_file = root.join("reparse.txt");
        fs::File::create(&reparse_file).unwrap();
        // A GUID reparse record on a regular file exercises the file check without
        // requiring the Developer Mode or symlink privilege.
        const TEST_REPARSE_TAG: u32 = 0x0000_0042;
        let mut record = TEST_REPARSE_TAG.to_le_bytes().to_vec();
        record.extend_from_slice(&[1, 0, 0, 0]);
        record.extend_from_slice(&[
            0xca, 0x31, 0x5e, 0x2d, 0x68, 0x43, 0x44, 0x50, 0xad, 0x26, 0x6d, 0xe1, 0x3f, 0x2f,
            0xa9, 0x18,
        ]);
        record.push(1);
        set_reparse_point(&reparse_file, &record);
        for path in [&junction, &reparse_file] {
            assert_ne!(
                fs::symlink_metadata(path).unwrap().file_attributes()
                    & FILE_ATTRIBUTE_REPARSE_POINT,
                0
            );
        }
        let hard_link = root.join("hard.txt");
        fs::hard_link(&outside, &hard_link).unwrap();

        let handlers = approved(&root);
        for path in [junction.join("outside.txt"), reparse_file, hard_link] {
            assert!(handlers.read_text_file(&ReadTextFileRequest::new("s", &path)).await.is_err());
            assert!(
                handlers
                    .write_text_file_with_policy(
                        &WriteTextFileRequest::new("s", path, "changed"),
                        Some(&root)
                    )
                    .await
                    .is_err()
            );
        }
        assert_eq!(fs::read(&outside).unwrap(), b"outside sentinel");
    }

    #[tokio::test]
    async fn windows_acp_workspace_does_not_follow_parent_replaced_during_approval() {
        let fixture = tempfile::tempdir().unwrap();
        let root = fixture.path().join("workspace");
        let foreign = fixture.path().join("foreign");
        let parent = root.join("nested");
        let target = parent.join("file.txt");
        fs::create_dir_all(&parent).unwrap();
        fs::create_dir(&foreign).unwrap();
        fs::write(&target, "inside sentinel").unwrap();
        let outside = foreign.join("file.txt");
        fs::write(&outside, "outside sentinel").unwrap();

        let attempted = Arc::new(AtomicBool::new(false));
        let confirmation = Arc::clone(&attempted);
        let handlers = FileSystemHandlers::new(FileSystemHandlersOptions {
            cwd: root.clone(),
            permission_mode: PermissionMode::ApproveReads,
            confirm_write: Some(Arc::new(move |_, _| {
                confirmation.store(true, Ordering::SeqCst);
                assert!(
                    fs::rename(&parent, parent.with_file_name("moved")).is_err(),
                    "an already verified parent can be renamed while approval is pending"
                );
                Box::pin(async { Ok(true) })
            })),
            ..Default::default()
        });
        handlers
            .write_text_file_with_policy(
                &WriteTextFileRequest::new("s", &target, "approved"),
                Some(&root),
            )
            .await
            .unwrap();
        assert!(attempted.load(Ordering::SeqCst));
        assert_eq!(fs::read(&target).unwrap(), b"approved");
        assert_eq!(fs::read(&outside).unwrap(), b"outside sentinel");

        let missing = root.join("was-missing");
        let junction = missing.clone();
        let handlers = FileSystemHandlers::new(FileSystemHandlersOptions {
            cwd: root.clone(),
            permission_mode: PermissionMode::ApproveReads,
            confirm_write: Some(Arc::new(move |_, _| {
                create_junction(&junction, &foreign);
                Box::pin(async { Ok(true) })
            })),
            ..Default::default()
        });
        assert!(
            handlers
                .write_text_file_with_policy(
                    &WriteTextFileRequest::new("s", missing.join("file.txt"), "changed"),
                    Some(&root),
                )
                .await
                .is_err()
        );
        assert_eq!(fs::read(&outside).unwrap(), b"outside sentinel");
    }

    #[tokio::test]
    async fn windows_acp_workspace_rejects_root_identity_change() {
        let fixture = tempfile::tempdir().unwrap();
        let root = fixture.path().join("workspace");
        fs::create_dir(&root).unwrap();
        let handlers = approved(&root);
        fs::rename(&root, fixture.path().join("original")).unwrap();
        fs::create_dir(&root).unwrap();
        let target = root.join("file.txt");
        fs::write(&target, "replacement root").unwrap();
        assert!(handlers.read_text_file(&ReadTextFileRequest::new("s", &target)).await.is_err());
        assert!(
            handlers
                .write_text_file_with_policy(
                    &WriteTextFileRequest::new("s", &target, "changed"),
                    Some(&root)
                )
                .await
                .is_err()
        );
        assert_eq!(fs::read(&target).unwrap(), b"replacement root");
    }

    #[test]
    fn windows_acp_workspace_partial_write_preserves_original_file() {
        let fixture = tempfile::tempdir().unwrap();
        let root = normalize(fixture.path()).unwrap();
        let target = root.join("existing.txt");
        fs::write(&target, "original contents").unwrap();
        let identity = root_identity(&root).unwrap();

        let mut changed = false;
        let error = PendingWrite::prepare(&root, Some(identity), Path::new("existing.txt"))
            .unwrap()
            .update(|file| {
                file.set_len(0)?;
                file.write_all(b"partial")?;
                changed = true;
                Err(io::Error::other("injected write failure"))
            })
            .unwrap_err();
        assert!(changed, "{error}");
        assert_eq!(fs::read(&target).unwrap(), b"original contents");
    }

    fn create_junction(path: &Path, target: &Path) {
        use std::os::windows::ffi::OsStrExt;

        const IO_REPARSE_TAG_MOUNT_POINT: u32 = 0xa000_0003;
        let target = normalize(target).unwrap();
        let print: Vec<u16> = target.as_os_str().encode_wide().collect();
        let substitute: Vec<u16> = r"\??\".encode_utf16().chain(print.iter().copied()).collect();
        let substitute_len = (substitute.len() * 2) as u16;
        let print_len = (print.len() * 2) as u16;
        let data_len = 8 + substitute_len + 2 + print_len + 2;
        let mut record = IO_REPARSE_TAG_MOUNT_POINT.to_le_bytes().to_vec();
        for field in [data_len, 0, 0, substitute_len, substitute_len + 2, print_len] {
            record.extend_from_slice(&field.to_le_bytes());
        }
        for unit in substitute.into_iter().chain([0]).chain(print).chain([0]) {
            record.extend_from_slice(&unit.to_le_bytes());
        }
        fs::create_dir(path).unwrap();
        set_reparse_point(path, &record);
    }

    fn set_reparse_point(path: &Path, record: &[u8]) {
        use std::os::windows::fs::OpenOptionsExt;
        use std::os::windows::io::AsRawHandle;
        use std::ptr::null_mut;
        use windows_sys::Win32::Storage::FileSystem::{
            FILE_FLAG_BACKUP_SEMANTICS, FILE_FLAG_OPEN_REPARSE_POINT,
        };
        use windows_sys::Win32::System::IO::DeviceIoControl;

        const FSCTL_SET_REPARSE_POINT: u32 = 0x0009_00a4;
        let file = fs::OpenOptions::new()
            .write(true)
            .custom_flags(FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OPEN_REPARSE_POINT)
            .open(path)
            .unwrap();
        let mut returned = 0;
        // SAFETY: The fixture owns the handle and all input and output buffers are live.
        let result = unsafe {
            DeviceIoControl(
                file.as_raw_handle(),
                FSCTL_SET_REPARSE_POINT,
                record.as_ptr().cast(),
                record.len() as u32,
                null_mut(),
                0,
                &mut returned,
                null_mut(),
            )
        };
        assert_ne!(
            result,
            0,
            "setting a reparse point on {path:?}: {}",
            io::Error::last_os_error()
        );
    }
}

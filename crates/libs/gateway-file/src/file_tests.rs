use super::*;
use agent_project as project;

#[test]
fn router_builds_with_unit_state() {
    let _ = router::<(), crate::file::file_tests::TestHost>();
}

#[test]
fn file_write_body_defaults_create_if_missing_to_false() {
    let body: FileWriteBody = serde_json::from_value(serde_json::json!({
        "path": "notes/todo.md",
        "content": "hello"
    }))
    .expect("valid body");

    assert_eq!(body.path, "notes/todo.md");
    assert_eq!(body.content, "hello");
    assert!(!body.create_if_missing);
}

#[test]
fn response_types_serialize_stable_json_fields() {
    let read = serde_json::to_value(FileReadBodyResponse {
        root_directory: "/workspace".to_string(),
        path: "notes/todo.md".to_string(),
        content: "hello".to_string(),
    })
    .expect("serialize read response");
    assert_eq!(
        read,
        serde_json::json!({
            "root_directory": "/workspace",
            "path": "notes/todo.md",
            "content": "hello"
        })
    );

    let write = serde_json::to_value(FileWriteBodyResponse {
        ok: true,
        root_directory: "/workspace".to_string(),
        path: "notes/todo.md".to_string(),
        bytes_written: 5,
    })
    .expect("serialize write response");
    assert_eq!(write["ok"], true);
    assert_eq!(write["bytes_written"], 5);

    let ripgrep_match = serde_json::to_value(RipgrepMatch {
        path: "src/main.rs".to_string(),
        line_number: 7,
        line: "needle".to_string(),
        start: 1,
        end: 4,
    })
    .expect("serialize ripgrep match");
    assert_eq!(ripgrep_match["lineNumber"], 7);
    assert!(ripgrep_match.get("line_number").is_none());
}

#[test]
fn resolve_workspace_path_rejects_absolute_path_outside_root() {
    let root = std::path::PathBuf::from("/tmp/vibewindow-root");
    let result = resolve_workspace_path(&root, "/etc/passwd");

    assert!(result.is_err());
}

#[test]
fn find_file_query_defaults_are_optional() {
    let query: FindFileQuery = serde_json::from_value(serde_json::json!({
        "query": "main"
    }))
    .expect("valid query");

    assert_eq!(query.query, "main");
    assert!(query.directory.is_none());
    assert!(query.dirs.is_none());
    assert!(query.r#type.is_none());
    assert!(query.limit.is_none());
}

#[test]
fn create_workspace_entry_preserves_existing_files_and_creates_empty_directories() {
    let temp = tempfile::tempdir().expect("workspace");
    let root = temp.path();
    create_workspace_entry(root, Path::new("目录"), FileNodeKind::Directory).unwrap();
    assert_eq!(std::fs::read_dir(root.join("目录")).unwrap().count(), 0);

    let relative = Path::new("目录/新建.txt");
    create_workspace_entry(root, relative, FileNodeKind::File).unwrap();
    assert_eq!(std::fs::metadata(root.join(relative)).unwrap().len(), 0);
    std::fs::write(root.join(relative), "keep").unwrap();
    assert!(create_workspace_entry(root, relative, FileNodeKind::File).is_err());
    assert!(create_workspace_entry(root, relative, FileNodeKind::Directory).is_err());
    assert_eq!(std::fs::read_to_string(root.join(relative)).unwrap(), "keep");
}

#[test]
fn create_workspace_entry_rejects_missing_parents_and_traversal() {
    let temp = tempfile::tempdir().expect("workspace");
    let root = temp.path();
    assert!(create_workspace_entry(root, Path::new("missing/a.txt"), FileNodeKind::File).is_err());
    assert!(create_workspace_entry(root, Path::new("../a.txt"), FileNodeKind::File).is_err());
    assert_eq!(std::fs::read_dir(root).unwrap().count(), 0);
}

#[cfg(unix)]
#[test]
fn create_workspace_entry_rejects_links_outside_the_workspace() {
    let root = tempfile::tempdir().expect("workspace");
    let outside = tempfile::tempdir().expect("outside");
    std::os::unix::fs::symlink(outside.path(), root.path().join("outside")).unwrap();
    assert!(
        create_workspace_entry(root.path(), Path::new("outside/a.txt"), FileNodeKind::File)
            .is_err()
    );
    assert!(!outside.path().join("a.txt").exists());
}

#[test]
fn contains_path_handles_existing_and_future_children() {
    let temp = tempfile::tempdir().expect("temp dir");
    let child = temp.path().join("child.txt");
    std::fs::write(&child, "child").expect("child");

    assert!(contains_path(temp.path(), &child));
    assert!(contains_path(temp.path(), &temp.path().join("future.txt")));
    assert!(!contains_path(temp.path(), &temp.path().join("../outside.txt")));
}

#[test]
fn contains_path_accepts_future_child_below_missing_parent() {
    let temp = tempfile::tempdir().expect("temp dir");
    let future_child = temp.path().join("missing/nested.txt");

    assert!(!future_child.parent().expect("future parent").exists());
    assert!(contains_path(temp.path(), &future_child));
}

#[test]
fn resolve_agent_workspace_root_uses_env_and_agent_suffix() {
    let temp = tempfile::tempdir().expect("temp dir");
    let previous = std::env::var_os("VIBEWINDOW_WORKSPACE");
    unsafe {
        std::env::set_var("VIBEWINDOW_WORKSPACE", temp.path());
    }

    assert_eq!(
        resolve_agent_workspace_root(Some("main")),
        Some(temp.path().to_string_lossy().to_string())
    );
    assert_eq!(
        resolve_agent_workspace_root(Some("worker")),
        Some(format!("{}-worker", temp.path().to_string_lossy()))
    );

    unsafe {
        match previous {
            Some(value) => std::env::set_var("VIBEWINDOW_WORKSPACE", value),
            None => std::env::remove_var("VIBEWINDOW_WORKSPACE"),
        }
    }
}

#[test]
fn decode_worktree_directory_decodes_url_safe_base64() {
    let encoded = base64::engine::general_purpose::URL_SAFE_NO_PAD.encode("/tmp/worktree");

    assert_eq!(decode_worktree_directory(&encoded).expect("decoded"), "/tmp/worktree");
    assert!(decode_worktree_directory("%%%").is_err());
}

#[test]
fn decode_worktree_directory_rejects_non_utf8_payload() {
    let encoded = base64::engine::general_purpose::URL_SAFE_NO_PAD.encode([0xff, 0xfe]);
    let error = decode_worktree_directory(&encoded).expect_err("non-UTF-8 path should fail");

    assert_eq!(error.status, axum::http::StatusCode::NOT_FOUND);
    assert_eq!(error.message, "worktree not found");
}

#[test]
fn resolve_workspace_path_accepts_normal_child() {
    let temp = tempfile::tempdir().expect("temp dir");
    let root = temp.path().canonicalize().expect("canonical temp dir");

    assert_eq!(
        resolve_workspace_path(&root, "nested/file.txt").expect("workspace child"),
        root.join("nested/file.txt")
    );
}

#[cfg(unix)]
#[test]
fn resolve_workspace_path_rejects_existing_and_future_symlink_escapes() {
    let root_dir = tempfile::tempdir().expect("root temp dir");
    let outside_dir = tempfile::tempdir().expect("outside temp dir");
    let root = root_dir.path().canonicalize().expect("canonical root");
    let outside = outside_dir.path().canonicalize().expect("canonical outside");
    std::fs::write(outside.join("secret.txt"), "secret").expect("outside file");
    std::os::unix::fs::symlink(&outside, root.join("escape")).expect("directory symlink");

    assert!(resolve_workspace_path(&root, "escape/secret.txt").is_err());
    assert!(resolve_workspace_path(&root, "escape/future.txt").is_err());
}

#[test]
fn remove_existing_path_requires_recursive_for_directories() {
    let temp = tempfile::tempdir().expect("temp dir");
    let file = temp.path().join("file.txt");
    let dir = temp.path().join("dir");
    std::fs::write(&file, "file").expect("file");
    std::fs::create_dir(&dir).expect("dir");

    assert!(remove_existing_path(&temp.path().join("missing.txt"), false).is_err());
    assert!(remove_existing_path(&dir, false).is_err());
    remove_existing_path(&file, false).expect("remove file");
    remove_existing_path(&dir, true).expect("remove dir");
    assert!(!file.exists());
    assert!(!dir.exists());
}

#[cfg(unix)]
#[test]
fn remove_existing_path_removes_symlink_without_deleting_target() {
    let temp = tempfile::tempdir().expect("temp dir");
    let target = temp.path().join("target.txt");
    let link = temp.path().join("link.txt");
    std::fs::write(&target, "target").expect("target file");
    std::os::unix::fs::symlink(&target, &link).expect("file symlink");

    remove_existing_path(&link, false).expect("remove symlink");

    assert!(!link.exists());
    assert_eq!(std::fs::read_to_string(target).expect("target remains"), "target");
}

#[test]
fn copy_path_recursive_copies_files_and_directories() {
    let temp = tempfile::tempdir().expect("temp dir");
    let source = temp.path().join("source");
    let dest = temp.path().join("dest");
    let source_file = temp.path().join("source.txt");
    let dest_file = temp.path().join("file-dest/nested/source.txt");
    let blocked_parent = temp.path().join("blocked-parent");
    std::fs::create_dir_all(source.join("nested")).expect("nested");
    std::fs::write(source.join("nested/file.txt"), "hello").expect("source file");
    std::fs::write(&source_file, "single").expect("single source file");
    std::fs::write(&blocked_parent, "blocked").expect("blocked parent");

    copy_path_recursive(&source, &dest).expect("copy dir");
    copy_path_recursive(&source_file, &dest_file).expect("copy file");
    assert!(copy_path_recursive(&source_file, &blocked_parent.join("child.txt")).is_err());

    assert_eq!(std::fs::read_to_string(dest.join("nested/file.txt")).expect("dest file"), "hello");
    assert_eq!(std::fs::read_to_string(dest_file).expect("dest file"), "single");
}

#[test]
fn copy_path_recursive_reports_missing_source() {
    let temp = tempfile::tempdir().expect("temp dir");
    let missing = temp.path().join("missing.txt");
    let destination = temp.path().join("destination.txt");

    let error =
        copy_path_recursive(&missing, &destination).expect_err("missing source should fail");

    assert_eq!(error.status, axum::http::StatusCode::BAD_REQUEST);
    assert!(!destination.exists());
}

#[tokio::test]
async fn file_read_and_write_v1_round_trip_with_directory_body() {
    let temp = tempfile::tempdir().expect("temp dir");
    let root = temp.path().canonicalize().expect("canonical temp dir");
    let headers = axum::http::HeaderMap::new();

    let missing = file_read_v1::<crate::file::file_tests::TestHost>(
        headers.clone(),
        Json(FileReadBody {
            directory: Some(root.to_string_lossy().to_string()),
            agent_key: None,
            path: "notes/todo.md".to_string(),
        }),
    )
    .await
    .expect("missing file reads empty")
    .0;
    assert_eq!(missing.content, "");

    let written = file_write_v1::<crate::file::file_tests::TestHost>(
        headers.clone(),
        Json(FileWriteBody {
            directory: Some(root.to_string_lossy().to_string()),
            agent_key: None,
            path: "notes/todo.md".to_string(),
            content: "hello".to_string(),
            create_if_missing: true,
        }),
    )
    .await
    .expect("write file")
    .0;
    assert!(written.ok);
    assert_eq!(written.bytes_written, 5);

    let read = file_read_v1::<crate::file::file_tests::TestHost>(
        headers,
        Json(FileReadBody {
            directory: Some(root.to_string_lossy().to_string()),
            agent_key: None,
            path: "notes/todo.md".to_string(),
        }),
    )
    .await
    .expect("read file")
    .0;
    assert_eq!(read.content, "hello");
}

#[tokio::test]
async fn file_read_and_write_v1_reject_escape_and_missing_write_target() {
    let temp = tempfile::tempdir().expect("temp dir");
    let root = temp.path().canonicalize().expect("canonical temp dir");
    std::fs::create_dir(root.join("dir")).expect("dir");
    let headers = axum::http::HeaderMap::new();

    let escape = file_read_v1::<crate::file::file_tests::TestHost>(
        headers.clone(),
        Json(FileReadBody {
            directory: Some(root.to_string_lossy().to_string()),
            agent_key: None,
            path: "../outside.txt".to_string(),
        }),
    )
    .await
    .expect_err("escape path should fail");
    assert_eq!(escape.status, axum::http::StatusCode::BAD_REQUEST);
    assert_eq!(escape.message, "path escapes workspace root");

    let dir_read = file_read_v1::<crate::file::file_tests::TestHost>(
        headers.clone(),
        Json(FileReadBody {
            directory: Some(root.to_string_lossy().to_string()),
            agent_key: None,
            path: "dir".to_string(),
        }),
    )
    .await
    .expect_err("directory read should fail");
    assert_eq!(dir_read.status, axum::http::StatusCode::BAD_REQUEST);

    let write_escape = file_write_v1::<crate::file::file_tests::TestHost>(
        headers.clone(),
        Json(FileWriteBody {
            directory: Some(root.to_string_lossy().to_string()),
            agent_key: None,
            path: "../outside.txt".to_string(),
            content: "content".to_string(),
            create_if_missing: true,
        }),
    )
    .await
    .expect_err("escape write should fail");
    assert_eq!(write_escape.message, "path escapes workspace root");

    let missing = file_write_v1::<crate::file::file_tests::TestHost>(
        headers,
        Json(FileWriteBody {
            directory: Some(root.to_string_lossy().to_string()),
            agent_key: None,
            path: "missing.txt".to_string(),
            content: "content".to_string(),
            create_if_missing: false,
        }),
    )
    .await
    .expect_err("missing write target should fail");
    assert_eq!(missing.status, axum::http::StatusCode::BAD_REQUEST);
    assert_eq!(missing.message, "file not found: missing.txt");
}

#[tokio::test]
async fn file_write_v1_overwrites_existing_file_and_counts_utf8_bytes() {
    let temp = tempfile::tempdir().expect("temp dir");
    let root = temp.path().canonicalize().expect("canonical temp dir");
    std::fs::write(root.join("notes.txt"), "old").expect("existing file");

    let response = file_write_v1::<crate::file::file_tests::TestHost>(
        axum::http::HeaderMap::new(),
        Json(FileWriteBody {
            directory: Some(root.to_string_lossy().to_string()),
            agent_key: None,
            path: "notes.txt".to_string(),
            content: "你好".to_string(),
            create_if_missing: false,
        }),
    )
    .await
    .expect("overwrite existing file")
    .0;

    assert!(response.ok);
    assert_eq!(response.root_directory, root.to_string_lossy().to_string());
    assert_eq!(response.path, "notes.txt");
    assert_eq!(response.bytes_written, 6);
    assert_eq!(std::fs::read_to_string(root.join("notes.txt")).expect("written file"), "你好");
}

#[tokio::test]
async fn file_replace_v1_preserves_external_changes_and_original_encoding() {
    let temp = tempfile::tempdir().expect("temp dir");
    let root = temp.path().canonicalize().expect("canonical temp dir");
    let target = root.join("notes.txt");
    std::fs::write(&target, "old\r\n").expect("existing file");

    let replace = |expected: &str| {
        file_replace_v1::<TestHost>(
            HeaderMap::new(),
            Json(FileReplaceBody {
                directory: root.to_string_lossy().into_owned(),
                path: "notes.txt".into(),
                expected: expected.into(),
                content: "new\r\n".into(),
            }),
        )
    };
    assert!(replace("old\n").await.is_err());
    assert_eq!(std::fs::read(&target).expect("unchanged file"), b"old\r\n");
    assert!(replace("old\r\n").await.is_ok());
    assert_eq!(std::fs::read(&target).expect("saved file"), b"new\r\n");

    let utf8_bom = b"\xef\xbb\xbfold\n";
    std::fs::write(&target, utf8_bom).expect("file with BOM");
    assert!(replace("old\n").await.is_err());
    assert_eq!(std::fs::read(&target).expect("unchanged file"), utf8_bom);
}

#[tokio::test]
async fn file_write_v1_reports_parent_directory_creation_error() {
    let temp = tempfile::tempdir().expect("temp dir");
    let root = temp.path().canonicalize().expect("canonical temp dir");
    std::fs::write(root.join("blocked"), "blocked").expect("blocked file");

    let err = file_write_v1::<crate::file::file_tests::TestHost>(
        axum::http::HeaderMap::new(),
        Json(FileWriteBody {
            directory: Some(root.to_string_lossy().to_string()),
            agent_key: None,
            path: "blocked/child.txt".to_string(),
            content: "content".to_string(),
            create_if_missing: true,
        }),
    )
    .await
    .expect_err("blocked parent should fail");

    assert_eq!(err.status, axum::http::StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn file_find_text_lists_reads_and_statuses_directory() {
    let temp = tempfile::tempdir().expect("temp dir");
    let root = temp.path().canonicalize().expect("canonical temp dir");
    std::fs::create_dir(root.join("src")).expect("src dir");
    std::fs::write(root.join("src/main.rs"), "fn main() {\n    println!(\"needle needle\");\n}\n")
        .expect("source file");
    std::fs::write(root.join("README.md"), "needle readme\n").expect("readme");
    std::fs::create_dir(root.join(".git")).expect("git dir");
    std::fs::write(root.join(".DS_Store"), "ignored").expect("ds store");

    let headers = axum::http::HeaderMap::new();
    let Json(matches) = file_find_text::<crate::file::file_tests::TestHost>(
        Query(FindTextQuery {
            directory: Some(root.to_string_lossy().to_string()),
            pattern: "needle".to_string(),
            scope: None,
            all_matches: None,
        }),
        headers.clone(),
    )
    .await
    .expect("find text");
    assert_eq!(matches.len(), 2);
    assert!(matches.iter().any(|item| item.path == "README.md"));
    assert!(matches.iter().any(|item| item.path == "src/main.rs"));

    let Json(matches) = file_find_text::<crate::file::file_tests::TestHost>(
        Query(FindTextQuery {
            directory: Some(root.to_string_lossy().to_string()),
            pattern: "needle".to_string(),
            scope: Some("src".into()),
            all_matches: Some(true),
        }),
        headers.clone(),
    )
    .await
    .expect("search checkout subdirectory");
    assert_eq!(matches.len(), 2);
    assert!(matches.iter().all(|item| item.path == "src/main.rs"));
    assert_eq!(matches[1].start - matches[0].start, "needle ".len());

    let err = file_find_text::<crate::file::file_tests::TestHost>(
        Query(FindTextQuery {
            directory: Some(root.to_string_lossy().to_string()),
            pattern: "(".to_string(),
            scope: None,
            all_matches: None,
        }),
        headers.clone(),
    )
    .await
    .expect_err("invalid regex should fail");
    assert_eq!(err.status, axum::http::StatusCode::BAD_REQUEST);

    let Json(nodes) = file_list::<crate::file::file_tests::TestHost>(
        Query(FileListQuery {
            directory: Some(root.to_string_lossy().to_string()),
            path: ".".to_string(),
        }),
        headers.clone(),
    )
    .await
    .expect("list root");
    assert_eq!(
        nodes.iter().map(|node| node.path.as_str()).collect::<Vec<_>>(),
        [".git", "src", ".DS_Store", "README.md"]
    );

    let Json(content) = file_read::<crate::file::file_tests::TestHost>(
        Query(FileReadQuery {
            directory: Some(root.to_string_lossy().to_string()),
            path: "README.md".to_string(),
        }),
        headers.clone(),
    )
    .await
    .expect("read content");
    assert_eq!(content.content, "needle readme");

    let Json(status) = file_status::<crate::file::file_tests::TestHost>(
        Query(InstanceQuery { directory: Some(root.to_string_lossy().to_string()) }),
        headers,
    )
    .await
    .expect("status");
    assert!(status.is_empty());
}

#[tokio::test]
async fn file_read_rejects_absolute_path_outside_workspace() {
    let root_dir = tempfile::tempdir().expect("root temp dir");
    let outside_dir = tempfile::tempdir().expect("outside temp dir");
    let root = root_dir.path().canonicalize().expect("canonical root");
    let outside_file = outside_dir.path().join("outside.txt");
    std::fs::write(&outside_file, "outside").expect("outside file");

    let error = file_read::<crate::file::file_tests::TestHost>(
        Query(FileReadQuery {
            directory: Some(root.to_string_lossy().to_string()),
            path: outside_file.to_string_lossy().to_string(),
        }),
        axum::http::HeaderMap::new(),
    )
    .await
    .expect_err("outside read should fail");

    assert_eq!(error.status, axum::http::StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn file_find_file_filters_directories_files_and_limit() {
    let temp = tempfile::tempdir().expect("temp dir");
    let root = temp.path().canonicalize().expect("canonical temp dir");
    std::fs::create_dir(root.join("alpha-dir")).expect("alpha dir");
    std::fs::write(root.join("alpha-dir/nested.txt"), "nested").expect("nested");
    std::fs::write(root.join("Alpha.txt"), "alpha").expect("alpha");
    std::fs::write(root.join("beta.txt"), "beta").expect("beta");
    let headers = axum::http::HeaderMap::new();

    let Json(files) = file_find_file::<crate::file::file_tests::TestHost>(
        Query(FindFileQuery {
            directory: Some(root.to_string_lossy().to_string()),
            query: "ALPHA".to_string(),
            dirs: Some("false".to_string()),
            r#type: Some("file".to_string()),
            limit: Some(0),
        }),
        headers.clone(),
    )
    .await
    .expect("find files");
    assert_eq!(files, ["Alpha.txt"]);

    let Json(dirs) = file_find_file::<crate::file::file_tests::TestHost>(
        Query(FindFileQuery {
            directory: Some(root.to_string_lossy().to_string()),
            query: "alpha".to_string(),
            dirs: Some("true".to_string()),
            r#type: Some("directory".to_string()),
            limit: Some(2000),
        }),
        headers,
    )
    .await
    .expect("find directories");
    assert_eq!(dirs, ["alpha-dir"]);
}

#[tokio::test]
async fn file_find_file_skips_ignored_dirs_and_stops_at_limit() {
    let temp = tempfile::tempdir().expect("temp dir");
    let root = temp.path().canonicalize().expect("canonical temp dir");
    std::fs::create_dir(root.join("alpha-one")).expect("alpha one");
    std::fs::create_dir(root.join("alpha-two")).expect("alpha two");
    std::fs::create_dir_all(root.join("target/alpha-ignored")).expect("ignored dir");
    let headers = axum::http::HeaderMap::new();

    let Json(dirs) = file_find_file::<crate::file::file_tests::TestHost>(
        Query(FindFileQuery {
            directory: Some(root.to_string_lossy().to_string()),
            query: "alpha-".to_string(),
            dirs: Some("true".to_string()),
            r#type: Some("directory".to_string()),
            limit: Some(1),
        }),
        headers,
    )
    .await
    .expect("find limited directories");

    assert_eq!(dirs.len(), 1);
    assert!(dirs[0].starts_with("alpha-"));

    let Json(ignored) = file_find_file::<crate::file::file_tests::TestHost>(
        Query(FindFileQuery {
            directory: Some(root.to_string_lossy().to_string()),
            query: "ignored".to_string(),
            dirs: Some("true".to_string()),
            r#type: Some("other".to_string()),
            limit: Some(10),
        }),
        axum::http::HeaderMap::new(),
    )
    .await
    .expect("ignored dirs");
    assert!(ignored.is_empty());
}

#[tokio::test]
async fn file_move_copy_and_delete_v1_use_worktree_id_root() {
    let temp = tempfile::tempdir().expect("temp dir");
    let root = temp.path().canonicalize().expect("canonical temp dir");
    std::fs::write(root.join("source.txt"), "source").expect("source");
    let encoded =
        base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(root.to_string_lossy().as_ref());
    let registered = RegisteredFileProject::new(&root);
    let project_id = vw_api_transport::ProjectId(registered.0.clone());
    let worktree_id = Some(vw_api_transport::WorktreeId(encoded));

    let _ = file_copy_v1::<crate::file::file_tests::TestHost>(
        Extension(TenantScope::default()),
        Json(CopyFileRequest {
            project_id: project_id.clone(),
            worktree_id: worktree_id.clone(),
            from_path: "source.txt".to_string(),
            to_path: "copies/source.txt".to_string(),
            overwrite: false,
        }),
    )
    .await
    .expect("copy file");
    assert_eq!(std::fs::read_to_string(root.join("copies/source.txt")).expect("copy"), "source");

    let _ = file_move_v1::<crate::file::file_tests::TestHost>(
        Extension(TenantScope::default()),
        Json(MoveFileRequest {
            project_id: project_id.clone(),
            worktree_id: worktree_id.clone(),
            from_path: "copies/source.txt".to_string(),
            to_path: "moved.txt".to_string(),
            overwrite: false,
        }),
    )
    .await
    .expect("move file");
    assert!(root.join("moved.txt").is_file());
    assert!(!root.join("copies/source.txt").exists());

    let _ = file_delete_v1::<crate::file::file_tests::TestHost>(
        Extension(TenantScope::default()),
        Json(DeleteFileRequest {
            project_id,
            worktree_id,
            path: "moved.txt".to_string(),
            recursive: false,
        }),
    )
    .await
    .expect("delete file");
    assert!(!root.join("moved.txt").exists());
}

#[tokio::test]
async fn file_move_copy_and_delete_v1_cover_overwrite_and_error_paths() {
    let temp = tempfile::tempdir().expect("temp dir");
    let root = temp.path().canonicalize().expect("canonical temp dir");
    std::fs::write(root.join("source.txt"), "source").expect("source");
    std::fs::write(root.join("existing.txt"), "existing").expect("existing");
    std::fs::create_dir(root.join("dir")).expect("dir");
    let encoded =
        base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(root.to_string_lossy().as_ref());
    let registered = RegisteredFileProject::new(&root);
    let project_id = vw_api_transport::ProjectId(registered.0.clone());
    let worktree_id = Some(vw_api_transport::WorktreeId(encoded));

    let missing = file_copy_v1::<crate::file::file_tests::TestHost>(
        Extension(TenantScope::default()),
        Json(CopyFileRequest {
            project_id: project_id.clone(),
            worktree_id: worktree_id.clone(),
            from_path: "missing.txt".to_string(),
            to_path: "copy.txt".to_string(),
            overwrite: false,
        }),
    )
    .await
    .expect_err("missing source should fail");
    assert_eq!(missing.status, axum::http::StatusCode::BAD_REQUEST);

    let missing_move = file_move_v1::<crate::file::file_tests::TestHost>(
        Extension(TenantScope::default()),
        Json(MoveFileRequest {
            project_id: project_id.clone(),
            worktree_id: worktree_id.clone(),
            from_path: "missing.txt".to_string(),
            to_path: "moved-missing.txt".to_string(),
            overwrite: false,
        }),
    )
    .await
    .expect_err("missing move source should fail");
    assert_eq!(missing_move.message, "file not found: missing.txt");

    let conflict = file_copy_v1::<crate::file::file_tests::TestHost>(
        Extension(TenantScope::default()),
        Json(CopyFileRequest {
            project_id: project_id.clone(),
            worktree_id: worktree_id.clone(),
            from_path: "source.txt".to_string(),
            to_path: "existing.txt".to_string(),
            overwrite: false,
        }),
    )
    .await
    .expect_err("copy conflict should fail");
    assert_eq!(conflict.message, "path already exists: existing.txt");

    let _ = file_copy_v1::<crate::file::file_tests::TestHost>(
        Extension(TenantScope::default()),
        Json(CopyFileRequest {
            project_id: project_id.clone(),
            worktree_id: worktree_id.clone(),
            from_path: "source.txt".to_string(),
            to_path: "existing.txt".to_string(),
            overwrite: true,
        }),
    )
    .await
    .expect("copy overwrite");
    assert_eq!(std::fs::read_to_string(root.join("existing.txt")).expect("existing"), "source");

    std::fs::write(root.join("other.txt"), "other").expect("other");
    let move_conflict = file_move_v1::<crate::file::file_tests::TestHost>(
        Extension(TenantScope::default()),
        Json(MoveFileRequest {
            project_id: project_id.clone(),
            worktree_id: worktree_id.clone(),
            from_path: "source.txt".to_string(),
            to_path: "other.txt".to_string(),
            overwrite: false,
        }),
    )
    .await
    .expect_err("move conflict should fail");
    assert_eq!(move_conflict.message, "path already exists: other.txt");

    std::fs::write(root.join("blocked-parent"), "blocked").expect("blocked parent");
    let parent_error = file_move_v1::<crate::file::file_tests::TestHost>(
        Extension(TenantScope::default()),
        Json(MoveFileRequest {
            project_id: project_id.clone(),
            worktree_id: worktree_id.clone(),
            from_path: "source.txt".to_string(),
            to_path: "blocked-parent/child.txt".to_string(),
            overwrite: false,
        }),
    )
    .await
    .expect_err("blocked parent should fail");
    assert_eq!(parent_error.status, axum::http::StatusCode::BAD_REQUEST);

    let _ = file_move_v1::<crate::file::file_tests::TestHost>(
        Extension(TenantScope::default()),
        Json(MoveFileRequest {
            project_id: project_id.clone(),
            worktree_id: worktree_id.clone(),
            from_path: "source.txt".to_string(),
            to_path: "other.txt".to_string(),
            overwrite: true,
        }),
    )
    .await
    .expect("move overwrite");
    assert_eq!(std::fs::read_to_string(root.join("other.txt")).expect("other"), "source");

    let dir_delete = file_delete_v1::<crate::file::file_tests::TestHost>(
        Extension(TenantScope::default()),
        Json(DeleteFileRequest {
            project_id,
            worktree_id,
            path: "dir".to_string(),
            recursive: false,
        }),
    )
    .await
    .expect_err("directory delete should require recursive");
    assert!(dir_delete.message.contains("directory requires recursive delete"));
}

#[tokio::test]
async fn file_copy_and_delete_v1_handle_directories_recursively() {
    let temp = tempfile::tempdir().expect("temp dir");
    let root = temp.path().canonicalize().expect("canonical temp dir");
    std::fs::create_dir_all(root.join("source/nested")).expect("source tree");
    std::fs::write(root.join("source/nested/file.txt"), "content").expect("source file");
    let encoded =
        base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(root.to_string_lossy().as_ref());
    let registered = RegisteredFileProject::new(&root);
    let project_id = vw_api_transport::ProjectId(registered.0.clone());
    let worktree_id = Some(vw_api_transport::WorktreeId(encoded));

    let _ = file_copy_v1::<crate::file::file_tests::TestHost>(
        Extension(TenantScope::default()),
        Json(CopyFileRequest {
            project_id: project_id.clone(),
            worktree_id: worktree_id.clone(),
            from_path: "source".to_string(),
            to_path: "copy".to_string(),
            overwrite: false,
        }),
    )
    .await
    .expect("copy directory");
    assert_eq!(
        std::fs::read_to_string(root.join("copy/nested/file.txt")).expect("copied file"),
        "content"
    );

    let _ = file_delete_v1::<crate::file::file_tests::TestHost>(
        Extension(TenantScope::default()),
        Json(DeleteFileRequest {
            project_id,
            worktree_id,
            path: "copy".to_string(),
            recursive: true,
        }),
    )
    .await
    .expect("delete directory recursively");
    assert!(!root.join("copy").exists());
}

#[tokio::test]
async fn file_move_copy_and_delete_v1_reject_workspace_escapes() {
    let temp = tempfile::tempdir().expect("temp dir");
    let root = temp.path().canonicalize().expect("canonical temp dir");
    std::fs::write(root.join("source.txt"), "source").expect("source file");
    let encoded =
        base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(root.to_string_lossy().as_ref());
    let registered = RegisteredFileProject::new(&root);
    let project_id = vw_api_transport::ProjectId(registered.0.clone());
    let worktree_id = Some(vw_api_transport::WorktreeId(encoded));

    let copy_error = file_copy_v1::<crate::file::file_tests::TestHost>(
        Extension(TenantScope::default()),
        Json(CopyFileRequest {
            project_id: project_id.clone(),
            worktree_id: worktree_id.clone(),
            from_path: "source.txt".to_string(),
            to_path: "../copy.txt".to_string(),
            overwrite: false,
        }),
    )
    .await
    .expect_err("copy escape should fail");
    assert_eq!(copy_error.message, "path escapes workspace root");

    let move_error = file_move_v1::<crate::file::file_tests::TestHost>(
        Extension(TenantScope::default()),
        Json(MoveFileRequest {
            project_id: project_id.clone(),
            worktree_id: worktree_id.clone(),
            from_path: "source.txt".to_string(),
            to_path: "../moved.txt".to_string(),
            overwrite: false,
        }),
    )
    .await
    .expect_err("move escape should fail");
    assert_eq!(move_error.message, "path escapes workspace root");

    let delete_error = file_delete_v1::<crate::file::file_tests::TestHost>(
        Extension(TenantScope::default()),
        Json(DeleteFileRequest {
            project_id,
            worktree_id,
            path: "../source.txt".to_string(),
            recursive: false,
        }),
    )
    .await
    .expect_err("delete escape should fail");
    assert_eq!(delete_error.message, "path escapes workspace root");
    assert!(root.join("source.txt").is_file());
}

#[tokio::test]
async fn resolve_file_root_uses_project_worktree_and_reports_missing_project() {
    let temp = tempfile::tempdir().expect("temp dir");
    let worktree = temp.path().join("worktree");
    let sandbox = temp.path().join("sandbox");
    std::fs::create_dir(&worktree).expect("worktree");
    std::fs::create_dir(&sandbox).expect("sandbox");

    let worktree_id = format!("file-root-worktree-{}", uuid::Uuid::new_v4());
    store_file_test_project(&project_info_for_file_tests(
        &worktree_id,
        worktree.to_string_lossy().to_string(),
        vec![],
    ));
    assert_eq!(
        resolve_file_root::<crate::file::file_tests::TestHost>(
            &TenantScope::default(),
            &worktree_id,
            None
        )
        .await
        .expect("worktree root"),
        worktree.to_string_lossy()
    );

    let missing = resolve_file_root::<crate::file::file_tests::TestHost>(
        &TenantScope::default(),
        "missing-project",
        None,
    )
    .await
    .expect_err("missing project should fail");
    assert_eq!(missing.status, axum::http::StatusCode::NOT_FOUND);

    remove_file_test_project(&worktree_id);
}

#[test]
fn resolve_directory_or_agent_root_prefers_directory_and_home_fallback() {
    let temp = tempfile::tempdir().expect("temp dir");
    let mut headers = axum::http::HeaderMap::new();
    headers.insert(
        "x-directory",
        axum::http::HeaderValue::from_str(temp.path().to_str().expect("utf8 path"))
            .expect("header"),
    );

    assert_eq!(
        resolve_directory_or_agent_root(
            &InstanceQuery { directory: Some(temp.path().to_string_lossy().to_string()) },
            Some("worker"),
            &headers,
        ),
        temp.path().to_string_lossy()
    );

    let previous = std::env::var_os("VIBEWINDOW_WORKSPACE");
    unsafe {
        std::env::set_var("VIBEWINDOW_WORKSPACE", "   ");
    }

    let expected = std::env::var_os("HOME")
        .or_else(|| std::env::var_os("USERPROFILE"))
        .map(std::path::PathBuf::from)
        .map(|home| config_runtime_paths::home_config_dir(home).join("workspace-worker"))
        .map(|path| path.to_string_lossy().into_owned());
    assert_eq!(resolve_agent_workspace_root(Some("worker")), expected);
    assert_eq!(
        resolve_directory_or_agent_root(
            &InstanceQuery { directory: Some("   ".to_string()) },
            Some("worker"),
            &headers
        ),
        expected.expect("home fallback")
    );

    unsafe {
        match previous {
            Some(value) => std::env::set_var("VIBEWINDOW_WORKSPACE", value),
            None => std::env::remove_var("VIBEWINDOW_WORKSPACE"),
        }
    }
}

fn project_info_for_file_tests(
    id: &str,
    worktree: String,
    sandboxes: Vec<String>,
) -> project::Info {
    project::Info {
        id: id.to_string(),
        worktree,
        vcs: None,
        name: None,
        icon: None,
        commands: None,
        time: project::TimeInfo { created: 10, updated: 20, initialized: None },
        sandboxes,
    }
}

fn store_file_test_project(info: &agent_project::Info) {
    agent_project::store_local_test_project(info).expect("project should write");
}

fn remove_file_test_project(project_id: &str) {
    agent_project::remove_local_test_project(project_id).expect("project should clean up");
}

pub(super) struct RegisteredFileProject(pub(super) String);

impl RegisteredFileProject {
    pub(super) fn new(root: &std::path::Path) -> Self {
        let id = format!("file-boundary-{}", uuid::Uuid::new_v4());
        store_file_test_project(&project_info_for_file_tests(
            &id,
            root.to_string_lossy().into_owned(),
            vec![],
        ));
        Self(id)
    }
}

impl Drop for RegisteredFileProject {
    fn drop(&mut self) {
        remove_file_test_project(&self.0);
    }
}

async fn assert_file_mutations_rejected(project_id: &str, root: &std::path::Path, encoded: &str) {
    use tower::ServiceExt;
    std::fs::write(root.join("source.txt"), "source").expect("source");
    std::fs::write(root.join("target.txt"), "target").expect("target");
    for operation in ["move", "copy", "delete"] {
        let response = router::<(), crate::file::file_tests::TestHost>()
            .layer(Extension(TenantScope::default()))
            .oneshot(
                axum::http::Request::builder()
                    .method("POST")
                    .uri(format!("/files/{operation}"))
                    .header("content-type", "application/json")
                    .body(axum::body::Body::from(
                        serde_json::json!({
                            "project_id": project_id, "worktree_id": encoded,
                            "from_path": "source.txt", "to_path": "target.txt",
                            "path": "source.txt", "overwrite": true, "recursive": true,
                        })
                        .to_string(),
                    ))
                    .expect("request"),
            )
            .await
            .expect("route");
        assert_eq!(response.status(), axum::http::StatusCode::NOT_FOUND, "{operation}");
        assert_eq!(
            std::fs::read_to_string(root.join("source.txt")).expect("source unchanged"),
            "source"
        );
        assert_eq!(
            std::fs::read_to_string(root.join("target.txt")).expect("target unchanged"),
            "target"
        );
    }
}

#[tokio::test]
async fn file_root_rejects_foreign_worktree_before_mutation() {
    let primary = tempfile::tempdir().expect("primary");
    let foreign = tempfile::tempdir().expect("foreign");
    let project = RegisteredFileProject::new(primary.path());
    let _other_project = RegisteredFileProject::new(foreign.path());
    let encoded = base64::engine::general_purpose::URL_SAFE_NO_PAD
        .encode(foreign.path().to_str().expect("path"));
    assert_file_mutations_rejected(&project.0, foreign.path(), &encoded).await;
    assert_file_mutations_rejected(&project.0, foreign.path(), "%%%").await;
    let nested = primary.path().join("nested");
    std::fs::create_dir(&nested).expect("nested");
    let encoded =
        base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(nested.to_str().expect("path"));
    assert_file_mutations_rejected(&project.0, &nested, &encoded).await;
}

#[tokio::test]
async fn file_root_rejects_missing_project_with_encoded_path() {
    let temp = tempfile::tempdir().expect("root");
    let encoded = base64::engine::general_purpose::URL_SAFE_NO_PAD
        .encode(temp.path().to_str().expect("path"));
    assert_file_mutations_rejected(
        &format!("missing-{}", uuid::Uuid::new_v4()),
        temp.path(),
        &encoded,
    )
    .await;
}

#[tokio::test]
async fn file_root_accepts_registered_primary_and_git_worktree() {
    let temp = tempfile::tempdir().expect("root");
    let root = temp.path().join("primary");
    std::fs::create_dir(&root).expect("primary");
    let project = RegisteredFileProject::new(&root);
    let encoded =
        base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(root.to_str().expect("path"));
    assert_eq!(
        resolve_file_root::<crate::file::file_tests::TestHost>(
            &TenantScope::default(),
            &project.0,
            Some(&encoded)
        )
        .await
        .expect("non git primary"),
        root.to_string_lossy()
    );
    for args in [
        vec!["init"],
        vec![
            "-c",
            "user.name=Fixture",
            "-c",
            "user.email=fixture@example.com",
            "commit",
            "--allow-empty",
            "-m",
            "initial",
        ],
    ] {
        assert!(
            std::process::Command::new("git")
                .args(args)
                .current_dir(&root)
                .output()
                .expect("git")
                .status
                .success()
        );
    }
    let linked = temp.path().join("linked");
    assert!(
        std::process::Command::new("git")
            .args(["worktree", "add", "-b", "fixture"])
            .arg(&linked)
            .current_dir(&root)
            .output()
            .expect("worktree")
            .status
            .success()
    );
    let mut info =
        project_info_for_file_tests(&project.0, root.to_string_lossy().into_owned(), vec![]);
    info.vcs = Some(project::Vcs::Git);
    store_file_test_project(&info);
    for directory in [&root, &linked] {
        let encoded = base64::engine::general_purpose::URL_SAFE_NO_PAD
            .encode(directory.to_str().expect("path"));
        let resolved = resolve_file_root::<crate::file::file_tests::TestHost>(
            &TenantScope::default(),
            &project.0,
            Some(&encoded),
        )
        .await
        .expect("registered directory");
        assert_eq!(
            std::path::Path::new(&resolved).canonicalize().expect("resolved"),
            directory.canonicalize().expect("directory")
        );
    }
}

async fn drag_move_request(
    project: &RegisteredFileProject,
    from: &str,
    to: &str,
    overwrite: bool,
) -> axum::http::StatusCode {
    use tower::ServiceExt;
    router::<(), crate::file::file_tests::TestHost>().layer(Extension(TenantScope::default())).oneshot(axum::http::Request::builder().method("POST").uri("/files/move")
        .header("content-type", "application/json")
        .body(axum::body::Body::from(serde_json::json!({"project_id": project.0, "from_path": from, "to_path": to, "overwrite": overwrite}).to_string())).unwrap()).await.unwrap().status()
}

#[tokio::test]
async fn file_drag_move_rejects_invalid_relationships_without_mutation() {
    for (from, to) in [
        ("dir", "dir"),
        ("dir", "dir/child/new"),
        ("dir/child", "dir"),
        (".", "new/root"),
        ("dir", "."),
        ("dir", "dir/../dir"),
    ] {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path();
        std::fs::create_dir_all(root.join("dir/child")).unwrap();
        std::fs::write(root.join("dir/child/data"), "preserved").unwrap();
        let project = RegisteredFileProject::new(root);
        assert!(!drag_move_request(&project, from, to, true).await.is_success(), "{from} -> {to}");
        assert_eq!(std::fs::read_to_string(root.join("dir/child/data")).unwrap(), "preserved");
        assert!(!root.join("dir/child/new").exists());
        assert!(!root.join("new").exists());
    }
}

#[tokio::test]
async fn file_drag_move_moves_unicode_directory_empty_directory_and_root_file() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    std::fs::create_dir_all(root.join("来源/空目录")).unwrap();
    std::fs::write(root.join("来源/文件"), "内容").unwrap();
    let project = RegisteredFileProject::new(root);
    assert!(drag_move_request(&project, "来源", "新建/目录", false).await.is_success());
    assert!(!root.join("来源").exists());
    assert!(root.join("新建/目录/空目录").is_dir());
    assert!(drag_move_request(&project, "新建/目录/文件", "文件", false).await.is_success());
    assert_eq!(std::fs::read_to_string(root.join("文件")).unwrap(), "内容");
    assert!(drag_move_request(&project, "新建/目录/空目录", "空目录", false).await.is_success());
    assert!(root.join("空目录").is_dir());
}

#[tokio::test]
async fn file_drag_move_failures_preserve_source_and_destination() {
    for (from, to, overwrite) in [
        ("source", "target", false),
        ("source", "directory", true),
        ("directory", "target", true),
        ("source", "target/child", false),
        ("missing", "new/child", false),
        ("source", "source", true),
    ] {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path();
        std::fs::write(root.join("source"), "source").unwrap();
        std::fs::write(root.join("target"), "target").unwrap();
        std::fs::create_dir(root.join("directory")).unwrap();
        let project = RegisteredFileProject::new(root);
        assert!(!drag_move_request(&project, from, to, overwrite).await.is_success());
        assert_eq!(std::fs::read_to_string(root.join("source")).unwrap(), "source");
        assert_eq!(std::fs::read_to_string(root.join("target")).unwrap(), "target");
        assert!(root.join("directory").is_dir());
        assert!(!root.join("new").exists());
    }
}

#[cfg(unix)]
#[tokio::test]
async fn file_drag_move_rejects_symlink_alias_and_escape() {
    let temp = tempfile::tempdir().unwrap();
    let outside = tempfile::tempdir().unwrap();
    let root = temp.path();
    std::fs::create_dir(root.join("dir")).unwrap();
    std::fs::write(root.join("dir/data"), "preserved").unwrap();
    std::os::unix::fs::symlink(root.join("dir"), root.join("alias")).unwrap();
    std::os::unix::fs::symlink(outside.path(), root.join("escape")).unwrap();
    let project = RegisteredFileProject::new(root);
    for to in ["alias", "alias/new/child", "escape/new"] {
        assert!(!drag_move_request(&project, "dir", to, true).await.is_success());
        assert_eq!(std::fs::read_to_string(root.join("dir/data")).unwrap(), "preserved");
        assert!(!root.join("dir/new").exists());
        assert!(!outside.path().join("new").exists());
    }
}

#[tokio::test]
async fn file_drag_move_overwrites_regular_file_without_removing_directories() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    std::fs::write(root.join("source"), "replacement").unwrap();
    std::fs::write(root.join("target"), "original").unwrap();
    let project = RegisteredFileProject::new(root);
    assert!(drag_move_request(&project, "source", "target", true).await.is_success());
    assert!(!root.join("source").exists());
    assert_eq!(std::fs::read_to_string(root.join("target")).unwrap(), "replacement");
    let request: MoveFileRequest = serde_json::from_value(serde_json::json!({
        "project_id": project.0, "from_path": "target", "to_path": "new"
    }))
    .unwrap();
    assert!(!request.overwrite);
}

#[cfg(unix)]
#[tokio::test]
async fn file_drag_move_rejects_dangling_links_and_hardlink_equivalence() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    std::fs::write(root.join("source"), "preserved").unwrap();
    std::os::unix::fs::symlink(root.join("missing"), root.join("dangling")).unwrap();
    std::fs::hard_link(root.join("source"), root.join("hardlink")).unwrap();
    let project = RegisteredFileProject::new(root);
    for to in ["dangling", "dangling/new", "hardlink"] {
        assert!(!drag_move_request(&project, "source", to, true).await.is_success());
        assert_eq!(std::fs::read_to_string(root.join("source")).unwrap(), "preserved");
        assert!(std::fs::symlink_metadata(root.join("dangling")).unwrap().file_type().is_symlink());
        assert!(!root.join("missing").exists());
    }
}

#[tokio::test]
async fn file_read_v1_decodes_legacy_text_and_reports_binary_file() {
    let temp = tempfile::tempdir().expect("temp dir");
    let root = temp.path().canonicalize().expect("root");
    let original = "  简体中文文件内容，这是一个编码检测测试。\r\n";
    let (bytes, _, errors) = encoding_rs::GBK.encode(original);
    assert!(!errors);
    std::fs::write(root.join("legacy.txt"), bytes).expect("write text");
    std::fs::write(root.join("unknown"), b"hello\0world").expect("write binary");
    for (path, binary) in [("legacy.txt", false), ("unknown", true)] {
        let result = file_read_v1::<crate::file::file_tests::TestHost>(
            axum::http::HeaderMap::new(),
            Json(FileReadBody {
                directory: Some(root.to_string_lossy().to_string()),
                agent_key: None,
                path: path.to_string(),
            }),
        )
        .await;
        if binary {
            let error = result.expect_err("binary rejected");
            assert_eq!(error.status, axum::http::StatusCode::BAD_REQUEST);
            assert_eq!(error.message, "Binary file cannot be read as text: unknown");
        } else {
            assert_eq!(result.expect("decoded text").0.content, original);
        }
    }
}

pub(super) struct TestHost;
impl crate::Host for TestHost {
    fn bootstrap(_worktree: std::path::PathBuf) -> agent_project::BoxFuture<()> {
        Box::pin(async {})
    }
}

#[tokio::test]
async fn file_find_file_prunes_dot_git_and_ignored_subtrees() {
    let temp = tempfile::tempdir().expect("temp dir");
    let root = temp.path().canonicalize().expect("canonical root");
    std::fs::create_dir_all(root.join(".git/objects/needle-git")).expect("git subdir");
    std::fs::write(root.join(".git/objects/needle-git/needle.txt"), "git").expect("git file");
    std::fs::create_dir_all(root.join("target/needle-target")).expect("target subdir");
    std::fs::write(root.join("target/needle-target/needle.txt"), "target").expect("target file");
    std::fs::create_dir_all(root.join("node_modules/needle-mod")).expect("node_modules subdir");
    std::fs::write(root.join("node_modules/needle-mod/needle.txt"), "mod").expect("mod file");
    std::fs::create_dir_all(root.join("src/needle-dir")).expect("src subdir");
    std::fs::write(root.join("src/needle-dir/needle.txt"), "src").expect("src file");

    let Json(results) = file_find_file::<TestHost>(
        Query(FindFileQuery {
            directory: Some(root.to_string_lossy().to_string()),
            query: "needle".to_string(),
            dirs: Some("true".to_string()),
            r#type: None,
            limit: Some(50),
        }),
        HeaderMap::new(),
    )
    .await
    .expect("find file");

    assert_eq!(results, vec!["src/needle-dir", "src/needle-dir/needle.txt"]);
}

#[tokio::test]
async fn file_paths_returns_nested_paths_and_respects_gitignore() {
    let temp = tempfile::tempdir().expect("temp dir");
    let root = temp.path().canonicalize().expect("canonical root");
    git2::Repository::init(&root).expect("init repo");
    std::fs::write(root.join(".gitignore"), "ignored/\n*.tmp\n").expect("gitignore");
    std::fs::create_dir_all(root.join("src/app")).expect("src/app");
    std::fs::create_dir_all(root.join("ignored")).expect("ignored");
    std::fs::write(root.join("src/app/main.rs"), "fn main() {}\n").expect("main.rs");
    std::fs::write(root.join("ignored/secret.txt"), "secret").expect("secret");
    std::fs::write(root.join("scratch.tmp"), "tmp").expect("tmp");

    let Json(paths) = file_paths::<TestHost>(
        Query(InstanceQuery { directory: Some(root.to_string_lossy().to_string()) }),
        HeaderMap::new(),
    )
    .await
    .expect("file paths");

    assert_eq!(paths, vec![".gitignore", "src/app/main.rs"]);
}

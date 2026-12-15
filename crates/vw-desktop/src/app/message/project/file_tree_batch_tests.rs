use super::*;
use crate::app::message::project::FileTreeAction;
use iced::keyboard::Modifiers;

fn selected_app() -> App {
    let mut app = App::new().0;
    app.navigation_tabs.project_path = Some("/project".into());
    app.set_file_index("/project", vec!["/project/a.txt".into(), "/project/z.txt".into()]);
    for path in ["/project/z.txt", "/project/a.txt"] {
        let _ = super::super::handle(
            &mut app,
            ProjectMessage::FileTreeSelected {
                project_path: "/project".into(),
                path: path.into(),
                directory: false,
                modifiers: Modifiers::COMMAND,
            },
        );
    }
    right_click(&mut app, "/project/z.txt", "tree-file");
    app
}

fn right_click(app: &mut App, path: &str, source: &str) {
    let _ = super::super::handle(
        app,
        ProjectMessage::FileTreeRightClicked(path.into(), source.into(), 0.0, 0.0),
    );
}

fn action(app: &mut App, action: FileTreeAction) {
    let _ = super::super::handle(app, ProjectMessage::FileTreeAction(action));
}

#[test]
fn duplicate_refreshes_changes_only_for_success_in_current_project() {
    for (root, result, expected) in [
        ("/project", Ok(()), true),
        ("/other", Ok(()), false),
        ("/project", Err("failed".to_owned()), false),
    ] {
        let mut app = selected_app();
        app.git.git_changed_files_loading = false;
        app.file_manager.file_manager_changes_refreshing = false;
        let _ = super::super::handle(
            &mut app,
            ProjectMessage::FileTreeDuplicateCompleted {
                project_path: root.into(),
                copied_paths: vec![],
                result,
            },
        );
        assert_eq!(app.file_manager.file_manager_changes_refreshing, expected);
    }
}

#[test]
fn partial_duplicate_uses_the_published_name_and_ignores_stale_refreshes() {
    let mut app = selected_app();
    let root = "/project";
    let _ = crate::app::message::project::helpers::refresh_file_index(&mut app);
    let first = app.workspace_state.tree_refreshes[root].0;
    let _ = super::super::handle(
        &mut app,
        ProjectMessage::FileTreeDuplicateCompleted {
            project_path: root.into(),
            copied_paths: vec![("/project/a.txt".into(), "/project/a copy 3.txt".into())],
            result: Err("z.txt: denied".into()),
        },
    );
    let latest = app.workspace_state.tree_refreshes[root].0;
    assert_ne!(first, latest);
    let files = ["/project/a copy 3.txt", "/project/a.txt", "/project/z.txt"];
    assert_eq!(app.current_file_index(), files);
    assert_eq!(app.current_file_tree_model().unwrap().files, ["a copy 3.txt", "a.txt", "z.txt"]);
    assert_eq!(app.workspace_state.search_panel_file_cache_results, files);

    let snapshot = crate::app::message::project::helpers::FileTreeIndexSnapshot {
        files: vec![],
        tree: Default::default(),
    };
    for (request_id, snapshot) in [(first, Some(snapshot)), (latest, None)] {
        let _ = crate::app::message::project::basic::handle(
            &mut app,
            ProjectMessage::FileTreeSnapshotReady { project_path: root.into(), request_id, snapshot },
        );
        assert_eq!(app.current_file_index(), files);
    }
}

#[test]
fn newly_created_empty_folder_is_reserved_for_the_next_rename() {
    let mut app = selected_app();
    let _ = super::super::handle(
        &mut app,
        ProjectMessage::FileTreeCreateCompleted {
            project_path: "/project".into(),
            path: "/project/docs".into(),
            kind: vw_api_file::file::FileNodeKind::Directory,
            result: Ok(()),
        },
    );
    let entries = siblings(&app, std::path::Path::new("/project"));
    assert!(entries.iter().any(|path| path == "/project/docs"));
    assert_eq!(app.current_file_index(), ["/project/a.txt", "/project/z.txt"]);
    app.file_tree_interaction.begin_rename("/project/a.txt".into());
    app.file_tree_interaction.file_tree_rename_value = "docs".into();
    let rename = app.file_tree_interaction.prepare_rename(Some("/project"), &entries)
        .ok().flatten().unwrap();
    assert_eq!(rename.target, "/project/docs copy");
}

#[test]
fn rename_after_project_switch_only_changes_originating_cache() {
    let mut app = selected_app();
    app.set_file_index("/other", vec!["/other/old.txt".into()]);
    let _ = super::super::handle(
        &mut app,
        ProjectMessage::FileTreeRenameCompleted {
            project_path: "/other".into(),
            old_path: "/other/old.txt".into(),
            result: Ok("/other/new.txt".into()),
        },
    );
    assert_eq!(app.current_file_index(), ["/project/a.txt", "/project/z.txt"]);
    assert_eq!(app.workspace_state.file_index_cache["/other"], ["/other/new.txt"]);
    assert_eq!(app.workspace_state.file_tree_model_cache["/other"].files, ["new.txt"]);
}

#[test]
fn selected_context_preserves_multi_selection_and_single_actions_use_first_visible_item() {
    let mut app = selected_app();
    assert_eq!(menu_paths(&app), ["/project/a.txt", "/project/z.txt"]);
    action(&mut app, FileTreeAction::Rename);
    assert_eq!(app.file_tree_interaction.file_tree_rename_path.as_deref(), Some("/project/a.txt"));
    assert_eq!(app.file_tree_interaction.file_tree_selection.paths.len(), 2);
    right_click(&mut app, "/project/z.txt", "changes-file");
    assert_eq!(menu_paths(&app), ["/project/z.txt"]);
}



#[test]
fn batch_delete_confirmation_captures_all_paths_and_cancel_preserves_files() {
    let mut app = selected_app();
    let files = app.session_state.files.clone();
    action(&mut app, FileTreeAction::Delete);
    let (root, paths) = app.file_tree_interaction.file_tree_pending_delete.as_ref().unwrap();
    assert_eq!(root, "/project");
    assert_eq!(paths, &["/project/a.txt", "/project/z.txt"]);
    assert_eq!(app.session_state.files, files);
    let _ = super::super::handle(&mut app, ProjectMessage::FileTreeDeleteCanceled);
    assert!(app.file_tree_interaction.file_tree_pending_delete.is_none());
    assert_eq!(app.session_state.files, files);
}

#[test]
fn copy_cut_and_chat_actions_include_all_selected_items() {
    let mut app = selected_app();
    for operation in [FileTreeAction::Copy, FileTreeAction::Cut] {
        right_click(&mut app, "/project/z.txt", "tree-file");
        action(&mut app, operation);
        assert_eq!(
            app.file_tree_interaction.file_tree_clipboard.as_ref().unwrap().src_paths,
            ["/project/a.txt", "/project/z.txt"]
        );
    }
    right_click(&mut app, "/project/z.txt", "tree-file");
    action(&mut app, FileTreeAction::AddToChat);
    let input = app.current_session_runtime().input_editor.text();
    assert!(input.contains("@a.txt "));
    assert!(input.contains("@z.txt "));
}





#[tokio::test]
async fn batch_delete_http_attempts_every_root_once_and_reports_partial_failure() {
    use iced::futures::StreamExt;
    use serde_json::json;
    use std::io::{Read, Write};
    const CHILD: &str = "SHIJU_BATCH_DELETE_TEST_CHILD";
    if std::env::var_os(CHILD).is_none() {
        let home = tempfile::tempdir().unwrap();
        let output = std::process::Command::new(std::env::current_exe().unwrap())
            .args([
                "--exact",
                &format!(
                    "{}::batch_delete_http_attempts_every_root_once_and_reports_partial_failure",
                    module_path!().split_once("::").unwrap().1
                ),
                "--test-threads=1",
            ])
            .env(CHILD, "1")
            .env("HOME", home.path())
            .output()
            .unwrap();
        assert!(
            output.status.success()
                && String::from_utf8_lossy(&output.stdout).contains("1 passed; 0 failed"),
            "{}\n{}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        );
        return;
    }
    let project = tempfile::tempdir().unwrap();
    let root = project.path().to_string_lossy().into_owned();
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    listener.set_nonblocking(true).unwrap();
    let mut config = config_ui::GatewayClientSystemSettingsConfig::default();
    config.set_servers(
        vec![config_ui::GatewayClientServerConfig {
            id: "batch-delete-test".into(),
            host: "127.0.0.1".into(),
            port: listener.local_addr().unwrap().port(),
            ..Default::default()
        }],
        "batch-delete-test".into(),
    );
    let config_path = config_runtime_paths::home_config_dir(std::env::var_os("HOME").unwrap())
        .join("gateway-client-bootstrap.json");
    std::fs::create_dir_all(config_path.parent().unwrap()).unwrap();
    std::fs::write(config_path, serde_json::to_vec(&config).unwrap()).unwrap();
    let server_root = root.clone();
    let server = std::thread::spawn(move || {
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(15);
        let mut deletes = Vec::new();
        while deletes.len() < 3 && std::time::Instant::now() < deadline {
            let (mut stream, _) = match listener.accept() {
                Ok(connection) => connection,
                Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {
                    std::thread::sleep(std::time::Duration::from_millis(5));
                    continue;
                }
                Err(error) => panic!("{error}"),
            };
            stream.set_nonblocking(false).unwrap();
            stream.set_read_timeout(Some(std::time::Duration::from_secs(5))).unwrap();
            let mut bytes = Vec::new();
            let mut buffer = [0; 4096];
            loop {
                let count = stream.read(&mut buffer).unwrap();
                assert_ne!(count, 0);
                bytes.extend_from_slice(&buffer[..count]);
                if let Some(end) = bytes.windows(4).position(|part| part == b"\r\n\r\n") {
                    let headers = String::from_utf8_lossy(&bytes[..end]).to_ascii_lowercase();
                    let length = headers
                        .lines()
                        .find_map(|line| line.strip_prefix("content-length:"))
                        .unwrap_or("0")
                        .trim()
                        .parse::<usize>()
                        .unwrap();
                    if bytes.len() >= end + 4 + length {
                        break;
                    }
                }
            }
            let end = bytes.windows(4).position(|part| part == b"\r\n\r\n").unwrap();
            let headers = String::from_utf8_lossy(&bytes[..end]);
            let request: serde_json::Value = serde_json::from_slice(&bytes[end + 4..]).unwrap();
            let response = if headers.starts_with("POST /v1/projects/resolve ") {
                json!({"project":{"id":"batch-project","name":"batch","directory":server_root,"display_path":server_root,"status":"ready","created_at_ms":0,"updated_at_ms":0,"git":{"is_repo":false,"has_uncommitted_changes":false}}})
            } else {
                assert!(headers.starts_with("POST /v1/files/delete "), "{headers}");
                let success = request["path"] != "b.txt";
                deletes.push(request);
                json!({"ok":success,"message":"denied"})
            };
            let body = response.to_string();
            write!(stream, "HTTP/1.1 200 OK\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{}", body.len(), body).unwrap();
        }
        deletes
    });
    let mut app = App::new().0;
    app.navigation_tabs.project_path = Some(root.clone());
    let paths = ["src", "src/a.txt", "b.txt", "c.txt"].map(|path| format!("{root}/{path}"));
    app.set_file_index(&root, paths[1..].to_vec());
    app.file_tree_interaction.file_tree_pending_delete = Some((root.clone(), paths.to_vec()));
    let task = super::super::handle(&mut app, ProjectMessage::FileTreeDeleteConfirmed).unwrap();
    let mut outputs = Vec::new();
    if let Some(mut stream) = iced_runtime::task::into_stream(task) {
        while let Some(iced_runtime::Action::Output(message)) = stream.next().await {
            outputs.push(message);
        }
    }
    assert!(
        matches!(outputs.as_slice(), [Message::Project(ProjectMessage::FileTreeDeleteCompleted {
        project_path, deleted_paths, result: Err(error),
    })] if project_path == &root && deleted_paths == &vec![paths[0].clone(), paths[3].clone()]
        && error.contains("b.txt") && error.contains("denied"))
    );
    let deletes = server.join().unwrap();
    assert_eq!(deletes.len(), 3);
    assert_eq!(
        deletes.iter().map(|value| value["path"].as_str().unwrap()).collect::<Vec<_>>(),
        ["src", "b.txt", "c.txt"]
    );
    assert_eq!(deletes[0]["recursive"], true);
    assert_eq!(deletes[1]["recursive"], false);
    assert_eq!(deletes[2]["recursive"], false);
}

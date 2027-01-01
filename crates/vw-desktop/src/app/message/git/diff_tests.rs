use super::{GitMessage, update};
use crate::app::{App, Message};
use iced_runtime::Action;
use iced_runtime::futures::futures::StreamExt;

async fn collect_task_messages(task: iced::Task<Message>) -> Vec<Message> {
    let Some(mut stream) = iced_runtime::task::into_stream(task.collect()) else {
        return Vec::new();
    };

    while let Some(action) = stream.next().await {
        if let Action::Output(messages) = action {
            return messages;
        }
    }

    Vec::new()
}

fn test_app() -> App {
    App::new().0
}

#[test]
fn preview_rejects_unsupported_file_without_external_io() {
    let mut app = test_app();
    app.git.git_diff_file_menu =
        Some(crate::app::state::GitDiffFileMenuState { file: "archive.zip".to_string() });

    let _ = update(&mut app, GitMessage::PreviewDiffFile("archive.zip".to_string()));

    assert!(app.git.git_diff_file_menu.is_none());
    assert_eq!(app.input_feedback.error_message.as_deref(), Some("不支持展开该文件：压缩包 文件无法打开"));
}

#[tokio::test(flavor = "multi_thread")]
async fn preview_and_copy_file_join_project_path_when_available() {
    let mut app = test_app();
    app.navigation_tabs.project_path = Some("/workspace/repo".to_string());
    app.git.git_diff_file_menu =
        Some(crate::app::state::GitDiffFileMenuState { file: "src/lib.rs".to_string() });

    let preview =
        collect_task_messages(update(&mut app, GitMessage::PreviewDiffFile("src/lib.rs".into())))
            .await;
    assert!(app.git.git_diff_file_menu.is_none());
    assert!(matches!(
        preview.as_slice(),
        [Message::Preview(__inner)]
            if matches!(__inner.as_ref(), crate::app::message::PreviewMessage::Open(path) if path == "/workspace/repo/src/lib.rs")));

    let copied = collect_task_messages(update(
        &mut app,
        GitMessage::CopyDiffFile { file: "src/lib.rs".into(), deleted_content: None },
    ))
    .await;
    assert!(matches!(
        copied.as_slice(),
        [Message::CopyFile(path)] if path == "/workspace/repo/src/lib.rs"
    ));
}


#[test]
fn fullscreen_toggles_reset_competing_chat_fullscreen_state() {
    let mut app = test_app();
    app.chat_interaction.chat_panel_fullscreen = true;
    app.chat_interaction.chat_panel_half_fullscreen = true;

    let _ = update(&mut app, GitMessage::ToggleFullscreen);

    assert!(app.git.git_diff_fullscreen);
    assert!(!app.git.git_diff_half_fullscreen);
    assert!(!app.chat_interaction.chat_panel_fullscreen);
    assert!(!app.chat_interaction.chat_panel_half_fullscreen);
    assert!(app.navigation_panels.show_diff);
    assert!(app.fullscreen_layout_settling);
}

#[test]
fn fullscreen_toggle_exits_without_reopening_diff() {
    let mut app = test_app();
    app.git.git_diff_fullscreen = true;
    app.navigation_panels.show_diff = false;

    let _ = update(&mut app, GitMessage::ToggleFullscreen);

    assert!(!app.git.git_diff_fullscreen);
    assert!(!app.git.git_diff_half_fullscreen);
    assert!(!app.navigation_panels.show_diff);
    assert!(app.fullscreen_layout_settling);
}

#[test]
fn half_fullscreen_enters_and_exits_while_disabling_fullscreen() {
    let mut app = test_app();
    app.git.git_diff_fullscreen = true;
    app.chat_interaction.chat_panel_fullscreen = true;
    app.chat_interaction.chat_panel_half_fullscreen = true;

    let _ = update(&mut app, GitMessage::ToggleHalfFullscreen);

    assert!(app.git.git_diff_half_fullscreen);
    assert!(!app.git.git_diff_fullscreen);
    assert!(!app.chat_interaction.chat_panel_fullscreen);
    assert!(!app.chat_interaction.chat_panel_half_fullscreen);
    assert!(app.navigation_panels.show_diff);
    assert!(app.fullscreen_layout_settling);

    let _ = update(&mut app, GitMessage::ToggleHalfFullscreen);
    assert!(!app.git.git_diff_half_fullscreen);
    assert!(!app.git.git_diff_fullscreen);
}

#[test]
fn focus_file_resets_preview_state_and_opens_diff() {
    let mut app = test_app();
    app.navigation_tabs.active_preview_path = Some("preview.rs".to_string());
    app.navigation_panels.show_diff = false;
    app.git.git_diff_file_menu =
        Some(crate::app::state::GitDiffFileMenuState { file: "old.rs".to_string() });

    let _ = update(&mut app, GitMessage::FocusFile("focused.rs".to_string()));

    assert_eq!(app.git.git_focused_file.as_deref(), Some("focused.rs"));
    assert!(app.is_diff_file_expanded("focused.rs"));
    assert!(app.navigation_tabs.active_preview_path.is_none());
    assert!(app.navigation_panels.show_diff);
    assert!(app.git.git_diff_file_menu.is_none());
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn change_panel_host_pins_original_turn_and_blocks_git_messages() {
    use crate::app::message::{ChatMessage, chat::stream};
    use desktop_session::session_gateway::changes::{CardAction, Load};
    use desktop_workspace::workspace_state::ChangeAction;
    let mut app = test_app();
    let dir = tempfile::tempdir().unwrap();
    app.navigation_tabs.project_path = Some(dir.path().to_string_lossy().into_owned());
    app.session_state.active_session_id = Some("s".into());
    app.git.git_changed_files = vec!["same.rs".into()];
    app.navigation_tabs.active_preview_path = Some("old.rs".into());
    let ctx = stream::changes::context(&app).unwrap();
    let _ = stream::update(
        &mut app,
        ChatMessage::ChangeCard(CardAction::Open {
            context: ctx.clone(),
            turn: "old".into(),
            file: Some("old-id".into()),
        }),
    );
    assert!(app.navigation_tabs.active_preview_path.is_none());
    assert!(app.file_manager.file_manager_show_changes);
    assert!(app.navigation_panels.show_diff);
    let panel = super::diff::panel(&app).unwrap();
    assert_eq!(panel.turn(), Some("old"));
    assert_eq!(panel.selected.as_deref(), Some("old-id"));
    let epoch = panel.epoch;
    assert!(matches!(
        app.session_state.changes.detail(&ctx, Some("old"), None),
        Some(Load::Loading)
    ));
    let _ = update(&mut app, GitMessage::ToggleStageFile("same.rs".into(), true));
    let _ = update(&mut app, GitMessage::FocusFile("same.rs".into()));
    assert!(app.git.staged_files_selected.is_empty() && app.git.git_focused_file.is_none());
    let _ = super::diff::action(&mut app, epoch, ChangeAction::Session);
    assert_eq!(super::diff::panel(&app).unwrap().turn(), None);
    let _ = super::diff::action(&mut app, epoch, ChangeAction::Turn("old".into()));
    assert_eq!(super::diff::panel(&app).unwrap().turn(), None);
    let epoch = super::diff::panel(&app).unwrap().epoch;
    let _ = super::diff::action(&mut app, epoch, ChangeAction::Turn("old".into()));
    assert_eq!(super::diff::panel(&app).unwrap().turn(), Some("old"));
    for id in ["latest", "middle", "old", "latest"] {
        let epoch = super::diff::panel(&app).unwrap().epoch;
        let _ = super::diff::action(&mut app, epoch, ChangeAction::Turn(id.into()));
        assert_eq!(super::diff::panel(&app).unwrap().turn(), Some(id));
    }
    assert_eq!(app.git.git_changed_files, ["same.rs"]);
    assert!(!dir.path().join(".git").exists());
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn change_panel_host_failure_and_return_to_git() {
    use crate::app::message::{ChatMessage, chat::stream};
    use desktop_session::session_gateway::changes::Load;
    use desktop_workspace::workspace_state::ChangeAction;
    let mut app = test_app();
    let dir = tempfile::tempdir().unwrap();
    git2::Repository::init(dir.path()).unwrap();
    app.navigation_tabs.project_path = Some(dir.path().to_string_lossy().into_owned());
    app.session_state.active_session_id = Some("s".into());
    let ctx = stream::changes::context(&app).unwrap();
    let request = app.session_state.changes.details(&ctx, Some("u"), None).unwrap();
    let _ = super::diff::open(&mut app, &ctx, "u".into(), None);
    let _ = stream::update(&mut app, ChatMessage::SessionChangesLoaded(request.failed()));
    assert!(matches!(app.session_state.changes.detail(&ctx, Some("u"), None), Some(Load::Failed)));
    let epoch = super::diff::panel(&app).unwrap().epoch;
    let _ = super::diff::action(&mut app, epoch, ChangeAction::Git);
    assert!(super::diff::panel(&app).is_none());
    let _ = update(&mut app, GitMessage::FocusFile("git.rs".into()));
    assert_eq!(app.git.git_focused_file.as_deref(), Some("git.rs"));
}

#[cfg(not(target_arch = "wasm32"))]
#[tokio::test]
async fn session_changes_readonly_flow() {
    use crate::app::message::{ChatMessage, chat::stream};
    use desktop_session::session_gateway::changes::{CardAction, Load};
    use desktop_workspace::workspace_state::ChangeAction;
    use serde_json::json;
    use std::fs;

    // Keep bootstrap settings and all requests isolated from the running desktop.
    const CHILD: &str = "SHIJU_READONLY_FLOW_CHILD";
    if std::env::var_os(CHILD).is_none() {
        let home = tempfile::tempdir().unwrap();
        let name = format!(
            "{}::session_changes_readonly_flow",
            module_path!().split_once("::").unwrap().1
        );
        let output = std::process::Command::new(std::env::current_exe().unwrap())
            .args(["--exact", &name, "--test-threads=1"])
            .env(CHILD, "1")
            .env("HOME", home.path())
            .output()
            .unwrap();
        assert!(
            output.status.success() && String::from_utf8_lossy(&output.stdout).contains("1 passed"),
            "{} {}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        );
        return;
    }

    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    let mut config = config_ui::GatewayClientSystemSettingsConfig::default();
    config.set_servers(
        vec![config_ui::GatewayClientServerConfig {
            id: "history".into(),
            host: "127.0.0.1".into(),
            port,
            ..Default::default()
        }],
        "history".into(),
    );
    let bootstrap = config_runtime_paths::home_config_dir(std::env::var_os("HOME").unwrap())
        .join("gateway-client-bootstrap.json");
    fs::create_dir_all(bootstrap.parent().unwrap()).unwrap();
    fs::write(bootstrap, serde_json::to_vec(&config).unwrap()).unwrap();

    const PATH: &str = "文档/说明.txt";
    let dir = tempfile::tempdir().unwrap();
    let repo = git2::Repository::init(dir.path()).unwrap();
    let file = dir.path().join(PATH);
    fs::create_dir_all(file.parent().unwrap()).unwrap();
    fs::write(&file, "staged\n").unwrap();
    let mut index = repo.index().unwrap();
    index.add_path(std::path::Path::new(PATH)).unwrap();
    index.write().unwrap();
    fs::write(&file, "local\n").unwrap();
    let fingerprint = || (fs::read(&file).unwrap(), fs::read(repo.path().join("index")).unwrap());
    let before = fingerprint();

    let (tx, mut requests) = tokio::sync::mpsc::unbounded_channel();
    let router = axum::Router::new().fallback(move |method: axum::http::Method, uri: axum::http::Uri| {
        let tx = tx.clone();
        async move {
            tx.send((method, uri.clone())).unwrap();
            let fields = uri.query().unwrap_or_default().split('&');
            let turn = fields.clone().any(|v| v == "messageID=old");
            let hover = fields.clone().any(|v| v == "fileID=note");
            let mut note = json!({"fileID":"note","path":PATH,"status":"modified",
                "counts":{"additions":1,"deletions":0},"detail_available":true});
            if uri.path().ends_with("/details") {
                note["unified_diff"] = json!("--- a/文档/说明.txt\n+++ b/文档/说明.txt\n@@ -0,0 +1 @@\n+历史\n");
            }
            let mut files = vec![];
            if turn {
                if !hover {
                    files.push(json!({"fileID":"other","path":"a.txt","status":"modified","detail_available":false}));
                }
                files.push(note);
            }
            let scope = if turn { json!({"kind":"turn","messageID":"old"}) } else { json!({"kind":"session"}) };
            json!({"sessionID":"s","scope":scope,"revision":4,"coverage":"complete","files":files}).to_string()
        }
    });
    let server = tokio::spawn(async move { axum::serve(listener, router).await.unwrap() });
    let mut app = test_app();
    assert_eq!(crate::app::gateway_client_endpoint().port, port);
    app.navigation_tabs.project_path = Some(dir.path().display().to_string());
    app.session_state.active_session_id = Some("s".into());
    let ctx = stream::changes::context(&app).unwrap();
    let request = app.session_state.changes.request_summary(&ctx, Some("old")).unwrap();
    let summary = stream::changes::fetch(vec![request]);
    apply_change_response(&mut app, summary).await;
    let preview = stream::update(
        &mut app,
        ChatMessage::ChangeCard(CardAction::Preview {
            context: ctx.clone(),
            turn: "old".into(),
            file: "note".into(),
        }),
    );
    apply_change_response(&mut app, preview).await;
    let Some(Load::Ready(hover)) = app.session_state.changes.preview(&ctx, "old", "note") else {
        panic!("historical hover did not load");
    };
    assert!(hover.files[0].unified_diff.as_deref().unwrap().contains("+历史"));
    assert!(super::diff::panel(&app).is_none());
    let open = stream::update(
        &mut app,
        ChatMessage::ChangeCard(CardAction::Open {
            context: ctx.clone(),
            turn: "old".into(),
            file: Some("note".into()),
        }),
    );
    apply_change_response(&mut app, open).await;
    let panel = super::diff::panel(&app).unwrap();
    assert_eq!(panel.turn(), Some("old"));
    assert_eq!(panel.focused_path.as_deref(), Some(PATH));
    let epoch = panel.epoch;
    assert!(panel.directories.contains("chg:文档"));
    let _ = super::diff::action(&mut app, epoch, ChangeAction::Directory("chg:文档".into()));
    let refresh = super::diff::action(&mut app, epoch, ChangeAction::Refresh);
    apply_change_response(&mut app, refresh).await;
    assert!(!super::diff::panel(&app).unwrap().directories.contains("chg:文档"));

    let switch = stream::update(
        &mut app,
        ChatMessage::ChangeCard(CardAction::Panel { epoch, action: ChangeAction::Session }),
    );
    apply_change_response(&mut app, switch).await;
    let panel = super::diff::panel(&app).unwrap();
    assert!(panel.session && panel.paths.is_empty() && panel.focused_path.is_none());
    assert_eq!(panel.revision, Some(4));
    let _ = super::diff::action(&mut app, epoch, ChangeAction::Git);
    assert!(super::diff::panel(&app).unwrap().session);
    for stale in [
        GitMessage::ConfirmDiscardFile(PATH.into()),
        GitMessage::DiscardFile(PATH.into()),
        GitMessage::DiscardHunk(PATH.into(), 0),
        GitMessage::DiscardDiffSelection,
        GitMessage::ToggleStageFile(PATH.into(), true),
        GitMessage::StageAll,
        GitMessage::CommitAll,
    ] {
        assert!(iced_runtime::task::into_stream(update(&mut app, stale)).is_none());
    }
    assert!(app.git.file_to_discard.is_none() && app.git.staged_files_selected.is_empty());
    assert!(!app.git.git_commit_in_progress);
    app.git.git_commit_in_progress = true;
    let callback = update(&mut app, GitMessage::StageAllFinished(Ok(())));
    assert!(iced_runtime::task::into_stream(callback).is_none());
    assert!(!app.git.git_commit_in_progress);
    assert_eq!(before, fingerprint());
    for (endpoint, hover) in
        [
            ("summary", false),
            ("details", true),
            ("details", false),
            ("details", false),
            ("details", false),
        ]
    {
        let (method, uri) = requests.try_recv().unwrap();
        assert_eq!(method, axum::http::Method::GET);
        assert_eq!(uri.path(), format!("/v1/session/s/changes/{endpoint}"));
        assert_eq!(uri.query().unwrap_or_default().contains("fileID=note"), hover);
    }
    assert!(requests.try_recv().is_err());
    let epoch = super::diff::panel(&app).unwrap().epoch;
    let _ = super::diff::action(&mut app, epoch, ChangeAction::Git);
    assert!(super::diff::panel(&app).is_none());
    server.abort();
}

#[cfg(not(target_arch = "wasm32"))]
async fn apply_change_response(app: &mut App, task: iced::Task<Message>) {
    use crate::app::message::{ChatMessage, chat::stream};
    let mut messages =
        tokio::time::timeout(std::time::Duration::from_secs(10), collect_task_messages(task))
            .await
            .unwrap();
    assert_eq!(messages.len(), 1);
    let Message::Chat(chat) = messages.pop().unwrap() else {
        panic!("expected a change reply");
    };
    let reply @ ChatMessage::SessionChangesLoaded(_) = *chat else {
        panic!("expected a change reply");
    };
    let _ = stream::update(app, reply);
}

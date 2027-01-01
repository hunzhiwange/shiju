use super::{Event, Project, Tab, files, open_project, update};
use crate::app::App;
use desktop_file_tree::ProjectMessage;
use iced_code_editor::Message as EditorMessage;

#[test]
fn restored_git_workbench_waits_for_selection_to_load_projects() {
    use crate::app::message::ViewMessage;
    use crate::app::{Message, Screen};
    use gateway_desktop_settings::OPEN_PROJECT_TABS_PREF_KEY as TABS;

    let mut app = App::new().0;
    app.apply_bootstrap_app_config(serde_json::json!({(TABS): [{"id": Tab::Combined.id()}]}));
    assert_eq!(app.navigation_tabs.screen, Screen::Home);
    assert_eq!(app.git_workbench.projects_request, 0);
    assert!(!app.git_workbench.projects_loading);
    let _ = app.update(Message::View(Box::new(ViewMessage::TabSelected(Tab::Combined.id().into()))));
    assert_eq!(app.navigation_tabs.screen, Screen::GitWorkbench);
    assert!(app.git_workbench.projects_loading);
    assert_eq!(app.git_workbench.projects_request, 1);
    assert_eq!(app.navigation_tabs.open_tabs.len(), 2);
}

fn workbench_app() -> App {
    let mut app = App::new().0;
    app.git_workbench.endpoint = Some(crate::app::config::gateway_client_endpoint());
    app.git_workbench.projects = vec![
        Project { id: "demo".into(), name: "Demo".into(), directory: "/tmp/demo".into() },
        Project { id: "other".into(), name: "Other".into(), directory: "/tmp/other".into() },
    ];
    let _ = update(&mut app, Event::SelectProject("demo".into()));
    app
}

#[test]
fn remote_checkout_refresh_defers_worktrees_until_picker_open() {
    let mut app = App::new().0;
    let state = &mut app.git_workbench;
    state.endpoint = Some(super::GatewayEndpoint::new("remote.invalid", 14682));
    state.projects = vec![Project {
        id: "demo".into(),
        name: "Demo".into(),
        directory: "/remote/demo".into(),
    }];
    state.selected = Some("demo".into());
    let _ = super::refresh_checkout(state);
    assert!(state.git.git_changed_files_loading);
    assert!(!state.git.git_worktree_options_loading);
    assert!(state.git.git_worktree_options_project_path.is_none());

    let _ = super::update_git(&mut app, super::GitMessage::RefreshWorktreeOptions);
    assert!(app.git_workbench.git.git_worktree_options_loading);
    assert_eq!(
        app.git_workbench.git.git_worktree_options_project_path.as_deref(),
        Some("/remote/demo")
    );
}

fn file_event(app: &mut App, event: files::Event) {
    let epoch = app.git_workbench.epoch;
    let _ = update(app, Event::Files(epoch, event));
}

fn open_loaded_file(app: &mut App, path: &str) -> u64 {
    let _ = files::open_file(&mut app.git_workbench, path.into(), None);
    let id = app.git_workbench.files.active_preview().unwrap().id;
    file_event(
        app,
        files::Event::Opened(id, Ok(files::LoadedPreview::Text("fn main() {}".into(), false))),
    );
    id
}

#[tokio::test]
async fn checkout_picker_ignores_stale_queries_and_opens_the_matching_preview() {
    use crate::app::message::SearchMessage;

    let mut app = workbench_app();
    open_loaded_file(&mut app, "a.rs");
    file_event(&mut app, files::Event::PickFile);
    let epoch = app.git_workbench.epoch;
    assert_eq!(app.search.file_target, Some(desktop_search::FileTarget::Checkout(epoch)));
    let _ =
        crate::app::message::search::update(&mut app, SearchMessage::InputChanged("lib".into()));
    file_event(&mut app, files::Event::FilesFound("a".into(), Ok(vec!["a.rs".into()])));
    assert!(app.git_workbench.checkout_results(epoch).is_empty());
    file_event(&mut app, files::Event::FilesFound("lib".into(), Ok(vec!["src/lib.rs".into()])));
    let _ = crate::app::message::search::update(
        &mut app,
        SearchMessage::SelectFile("src/lib.rs".into()),
    );
    assert_eq!(app.git_workbench.files.active_preview().unwrap().path(), Some("src/lib.rs"));
    assert!(!app.search.show_search_overlay);
}

fn edit_file(app: &mut App, edit: &str) -> (u64, String) {
    let id = open_loaded_file(app, "a.rs");
    file_event(app, files::Event::Editor(id, EditorMessage::Paste(edit.into())));
    let document = app.git_workbench.files.active_preview().unwrap().editor().unwrap();
    assert!(document.dirty);
    (id, document.editor.content())
}

#[tokio::test]
async fn workbench_tabs_keep_their_layouts_and_share_unsaved_editors() {
    use crate::app::Message;
    use crate::app::message::ViewMessage;

    let mut app = workbench_app();
    app.preview_state.preview_auto_save_mode = crate::app::PreviewAutoSaveMode::Off;
    let select = |app: &mut App, tab: Tab| {
        let _ = app.update(Message::View(Box::new(ViewMessage::TabSelected(tab.id().into()))));
    };
    super::open_tab(&mut app, Tab::Combined);
    file_event(&mut app, files::Event::Tree(ProjectMessage::FileManagerShowChanges(false)));
    let (id, content) = edit_file(&mut app, "// shared\n");
    let epoch = app.git_workbench.epoch;
    app.git_workbench.files.file_filter = "a.rs".into();

    super::open_tab(&mut app, Tab::Changes);
    assert!(!app.git_workbench.show_editor);
    assert!(!app.git_workbench.files.show_all_files);
    assert!(app.git_workbench.files.file_filter.is_empty());
    let _ = update(&mut app, Event::ToggleSummary);
    let _ = app.update(Message::View(Box::new(ViewMessage::ToggleGitFilesFloating)));
    let _ = update(&mut app, Event::ToggleFilePanel);
    app.layout_drag.git_workbench_file_manager_width = Some(325.0);
    app.git_workbench.git.git_repository.history = true;

    super::open_tab(&mut app, Tab::Files);
    assert!(app.git_workbench.show_editor);
    assert!(app.git_workbench.files.show_all_files);
    assert!(!app.layout_drag.git_files_floating);
    assert!(!app.git_workbench.panel_hidden);
    assert!(app.git_workbench.git.show_git_diff_summary);
    assert_eq!(app.git_workbench.epoch, epoch);
    let preview = app.git_workbench.files.active_preview().unwrap();
    assert_eq!(preview.id, id);
    assert_eq!(preview.editor().unwrap().editor.content(), content);
    let changes = super::tabs::Pane::new(&app, Tab::Changes);
    assert!(!changes.show_editor && !changes.show_all_files);
    assert!(changes.git.history && !changes.git.show_summary);
    assert!(changes.layout.hidden && changes.layout.floating);
    assert_eq!(changes.layout.width, Some(325.0));

    select(&mut app, Tab::Combined);
    assert!(app.git_workbench.files.show_all_files);
    assert_eq!(app.git_workbench.files.file_filter, "a.rs");
    assert_eq!(app.git_workbench.files.previews.len(), 1);
    assert!(app.git_workbench.files.has_unsaved());
    select(&mut app, Tab::Changes);
    assert!(app.git_workbench.panel_hidden);
    let _ = update(&mut app, Event::ToggleFilePanel);
    assert!(!app.git_workbench.panel_hidden);
    assert!(app.layout_drag.git_files_floating);
    assert!(!app.git_workbench.git.show_git_diff_summary);
    assert!(app.git_workbench.git.git_repository.history);
}

#[tokio::test]
async fn file_actions_navigate_between_standalone_tabs_without_changing_the_combined_tab() {
    use desktop_editor::preview::message::TabFileAction;

    let mut app = workbench_app();
    app.git_workbench.repo = Some("/tmp/demo".into());
    super::open_tab(&mut app, Tab::Files);
    let id = open_loaded_file(&mut app, "a.rs");
    file_event(&mut app, files::Event::Tree(ProjectMessage::OpenChangedFile("a.rs".into())));
    assert_eq!(app.navigation_tabs.active_tab_id.as_deref(), Some(Tab::Changes.id()));
    assert!(!app.git_workbench.show_editor);
    assert_eq!(app.git_workbench.git.git_focused_file.as_deref(), Some("a.rs"));

    let _ = files::preview_diff_file(&mut app, "/tmp/demo/a.rs".into());
    file_event(&mut app, files::Event::PreviewFileAction(id, TabFileAction::RevealInFileTree));
    assert_eq!(app.navigation_tabs.active_tab_id.as_deref(), Some(Tab::Files.id()));
    assert!(app.git_workbench.files.show_all_files);
    let _ = update(&mut app, Event::SelectProject("other".into()));
    assert!(app.git_workbench.show_editor && app.git_workbench.files.show_all_files);
    super::open_tab(&mut app, Tab::Combined);
    let _ = update(&mut app, Event::SelectProject("demo".into()));
    assert!(!app.git_workbench.show_editor && !app.git_workbench.files.show_all_files);
}

#[tokio::test]
async fn project_switch_restores_clean_tabs_and_each_projects_file_selection() {
    let mut app = workbench_app();
    file_event(&mut app, files::Event::Tree(ProjectMessage::FileManagerShowChanges(false)));
    file_event(&mut app, files::Event::Tree(ProjectMessage::ToggleTreeDir("src".into())));
    let first = open_loaded_file(&mut app, "src/lib.rs");
    let second = open_loaded_file(&mut app, "README.md");
    file_event(&mut app, files::Event::SelectPreview(first));

    let _ = update(&mut app, Event::SelectProject("other".into()));
    assert!(!app.git_workbench.show_editor);
    let other = open_loaded_file(&mut app, "other.rs");
    file_event(&mut app, files::Event::Tree(ProjectMessage::FileManagerShowChanges(true)));
    app.git_workbench.repo = Some("/tmp/other".into());
    file_event(&mut app, files::Event::Tree(ProjectMessage::OpenChangedFile("other.rs".into())));

    let _ = update(&mut app, Event::SelectProject("demo".into()));
    let state = &app.git_workbench;
    assert!(state.show_editor);
    assert!(state.files.show_all_files);
    assert!(state.files.expanded.contains("src"));
    assert!(
        state.files.interaction.file_tree_selection.contains("/tmp/demo", "/tmp/demo/README.md")
    );
    assert_eq!(state.files.previews.iter().map(|tab| tab.id).collect::<Vec<_>>(), [first, second]);
    let preview = state.files.active_preview().unwrap();
    assert_eq!(preview.id, first);
    assert_eq!(preview.editor().unwrap().editor.content(), "fn main() {}");

    let _ = update(&mut app, Event::SelectProject("other".into()));
    assert!(!app.git_workbench.show_editor);
    assert!(!app.git_workbench.files.show_all_files);
    assert_eq!(app.git_workbench.files.active_preview().unwrap().id, other);
    assert_eq!(app.git_workbench.git.git_focused_file.as_deref(), Some("other.rs"));
    assert!(app.git_workbench.git.expanded_files_set.contains("other.rs"));
}

#[tokio::test]
async fn preview_read_can_finish_while_its_project_is_inactive() {
    let mut app = workbench_app();
    let _ = files::open_file(&mut app.git_workbench, "a.rs".into(), None);
    let id = app.git_workbench.files.active_preview().unwrap().id;
    let epoch = app.git_workbench.epoch;

    let _ = update(&mut app, Event::SelectProject("other".into()));
    let _ = update(
        &mut app,
        Event::Files(
            epoch,
            files::Event::Opened(id, Ok(files::LoadedPreview::Text("ready".into(), false))),
        ),
    );
    assert!(app.git_workbench.files.active_preview().is_none());

    let _ = update(&mut app, Event::SelectProject("demo".into()));
    let preview = app.git_workbench.files.active_preview().unwrap();
    assert_eq!(preview.id, id);
    assert_eq!(preview.editor().unwrap().editor.content(), "ready");
}

#[tokio::test]
async fn project_switch_restores_unsaved_editors_in_their_original_checkouts() {
    let mut app = workbench_app();
    let worktree = "/tmp/demo-worktree";
    app.git_workbench.git.selected_git_worktree_directory = Some(worktree.into());
    app.git_workbench.files.root = Some(worktree.into());
    let (demo_id, demo_content) = edit_file(&mut app, "// demo\n");

    let _ = update(&mut app, Event::SelectProject("other".into()));
    assert_eq!(app.git_workbench.project_directory(), Some("/tmp/other"));
    assert!(app.git_workbench.files.active_preview().is_none());
    let (other_id, other_content) = edit_file(&mut app, "// other\n");
    assert_ne!(demo_id, other_id);

    app.git_workbench.projects_dirty = true;
    let _ = open_project(&mut app, "/tmp/demo".into());
    let state = &app.git_workbench;
    let catalog = Event::ProjectsReady(state.projects_request, Ok(state.projects.clone()));
    let _ = update(&mut app, catalog);
    assert_eq!(app.git_workbench.files.root.as_deref(), Some(worktree));
    assert!(app.git_workbench.show_editor);
    let demo = app.git_workbench.files.active_preview().unwrap();
    assert_eq!(demo.id, demo_id);
    assert_eq!(demo.editor().unwrap().editor.content(), demo_content);
    assert!(demo.editor().unwrap().dirty);

    let _ = update(&mut app, Event::SelectProject("other".into()));
    let other = app.git_workbench.files.active_preview().unwrap();
    assert_eq!(other.id, other_id);
    assert_eq!(other.editor().unwrap().editor.content(), other_content);
    assert!(other.editor().unwrap().dirty);
}

#[tokio::test]
async fn save_completion_updates_the_editor_in_the_previous_project() {
    let mut app = workbench_app();
    let (demo_id, saved_content) = edit_file(&mut app, "// save me\n");
    file_event(&mut app, files::Event::Editor(demo_id, EditorMessage::WriteRequested));

    let _ = update(&mut app, Event::SelectProject("other".into()));
    let (other_id, other_content) = edit_file(&mut app, "// keep this draft\n");
    let _ = update(&mut app, Event::FileSaved(demo_id, saved_content.clone(), Ok(())));
    let other = app.git_workbench.files.active_preview().unwrap();
    assert_eq!(other.id, other_id);
    assert_eq!(other.editor().unwrap().editor.content(), other_content);
    assert!(other.editor().unwrap().dirty);

    let _ = update(&mut app, Event::SelectProject("demo".into()));
    let demo = app.git_workbench.files.active_preview().unwrap();
    assert_eq!(demo.id, demo_id);
    assert_eq!(demo.editor().unwrap().editor.content(), saved_content);
    assert!(!app.git_workbench.files.has_unsaved());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn showing_changes_reloads_both_sides_of_external_directory_rename() {
    use super::GitMessage;
    use crate::app::Message;
    use iced_runtime::futures::futures::StreamExt;

    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let repo = git2::Repository::init(root).unwrap();
    std::fs::create_dir_all(root.join("old/docs")).unwrap();
    std::fs::write(root.join("old/docs/file.md"), "line\n").unwrap();
    let mut index = repo.index().unwrap();
    index.add_path(std::path::Path::new("old/docs/file.md")).unwrap();
    index.write().unwrap();
    let tree = repo.find_tree(index.write_tree().unwrap()).unwrap();
    let author = git2::Signature::now("Test", "test@example.com").unwrap();
    repo.commit(Some("HEAD"), &author, &author, "initial", &tree, &[]).unwrap();

    let mut app = workbench_app();
    let path = root.to_str().unwrap().to_owned();
    app.git_workbench.repo = Some(path.clone());
    app.git_workbench.git.git_repository.repo_path = Some(path);
    std::fs::rename(root.join("old"), root.join("new")).unwrap();

    let mut tasks = vec![super::update_git(&mut app, GitMessage::ShowHistory(false))];
    while let Some(task) = tasks.pop() {
        let Some(mut stream) = iced_runtime::task::into_stream(task) else { continue };
        while let Some(action) = stream.next().await {
            if let iced_runtime::Action::Output(Message::GitWorkbench(wb)) = action
                && let Event::Git(epoch, msg) = *wb
                && !matches!(*msg, GitMessage::RefreshRepository)
            {
                tasks.push(update(&mut app, Event::Git(epoch, msg)));
            }
        }
    }
    let git = &app.git_workbench.git;
    assert_eq!(git.git_changed_files, ["new/docs/file.md", "old/docs/file.md"]);
    assert_eq!(git.git_diff_file_metas.len(), 2);
    for (path, counts) in [("old/docs/file.md", (0, 1)), ("new/docs/file.md", (1, 0))] {
        let meta = git.git_diff_file_metas.iter().find(|meta| meta.path == path).unwrap();
        assert_eq!((meta.insertions, meta.deletions), counts);
    }
}

#[test]
fn project_workspaces_evicts_least_recently_used_beyond_capacity() {
    let mut app = App::new().0;
    app.git_workbench.endpoint = Some(crate::app::config::gateway_client_endpoint());
    let total = super::MAX_PROJECT_WORKSPACES + 4;
    app.git_workbench.projects = (0..total)
        .map(|i| Project {
            id: format!("p-{i}"),
            name: format!("Project {i}"),
            directory: format!("/tmp/git-lru-{i}"),
        })
        .collect();

    for i in 0..total {
        let _ = update(&mut app, Event::SelectProject(format!("p-{i}")));
        if i == 2 {
            // Re-visit p-0 so p-1 becomes the oldest parked workspace.
            let _ = update(&mut app, Event::SelectProject("p-0".into()));
            let _ = update(&mut app, Event::SelectProject("p-2".into()));
        }
    }

    assert!(app.git_workbench.project_workspaces.len() <= super::MAX_PROJECT_WORKSPACES);
    assert!(!app.git_workbench.project_workspaces.contains_key("/tmp/git-lru-1"));
    assert!(
        app.git_workbench
            .project_workspaces
            .contains_key(&format!("/tmp/git-lru-{}", total - 2))
    );
}

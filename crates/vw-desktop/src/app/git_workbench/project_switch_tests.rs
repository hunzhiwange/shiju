use super::{Event, Project, files, open_project, update};
use crate::app::App;
use iced_code_editor::Message as EditorMessage;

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

fn file_event(app: &mut App, event: files::Event) {
    let epoch = app.git_workbench.epoch;
    let _ = update(app, Event::Files(epoch, event));
}

fn edit_file(app: &mut App, edit: &str) -> (u64, String) {
    let _ = files::open_file(&mut app.git_workbench, "a.rs".into(), None);
    let id = app.git_workbench.files.active_preview().unwrap().id;
    file_event(app, files::Event::Opened(id, Ok(("fn main() {}".into(), false))));
    file_event(app, files::Event::Editor(id, EditorMessage::Paste(edit.into())));
    let document = app.git_workbench.files.active_preview().unwrap().editor().unwrap();
    assert!(document.dirty);
    (id, document.editor.content())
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

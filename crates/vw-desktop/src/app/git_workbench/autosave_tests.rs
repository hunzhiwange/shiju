use super::super::{Event as WorkbenchEvent, Project};
use super::*;
use crate::app::message::ViewMessage;
use iced_code_editor::Message as EditorMessage;

fn app(mode: PreviewAutoSaveMode) -> App {
    let mut app = App::new().0;
    app.preview_state.preview_auto_save_mode = mode;
    app.navigation_tabs.screen = Screen::GitWorkbench;
    app.git_workbench.endpoint = Some(crate::app::config::gateway_client_endpoint());
    app.git_workbench.projects = vec![
        Project { id: "first".into(), name: "First".into(), directory: "/tmp/first".into() },
        Project { id: "second".into(), name: "Second".into(), directory: "/tmp/second".into() },
    ];
    let _ = super::super::update(&mut app, WorkbenchEvent::SelectProject("first".into()));
    app
}

fn open(app: &mut App, path: &str) -> u64 {
    let _ = open_file(&mut app.git_workbench, path.into(), None);
    let id = app.git_workbench.files.active_preview().unwrap().id;
    let _ = update(app, Event::Opened(id, Ok(LoadedPreview::Text(String::new(), false))));
    id
}

fn edit(app: &mut App, id: u64, text: &str) -> Task<Message> {
    update(app, Event::Editor(id, EditorMessage::Paste(text.into())))
}

fn document(app: &mut App, id: u64) -> &mut Document {
    app.git_workbench.editor_save_target(id).unwrap().1.document().unwrap()
}

#[tokio::test]
async fn delayed_save_debounces_per_file_and_serializes_follow_up() {
    let mut app = app(PreviewAutoSaveMode::AfterDelay);
    let first = open(&mut app, "first.txt");
    assert!(edit(&mut app, first, "a").units() > 0);
    let stale_revision = document(&mut app, first).auto_save_revision;
    assert!(edit(&mut app, first, "b").units() > 0);
    let revision = document(&mut app, first).auto_save_revision;
    let second = open(&mut app, "second.txt");
    let _ = edit(&mut app, second, "x");
    let second_revision = document(&mut app, second).auto_save_revision;

    assert_eq!(auto_save_elapsed(&mut app, first, stale_revision).units(), 0);
    assert!(auto_save_elapsed(&mut app, first, revision).units() > 0);
    assert!(auto_save_elapsed(&mut app, second, second_revision).units() > 0);

    let first_write = document(&mut app, first).editor.content();
    let _ = edit(&mut app, first, "c");
    let latest_revision = document(&mut app, first).auto_save_revision;
    assert_eq!(auto_save_elapsed(&mut app, first, latest_revision).units(), 0);
    assert!(document(&mut app, first).pending_save == Some(SaveKind::Automatic));
    let _ = finish_save(&mut app, first, first_write.clone(), Ok(()));
    let first_document = document(&mut app, first);
    assert_eq!(first_document.saved_content, first_write);
    assert!(first_document.dirty);
    assert!(first_document.saving == Some(SaveKind::Automatic));
    assert!(first_document.pending_save.is_none());
}

#[tokio::test]
async fn focus_change_saves_original_checkout_after_switching_projects() {
    let mut app = app(PreviewAutoSaveMode::OnFocusChange);
    let worktree = "/tmp/first-worktree";
    app.git_workbench.git.selected_git_worktree_directory = Some(worktree.into());
    app.git_workbench.files.root = Some(worktree.into());
    let first = open(&mut app, "readme.txt");
    let _ = edit(&mut app, first, "draft");
    assert!(document(&mut app, first).saving.is_none());
    assert_eq!(visible_editor(&app), Some(first));

    let _ = app.update(message(WorkbenchEvent::SelectProject("second".into())));
    let (directory, tab) = app.git_workbench.editor_save_target(first).unwrap();
    assert_eq!(directory, worktree);
    assert!(tab.editor().unwrap().saving == Some(SaveKind::Automatic));
}

#[tokio::test]
async fn window_mode_saves_dirty_tabs_only_when_window_loses_focus() {
    let mut app = app(PreviewAutoSaveMode::OnWindowChange);
    let first = open(&mut app, "first.txt");
    let _ = edit(&mut app, first, "a");
    let _ = update(&mut app, Event::Editor(first, EditorMessage::CanvasFocusLost));
    assert!(document(&mut app, first).saving.is_none());
    let second = open(&mut app, "second.txt");
    let _ = edit(&mut app, second, "b");
    let clean = open(&mut app, "clean.txt");

    let main = iced::window::Id::unique();
    app.main_window_id = Some(main);
    let _ = app.update(Message::View(Box::new(ViewMessage::WindowUnfocused(iced::window::Id::unique()))));
    assert!(document(&mut app, second).saving.is_none());
    let _ = app.update(Message::View(Box::new(ViewMessage::WindowUnfocused(main))));
    assert!(document(&mut app, first).saving == Some(SaveKind::Automatic));
    assert!(document(&mut app, second).saving == Some(SaveKind::Automatic));
    assert!(document(&mut app, clean).saving.is_none());
}

#[tokio::test]
async fn closing_dirty_tabs_waits_for_the_save_result() {
    let mut app = app(PreviewAutoSaveMode::OnFocusChange);
    let first = open(&mut app, "first.txt");
    let _ = edit(&mut app, first, "a");
    let second = open(&mut app, "second.txt");
    let _ = edit(&mut app, second, "b");

    assert!(update(&mut app, Event::ClosePreviews(PreviewGroup::All)).units() > 0);
    assert_eq!(app.git_workbench.files.previews.len(), 2);
    assert!(app.git_workbench.files.closing_preview_id.is_none());
    let first_content = document(&mut app, first).editor.content();
    let _ = finish_save(&mut app, first, first_content, Ok(()));
    assert_eq!(app.git_workbench.files.previews.len(), 1);
    assert!(document(&mut app, second).saving == Some(SaveKind::Automatic));

    let second_content = document(&mut app, second).editor.content();
    let _ = finish_save(&mut app, second, second_content, Err("write failed".into()));
    assert_eq!(app.git_workbench.files.closing_preview_id, Some(second));
    assert!(document(&mut app, second).dirty);
    assert_eq!(document(&mut app, second).editor.content(), "b");
}

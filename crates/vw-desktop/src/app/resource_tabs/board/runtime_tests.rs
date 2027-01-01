use super::*;
use crate::app::message::TaskBoardMessage;
use crate::app::resource_tabs::{self as tabs, Event, tests::project};

fn open(app: &mut App) -> u64 {
    let _ = tabs::update(app, Event::New);
    let id = tabs::active_launcher(app).unwrap();
    let _ = tabs::update(app, Event::OpenBoard(id));
    id
}

#[test]
fn late_board_events_are_delivered_only_to_the_original_instance() {
    let mut app = project();
    let first = open(&mut app);
    let token = app.resource_tabs.boards.token().unwrap();
    let second = open(&mut app);
    let event = || Message::TaskBoard(Box::new(TaskBoardMessage::SearchWorkTasks(Some("first".into()))));
    let _ = app.update(wrap(Some(token), event()));
    assert!(app.task_board.work_search.is_none());
    assert_eq!(app.resource_tabs.boards.slots[&first].pending.len(), 1);
    assert!(app.resource_tabs.boards.slots[&second].pending.is_empty());
    let _ = tabs::update(&mut app, Event::Select(first));
    let _ = tabs::apps::activate(&mut app);
    let delayed = app.resource_tabs.boards.slots.get_mut(&first).unwrap().pending.pop().unwrap();
    let _ = app.update(wrap(Some(token), delayed));
    assert_eq!(app.task_board.work_search.as_deref(), Some("first"));
    let _ = change_project(&mut app, first, "/workspace/other");
    let _ = app.update(wrap(Some(token), event()));
    assert!(app.task_board.work_search.is_none());
    let _ = tabs::update(&mut app, Event::Close(first));
    let _ = app.update(wrap(Some(token), event()));
    assert!(app.task_board.work_search.is_none());
    assert!(!app.resource_tabs.boards.slots.contains_key(&first));
}

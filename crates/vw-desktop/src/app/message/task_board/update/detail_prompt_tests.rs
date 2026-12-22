use super::{App, Event, Operation, update_event};
use desktop_editor::components::markdown_editor::TaskToggle;
use desktop_task_model::Task;

#[test]
fn toggling_a_draft_can_be_cancelled_while_the_detail_body_saves_directly() {
    let (mut app, _) = App::new();
    let mut task = Task::new(42);
    task.prompt = "- [ ] 需求".into();
    app.navigation_tabs.project_path = Some("/project".into());
    app.task_board.detail.project = "/project".into();
    app.task_board.detail.task_id = task.id.clone();
    app.task_board.task_board_viewing_logs = Some(task);
    let toggle = TaskToggle { index: 0, checked: true };

    let _ = update_event(&mut app, Event::StartPromptEdit);
    let _ = update_event(&mut app, Event::PreviewPrompt(true));
    let _ = update_event(&mut app, Event::ToggleDraftTask(toggle));
    let draft = app.task_board.detail.prompt_draft.as_ref().unwrap();
    assert_eq!(draft.body.text(), "- [x] 需求");
    assert!(draft.preview.is_some());
    assert!(app.task_board.detail.request.is_none());
    let _ = update_event(&mut app, Event::CancelPromptEdit);
    assert_eq!(app.task_board.task_board_viewing_logs.as_ref().unwrap().prompt, "- [ ] 需求");

    let _ = update_event(&mut app, Event::TogglePromptTask(toggle));
    let (request, operation) = app.task_board.detail.request.unwrap();
    assert_eq!(operation, Operation::SavePrompt);
    let _ = update_event(&mut app, Event::PromptSaved { request, result: Ok("- [x] 需求".into()) });
    assert_eq!(app.task_board.task_board_viewing_logs.as_ref().unwrap().prompt, "- [x] 需求");
}

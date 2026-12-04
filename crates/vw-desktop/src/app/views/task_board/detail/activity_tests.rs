use super::{ActivityTab, App, I18n, Task, view};
use iced::advanced::widget::Tree;
use serde_json::json;

#[test]
fn switching_activity_tabs_reconciles_interactive_work_log_widgets() {
    let (mut app, _) = App::new();
    let i18n = I18n::new(app.general_settings.desktop_locale);
    let mut task = Task::new(20);
    task.logs.clear();
    let timestamp = 1_735_689_600_000_i64;
    app.task_board.detail.data = Some(
        serde_json::from_value(json!({
            "created_at_ms": timestamp,
            "updated_at_ms": timestamp,
            "collaboration": {
                "time_tracking": {
                    "work_logs": [{
                        "id": "work-log-1",
                        "revision": 1,
                        "author": "author",
                        "started_at_ms": timestamp,
                        "spent_minutes": 15,
                        "description": "记录工时",
                        "created_at_ms": timestamp,
                        "can_manage": true,
                    }],
                },
            },
        }))
        .expect("valid task detail with an editable work log"),
    );

    let mut tree = Tree::new(view(&app, i18n, &task, None).as_widget());
    for tab in [ActivityTab::Activity, ActivityTab::All] {
        app.task_board.detail.activity_tab = tab;
        let activity = view(&app, i18n, &task, None);
        let fresh = Tree::new(activity.as_widget());
        tree.diff(activity.as_widget());

        assert_widget_tags(tree.children.last().unwrap(), fresh.children.last().unwrap());
    }
}

fn assert_widget_tags(actual: &Tree, expected: &Tree) {
    assert_eq!(actual.tag, expected.tag);
    assert_eq!(actual.children.len(), expected.children.len());
    for (actual, expected) in actual.children.iter().zip(&expected.children) {
        assert_widget_tags(actual, expected);
    }
}

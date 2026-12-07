use super::{ActivityTab, App, I18n, Task, view};
use iced::advanced::widget::Tree;
use serde_json::json;

#[test]
fn local_task_activity_uses_the_signed_in_profile_name() {
    use super::activity_author;
    use crate::app::account::{
        AccountIdentity, AccountOrigin, AccountProfile, AccountRepository, SecretSkey,
        VerifiedAccount,
    };
    use vw_api_transport::id::DEFAULT_USER_ID;

    let (mut app, _) = App::new();
    app.gateway_client_settings = Default::default();
    let i18n = I18n::new(app.general_settings.desktop_locale);
    let local_user = i18n.__("本地用户");
    assert_eq!(activity_author(&app, i18n, DEFAULT_USER_ID), local_user);

    let mut accounts = AccountRepository::default();
    accounts.upsert_verified(
        VerifiedAccount::from_parts_with_profile(
            AccountIdentity::from_profile("示例公司", "enabled").unwrap(),
            AccountProfile::new("enabled", "陈小雨", "xiaoyu", "enabled", vec![], vec![]).unwrap(),
            SecretSkey::new("fixture-key").unwrap(),
        ),
        AccountOrigin::BrowserLogin,
    );
    app.account.replace_repository(accounts.clone());
    assert_eq!(activity_author(&app, i18n, DEFAULT_USER_ID), "陈小雨");
    assert_eq!(activity_author(&app, i18n, "another-user"), "another-user");

    app.gateway_client_settings.servers[0].user_id = "named-user".into();
    assert_eq!(activity_author(&app, i18n, DEFAULT_USER_ID), local_user);
    app.gateway_client_settings.servers[0].user_id = DEFAULT_USER_ID.into();
    app.gateway_client_settings.servers[0].host = "gateway.example.invalid".into();
    assert_eq!(activity_author(&app, i18n, DEFAULT_USER_ID), local_user);

    app.gateway_client_settings = Default::default();
    accounts.sign_out();
    app.account.replace_repository(accounts);
    assert_eq!(activity_author(&app, i18n, DEFAULT_USER_ID), local_user);
}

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

#[test]
fn main_execution_row_has_one_log_action_in_both_activity_tabs() {
    let (mut app, _) = App::new();
    let i18n = I18n::new(app.general_settings.desktop_locale);
    let task = Task::new(20);
    app.navigation_tabs.project_path = Some("/project".into());
    app.task_board.task_board_viewing_logs = Some(task.clone());
    app.task_board.execution_sessions.scope =
        Some(("/project".into(), task.id.clone(), app.session_state.gateway_user_generation));
    let run: vw_api_agent_scheduler::AgentSchedulerTaskExecutionDto =
        serde_json::from_value(json!({
            "run_id": "run-1", "session_id": "session-1", "started_at_ms": 1_735_689_600_000_i64,
            "stage": "succeeded", "steps": [{"index": 0, "completed": true}],
        }))
        .unwrap();
    let button: iced::Element<'_, crate::app::Message> =
        iced::widget::button(iced::widget::text("log")).into();
    let button_tag = button.as_widget().tag();

    fn button_count(tree: &Tree, tag: iced::advanced::widget::tree::Tag) -> usize {
        usize::from(tree.tag == tag)
            + tree.children.iter().map(|child| button_count(child, tag)).sum::<usize>()
    }

    for tab in [ActivityTab::Activity, ActivityTab::All] {
        app.task_board.detail.activity_tab = tab;
        app.task_board.execution_sessions.runs.clear();
        let mut timeline = Tree::new(view(&app, i18n, &task, None).as_widget());
        let before = button_count(&timeline, button_tag);
        app.task_board.execution_sessions.runs.push(run.clone());
        timeline.diff(view(&app, i18n, &task, None).as_widget());
        assert_eq!(button_count(&timeline, button_tag), before + 1, "in {tab:?}");
    }
}

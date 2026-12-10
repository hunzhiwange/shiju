//! 工位分区的响应式布局测试。
use desktop_task_executor::executor::state::{WorktreeSlotSnapshot, WorktreeState};
use iced::{Length, Theme};

use crate::control::test_support::{TestApp as App, assert_element_draws};

use super::*;

fn slot(id: &str, state: WorktreeState) -> WorktreeSlotSnapshot {
    WorktreeSlotSnapshot {
        agent_id: None,
        run_id: None,
        id: id.to_string(),
        path: format!("/tmp/{id}"),
        branch: format!("feature/{id}"),
        state,
        leased_task_id: matches!(state, WorktreeState::Busy).then(|| format!("task-{id}")),
        taint_reason: matches!(state, WorktreeState::Tainted).then(|| "dirty checkout".to_string()),
    }
}

#[test]
fn floor_only_shows_maintenance_section_when_it_has_slots() {
    let app = App::new().0;
    let tainted = slot("tainted", WorktreeState::Tainted);
    let empty = build_worktree_floor(&app.view(), Vec::new(), Vec::new());
    let with_maintenance = build_worktree_floor(&app.view(), Vec::new(), vec![&tainted]);

    assert_eq!(empty.as_widget().size().width, Length::Fill);
    assert_eq!(empty.as_widget().children().len(), 1);
    assert_eq!(with_maintenance.as_widget().children().len(), 2);
}

#[tokio::test(flavor = "multi_thread")]
async fn floor_draws_single_double_and_triple_column_layouts() {
    let idle = slot("idle", WorktreeState::Idle);
    let busy = slot("busy", WorktreeState::Busy);
    let tainted = slot("tainted", WorktreeState::Tainted);
    let mut app = App::new().0;

    for width in [320.0, 620.0, 960.0] {
        app.viewport_width = width;
        for theme in [Theme::Dark, Theme::Light] {
            assert_element_draws(
                build_worktree_floor(&app.view(), vec![&idle, &busy], vec![&tainted]),
                &theme,
                width,
            )
            .await;
        }
    }
}

//! 工位与任务概览的明暗主题及窄屏绘制测试。
use iced::Theme;

use crate::control::test_support::{TestApp, assert_element_draws};

use super::*;

#[test]
fn summary_metric_fills_its_grid_column() {
    let element = metric("执行中", 42, Tone::Blue, 28);
    assert_eq!(element.as_widget().size().width, Length::FillPortion(1));
    assert_eq!(element.as_widget().children().len(), 2);
}

#[tokio::test(flavor = "multi_thread")]
async fn summaries_draw_at_narrow_and_wide_widths() {
    let snapshot = WorktreePoolSnapshot {
        repo_root: "/repo".into(),
        pool_root: "/repo/.worktrees".into(),
        base_branch: "main".into(),
        idle_count: 2,
        busy_count: 1,
        tainted_count: 0,
        recycling_count: 1,
        dead_count: 0,
        merge_target_locks: Vec::new(),
        slots: Vec::new(),
    };
    let mut app = TestApp::new().0;
    let i18n = I18n::new(config_ui::DesktopLocale::English);
    for width in [320.0, 920.0] {
        app.viewport_width = width;
        for theme in [Theme::Light, Theme::Dark] {
            let summaries =
                column![worktree_summary(i18n, width, &snapshot), task_summary(i18n, &app.view())];
            assert_element_draws(summaries.into(), &theme, width).await;
        }
    }
}

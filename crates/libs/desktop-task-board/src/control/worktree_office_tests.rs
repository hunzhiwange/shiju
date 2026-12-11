//! 员工看板的集成测试，覆盖空快照及全部工位状态分组。
//! 真实绘制用于确认工位分区在明暗主题下均保持有效布局。
use std::collections::HashMap;

use iced::advanced::renderer::Headless;
use iced::{Background, Color, Length, Theme};

use super::*;
use crate::control::test_support::TestApp as App;
use desktop_task_executor::executor::state::WorktreeSlotSnapshot;
use desktop_task_model::Task;
use vw_api_task::{
    TaskPoolWorkflowSnapshotDto, TaskPoolWorkflowStatusCategoryDto as Category,
    TaskPoolWorkflowStatusDto, TaskPoolWorkflowStepDto, TaskPoolWorkflowStepHandoffDto,
};

const EPSILON: f32 = 0.000_01;

fn test_app() -> App {
    App::new().0
}

fn task(id: &str, status: TaskStatus, deleted: bool, archived: bool) -> Task {
    let mut task = Task::new(1);
    task.id = id.to_string();
    task.status = status;
    task.deleted = deleted;
    task.archived = archived;
    task
}

fn slot(id: &str, state: WorktreeState) -> WorktreeSlotSnapshot {
    WorktreeSlotSnapshot {
        agent_id: None,
        run_id: None,
        id: id.to_string(),
        path: format!("/tmp/{id}"),
        branch: format!("task/{id}"),
        state,
        leased_task_id: matches!(state, WorktreeState::Busy).then(|| format!("task-{id}")),
        taint_reason: matches!(state, WorktreeState::Tainted).then(|| "dirty tree".to_string()),
    }
}

fn snapshot(slots: Vec<WorktreeSlotSnapshot>) -> WorktreePoolSnapshot {
    WorktreePoolSnapshot {
        repo_root: "/repo".to_string(),
        pool_root: "/repo/.worktrees".to_string(),
        base_branch: "main".to_string(),
        idle_count: slots.iter().filter(|slot| slot.state == WorktreeState::Idle).count(),
        busy_count: slots.iter().filter(|slot| slot.state == WorktreeState::Busy).count(),
        tainted_count: slots.iter().filter(|slot| slot.state == WorktreeState::Tainted).count(),
        recycling_count: slots.iter().filter(|slot| slot.state == WorktreeState::Recycling).count(),
        dead_count: slots.iter().filter(|slot| slot.state == WorktreeState::Dead).count(),
        merge_target_locks: Vec::new(),
        slots,
    }
}

fn background_color(style: &iced::widget::container::Style) -> Color {
    match &style.background {
        Some(Background::Color(color)) => *color,
        other => panic!("expected color background, got {other:?}"),
    }
}

fn assert_close(actual: f32, expected: f32) {
    assert!((actual - expected).abs() <= EPSILON, "expected {actual} to be close to {expected}");
}

async fn assert_element_draws(mut element: Element<'_, Message>) {
    let mut renderer = <iced::Renderer as Headless>::new(
        iced::Font::DEFAULT,
        iced::Pixels(16.0),
        Some("tiny-skia"),
    )
    .await
    .expect("tiny-skia headless renderer should be available");
    let mut tree = iced::advanced::widget::Tree::new(element.as_widget());
    let viewport = iced::Rectangle::with_size(iced::Size::new(640.0, 480.0));
    let node = element.as_widget_mut().layout(
        &mut tree,
        &renderer,
        &iced::advanced::layout::Limits::new(iced::Size::ZERO, viewport.size()),
    );

    element.as_widget().draw(
        &tree,
        &mut renderer,
        &Theme::Dark,
        &iced::advanced::renderer::Style::default(),
        iced::advanced::Layout::new(&node),
        iced::mouse::Cursor::Unavailable,
        &viewport,
    );

    let pixels = renderer.screenshot(iced::Size::new(640, 480), 1.0, Color::TRANSPARENT);
    assert!(pixels.as_chunks::<4>().0.iter().any(|pixel| pixel[3] > 0));
}

#[test]
fn office_panels_distinguish_light_and_dark_themes() {
    let light = panel_style(&Theme::Light);
    let dark = panel_style(&Theme::Dark);

    assert_ne!(background_color(&light), background_color(&dark));
    assert_close(light.border.width, 1.0);
    assert_close(dark.border.width, 1.0);
    assert_close(light.border.radius.top_left, 12.0);
    assert_close(dark.border.radius.top_left, 12.0);
}

#[test]
fn office_builds_empty_snapshot_as_fill_width_panel() {
    let app = test_app();
    let snapshot = snapshot(Vec::new());

    let office = build_worktree_pixel_office(&app.view(), &snapshot);

    assert_eq!(office.as_widget().size().width, Length::Fill);
}

#[test]
fn office_builds_all_worktree_state_groups() {
    let app = test_app();
    let snapshot = snapshot(vec![
        slot("2", WorktreeState::Idle),
        slot("4", WorktreeState::Tainted),
        slot("6", WorktreeState::Busy),
        slot("8", WorktreeState::Recycling),
        slot("10", WorktreeState::Dead),
    ]);

    let office = build_worktree_pixel_office(&app.view(), &snapshot);
    let (active_slots, maintenance_slots) = group_worktree_slots(&snapshot.slots);
    let active_seats = active_slots.into_iter().map(|slot| slot.id.as_str()).collect::<Vec<_>>();
    let maintenance_seats =
        maintenance_slots.into_iter().map(|slot| slot.id.as_str()).collect::<Vec<_>>();

    assert_eq!(office.as_widget().size().width, Length::Fill);
    assert_eq!(active_seats, ["2", "6"]);
    assert_eq!(maintenance_seats, ["4", "8", "10"]);
}

#[tokio::test(flavor = "multi_thread")]
async fn office_draws_all_worktree_state_groups() {
    let mut app = test_app();
    app.viewport_width = 640.0;
    app.task_board_tasks = vec![
        task("pool", TaskStatus::Pool, false, false),
        task("running", TaskStatus::Running, false, false),
        task("completed", TaskStatus::Completed, false, false),
    ];
    let snapshot = snapshot(vec![
        slot("idle", WorktreeState::Idle),
        slot("busy", WorktreeState::Busy),
        slot("tainted", WorktreeState::Tainted),
        slot("recycling", WorktreeState::Recycling),
        slot("dead", WorktreeState::Dead),
    ]);

    assert_element_draws(build_worktree_pixel_office(&app.view(), &snapshot)).await;
}

#[test]
fn office_counts_visible_tasks_and_ignores_deleted_or_archived_tasks() {
    let mut app = test_app();
    let statuses = [
        TaskStatus::Pool,
        TaskStatus::Pending,
        TaskStatus::Running,
        TaskStatus::Paused,
        TaskStatus::Failed,
        TaskStatus::CodeComplete,
        TaskStatus::PrSubmitted,
        TaskStatus::Completed,
        TaskStatus::Archived,
    ];
    for (index, status) in statuses.into_iter().enumerate() {
        app.task_board_tasks.push(task(&format!("visible-{index}"), status, false, false));
        app.task_board_tasks.push(task(&format!("deleted-{index}"), status, true, false));
        app.task_board_tasks.push(task(&format!("archived-{index}"), status, false, true));
    }
    let snapshot = snapshot(Vec::new());

    let office = build_worktree_pixel_office(&app.view(), &snapshot);

    assert_eq!(office.as_widget().size().width, Length::Fill);
    assert_eq!(
        summary::task_progress_counts(&app.view()),
        HashMap::from([
            (Category::Unstarted, 2),
            (Category::Started, 5),
            (Category::Done, 1),
            (Category::Closed, 1),
        ])
    );
}

#[test]
fn office_counts_custom_steps_using_the_selected_project_workflow() {
    let mut app = test_app();
    let definitions = [
        ("intake", Category::Unstarted),
        ("review", Category::Started),
        ("verify", Category::Started),
        ("delivered", Category::Done),
        ("declined", Category::Closed),
    ];
    let mut workflow = TaskPoolWorkflowSnapshotDto {
        id: "delivery".into(),
        label: "Delivery".into(),
        initial_status_key: "intake".into(),
        statuses: definitions
            .iter()
            .map(|&(key, category)| TaskPoolWorkflowStatusDto {
                key: key.into(),
                label: key.into(),
                category,
                enabled: true,
            })
            .collect(),
        steps: definitions
            .iter()
            .map(|&(key, _)| TaskPoolWorkflowStepDto {
                status_key: key.into(),
                handoff: TaskPoolWorkflowStepHandoffDto::KeepAssignee,
            })
            .collect(),
    };
    app.task_board_tasks = definitions
        .iter()
        .map(|&(key, _)| task(key, TaskStatus::Custom(key), false, false))
        .collect();

    app.task_board_settings.apply_workflow_snapshot(Some(workflow.clone()));
    assert_eq!(
        summary::task_progress_counts(&app.view()),
        HashMap::from([
            (Category::Unstarted, 1),
            (Category::Started, 2),
            (Category::Done, 1),
            (Category::Closed, 1),
        ])
    );

    workflow.id = "acceptance".into();
    workflow.statuses[1].category = Category::Done;
    app.task_board_settings.apply_workflow_snapshot(Some(workflow));
    let counts = summary::task_progress_counts(&app.view());
    assert_eq!(counts.get(&Category::Started), Some(&1));
    assert_eq!(counts.get(&Category::Done), Some(&2));
}

#[test]
fn task_pool_office_non_git_resolves_recorded_agent_identity() {
    let app = test_app();
    let mut employee = slot("logical-1", WorktreeState::Busy);
    employee.agent_id = Some("main".into());
    employee.run_id = Some("run-1".into());
    assert_eq!(
        super::super::helpers::employee_activity(&app.view(), &employee).key.as_deref(),
        Some("main")
    );
    let snapshot = snapshot(vec![employee]);
    let _ = build_worktree_pixel_office(&app.view(), &snapshot);
}

#[test]
fn task_pool_office_resource_changes_do_not_change_employee_count() {
    let app = test_app();
    let mut seats = snapshot(vec![slot("seat", WorktreeState::Busy)]);
    let before = group_worktree_slots(&seats.slots).0.len();
    seats.slots[0].path.clear();
    seats.slots[0].branch.clear();
    assert_eq!(group_worktree_slots(&seats.slots).0.len(), before);
    let _ = build_worktree_pixel_office(&app.view(), &seats);
}

#[test]
fn task_pool_office_empty_and_disabled_agents_render() {
    let app = test_app();
    let mut employee = slot("seat", WorktreeState::Busy);
    employee.agent_id = Some("disabled-agent".into());
    let activity = super::super::helpers::employee_activity(&app.view(), &employee);
    assert_eq!(activity.label, "disabled-agent");
    assert!(!activity.available);
    let seats = snapshot(vec![employee]);
    let _ = build_worktree_pixel_office(&app.view(), &seats);
    let empty = snapshot(vec![]);
    let _ = build_worktree_pixel_office(&app.view(), &empty);
}

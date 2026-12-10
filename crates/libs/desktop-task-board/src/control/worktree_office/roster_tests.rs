use super::*;
use desktop_task_model::Task;
use desktop_task_model::agent_activity::AgentEntry;

fn view(tasks: &[Task]) -> ControlView<'_> {
    ControlView {
        desktop_locale: Default::default(),
        viewport_width: 900.0,
        task_board_tasks: tasks,
        task_board_worktree_slot_recycle_in_flight: false,
        agent_entries: vec![
            AgentEntry { key: "writer", label: "写作助手", enabled: true },
            AgentEntry { key: "reviewer", label: "审阅助手", enabled: false },
        ],
    }
}

fn slot(id: &str, state: WorktreeState, agent_id: Option<&str>) -> WorktreeSlotSnapshot {
    WorktreeSlotSnapshot {
        id: id.to_owned(),
        path: String::new(),
        branch: String::new(),
        state,
        agent_id: agent_id.map(str::to_owned),
        run_id: None,
        leased_task_id: None,
        taint_reason: None,
    }
}

#[test]
fn configured_employees_stay_visible_with_empty_seats() {
    let app = view(&[]);
    let slots = [slot("empty-seat", WorktreeState::Idle, None)];
    let roster = employees(&app, &slots);

    assert_eq!(
        roster.iter().map(|(key, _)| key.as_str()).collect::<Vec<_>>(),
        [TASK_AGENT_MAIN, "writer", "reviewer",]
    );
    assert_eq!(roster[1].1.name, "写作助手");
    assert!(roster[1].1.available);
    assert!(!roster[2].1.available);
    assert!(roster.iter().all(|(_, person)| person.work.is_empty()));
}

#[test]
fn busy_seats_group_under_recorded_employee_even_without_a_configuration_entry() {
    let mut task = Task::new(1);
    task.agent = Some("recorded-agent".into());
    let mut leased_seat = slot("leased", WorktreeState::Busy, None);
    leased_seat.leased_task_id = Some(task.id.clone());
    let slots = [
        leased_seat,
        slot("parallel", WorktreeState::Busy, Some("recorded-agent")),
        slot("idle", WorktreeState::Idle, Some("writer")),
    ];
    let tasks = [task];
    let app = view(&tasks);
    let roster = employees(&app, &slots);

    assert_eq!(roster[0].0, "recorded-agent");
    assert_eq!(roster[0].1.work.len(), 2);
    assert!(!roster[0].1.available);
    assert!(roster.iter().skip(1).all(|(_, person)| person.work.is_empty()));
}

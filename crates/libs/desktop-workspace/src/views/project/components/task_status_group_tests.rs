use std::collections::BTreeSet;

use iced::Theme;
use iced::widget::button;

use super::super::custom_sections::{CustomSection, CustomSectionSortMode};
use super::super::session_row::SessionRowStatus;
use super::{
    CustomSectionHeaderSpec, HEADER_ACTION_BTN_SIZE, HEADER_ACTION_GAP, HEADER_ACTION_RIGHT_INSET,
    PinnedSectionHeaderSpec, TaskGroupKey, TaskStatusGroup, custom_section_group_header,
    header_action_button_style, partition_task_groups, partition_unified_task_groups_sorted,
    partition_unified_task_groups_sorted_with_order,
    partition_unified_task_groups_sorted_with_pinned_order,
    partition_unified_task_groups_sorted_with_status_orders, pinned_section_group_header,
    pinned_section_group_header_with_sort, task_status_group_header,
    task_status_group_header_style,
};

#[test]
fn classify_keeps_pinned_tasks_in_pinned_group_regardless_of_runtime_status() {
    for status in [
        SessionRowStatus::Idle,
        SessionRowStatus::NeedsConfirmation,
        SessionRowStatus::Running,
        SessionRowStatus::Queued(2),
        SessionRowStatus::Updated,
    ] {
        assert_eq!(TaskStatusGroup::classify(true, false, status), TaskStatusGroup::Pinned);
    }
    assert_eq!(
        TaskStatusGroup::classify(true, true, SessionRowStatus::NeedsConfirmation),
        TaskStatusGroup::NeedsConfirmation,
    );
    assert_eq!(
        TaskStatusGroup::classify(false, false, SessionRowStatus::NeedsConfirmation),
        TaskStatusGroup::NeedsConfirmation,
    );
    assert_eq!(
        TaskStatusGroup::classify(true, true, SessionRowStatus::Running),
        TaskStatusGroup::Running,
    );
    assert_eq!(
        TaskStatusGroup::classify(false, false, SessionRowStatus::Running),
        TaskStatusGroup::Running,
    );
    assert_eq!(
        TaskStatusGroup::classify(false, false, SessionRowStatus::Queued(1)),
        TaskStatusGroup::Pending,
    );
    assert_eq!(
        TaskStatusGroup::classify(false, false, SessionRowStatus::Updated),
        TaskStatusGroup::Unread,
    );
    assert_eq!(
        TaskStatusGroup::classify(false, false, SessionRowStatus::Idle),
        TaskStatusGroup::Completed,
    );
}

#[test]
fn parse_and_as_str_round_trip_all_status_groups() {
    for group in TaskStatusGroup::ALL {
        assert_eq!(TaskStatusGroup::parse(group.as_str()), Some(group));
        assert!(!group.label().is_empty());
    }
    assert_eq!(TaskStatusGroup::parse("unknown"), None);
    assert_eq!(TaskStatusGroup::NeedsConfirmation.as_str(), "needs_confirmation");
    assert_eq!(TaskStatusGroup::NeedsConfirmation.label(), "需要确认");
}

#[test]
fn unified_partition_orders_needs_confirmation_above_running() {
    let custom = vec![CustomSection::new("sec-a", "自定义")];
    let items = vec![
        ("done", None, TaskStatusGroup::Completed, 50u64),
        ("run", None, TaskStatusGroup::Running, 40u64),
        ("confirm", None, TaskStatusGroup::NeedsConfirmation, 30u64),
        ("custom-item", Some("sec-a"), TaskStatusGroup::Running, 20u64),
        ("pin", None, TaskStatusGroup::Pinned, 10u64),
    ];

    let partition = partition_unified_task_groups_sorted(
        items,
        10,
        &BTreeSet::new(),
        &BTreeSet::new(),
        &custom,
        false,
        |item| item.1,
        |item| item.2,
        |left, right| right.3.cmp(&left.3),
    );
    assert_eq!(
        partition.sections.iter().map(|s| s.key.clone()).collect::<Vec<_>>(),
        vec![
            TaskGroupKey::Status(TaskStatusGroup::Pinned),
            TaskGroupKey::Custom { id: "sec-a".into(), name: "自定义".into() },
            TaskGroupKey::Status(TaskStatusGroup::NeedsConfirmation),
            TaskGroupKey::Status(TaskStatusGroup::Running),
            TaskGroupKey::Status(TaskStatusGroup::Completed),
        ],
    );
    assert_eq!(partition.sections[2].items[0].0, "confirm");
}

#[test]
fn partition_omits_empty_groups_and_lets_collapsed_groups_free_visible_budget() {
    let items = vec![
        ("pin-1", TaskStatusGroup::Pinned),
        ("pin-2", TaskStatusGroup::Pinned),
        ("run-1", TaskStatusGroup::Running),
        ("done-1", TaskStatusGroup::Completed),
        ("done-2", TaskStatusGroup::Completed),
        ("done-3", TaskStatusGroup::Completed),
    ];

    let expanded = partition_task_groups(items.clone(), 4, &BTreeSet::new(), |item| item.1);
    assert_eq!(
        expanded.sections.iter().map(|section| section.group).collect::<Vec<_>>(),
        vec![TaskStatusGroup::Pinned, TaskStatusGroup::Running, TaskStatusGroup::Completed],
    );
    assert_eq!(expanded.sections[0].items.len(), 2);
    assert_eq!(expanded.sections[1].items.len(), 1);
    assert_eq!(expanded.sections[2].items.len(), 1);
    assert_eq!(expanded.hidden_count, 2);

    let collapsed = BTreeSet::from([TaskStatusGroup::Pinned]);
    let after_collapse = partition_task_groups(items, 4, &collapsed, |item| item.1);
    assert_eq!(
        after_collapse
            .sections
            .iter()
            .map(|section| (section.group, section.collapsed, section.items.len(), section.total))
            .collect::<Vec<_>>(),
        vec![
            (TaskStatusGroup::Pinned, true, 0, 2),
            (TaskStatusGroup::Running, false, 1, 1),
            (TaskStatusGroup::Completed, false, 3, 3),
        ],
    );
    assert_eq!(after_collapse.hidden_count, 0);
}

#[test]
fn unified_partition_places_custom_sections_after_pinned_and_keeps_empty_custom_sections() {
    let custom =
        vec![CustomSection::new("sec-a", "你好"), CustomSection::new("sec-empty", "空分区")];
    let items = vec![
        ("pin", None, TaskStatusGroup::Pinned, 10u64),
        ("custom-item", Some("sec-a"), TaskStatusGroup::Completed, 20u64),
        ("run", None, TaskStatusGroup::Running, 30u64),
        ("done", None, TaskStatusGroup::Completed, 40u64),
    ];

    let partition = partition_unified_task_groups_sorted(
        items,
        10,
        &BTreeSet::new(),
        &BTreeSet::new(),
        &custom,
        true,
        |item| item.1,
        |item| item.2,
        |left, right| right.3.cmp(&left.3),
    );
    assert_eq!(
        partition.sections.iter().map(|s| s.key.clone()).collect::<Vec<_>>(),
        vec![
            TaskGroupKey::Status(TaskStatusGroup::Pinned),
            TaskGroupKey::Custom { id: "sec-a".into(), name: "你好".into() },
            TaskGroupKey::Custom { id: "sec-empty".into(), name: "空分区".into() },
            TaskGroupKey::Status(TaskStatusGroup::Running),
            TaskGroupKey::Status(TaskStatusGroup::Completed),
        ],
    );
    assert_eq!(partition.sections[1].items[0].0, "custom-item");
    assert!(partition.sections[2].items.is_empty());
    assert_eq!(partition.sections[2].total, 0);
}

#[test]
fn unified_partition_honors_manual_section_order_and_preserves_unread_flag_when_collapsed() {
    let mut manual_sec = CustomSection::new("sec-manual", "你好");
    manual_sec.sort_mode = CustomSectionSortMode::Manual;
    manual_sec.manual_session_order = vec!["older".into(), "newest".into()];
    let custom = vec![manual_sec];

    let items = vec![
        ("newest", Some("sec-manual"), true, 100u64),
        ("older", Some("sec-manual"), false, 10u64),
        ("unranked", Some("sec-manual"), false, 50u64),
    ];

    let expanded = partition_unified_task_groups_sorted_with_order(
        items.clone(),
        10,
        &BTreeSet::new(),
        &BTreeSet::new(),
        &custom,
        true,
        |item| item.1,
        |item| item.0,
        |item| item.2,
        |_| TaskStatusGroup::Completed,
        |left, right| right.3.cmp(&left.3),
    );
    assert_eq!(
        expanded.sections[0].items.iter().map(|item| item.0).collect::<Vec<_>>(),
        vec!["older", "newest", "unranked"]
    );
    assert!(expanded.sections[0].has_unread);

    let collapsed_custom = BTreeSet::from(["sec-manual".to_owned()]);
    let collapsed = partition_unified_task_groups_sorted_with_order(
        items,
        10,
        &BTreeSet::new(),
        &collapsed_custom,
        &custom,
        true,
        |item| item.1,
        |item| item.0,
        |item| item.2,
        |_| TaskStatusGroup::Completed,
        |left, right| right.3.cmp(&left.3),
    );
    assert!(collapsed.sections[0].collapsed);
    assert!(collapsed.sections[0].items.is_empty());
    assert_eq!(collapsed.sections[0].total, 3);
    assert!(collapsed.sections[0].has_unread);
}

#[test]
fn header_builds_and_adapts_to_light_and_dark_themes() {
    let i18n = desktop_i18n::I18n::new(config_ui::DesktopLocale::SimplifiedChinese);
    for group in TaskStatusGroup::ALL {
        for collapsed in [false, true] {
            let element = task_status_group_header(i18n, group, collapsed, group);
            std::hint::black_box(element);
        }
    }
    for collapsed in [false, true] {
        let pinned = pinned_section_group_header(i18n, collapsed, 1u8, 2u8);
        std::hint::black_box(pinned);
        for menu_open in [false, true] {
            for sort_mode in [CustomSectionSortMode::Updated, CustomSectionSortMode::Manual] {
                let pinned_sorted = pinned_section_group_header_with_sort(
                    i18n,
                    PinnedSectionHeaderSpec {
                        collapsed,
                        sort_mode,
                        menu_open,
                        on_toggle: 1u8,
                        on_toggle_menu: 2u8,
                        on_close_menu: 3u8,
                        on_new_chat: 4u8,
                        on_sort_updated: 5u8,
                        on_sort_manual: 6u8,
                    },
                );
                std::hint::black_box(pinned_sorted);
            }
        }
    }
    for menu_open in [false, true] {
        for sort_mode in [CustomSectionSortMode::Updated, CustomSectionSortMode::Manual] {
            let custom = custom_section_group_header(
                i18n,
                CustomSectionHeaderSpec {
                    name: "你好".into(),
                    collapsed: false,
                    sort_mode,
                    has_unread: menu_open,
                    has_chats: true,
                    menu_open,
                    on_toggle: 1u8,
                    on_toggle_menu: 2u8,
                    on_close_menu: 3u8,
                    on_new_chat: Some(4u8),
                    on_rename: 5u8,
                    on_sort_updated: 6u8,
                    on_sort_manual: 7u8,
                    on_mark_all_read: 8u8,
                    on_archive_chats: 9u8,
                    on_create_section: 10u8,
                    on_delete_section: Some(11u8),
                },
            );
            std::hint::black_box(custom);
            let builtin = custom_section_group_header(
                i18n,
                CustomSectionHeaderSpec {
                    name: "已完成".into(),
                    collapsed: false,
                    sort_mode,
                    has_unread: false,
                    has_chats: true,
                    menu_open,
                    on_toggle: 1u8,
                    on_toggle_menu: 2u8,
                    on_close_menu: 3u8,
                    on_new_chat: None,
                    on_rename: 5u8,
                    on_sort_updated: 6u8,
                    on_sort_manual: 7u8,
                    on_mark_all_read: 8u8,
                    on_archive_chats: 9u8,
                    on_create_section: 10u8,
                    on_delete_section: None,
                },
            );
            std::hint::black_box(builtin);
        }
    }
    for theme in [Theme::Light, Theme::Dark] {
        let active = task_status_group_header_style(&theme, button::Status::Active);
        let hovered = task_status_group_header_style(&theme, button::Status::Hovered);
        let pressed = task_status_group_header_style(&theme, button::Status::Pressed);
        assert!(active.background.is_some());
        assert!(hovered.background.is_some());
        assert!(pressed.background.is_some());
        assert!(hovered.text_color.a > active.text_color.a);
        let action_idle = header_action_button_style(false)(&theme, button::Status::Active);
        let action_hovered = header_action_button_style(false)(&theme, button::Status::Hovered);
        assert!(action_hovered.text_color.a > action_idle.text_color.a);
        assert_eq!(action_hovered.border.radius, 4.5.into());
    }
    assert!(std::hint::black_box(HEADER_ACTION_BTN_SIZE) <= 18.0);
    assert!(std::hint::black_box(HEADER_ACTION_GAP) >= 3.0);
    assert!(std::hint::black_box(HEADER_ACTION_RIGHT_INSET) >= 3.0);
}

#[test]
fn unified_partition_honors_pinned_manual_order_with_recency_fallback() {
    let items = vec![
        ("pin-newest", TaskStatusGroup::Pinned, 300u64),
        ("pin-middle", TaskStatusGroup::Pinned, 200u64),
        ("pin-oldest", TaskStatusGroup::Pinned, 100u64),
        ("done-1", TaskStatusGroup::Completed, 400u64),
    ];
    let pinned_order = vec!["pin-oldest".to_owned(), "pin-newest".to_owned()];

    let partition = partition_unified_task_groups_sorted_with_pinned_order(
        items,
        10,
        &BTreeSet::new(),
        &BTreeSet::new(),
        Some(&pinned_order),
        &[],
        false,
        |_| None,
        |item| item.0,
        |_| false,
        |item| item.1,
        |left, right| right.2.cmp(&left.2),
    );
    assert_eq!(partition.sections[0].key, TaskGroupKey::Status(TaskStatusGroup::Pinned));
    assert_eq!(
        partition.sections[0].items.iter().map(|item| item.0).collect::<Vec<_>>(),
        vec!["pin-oldest", "pin-newest", "pin-middle"]
    );
}

#[test]
fn manual_slots_keep_recent_sessions_visible_before_truncation() {
    let order = [String::new(), "dragged".to_owned(), String::new()];
    for (updated, expected) in [(20, "new"), (40, "existing")] {
        let partition = partition_unified_task_groups_sorted_with_status_orders(
            [("dragged", 1), ("existing", updated), ("old", 10), ("new", 30)],
            2,
            &BTreeSet::new(),
            &BTreeSet::new(),
            |_| Some(order.as_slice()),
            &[],
            false,
            |_| None,
            |item| item.0,
            |_| false,
            |_| TaskStatusGroup::Completed,
            |left, right| right.1.cmp(&left.1),
        );
        let rows = &partition.sections[0].items;
        assert_eq!(rows.iter().map(|item| item.0).collect::<Vec<_>>(), [expected, "dragged"]);
    }
}

#[test]
fn unified_partition_honors_manual_order_for_completed_and_unread_status_groups() {
    let items = vec![
        ("done-newest", TaskStatusGroup::Completed, 300u64),
        ("done-arrival", TaskStatusGroup::Completed, 500u64),
        ("done-middle", TaskStatusGroup::Completed, 200u64),
        ("done-oldest", TaskStatusGroup::Completed, 100u64),
        ("unread-newest", TaskStatusGroup::Unread, 400u64),
        ("unread-oldest", TaskStatusGroup::Unread, 50u64),
    ];
    let completed_order = vec!["done-oldest".to_owned(), "done-newest".to_owned()];
    let unread_order = vec!["unread-oldest".to_owned(), "unread-newest".to_owned()];

    let partition = partition_unified_task_groups_sorted_with_status_orders(
        items,
        10,
        &BTreeSet::new(),
        &BTreeSet::new(),
        |group| match group {
            TaskStatusGroup::Completed => Some(completed_order.as_slice()),
            TaskStatusGroup::Unread => Some(unread_order.as_slice()),
            _ => None,
        },
        &[],
        false,
        |_| None,
        |item| item.0,
        |item| item.1 == TaskStatusGroup::Unread,
        |item| item.1,
        |left, right| right.2.cmp(&left.2),
    );
    assert_eq!(partition.sections[0].key, TaskGroupKey::Status(TaskStatusGroup::Unread));
    assert_eq!(
        partition.sections[0].items.iter().map(|item| item.0).collect::<Vec<_>>(),
        vec!["unread-oldest", "unread-newest"]
    );
    assert!(partition.sections[0].has_unread);
    assert_eq!(partition.sections[1].key, TaskGroupKey::Status(TaskStatusGroup::Completed));
    assert_eq!(
        partition.sections[1].items.iter().map(|item| item.0).collect::<Vec<_>>(),
        vec!["done-arrival", "done-oldest", "done-newest", "done-middle"]
    );
    assert!(!partition.sections[1].has_unread);
    for group in TaskStatusGroup::ALL {
        assert_eq!(TaskStatusGroup::from_section_key(group.section_key()), Some(group));
    }
}

#[test]
fn manual_status_placement_keeps_live_unread_state() {
    let partition = partition_unified_task_groups_sorted_with_order(
        [("moved", TaskStatusGroup::Unread)],
        10,
        &BTreeSet::new(),
        &BTreeSet::new(),
        &[],
        false,
        |_| Some(TaskStatusGroup::Completed.section_key()),
        |item| item.0,
        |item| item.1 == TaskStatusGroup::Unread,
        |item| item.1,
        |left, right| left.0.cmp(right.0),
    );
    assert_eq!(partition.sections.len(), 1);
    let section = &partition.sections[0];
    assert_eq!(section.key, TaskGroupKey::Status(TaskStatusGroup::Completed));
    assert!(section.has_unread);
    assert_eq!(section.items, [("moved", TaskStatusGroup::Unread)]);
}

#[test]
fn deferred_groups_temporarily_override_manual_session_placement() {
    let partition = partition_unified_task_groups_sorted_with_order(
        [("later", TaskStatusGroup::Snoozed), ("done", TaskStatusGroup::Settled)],
        10,
        &BTreeSet::new(),
        &BTreeSet::new(),
        &[],
        false,
        |_| Some(TaskStatusGroup::Completed.section_key()),
        |item| item.0,
        |_| false,
        |item| item.1,
        |left, right| left.0.cmp(right.0),
    );
    assert_eq!(partition.sections.len(), 2);
    assert_eq!(partition.sections[0].key, TaskGroupKey::Status(TaskStatusGroup::Snoozed));
    assert_eq!(partition.sections[1].key, TaskGroupKey::Status(TaskStatusGroup::Settled));
}

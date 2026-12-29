use std::collections::{BTreeSet, HashMap};

use desktop_assets::assets::{self, Icon};
use desktop_i18n::I18n;
use desktop_ui_controls::overlays::{BelowOverlay, SideOverlay};
use desktop_ui_controls::right_click_area::RightClickArea;
use desktop_ui_controls::system_settings_common::settings_panel_style;
use iced::widget::tooltip::{Position as TooltipPosition, Tooltip};
use iced::widget::{Space, button, column, container, hover, row, stack, svg, text};
use iced::{Alignment, Background, Border, Color, Element, Length, Theme};
use serde::{Deserialize, Serialize};

use super::super::row_styles::{is_dark_theme, session_row_highlight_color, tooltip_bubble};
use super::custom_sections::{
    CustomSection, CustomSectionSortMode, SPACE_GROUP_PINNED_KEY, STATUS_GROUP_COMPLETED_KEY,
    STATUS_GROUP_NEEDS_CONFIRMATION_KEY, STATUS_GROUP_PENDING_KEY, STATUS_GROUP_RUNNING_KEY,
    STATUS_GROUP_UNREAD_KEY,
};
use super::session_row::SessionRowStatus;

const HEADER_HORIZONTAL_PADDING: f32 = 8.0;
const HEADER_VERTICAL_PADDING: f32 = 4.0;
const CHEVRON_SIZE: f32 = 10.0;
pub(crate) const HEADER_ACTION_BTN_SIZE: f32 = 18.0;
const HEADER_ACTION_ICON_SIZE: f32 = 12.0;
pub(crate) const HEADER_ACTION_GAP: f32 = 4.0;
pub(crate) const HEADER_ACTION_RIGHT_INSET: f32 = 4.0;
const HEADER_ACTION_RADIUS: f32 = 4.5;
const MENU_ICON_SIZE: f32 = 14.0;

const SORT_ARROWS_SVG: &[u8] = br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16" fill="currentColor"><path fill-rule="evenodd" d="M11.5 15a.5.5 0 0 0 .5-.5V2.707l3.146 3.147a.5.5 0 0 0 .708-.708l-4-4a.5.5 0 0 0-.708 0l-4 4a.5.5 0 1 0 .708.708L11 2.707V14.5a.5.5 0 0 0 .5.5m-7-14a.5.5 0 0 1 .5.5v11.793l3.146-3.147a.5.5 0 0 1 .708.708l-4 4a.5.5 0 0 1-.708 0l-4-4a.5.5 0 0 1 .708-.708L4 13.293V1.5a.5.5 0 0 1 .5-.5"/></svg>"#;

const GRIP_SIX_DOTS_SVG: &[u8] = br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16" fill="currentColor"><path d="M5.5 3a1.25 1.25 0 1 1 0 2.5 1.25 1.25 0 0 1 0-2.5m5 0a1.25 1.25 0 1 1 0 2.5 1.25 1.25 0 0 1 0-2.5m-5 3.75a1.25 1.25 0 1 1 0 2.5 1.25 1.25 0 0 1 0-2.5m5 0a1.25 1.25 0 1 1 0 2.5 1.25 1.25 0 0 1 0-2.5m-5 3.75a1.25 1.25 0 1 1 0 2.5 1.25 1.25 0 0 1 0-2.5m5 0a1.25 1.25 0 1 1 0 2.5 1.25 1.25 0 0 1 0-2.5"/></svg>"#;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TaskStatusGroup {
    Pinned,
    NeedsConfirmation,
    Running,
    Pending,
    Unread,
    Completed,
}

impl TaskStatusGroup {
    pub const ALL: [Self; 6] = [
        Self::Pinned,
        Self::NeedsConfirmation,
        Self::Running,
        Self::Pending,
        Self::Unread,
        Self::Completed,
    ];

    pub const fn index(self) -> usize {
        match self {
            Self::Pinned => 0,
            Self::NeedsConfirmation => 1,
            Self::Running => 2,
            Self::Pending => 3,
            Self::Unread => 4,
            Self::Completed => 5,
        }
    }

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Pinned => "pinned",
            Self::NeedsConfirmation => "needs_confirmation",
            Self::Running => "running",
            Self::Pending => "pending",
            Self::Unread => "unread",
            Self::Completed => "completed",
        }
    }

    pub fn parse(raw: &str) -> Option<Self> {
        match raw.trim() {
            "pinned" => Some(Self::Pinned),
            "needs_confirmation" => Some(Self::NeedsConfirmation),
            "running" => Some(Self::Running),
            "pending" => Some(Self::Pending),
            "unread" => Some(Self::Unread),
            "completed" => Some(Self::Completed),
            _ => None,
        }
    }

    pub const fn label(self) -> &'static str {
        match self {
            Self::Pinned => "置顶",
            Self::NeedsConfirmation => "需要确认",
            Self::Running => "正在执行",
            Self::Pending => "待处理",
            Self::Unread => "待读取",
            Self::Completed => "已完成",
        }
    }

    pub const fn section_key(self) -> &'static str {
        match self {
            Self::Pinned => SPACE_GROUP_PINNED_KEY,
            Self::NeedsConfirmation => STATUS_GROUP_NEEDS_CONFIRMATION_KEY,
            Self::Running => STATUS_GROUP_RUNNING_KEY,
            Self::Pending => STATUS_GROUP_PENDING_KEY,
            Self::Unread => STATUS_GROUP_UNREAD_KEY,
            Self::Completed => STATUS_GROUP_COMPLETED_KEY,
        }
    }

    pub fn from_section_key(key: &str) -> Option<Self> {
        match key {
            SPACE_GROUP_PINNED_KEY => Some(Self::Pinned),
            STATUS_GROUP_NEEDS_CONFIRMATION_KEY => Some(Self::NeedsConfirmation),
            STATUS_GROUP_RUNNING_KEY => Some(Self::Running),
            STATUS_GROUP_PENDING_KEY => Some(Self::Pending),
            STATUS_GROUP_UNREAD_KEY => Some(Self::Unread),
            STATUS_GROUP_COMPLETED_KEY => Some(Self::Completed),
            _ => None,
        }
    }

    pub const fn classify(pinned: bool, pending_draft: bool, status: SessionRowStatus) -> Self {
        if !pending_draft && pinned {
            Self::Pinned
        } else {
            match status {
                SessionRowStatus::NeedsConfirmation => Self::NeedsConfirmation,
                SessionRowStatus::Running => Self::Running,
                SessionRowStatus::Queued(_) => Self::Pending,
                SessionRowStatus::Updated => Self::Unread,
                SessionRowStatus::Idle => Self::Completed,
            }
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TaskGroupKey {
    Status(TaskStatusGroup),
    Custom { id: String, name: String },
}

impl TaskGroupKey {
    pub fn status(&self) -> Option<TaskStatusGroup> {
        match self {
            Self::Status(group) => Some(*group),
            Self::Custom { .. } => None,
        }
    }

    pub fn custom_id(&self) -> Option<&str> {
        match self {
            Self::Custom { id, .. } => Some(id.as_str()),
            Self::Status(_) => None,
        }
    }

    pub fn display_label<'a>(&'a self, i18n: I18n) -> &'a str {
        match self {
            Self::Status(group) => i18n.__(group.label()),
            Self::Custom { name, .. } => name.as_str(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TaskStatusSection<T> {
    pub group: TaskStatusGroup,
    pub collapsed: bool,
    pub items: Vec<T>,
    pub total: usize,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TaskStatusPartition<T> {
    pub sections: Vec<TaskStatusSection<T>>,
    pub hidden_count: usize,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UnifiedTaskSection<T> {
    pub key: TaskGroupKey,
    pub collapsed: bool,
    pub items: Vec<T>,
    pub total: usize,
    pub has_unread: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UnifiedTaskPartition<T> {
    pub sections: Vec<UnifiedTaskSection<T>>,
    pub hidden_count: usize,
}

pub fn partition_task_groups<T>(
    items: Vec<T>,
    visible_limit: usize,
    collapsed: &BTreeSet<TaskStatusGroup>,
    classify: impl Fn(&T) -> TaskStatusGroup,
) -> TaskStatusPartition<T> {
    let mut buckets: [Vec<T>; TaskStatusGroup::ALL.len()] = std::array::from_fn(|_| Vec::new());
    for item in items {
        let group = classify(&item);
        buckets[group.index()].push(item);
    }
    finalize_buckets(buckets, visible_limit, collapsed, None::<fn(&T, &T) -> std::cmp::Ordering>)
}

pub fn partition_task_groups_sorted<T>(
    items: impl IntoIterator<Item = T>,
    visible_limit: usize,
    collapsed: &BTreeSet<TaskStatusGroup>,
    classify: impl Fn(&T) -> TaskStatusGroup,
    compare: impl Fn(&T, &T) -> std::cmp::Ordering,
) -> TaskStatusPartition<T> {
    let mut buckets: [Vec<T>; TaskStatusGroup::ALL.len()] = std::array::from_fn(|_| Vec::new());
    for item in items {
        let group = classify(&item);
        buckets[group.index()].push(item);
    }
    finalize_buckets(buckets, visible_limit, collapsed, Some(compare))
}

#[allow(clippy::too_many_arguments)]
pub fn partition_unified_task_groups_sorted<'s, T>(
    items: impl IntoIterator<Item = T>,
    visible_limit: usize,
    collapsed_status: &BTreeSet<TaskStatusGroup>,
    collapsed_custom: &BTreeSet<String>,
    custom_sections: &[CustomSection],
    show_empty_custom_sections: bool,
    custom_section_id: impl Fn(&T) -> Option<&'s str>,
    classify_status: impl Fn(&T) -> TaskStatusGroup,
    compare: impl FnMut(&T, &T) -> std::cmp::Ordering,
) -> UnifiedTaskPartition<T> {
    partition_unified_task_groups_sorted_with_order(
        items,
        visible_limit,
        collapsed_status,
        collapsed_custom,
        custom_sections,
        show_empty_custom_sections,
        custom_section_id,
        |_| "",
        |item| classify_status(item) == TaskStatusGroup::Unread,
        &classify_status,
        compare,
    )
}

#[allow(clippy::too_many_arguments)]
pub fn partition_unified_task_groups_sorted_with_order<'s, T>(
    items: impl IntoIterator<Item = T>,
    visible_limit: usize,
    collapsed_status: &BTreeSet<TaskStatusGroup>,
    collapsed_custom: &BTreeSet<String>,
    custom_sections: &[CustomSection],
    show_empty_custom_sections: bool,
    custom_section_id: impl Fn(&T) -> Option<&'s str>,
    item_id: impl Fn(&T) -> &str,
    is_unread: impl Fn(&T) -> bool,
    classify_status: impl Fn(&T) -> TaskStatusGroup,
    compare: impl FnMut(&T, &T) -> std::cmp::Ordering,
) -> UnifiedTaskPartition<T> {
    partition_unified_task_groups_sorted_with_pinned_order(
        items,
        visible_limit,
        collapsed_status,
        collapsed_custom,
        None,
        custom_sections,
        show_empty_custom_sections,
        custom_section_id,
        item_id,
        is_unread,
        classify_status,
        compare,
    )
}

#[allow(clippy::too_many_arguments)]
fn push_bucket_with_cmp<T>(
    key: TaskGroupKey,
    mut bucket: Vec<T>,
    collapsed: bool,
    keep_when_empty: bool,
    remaining: &mut usize,
    hidden_count: &mut usize,
    sections: &mut Vec<UnifiedTaskSection<T>>,
    is_unread: &impl Fn(&T) -> bool,
    manual_order: Option<&[String]>,
    item_id: &impl Fn(&T) -> &str,
    cmp: &mut impl FnMut(&T, &T) -> std::cmp::Ordering,
) {
    if bucket.is_empty() {
        if keep_when_empty {
            sections.push(UnifiedTaskSection {
                key,
                collapsed,
                items: Vec::new(),
                total: 0,
                has_unread: false,
            });
        }
        return;
    }
    let total = bucket.len();
    let has_unread = bucket.iter().any(is_unread);
    if collapsed {
        sections.push(UnifiedTaskSection {
            key,
            collapsed: true,
            items: Vec::new(),
            total,
            has_unread,
        });
    } else {
        let take = total.min(*remaining);
        *remaining -= take;
        *hidden_count += total - take;
        if take > 0 {
            if let Some(order) = manual_order.filter(|order| !order.is_empty()) {
                apply_session_slots(&mut bucket, order, item_id, cmp);
            } else {
                if bucket.len() > take {
                    bucket.select_nth_unstable_by(take, &mut *cmp);
                }
                bucket[..take].sort_unstable_by(cmp);
            }
            bucket.truncate(take);
            sections.push(UnifiedTaskSection {
                key,
                collapsed: false,
                items: bucket,
                total,
                has_unread,
            });
        }
    }
}

fn apply_session_slots<T>(
    bucket: &mut Vec<T>,
    order: &[String],
    item_id: &impl Fn(&T) -> &str,
    compare: &mut impl FnMut(&T, &T) -> std::cmp::Ordering,
) {
    let positions: HashMap<_, _> = order
        .iter()
        .enumerate()
        .filter(|(_, id)| !id.is_empty())
        .map(|(index, id)| (id.as_str(), index))
        .collect();
    // Sort the free rows first, then merge fixed rows into their requested slots.
    let mut fixed = Vec::new();
    let mut free = Vec::with_capacity(bucket.len());
    for item in bucket.drain(..) {
        if let Some(&slot) = positions.get(item_id(&item)) {
            fixed.push((slot, item));
        } else {
            free.push(item);
        }
    }
    free.sort_unstable_by(&mut *compare);
    fixed.sort_unstable_by_key(|(slot, _)| *slot);
    // Older preferences stored a complete snapshot, not explicit slots.
    // Keep the snapshot together, but let newer arrivals precede it.
    if !order.last().is_some_and(String::is_empty) {
        let prefix = fixed
            .iter()
            .map(|(_, item)| item)
            .min_by(|left, right| compare(left, right))
            .map_or(0, |newest| free.partition_point(|item| compare(item, newest).is_lt()));
        let mut free = free.into_iter();
        bucket.extend(free.by_ref().take(prefix));
        bucket.extend(fixed.into_iter().map(|(_, item)| item));
        bucket.extend(free);
        return;
    }
    let mut free = free.into_iter();
    for (slot, item) in fixed {
        let gap = slot.saturating_sub(bucket.len());
        bucket.extend(free.by_ref().take(gap));
        bucket.push(item);
    }
    bucket.extend(free);
}

#[allow(clippy::too_many_arguments)]
fn push_status_bucket<T>(
    group: TaskStatusGroup,
    bucket: Vec<T>,
    collapsed_status: &BTreeSet<TaskStatusGroup>,
    manual_order: Option<&[String]>,
    remaining: &mut usize,
    hidden_count: &mut usize,
    sections: &mut Vec<UnifiedTaskSection<T>>,
    item_id: &impl Fn(&T) -> &str,
    is_unread: &impl Fn(&T) -> bool,
    compare: &mut impl FnMut(&T, &T) -> std::cmp::Ordering,
) {
    let collapsed = collapsed_status.contains(&group);
    push_bucket_with_cmp(
        TaskGroupKey::Status(group),
        bucket,
        collapsed,
        false,
        remaining,
        hidden_count,
        sections,
        is_unread,
        manual_order,
        item_id,
        compare,
    );
}

#[allow(clippy::too_many_arguments)]
pub fn partition_unified_task_groups_sorted_with_pinned_order<'s, 'o, T>(
    items: impl IntoIterator<Item = T>,
    visible_limit: usize,
    collapsed_status: &BTreeSet<TaskStatusGroup>,
    collapsed_custom: &BTreeSet<String>,
    pinned_manual_order: Option<&'o [String]>,
    custom_sections: &[CustomSection],
    show_empty_custom_sections: bool,
    custom_section_id: impl Fn(&T) -> Option<&'s str>,
    item_id: impl Fn(&T) -> &str,
    is_unread: impl Fn(&T) -> bool,
    classify_status: impl Fn(&T) -> TaskStatusGroup,
    compare: impl FnMut(&T, &T) -> std::cmp::Ordering,
) -> UnifiedTaskPartition<T> {
    partition_unified_task_groups_sorted_with_status_orders(
        items,
        visible_limit,
        collapsed_status,
        collapsed_custom,
        |group| (group == TaskStatusGroup::Pinned).then_some(pinned_manual_order).flatten(),
        custom_sections,
        show_empty_custom_sections,
        custom_section_id,
        item_id,
        is_unread,
        classify_status,
        compare,
    )
}

#[allow(clippy::too_many_arguments)]
pub fn partition_unified_task_groups_sorted_with_status_orders<'s, 'o, T>(
    items: impl IntoIterator<Item = T>,
    visible_limit: usize,
    collapsed_status: &BTreeSet<TaskStatusGroup>,
    collapsed_custom: &BTreeSet<String>,
    manual_order_for_status: impl Fn(TaskStatusGroup) -> Option<&'o [String]>,
    custom_sections: &[CustomSection],
    show_empty_custom_sections: bool,
    custom_section_id: impl Fn(&T) -> Option<&'s str>,
    item_id: impl Fn(&T) -> &str,
    is_unread: impl Fn(&T) -> bool,
    classify_status: impl Fn(&T) -> TaskStatusGroup,
    mut compare: impl FnMut(&T, &T) -> std::cmp::Ordering,
) -> UnifiedTaskPartition<T> {
    let mut status_buckets: [Vec<T>; TaskStatusGroup::ALL.len()] =
        std::array::from_fn(|_| Vec::new());
    let mut custom_buckets: Vec<Vec<T>> = (0..custom_sections.len()).map(|_| Vec::new()).collect();

    for item in items {
        if let Some(target_id) = custom_section_id(&item) {
            // A manual placement changes the bucket, not the session's live status.
            if let Some(group) = TaskStatusGroup::from_section_key(target_id) {
                status_buckets[group.index()].push(item);
                continue;
            }
            if let Some(pos) = custom_sections.iter().position(|sec| sec.id == target_id) {
                custom_buckets[pos].push(item);
                continue;
            }
        }
        let status = classify_status(&item);
        status_buckets[status.index()].push(item);
    }

    let mut remaining = visible_limit;
    let mut hidden_count = 0usize;
    let mut sections = Vec::new();

    // 1. Pinned
    push_status_bucket(
        TaskStatusGroup::Pinned,
        std::mem::take(&mut status_buckets[TaskStatusGroup::Pinned.index()]),
        collapsed_status,
        manual_order_for_status(TaskStatusGroup::Pinned),
        &mut remaining,
        &mut hidden_count,
        &mut sections,
        &item_id,
        &is_unread,
        &mut compare,
    );

    // 2. User-defined custom sections
    for (sec, bucket) in custom_sections.iter().zip(custom_buckets) {
        push_bucket_with_cmp(
            TaskGroupKey::Custom { id: sec.id.clone(), name: sec.name.clone() },
            bucket,
            collapsed_custom.contains(&sec.id),
            show_empty_custom_sections,
            &mut remaining,
            &mut hidden_count,
            &mut sections,
            &is_unread,
            (sec.sort_mode == CustomSectionSortMode::Manual)
                .then_some(sec.manual_session_order.as_slice()),
            &item_id,
            &mut compare,
        );
    }

    // 3. Remaining automatic status groups
    for group in [
        TaskStatusGroup::NeedsConfirmation,
        TaskStatusGroup::Running,
        TaskStatusGroup::Pending,
        TaskStatusGroup::Unread,
        TaskStatusGroup::Completed,
    ] {
        push_status_bucket(
            group,
            std::mem::take(&mut status_buckets[group.index()]),
            collapsed_status,
            manual_order_for_status(group),
            &mut remaining,
            &mut hidden_count,
            &mut sections,
            &item_id,
            &is_unread,
            &mut compare,
        );
    }

    UnifiedTaskPartition { sections, hidden_count }
}

fn finalize_buckets<T>(
    mut buckets: [Vec<T>; TaskStatusGroup::ALL.len()],
    visible_limit: usize,
    collapsed: &BTreeSet<TaskStatusGroup>,
    mut compare: Option<impl FnMut(&T, &T) -> std::cmp::Ordering>,
) -> TaskStatusPartition<T> {
    let mut remaining = visible_limit;
    let mut hidden_count = 0usize;
    let mut sections = Vec::new();

    for (idx, group) in TaskStatusGroup::ALL.into_iter().enumerate() {
        let mut bucket = std::mem::take(&mut buckets[idx]);
        if bucket.is_empty() {
            continue;
        }
        let total = bucket.len();
        if collapsed.contains(&group) {
            sections.push(TaskStatusSection { group, collapsed: true, items: Vec::new(), total });
        } else {
            let take = total.min(remaining);
            remaining -= take;
            hidden_count += total - take;
            if take > 0 {
                if let Some(cmp) = compare.as_mut() {
                    if bucket.len() > take {
                        bucket.select_nth_unstable_by(take, &mut *cmp);
                        bucket.truncate(take);
                    }
                    bucket.sort_unstable_by(&mut *cmp);
                } else {
                    bucket.truncate(take);
                }
                sections.push(TaskStatusSection { group, collapsed: false, items: bucket, total });
            }
        }
    }

    TaskStatusPartition { sections, hidden_count }
}

pub(crate) fn task_status_group_header_style(
    theme: &Theme,
    status: button::Status,
) -> button::Style {
    let dark = is_dark_theme(theme);
    let hovered = matches!(status, button::Status::Hovered | button::Status::Pressed);
    let background = match status {
        button::Status::Pressed => {
            theme.extended_palette().background.strong.color.scale_alpha(0.42)
        }
        button::Status::Hovered => {
            session_row_highlight_color(theme).scale_alpha(if dark { 0.72 } else { 0.58 })
        }
        _ => Color::TRANSPARENT,
    };
    let alpha = if hovered {
        if dark { 0.88 } else { 0.84 }
    } else if dark {
        0.56
    } else {
        0.58
    };
    button::Style {
        background: Some(Background::Color(background)),
        text_color: theme.palette().text.scale_alpha(alpha),
        border: Border { radius: 6.0.into(), ..Default::default() },
        ..Default::default()
    }
}

pub(crate) fn header_action_button_style(
    active: bool,
) -> impl Fn(&Theme, button::Status) -> button::Style + Copy {
    move |theme, status| {
        let dark = is_dark_theme(theme);
        let hovered = active || matches!(status, button::Status::Hovered | button::Status::Pressed);
        let background = match status {
            button::Status::Pressed => {
                theme.extended_palette().background.strong.color.scale_alpha(0.56)
            }
            button::Status::Hovered => theme
                .extended_palette()
                .background
                .strong
                .color
                .scale_alpha(if dark { 0.44 } else { 0.28 }),
            _ if active => theme.extended_palette().background.strong.color.scale_alpha(if dark {
                0.44
            } else {
                0.28
            }),
            _ => Color::TRANSPARENT,
        };
        let alpha = if hovered { 0.92 } else { 0.68 };
        button::Style {
            background: Some(Background::Color(background)),
            text_color: theme.palette().text.scale_alpha(alpha),
            border: Border { radius: HEADER_ACTION_RADIUS.into(), ..Default::default() },
            ..Default::default()
        }
    }
}

fn header_action_icon_button<M: Clone + 'static>(
    icon: Icon,
    active: bool,
    on_press: M,
) -> Element<'static, M> {
    button(
        container(
            svg(assets::get_icon(icon))
                .width(Length::Fixed(HEADER_ACTION_ICON_SIZE))
                .height(Length::Fixed(HEADER_ACTION_ICON_SIZE))
                .style(move |theme: &Theme, _| {
                    let alpha = if active { 0.92 } else { 0.72 };
                    svg::Style { color: Some(theme.palette().text.scale_alpha(alpha)) }
                }),
        )
        .center(HEADER_ACTION_BTN_SIZE),
    )
    .padding(0)
    .on_press(on_press)
    .style(header_action_button_style(active))
    .into()
}

fn header_action_icon_with_tooltip<M: Clone + 'static>(
    icon: Icon,
    tooltip: String,
    on_press: M,
) -> Element<'static, M> {
    Tooltip::new(
        header_action_icon_button(icon, false, on_press),
        tooltip_bubble(tooltip),
        TooltipPosition::Top,
    )
    .gap(6)
    .into()
}

fn header_chevron_icon<M: 'static>(collapsed: bool) -> Element<'static, M> {
    let chevron = if collapsed { Icon::ChevronRight } else { Icon::ChevronDown };
    svg(assets::get_icon(chevron))
        .width(Length::Fixed(CHEVRON_SIZE))
        .height(Length::Fixed(CHEVRON_SIZE))
        .style(|theme: &Theme, _| {
            let alpha = if is_dark_theme(theme) { 0.56 } else { 0.58 };
            svg::Style { color: Some(theme.palette().text.scale_alpha(alpha)) }
        })
        .into()
}

pub fn section_group_header<M: Clone + 'static>(
    label: String,
    collapsed: bool,
    on_toggle: M,
) -> Element<'static, M> {
    let icon = header_chevron_icon(collapsed);

    button(row![text(label).size(12), icon].spacing(4).align_y(Alignment::Center))
        .padding([HEADER_VERTICAL_PADDING, HEADER_HORIZONTAL_PADDING])
        .width(Length::Shrink)
        .on_press(on_toggle)
        .style(task_status_group_header_style)
        .into()
}

pub struct PinnedSectionHeaderSpec<M> {
    pub collapsed: bool,
    pub sort_mode: CustomSectionSortMode,
    pub menu_open: bool,
    pub on_toggle: M,
    pub on_toggle_menu: M,
    pub on_close_menu: M,
    pub on_new_chat: M,
    pub on_sort_updated: M,
    pub on_sort_manual: M,
}

pub fn pinned_section_group_header_with_sort<M: Clone + 'static>(
    i18n: I18n,
    spec: PinnedSectionHeaderSpec<M>,
) -> Element<'static, M> {
    let icon = header_chevron_icon(spec.collapsed);
    let reserved_right =
        2.0 * HEADER_ACTION_BTN_SIZE + HEADER_ACTION_GAP + HEADER_ACTION_RIGHT_INSET;
    let base = button(
        row![
            text(i18n.__("置顶")).size(12),
            icon,
            Space::new().width(Length::Fill),
            Space::new().width(reserved_right),
        ]
        .spacing(4)
        .align_y(Alignment::Center)
        .width(Length::Fill),
    )
    .padding([HEADER_VERTICAL_PADDING, HEADER_HORIZONTAL_PADDING])
    .width(Length::Fill)
    .on_press(spec.on_toggle)
    .style(task_status_group_header_style);

    let sliders_btn =
        header_action_icon_button(Icon::Sliders, spec.menu_open, spec.on_toggle_menu.clone());
    let sliders_trigger: Element<'static, M> = if spec.menu_open {
        sliders_btn
    } else {
        Tooltip::new(
            sliders_btn,
            tooltip_bubble(i18n.__("排序方式").to_owned()),
            TooltipPosition::Top,
        )
        .gap(6)
        .into()
    };

    let sliders_with_menu: Element<'static, M> = BelowOverlay::new(
        sliders_trigger,
        build_sort_submenu(i18n, spec.sort_mode, spec.on_sort_updated, spec.on_sort_manual),
    )
    .show(spec.menu_open)
    .gap(4.0)
    .within_window()
    .dismiss_on_escape()
    .capture_keyboard()
    .on_close(spec.on_close_menu)
    .into();

    let new_chat_btn = header_action_icon_with_tooltip(
        Icon::PencilSquare,
        i18n.__("在 置顶 中创建新聊天").to_owned(),
        spec.on_new_chat,
    );

    let actions = container(
        row![sliders_with_menu, new_chat_btn].spacing(HEADER_ACTION_GAP).align_y(Alignment::Center),
    )
    .width(Length::Fill)
    .height(Length::Fill)
    .align_x(Alignment::End)
    .align_y(Alignment::Center)
    .padding(iced::Padding::default().right(HEADER_ACTION_RIGHT_INSET));

    let header_row: Element<'static, M> =
        if spec.menu_open { stack![base, actions].into() } else { hover(base, actions) };

    let on_right_click = spec.on_toggle_menu;
    RightClickArea::new(header_row, Box::new(move |_| on_right_click.clone())).into()
}

pub fn pinned_section_group_header<M: Clone + 'static>(
    i18n: I18n,
    collapsed: bool,
    on_toggle: M,
    on_new_chat: M,
) -> Element<'static, M> {
    let icon = header_chevron_icon(collapsed);
    let base = button(
        row![
            text(i18n.__("置顶")).size(12),
            icon,
            Space::new().width(Length::Fill),
            Space::new().width(HEADER_ACTION_BTN_SIZE + HEADER_ACTION_RIGHT_INSET),
        ]
        .spacing(4)
        .align_y(Alignment::Center)
        .width(Length::Fill),
    )
    .padding([HEADER_VERTICAL_PADDING, HEADER_HORIZONTAL_PADDING])
    .width(Length::Fill)
    .on_press(on_toggle)
    .style(task_status_group_header_style);

    let actions = container(header_action_icon_with_tooltip(
        Icon::PencilSquare,
        i18n.__("在 置顶 中创建新聊天").to_owned(),
        on_new_chat,
    ))
    .width(Length::Fill)
    .height(Length::Fill)
    .align_x(Alignment::End)
    .align_y(Alignment::Center)
    .padding(iced::Padding::default().right(HEADER_ACTION_RIGHT_INSET));

    hover(base, actions)
}

pub fn task_status_group_header<M: Clone + 'static>(
    i18n: I18n,
    group: TaskStatusGroup,
    collapsed: bool,
    on_toggle: M,
) -> Element<'static, M> {
    section_group_header(i18n.__(group.label()).to_owned(), collapsed, on_toggle)
}

pub fn task_status_group_header_with_new_chat<M: Clone + 'static>(
    i18n: I18n,
    group: TaskStatusGroup,
    collapsed: bool,
    on_toggle: M,
    on_new_pinned_chat: M,
) -> Element<'static, M> {
    if group == TaskStatusGroup::Pinned {
        pinned_section_group_header(i18n, collapsed, on_toggle, on_new_pinned_chat)
    } else {
        task_status_group_header(i18n, group, collapsed, on_toggle)
    }
}

pub struct CustomSectionHeaderSpec<M> {
    pub name: String,
    pub collapsed: bool,
    pub sort_mode: CustomSectionSortMode,
    pub has_unread: bool,
    pub has_chats: bool,
    pub menu_open: bool,
    pub on_toggle: M,
    pub on_toggle_menu: M,
    pub on_close_menu: M,
    pub on_new_chat: Option<M>,
    pub on_rename: M,
    pub on_sort_updated: M,
    pub on_sort_manual: M,
    pub on_mark_all_read: M,
    pub on_archive_chats: M,
    pub on_create_section: M,
    pub on_delete_section: Option<M>,
}

fn custom_section_menu_item_style(
    enabled: bool,
) -> impl Fn(&Theme, button::Status) -> button::Style + Copy {
    move |theme, status| {
        let palette = theme.extended_palette();
        let dark = is_dark_theme(theme);
        let bg = if !enabled {
            Color::TRANSPARENT
        } else {
            match status {
                button::Status::Hovered => {
                    if dark {
                        palette.background.weak.color.scale_alpha(0.78)
                    } else {
                        Color::WHITE.scale_alpha(0.94)
                    }
                }
                button::Status::Pressed => {
                    palette.background.strong.color.scale_alpha(if dark { 0.84 } else { 0.30 })
                }
                _ => Color::TRANSPARENT,
            }
        };
        let text_color =
            if enabled { theme.palette().text } else { theme.palette().text.scale_alpha(0.38) };
        button::Style {
            background: Some(Background::Color(bg)),
            text_color,
            border: Border {
                radius: 10.0.into(),
                width: if enabled && matches!(status, button::Status::Hovered) { 1.0 } else { 0.0 },
                color: palette.background.strong.color.scale_alpha(0.42),
            },
            ..Default::default()
        }
    }
}

fn custom_section_menu_panel_style(theme: &Theme) -> container::Style {
    let mut style = settings_panel_style(theme);
    style.border.radius = 16.0.into();
    style
}

fn menu_icon_handle<M: 'static>(handle: svg::Handle, enabled: bool) -> Element<'static, M> {
    container(
        svg(handle)
            .width(Length::Fixed(MENU_ICON_SIZE))
            .height(Length::Fixed(MENU_ICON_SIZE))
            .style(move |theme: &Theme, _| svg::Style {
                color: Some(if enabled {
                    theme.palette().text.scale_alpha(0.88)
                } else {
                    theme.palette().text.scale_alpha(0.36)
                }),
            }),
    )
    .width(Length::Fixed(18.0))
    .align_x(Alignment::Center)
    .align_y(Alignment::Center)
    .into()
}

fn menu_item_row<M: Clone + 'static>(
    icon: svg::Handle,
    label: &str,
    trailing: Option<svg::Handle>,
    on_press: Option<M>,
) -> Element<'static, M> {
    let enabled = on_press.is_some();
    let mut content = row![menu_icon_handle(icon, enabled), text(label.to_owned()).size(13)]
        .spacing(10)
        .align_y(Alignment::Center)
        .width(Length::Fill);
    content = content.push(Space::new().width(Length::Fill));
    if let Some(trailing_handle) = trailing {
        content = content.push(
            svg(trailing_handle).width(Length::Fixed(13.0)).height(Length::Fixed(13.0)).style(
                move |theme: &Theme, _| svg::Style {
                    color: Some(theme.palette().text.scale_alpha(if enabled {
                        0.72
                    } else {
                        0.36
                    })),
                },
            ),
        );
    }
    button(container(content).width(Length::Fill).padding([4, 6]))
        .on_press_maybe(on_press)
        .style(custom_section_menu_item_style(enabled))
        .width(Length::Fill)
        .into()
}

fn build_sort_submenu<M: Clone + 'static>(
    i18n: I18n,
    current_mode: CustomSectionSortMode,
    on_sort_updated: M,
    on_sort_manual: M,
) -> Element<'static, M> {
    let check_for =
        |mode: CustomSectionSortMode| (current_mode == mode).then(|| assets::get_icon(Icon::Check));
    let items = column![
        menu_item_row(
            assets::get_icon(Icon::Calendar),
            i18n.__("最近更新"),
            check_for(CustomSectionSortMode::Updated),
            Some(on_sort_updated),
        ),
        menu_item_row(
            svg::Handle::from_memory(GRIP_SIX_DOTS_SVG),
            i18n.__("手动排序"),
            check_for(CustomSectionSortMode::Manual),
            Some(on_sort_manual),
        ),
    ]
    .spacing(3);

    container(items)
        .padding([7, 8])
        .width(Length::Fixed(164.0))
        .style(custom_section_menu_panel_style)
        .into()
}

fn build_custom_section_menu<M: Clone + 'static>(
    i18n: I18n,
    spec: &CustomSectionHeaderSpec<M>,
) -> Element<'static, M> {
    let separator = || -> Element<'static, M> {
        container(Space::new())
            .width(Length::Fill)
            .height(Length::Fixed(1.0))
            .style(|theme: &Theme| container::Style {
                background: Some(
                    theme.extended_palette().background.strong.color.scale_alpha(0.65).into(),
                ),
                ..Default::default()
            })
            .into()
    };

    let sort_trigger_btn: Element<'static, M> = button(
        container(
            row![
                menu_icon_handle(svg::Handle::from_memory(SORT_ARROWS_SVG), true),
                text(i18n.__("排序方式")).size(13),
                Space::new().width(Length::Fill),
                svg(assets::get_icon(Icon::ChevronRight))
                    .width(Length::Fixed(12.0))
                    .height(Length::Fixed(12.0))
                    .style(|theme: &Theme, _| svg::Style {
                        color: Some(theme.palette().text.scale_alpha(0.65)),
                    }),
            ]
            .spacing(10)
            .align_y(Alignment::Center)
            .width(Length::Fill),
        )
        .width(Length::Fill)
        .padding([4, 6]),
    )
    .style(custom_section_menu_item_style(true))
    .width(Length::Fill)
    .into();

    let sort_item: Element<'static, M> = SideOverlay::new(
        sort_trigger_btn,
        build_sort_submenu(
            i18n,
            spec.sort_mode,
            spec.on_sort_updated.clone(),
            spec.on_sort_manual.clone(),
        ),
    )
    .hover_and_click()
    .gap(6.0)
    .into();

    let mut content = column![
        menu_item_row(
            assets::get_icon(Icon::Pencil),
            i18n.__("重命名"),
            None,
            Some(spec.on_rename.clone()),
        ),
        sort_item,
        separator(),
        menu_item_row(
            assets::get_icon(Icon::Check),
            i18n.__("全部标为已读"),
            None,
            spec.has_unread.then(|| spec.on_mark_all_read.clone()),
        ),
        menu_item_row(
            assets::get_icon(Icon::Archive),
            i18n.__("归档聊天"),
            None,
            spec.has_chats.then(|| spec.on_archive_chats.clone()),
        ),
        separator(),
        menu_item_row(
            assets::get_icon(Icon::Plus),
            i18n.__("新建分区"),
            None,
            Some(spec.on_create_section.clone()),
        ),
    ]
    .spacing(3);

    if let Some(on_delete) = spec.on_delete_section.as_ref() {
        content = content.push(menu_item_row(
            assets::get_icon(Icon::X),
            i18n.__("移除分区"),
            None,
            Some(on_delete.clone()),
        ));
    }

    container(content)
        .padding([8, 8])
        .width(Length::Fixed(192.0))
        .style(custom_section_menu_panel_style)
        .into()
}

pub fn custom_section_group_header<M: Clone + 'static>(
    i18n: I18n,
    spec: CustomSectionHeaderSpec<M>,
) -> Element<'static, M> {
    let icon = header_chevron_icon(spec.collapsed);
    let has_new_chat = spec.on_new_chat.is_some();
    let reserved_right = if has_new_chat {
        2.0 * HEADER_ACTION_BTN_SIZE + HEADER_ACTION_GAP + HEADER_ACTION_RIGHT_INSET
    } else {
        HEADER_ACTION_BTN_SIZE + HEADER_ACTION_RIGHT_INSET
    };
    let base = button(
        row![
            text(spec.name.clone()).size(12),
            icon,
            Space::new().width(Length::Fill),
            Space::new().width(reserved_right),
        ]
        .spacing(4)
        .align_y(Alignment::Center)
        .width(Length::Fill),
    )
    .padding([HEADER_VERTICAL_PADDING, HEADER_HORIZONTAL_PADDING])
    .width(Length::Fill)
    .on_press(spec.on_toggle.clone())
    .style(task_status_group_header_style);

    let dots_btn = header_action_icon_button(
        Icon::DotsThreeHorizontal,
        spec.menu_open,
        spec.on_toggle_menu.clone(),
    );
    let dots_trigger: Element<'static, M> = if spec.menu_open {
        dots_btn
    } else {
        Tooltip::new(dots_btn, tooltip_bubble(i18n.__("分区操作").to_owned()), TooltipPosition::Top)
            .gap(6)
            .into()
    };

    let dots_with_menu: Element<'static, M> =
        BelowOverlay::new(dots_trigger, build_custom_section_menu(i18n, &spec))
            .show(spec.menu_open)
            .gap(4.0)
            .within_window()
            .dismiss_on_escape()
            .capture_keyboard()
            .on_close(spec.on_close_menu.clone())
            .into();

    let mut action_row =
        row![dots_with_menu].spacing(HEADER_ACTION_GAP).align_y(Alignment::Center);
    if let Some(on_new_chat) = spec.on_new_chat.clone() {
        let new_chat_tooltip = i18n
            .format("在 %s 中创建新聊天", &[spec.name.as_str().into()])
            .unwrap_or_else(|_| spec.name.clone());
        let new_chat_btn =
            header_action_icon_with_tooltip(Icon::PencilSquare, new_chat_tooltip, on_new_chat);
        action_row = action_row.push(new_chat_btn);
    }

    let actions = container(action_row)
        .width(Length::Fill)
        .height(Length::Fill)
        .align_x(Alignment::End)
        .align_y(Alignment::Center)
        .padding(iced::Padding::default().right(HEADER_ACTION_RIGHT_INSET));

    let header_row: Element<'static, M> =
        if spec.menu_open { stack![base, actions].into() } else { hover(base, actions) };

    let on_right_click = spec.on_toggle_menu;
    RightClickArea::new(header_row, Box::new(move |_| on_right_click.clone())).into()
}

#[cfg(test)]
#[path = "task_status_group_tests.rs"]
mod tests;

use super::*;
use crate::views::project::components::custom_sections::{
    CustomSection, CustomSectionsCatalog, SPACE_GROUP_PINNED_KEY, SPACE_GROUP_PROJECTS_KEY,
};
use crate::views::project::components::task_status_group::{
    TaskGroupKey, TaskStatusGroup, UnifiedTaskSection,
    partition_unified_task_groups_sorted_with_status_orders,
};

#[derive(Clone)]
pub struct WorkTaskItem {
    pub id: String,
    pub project_path: String,
    pub thread_parent: Option<String>,
    pub project_icon_path: Option<String>,
    pub details: SessionRowDetails,
    pub status: WorkTaskStatus,
    pub message: Message,
}

pub type WorkTaskGroup = UnifiedTaskSection<WorkTaskItem>;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SpaceGroupKey {
    Pinned,
    Custom { id: String, name: String },
    Projects,
}

impl SpaceGroupKey {
    pub fn collapse_key(&self) -> &str {
        match self {
            Self::Pinned => SPACE_GROUP_PINNED_KEY,
            Self::Custom { id, .. } => id.as_str(),
            Self::Projects => SPACE_GROUP_PROJECTS_KEY,
        }
    }
}

pub struct WorkSpaceGroup {
    pub key: SpaceGroupKey,
    pub collapsed: bool,
    pub spaces: Vec<usize>,
    pub default_project_path: Option<String>,
    pub has_unread: bool,
    pub has_chats: bool,
}

pub struct WorkSpaceItem {
    pub(super) path: String,
    pub label: String,
    pub selected: bool,
    pub expanded: bool,
    pub hovered: bool,
    pub tools_open: bool,
    pub sessions: Vec<WorkTaskItem>,
    pub session_groups: Vec<WorkTaskGroup>,
    pub session_hidden_count: usize,
    pub session_total: usize,
    pub message: Message,
    pub toggle_message: Message,
    pub tools_message: Message,
}

impl WorkSpaceItem {
    pub fn path(&self) -> &str {
        &self.path
    }
}

pub struct WorkSidebarModel {
    pub tasks: Vec<WorkTaskItem>,
    pub task_groups: Vec<WorkTaskGroup>,
    pub task_hidden_count: usize,
    pub task_total: usize,
    pub spaces: Vec<WorkSpaceItem>,
    pub space_groups: Vec<WorkSpaceGroup>,
    pub space_total: usize,
}

pub fn navigation_specs() -> [(&'static str, Icon, Option<&'static str>); 9] {
    [
        ("新建任务", Icon::FileEarmarkPlus, None),
        ("智能体", Icon::Robot, None),
        ("项目", Icon::FolderOpen, None),
        ("识矩应用", Icon::Grid1x2, None),
        ("识矩技能", Icon::Star, None),
        (if desktop_ui_controls::shiju_cloud_enabled() { "专家 · 技能 · 连接器" } else { "专家 · 技能" }, Icon::GearWideConnected, None),
        ("定时任务", Icon::ArrowRepeat, None),
        ("识矩知识库", Icon::Journals, None),
        ("更多", Icon::Grid1x2, Some("知识库 · 应用")),
    ]
}

pub fn more_menu_item_specs() -> [(&'static str, Icon); 4] {
    [
        ("添加网址", Icon::Link45Deg),
        ("知识库", Icon::Journals),
        ("工作流", Icon::GitBranch),
        ("应用中心", Icon::Grid1x2),
    ]
}

pub fn header_icon_specs(collapsed: bool) -> [(Icon, &'static str); 5] {
    [
        if collapsed {
            (Icon::LayoutSidebarReverse, "展开侧边栏")
        } else {
            (Icon::LayoutSidebar, "收起侧边栏")
        },
        (Icon::ArrowRepeat, "刷新全部任务"),
        (Icon::Grid1x2, "任务池"),
        (Icon::Search, "搜索"),
        (Icon::Funnel, "过滤"),
    ]
}

pub fn project_label(recent_projects: &[String], recent_projects_edits: &[String], path: &str) -> String {
    recent_projects
        .iter()
        .position(|candidate| candidate == path)
        .and_then(|index| recent_projects_edits.get(index))
        .map(|label| label.trim())
        .filter(|label| !label.is_empty())
        .map(str::to_string)
        .or_else(|| {
            std::path::Path::new(path)
                .file_name()
                .and_then(|name| name.to_str())
                .filter(|name| !name.is_empty())
                .map(str::to_string)
        })
        .unwrap_or_else(|| path.to_string())
}

type SessionRef<'a> = (&'a str, &'a session_info::Info);

fn collect_top_level_sessions<'a>(
    sessions: impl Iterator<Item = (&'a str, &'a session_info::Info)>,
) -> Vec<SessionRef<'a>> {
    let sessions = sessions.collect::<Vec<_>>();
    let mut parents = None;
    sessions
        .iter()
        .copied()
        .filter(|(path, session)| {
            if session.time.archived.is_some() || !session.is_user_navigable() {
                return false;
            }
            let Some(parent_id) = session.parent_id.as_deref().filter(|id| !id.trim().is_empty())
            else {
                return true;
            };
            session.is_visible_task()
                && session.directory == *path
                && parents
                    .get_or_insert_with(|| {
                        sessions
                            .iter()
                            .filter(|(path, parent)| parent.directory == *path)
                            .map(|(path, parent)| {
                                (*path, parent.id.as_str(), parent.project_id.as_str())
                            })
                            .collect::<std::collections::HashSet<_>>()
                    })
                    .contains(&(*path, parent_id, session.project_id.as_str()))
        })
        .collect()
}

pub fn compare_sessions(
    left: &SessionRef<'_>,
    right: &SessionRef<'_>,
    pinned: &std::collections::HashSet<(String, String)>,
) -> std::cmp::Ordering {
    let left_pinned = pinned.contains(&(left.1.project_id.clone(), left.1.id.clone()));
    let right_pinned = pinned.contains(&(right.1.project_id.clone(), right.1.id.clone()));
    right
        .1
        .is_first_response_pending()
        .cmp(&left.1.is_first_response_pending())
        .then_with(|| right_pinned.cmp(&left_pinned))
        .then_with(|| {
            right
                .1
                .time
                .updated
                .cmp(&left.1.time.updated)
                .then_with(|| left.1.id.cmp(&right.1.id))
                .then_with(|| left.0.cmp(right.0))
        })
}

#[allow(clippy::too_many_arguments)]
fn build_grouped_tasks<'a>(
    sessions: Vec<SessionRef<'a>>,
    limit: usize,
    pinned: &std::collections::HashSet<(String, String)>,
    collapsed_status: &std::collections::BTreeSet<TaskStatusGroup>,
    collapsed_custom: &std::collections::BTreeSet<String>,
    custom_sections: &CustomSectionsCatalog,
    show_empty_custom_sections: bool,
    activity: &dyn Fn(&str) -> (bool, bool, WorkTaskStatus),
    mut to_item: impl FnMut(SessionRef<'a>, WorkTaskStatus) -> WorkTaskItem,
) -> (Vec<WorkTaskItem>, Vec<WorkTaskGroup>, usize) {
    let classify_entry = |&((_, session), status): &(SessionRef<'a>, WorkTaskStatus)| {
        let is_pinned =
            !pinned.is_empty() && pinned.contains(&(session.project_id.clone(), session.id.clone()));
        TaskStatusGroup::classify(is_pinned, session.is_first_response_pending(), status)
    };
    let partition = partition_unified_task_groups_sorted_with_status_orders(
        sessions.into_iter().map(|entry| {
            let status = activity(&entry.1.id).2;
            (entry, status)
        }),
        limit,
        collapsed_status,
        collapsed_custom,
        |group| custom_sections.manual_session_order_when_active(group.section_key()),
        &custom_sections.sections,
        show_empty_custom_sections,
        |&((_, session), _)| custom_sections.section_id_for_session(&session.id),
        |&((_, session), _)| session.id.as_str(),
        |&(_, status)| status == WorkTaskStatus::Updated,
        classify_entry,
        |left, right| compare_sessions(&left.0, &right.0, pinned),
    );

    let mut flat = Vec::new();
    let groups = partition
        .sections
        .into_iter()
        .map(|section| {
            let items: Vec<WorkTaskItem> = section
                .items
                .into_iter()
                .map(|(entry, status)| to_item(entry, status))
                .collect();
            flat.extend(items.iter().cloned());
            WorkTaskGroup {
                key: section.key,
                collapsed: section.collapsed,
                items,
                total: section.total,
                has_unread: section.has_unread,
            }
        })
        .collect();

    (flat, groups, partition.hidden_count)
}

#[allow(clippy::too_many_arguments)]
fn build_space_groups(
    spaces: &[WorkSpaceItem],
    active_project_path: Option<&str>,
    project_order: Option<&crate::project_order::ProjectOrder>,
    custom_sections: &CustomSectionsCatalog,
    section_chat_counts: &std::collections::HashMap<&str, (usize, bool)>,
    pinned_chat_summary: (usize, bool),
    project_has_unread: &std::collections::HashSet<&str>,
    show_empty_custom_sections: bool,
) -> Vec<WorkSpaceGroup> {
    let mut pinned_indices = Vec::new();
    let mut custom_buckets: Vec<Vec<usize>> = vec![Vec::new(); custom_sections.sections.len()];
    let mut project_indices = Vec::new();

    for (idx, space) in spaces.iter().enumerate() {
        if let Some(sec_id) = custom_sections.section_id_for_project(&space.path)
            && let Some(pos) = custom_sections.sections.iter().position(|sec| sec.id == sec_id)
        {
            custom_buckets[pos].push(idx);
        } else if project_order.is_some_and(|order| order.is_pinned(&space.path)) {
            pinned_indices.push(idx);
        } else {
            project_indices.push(idx);
        }
    }

    let preferred_path = |indices: &[usize]| -> Option<String> {
        if let Some(active) = active_project_path
            && indices.iter().any(|&idx| spaces[idx].path == active)
        {
            return Some(active.to_owned());
        }
        indices.first().map(|&idx| spaces[idx].path.clone())
    };

    let mut groups = Vec::new();
    let is_collapsed =
        |key: &str| custom_sections.collapsed_work_space_sections.contains(key);

    if !pinned_indices.is_empty() {
        if custom_sections.sort_mode(SPACE_GROUP_PINNED_KEY) == CustomSectionSortMode::Updated {
            pinned_indices.sort_by(|&left_idx, &right_idx| {
                let left_max = spaces[left_idx]
                    .sessions
                    .iter()
                    .map(|s| s.details.updated)
                    .max()
                    .unwrap_or(0);
                let right_max = spaces[right_idx]
                    .sessions
                    .iter()
                    .map(|s| s.details.updated)
                    .max()
                    .unwrap_or(0);
                right_max.cmp(&left_max).then_with(|| left_idx.cmp(&right_idx))
            });
        } else {
            custom_sections.sort_projects_in_section(
                SPACE_GROUP_PINNED_KEY,
                &mut pinned_indices,
                |&idx| spaces[idx].path.as_str(),
            );
        }
        let collapsed = is_collapsed(SPACE_GROUP_PINNED_KEY);
        let default_project_path = preferred_path(&pinned_indices);
        let space_unread =
            pinned_indices.iter().any(|&idx| project_has_unread.contains(spaces[idx].path.as_str()));
        groups.push(WorkSpaceGroup {
            key: SpaceGroupKey::Pinned,
            collapsed,
            spaces: if collapsed { Vec::new() } else { pinned_indices },
            default_project_path,
            has_unread: pinned_chat_summary.1 || space_unread,
            has_chats: pinned_chat_summary.0 > 0,
        });
    }

    for (CustomSection { id, name, .. }, mut bucket) in
        custom_sections.sections.iter().zip(custom_buckets)
    {
        if bucket.is_empty() && !show_empty_custom_sections {
            continue;
        }
        custom_sections.sort_projects_in_section(id, &mut bucket, |&idx| spaces[idx].path.as_str());
        let default_project_path = preferred_path(&bucket);
        let (chat_count, section_sessions_unread) =
            section_chat_counts.get(id.as_str()).copied().unwrap_or((0, false));
        let space_unread =
            bucket.iter().any(|&idx| project_has_unread.contains(spaces[idx].path.as_str()));
        let collapsed = is_collapsed(id);
        groups.push(WorkSpaceGroup {
            key: SpaceGroupKey::Custom { id: id.clone(), name: name.clone() },
            collapsed,
            spaces: if collapsed { Vec::new() } else { bucket },
            default_project_path,
            has_unread: section_sessions_unread || space_unread,
            has_chats: chat_count > 0,
        });
    }

    if !project_indices.is_empty() {
        custom_sections.sort_projects_in_section(
            SPACE_GROUP_PROJECTS_KEY,
            &mut project_indices,
            |&idx| spaces[idx].path.as_str(),
        );
        let collapsed = is_collapsed(SPACE_GROUP_PROJECTS_KEY);
        let default_project_path = preferred_path(&project_indices);
        let space_unread = project_indices
            .iter()
            .any(|&idx| project_has_unread.contains(spaces[idx].path.as_str()));
        groups.push(WorkSpaceGroup {
            key: SpaceGroupKey::Projects,
            collapsed,
            spaces: if collapsed { Vec::new() } else { project_indices },
            default_project_path,
            has_unread: space_unread,
            has_chats: false,
        });
    }

    groups
}

fn project_matches_filter(app: &ModelInput<'_>, path: &str) -> bool {
    match app.work_sidebar_filter_scope {
        WorkSidebarFilterScope::All => true,
        WorkSidebarFilterScope::CurrentProject => app.project_path.as_deref() == Some(path),
    }
}

fn session_matches_time_filter(app: &ModelInput<'_>, updated: u64) -> bool {
    let days = match app.work_sidebar_filter_time {
        WorkSidebarFilterTime::All => return true,
        WorkSidebarFilterTime::LastDay => 1,
        WorkSidebarFilterTime::LastSevenDays => 7,
        WorkSidebarFilterTime::LastThirtyDays => 30,
    };
    let cutoff = runtime_time::now_ms().saturating_sub(days * MILLIS_PER_DAY);
    updated >= cutoff
}

fn session_matches_status_filter(app: &ModelInput<'_>, session_id: &str) -> bool {
    let (is_requesting, has_pending, status) = (app.activity)(session_id);
    let needs_confirmation = status == WorkTaskStatus::NeedsConfirmation;
    match app.work_sidebar_filter_status {
        WorkSidebarFilterStatus::All => true,
        WorkSidebarFilterStatus::NeedsConfirmation => needs_confirmation,
        WorkSidebarFilterStatus::InProgress => is_requesting && !needs_confirmation,
        WorkSidebarFilterStatus::Completed => {
            !is_requesting && !has_pending && !needs_confirmation
        }
        WorkSidebarFilterStatus::Pending => {
            !is_requesting && has_pending && !needs_confirmation
        }
    }
}

pub fn model(app: &ModelInput<'_>) -> WorkSidebarModel {
    use std::collections::{BTreeSet, HashMap};

    let empty_collapsed = BTreeSet::new();
    let empty_custom_collapsed = BTreeSet::new();
    let filtering = app.work_sidebar_filter_scope != WorkSidebarFilterScope::All
        || app.work_sidebar_filter_status != WorkSidebarFilterStatus::All
        || app.work_sidebar_filter_time != WorkSidebarFilterTime::All;
    let pinned = app.pinned;
    let mut drafts_by_project = HashMap::<_, Vec<_>>::new();
    for (path, draft) in app.drafts.iter().map(|(path, info)| (*path, info)) {
        drafts_by_project.entry(path).or_default().push(draft);
    }
    let priority = |(path, session): SessionRef<'_>| {
        (
            session.is_user_navigable(),
            session.time.updated,
            app.project_path.as_deref() == Some(path),
            session.directory == path,
        )
    };
    let mut sessions_by_id = HashMap::new();
    let mut duplicate_titles = HashMap::<_, &session_info::Info>::new();
    for path in app.recent_projects.iter().filter(|path| project_matches_filter(app, path)) {
        let sessions = collect_top_level_sessions(
            app.project_sessions
                .get(path)
                .into_iter()
                .flatten()
                .map(|session| (path.as_str(), session)),
        );
        let drafts = drafts_by_project
            .get(path.as_str())
            .into_iter()
            .flatten()
            .map(|&draft| (path.as_str(), draft));
        for candidate @ (_, session) in sessions.into_iter().chain(drafts) {
            sessions_by_id
                .entry(session.id.as_str())
                .and_modify(|existing| {
                    let (_, duplicate) = if priority(candidate) > priority(*existing) {
                        std::mem::replace(existing, candidate)
                    } else {
                        candidate
                    };
                    if duplicate.is_user_navigable() && !duplicate.title.trim().is_empty() {
                        let key = (duplicate.project_id.as_str(), duplicate.id.as_str());
                        let titled = duplicate_titles.entry(key).or_insert(duplicate);
                        if duplicate.time.updated > titled.time.updated {
                            *titled = duplicate;
                        }
                    }
                })
                .or_insert(candidate);
        }
    }
    let mut sessions_by_project = HashMap::<_, Vec<_>>::new();
    let mut task_sessions = Vec::new();
    let mut section_chat_counts = HashMap::<&str, (usize, bool)>::new();
    let mut pinned_chat_summary = (0usize, false);
    let mut project_has_unread = std::collections::HashSet::<&str>::new();
    for entry @ (path, session) in sessions_by_id.into_values() {
        let is_unread = (app.activity)(&session.id).2 == WorkTaskStatus::Updated;
        if is_unread {
            project_has_unread.insert(path);
        }
        if let Some(sec_id) = app.custom_sections.section_id_for_session(&session.id) {
            let slot = section_chat_counts.entry(sec_id).or_insert((0, false));
            if !session.is_first_response_pending() {
                slot.0 += 1;
            }
            if is_unread {
                slot.1 = true;
            }
        } else if !pinned.is_empty()
            && pinned.contains(&(session.project_id.clone(), session.id.clone()))
        {
            if !session.is_first_response_pending() {
                pinned_chat_summary.0 += 1;
            }
            if is_unread {
                pinned_chat_summary.1 = true;
            }
        }
        if session_matches_status_filter(app, &session.id)
            && session_matches_time_filter(app, session.time.updated)
        {
            task_sessions.push(entry);
            sessions_by_project.entry(path).or_default().push(entry);
        }
    }
    let row_details = |session: &session_info::Info, label: String| {
        let mut details = SessionRowDetails::new(session, label);
        if details.title.trim().is_empty()
            && let Some(titled) = duplicate_titles.get(&(session.project_id.as_str(), session.id.as_str()))
        {
            details.title.clone_from(&titled.title);
        }
        details
    };
    let task_total = task_sessions.len();
    let (tasks, task_groups, task_hidden_count) = build_grouped_tasks(
        task_sessions,
        app.work_sidebar_visible_tasks,
        pinned,
        app.work_task_collapsed_groups,
        &app.custom_sections.collapsed_work_task_sections,
        app.custom_sections,
        !filtering,
        app.activity,
        |(path, session), status| WorkTaskItem {
            id: session.id.clone(),
            project_path: path.to_owned(),
            thread_parent: session.parent_id.clone().filter(|_| session.is_visible_task()),
            project_icon_path: Some(path.to_owned()),
            details: row_details(
                session,
                project_label(app.recent_projects, app.recent_projects_edits, path),
            ),
            status,
            message: Message::Project(ProjectMessage::OpenProjectSessionPressed(
                session.directory.clone(),
                session.id.clone(),
            )),
        },
    );

    let mut spaces = app
        .recent_projects
        .iter()
        .filter(|path| project_matches_filter(app, path))
        .filter_map(|path| {
            let filtered_sessions =
                sessions_by_project.remove(path.as_str()).unwrap_or_default();
            if (app.work_sidebar_filter_status != WorkSidebarFilterStatus::All
                || app.work_sidebar_filter_time != WorkSidebarFilterTime::All)
                && filtered_sessions.is_empty()
            {
                return None;
            }

            let label = project_label(app.recent_projects, app.recent_projects_edits, path);
            let expanded = app.work_expanded_spaces.contains(path);
            let session_total = filtered_sessions.len();
            let (sessions, session_groups, session_hidden_count) = if expanded {
                let visible = app
                    .work_sidebar_space_task_visible
                    .get(path)
                    .copied()
                    .unwrap_or(WORK_SIDEBAR_SPACE_TASKS_INITIAL_VISIBLE);
                let space_collapsed =
                    app.work_space_collapsed_groups.get(path).unwrap_or(&empty_collapsed);
                let space_custom_collapsed = app
                    .custom_sections
                    .collapsed_space_inner_sections
                    .get(path)
                    .unwrap_or(&empty_custom_collapsed);
                build_grouped_tasks(
                    filtered_sessions,
                    visible,
                    pinned,
                    space_collapsed,
                    space_custom_collapsed,
                    app.custom_sections,
                    false,
                    app.activity,
                    |(space_path, session), status| WorkTaskItem {
                        id: session.id.clone(),
                        project_path: space_path.to_owned(),
                        thread_parent: session
                            .parent_id
                            .clone()
                            .filter(|_| session.is_visible_task()),
                        project_icon_path: None,
                        details: row_details(session, label.clone()),
                        status,
                        message: Message::Project(ProjectMessage::OpenProjectSessionPressed(
                            session.directory.clone(),
                            session.id.clone(),
                        )),
                    },
                )
            } else {
                (Vec::new(), Vec::new(), 0)
            };

            Some(WorkSpaceItem {
                path: path.clone(),
                label,
                selected: app.project_path.as_deref() == Some(path.as_str()),
                expanded,
                hovered: app.hovered_recent_project.as_deref() == Some(path.as_str()),
                tools_open: app.project_tools_menu_path.as_deref() == Some(path.as_str()),
                sessions,
                session_groups,
                session_hidden_count,
                session_total,
                message: Message::Project(ProjectMessage::SwitchWorkSpacePressed(path.clone())),
                toggle_message: Message::View(ViewMessage::WorkSpaceToggled(path.clone())),
                tools_message: Message::Project(ProjectMessage::ProjectToolsMenuToggled(
                    path.clone(),
                )),
            })
        })
        .collect::<Vec<_>>();
    let space_total = spaces.len();
    if let Some(order) = app.project_order {
        order.sort(&mut spaces, |space| &space.path);
    }
    spaces.truncate(app.work_sidebar_visible_spaces);
    let space_groups = build_space_groups(
        &spaces,
        app.project_path.as_deref(),
        app.project_order,
        app.custom_sections,
        &section_chat_counts,
        pinned_chat_summary,
        &project_has_unread,
        !filtering,
    );

    WorkSidebarModel {
        tasks,
        task_groups,
        task_hidden_count,
        task_total,
        spaces,
        space_groups,
        space_total,
    }
}

pub struct ModelInput<'a> {
 pub project_order: Option<&'a crate::project_order::ProjectOrder>,
 pub recent_projects: &'a [String],
 pub recent_projects_edits: &'a [String],
 pub project_path: &'a Option<String>,
 pub project_sessions: &'a std::collections::HashMap<String, Vec<session_info::Info>>,
 pub pinned: &'a std::collections::HashSet<(String, String)>,
 pub drafts: &'a [(&'a str, session_info::Info)],
 pub activity: &'a dyn Fn(&str) -> (bool, bool, WorkTaskStatus),
 pub work_sidebar_filter_scope: WorkSidebarFilterScope,
 pub work_sidebar_filter_status: WorkSidebarFilterStatus,
 pub work_sidebar_filter_time: WorkSidebarFilterTime,
 pub work_sidebar_visible_tasks: usize,
 pub work_sidebar_visible_spaces: usize,
 pub work_expanded_spaces: &'a std::collections::HashSet<String>,
 pub work_sidebar_space_task_visible: &'a std::collections::HashMap<String, usize>,
 pub work_task_collapsed_groups: &'a std::collections::BTreeSet<TaskStatusGroup>,
 pub work_space_collapsed_groups:
  &'a std::collections::BTreeMap<String, std::collections::BTreeSet<TaskStatusGroup>>,
 pub custom_sections: &'a CustomSectionsCatalog,
 pub hovered_recent_project: &'a Option<String>,
 pub project_tools_menu_path: &'a Option<String>,
}

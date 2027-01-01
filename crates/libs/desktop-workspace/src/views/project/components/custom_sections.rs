use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

use serde::{Deserialize, Serialize};

pub const SIDEBAR_CUSTOM_SECTIONS_PREF_KEY: &str = "sidebar_custom_sections";
pub const SPACE_GROUP_PINNED_KEY: &str = "__pinned__";
pub const SPACE_GROUP_PROJECTS_KEY: &str = "__projects__";
pub const SPACE_GROUP_UNSECTIONED_KEY: &str = "__unsectioned__";
pub const STATUS_GROUP_NEEDS_CONFIRMATION_KEY: &str = "__status_needs_confirmation__";
pub const STATUS_GROUP_RUNNING_KEY: &str = "__status_running__";
pub const STATUS_GROUP_PENDING_KEY: &str = "__status_pending__";
pub const STATUS_GROUP_UNREAD_KEY: &str = "__status_unread__";
pub const STATUS_GROUP_COMPLETED_KEY: &str = "__status_completed__";
pub const SECTION_HEADER_DROP_PREFIX: &str = "__section_header__:";

pub fn is_section_header_drop_target(target: &str) -> bool {
    target.starts_with(SECTION_HEADER_DROP_PREFIX)
}

pub fn is_status_group_section_key(section_id: &str) -> bool {
    matches!(
        section_id,
        STATUS_GROUP_NEEDS_CONFIRMATION_KEY
            | STATUS_GROUP_RUNNING_KEY
            | STATUS_GROUP_PENDING_KEY
            | STATUS_GROUP_UNREAD_KEY
            | STATUS_GROUP_COMPLETED_KEY
    )
}

pub fn is_builtin_section_key(section_id: &str) -> bool {
    matches!(section_id, SPACE_GROUP_PINNED_KEY | SPACE_GROUP_PROJECTS_KEY)
        || is_status_group_section_key(section_id)
}

pub fn builtin_section_default_label(section_id: &str) -> Option<&'static str> {
    match section_id {
        SPACE_GROUP_PINNED_KEY => Some("置顶"),
        SPACE_GROUP_PROJECTS_KEY => Some("项目"),
        STATUS_GROUP_NEEDS_CONFIRMATION_KEY => Some("需要确认"),
        STATUS_GROUP_RUNNING_KEY => Some("正在执行"),
        STATUS_GROUP_PENDING_KEY => Some("待处理"),
        STATUS_GROUP_UNREAD_KEY => Some("待读取"),
        STATUS_GROUP_COMPLETED_KEY => Some("空闲"),
        _ => None,
    }
}

fn is_unsectioned_status_target(section_id: &str) -> bool {
    section_id == SPACE_GROUP_UNSECTIONED_KEY || is_status_group_section_key(section_id)
}

fn is_zero(value: &u64) -> bool {
    *value == 0
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CustomSectionSortMode {
    Updated,
    #[default]
    Manual,
}

fn is_default_sort_mode(mode: &CustomSectionSortMode) -> bool {
    *mode == CustomSectionSortMode::default()
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NewSessionPlacement {
    Pinned,
    CustomSection(String),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CustomSectionItemKind {
    Session,
    Project,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CustomSectionMenuKey {
    pub scope: String,
    pub section_id: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CustomSectionDragState {
    pub scope: String,
    pub section_id: String,
    pub kind: CustomSectionItemKind,
    pub visible: Vec<String>,
    pub source: String,
    pub target: Option<String>,
    pub target_section_id: Option<String>,
    pub target_visible: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CustomSection {
    pub id: String,
    pub name: String,
    #[serde(default, skip_serializing_if = "is_default_sort_mode")]
    pub sort_mode: CustomSectionSortMode,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub manual_session_order: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub manual_project_order: Vec<String>,
}

impl CustomSection {
    pub fn new(id: impl Into<String>, name: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            name: name.into(),
            sort_mode: CustomSectionSortMode::default(),
            manual_session_order: Vec::new(),
            manual_project_order: Vec::new(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CustomSectionTarget {
    Session { project_id: String, session_id: String },
    Project { path: String },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CustomSectionModalMode {
    Create { assign_to: Option<CustomSectionTarget> },
    Rename { section_id: String },
    ArchiveChats { section_id: String, chat_count: usize, project_path: Option<String> },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CustomSectionModalState {
    pub mode: CustomSectionModalMode,
    pub name: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct CustomSectionsCatalog {
    pub sections: Vec<CustomSection>,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub follow_up: BTreeMap<String, super::session_actions::FollowUp>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub snooze_presets: Option<super::session_actions::Presets>,
    #[serde(default, skip_serializing_if = "is_default_sort_mode")]
    pub pinned_sort_mode: CustomSectionSortMode,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub pinned_manual_session_order: Vec<String>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub builtin_section_names: BTreeMap<String, String>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub builtin_section_sort_modes: BTreeMap<String, CustomSectionSortMode>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub builtin_manual_session_orders: BTreeMap<String, Vec<String>>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub builtin_manual_project_orders: BTreeMap<String, Vec<String>>,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub session_sections: BTreeMap<String, String>,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub project_sections: BTreeMap<String, String>,
    #[serde(skip_serializing_if = "BTreeSet::is_empty")]
    pub collapsed_work_task_sections: BTreeSet<String>,
    #[serde(skip_serializing_if = "BTreeSet::is_empty")]
    pub collapsed_code_task_sections: BTreeSet<String>,
    #[serde(skip_serializing_if = "BTreeSet::is_empty")]
    pub collapsed_work_space_sections: BTreeSet<String>,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub collapsed_space_inner_sections: BTreeMap<String, BTreeSet<String>>,
    #[serde(skip_serializing_if = "is_zero")]
    pub next_seq: u64,
}

fn toggle_str_set(set: &mut BTreeSet<String>, key: &str) {
    if !set.remove(key) {
        set.insert(key.to_owned());
    }
}

fn dedup_assigned_order(
    order: &mut Vec<String>,
    section_id: &str,
    assignments: &BTreeMap<String, String>,
) {
    let mut seen = HashSet::new();
    order.retain(|entry| {
        !entry.trim().is_empty()
            && assignments.get(entry).map(String::as_str) == Some(section_id)
            && seen.insert(entry.clone())
    });
}

// Empty slots follow recency. A trailing empty slot distinguishes a sparse
// layout from legacy snapshots, even when the first row alone was moved.
fn move_session_slot(
    order: &mut Vec<String>,
    visible: &[String],
    source: &str,
    target: &str,
) -> bool {
    let Some(from) = visible.iter().position(|id| id == source) else { return false };
    let Some(to) = visible.iter().position(|id| id == target) else { return false };
    if from == to {
        return false;
    }
    let mut moved = visible.to_vec();
    moved.remove(from);
    moved.insert(to, source.to_owned());
    let visible_ids: HashSet<_> = visible.iter().map(String::as_str).collect();
    let fixed: HashSet<_> = order.iter().filter(|id| visible_ids.contains(id.as_str())).cloned().collect();
    let mut slots = order.iter_mut().filter(|id| id.is_empty() || visible_ids.contains(id.as_str()));
    let mut extra = Vec::new();
    for id in moved {
        let value = if id == source || fixed.contains(&id) { id } else { String::new() };
        if let Some(slot) = slots.next() {
            *slot = value;
        } else {
            extra.push(value);
        }
    }
    order.extend(extra);
    trim_session_slots(order);
    true
}

fn trim_session_slots(order: &mut Vec<String>) {
    while order.last().is_some_and(String::is_empty) {
        order.pop();
    }
    if !order.is_empty() {
        order.push(String::new());
    }
}

fn sanitize_session_slots(order: &mut Vec<String>, valid: impl Fn(&str) -> bool) {
    let sparse = order.last().is_some_and(String::is_empty);
    let mut seen = HashSet::new();
    for id in order.iter_mut() {
        if id.trim().is_empty() || !valid(id) || !seen.insert(id.clone()) {
            id.clear();
        }
    }
    if sparse {
        trim_session_slots(order);
    } else {
        order.retain(|id| !id.is_empty());
    }
}

fn remove_session_slot(order: &mut Vec<String>, session_id: &str) -> bool {
    let Some(index) = order.iter().position(|id| id == session_id) else { return false };
    order.remove(index);
    if order.last().is_some_and(String::is_empty) {
        trim_session_slots(order);
    }
    true
}

fn reorder_visible_entries(
    order: &mut Vec<String>,
    all_assigned: impl Iterator<Item = String>,
    visible: &[String],
    source: &str,
    target: &str,
) -> bool {
    if source == target {
        return false;
    }
    let mut known = HashSet::new();
    let mut ranked: Vec<String> = order
        .iter()
        .cloned()
        .chain(all_assigned)
        .filter(|entry| known.insert(entry.clone()))
        .collect();

    let visible_set: HashSet<&str> = visible.iter().map(String::as_str).collect();
    let slots: Vec<usize> = ranked
        .iter()
        .enumerate()
        .filter(|(_, entry)| visible_set.contains(entry.as_str()))
        .map(|(index, _)| index)
        .collect();
    let mut entries: Vec<String> = slots.iter().map(|&index| ranked[index].clone()).collect();
    let Some(from) = entries.iter().position(|entry| entry == source) else {
        return false;
    };
    let Some(to) = entries.iter().position(|entry| entry == target) else {
        return false;
    };
    if from == to {
        return false;
    }
    let moved = entries.remove(from);
    entries.insert(to, moved);
    for (index, entry) in slots.into_iter().zip(entries) {
        ranked[index] = entry;
    }
    *order = ranked;
    true
}

impl CustomSectionsCatalog {
    pub fn from_config(cfg: &serde_json::Value) -> Option<Self> {
        let value = cfg.get(SIDEBAR_CUSTOM_SECTIONS_PREF_KEY)?;
        let mut catalog: Self = serde_json::from_value(value.clone()).ok()?;
        catalog.sanitize();
        Some(catalog)
    }

    pub fn to_json(&self) -> serde_json::Value {
        serde_json::to_value(self).unwrap_or_else(|_| serde_json::json!({}))
    }

    pub fn sanitize(&mut self) {
        let mut seen = BTreeSet::new();
        self.sections.retain_mut(|section| {
            let trimmed = section.name.trim();
            if section.id.trim().is_empty()
                || trimmed.is_empty()
                || !seen.insert(section.id.clone())
            {
                return false;
            }
            if trimmed.len() != section.name.len() {
                section.name = trimmed.to_owned();
            }
            true
        });
        self.session_sections.retain(|session_id, section_id| {
            !session_id.is_empty()
                && (seen.contains(section_id) || is_status_group_section_key(section_id))
        });
        self.project_sections
            .retain(|path, section_id| !path.trim().is_empty() && seen.contains(section_id));
        sanitize_session_slots(&mut self.pinned_manual_session_order, |_| true);
        self.builtin_section_names.retain(|key, name| {
            let trimmed = name.trim();
            if !is_builtin_section_key(key) || trimmed.is_empty() {
                return false;
            }
            if trimmed.len() != name.len() {
                *name = trimmed.to_owned();
            }
            true
        });
        self.builtin_section_sort_modes
            .retain(|key, _| is_builtin_section_key(key) && key != SPACE_GROUP_PINNED_KEY);
        self.builtin_manual_session_orders.retain(|key, order| {
            if !is_status_group_section_key(key) {
                return false;
            }
            sanitize_session_slots(order, |_| true);
            !order.is_empty()
        });
        self.builtin_manual_project_orders.retain(|key, order| {
            if !matches!(key.as_str(), SPACE_GROUP_PINNED_KEY | SPACE_GROUP_PROJECTS_KEY) {
                return false;
            }
            let mut seen_entries = HashSet::new();
            order.retain(|entry| !entry.trim().is_empty() && seen_entries.insert(entry.clone()));
            !order.is_empty()
        });
        for section in &mut self.sections {
            sanitize_session_slots(&mut section.manual_session_order, |id| {
                self.session_sections.get(id) == Some(&section.id)
            });
            dedup_assigned_order(
                &mut section.manual_project_order,
                &section.id,
                &self.project_sections,
            );
        }
        self.collapsed_work_task_sections.retain(|id| seen.contains(id));
        self.collapsed_code_task_sections.retain(|id| seen.contains(id));
        self.collapsed_work_space_sections.retain(|id| {
            matches!(id.as_str(), SPACE_GROUP_PINNED_KEY | SPACE_GROUP_PROJECTS_KEY)
                || seen.contains(id)
        });
        self.collapsed_space_inner_sections.retain(|path, set| {
            set.retain(|id| seen.contains(id));
            !path.trim().is_empty() && !set.is_empty()
        });
    }

    pub fn has_section(&self, section_id: &str) -> bool {
        self.sections.iter().any(|section| section.id == section_id)
    }

    pub fn section(&self, section_id: &str) -> Option<&CustomSection> {
        self.sections.iter().find(|section| section.id == section_id)
    }

    pub fn section_name(&self, section_id: &str) -> Option<&str> {
        self.section(section_id).map(|section| section.name.as_str())
    }

    pub fn builtin_section_custom_name(&self, section_id: &str) -> Option<&str> {
        self.builtin_section_names.get(section_id).map(String::as_str)
    }

    pub fn section_display_name<'a>(&'a self, section_id: &str, default_label: &'a str) -> &'a str {
        if let Some(section) = self.section(section_id) {
            return section.name.as_str();
        }
        if let Some(custom_name) = self.builtin_section_names.get(section_id) {
            return custom_name.as_str();
        }
        default_label
    }

    pub fn sort_mode(&self, section_id: &str) -> CustomSectionSortMode {
        if section_id == SPACE_GROUP_PINNED_KEY {
            return self.pinned_sort_mode;
        }
        if let Some(section) = self.section(section_id) {
            return section.sort_mode;
        }
        if is_builtin_section_key(section_id) {
            return self.builtin_section_sort_modes.get(section_id).copied().unwrap_or_else(|| {
                if section_id == SPACE_GROUP_PROJECTS_KEY {
                    CustomSectionSortMode::Updated
                } else {
                    CustomSectionSortMode::default()
                }
            });
        }
        CustomSectionSortMode::Updated
    }

    pub fn manual_session_order_when_active(&self, section_id: &str) -> Option<&[String]> {
        if self.sort_mode(section_id) != CustomSectionSortMode::Manual {
            return None;
        }
        if section_id == SPACE_GROUP_PINNED_KEY {
            return (!self.pinned_manual_session_order.is_empty())
                .then_some(self.pinned_manual_session_order.as_slice());
        }
        if let Some(section) = self.section(section_id) {
            return (!section.manual_session_order.is_empty())
                .then_some(section.manual_session_order.as_slice());
        }
        if is_status_group_section_key(section_id) {
            return self
                .builtin_manual_session_orders
                .get(section_id)
                .filter(|order| !order.is_empty())
                .map(Vec::as_slice);
        }
        None
    }

    pub fn pinned_manual_order_when_active(&self) -> Option<&[String]> {
        self.manual_session_order_when_active(SPACE_GROUP_PINNED_KEY)
    }

    pub fn record_pinned_session(&mut self, session_id: &str, pinned: bool) -> bool {
        if session_id.trim().is_empty() {
            return false;
        }
        if !pinned {
            return remove_session_slot(&mut self.pinned_manual_session_order, session_id);
        }
        if (self.pinned_sort_mode == CustomSectionSortMode::Manual
            || !self.pinned_manual_session_order.is_empty())
            && !self.pinned_manual_session_order.iter().any(|entry| entry == session_id)
        {
            self.pinned_manual_session_order.insert(0, session_id.to_owned());
            return true;
        }
        false
    }

    pub fn section_id_for_session(&self, session_id: &str) -> Option<&str> {
        let id = self.session_sections.get(session_id)?.as_str();
        (is_status_group_section_key(id) || self.has_section(id)).then_some(id)
    }

    pub fn section_id_for_project(&self, project_path: &str) -> Option<&str> {
        let id = self.project_sections.get(project_path)?.as_str();
        self.has_section(id).then_some(id)
    }

    pub fn create_section(&mut self, raw_name: &str) -> Option<String> {
        let name = raw_name.trim();
        if name.is_empty() {
            return None;
        }
        loop {
            self.next_seq = self.next_seq.wrapping_add(1);
            let candidate = format!("sec-{}-{}", runtime_time::now_ms(), self.next_seq);
            if !self.has_section(&candidate) {
                self.sections.push(CustomSection::new(candidate.clone(), name));
                return Some(candidate);
            }
        }
    }

    pub fn rename_section(&mut self, section_id: &str, raw_name: &str) -> bool {
        let name = raw_name.trim();
        if name.is_empty() {
            return false;
        }
        if let Some(section) = self.sections.iter_mut().find(|section| section.id == section_id) {
            section.name = name.to_owned();
            return true;
        }
        if is_builtin_section_key(section_id) {
            if builtin_section_default_label(section_id) == Some(name) {
                return self.builtin_section_names.remove(section_id).is_some();
            }
            let prev = self.builtin_section_names.insert(section_id.to_owned(), name.to_owned());
            return prev.as_deref() != Some(name);
        }
        false
    }

    pub fn delete_section(&mut self, section_id: &str) -> bool {
        let before = self.sections.len();
        self.sections.retain(|section| section.id != section_id);
        if self.sections.len() == before {
            return false;
        }
        self.session_sections.retain(|_, id| id != section_id);
        self.project_sections.retain(|_, id| id != section_id);
        self.collapsed_work_task_sections.remove(section_id);
        self.collapsed_code_task_sections.remove(section_id);
        self.collapsed_work_space_sections.remove(section_id);
        self.collapsed_space_inner_sections.retain(|_, set| {
            set.remove(section_id);
            !set.is_empty()
        });
        true
    }

    pub fn assign_session(&mut self, session_id: &str, section_id: Option<&str>) -> bool {
        if session_id.trim().is_empty() {
            return false;
        }
        match section_id {
            Some(target) => {
                if !is_status_group_section_key(target) && !self.has_section(target) {
                    return false;
                }
                let prev = self.session_sections.insert(session_id.to_owned(), target.to_owned());
                if prev.as_deref() == Some(target) {
                    return false;
                }
                remove_session_slot(&mut self.pinned_manual_session_order, session_id);
                if let Some(prev_id) = prev
                    && let Some(prev_sec) = self.sections.iter_mut().find(|s| s.id == prev_id)
                {
                    remove_session_slot(&mut prev_sec.manual_session_order, session_id);
                }
                true
            }
            None => {
                let Some(prev_id) = self.session_sections.remove(session_id) else {
                    return false;
                };
                if let Some(prev_sec) = self.sections.iter_mut().find(|s| s.id == prev_id) {
                    remove_session_slot(&mut prev_sec.manual_session_order, session_id);
                }
                true
            }
        }
    }

    pub fn assign_project(&mut self, project_path: &str, section_id: Option<&str>) -> bool {
        if project_path.trim().is_empty() {
            return false;
        }
        match section_id {
            Some(target) => {
                if !self.has_section(target) {
                    return false;
                }
                let prev =
                    self.project_sections.insert(project_path.to_owned(), target.to_owned());
                if prev.as_deref() == Some(target) {
                    return false;
                }
                if let Some(prev_id) = prev
                    && let Some(prev_sec) = self.sections.iter_mut().find(|s| s.id == prev_id)
                {
                    prev_sec.manual_project_order.retain(|entry| entry != project_path);
                }
                if let Some(target_sec) = self.sections.iter_mut().find(|s| s.id == target)
                    && (target_sec.sort_mode == CustomSectionSortMode::Manual
                        || !target_sec.manual_project_order.is_empty())
                    && !target_sec.manual_project_order.iter().any(|entry| entry == project_path)
                {
                    target_sec.manual_project_order.insert(0, project_path.to_owned());
                }
                true
            }
            None => {
                let Some(prev_id) = self.project_sections.remove(project_path) else {
                    return false;
                };
                if let Some(prev_sec) = self.sections.iter_mut().find(|s| s.id == prev_id) {
                    prev_sec.manual_project_order.retain(|entry| entry != project_path);
                }
                true
            }
        }
    }

    pub fn set_sort_mode(
        &mut self,
        section_id: &str,
        mode: CustomSectionSortMode,
        _seed_sessions: &[String],
        seed_projects: &[String],
    ) -> bool {
        if section_id == SPACE_GROUP_PINNED_KEY {
            let mut changed = self.pinned_sort_mode != mode;
            self.pinned_sort_mode = mode;
            if mode == CustomSectionSortMode::Manual {
                if !seed_projects.is_empty() {
                    let order = self
                        .builtin_manual_project_orders
                        .entry(SPACE_GROUP_PINNED_KEY.to_owned())
                        .or_default();
                    for path in seed_projects {
                        if !path.trim().is_empty() && !order.contains(path) {
                            order.push(path.clone());
                            changed = true;
                        }
                    }
                }
            }
            return changed;
        }
        if is_builtin_section_key(section_id) {
            let mut changed = self.sort_mode(section_id) != mode;
            if changed {
                self.builtin_section_sort_modes.insert(section_id.to_owned(), mode);
            }
            if mode == CustomSectionSortMode::Manual {
                if section_id == SPACE_GROUP_PROJECTS_KEY && !seed_projects.is_empty() {
                    let order =
                        self.builtin_manual_project_orders.entry(section_id.to_owned()).or_default();
                    for path in seed_projects {
                        if !path.trim().is_empty() && !order.contains(path) {
                            order.push(path.clone());
                            changed = true;
                        }
                    }
                }
            }
            return changed;
        }
        let assigned_projects = &self.project_sections;
        let Some(section) = self.sections.iter_mut().find(|section| section.id == section_id)
        else {
            return false;
        };
        let mut changed = section.sort_mode != mode;
        section.sort_mode = mode;
        if mode == CustomSectionSortMode::Manual {
            for path in seed_projects {
                if assigned_projects.get(path).map(String::as_str) == Some(section_id)
                    && !section.manual_project_order.contains(path)
                {
                    section.manual_project_order.push(path.clone());
                    changed = true;
                }
            }
        }
        changed
    }

    pub fn move_session_in_section(
        &mut self,
        section_id: &str,
        visible: &[String],
        source: &str,
        target: &str,
    ) -> bool {
        if self.sort_mode(section_id) != CustomSectionSortMode::Manual {
            return false;
        }
        if section_id == SPACE_GROUP_PINNED_KEY {
            if !visible.iter().any(|s| s == source) || !visible.iter().any(|s| s == target) {
                return false;
            }
            if move_session_slot(&mut self.pinned_manual_session_order, visible, source, target) {
                self.pinned_sort_mode = CustomSectionSortMode::Manual;
                return true;
            }
            return false;
        }
        if is_status_group_section_key(section_id) {
            if !visible.iter().any(|s| s == source) || !visible.iter().any(|s| s == target) {
                return false;
            }
            let order = self.builtin_manual_session_orders.entry(section_id.to_owned()).or_default();
            if move_session_slot(order, visible, source, target) {
                self.builtin_section_sort_modes
                    .insert(section_id.to_owned(), CustomSectionSortMode::Manual);
                return true;
            }
            return false;
        }
        if self.section_id_for_session(source) != Some(section_id)
            || self.section_id_for_session(target) != Some(section_id)
        {
            return false;
        }
        let Some(section) = self.sections.iter_mut().find(|section| section.id == section_id)
        else {
            return false;
        };
        if move_session_slot(&mut section.manual_session_order, visible, source, target) {
            section.sort_mode = CustomSectionSortMode::Manual;
            true
        } else {
            false
        }
    }

    pub fn move_project_in_section(
        &mut self,
        section_id: &str,
        visible: &[String],
        source: &str,
        target: &str,
    ) -> bool {
        if matches!(section_id, SPACE_GROUP_PINNED_KEY | SPACE_GROUP_PROJECTS_KEY) {
            if !visible.iter().any(|p| p == source) || !visible.iter().any(|p| p == target) {
                return false;
            }
            let order = self.builtin_manual_project_orders.entry(section_id.to_owned()).or_default();
            if reorder_visible_entries(order, visible.iter().cloned(), visible, source, target) {
                if section_id == SPACE_GROUP_PINNED_KEY {
                    self.pinned_sort_mode = CustomSectionSortMode::Manual;
                } else {
                    self.builtin_section_sort_modes
                        .insert(section_id.to_owned(), CustomSectionSortMode::Manual);
                }
                return true;
            }
            return false;
        }
        if self.section_id_for_project(source) != Some(section_id)
            || self.section_id_for_project(target) != Some(section_id)
        {
            return false;
        }
        let all_assigned: Vec<String> = visible
            .iter()
            .filter(|path| {
                self.project_sections.get(*path).map(String::as_str) == Some(section_id)
            })
            .cloned()
            .chain(
                self.project_sections
                    .iter()
                    .filter(|(_, sec)| sec.as_str() == section_id)
                    .map(|(path, _)| path.clone()),
            )
            .collect();
        let Some(section) = self.sections.iter_mut().find(|section| section.id == section_id)
        else {
            return false;
        };
        if reorder_visible_entries(
            &mut section.manual_project_order,
            all_assigned.into_iter(),
            visible,
            source,
            target,
        ) {
            section.sort_mode = CustomSectionSortMode::Manual;
            true
        } else {
            false
        }
    }

    pub fn sort_projects_in_section<'p, T>(
        &self,
        section_id: &str,
        items: &mut [T],
        path_fn: impl Fn(&T) -> &'p str,
    ) {
        if self.sort_mode(section_id) != CustomSectionSortMode::Manual {
            return;
        }
        let manual_order = self
            .section(section_id)
            .map(|sec| sec.manual_project_order.as_slice())
            .or_else(|| self.builtin_manual_project_orders.get(section_id).map(Vec::as_slice))
            .unwrap_or(&[]);
        if manual_order.is_empty() {
            return;
        }
        let positions: HashMap<&str, usize> =
            manual_order.iter().enumerate().map(|(idx, path)| (path.as_str(), idx)).collect();
        items.sort_by_key(|item| positions.get(path_fn(item)).copied().unwrap_or(usize::MAX));
    }

    pub fn toggle_work_task_section(&mut self, section_id: &str) {
        toggle_str_set(&mut self.collapsed_work_task_sections, section_id);
    }

    pub fn toggle_code_task_section(&mut self, section_id: &str) {
        toggle_str_set(&mut self.collapsed_code_task_sections, section_id);
    }

    pub fn toggle_work_space_section(&mut self, group_key: &str) {
        toggle_str_set(&mut self.collapsed_work_space_sections, group_key);
    }

    pub fn toggle_space_inner_section(&mut self, project_path: &str, section_id: &str) {
        let entry = self.collapsed_space_inner_sections.entry(project_path.to_owned()).or_default();
        toggle_str_set(entry, section_id);
        if entry.is_empty() {
            self.collapsed_space_inner_sections.remove(project_path);
        }
    }

    pub fn can_accept_session_drop(
        &self,
        drag: &CustomSectionDragState,
        target_section_id: &str,
        target: Option<&str>,
    ) -> bool {
        if drag.kind != CustomSectionItemKind::Session || drag.source.trim().is_empty() {
            return false;
        }
        let valid_section = target_section_id == SPACE_GROUP_PINNED_KEY
            || is_unsectioned_status_target(target_section_id)
            || self.has_section(target_section_id);
        if !valid_section {
            return false;
        }
        if target_section_id != drag.section_id {
            return true;
        }
        let Some(target_id) = target.filter(|t| !is_section_header_drop_target(t)) else {
            return false;
        };
        if target_id == drag.source || target_section_id == SPACE_GROUP_UNSECTIONED_KEY {
            return false;
        }
        self.sort_mode(target_section_id) == CustomSectionSortMode::Manual
    }

    pub fn apply_session_drop(&mut self, drag: &CustomSectionDragState) -> bool {
        let Some(target) = drag.target.as_deref() else {
            return false;
        };
        let target_section_id = drag
            .target_section_id
            .as_deref()
            .unwrap_or(drag.section_id.as_str());
        if !self.can_accept_session_drop(drag, target_section_id, Some(target)) {
            return false;
        }
        if target_section_id == drag.section_id {
            return self.move_session_in_section(
                &drag.section_id,
                &drag.visible,
                &drag.source,
                target,
            );
        }
        if let Some(order) = self.builtin_manual_session_orders.get_mut(&drag.section_id) {
            remove_session_slot(order, &drag.source);
            if order.is_empty() {
                self.builtin_manual_session_orders.remove(&drag.section_id);
            }
        }
        let target_item =
            (!is_section_header_drop_target(target) && target != drag.source).then_some(target);
        if target_section_id == SPACE_GROUP_PINNED_KEY {
            let mut changed = self.assign_session(&drag.source, None);
            changed |= self.record_pinned_session(&drag.source, true);
            if let Some(target_row) = target_item
                && self.sort_mode(SPACE_GROUP_PINNED_KEY) == CustomSectionSortMode::Manual
            {
                let mut combined = Vec::with_capacity(drag.target_visible.len() + 1);
                combined.push(drag.source.clone());
                combined.extend(
                    drag.target_visible
                        .iter()
                        .filter(|id| id.as_str() != drag.source)
                        .cloned(),
                );
                changed |= self.move_session_in_section(
                    SPACE_GROUP_PINNED_KEY,
                    &combined,
                    &drag.source,
                    target_row,
                );
            }
            return changed;
        }
        if target_section_id == SPACE_GROUP_UNSECTIONED_KEY {
            let mut changed = self.record_pinned_session(&drag.source, false);
            changed |= self.assign_session(&drag.source, None);
            return changed;
        }
        if is_status_group_section_key(target_section_id) || self.has_section(target_section_id) {
            let mut changed = self.record_pinned_session(&drag.source, false);
            changed |= self.assign_session(&drag.source, Some(target_section_id));
            if let Some(target_row) = target_item
                && self.sort_mode(target_section_id) == CustomSectionSortMode::Manual
            {
                let mut combined = Vec::with_capacity(drag.target_visible.len() + 1);
                combined.push(drag.source.clone());
                combined.extend(
                    drag.target_visible
                        .iter()
                        .filter(|id| id.as_str() != drag.source)
                        .cloned(),
                );
                changed |= self.move_session_in_section(
                    target_section_id,
                    &combined,
                    &drag.source,
                    target_row,
                );
            }
            return changed;
        }
        false
    }
}

#[cfg(test)]
#[path = "custom_sections_tests.rs"]
mod tests;

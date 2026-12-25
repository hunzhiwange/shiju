use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

use serde::{Deserialize, Serialize};

pub const SIDEBAR_CUSTOM_SECTIONS_PREF_KEY: &str = "sidebar_custom_sections";
pub const SPACE_GROUP_PINNED_KEY: &str = "__pinned__";
pub const SPACE_GROUP_PROJECTS_KEY: &str = "__projects__";
pub const SPACE_GROUP_UNSECTIONED_KEY: &str = "__unsectioned__";
pub const SECTION_HEADER_DROP_PREFIX: &str = "__section_header__:";

pub fn is_section_header_drop_target(target: &str) -> bool {
    target.starts_with(SECTION_HEADER_DROP_PREFIX)
}

fn is_zero(value: &u64) -> bool {
    *value == 0
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CustomSectionSortMode {
    #[default]
    Updated,
    Manual,
}

fn is_default_sort_mode(mode: &CustomSectionSortMode) -> bool {
    *mode == CustomSectionSortMode::Updated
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
            sort_mode: CustomSectionSortMode::Updated,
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
    ArchiveChats { section_id: String, chat_count: usize },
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
    #[serde(default, skip_serializing_if = "is_default_sort_mode")]
    pub pinned_sort_mode: CustomSectionSortMode,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub pinned_manual_session_order: Vec<String>,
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
        self.session_sections
            .retain(|session_id, section_id| !session_id.is_empty() && seen.contains(section_id));
        self.project_sections
            .retain(|path, section_id| !path.trim().is_empty() && seen.contains(section_id));
        let mut pinned_seen = HashSet::new();
        self.pinned_manual_session_order
            .retain(|entry| !entry.trim().is_empty() && pinned_seen.insert(entry.clone()));
        for section in &mut self.sections {
            dedup_assigned_order(
                &mut section.manual_session_order,
                &section.id,
                &self.session_sections,
            );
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

    pub fn sort_mode(&self, section_id: &str) -> CustomSectionSortMode {
        if section_id == SPACE_GROUP_PINNED_KEY {
            return self.pinned_sort_mode;
        }
        self.section(section_id).map(|section| section.sort_mode).unwrap_or_default()
    }

    pub fn pinned_manual_order_when_active(&self) -> Option<&[String]> {
        (self.pinned_sort_mode == CustomSectionSortMode::Manual
            && !self.pinned_manual_session_order.is_empty())
        .then_some(self.pinned_manual_session_order.as_slice())
    }

    pub fn record_pinned_session(&mut self, session_id: &str, pinned: bool) -> bool {
        if session_id.trim().is_empty() {
            return false;
        }
        if !pinned {
            let before = self.pinned_manual_session_order.len();
            self.pinned_manual_session_order.retain(|entry| entry != session_id);
            return self.pinned_manual_session_order.len() != before;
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
        self.has_section(id).then_some(id)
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
        let Some(section) = self.sections.iter_mut().find(|section| section.id == section_id)
        else {
            return false;
        };
        section.name = name.to_owned();
        true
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
                if !self.has_section(target) {
                    return false;
                }
                let prev = self.session_sections.insert(session_id.to_owned(), target.to_owned());
                if prev.as_deref() == Some(target) {
                    return false;
                }
                self.pinned_manual_session_order.retain(|entry| entry != session_id);
                if let Some(prev_id) = prev
                    && let Some(prev_sec) = self.sections.iter_mut().find(|s| s.id == prev_id)
                {
                    prev_sec.manual_session_order.retain(|entry| entry != session_id);
                }
                if let Some(target_sec) = self.sections.iter_mut().find(|s| s.id == target)
                    && (target_sec.sort_mode == CustomSectionSortMode::Manual
                        || !target_sec.manual_session_order.is_empty())
                    && !target_sec.manual_session_order.iter().any(|entry| entry == session_id)
                {
                    target_sec.manual_session_order.insert(0, session_id.to_owned());
                }
                true
            }
            None => {
                let Some(prev_id) = self.session_sections.remove(session_id) else {
                    return false;
                };
                if let Some(prev_sec) = self.sections.iter_mut().find(|s| s.id == prev_id) {
                    prev_sec.manual_session_order.retain(|entry| entry != session_id);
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
        seed_sessions: &[String],
        seed_projects: &[String],
    ) -> bool {
        if section_id == SPACE_GROUP_PINNED_KEY {
            let mut changed = self.pinned_sort_mode != mode;
            self.pinned_sort_mode = mode;
            if mode == CustomSectionSortMode::Manual {
                for sid in seed_sessions {
                    if !sid.trim().is_empty() && !self.pinned_manual_session_order.contains(sid) {
                        self.pinned_manual_session_order.push(sid.clone());
                        changed = true;
                    }
                }
            }
            return changed;
        }
        let assigned_sessions = &self.session_sections;
        let assigned_projects = &self.project_sections;
        let Some(section) = self.sections.iter_mut().find(|section| section.id == section_id)
        else {
            return false;
        };
        let mut changed = section.sort_mode != mode;
        section.sort_mode = mode;
        if mode == CustomSectionSortMode::Manual {
            for sid in seed_sessions {
                if assigned_sessions.get(sid).map(String::as_str) == Some(section_id)
                    && !section.manual_session_order.contains(sid)
                {
                    section.manual_session_order.push(sid.clone());
                    changed = true;
                }
            }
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
        if section_id == SPACE_GROUP_PINNED_KEY {
            if !visible.iter().any(|s| s == source) || !visible.iter().any(|s| s == target) {
                return false;
            }
            if reorder_visible_entries(
                &mut self.pinned_manual_session_order,
                visible.iter().cloned(),
                visible,
                source,
                target,
            ) {
                self.pinned_sort_mode = CustomSectionSortMode::Manual;
                return true;
            }
            return false;
        }
        if self.section_id_for_session(source) != Some(section_id)
            || self.section_id_for_session(target) != Some(section_id)
        {
            return false;
        }
        let all_assigned: Vec<String> = visible
            .iter()
            .filter(|sid| self.session_sections.get(*sid).map(String::as_str) == Some(section_id))
            .cloned()
            .chain(
                self.session_sections
                    .iter()
                    .filter(|(_, sec)| sec.as_str() == section_id)
                    .map(|(sid, _)| sid.clone()),
            )
            .collect();
        let Some(section) = self.sections.iter_mut().find(|section| section.id == section_id)
        else {
            return false;
        };
        if reorder_visible_entries(
            &mut section.manual_session_order,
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

    pub fn move_project_in_section(
        &mut self,
        section_id: &str,
        visible: &[String],
        source: &str,
        target: &str,
    ) -> bool {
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
        let Some(section) = self
            .section(section_id)
            .filter(|sec| sec.sort_mode == CustomSectionSortMode::Manual)
        else {
            return;
        };
        if section.manual_project_order.is_empty() {
            return;
        }
        let positions: HashMap<&str, usize> = section
            .manual_project_order
            .iter()
            .enumerate()
            .map(|(idx, path)| (path.as_str(), idx))
            .collect();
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
            || target_section_id == SPACE_GROUP_UNSECTIONED_KEY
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
        if self.has_section(target_section_id) {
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

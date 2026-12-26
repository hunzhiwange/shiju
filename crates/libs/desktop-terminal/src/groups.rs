use crate::TerminalState;
use crate::message::TabCloseScope;
use crate::panes::TerminalPanes;

impl<S: Copy + Into<&'static str>> TerminalState<S> {
    pub fn active_group(&self) -> u64 {
        self.active_group
    }

    pub fn group_panes(&self, id: u64) -> Option<&TerminalPanes> {
        if id == self.active_group {
            Some(&self.panes)
        } else {
            self.parked_groups.get(&id)
        }
    }

    pub fn groups(&self) -> impl Iterator<Item = (u64, bool)> + '_ {
        self.group_order.iter().map(|&id| (id, id == self.active_group))
    }

    pub fn group_name(&self, id: u64) -> Option<&str> {
        self.group_names.get(&id).map(String::as_str)
    }

    pub fn group_resource(&self, id: u64) -> Option<u64> {
        self.group_resources.get(&id).copied()
    }

    pub fn group_ids_for_resource(&self, resource: Option<u64>) -> impl Iterator<Item = u64> + '_ {
        self.groups()
            .map(|(id, _)| id)
            .filter(move |&id| self.group_resource(id) == resource)
    }

    pub fn bind_active_group_to_resource(&mut self, resource: u64) {
        self.group_resources.insert(self.active_group, resource);
    }

    pub fn release_resource_groups(&mut self, resource: u64) {
        self.group_resources.retain(|_, owner| *owner != resource);
    }

    pub(crate) fn has_group(&self, id: u64) -> bool {
        id == self.active_group || self.parked_groups.contains_key(&id)
    }

    pub(crate) fn rename_group(&mut self, id: u64, title: &str) {
        let title = title.trim();
        if self.has_group(id) && !title.is_empty() {
            self.group_names.insert(id, title.to_owned());
        }
    }

    pub fn new_group(&mut self) -> bool {
        self.resume_workspace();
        let last = self.parked_groups.last_key_value().map_or(0, |(&id, _)| id);
        let Some(id) = last.max(self.active_group).checked_add(1) else {
            return false;
        };
        self.parked_groups.insert(id, TerminalPanes::default());
        self.group_order.push(id);
        if let Some(resource) = self.group_resource(self.active_group) {
            self.group_resources.insert(id, resource);
        }
        self.select_group(id)
    }

    pub fn duplicate_group(
        &mut self,
        source_id: u64,
        fallback_cwd: Option<std::path::PathBuf>,
    ) -> bool {
        let resource = self.group_resource(self.active_group);
        if !self.has_group(source_id) || self.group_resource(source_id) != resource {
            return false;
        }
        let last = self.parked_groups.last_key_value().map_or(0, |(&id, _)| id);
        let Some(id) = last.max(self.active_group).checked_add(1) else {
            return false;
        };
        let Some(source_panes) = self.group_panes(source_id) else {
            return false;
        };
        let template = crate::workspace::SavedLayout::capture(source_panes, |tab_id| tab_id);
        let source_tab_ids: Vec<u64> = source_panes
            .grid
            .iter()
            .flat_map(|(_, pane)| pane.tabs.iter().copied())
            .collect();
        let mut id_map = std::collections::HashMap::with_capacity(source_tab_ids.len());
        let mut remaining = std::collections::HashSet::with_capacity(source_tab_ids.len());
        for old_id in source_tab_ids {
            if id_map.contains_key(&old_id) {
                continue;
            }
            if let Some(tab) = self.spawn_duplicate_of(old_id, fallback_cwd.clone()) {
                let new_id = tab.id;
                self.tabs.push(tab);
                id_map.insert(old_id, new_id);
                remaining.insert(new_id);
            }
        }
        let panes = template.restore(|old_id| id_map.get(old_id).copied(), &mut remaining);
        self.parked_groups.insert(id, panes);
        if let Some(pos) = self.group_order.iter().position(|&group| group == source_id) {
            self.group_order.insert(pos + 1, id);
        } else {
            self.group_order.push(id);
        }
        if let Some(name) = self.group_names.get(&source_id).cloned() {
            self.group_names.insert(id, name);
        }
        if let Some(resource) = resource {
            self.group_resources.insert(id, resource);
        }
        self.select_group(id)
    }

    pub(crate) fn move_group(&mut self, source: u64, target: u64) -> bool {
        self.group_menu = None;
        let resource = self.group_resource(self.active_group);
        crate::group_order::move_to(&mut self.group_order, source, target, |id| {
            self.group_resources.get(&id).copied() == resource
        })
    }

    pub fn select_group(&mut self, id: u64) -> bool {
        let Some(next) = self.parked_groups.remove(&id) else {
            return false;
        };
        self.panes.split_menu = None;
        self.group_menu = None;
        self.group_rename = None;
        let old = std::mem::replace(&mut self.panes, next);
        self.parked_groups.insert(self.active_group, old);
        self.active_group = id;
        self.active_id = self.panes.grid.get(self.panes.focused).and_then(|pane| pane.active_id);
        self.tab_context_menu_id = None;
        self.tab_context_menu_pos = None;
        self.content_menu = None;
        self.content_menu_link = None;
        true
    }

    pub fn close_group(&mut self, id: u64) -> bool {
        let resource = self.group_resource(self.active_group);
        if self.group_resource(id) != resource {
            return false;
        }
        if id == self.active_group {
            let Some(next) = crate::group_order::after_close(self.group_ids_for_resource(resource), id)
            else {
                return false;
            };
            self.select_group(next);
        }
        let Some(closed) = self.parked_groups.remove(&id) else {
            return false;
        };
        self.group_menu = None;
        self.group_order.retain(|&group| group != id);
        self.group_names.remove(&id);
        self.group_resources.remove(&id);
        for id in closed.grid.iter().flat_map(|(_, pane)| pane.tabs.iter()) {
            self.close_terminal(*id);
        }
        true
    }

    pub(crate) fn close_groups(&mut self, anchor: u64, scope: TabCloseScope) -> bool {
        self.group_menu = None;
        let groups: Vec<_> = self
            .group_ids_for_resource(self.group_resource(self.active_group))
            .collect();
        let targets = scope.targets(&groups, anchor);
        if targets.is_empty() || (matches!(scope, TabCloseScope::All) && !self.new_group()) {
            return false;
        }

        let active = self.active_group;
        for &id in targets.iter().filter(|&&id| id != active) {
            self.close_group(id);
        }
        if targets.contains(&active) {
            self.close_group(active);
        }
        true
    }
}

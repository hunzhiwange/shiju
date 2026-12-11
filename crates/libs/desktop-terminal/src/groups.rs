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
        self.parked_groups
            .range(..self.active_group)
            .map(|(&id, _)| (id, false))
            .chain(std::iter::once((self.active_group, true)))
            .chain(self.parked_groups.range(self.active_group..).map(|(&id, _)| (id, false)))
    }

    pub fn group_name(&self, id: u64) -> Option<&str> {
        self.group_names.get(&id).map(String::as_str)
    }

    pub fn group_resource(&self, id: u64) -> Option<u64> {
        self.group_resources.get(&id).copied()
    }

    /// Groups in one resource tab, or dock groups when `resource` is `None`.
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
        let last = self.parked_groups.last_key_value().map_or(0, |(&id, _)| id);
        let Some(id) = last.max(self.active_group).checked_add(1) else {
            return false;
        };
        self.parked_groups.insert(id, TerminalPanes::default());
        if let Some(resource) = self.group_resource(self.active_group) {
            self.group_resources.insert(id, resource);
        }
        self.select_group(id)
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
        true
    }

    pub fn close_group(&mut self, id: u64) -> bool {
        let resource = self.group_resource(self.active_group);
        if self.group_resource(id) != resource {
            return false;
        }
        if id == self.active_group {
            let Some((&next, _)) = self
                .parked_groups
                .range(id..)
                .find(|&(&id, _)| self.group_resource(id) == resource)
                .or_else(|| {
                    self.parked_groups
                        .iter()
                        .rev()
                        .find(|&(&id, _)| self.group_resource(id) == resource)
                })
            else {
                return false;
            };
            self.select_group(next);
        }
        let Some(closed) = self.parked_groups.remove(&id) else {
            return false;
        };
        self.group_menu = None;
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

        // Select a surviving group only after removing the other targets.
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

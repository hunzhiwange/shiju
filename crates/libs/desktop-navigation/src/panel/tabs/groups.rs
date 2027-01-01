use super::{State, is_closable_main_tab};
use desktop_ui_controls::tab_panes::{GridAction, TabPanes};
use iced::widget::Id;
use iced::widget::pane_grid::{Direction, Pane};
use std::collections::BTreeMap;

/// Layout keys stay stable when a launcher becomes a page or a tab changes panes.
/// Navigation and closing still use the original page IDs.
pub struct TabGroup {
    pub panes: TabPanes,
    tabs: BTreeMap<u64, String>,
    header: u64,
    next_key: u64,
}

impl TabGroup {
    pub fn restored(panes: TabPanes, header: usize, slots: &[Option<String>]) -> Option<Self> {
        let mut tabs = BTreeMap::new();
        for (_, pane) in panes.grid.iter() {
            for &key in &pane.tabs {
                tabs.insert(key, slots.get(usize::try_from(key).ok()?)?.clone()?);
            }
        }
        if tabs.len() < 2 {
            return None;
        }
        let header = if tabs.contains_key(&(header as u64)) { header as u64 } else { *tabs.keys().next()? };
        Some(Self { panes, tabs, header, next_key: slots.len() as u64 })
    }

    fn new(id: &str) -> Self {
        let mut panes = TabPanes::default();
        panes.add(panes.focused, 0);
        Self { panes, tabs: [(0, id.to_owned())].into(), header: 0, next_key: 1 }
    }

    pub fn header(&self) -> &str {
        &self.tabs[&self.header]
    }

    pub fn focused(&self) -> &str {
        self.selected(self.panes.focused).expect("group has a focused tab")
    }

    pub fn selected(&self, pane: Pane) -> Option<&str> {
        self.id(self.panes.grid.get(pane)?.active_id?)
    }

    pub fn id(&self, key: u64) -> Option<&str> {
        self.tabs.get(&key).map(String::as_str)
    }

    pub fn key(&self, id: &str) -> Option<u64> {
        self.tabs.iter().find_map(|(&key, tab)| (tab == id).then_some(key))
    }

    pub fn visible_tabs(&self) -> impl Iterator<Item = &str> {
        let grid = &self.panes.grid;
        grid.iter().filter_map(move |(&pane, state)| {
            if grid.maximized().is_some_and(|max| max != pane) {
                return None;
            }
            self.id(state.active_id?)
        })
    }

    pub(super) fn members(&self) -> impl Iterator<Item = &String> {
        self.tabs.values()
    }

    fn add(&mut self, source: u64, id: String, split: Option<Direction>) -> bool {
        let Some(pane) = self.panes.owner(source) else { return false };
        let destination = if let Some(direction) = split {
            let Some(new) = self.panes.split(pane, direction) else { return false };
            self.panes.grid.restore();
            new
        } else {
            pane
        };
        let key = self.next_key;
        self.next_key += 1;
        self.tabs.insert(key, id);
        self.panes.add(destination, key);
        self.panes.select(key);
        true
    }

    fn remove(&mut self, key: u64) -> Option<String> {
        self.tabs.remove(&key)?;
        let sibling = self.panes.remove(key)?;
        if self.header == key {
            self.header = sibling;
        }
        if self.panes.grid.len() == 1 {
            self.panes.grid.restore();
        }
        self.id(sibling).map(str::to_owned)
    }

    fn toggle_maximized(&mut self, pane: Pane) -> bool {
        if self.panes.grid.len() < 2 {
            return false;
        }
        let Some(key) = self.panes.grid.get(pane).and_then(|state| state.active_id) else {
            return false;
        };
        self.panes.select(key);
        if self.panes.grid.maximized() == Some(pane) {
            self.panes.grid.restore();
        } else {
            self.panes.grid.maximize(pane);
        }
        true
    }
}

impl State {
    pub fn tab_group(&self, id: &str) -> Option<&TabGroup> {
        self.tab_groups.iter().find(|group| group.key(id).is_some())
    }

    pub fn active_group(&self) -> Option<&TabGroup> {
        self.tab_group(self.active_tab_id.as_deref()?)
    }

    pub fn is_group_header(&self, id: &str) -> bool {
        self.tab_group(id).is_none_or(|group| group.header() == id)
    }

    pub fn group_selection<'a>(&'a self, id: &'a str) -> &'a str {
        self.tab_group(id).map_or(id, TabGroup::focused)
    }

    pub(super) fn focus_group_pane(&mut self, id: &str) {
        for group in &mut self.tab_groups {
            if let Some(key) = group.key(id) {
                group.panes.select(key);
                break;
            }
        }
    }

    pub fn add_subtab(&mut self, id: &str, new: String, split: Option<Direction>) -> bool {
        let valid = |id: &str| {
            is_closable_main_tab(id)
                && self.open_tabs.iter().any(|tab| tab.id == id && tab.screen.visible())
        };
        if id == new || !valid(id) || !valid(&new) || self.tab_group(&new).is_some() {
            return false;
        }
        for group in &mut self.tab_groups {
            if let Some(key) = group.key(id) {
                return group.add(key, new, split);
            }
        }
        let mut group = TabGroup::new(id);
        if !group.add(group.header, new, split) {
            return false;
        }
        self.tab_groups.push(group);
        true
    }

    /// Only accept gestures from the currently displayed grid. Different groups
    /// can use the same local pane and tab numbers.
    pub fn update_group(&mut self, instance: &Id, action: GridAction) -> Option<String> {
        let active = self.active_tab_id.as_deref()?;
        let group = self
            .tab_groups
            .iter_mut()
            .find(|group| &group.panes.instance == instance && group.key(active).is_some())?;
        let moved = match action {
            GridAction::ResizePane(event) => {
                if group.panes.grid.maximized().is_none() {
                    group.panes.resize(event);
                }
                return None;
            }
            GridAction::SwapTabs(tab, other) => group.panes.swap_tabs(tab, other),
            GridAction::DockTab(pane, tab, target) => group.panes.dock_tab(pane, tab, target),
            GridAction::TogglePaneMaximized(pane) => group.toggle_maximized(pane),
            GridAction::Split(..) => return None, // A split needs a new page from the caller.
        };
        moved.then(|| group.focused().to_owned())
    }

    pub fn replace_pane(&mut self, id: &str, target: &str) {
        if self.tab_group(target).is_some() {
            return;
        }
        for group in &mut self.tab_groups {
            if let Some(key) = group.key(id) {
                group.tabs.insert(key, target.to_owned());
                group.panes.select(key);
                return;
            }
        }
    }

    pub fn detach_pane(&mut self, id: &str) -> Option<String> {
        let (index, key) = self
            .tab_groups
            .iter()
            .enumerate()
            .find_map(|(index, group)| Some((index, group.key(id)?)))?;
        let group = &mut self.tab_groups[index];
        let header = group.header == key;
        let sibling = group.remove(key)?;
        if header {
            let position = |id: &str| self.open_tabs.iter().position(|tab| tab.id == id);
            if let (Some(from), Some(to)) = (position(id), position(&sibling)) {
                self.open_tabs.swap(from, to);
            }
        }
        if group.tabs.len() == 1 {
            self.tab_groups.remove(index);
        }
        Some(sibling)
    }

    pub fn reconcile_groups(&mut self) {
        self.tab_groups.retain_mut(|group| {
            let missing: Vec<_> = group
                .tabs
                .iter()
                .filter(|(_, id)| !self.open_tabs.iter().any(|tab| &tab.id == *id))
                .map(|(&key, _)| key)
                .collect();
            for key in missing {
                let _ = group.remove(key);
            }
            if let Some(id) = self.active_tab_id.as_deref()
                && let Some(key) = group.key(id)
            {
                group.panes.select(key);
            }
            group.tabs.len() > 1
        });
    }
}

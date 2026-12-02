//! Display order shared by the project lists.

use std::collections::{BTreeSet, HashMap, HashSet};

use serde::{Deserialize, Serialize};

pub mod view;

#[derive(Clone, Debug, Default, Deserialize, Serialize)]
#[serde(default)]
pub struct ProjectOrder {
    pinned: BTreeSet<String>,
    paths: Vec<String>,
}

impl ProjectOrder {
    pub fn is_pinned(&self, path: &str) -> bool {
        self.pinned.contains(path)
    }

    pub fn sort<T>(&self, projects: &mut [T], path: impl Fn(&T) -> &str) {
        let positions: HashMap<_, _> =
            self.paths.iter().enumerate().map(|(index, path)| (path.as_str(), index)).collect();
        projects.sort_by_cached_key(|project| {
            let path = path(project);
            (!self.is_pinned(path), positions.get(path).copied().unwrap_or(usize::MAX))
        });
    }

    pub fn sort_by_name(&mut self, projects: &[(&str, &str)]) {
        if projects.is_empty() {
            return;
        }

        let mut selected = HashSet::new();
        let mut projects: Vec<_> = projects
            .iter()
            .copied()
            .filter(|(path, _)| selected.insert(*path))
            .collect();
        let mut paths = self.ranked_paths(projects.iter().map(|(path, _)| *path));

        projects.sort_by_cached_key(|&(path, name)| {
            (!self.is_pinned(path), name.to_lowercase(), path)
        });
        // Replace only the selected ranks within each pin group.
        for (slot, (path, _)) in paths
            .iter_mut()
            .filter(|path| selected.contains(**path))
            .zip(projects)
        {
            *slot = path;
        }

        self.paths = paths.into_iter().map(str::to_owned).collect();
    }

    pub fn toggle_pin(&mut self, path: &str) {
        if !self.pinned.remove(path) {
            self.pinned.insert(path.to_owned());
        }
        self.paths.retain(|entry| entry != path);
        self.paths.insert(0, path.to_owned());
    }

    pub fn neighbors<'a>(
        &self,
        visible: &[&'a str],
        path: &str,
    ) -> (Option<&'a str>, Option<&'a str>) {
        let Some(index) = visible.iter().position(|entry| *entry == path) else {
            return (None, None);
        };
        let pinned = self.is_pinned(path);
        let same_group = |path: &&str| self.is_pinned(path) == pinned;
        (
            index.checked_sub(1).and_then(|index| visible.get(index)).copied().filter(same_group),
            visible.get(index + 1).copied().filter(same_group),
        )
    }

    pub fn move_to(
        &mut self,
        projects: &[&str],
        visible: &[&str],
        source: &str,
        target: &str,
    ) -> bool {
        if source == target || self.is_pinned(source) != self.is_pinned(target) {
            return false;
        }

        let mut paths = self.ranked_paths(projects.iter().copied());
        let visible: HashSet<_> = visible.iter().copied().collect();
        let slots: Vec<_> = paths
            .iter()
            .enumerate()
            .filter(|(_, path)| visible.contains(*path))
            .map(|(index, _)| index)
            .collect();
        let mut entries: Vec<_> = slots.iter().map(|&index| paths[index]).collect();
        let Some(from) = entries.iter().position(|path| *path == source) else { return false };
        let Some(to) = entries.iter().position(|path| *path == target) else { return false };
        entries.remove(from);
        entries.insert(to, source);
        for (index, path) in slots.into_iter().zip(entries) {
            paths[index] = path;
        }
        self.paths = paths.into_iter().map(str::to_owned).collect();
        true
    }

    fn ranked_paths<'a>(&'a self, projects: impl Iterator<Item = &'a str>) -> Vec<&'a str> {
        let mut known = HashSet::new();
        let mut paths: Vec<_> = self
            .paths
            .iter()
            .map(String::as_str)
            .chain(projects)
            .filter(|path| known.insert(*path))
            .collect();
        self.sort(&mut paths, |path| path);
        paths
    }
}

#[cfg(test)]
#[path = "project_order_tests.rs"]
mod tests;

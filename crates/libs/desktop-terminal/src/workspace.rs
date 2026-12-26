use crate::{TerminalState, panes::{TerminalPane, TerminalPanes}};
use iced::widget::pane_grid::{Axis, Configuration, Node, State};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashSet};
use std::ffi::OsString;
use std::io::{self, Write};
use std::path::{Path, PathBuf};

#[derive(PartialEq, Serialize, Deserialize)]
pub(crate) struct Workspace {
    visible: bool,
    #[serde(default)]
    fullscreen: bool,
    height: f32,
    #[serde(flatten)]
    active: SavedLayout<u64>,
    tabs: Vec<Tab>,
    #[serde(default = "first_group")]
    active_group: u64,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    parked_groups: BTreeMap<u64, SavedLayout<u64>>,
    #[serde(default)]
    group_order: Vec<u64>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    group_names: BTreeMap<u64, String>,
}

fn first_group() -> u64 {
    1
}

#[derive(Clone, PartialEq, Serialize, Deserialize)]
pub struct SavedLayout<T> {
    active_tab: Option<T>,
    maximized_tab: Option<T>,
    layout: Layout<T>,
}

#[derive(PartialEq, Serialize, Deserialize)]
struct Tab {
    id: u64,
    title: String,
    default_title: bool,
    shell: String,
    directory: Option<OsString>,
}

#[derive(Clone, PartialEq, Serialize, Deserialize)]
enum Layout<T> {
    Pane { tabs: Vec<T>, active_tab: Option<T> },
    Split {
        vertical: bool,
        #[serde(deserialize_with = "deserialize_split_ratio")]
        ratio: f32,
        first: Box<Self>,
        second: Box<Self>,
    },
}

fn deserialize_split_ratio<'de, D: serde::Deserializer<'de>>(
    deserializer: D,
) -> Result<f32, D::Error> {
    serde_json::Number::deserialize(deserializer)?
        .as_f64()
        .map(|ratio| ratio as f32)
        .filter(|ratio| ratio.is_finite())
        .ok_or_else(|| serde::de::Error::custom("invalid terminal split ratio"))
}

impl<T> Layout<T> {
    fn capture(grid: &State<TerminalPane>, node: &Node, key: &impl Fn(u64) -> T) -> Self {
        match node {
            Node::Pane(id) => {
                let pane = grid.get(*id).expect("pane in terminal layout");
                Self::Pane {
                    tabs: pane.tabs.iter().copied().map(key).collect(),
                    active_tab: pane.active_id.map(key),
                }
            }
            Node::Split { axis, ratio, a, b, .. } => Self::Split {
                vertical: *axis == Axis::Vertical,
                ratio: *ratio,
                first: Box::new(Self::capture(grid, a, key)),
                second: Box::new(Self::capture(grid, b, key)),
            },
        }
    }

    fn configuration(
        &self,
        resolve: &impl Fn(&T) -> Option<u64>,
        remaining: &mut HashSet<u64>,
    ) -> Option<Configuration<TerminalPane>> {
        match self {
            Self::Pane { tabs, active_tab } => {
                let tabs: Vec<_> = tabs.iter().filter_map(resolve).filter(|id| remaining.remove(id)).collect();
                let first = tabs.first().copied()?;
                let active_id = active_tab.as_ref().and_then(resolve)
                    .filter(|id| tabs.contains(id)).or(Some(first));
                Some(Configuration::Pane(TerminalPane { tabs, active_id }))
            }
            Self::Split { vertical, ratio, first, second } => {
                let first = first.configuration(resolve, remaining);
                let second = second.configuration(resolve, remaining);
                match (first, second) {
                    (Some(a), Some(b)) => Some(Configuration::Split {
                        axis: if *vertical { Axis::Vertical } else { Axis::Horizontal },
                        ratio: ratio.clamp(0.0, 1.0),
                        a: Box::new(a),
                        b: Box::new(b),
                    }),
                    (a, b) => a.or(b),
                }
            }
        }
    }
}

impl<T: Clone + Eq + std::hash::Hash> Layout<T> {
    fn collect_tabs(&self, ids: &mut HashSet<T>) {
        match self {
            Self::Pane { tabs, .. } => ids.extend(tabs.iter().cloned()),
            Self::Split { first, second, .. } => {
                first.collect_tabs(ids);
                second.collect_tabs(ids);
            }
        }
    }
}

impl<T> SavedLayout<T> {
    pub fn collect_tabs(&self, ids: &mut HashSet<T>)
    where
        T: Clone + Eq + std::hash::Hash,
    {
        self.layout.collect_tabs(ids);
    }

    pub fn capture(panes: &TerminalPanes, key: impl Fn(u64) -> T) -> Self {
        let grid = &panes.grid;
        Self {
            active_tab: grid.get(panes.focused).and_then(|pane| pane.active_id).map(&key),
            maximized_tab: grid.maximized().and_then(|pane| grid.get(pane)?.active_id).map(&key),
            layout: Layout::capture(grid, grid.layout(), &key),
        }
    }

    pub fn restore(
        &self,
        resolve: impl Fn(&T) -> Option<u64>,
        remaining: &mut HashSet<u64>,
    ) -> TerminalPanes {
        let Some(config) = self.layout.configuration(&resolve, remaining) else {
            return TerminalPanes::default();
        };
        let mut grid = State::with_configuration(config);
        let owner = |id| grid.iter().find(|(_, pane)| pane.tabs.contains(&id)).map(|(key, _)| *key);
        let maximized = self.maximized_tab.as_ref().and_then(&resolve).and_then(owner);
        let focused = maximized
            .or_else(|| self.active_tab.as_ref().and_then(&resolve).and_then(owner))
            .or_else(|| grid.iter().next().map(|(id, _)| *id))
            .expect("terminal layout has at least one pane");
        if let Some(id) = maximized {
            grid.maximize(id);
        }
        TerminalPanes { grid, focused, ..TerminalPanes::default() }
    }
}

impl<S: Copy + Into<&'static str>> TerminalState<S> {
    pub fn needs_workspace_checkpoint(&self) -> bool {
        if self.deferred_workspace.is_some() {
            return false;
        }
        !self.tabs.is_empty() || !self.parked_groups.is_empty() || !self.group_names.is_empty()
            || self.saved_workspace.as_ref().is_some_and(|workspace| {
                !workspace.tabs.is_empty() || !workspace.parked_groups.is_empty()
            })
    }

    pub fn save_workspace(&mut self, path: &Path) -> io::Result<()> {
        // A hidden project has no live PTYs yet. Keep its complete snapshot intact.
        if self.deferred_workspace.is_some() {
            return Ok(());
        }
        if !self.is_visible && !self.needs_workspace_checkpoint() && self.saved_workspace.is_none() {
            return Ok(());
        }
        let active_group = self.dock_group.unwrap_or(self.active_group);
        let workspace = Workspace {
            visible: self.is_visible,
            fullscreen: self.is_fullscreen,
            height: self.height,
            active: SavedLayout::capture(self.group_panes(active_group).unwrap_or(&self.panes), |id| id),
            tabs: self
                .tabs
                .iter()
                .map(|tab| Tab {
                    id: tab.id,
                    title: tab.title.clone(),
                    default_title: tab.default_title,
                    shell: tab.shell_program.to_owned(),
                    directory: tab.term.working_directory().map(PathBuf::into_os_string),
                })
                .collect(),
            active_group,
            group_order: self.group_order.clone(),
            group_names: self.group_names.clone(),
            parked_groups: self.groups().map(|(id, _)| id)
                .filter(|&id| id != active_group)
                .filter_map(|id| Some((id, SavedLayout::capture(self.group_panes(id)?, |id| id))))
                .collect(),
        };
        if self.saved_workspace.as_ref() != Some(&workspace) {
            write_json(path, &workspace)?;
            self.saved_workspace = Some(workspace);
        }
        Ok(())
    }

    pub fn restore_workspace(&mut self, path: &Path, project: &Path) -> io::Result<bool> {
        let Some(workspace): Option<Workspace> = read_json(path)? else {
            return Ok(false);
        };
        if workspace.height.is_finite() && workspace.height > 0.0 {
            self.height = workspace.height;
        }
        self.deferred_workspace = None;
        self.set_visible(workspace.visible);
        self.set_fullscreen(workspace.visible && workspace.fullscreen);
        if self.is_displayed() || workspace.tabs.is_empty() {
            self.restore_tabs(workspace, project);
        } else {
            self.deferred_workspace = Some((project.to_owned(), workspace));
        }
        Ok(true)
    }

    pub fn resume_workspace(&mut self) -> bool {
        let Some((project, workspace)) = self.deferred_workspace.take() else {
            return false;
        };
        self.restore_tabs(workspace, &project);
        true
    }

    fn restore_tabs(&mut self, workspace: Workspace, project: &Path) {
        let mut placed = HashSet::new();
        workspace.active.collect_tabs(&mut placed);
        for (id, group) in &workspace.parked_groups {
            if *id != workspace.active_group {
                group.collect_tabs(&mut placed);
            }
        }

        for saved in &workspace.tabs {
            if saved.id == u64::MAX || !placed.remove(&saved.id) {
                continue;
            }
            let cwd = saved
                .directory
                .as_deref()
                .map(PathBuf::from)
                .filter(|dir| dir.is_absolute() && dir.is_dir())
                .unwrap_or_else(|| project.to_owned());
            let tab = self.spawn_interactive_tab(saved.id, &saved.shell, Some(cwd.clone()));
            let tab = tab.or_else(|| {
                let default_shell = self.shell.into();
                if saved.shell == default_shell {
                    return None;
                }
                self.spawn_interactive_tab(saved.id, default_shell, Some(cwd))
            });
            if let Some(mut tab) = tab {
                tab.title.clone_from(&saved.title);
                tab.default_title = saved.default_title;
                self.next_id = self.next_id.max(tab.id + 1);
                self.tabs.push(tab);
            }
        }

        let mut remaining = self.tabs.iter().map(|tab| tab.id).collect();
        self.panes = workspace.active.restore(|&id| Some(id), &mut remaining);
        self.active_id = self.panes.grid.get(self.panes.focused).and_then(|pane| pane.active_id);
        self.active_group = workspace.active_group;
        self.parked_groups = workspace.parked_groups.iter()
            .filter(|(id, _)| **id != self.active_group)
            .map(|(&id, group)| {
                (id, group.restore(|&id| Some(id), &mut remaining))
            })
            .collect();
        self.group_order = crate::group_order::restore(
            &workspace.group_order,
            self.parked_groups.keys().copied().chain([self.active_group]),
        );
        self.group_names = workspace.group_names.iter()
            .filter(|(id, name)| self.has_group(**id) && !name.trim().is_empty())
            .map(|(&id, name)| (id, name.clone()))
            .collect();
        self.saved_workspace = Some(workspace);
    }
}

pub fn workspace_has_tabs(path: &Path) -> io::Result<bool> {
    Ok(read_json::<Workspace>(path)?.is_some_and(|workspace| !workspace.tabs.is_empty()))
}

pub fn read_json<T: serde::de::DeserializeOwned>(path: &Path) -> io::Result<Option<T>> {
    match std::fs::File::open(path) {
        Ok(file) => serde_json::from_reader(io::BufReader::new(file)).map(Some).map_err(Into::into),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error),
    }
}

pub fn write_json(path: &Path, value: &impl Serialize) -> io::Result<()> {
    let parent = path.parent().ok_or_else(|| io::Error::from(io::ErrorKind::InvalidInput))?;
    std::fs::create_dir_all(parent)?;
    let mut file = tempfile::NamedTempFile::new_in(parent)?;
    {
        let mut writer = io::BufWriter::new(file.as_file_mut());
        serde_json::to_writer(&mut writer, value)?;
        writer.flush()?;
    }
    file.persist(path).map_err(|error| error.error)?;
    Ok(())
}

#[cfg(all(test, any(target_os = "linux", target_os = "macos")))]
#[path = "workspace_tests.rs"]
mod tests;

use std::borrow::Cow;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::path::PathBuf;

use desktop_terminal::workspace::{SavedLayout, read_json, write_json};
use gateway_endpoint::GatewayEndpoint;
use iced::widget::pane_grid::{Node, ResizeEvent};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use vw_api_types::cli_workbench::{
    AcpModelSource, AcpNativeSelection, CliWorkbenchCapabilities, CliWorkbenchDeliveryCapability,
    CliWorkbenchProcessState, CliWorkbenchRecoverySession, CliWorkbenchRecoveryStatus as Status,
    CliWorkbenchSession, CliWorkbenchTarget,
};

use super::{Project, SidebarLayout, Surface, Tab, Workbench};

#[derive(Default)]
pub(super) struct Store {
    path: Option<PathBuf>,
    saved: Workspace,
    dirty: bool,
}

#[derive(Clone, Default, PartialEq, Serialize, Deserialize)]
struct Workspace {
    selected: Option<String>,
    projects: BTreeMap<String, ProjectLayout>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    dismissed_agents: BTreeMap<String, BTreeSet<String>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    sidebar: Option<SidebarPreferences>,
}

#[derive(Clone, Copy, PartialEq, Serialize, Deserialize)]
struct SidebarPreferences {
    width: f32,
    sections: f32,
}

#[derive(Clone, PartialEq, Serialize, Deserialize)]
struct ProjectLayout {
    active: u64,
    groups: BTreeMap<u64, SavedLayout<String>>,
    #[serde(default)]
    group_order: Vec<u64>,
    names: BTreeMap<u64, String>,
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    hidden: BTreeSet<String>,
    tab_names: BTreeMap<String, String>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    tabs: BTreeMap<String, SavedTab>,
    #[serde(default, rename = "selected_ssh_layouts", skip_serializing_if = "BTreeSet::is_empty")]
    selected_gateway_layouts: BTreeSet<u64>,
}

#[derive(Clone, PartialEq, Serialize, Deserialize)]
struct SavedTab {
    target: CliWorkbenchTarget,
    directory: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    acp_model_source: Option<AcpModelSource>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    acp_model: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    acp_native_selection: Option<AcpNativeSelection>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    reasoning_effort: Option<vw_api_types::ReasoningEffortDto>,
}

pub(in crate::app) fn storage_dir(endpoint: &GatewayEndpoint) -> Option<PathBuf> {
    let dirs = crate::app::project_dirs()?;
    let tenant = endpoint.tenant_scope();
    let scope = serde_json::json!([
        endpoint.normalized_host(),
        endpoint.port,
        tenant.platform_id(),
        tenant.company_id(),
        endpoint.user_id(),
    ]);
    let scope = hex::encode(Sha256::digest(scope.to_string().as_bytes()));
    Some(dirs.data_local_dir().join("workbench-layouts").join(scope))
}

impl Store {
    pub(super) fn open(endpoint: &GatewayEndpoint, surface: Surface) -> Self {
        if cfg!(test) {
            return Self::default();
        }
        let Some(storage) = storage_dir(endpoint) else { return Self::default() };
        let file = match surface {
            Surface::Workbench => "workbench.json",
            Surface::Terminal => "terminal-ssh.json",
        };
        Self::load(storage.join(file), surface)
    }

    pub(super) fn load(path: PathBuf, surface: Surface) -> Self {
        let mut saved = match read_json(&path) {
            Ok(saved) => saved.unwrap_or_default(),
            Err(error) => {
                tracing::warn!(kind = ?error.kind(), "failed to read workbench layout");
                Workspace::default()
            }
        };
        let mut dirty = false;
        if surface == Surface::Workbench {
            // Older layouts kept closed tabs for reopening. Only exclude their IDs from discovery.
            for (id, layout) in &mut saved.projects {
                if !layout.hidden.is_empty() {
                    layout.tab_names.retain(|key, _| !layout.hidden.contains(key));
                    layout.tabs.retain(|key, _| !layout.hidden.contains(key));
                    saved
                        .dismissed_agents
                        .entry(id.clone())
                        .or_default()
                        .append(&mut layout.hidden);
                    dirty = true;
                }
            }
        }
        Self { path: Some(path), saved, dirty }
    }

    pub(super) fn selected(&self) -> Option<&str> {
        self.saved.selected.as_deref()
    }

    pub(super) fn is_hidden(&self, project: &str, session: &str) -> bool {
        self.saved.projects.get(project).is_some_and(|layout| layout.hidden.contains(session))
    }

    pub(super) fn is_dismissed(&self, project: &str, session: &str) -> bool {
        self.saved.dismissed_agents.get(project).is_some_and(|agents| agents.contains(session))
    }

    pub(super) fn dismiss_session(&mut self, project: String, session: String) {
        self.dirty |= self.saved.dismissed_agents.entry(project).or_default().insert(session);
    }

    pub(super) fn tracks_session(
        &self,
        project_id: &str,
        project: &Project,
        session: &str,
    ) -> bool {
        project.tabs.contains_key(session)
            || self
                .saved
                .projects
                .get(project_id)
                .is_some_and(|layout| layout.tabs.contains_key(session))
    }

    pub(super) fn restore_sidebar(&self, sidebar: &mut SidebarLayout) {
        if let Some(saved) = self.saved.sidebar {
            if let Node::Split { id, .. } = sidebar.workspace.layout() {
                sidebar.resize_width(ResizeEvent { split: *id, ratio: saved.width });
            }
            if let Node::Split { id, .. } = sidebar.sections.layout() {
                sidebar.resize_sections(ResizeEvent { split: *id, ratio: saved.sections });
            }
        }
    }

    pub(super) fn merge_sessions(
        &self,
        id: &str,
        project: &mut Project,
        mut sessions: Vec<CliWorkbenchSession>,
    ) -> bool {
        sessions.retain(|session| !self.is_dismissed(id, &session.id));
        let changed = project.merge_sessions(sessions) || !project.layout_loaded;
        self.restore_project(id, project);
        changed
    }

    pub(super) fn restore_project(&self, id: &str, project: &mut Project) {
        if !project.layout_loaded {
            if let Some(layout) = self.saved.projects.get(id) {
                layout.restore(id, project, |session| self.is_dismissed(id, session));
            }
            project.layout_loaded = true;
        }
    }
}

impl Workbench {
    pub(super) fn finish_tab_close(
        &mut self,
        project_id: &str,
    ) -> Vec<(String, CliWorkbenchTarget)> {
        // The embedded terminal can still detach a running session from its group.
        let Some(project) = self.projects.get_mut(project_id) else { return Vec::new() };
        let mut stop_targets = Vec::new();
        if self.surface == Surface::Terminal {
            project.discard_missing_detached_tabs();
        } else {
            let disconnected = project.disconnected;
            project.tabs.retain(|id, tab| {
                if tab.hidden {
                    self.workspace.dismiss_session(project_id.to_owned(), id.clone());
                    if !disconnected && !tab.missing && tab.can_stop() {
                        stop_targets.push((id.clone(), tab.session.target.clone()));
                    }
                }
                !tab.hidden
            });
        }
        self.checkpoint_layout();
        stop_targets
    }

    pub(in crate::app) fn checkpoint_layout(&mut self) {
        let Some(path) = &self.workspace.path else { return };
        let mut next = Cow::Borrowed(&self.workspace.saved);
        if self.surface != Surface::Terminal
            && let Node::Split { ratio: width, .. } = self.sidebar_layout.workspace.layout()
            && let Node::Split { ratio: sections, .. } = self.sidebar_layout.sections.layout()
        {
            let sidebar = Some(SidebarPreferences { width: *width, sections: *sections });
            if next.sidebar != sidebar {
                next.to_mut().sidebar = sidebar;
            }
        }
        if let Some(selected) = &self.selected
            && next.selected.as_ref() != Some(selected)
        {
            next.to_mut().selected = Some(selected.clone());
        }
        for (id, project) in &self.projects {
            if project.layout_loaded {
                let layout = ProjectLayout::capture(project);
                if next.projects.get(id) != Some(&layout) {
                    next.to_mut().projects.insert(id.clone(), layout);
                }
            }
        }
        if self.workspace.dirty || matches!(next, Cow::Owned(_)) {
            match write_json(path, next.as_ref()) {
                Ok(()) => {
                    if let Cow::Owned(saved) = next {
                        self.workspace.saved = saved;
                    }
                    self.workspace.dirty = false;
                }
                Err(error) => {
                    tracing::warn!(kind = ?error.kind(), "failed to save workbench layout")
                }
            }
        }
    }
}

impl ProjectLayout {
    fn capture(project: &Project) -> Self {
        let keys: HashMap<_, _> = project.tabs.iter().map(|(id, tab)| (tab.view_id, id)).collect();
        let capture = |panes| SavedLayout::capture(panes, |id| keys[&id].to_string());
        let mut groups: BTreeMap<_, _> =
            project.parked_layouts.iter().map(|(&id, panes)| (id, capture(panes))).collect();
        groups.insert(project.active_layout, capture(&project.panes));
        Self {
            active: project.active_layout,
            groups,
            group_order: project.layout_order.clone(),
            names: project.layout_names.clone(),
            hidden: project
                .tabs
                .iter()
                .filter(|(_, tab)| tab.hidden)
                .map(|(id, _)| id.clone())
                .collect(),
            tab_names: project
                .tabs
                .iter()
                .filter(|(_, tab)| !super::update::employee_target(&tab.session.target))
                .filter_map(|(id, tab)| Some((id.clone(), tab.name.clone()?)))
                .collect(),
            tabs: project
                .tabs
                .iter()
                .filter(|(_, tab)| !tab.hidden && tab.session.capabilities.available)
                .map(|(id, tab)| {
                    (
                        id.clone(),
                        SavedTab {
                            target: tab.session.target.clone(),
                            directory: tab.session.directory.clone(),
                            acp_model_source: tab.session.acp_model_source,
                            acp_model: tab.session.acp_model.clone(),
                            acp_native_selection: tab.session.acp_native_selection.clone(),
                            reasoning_effort: tab.session.reasoning_effort,
                        },
                    )
                })
                .collect(),
            selected_gateway_layouts: project.selected_gateway_layouts.iter().copied().collect(),
        }
    }

    fn restore(
        &self,
        project_id: &str,
        project: &mut Project,
        is_dismissed: impl Fn(&str) -> bool,
    ) {
        if !self.groups.contains_key(&self.active) || self.groups.keys().any(|&id| id == u64::MAX) {
            return;
        }
        let mut placed = HashSet::new();
        for layout in self.groups.values() {
            layout.collect_tabs(&mut placed);
        }
        for id in placed {
            if is_dismissed(&id) || self.hidden.contains(&id) || project.tabs.contains_key(&id) {
                continue;
            }
            let saved = self.tabs.get(&id);
            let target = saved.map_or(CliWorkbenchTarget::Shell, |tab| tab.target.clone());
            if super::update::employee_target(&target) {
                continue;
            }
            let mut tab = Tab::new(CliWorkbenchSession {
                id: id.clone(),
                project_id: project_id.into(),
                directory: saved
                    .map_or_else(|| project.directory.clone(), |tab| tab.directory.clone()),
                capabilities: CliWorkbenchCapabilities {
                    available: saved.is_some(),
                    terminal: !matches!(&target, CliWorkbenchTarget::Acp { .. }),
                    delivery: CliWorkbenchDeliveryCapability::Unavailable,
                },
                target,
                acp_model_source: saved.and_then(|tab| tab.acp_model_source),
                acp_model: saved.and_then(|tab| tab.acp_model.clone()),
                acp_native_selection: saved.and_then(|tab| tab.acp_native_selection.clone()),
                reasoning_effort: saved.and_then(|tab| tab.reasoning_effort),
                state: CliWorkbenchProcessState::Disconnected,
                agent_activity: None,
                ssh_surface: None,
                recent_request_ids: Vec::new(),
            });
            tab.missing = true;
            project.tabs.insert(id, tab);
        }
        for (id, tab) in &mut project.tabs {
            tab.hidden = self.hidden.contains(id);
            tab.name = self.tab_names.get(id).cloned();
        }
        let mut remaining: HashSet<_> =
            project.tabs.values().filter(|tab| !tab.hidden).map(|tab| tab.view_id).collect();
        let resolve = |id: &String| project.tabs.get(id).map(|tab| tab.view_id);
        project.panes = self.groups[&self.active].restore(resolve, &mut remaining);
        project.parked_layouts = self
            .groups
            .iter()
            .filter(|(id, _)| **id != self.active)
            .map(|(&id, group)| (id, group.restore(resolve, &mut remaining)))
            .collect();
        project.active_layout = self.active;
        project.layout_order =
            desktop_terminal::group_order::restore(&self.group_order, self.groups.keys().copied());
        project.selected_gateway_layouts = self
            .selected_gateway_layouts
            .iter()
            .copied()
            .filter(|id| self.groups.contains_key(id))
            .collect();
        project.next_layout = self.groups.keys().next_back().expect("active group exists") + 1;
        project.layout_names = self
            .names
            .iter()
            .filter(|(id, _)| self.groups.contains_key(*id))
            .map(|(&id, name)| (id, name.clone()))
            .collect();
        let unplaced: Vec<_> = project
            .tabs
            .values()
            .map(|tab| tab.view_id)
            .filter(|id| remaining.contains(id))
            .collect();
        for tab in unplaced {
            project.add_discovered_tab(tab);
        }
    }
}

impl Project {
    pub(super) fn merge_recovery(
        &mut self,
        record: &CliWorkbenchRecoverySession,
        live: Option<&CliWorkbenchSession>,
        hidden: bool,
    ) {
        let terminal = !matches!(&record.target, CliWorkbenchTarget::Acp { .. });
        let mut discovered = None;
        let tab = self.tabs.entry(record.id.clone()).or_insert_with(|| {
            let mut tab = Tab::new(CliWorkbenchSession {
                id: record.id.clone(),
                project_id: record.project_id.clone(),
                directory: record.directory.clone(),
                target: record.target.clone(),
                acp_model_source: record.acp_model_source,
                acp_model: record.acp_model.clone(),
                acp_native_selection: record.acp_native_selection.clone(),
                reasoning_effort: record.reasoning_effort,
                capabilities: CliWorkbenchCapabilities {
                    available: true,
                    terminal,
                    delivery: CliWorkbenchDeliveryCapability::Unavailable,
                },
                state: CliWorkbenchProcessState::Disconnected,
                agent_activity: None,
                ssh_surface: None,
                recent_request_ids: Vec::new(),
            });
            tab.missing = true;
            tab.hidden = hidden;
            if !hidden {
                discovered = Some(tab.view_id);
            }
            tab
        });
        if tab.stopping
            || (record.status != Status::Stopped
                && tab.recovery.as_ref().is_some_and(|record| record.status == Status::Stopped))
        {
            return;
        }
        if tab.missing {
            tab.session.target.clone_from(&record.target);
            tab.session.acp_model_source = record.acp_model_source;
            tab.session.acp_model.clone_from(&record.acp_model);
            tab.session.acp_native_selection.clone_from(&record.acp_native_selection);
            tab.native_picker = super::native::picker(record.acp_native_selection.clone());
            tab.session.reasoning_effort = record.reasoning_effort;
            tab.session.directory.clone_from(&record.directory);
            tab.session.capabilities.available = true;
            tab.session.capabilities.terminal = terminal;
        }
        if let Some(live) = live
            && (tab.missing
                || matches!(
                    tab.session.state,
                    CliWorkbenchProcessState::Exited | CliWorkbenchProcessState::Disconnected
                ))
        {
            tab.native_picker = super::native::picker(live.acp_native_selection.clone());
            tab.session = live.clone();
            tab.missing = false;
            if terminal {
                tab.terminal = if tab.terminal.view.is_some() {
                    super::terminal::Attachment::default()
                } else {
                    super::terminal::Attachment::recovered()
                };
            }
            tab.discover_turns();
        }
        if record.status == Status::Stopped {
            tab.session.state = CliWorkbenchProcessState::Exited;
        }
        tab.session.acp_model_source = tab.session.acp_model_source.or(record.acp_model_source);
        tab.recovery = Some(record.clone());
        if let Some(view_id) = discovered {
            self.add_discovered_tab(view_id);
        }
    }
}

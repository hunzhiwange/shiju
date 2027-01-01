use super::{App, State, project_path};
use crate::app::resource_tabs::chat;
use desktop_navigation::panel::tabs::{State as Navigation, TabGroup, parse_work_resource_tab_id};
use desktop_terminal::workspace::SavedLayout;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};

/// All references are positions in the accompanying sanitized tab list. Runtime
/// resource and widget IDs are different after each restart.
#[derive(Clone, Serialize, Deserialize, PartialEq)]
pub(crate) struct Layout {
    pub selected: Option<usize>,
    groups: Vec<Group>,
    sessions: Vec<(usize, String)>,
}

#[derive(Clone, Serialize, Deserialize, PartialEq)]
struct Group {
    header: usize,
    panes: SavedLayout<usize>,
}

impl Layout {
    pub(crate) fn capture(
        app: &App,
        nav: &Navigation,
        main: &State,
        active_session: Option<&str>,
        parked: &HashMap<String, String>,
        slots: &[&str],
    ) -> Self {
        let indices: HashMap<_, _> = slots.iter().enumerate().map(|(i, &id)| (id, i)).collect();
        let selected = nav.active_tab_id.as_deref().and_then(|id| indices.get(id).copied());
        let groups = nav
            .tab_groups
            .iter()
            .map(|group| {
                // The original header might be an unsaved local file. Keep every
                // recoverable sibling, promoting the first surviving tab on restore.
                let header = indices.get(group.header()).copied().unwrap_or(slots.len());
                let panes = SavedLayout::capture(&group.panes, |key| {
                    group.id(key).and_then(|id| indices.get(id)).copied().unwrap_or(slots.len())
                });
                Group { header, panes }
            })
            .collect();
        let sessions = nav
            .open_tabs
            .iter()
            .filter_map(|tab| {
                let slot = *indices.get(tab.id.as_str())?;
                let session = if let Some(path) = project_path(tab) {
                    let current = main.active_chat.is_none()
                        && (nav.active_tab_id.as_ref() == Some(&tab.id)
                            || nav.project_path.as_deref() == Some(path));
                    current
                        .then_some(active_session)
                        .flatten()
                        .or_else(|| parked.get(path).map(String::as_str))
                } else {
                    let id = parse_work_resource_tab_id(&tab.id)?;
                    chat::session_for(app, id, main.active_chat, active_session)
                }?;
                valid_session(session).then(|| (slot, session.to_owned()))
            })
            .collect();
        Self { selected, groups, sessions }
    }

    pub(super) fn restore(self, app: &mut App, slots: &[Option<String>]) {
        let mut unique = HashSet::new();
        let mut remaining: HashSet<_> = slots
            .iter()
            .enumerate()
            .filter_map(|(slot, id)| unique.insert(id.as_deref()?).then_some(slot as u64))
            .collect();
        for group in self.groups {
            let panes = group
                .panes
                .restore(|&slot| slots.get(slot)?.as_ref().map(|_| slot as u64), &mut remaining);
            if let Some(group) = TabGroup::restored(panes, group.header, slots) {
                app.navigation_tabs.tab_groups.push(group);
            }
        }
        for (slot, session) in self.sessions {
            let Some(Some(id)) = slots.get(slot) else { continue };
            if !valid_session(&session) {
                continue;
            }
            if let Some(resource) = parse_work_resource_tab_id(id) {
                chat::bind_restored(app, resource, session);
            } else if let Some(path) = app
                .navigation_tabs
                .open_tabs
                .iter()
                .find(|tab| &tab.id == id)
                .and_then(project_path)
            {
                app.session_state.parked_project_tab_sessions.insert(path.to_owned(), session);
            }
        }
        app.main_tabs.has_layout = true;
        app.main_tabs.pending_selection = self.selected.and_then(|slot| slots.get(slot)?.clone());
    }
}

fn valid_session(id: &str) -> bool {
    !id.trim().is_empty()
        && id != crate::app::session::EMPTY_SESSION_ID
        && !id.contains(char::is_control)
}

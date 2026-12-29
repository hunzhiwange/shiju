use tui_widgets::scroll_state::ScrollState;
use tui_widgets::selection_popup_common::{GenericDisplayRow, render_rows};
use tui_contracts::action::{V3Action, V3FileSearchMatch};
use tui_contracts::event::CollaborationAgent;
use crossterm::event::{KeyCode, KeyEvent};
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::widgets::WidgetRef;
const MAX_POPUP_ROWS: usize = 8;
pub enum SearchSelection<'a> {
    Agent(&'a CollaborationAgent),
    File(&'a V3FileSearchMatch),
}

pub struct FileSearchPopup {
    display_query: String,
    pending_query: String,
    waiting: bool,
    error_message: Option<String>,
    matches: Vec<V3FileSearchMatch>,
    agents: Vec<CollaborationAgent>,
    state: ScrollState,
}
impl FileSearchPopup {
    pub fn new() -> Self {
        Self {
            display_query: String::new(),
            pending_query: String::new(),
            waiting: true,
            error_message: None,
            matches: Vec::new(),
            agents: Vec::new(),
            state: ScrollState::new(),
        }
    }
    pub fn set_query(&mut self, query: &str) {
        if query != self.pending_query {
            self.set_empty_prompt();
            self.pending_query = query.to_string();
            self.waiting = true;
            self.error_message = None;
        }
    }
    pub fn set_empty_prompt(&mut self) {
        self.agents.clear();
        self.display_query.clear();
        self.pending_query.clear();
        self.waiting = false;
        self.error_message = None;
        self.matches.clear();
        self.state.reset();
    }
    pub fn set_matches(&mut self, query: &str, matches: Vec<V3FileSearchMatch>) {
        if query != self.pending_query {
            return;
        }
        self.display_query = query.to_string();
        self.matches = matches.into_iter().take(MAX_POPUP_ROWS).collect();
        self.waiting = false;
        self.error_message = None;
        self.state.clamp_selection(self.len());
        self.state.ensure_visible(self.len(), MAX_POPUP_ROWS);
    }
    pub fn set_error(&mut self, query: &str, message: String) {
        if query != self.pending_query {
            return;
        }
        self.display_query = query.to_string();
        self.matches.clear();
        self.waiting = false;
        self.error_message = Some(message);
        self.state.clamp_selection(self.len());
    }
    fn len(&self) -> usize {
        self.agents.len() + self.matches.len()
    }

    pub fn set_agents(&mut self, query: &str, agents: &[CollaborationAgent]) {
        if self.pending_query != query {
            return;
        }
        let query = query.to_lowercase();
        let file = self.state.selected_idx.and_then(|i| i.checked_sub(self.agents.len()));
        self.agents = agents
            .iter()
            .filter(|agent| {
                agent.unavailable_reason.is_none()
                    && (agent.display_name.to_lowercase().contains(&query)
                        || agent.key.to_lowercase().contains(&query))
            })
            .cloned()
            .collect();
        if let Some(index) = file {
            self.state.selected_idx = Some(index + self.agents.len());
        }
        self.state.clamp_selection(self.len());
        self.state.ensure_visible(self.len(), MAX_POPUP_ROWS);
    }

    pub fn selection(&self) -> Option<SearchSelection<'_>> {
        if let Some(agent) = self.agents.get(self.state.selected_idx?) {
            Some(SearchSelection::Agent(agent))
        } else {
            self.selected_match().map(SearchSelection::File)
        }
    }
    pub fn selected_match(&self) -> Option<&V3FileSearchMatch> {
        self.state
            .selected_idx
            .and_then(|idx| self.matches.get(idx.checked_sub(self.agents.len())?))
    }
    pub fn handle_key_event(&mut self, event: KeyEvent) -> V3Action {
        let len = self.len();
        match event.code {
            KeyCode::Up => self.state.move_up_wrap(len),
            KeyCode::Down => self.state.move_down_wrap(len),
            KeyCode::Enter => {
                if let Some(SearchSelection::Agent(agent)) = self.selection() {
                    return V3Action::Select {
                        surface: "agent_search".into(),
                        item_id: agent.key.clone(),
                    };
                }
                if let Some(item) = self.selected_match() {
                    return V3Action::Select {
                        surface: "file_search".into(),
                        item_id: if item.id.is_empty() {
                            item.path.clone()
                        } else {
                            item.id.clone()
                        },
                    };
                }
            }
            KeyCode::Esc => return V3Action::Cancel,
            _ => {}
        }
        self.state.ensure_visible(len, MAX_POPUP_ROWS.min(len.max(1)));
        V3Action::None
    }
    pub fn calculate_required_height(&self) -> u16 {
        self.len().clamp(1, MAX_POPUP_ROWS) as u16
    }
}

impl Default for FileSearchPopup {
    fn default() -> Self {
        Self::new()
    }
}
impl WidgetRef for &FileSearchPopup {
    fn render_ref(&self, area: Rect, buf: &mut Buffer) {
        let rows = self
            .agents
            .iter()
            .map(|agent| GenericDisplayRow {
                name: format!("@{} · {}", agent.display_name, agent.key),
                ..Default::default()
            })
            .chain(self.matches.iter().map(|item| GenericDisplayRow {
                name: item.path.clone(),
                match_indices: (!item.match_indices.is_empty())
                    .then_some(item.match_indices.clone()),
                ..Default::default()
            }))
            .collect::<Vec<_>>();
        render_rows(
            area,
            buf,
            &rows,
            &self.state,
            MAX_POPUP_ROWS,
            self.error_message.as_deref().unwrap_or(if self.waiting {
                "loading..."
            } else {
                "no matches"
            }),
        );
    }
}
#[cfg(test)]
#[path = "file_search_popup_tests.rs"]
mod tests;

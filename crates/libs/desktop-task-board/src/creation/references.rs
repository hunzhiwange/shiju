use crate::detail::reply::{Reference, ReferenceKind, ReferencePicker};
use desktop_i18n::I18n;
use vw_api_agent_scheduler::AgentSchedulerTaskCreationReferences;

pub const ADD_REFERENCE_ID: &str = "task-create-draft-add-reference";
pub const REFERENCE_SEARCH_ID: &str = "task-create-draft-reference-search";
pub const REFERENCE_RESULTS_ID: &str = "task-create-draft-reference-results";

#[derive(Debug, Clone, Default)]
pub struct AiReferenceCatalog {
    pub items: Vec<Reference>,
    pub unavailable: Vec<ReferenceKind>,
}

#[derive(Default)]
pub struct AiReferences {
    pub catalog: AiReferenceCatalog,
    pub picker: Option<ReferencePicker>,
    pub query: String,
    pub highlighted: usize,
    pub selection: AgentSchedulerTaskCreationReferences,
}

impl AiReferences {
    pub fn set_picker(&mut self, picker: Option<ReferencePicker>) {
        self.picker = picker;
        self.query.clear();
        self.highlighted = 0;
    }

    pub fn visible(&self, i18n: I18n, kind: ReferenceKind) -> Vec<(&Reference, String)> {
        Reference::matching(self.catalog.items.iter(), i18n, kind, &self.query)
    }

    pub fn contains(&self, item: &Reference) -> bool {
        let ids = match item.kind {
            ReferenceKind::Tool => &self.selection.tool_ids,
            ReferenceKind::Skill => &self.selection.skill_ids,
            ReferenceKind::Mcp => &self.selection.mcp_tool_ids,
        };
        ids.contains(&item.id)
    }

    pub fn toggle(&mut self, kind: ReferenceKind, id: String) {
        if !self.catalog.items.iter().any(|item| item.kind == kind && item.id == id) {
            return;
        }
        let ids = match kind {
            ReferenceKind::Tool => &mut self.selection.tool_ids,
            ReferenceKind::Skill => &mut self.selection.skill_ids,
            ReferenceKind::Mcp => &mut self.selection.mcp_tool_ids,
        };
        if let Some(index) = ids.iter().position(|selected| selected == &id) {
            ids.remove(index);
        } else {
            ids.push(id);
        }
    }

    pub fn replace_catalog(&mut self, catalog: AiReferenceCatalog) {
        for (kind, ids) in [
            (ReferenceKind::Tool, &mut self.selection.tool_ids),
            (ReferenceKind::Skill, &mut self.selection.skill_ids),
            (ReferenceKind::Mcp, &mut self.selection.mcp_tool_ids),
        ] {
            ids.retain(|id| catalog.items.iter().any(|item| item.kind == kind && &item.id == id));
        }
        self.catalog = catalog;
    }
}

#[derive(Debug, Clone)]
pub enum AiReferenceAction {
    Open(ReferencePicker),
    Category(Option<ReferenceKind>),
    Close,
    Search(String),
    Navigate(bool),
    Choose,
    Toggle(String),
    Clear,
}

use super::super::{ChatMessage, ClipboardPastePayload};
use crate::app::Message;
use iced::Task;

pub(super) fn read_clipboard_for_input() -> Task<Message> {
    desktop_session::message::chat::input::clipboard::read_clipboard_for_input(
        #[cfg(not(target_arch = "wasm32"))]
        crate::app::message::project::helpers::persist_clipboard_image_attachment,
    )
    .map(resolved_clipboard_message)
}

fn resolved_clipboard_message(payload: ClipboardPastePayload) -> Message {
    Message::Chat(Box::new(ChatMessage::ClipboardPasteResolved(payload)))
}

#[cfg(test)]
#[path = "clipboard_tests.rs"]
mod clipboard_tests;

use desktop_chat_tools::state::{ManualContextItem, SessionToolSelectorState, ShijuSkillSelection};

#[derive(Default)]
pub(super) struct PastedContext {
    items: Vec<(ManualContextItem, usize)>,
    shiju: Vec<ShijuSkillSelection>,
    len: usize,
}

/// Only interpret explicit clipboard markers. IME commits also use Edit::Paste.
pub(super) fn parse_context(app: &crate::app::App, text: String) -> (String, PastedContext) {
    let mut context = PastedContext::default();
    if !text.contains("[[") {
        return (text, context);
    }
    let runtime = app.current_session_runtime();
    if runtime.is_employee_chat() {
        return (text, context);
    }
    let tools = app.session_selectable_tools(&runtime);
    let (plain, items) = ManualContextItem::parse_paste(&text, |item| match item {
        ManualContextItem::Tool(id) => runtime.acp_agent.is_none() && tools.contains(id),
        ManualContextItem::Skill(id) => {
            let catalog = &app.skills_settings.catalog;
            catalog.iter().any(|skill| skill.id == *id && skill.enabled && skill.installed)
                || (catalog.is_empty()
                    && id.strip_prefix("bundled:").unwrap_or(id)
                        == super::orchestration::WORKBENCH_SKILL)
        }
        ManualContextItem::Shiju(id) => {
            #[cfg(not(target_arch = "wasm32"))]
            if let crate::app::skill_hub::LoadState::Loaded(skills) = &app.expert_hub.installed
                && let Some(skill) = skills.iter().find(|skill| skill.skill_id == *id)
            {
                context.shiju.push(ShijuSkillSelection::new(
                    *id,
                    skill.slug.clone(),
                    skill.name.clone(),
                ));
                return true;
            }
            let _ = id;
            false
        }
    });
    context.len = plain.len();
    context.items = items;
    (plain, context)
}

impl PastedContext {
    pub(super) fn restore(
        &self,
        selector: &mut SessionToolSelectorState,
        body: &str,
        caret: usize,
    ) {
        if self.items.is_empty() {
            return;
        }
        let start = caret.saturating_sub(self.len);
        for (item, _) in &self.items {
            match item {
                ManualContextItem::Tool(id) if !selector.is_manual_tool_selected(id) => {
                    selector.toggle_manual_tool(id)
                }
                ManualContextItem::Skill(id) => selector.select_manual_skill(id),
                _ => {}
            }
        }
        for skill in &self.shiju {
            if !selector.is_shiju_skill_selected(skill.skill_id()) {
                selector.toggle_shiju_skill(skill.clone());
            }
        }
        selector.sync_context_positions(body, caret);
        for (item, offset) in &self.items {
            selector.place_context(item.clone(), start + offset);
        }
    }
}

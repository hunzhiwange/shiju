use crate::types::Skill;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::{HashMap, HashSet};

pub const MAX_SKILL_DESCRIPTION_CHARS: usize = 250;
const CONTEXT_WINDOW_BUDGET_DIVISOR: usize = 100;
const UNKNOWN_CONTEXT_BUDGET_TOKENS: usize = 2_000;
const CHARS_PER_ESTIMATED_TOKEN: usize = 4;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SkillListingEntry {
    pub name: String,
    pub description: String,
    pub location: String,
    pub fingerprint: String,
}

pub fn skill_listing_entries(skills: &[Skill]) -> Vec<SkillListingEntry> {
    let mut seen_names = HashSet::new();
    let mut entries = skills
        .iter()
        .filter(|skill| seen_names.insert(skill.invocation_name()))
        .filter(|skill| !skill.disable_model_invocation)
        .filter_map(|skill| {
            let location = skill.location.as_ref()?.canonicalize().ok()?;
            let location = location.to_str()?.to_string();
            let metadata = serde_json::json!({
                "name": skill.invocation_name(), "description": skill.description,
                "location": location, "version": skill.version,
                "when_to_use": skill.when_to_use, "allowed_tools": skill.allowed_tools,
                "model": skill.model, "user_invocable": skill.user_invocable,
                "hooks": skill.hooks, "context": skill.context, "paths": skill.paths,
                "effort": skill.effort, "argument_hint": skill.argument_hint,
            });
            Some(SkillListingEntry {
                name: skill.invocation_name(),
                description: truncate_description(&skill.description),
                location,
                fingerprint: hex::encode(Sha256::digest(metadata.to_string().as_bytes())),
            })
        })
        .collect::<Vec<_>>();
    entries.sort_by(|left, right| left.name.cmp(&right.name));
    entries
}

pub fn build_skill_listing(
    entries: &[SkillListingEntry],
    sent_entries: &HashMap<String, SkillListingEntry>,
    context_window_tokens: usize,
) -> Option<SkillListingReminder> {
    let budget_tokens = if context_window_tokens == 0 {
        UNKNOWN_CONTEXT_BUDGET_TOKENS
    } else {
        context_window_tokens / CONTEXT_WINDOW_BUDGET_DIVISOR
    };
    if budget_tokens == 0 {
        return None;
    }

    let mut selected = Vec::new();
    let mut deferred_skill_names = Vec::new();
    for entry in entries.iter().filter(|entry| !sent_entries.contains_key(&entry.name)) {
        let mut candidate = selected.clone();
        candidate.push(entry.clone());
        let content = format_skill_listing_reminder(&candidate);
        if estimate_tokens(&content) > budget_tokens {
            deferred_skill_names.push(entry.name.clone());
            continue;
        }
        selected = candidate;
    }

    if selected.is_empty() {
        return None;
    }

    let content = format_skill_listing_reminder(&selected);
    Some(SkillListingReminder {
        skill_names: selected.iter().map(|entry| entry.name.clone()).collect(),
        entries: selected,
        deferred_skill_names,
        estimated_tokens: estimate_tokens(&content),
        budget_tokens,
        content,
    })
}

fn truncate_description(description: &str) -> String {
    description.chars().take(MAX_SKILL_DESCRIPTION_CHARS).collect()
}

fn estimate_tokens(text: &str) -> usize {
    text.chars().count().div_ceil(CHARS_PER_ESTIMATED_TOKEN)
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SkillListingReminder {
    pub content: String,
    pub skill_names: Vec<String>,
    pub entries: Vec<SkillListingEntry>,
    pub deferred_skill_names: Vec<String>,
    pub estimated_tokens: usize,
    pub budget_tokens: usize,
}


fn append_xml_escaped(out: &mut String, text: &str) {
    for ch in text.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            _ => out.push(ch),
        }
    }
}

fn write_xml_text_element(out: &mut String, indent: usize, tag: &str, value: &str) {
    for _ in 0..indent {
        out.push(' ');
    }
    out.push('<');
    out.push_str(tag);
    out.push('>');
    append_xml_escaped(out, value);
    out.push_str("</");
    out.push_str(tag);
    out.push_str(">\n");
}

pub fn format_skill_listing_reminder(entries: &[SkillListingEntry]) -> String {
    let mut reminder = String::from(
        "<skills_instructions>\n\
         If a skill applies or the user requests it, use its instructions. If they are not in context yet, call the skill tool with the catalog name.\n\
         Follow the loaded workflow; resolve relative resources from the skill file's directory.\n\
         The catalog contains metadata only, not preloaded instructions.\n\
         <available_skills>\n",
    );
    for entry in entries {
        reminder.push_str("  <skill>\n");
        write_xml_text_element(&mut reminder, 4, "name", &entry.name);
        write_xml_text_element(&mut reminder, 4, "description", &entry.description);
        write_xml_text_element(&mut reminder, 4, "location", &entry.location);
        reminder.push_str("  </skill>\n");
    }
    reminder.push_str("</available_skills>\n</skills_instructions>");
    reminder
}

use crate::{invoked::{InvokedSkillRecord, InvokedSkillReplay}, types::Skill, listing};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeSet, HashMap};

use crate::listing::SkillListingReminder;

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct SkillListingSessionState {
    #[serde(default)]
    sent_skill_entries_by_agent: HashMap<String, HashMap<String, listing::SkillListingEntry>>,
    invoked_skills_by_agent: HashMap<String, Vec<InvokedSkillRecord>>,
}

impl SkillListingSessionState {
    pub fn prepare(
        &mut self,
        agent_id: &str,
        skills: &[Skill],
        skill_tool_enabled: bool,
        context_window_tokens: usize,
    ) -> Option<SkillListingReminder> {
        if !skill_tool_enabled {
            self.sent_skill_entries_by_agent.remove(agent_id);
            return None;
        }

        let entries = listing::skill_listing_entries(skills);
        let current = entries.iter().map(|entry| (&entry.name, entry)).collect::<HashMap<_, _>>();
        let sent_entries =
            self.sent_skill_entries_by_agent.entry(agent_id.to_string()).or_default();
        sent_entries.retain(|name, entry| {
            let Some(verified) = current.get(name) else { return false };
            if verified.fingerprint != entry.fingerprint {
                return false;
            }
            *entry = (*verified).clone();
            true
        });
        let reminder = listing::build_skill_listing(&entries, sent_entries, context_window_tokens)?;
        for entry in &reminder.entries {
            sent_entries.insert(entry.name.clone(), entry.clone());
        }
        Some(reminder)
    }

    pub fn sent_catalog(&self, agent_id: &str) -> Option<(String, Vec<String>)> {
        let mut entries =
            self.sent_skill_entries_by_agent.get(agent_id)?.values().cloned().collect::<Vec<_>>();
        if entries.is_empty() {
            return None;
        }
        entries.sort_by(|left, right| left.name.cmp(&right.name));
        let names = entries.iter().map(|entry| entry.name.clone()).collect();
        Some((listing::format_skill_listing_reminder(&entries), names))
    }

    pub fn register_invoked(&mut self, agent_id: &str, record: InvokedSkillRecord) -> bool {
        let records = self.invoked_skills_by_agent.entry(agent_id.to_string()).or_default();
        if let Some(existing) =
            records.iter_mut().find(|existing| existing.stable_id() == record.stable_id())
        {
            if *existing == record || (record.automatic_preload && !existing.automatic_preload) {
                return false;
            }
            *existing = record;
            return true;
        }
        records.push(record);
        true
    }

    pub fn invoked_records(&self, agent_id: &str) -> &[InvokedSkillRecord] {
        self.invoked_skills_by_agent.get(agent_id).map(Vec::as_slice).unwrap_or_default()
    }

    pub fn discard_automatic_preloads(&mut self, agent_id: &str) {
        if let Some(records) = self.invoked_skills_by_agent.get_mut(agent_id) {
            records.retain(|record| !record.automatic_preload);
        }
    }

    pub fn validate_invoked_sources(
        &self,
        agent_id: &str,
        skills: &[Skill],
    ) -> Result<(), String> {
        for record in self.invoked_records(agent_id) {
            if !skills.iter().any(|skill| record.is_authorized_by(skill)) {
                return Err(format!(
                    "已调用技能不存在、已禁用或不在当前权限范围内：{}",
                    record.skill_name
                ));
            }
        }
        Ok(())
    }

    pub fn reset_catalog(&mut self, agent_id: &str) {
        self.sent_skill_entries_by_agent.remove(agent_id);
    }

    pub fn preload_explicit(
        &mut self,
        agent_id: &str,
        skills: &[Skill],
        names: &std::collections::BTreeSet<String>,
    ) -> Result<(), String> {
        for skill in skills
            .iter()
            .filter(|skill| names.contains(&skill.invocation_name().trim().to_lowercase()))
        {
            if !skill.user_invocable {
                return Err(format!("技能已禁止用户调用：{}", skill.name));
            }
            let source =
                skill.location.as_deref().ok_or_else(|| format!("技能缺少来源：{}", skill.name))?;
            let record = InvokedSkillRecord::new(skill.invocation_name(), source, None)?
                .with_explicit_request(true);
            record.replay()?;
            self.register_invoked(agent_id, record);
        }
        Ok(())
    }

    pub fn restore_invoked(
        &self,
        agent_id: &str,
    ) -> Result<Vec<InvokedSkillReplay>, String> {
        self.invoked_skills_by_agent
            .get(agent_id)
            .map(|records| records.iter().map(InvokedSkillRecord::replay).collect())
            .unwrap_or_else(|| Ok(Vec::new()))
    }

    pub fn fork(&self) -> Self {
        self.clone()
    }
}

pub fn validate_default_skills(skills: &[Skill], names: &BTreeSet<String>) -> Result<(), String> {
    for name in names {
        let mut candidates = skills.iter().filter(|skill| {
            skill.invocation_aliases().iter().any(|alias| alias.trim().to_lowercase() == *name)
        });
        let skill = candidates
            .next()
            .ok_or_else(|| format!("默认技能不存在、已禁用或不在当前权限范围内：{name}"))?;
        if candidates.next().is_some() {
            return Err(format!("默认技能名称有歧义，请使用完整插件身份限定调用：{name}"));
        }
        if skill.disable_model_invocation {
            return Err(format!("默认技能已禁止模型调用：{}", skill.name));
        }
        let source = skill.location.as_deref()
            .ok_or_else(|| format!("默认技能缺少来源：{}", skill.name))?;
        if !source.is_file() || source.parent().is_some_and(crate::local::is_local_skill_disabled) {
            return Err(format!("默认技能来源不存在或已禁用：{name}"));
        }
        if !skill.paths.is_empty() {
            return Err(format!("默认技能使用了未支持的 paths 条件：{name}"));
        }
    }
    Ok(())
}

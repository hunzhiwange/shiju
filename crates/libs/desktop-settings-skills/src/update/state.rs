use crate::types::*;
#[derive(Debug, Clone)]
pub struct State {
    pub sync: crate::sync::State,
    pub auto_load_project_skills: bool,
    pub active_tab: SkillsSettingsTab,
    pub query: String,
    pub directory_scope: SkillsDirectoryScope,
    pub loading: bool,
    pub local_import_busy: bool,
    pub catalog: Vec<SkillsCatalogItem>,
    pub expert_skill_ids: std::collections::BTreeSet<String>,
    pub plugin_catalog: Vec<PluginCatalogItem>,
    pub plugin_install: Option<crate::plugin_state::PluginInstallForm>,
    pub plugin_operation_id: u64,
    pub plugin_loading: bool,
    pub selected_plugin_id: Option<String>,
    pub plugin_status_message: Option<String>,
    pub plugin_status_message_translation: Option<desktop_i18n::format::Message>,
    pub plugin_status_is_error: bool,
    pub selected_skill_id: Option<String>,
    pub selected_skill_detail: Option<SkillsSelectedDetail>,
    pub detail_loading: bool,
    pub detail_error: Option<String>,
    pub status_message: Option<String>,
    pub status_message_translation: Option<desktop_i18n::format::Message>,
    pub status_is_error: bool,
    pub show_help_modal: bool,
    pub save_error: Option<String>,
}

impl Default for State {
    fn default() -> Self {
        Self {
            sync: Default::default(),
            auto_load_project_skills: true,
            active_tab: SkillsSettingsTab::Skills,
            query: String::new(),
            directory_scope: SkillsDirectoryScope::Project,
            loading: false,
            local_import_busy: false,
            catalog: Vec::new(),
            expert_skill_ids: Default::default(),
            plugin_catalog: Vec::new(),
            plugin_install: None,
            plugin_operation_id: 0,
            plugin_loading: false,
            selected_plugin_id: None,
            plugin_status_message: None,
            plugin_status_message_translation: None,
            plugin_status_is_error: false,
            selected_skill_id: None,
            selected_skill_detail: None,
            detail_loading: false,
            detail_error: None,
            status_message: None,
            status_message_translation: None,
            status_is_error: false,
            show_help_modal: false,
            save_error: None,
        }
    }
}

pub fn build_skills_settings(
    config: &config_skills::SkillsConfig,
) -> crate::update::state::State {
    crate::update::state::State {
        auto_load_project_skills: config.auto_load_project_skills,
        ..Default::default()
    }
}

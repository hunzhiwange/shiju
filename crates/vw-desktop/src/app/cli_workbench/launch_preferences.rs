use std::collections::BTreeMap;

use desktop_chat_input::input_panel::execution_model_picker as launch_models;
use desktop_session::message::chat::input::popovers::WorkbenchTaskMode;
use serde::{Deserialize, Serialize};
use vw_api_acp_model::acp_model_source::{AcpModelSource, AcpSessionModelSelection};
use vw_api_types::{ReasoningEffortDto, cli_workbench::CliWorkbenchTarget};

use super::update::{Agent, agent_native_app_id, employee_target, launch_profile};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum LaunchModePreference {
    ClientAcp,
    NativeAcp,
    Tui,
}

impl From<WorkbenchTaskMode> for LaunchModePreference {
    fn from(mode: WorkbenchTaskMode) -> Self {
        match mode {
            WorkbenchTaskMode::Acp(AcpModelSource::SessionModel) => Self::ClientAcp,
            WorkbenchTaskMode::Acp(AcpModelSource::CliLocal) => Self::NativeAcp,
            WorkbenchTaskMode::Tui => Self::Tui,
        }
    }
}

impl From<LaunchModePreference> for WorkbenchTaskMode {
    fn from(mode: LaunchModePreference) -> Self {
        match mode {
            LaunchModePreference::ClientAcp => Self::CLIENT_ACP,
            LaunchModePreference::NativeAcp => Self::NATIVE_ACP,
            LaunchModePreference::Tui => Self::Tui,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct ClientModelPreference {
    pub(crate) model: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) reasoning_effort: Option<ReasoningEffortDto>,
}

impl ClientModelPreference {
    pub(super) fn into_picker(self) -> launch_models::Picker {
        let provider_id = self.model.split_once('/').map(|(provider, _)| provider.to_owned());
        let selection = AcpSessionModelSelection {
            source: AcpModelSource::SessionModel,
            provider_id,
            model: Some(self.model),
        };
        launch_models::Picker::new(Some(selection), self.reasoning_effort)
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct AgentLaunchPreference {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) mode: Option<LaunchModePreference>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) client_model: Option<ClientModelPreference>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct LaunchPreferences {
    // The enclosing preference scope already separates gateway, tenant and user.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub(super) native: BTreeMap<String, vw_api_types::cli_workbench::AcpNativeSelection>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) default: Option<AgentLaunchPreference>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub(crate) agents: BTreeMap<String, AgentLaunchPreference>,
}

impl LaunchPreferences {
    pub(crate) fn from_config(cfg: &serde_json::Value) -> Self {
        cfg.get(gateway_desktop_settings::WORKBENCH_AGENT_LAUNCH_PREF_KEY)
            .and_then(|value| serde_json::from_value(value.clone()).ok())
            .unwrap_or_default()
    }

    pub(super) fn preferred_mode(
        &self,
        agents: &[Agent],
        target: &CliWorkbenchTarget,
        available_modes: &[WorkbenchTaskMode],
    ) -> Option<WorkbenchTaskMode> {
        self.candidates(agents, target).find_map(|pref| {
            pref.mode.map(WorkbenchTaskMode::from).filter(|mode| available_modes.contains(mode))
        })
    }

    pub(super) fn preferred_client_model(
        &self,
        agents: &[Agent],
        target: &CliWorkbenchTarget,
    ) -> Option<ClientModelPreference> {
        self.candidates(agents, target).find_map(|pref| pref.client_model.clone())
    }

    pub(super) fn record_launch(
        &mut self,
        agents: &[Agent],
        target: &CliWorkbenchTarget,
        update_mode: Option<WorkbenchTaskMode>,
        client_model: Option<ClientModelPreference>,
    ) -> bool {
        let Some(key) = primary_key(agents, target) else { return false };
        let before = self.clone();
        if !key.starts_with("native:")
            && let Some(alias) = alias_key(agents, target)
            && alias != key
            && let Some(previous) = self.agents.remove(&alias)
        {
            let current = self.agents.entry(key.clone()).or_default();
            if current.mode.is_none() {
                current.mode = previous.mode;
            }
            if current.client_model.is_none() {
                current.client_model = previous.client_model;
            }
        }
        let entry = self.agents.entry(key).or_default();
        if let Some(mode) = update_mode {
            entry.mode = Some(mode.into());
        }
        if let Some(ref model) = client_model {
            entry.client_model = Some(model.clone());
        }
        let default = self.default.get_or_insert_with(Default::default);
        if let Some(mode) = update_mode {
            default.mode = Some(mode.into());
        }
        if let Some(model) = client_model {
            default.client_model = Some(model);
        }
        *self != before
    }

    fn candidates<'a>(
        &'a self,
        agents: &[Agent],
        target: &CliWorkbenchTarget,
    ) -> impl Iterator<Item = &'a AgentLaunchPreference> {
        let primary = primary_key(agents, target);
        let alias = alias_key(agents, target).filter(|alias| Some(alias) != primary.as_ref());
        let first = primary.and_then(|key| self.agents.get(&key));
        let second = alias.and_then(|key| self.agents.get(&key));
        [first, second, self.default.as_ref()].into_iter().flatten()
    }
}

fn primary_key(agents: &[Agent], target: &CliWorkbenchTarget) -> Option<String> {
    if employee_target(target) {
        return None;
    }
    if let Some(agent) = launch_profile(agents, target) {
        return Some(agent.key.clone());
    }
    match target {
        CliWorkbenchTarget::Acp { agent } => Some(agent.clone()),
        CliWorkbenchTarget::NativeCli { app_id } => Some(format!("native:{app_id}")),
        _ => None,
    }
}

fn alias_key(agents: &[Agent], target: &CliWorkbenchTarget) -> Option<String> {
    if employee_target(target) {
        return None;
    }
    if let Some(agent) = launch_profile(agents, target) {
        return agent_native_app_id(agent).map(|app_id| format!("native:{app_id}"));
    }
    match target {
        CliWorkbenchTarget::NativeCli { app_id } => Some(format!("acp-{app_id}")),
        _ => None,
    }
}

use super::GatewayClient;
use serde::de::DeserializeOwned;
use serde::Serialize;
use serde_json::Value;
use vw_api_file::file::FileNodeKind;
pub use gateway_desktop_settings::*;

impl GatewayClient {
    pub async fn browser_install(&self, backend: &str) -> Result<String, String> {
        gateway_desktop_settings::GatewayDesktopSettingsClient::new(self.transport.clone())
            .browser_install(backend).await
    }

    pub async fn acp_install(&self, agent: &str) -> Result<String, String> {
        gateway_desktop_settings::GatewayDesktopSettingsClient::new(self.transport.clone())
            .acp_install(agent).await
    }

    pub async fn acp_install_instructions(&self, agent: &str) -> Result<AcpInstallInstructions, String> {
        GatewayDesktopSettingsClient::new(self.transport.clone()).acp_install_instructions(agent).await
    }

    pub async fn acp_check_upstream(&self, agent: &str) -> Result<AcpInstallInstructions, String> {
        GatewayDesktopSettingsClient::new(self.transport.clone()).acp_check_upstream(agent).await
    }

    pub async fn acp_install_with_consent(
        &self, agent: &str, consent: &AcpInstallConsent,
    ) -> Result<String, String> {
        GatewayDesktopSettingsClient::new(self.transport.clone()).acp_install_with_consent(agent, consent).await
    }

    pub async fn acp_diagnostic(&self, id: &str, config: &Value) -> Result<String, String> {
        gateway_desktop_settings::GatewayDesktopSettingsClient::new(self.transport.clone())
            .acp_diagnostic(id, config).await
    }

    pub async fn acp_diagnostic_cancel(&self, id: &str) -> Result<bool, String> {
        gateway_desktop_settings::GatewayDesktopSettingsClient::new(self.transport.clone())
            .acp_diagnostic_cancel(id).await
    }

    pub async fn hooks_get(&self) -> Result<Vec<HookCatalogEntryDto>, String> {
        gateway_desktop_settings::GatewayDesktopSettingsClient::new(self.transport.clone())
            .hooks_get().await
    }

    pub async fn hook_trust(
        &self,
        plugin_id: &str,
        hook_hash: &str,
    ) -> Result<HookMutationResponseDto, String> {
        gateway_desktop_settings::GatewayDesktopSettingsClient::new(self.transport.clone())
            .hook_trust(plugin_id, hook_hash).await
    }

    pub async fn hook_revoke(
        &self,
        plugin_id: &str,
        hook_hash: &str,
    ) -> Result<HookMutationResponseDto, String> {
        gateway_desktop_settings::GatewayDesktopSettingsClient::new(self.transport.clone())
            .hook_revoke(plugin_id, hook_hash).await
    }

    pub async fn hook_audit_get(&self) -> Result<Vec<HookAuditEntryDto>, String> {
        gateway_desktop_settings::GatewayDesktopSettingsClient::new(self.transport.clone())
            .hook_audit_get().await
    }

    pub async fn skills_get(
        &self,
        project_path: Option<&str>,
    ) -> Result<Vec<DesktopSkillCatalogEntryDto>, String> {
        gateway_desktop_settings::GatewayDesktopSettingsClient::new(self.transport.clone())
            .skills_get(project_path).await
    }

    pub async fn desktop_skills_get(
        &self,
        project_path: Option<&str>,
    ) -> Result<Vec<DesktopSkillCatalogEntryDto>, String> {
        gateway_desktop_settings::GatewayDesktopSettingsClient::new(self.transport.clone())
            .desktop_skills_get(project_path).await
    }

    pub async fn skill_detail_get(
        &self,
        project_path: Option<&str>,
        skill_id: &str,
    ) -> Result<DesktopSkillDetailDto, String> {
        gateway_desktop_settings::GatewayDesktopSettingsClient::new(self.transport.clone())
            .skill_detail_get(project_path, skill_id).await
    }

    pub async fn desktop_skill_detail_get(
        &self,
        project_path: Option<&str>,
        skill_id: &str,
    ) -> Result<DesktopSkillDetailDto, String> {
        gateway_desktop_settings::GatewayDesktopSettingsClient::new(self.transport.clone())
            .desktop_skill_detail_get(project_path, skill_id).await
    }

    pub async fn skill_create(&self, project_path: &str) -> Result<String, String> {
        gateway_desktop_settings::GatewayDesktopSettingsClient::new(self.transport.clone())
            .skill_create(project_path).await
    }

    pub async fn desktop_skill_create(&self, project_path: &str) -> Result<String, String> {
        gateway_desktop_settings::GatewayDesktopSettingsClient::new(self.transport.clone())
            .desktop_skill_create(project_path).await
    }

    pub async fn skill_install_builtin(
        &self,
        project_path: &str,
        skill_id: &str,
    ) -> Result<String, String> {
        gateway_desktop_settings::GatewayDesktopSettingsClient::new(self.transport.clone())
            .skill_install_builtin(project_path, skill_id).await
    }

    pub async fn desktop_skill_install_builtin(
        &self,
        project_path: &str,
        skill_id: &str,
    ) -> Result<String, String> {
        gateway_desktop_settings::GatewayDesktopSettingsClient::new(self.transport.clone())
            .desktop_skill_install_builtin(project_path, skill_id).await
    }

    pub async fn skill_set_enabled(
        &self,
        project_path: Option<&str>,
        skill_id: &str,
        enabled: bool,
    ) -> Result<String, String> {
        gateway_desktop_settings::GatewayDesktopSettingsClient::new(self.transport.clone())
            .skill_set_enabled(project_path, skill_id, enabled).await
    }

    pub async fn desktop_skill_set_enabled(
        &self,
        project_path: Option<&str>,
        skill_id: &str,
        enabled: bool,
    ) -> Result<String, String> {
        gateway_desktop_settings::GatewayDesktopSettingsClient::new(self.transport.clone())
            .desktop_skill_set_enabled(project_path, skill_id, enabled).await
    }

    pub async fn skill_delete(
        &self,
        project_path: Option<&str>,
        skill_id: &str,
    ) -> Result<String, String> {
        gateway_desktop_settings::GatewayDesktopSettingsClient::new(self.transport.clone())
            .skill_delete(project_path, skill_id).await
    }

    pub async fn desktop_skill_delete(
        &self,
        project_path: Option<&str>,
        skill_id: &str,
    ) -> Result<String, String> {
        gateway_desktop_settings::GatewayDesktopSettingsClient::new(self.transport.clone())
            .desktop_skill_delete(project_path, skill_id).await
    }

    pub async fn plugins_get(&self) -> Result<Vec<DesktopPluginCatalogEntryDto>, String> {
        gateway_desktop_settings::GatewayDesktopSettingsClient::new(self.transport.clone())
            .plugins_get().await
    }

    pub async fn plugins_status_get(&self) -> Result<Vec<DesktopPluginCatalogEntryDto>, String> {
        gateway_desktop_settings::GatewayDesktopSettingsClient::new(self.transport.clone())
            .plugins_status_get().await
    }

    pub async fn plugin_detail_get(
        &self,
        plugin_id: &str,
    ) -> Result<DesktopPluginDetailDto, String> {
        gateway_desktop_settings::GatewayDesktopSettingsClient::new(self.transport.clone())
            .plugin_detail_get(plugin_id).await
    }

    pub async fn plugin_prepare_install(
        &self,
        source: &str,
    ) -> Result<DesktopPluginPreviewDto, String> {
        gateway_desktop_settings::GatewayDesktopSettingsClient::new(self.transport.clone())
            .plugin_prepare_install(source).await
    }

    pub async fn plugin_install(&self, token: &str, approved: bool) -> Result<String, String> {
        gateway_desktop_settings::GatewayDesktopSettingsClient::new(self.transport.clone())
            .plugin_install(token, approved).await
    }

    pub async fn plugin_prepare_update(
        &self,
        plugin_id: &str,
        source: Option<&str>,
    ) -> Result<DesktopPluginPreviewDto, String> {
        gateway_desktop_settings::GatewayDesktopSettingsClient::new(self.transport.clone())
            .plugin_prepare_update(plugin_id, source).await
    }

    pub async fn plugin_update(&self, token: &str, approved: bool) -> Result<String, String> {
        gateway_desktop_settings::GatewayDesktopSettingsClient::new(self.transport.clone())
            .plugin_update(token, approved).await
    }

    pub async fn plugin_cancel(&self, token: &str) -> Result<(), String> {
        gateway_desktop_settings::GatewayDesktopSettingsClient::new(self.transport.clone())
            .plugin_cancel(token).await
    }

    pub async fn plugin_set_enabled(
        &self,
        plugin_id: &str,
        enabled: bool,
    ) -> Result<String, String> {
        gateway_desktop_settings::GatewayDesktopSettingsClient::new(self.transport.clone())
            .plugin_set_enabled(plugin_id, enabled).await
    }

    pub async fn plugin_delete(&self, plugin_id: &str) -> Result<String, String> {
        gateway_desktop_settings::GatewayDesktopSettingsClient::new(self.transport.clone())
            .plugin_delete(plugin_id).await
    }

    pub async fn desktop_external_apps_get(&self) -> Result<ExternalAppsStateDto, String> {
        gateway_desktop_settings::GatewayDesktopSettingsClient::new(self.transport.clone())
            .desktop_external_apps_get().await
    }

    pub async fn desktop_external_app_open(&self, path: &str, target: &str) -> Result<(), String> {
        gateway_desktop_settings::GatewayDesktopSettingsClient::new(self.transport.clone())
            .desktop_external_app_open(path, target).await
    }

    pub async fn desktop_external_path_kind(&self, path: &str) -> Result<FileNodeKind, String> {
        gateway_desktop_settings::GatewayDesktopSettingsClient::new(self.transport.clone())
            .desktop_external_path_kind(path).await
    }

    pub async fn desktop_external_path_reveal(&self, path: &str) -> Result<(), String> {
        gateway_desktop_settings::GatewayDesktopSettingsClient::new(self.transport.clone())
            .desktop_external_path_reveal(path).await
    }

    pub async fn desktop_service_command(
        &self,
        command: &str,
    ) -> Result<DesktopServiceCommandResponseDto, String> {
        gateway_desktop_settings::GatewayDesktopSettingsClient::new(self.transport.clone())
            .desktop_service_command(command).await
    }

    pub async fn desktop_service_command_typed(
        &self,
        command: DesktopServiceCommand,
    ) -> Result<DesktopServiceCommandResponseDto, String> {
        gateway_desktop_settings::GatewayDesktopSettingsClient::new(self.transport.clone())
            .desktop_service_command_typed(command).await
    }

    pub async fn desktop_system_settings_get<T>(&self) -> Result<Option<T>, String>
    where
        T: DeserializeOwned,
    {
        gateway_desktop_settings::GatewayDesktopSettingsClient::new(self.transport.clone())
            .desktop_system_settings_get::<T>().await
    }

    pub async fn desktop_system_settings_patch<T>(&self, patch: &T) -> Result<(), String>
    where
        T: Serialize,
    {
        gateway_desktop_settings::GatewayDesktopSettingsClient::new(self.transport.clone())
            .desktop_system_settings_patch::<T>(patch).await
    }

    pub async fn desktop_preferences_get(&self) -> Result<Value, String> {
        gateway_desktop_settings::GatewayDesktopSettingsClient::new(self.transport.clone())
            .desktop_preferences_get().await
    }

    pub async fn desktop_preferences_patch(&self, patch: &Value) -> Result<Value, String> {
        gateway_desktop_settings::GatewayDesktopSettingsClient::new(self.transport.clone())
            .desktop_preferences_patch(patch).await
    }

    pub async fn desktop_tool_content_get(&self, tool_type: &str) -> Result<String, String> {
        gateway_desktop_settings::GatewayDesktopSettingsClient::new(self.transport.clone())
            .desktop_tool_content_get(tool_type).await
    }

    pub async fn desktop_tool_content_put(
        &self,
        tool_type: &str,
        content: &str,
    ) -> Result<(), String> {
        gateway_desktop_settings::GatewayDesktopSettingsClient::new(self.transport.clone())
            .desktop_tool_content_put(tool_type, content).await
    }

    pub async fn desktop_project_preferences_get(
        &self,
        project_path: &str,
    ) -> Result<Option<(String, Option<String>)>, String> {
        gateway_desktop_settings::GatewayDesktopSettingsClient::new(self.transport.clone())
            .desktop_project_preferences_get(project_path).await
    }

    pub async fn desktop_project_preferences_put(
        &self,
        project_path: &str,
        model: &str,
        acp_agent: Option<&str>,
    ) -> Result<(), String> {
        gateway_desktop_settings::GatewayDesktopSettingsClient::new(self.transport.clone())
            .desktop_project_preferences_put(project_path, model, acp_agent).await
    }
}

#[cfg(all(test, not(target_arch = "wasm32")))]
#[path = "desktop_settings_api_tests.rs"]
mod desktop_settings_api_tests;

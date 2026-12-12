use serde::{Deserialize, Serialize};
use skill_market_types::SkillMarketInstallScopeDto;
pub use skill_market_types::SkillMarketInstallTargetDto as SkillSyncTarget;

pub fn global_skill_sync_directory(target: SkillSyncTarget) -> Option<&'static str> {
    if !SkillSyncTarget::THIRD_PARTY_AGENTS.contains(&target) {
        return None;
    }
    target.relative_directory(SkillMarketInstallScopeDto::Global)
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DesktopSkillSyncRequest {
    pub project_path: Option<String>,
    pub skill_id: String,
    pub expected_source_path: Option<String>,
    pub targets: Vec<SkillSyncTarget>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DesktopSkillSyncItem {
    pub target: SkillSyncTarget,
    pub status: DesktopSkillSyncStatus,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DesktopSkillSyncStatus {
    Installed,
    AlreadyInstalled,
    Failed,
}

use crate::{DesktopSkillCatalogEntryDto, DesktopSkillDetailDto, DesktopSkillPathDto};
use crate::GatewayDesktopSettingsClient;

impl GatewayDesktopSettingsClient {
    pub async fn sync_skill(
        &self,
        request: &DesktopSkillSyncRequest,
    ) -> Result<Vec<DesktopSkillSyncItem>, String> {
        self.transport.post_json("/v1/skills/sync", &[], request).await
    }

    pub async fn skills_get(
        &self,
        project_path: Option<&str>,
    ) -> Result<Vec<DesktopSkillCatalogEntryDto>, String> {
        let mut query = Vec::new();
        if let Some(project_path) = project_path.map(str::trim).filter(|value| !value.is_empty()) {
            query.push(("project_path".to_string(), project_path.to_string()));
        }
        self.transport.get_json("/v1/skills", &query).await
    }

    pub async fn desktop_skills_get(
        &self,
        project_path: Option<&str>,
    ) -> Result<Vec<DesktopSkillCatalogEntryDto>, String> {
        let mut query = Vec::new();
        if let Some(project_path) = project_path.map(str::trim).filter(|value| !value.is_empty()) {
            query.push(("project_path".to_string(), project_path.to_string()));
        }
        self.transport.get_json("/v1/desktop/skills", &query).await
    }

    pub async fn skill_detail_get(
        &self,
        project_path: Option<&str>,
        skill_id: &str,
    ) -> Result<DesktopSkillDetailDto, String> {
        let mut query = vec![("skill_id".to_string(), skill_id.to_string())];
        if let Some(project_path) = project_path.map(str::trim).filter(|value| !value.is_empty()) {
            query.push(("project_path".to_string(), project_path.to_string()));
        }
        self.transport.get_json("/v1/skills/detail", &query).await
    }

    pub async fn desktop_skill_detail_get(
        &self,
        project_path: Option<&str>,
        skill_id: &str,
    ) -> Result<DesktopSkillDetailDto, String> {
        let mut query = vec![("skill_id".to_string(), skill_id.to_string())];
        if let Some(project_path) = project_path.map(str::trim).filter(|value| !value.is_empty()) {
            query.push(("project_path".to_string(), project_path.to_string()));
        }
        self.transport.get_json("/v1/desktop/skills/detail", &query).await
    }

    pub async fn skill_create(&self, project_path: &str) -> Result<String, String> {
        let response: DesktopSkillPathDto = self.transport.post_json(
                "/v1/skills/create",
                &[],
                &serde_json::json!({
                    "project_path": project_path,
                }),
            )
            .await?;
        Ok(response.path)
    }

    pub async fn desktop_skill_create(&self, project_path: &str) -> Result<String, String> {
        let response: DesktopSkillPathDto = self.transport.post_json(
                "/v1/desktop/skills/create",
                &[],
                &serde_json::json!({"project_path": project_path}),
            )
            .await?;
        Ok(response.path)
    }

    pub async fn skill_install_builtin(
        &self,
        project_path: &str,
        skill_id: &str,
    ) -> Result<String, String> {
        let response: DesktopSkillPathDto = self.transport.post_json(
                "/v1/skills/install-built-in",
                &[],
                &serde_json::json!({
                    "project_path": project_path,
                    "skill_id": skill_id,
                }),
            )
            .await?;
        Ok(response.path)
    }

    pub async fn desktop_skill_install_builtin(
        &self,
        project_path: &str,
        skill_id: &str,
    ) -> Result<String, String> {
        let response: DesktopSkillPathDto = self.transport.post_json(
                "/v1/desktop/skills/install-built-in",
                &[],
                &serde_json::json!({"project_path": project_path, "skill_id": skill_id}),
            )
            .await?;
        Ok(response.path)
    }

    pub async fn skill_set_enabled(
        &self,
        project_path: Option<&str>,
        skill_id: &str,
        enabled: bool,
    ) -> Result<String, String> {
        let response: DesktopSkillPathDto = self.transport.post_json(
                "/v1/skills/set-enabled",
                &[],
                &serde_json::json!({
                    "project_path": project_path,
                    "skill_id": skill_id,
                    "enabled": enabled,
                }),
            )
            .await?;
        Ok(response.path)
    }

    pub async fn desktop_skill_set_enabled(
        &self,
        project_path: Option<&str>,
        skill_id: &str,
        enabled: bool,
    ) -> Result<String, String> {
        let response: DesktopSkillPathDto = self.transport.post_json(
                "/v1/desktop/skills/set-enabled",
                &[],
                &serde_json::json!({"project_path": project_path, "skill_id": skill_id, "enabled": enabled}),
            )
            .await?;
        Ok(response.path)
    }

    pub async fn skill_delete(
        &self,
        project_path: Option<&str>,
        skill_id: &str,
    ) -> Result<String, String> {
        let response: DesktopSkillPathDto = self.transport.post_json(
                "/v1/skills/delete",
                &[],
                &serde_json::json!({
                    "project_path": project_path,
                    "skill_id": skill_id,
                }),
            )
            .await?;
        Ok(response.path)
    }

    pub async fn desktop_skill_delete(
        &self,
        project_path: Option<&str>,
        skill_id: &str,
    ) -> Result<String, String> {
        let response: DesktopSkillPathDto = self.transport.post_json(
                "/v1/desktop/skills/delete",
                &[],
                &serde_json::json!({"project_path": project_path, "skill_id": skill_id}),
            )
            .await?;
        Ok(response.path)
    }
}

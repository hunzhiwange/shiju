use crate::ExternalAppsStateDto;
use serde_json::Value;
use vw_api_file::file::FileNodeKind;
use crate::GatewayDesktopSettingsClient;

#[derive(Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FileManagerAction {
    Reveal,
    OpenDirectory,
    OpenTextFile,
    OpenHomeDirectory,
    OpenFile,
    OpenTerminal,
}

impl GatewayDesktopSettingsClient {
    pub async fn file_manager_open(&self, path: &str, action: FileManagerAction) -> Result<(), String> {
        if cfg!(target_arch = "wasm32") || !self.transport.endpoint().is_loopback() {
            return Err("仅支持本机直连网关".into());
        }
        self.transport
            .post_json("/v1/desktop/file-manager", &[], &serde_json::json!({ "path": path, "action": action }))
            .await
    }

    pub async fn desktop_external_apps_get(&self) -> Result<ExternalAppsStateDto, String> {
        let value: Value = self.transport.get_json("/v1/desktop/external-apps", &[]).await?;
        let platform = value.get("platform").and_then(Value::as_str).map(ToString::to_string);
        let apps = value
            .get("apps")
            .and_then(Value::as_array)
            .map(|items| {
                items
                    .iter()
                    .filter_map(|item| {
                        let id = item.get("id").and_then(Value::as_str)?;
                        let available =
                            item.get("available").and_then(Value::as_bool).unwrap_or(false);
                        Some((id.to_string(), available))
                    })
                    .collect::<Vec<(String, bool)>>()
            })
            .unwrap_or_default();
        Ok(ExternalAppsStateDto { platform, apps })
    }

    pub async fn desktop_external_app_open(&self, path: &str, target: &str) -> Result<(), String> {
        let _: Value = self.transport.post_json(
                "/v1/desktop/external-apps/open",
                &[],
                &serde_json::json!({
                    "path": path,
                    "target": target,
                }),
            )
            .await?;
        Ok(())
    }

    pub async fn desktop_external_path_kind(&self, path: &str) -> Result<FileNodeKind, String> {
        self.transport.post_json("/v1/desktop/external-path/kind", &[], &serde_json::json!({ "path": path }))
            .await
    }

    pub async fn desktop_external_path_reveal(&self, path: &str) -> Result<(), String> {
        let _: Value = self.transport.post_json(
                "/v1/desktop/external-path/reveal",
                &[],
                &serde_json::json!({
                    "path": path,
                }),
            )
            .await?;
        Ok(())
    }
}

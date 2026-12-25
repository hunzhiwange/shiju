use std::collections::HashSet;

use gateway_session::SessionUiLoadResult;
use serde::Deserialize;
use session_info::Info;
use session_ui_types::{ChatSession, ChatSessionMeta};
use vw_api_session::{
    GatewaySessionForkBody,
    GatewaySessionPatchBody,
    GatewaySessionResetBody,
    GatewaySessionSummarizeBody,
};

use super::gateway::{GatewayUiRuntime, block_on_gateway, normalize_optional_str_ref};

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
struct UiSessionMutationInfo {
    id: String,
}

impl GatewayUiRuntime {
    async fn session_ui_load(&self, session_id: &str) -> Result<SessionUiLoadResult, String> {
        let session_id = normalize_optional_str_ref(Some(session_id))
            .ok_or_else(|| "session restore requires a non-empty session id".to_string())?;
        let directory = self.directory_value();
        let snapshot = gateway_session::GatewaySessionClient::new(self
            .client().transport().clone())
            .session_ui_get_without_raw(session_id, directory.as_deref())
            .await?
            .ok_or_else(|| format!("session {session_id} has no UI snapshot"))?;
        if snapshot.session.id != session_id {
            return Err(format!(
                "session restore returned mismatched id: expected {session_id}, got {}",
                snapshot.session.id
            ));
        }
        Ok(snapshot)
    }

    async fn session_ui_resume(
        &self,
        session_id: &str,
    ) -> Result<(SessionUiLoadResult, Option<bool>), String> {
        let session_id = normalize_optional_str_ref(Some(session_id))
            .ok_or_else(|| "session restore requires a non-empty session id".to_string())?;
        let directory = self.directory_value();
        let info: Info = gateway_session::GatewaySessionClient::new(self.client().transport().clone()).session_get(session_id, directory.as_deref()).await?;
        ensure_mutation_session_id("resume", session_id, &info.id)?;
        if !info.is_user_navigable() {
            return Err(format!("session {session_id} cannot be opened in the TUI"));
        }
        Ok((self.session_ui_load(session_id).await?, info.fork_execution_started))
    }

    async fn session_ui_save(&self, session: &ChatSession) -> Result<(), String> {
        let session_id = normalize_optional_str_ref(Some(session.id.as_str()))
            .ok_or_else(|| "session_ui save requires a non-empty session id".to_string())?;
        let directory = self.directory_value();
        gateway_session::GatewaySessionClient::new(self.client().transport().clone()).session_ui_save(session_id, directory.as_deref(), session).await.map(|_| ())
    }

    #[cfg(test)]
    async fn session_ui_previews(&self) -> Result<Vec<ChatSessionMeta>, String> {
        let directory = self.directory_value();
        gateway_session::GatewaySessionClient::new(self.client().transport().clone()).session_ui_previews(directory.as_deref()).await
    }

    async fn session_resume_candidates(&self) -> Result<Vec<ChatSessionMeta>, String> {
        let directory = self.directory_value();
        let mut previews = gateway_session::GatewaySessionClient::new(self.client().transport().clone()).session_ui_previews(directory.as_deref()).await?;
        let archived = gateway_session::GatewaySessionClient::new(self.client().transport().clone()).session_archived_get(directory.as_deref()).await?;
        let archived = archived.into_iter().collect::<HashSet<_>>();
        previews.retain(|preview| !archived.contains(preview.id.as_str()));
        if !previews.is_empty() {
            let sessions: Vec<Info> = gateway_session::GatewaySessionClient::new(self.client().transport().clone()).session_list(directory.as_deref()).await?;
            let navigable: HashSet<_> = sessions
                .iter()
                .filter(|session| session.is_user_navigable())
                .map(|session| session.id.as_str())
                .collect();
            previews.retain(|preview| navigable.contains(preview.id.as_str()));
        }
        previews.sort_by(|left, right| {
            right
                .updated_ms
                .cmp(&left.updated_ms)
                .then(right.message_count.cmp(&left.message_count))
                .then(right.call_count.cmp(&left.call_count))
                .then(left.id.cmp(&right.id))
        });
        Ok(previews)
    }

    async fn session_rename(&self, title: &str) -> Result<(), String> {
        let session_id = self.resolve_session_id(None)?;
        let title = normalize_optional_str_ref(Some(title))
            .ok_or_else(|| "session rename requires a non-empty title".to_string())?;
        let body = GatewaySessionPatchBody {
            title: Some(title.to_string()),
            ..Default::default()
        };
        let directory = self.directory_value();
        let info: UiSessionMutationInfo =
            gateway_session::GatewaySessionClient::new(self.client().transport().clone()).session_update(session_id, directory.as_deref(), &body).await?;
        ensure_mutation_session_id("rename", session_id, info.id.as_str())
    }

    async fn session_fork_from(&self, message_id: Option<&str>) -> Result<String, String> {
        let session_id = self.resolve_session_id(None)?;
        let body = Some(GatewaySessionForkBody {
            message_id: normalize_optional_str_ref(message_id).map(ToOwned::to_owned),
            ..Default::default()
        });
        let directory = self.directory_value();
        let info: UiSessionMutationInfo =
            gateway_session::GatewaySessionClient::new(self.client().transport().clone()).session_fork(session_id, directory.as_deref(), &body).await?;
        let forked_id = normalize_optional_str_ref(Some(info.id.as_str()))
            .ok_or_else(|| "session fork returned an empty session id".to_string())?;
        if forked_id == session_id {
            return Err("session fork returned the source session id".to_string());
        }
        Ok(forked_id.to_string())
    }

    async fn session_reset_to(&self, message_id: &str) -> Result<(), String> {
        let session_id = self.resolve_session_id(None)?;
        let message_id = required_message_id("reset", message_id)?;
        let body = GatewaySessionResetBody { message_id: message_id.to_string() };
        let directory = self.directory_value();
        let info: UiSessionMutationInfo =
            gateway_session::GatewaySessionClient::new(self.client().transport().clone()).session_reset(session_id, directory.as_deref(), &body).await?;
        ensure_mutation_session_id("reset", session_id, info.id.as_str())
    }

    async fn session_compact_from(&self, message_id: &str) -> Result<bool, String> {
        let session_id = self.resolve_session_id(None)?;
        let message_id = required_message_id("compact", message_id)?;
        let body = GatewaySessionSummarizeBody { message_id: message_id.to_string() };
        let directory = self.directory_value();
        gateway_session::GatewaySessionClient::new(self.client().transport().clone()).session_summarize(session_id, directory.as_deref(), &body).await
    }

    async fn session_archive_current(&self) -> Result<(), String> {
        let session_id = self.resolve_session_id(None)?;
        let directory = self.directory_value();
        let mut archived = gateway_session::GatewaySessionClient::new(self.client().transport().clone()).session_archived_get(directory.as_deref()).await?;
        if !archived.iter().any(|candidate| candidate == session_id) {
            archived.push(session_id.to_string());
        }
        if !gateway_session::GatewaySessionClient::new(self.client().transport().clone()).session_archived_put(directory.as_deref(), &archived).await? {
            return Err(format!("gateway did not archive session {session_id}"));
        }
        Ok(())
    }

    pub fn session_publication_blocking(&self) -> Result<Option<ChatSessionMeta>, String> {
        let session_id = self.resolve_session_id(None)?;
        let directory = self.directory_value();
        let preview = block_on_gateway(
            gateway_session::GatewaySessionClient::new(self.client().transport().clone()).session_preview_meta_get(session_id, directory.as_deref()),
        )?;
        if let Some(preview) = preview.as_ref() {
            ensure_mutation_session_id("preview", session_id, &preview.id)?;
        }
        Ok(preview)
    }

    pub fn session_ui_load_blocking(&self, session_id: &str) -> Result<ChatSession, String> {
        self.session_ui_load_with_binding_blocking(session_id).map(|loaded| loaded.session)
    }

    pub fn session_ui_load_with_binding_blocking(
        &self,
        session_id: &str,
    ) -> Result<SessionUiLoadResult, String> {
        block_on_gateway(self.session_ui_load(session_id))
    }

    pub fn session_ui_resume_blocking(
        &self,
        session_id: &str,
    ) -> Result<(SessionUiLoadResult, Option<bool>), String> {
        block_on_gateway(self.session_ui_resume(session_id))
    }

    pub fn session_ui_save_blocking(&self, session: &ChatSession) -> Result<(), String> {
        block_on_gateway(self.session_ui_save(session))
    }

    #[cfg(test)]
    pub(crate) fn session_ui_previews_blocking(&self) -> Result<Vec<ChatSessionMeta>, String> {
        block_on_gateway(self.session_ui_previews())
    }

    pub fn session_resume_candidates_blocking(
        &self,
    ) -> Result<Vec<ChatSessionMeta>, String> {
        block_on_gateway(async {
            tokio::time::timeout(
                std::time::Duration::from_secs(30),
                self.session_resume_candidates(),
            )
            .await
            .map_err(|_| "session resume catalog timed out after 30 seconds".to_string())?
        })
    }

    pub fn session_rename_blocking(&self, title: &str) -> Result<(), String> {
        block_on_gateway(self.session_rename(title))
    }

    pub fn session_fork_blocking(&self, message_id: Option<&str>) -> Result<String, String> {
        block_on_gateway(self.session_fork_from(message_id))
    }

    pub fn session_reset_blocking(&self, message_id: &str) -> Result<(), String> {
        block_on_gateway(self.session_reset_to(message_id))
    }

    pub fn session_compact_blocking(&self, message_id: &str) -> Result<bool, String> {
        block_on_gateway(self.session_compact_from(message_id))
    }

    pub fn session_archive_blocking(&self) -> Result<(), String> {
        block_on_gateway(self.session_archive_current())
    }
}

fn required_message_id<'a>(operation: &str, message_id: &'a str) -> Result<&'a str, String> {
    normalize_optional_str_ref(Some(message_id))
        .ok_or_else(|| format!("session {operation} requires a non-empty persisted message id"))
}

fn ensure_mutation_session_id(operation: &str, expected: &str, actual: &str) -> Result<(), String> {
    if actual == expected {
        Ok(())
    } else {
        Err(format!(
            "session {operation} returned mismatched id: expected {expected}, got {actual}"
        ))
    }
}

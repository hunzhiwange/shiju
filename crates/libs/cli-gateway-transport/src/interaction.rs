use gateway_interaction::{PendingPermissionReplyDto, PendingPermissionRequestDto};
use question_types as question;
use todo_types::Todo;

use super::gateway::{GatewayUiRuntime, block_on_gateway};

#[derive(Debug, Clone)]
pub struct InteractionSnapshot {
    pub session_id: String,
    pub permissions: Vec<PendingPermissionRequestDto>,
    pub questions: Vec<question::Request>,
    pub todos: Vec<Todo>,
}

impl GatewayUiRuntime {
    pub(crate) async fn interaction_snapshot(
        &self,
        session_id: Option<&str>,
    ) -> Result<InteractionSnapshot, String> {
        let session_id = self.resolve_session_id(session_id)?.to_string();
        let directory = self.directory_value();
        let permissions = gateway_interaction::GatewayInteractionClient::new(self
            .client().transport().clone()).permission_list(directory.as_deref())
            .await?
            .into_iter()
            .filter(|request| request.session_id == session_id)
            .collect();
        let questions = gateway_interaction::GatewayInteractionClient::new(self
            .client().transport().clone()).question_list()
            .await?
            .into_iter()
            .filter(|request| request.session_id == session_id)
            .collect();
        let todos =
            gateway_session::GatewaySessionClient::new(self.client().transport().clone()).session_todo_get(session_id.as_str(), directory.as_deref()).await?;
        Ok(InteractionSnapshot { session_id, permissions, questions, todos })
    }

    pub fn interaction_snapshot_blocking(
        &self,
        session_id: Option<&str>,
    ) -> Result<InteractionSnapshot, String> {
        block_on_gateway(self.interaction_snapshot(session_id))
    }

    pub(crate) async fn permission_reply(
        &self,
        request_id: &str,
        reply: PendingPermissionReplyDto,
        message: Option<String>,
    ) -> Result<(), String> {
        let directory = self.directory_value();
        if gateway_interaction::GatewayInteractionClient::new(self.client().transport().clone()).permission_reply(request_id, reply, directory.as_deref(), message).await? {
            Ok(())
        } else {
            Err(format!("gateway did not resolve permission request {request_id}"))
        }
    }

    pub fn permission_reply_blocking(
        &self,
        request_id: &str,
        reply: PendingPermissionReplyDto,
        message: Option<String>,
    ) -> Result<(), String> {
        block_on_gateway(self.permission_reply(request_id, reply, message))
    }

    pub(crate) async fn question_reply(
        &self,
        request_id: &str,
        answers: Vec<Vec<String>>,
    ) -> Result<(), String> {
        if gateway_interaction::GatewayInteractionClient::new(self.client().transport().clone()).question_reply(request_id, answers).await? {
            Ok(())
        } else {
            Err(format!("gateway did not resolve question request {request_id}"))
        }
    }

    pub fn question_reply_blocking(
        &self,
        request_id: &str,
        answers: Vec<Vec<String>>,
    ) -> Result<(), String> {
        block_on_gateway(self.question_reply(request_id, answers))
    }

    pub(crate) async fn question_reject(&self, request_id: &str) -> Result<(), String> {
        if gateway_interaction::GatewayInteractionClient::new(self.client().transport().clone()).question_reject(request_id).await? {
            Ok(())
        } else {
            Err(format!("gateway did not reject question request {request_id}"))
        }
    }

    pub fn question_reject_blocking(&self, request_id: &str) -> Result<(), String> {
        block_on_gateway(self.question_reject(request_id))
    }
}

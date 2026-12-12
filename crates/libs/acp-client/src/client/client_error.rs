use super::*;

pub(super) fn map_client_error(
    err: Box<dyn StdError + Send + Sync + 'static>,
    permission_stats: &Arc<Mutex<PermissionStats>>,
) -> acp::Error {
    if err.is::<crate::errors::PermissionDeniedError>() {
        permission_stats.lock().denied += 1;
    } else if err.is::<crate::errors::PermissionPromptUnavailableError>() {
        permission_stats.lock().cancelled += 1;
    }
    acp::Error::internal_error().data(err.to_string())
}

pub(super) fn cancelled_permission_response() -> acp::RequestPermissionResponse {
    serde_json::from_value(serde_json::json!({
        "outcome": {
            "outcome": "cancelled"
        }
    }))
    .expect("valid ACP permission cancellation response")
}

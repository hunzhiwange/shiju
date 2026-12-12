pub use vw_api_session::session::{
    GatewaySessionCreateBody, GatewaySessionDiffQuery, GatewaySessionForkBody,
    GatewaySessionForkTarget, GatewaySessionMessageDeltaResponse, GatewaySessionMessageListQuery,
    GatewaySessionMessagePage, GatewaySessionMessagePageQuery, GatewaySessionPatchBody,
    GatewaySessionPatchTime, GatewaySessionResetBody, GatewaySessionScopeBody,
    GatewaySessionSummarizeBody, GatewaySessionTitleGenerateBody,
    GatewaySessionTitleGenerateResponse, GatewaySessionTodoItem, GatewaySessionTodoPutBody,
    GatewaySessionUiSummary, GatewaySubagentStatus, GatewaySubagentSummary,
    SessionMessagePageDirection,
};

#[deprecated(note = "use GatewaySessionCreateBody")]
pub type SessionCreateBody = GatewaySessionCreateBody;
#[deprecated(note = "use GatewaySessionDiffQuery")]
pub type SessionDiffQuery = GatewaySessionDiffQuery;
#[deprecated(note = "use GatewaySessionForkBody")]
pub type SessionForkBody = GatewaySessionForkBody;
#[deprecated(note = "use GatewaySessionMessageListQuery")]
pub type SessionMessageListQuery = GatewaySessionMessageListQuery;
#[deprecated(note = "use GatewaySessionPatchBody")]
pub type SessionPatchBody = GatewaySessionPatchBody;
#[deprecated(note = "use GatewaySessionPatchTime")]
pub type SessionPatchTime = GatewaySessionPatchTime;
#[deprecated(note = "use GatewaySessionResetBody")]
pub type SessionResetBody = GatewaySessionResetBody;
#[deprecated(note = "use GatewaySessionTodoItem")]
pub type SessionTodoItem = GatewaySessionTodoItem;
#[deprecated(note = "use GatewaySessionSummarizeBody")]
pub type SessionSummarizeBody = GatewaySessionSummarizeBody;
#[deprecated(note = "use GatewaySessionTodoPutBody")]
pub type SessionTodoPutBody = GatewaySessionTodoPutBody;

#[cfg(test)]
#[path = "session_tests.rs"]
mod session_tests;

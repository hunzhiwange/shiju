mod client;
pub use vw_api_types::cli_workbench;
#[cfg(not(target_arch = "wasm32"))]
pub use client::media_api as media;
pub use client::project_profile_api;
mod endpoint;
mod http;
mod session;
mod stream;

#[cfg(test)]
mod tests;

pub use client::ComputerControlApiError;
pub use client::SessionUiLoadResult;
#[cfg(not(target_arch = "wasm32"))]
pub use client::{
    AgentAppsAuthBinding, AgentAppsAuthCredentials, AgentAppsAuthError, AgentAppsAuthFlowError,
    AgentAppsAuthLogout, AgentAppsAuthReadError,
};
pub use client::{
    AgentAppsLifecycleError, AgentAppsReadError, AgentAppsSettingsError, GatewayClient,
};
#[cfg(not(target_arch = "wasm32"))]
pub use client::{
    AppsUsageCredentialRefs, AppsUsageDisplay, AppsUsageOperation, AppsUsageOperationItem,
    AppsUsageReadError, AppsUsageScriptTrial, AppsUsageSettings, AppsUsageSigningCredentialRefs,
    AppsUsageTemplate, AppsUsageWriteError, GatewayChatWebSocket,
};
pub use client::{ChannelQrFetchResponseDto, ChannelQrStatusDto, ChannelQrStatusResponseDto};
pub use client::{
    CronAddRequest, CronHistoryResponse, CronHistoryRunDto, CronJobDto, CronPreviewRequest,
    CronPreviewResponse, CronRunDto, CronUpdateRequest,
};
pub use client::{
    DesktopPluginCapabilitiesDto, DesktopPluginCatalogEntryDto, DesktopPluginDependencyDto,
    DesktopPluginDetailDto, DesktopPluginPathDto, DesktopPluginPreviewDto, DesktopPluginSourceDto,
    DesktopServiceCommand, DesktopSkillCatalogEntryDto, DesktopSkillDetailDto, DesktopSkillPathDto,
    ExternalAppsStateDto, HookAuditEntryDto, HookCatalogEntryDto, HookMutationRequestDto,
    HookMutationResponseDto, PendingPermissionReplyDto, PendingPermissionRequestDto,
    PendingPermissionToolDto, PtyCreateRequest, PtyInfoDto, PtySizeDto, PtyStatusDto,
    PtyUpdateRequest,
};
pub use client::{GatewayAgentRequest, GatewayAgentResponse, GatewayChatWebSocketEvent};
pub use client::{
    GatewayWorkflowDefaultStreamRequest, GatewayWorkflowResponseMode, GatewayWorkflowRunOutcome,
    GatewayWorkflowStreamError, GatewayWorkflowStreamEvent, GatewayWorkflowStreamRequest,
};
pub use client::{
    ProviderConnectRequest, ProviderConnectResult, ProviderConnectionChallenge,
    ProviderConnectionFlow, ProviderConnectionKind, ProviderConnectionMethod,
    ProviderConnectionSummary, ProviderListResponse,
};
#[cfg(not(target_arch = "wasm32"))]
pub use client::{PtyConnection, PtyWebSocketEvent};
pub use client::{
    SHIJU_CREDENTIAL_HEADER, ShijuAccountDepartmentDto, ShijuAccountMeDto,
    ShijuAccountPasswordUpdateRequest, ShijuAccountProfileDto, ShijuAccountRoleDto,
    ShijuAccountUpdateRequest, ShijuAccountUpdateResponseDto, ShijuCredential,
    ShijuLoginChallengeDto, ShijuLoginPollDto, ShijuModelTokenDto, ShijuMonthlyQuotaDto,
};
pub use client::{
    ShijuAppApiKeyBindingDto, ShijuAppApiKeyBindingSaveRequest, ShijuAppCatalogDto,
    ShijuAppLaunchDto, ShijuAppListDto, ShijuAppPersonalApiKeyBindingDto, ShijuCatalogAppDto,
    ShijuIamApiKeyDto, ShijuIamApiKeyListDto, ShijuInstalledAppDto,
};
pub use client::{
    ShijuInstalledSkillDto, ShijuMaintainedSkillQuery, ShijuMarketplaceSkillDto,
    ShijuSkillCursorPageDto, ShijuSkillDetailDto, ShijuSkillPageDto, ShijuSkillReadmeDto,
    ShijuSkillScanResultDto, ShijuSkillSearchQuery, ShijuSkillTagCatalogDto, ShijuSkillTagDto,
    ShijuSkillVersionContentDto, ShijuSkillVersionDto, ShijuSkillVisibilityDto,
    ShijuSkillVisibilityScopeDto, ShijuSystemSkillDto, ShijuSystemSkillQuery, ShijuTenantSkillDto,
};
pub use client::{
    SkillMarketCategoryDto, SkillMarketCoordinateDto, SkillMarketEnvelope,
    SkillMarketInstallScopeDto, SkillMarketInstallSelectionDto, SkillMarketInstallTargetDto,
    SkillMarketSecurityDto, SkillMarketSkillDetailDto, SkillMarketSkillDto,
    SkillMarketSkillFileDto, SkillMarketSkillLocatorDto, SkillMarketSkillPageDto,
    SkillMarketSkillQuery, SkillMarketSkillSetDetailDto, SkillMarketSkillSetDto,
    SkillMarketSkillSetPageDto, SkillMarketSort, SkillMarketSourceDto,
};
pub use endpoint::{GatewayAuth, GatewayEndpoint};
pub use http::is_gateway_unavailable_error;
pub use session::{
    GatewaySessionCreateBody, GatewaySessionDiffQuery, GatewaySessionForkBody,
    GatewaySessionForkTarget, GatewaySessionMessageDeltaResponse, GatewaySessionMessageListQuery,
    GatewaySessionMessagePage, GatewaySessionMessagePageQuery, GatewaySessionPatchBody,
    GatewaySessionPatchTime, GatewaySessionResetBody, GatewaySessionScopeBody,
    GatewaySessionSummarizeBody, GatewaySessionTitleGenerateBody,
    GatewaySessionTitleGenerateResponse, GatewaySessionTodoItem, GatewaySessionTodoPutBody,
    GatewaySessionUiSummary, GatewaySubagentStatus, GatewaySubagentSummary,
    SessionMessagePageDirection,
};
#[allow(deprecated)]
pub use session::{
    SessionCreateBody, SessionDiffQuery, SessionForkBody, SessionMessageListQuery,
    SessionPatchBody, SessionPatchTime, SessionResetBody, SessionSummarizeBody, SessionTodoItem,
    SessionTodoPutBody,
};
#[allow(deprecated)]
pub use stream::{ChatStreamEvent, ChatStreamRequest};
pub use stream::{
    GatewayChatStepFinishEvent, GatewayChatStepStartEvent, GatewayChatStreamEvent,
    GatewayChatStreamRequest, GatewayChatToolEvent, GatewayChatToolEventKind,
    GatewayChatToolStatus, GatewayChatUsage, GatewayJsonSseEvent, GatewayModelRecoveryEvent,
    GatewayModelRecoveryPhase, GatewayStreamAttemptResult, GatewayStreamEvent, GatewayStreamResume,
    GatewayTypedChatStreamEvent, LAST_EVENT_ID_HEADER, STREAM_REQUEST_ID_HEADER,
    normalize_chat_stream_event, normalize_chat_tool_event,
};
pub use vw_api_types;
#[cfg(not(target_arch = "wasm32"))]
pub use vw_api_app_auth::{
    AuthErrorCode, AuthFlow, AuthFlowId, AuthLoginMethod, AuthPasteRequest, AuthRegion,
    AuthService, AuthStartRequest, AuthStartResponse,
};
pub use vw_api_knowledge::{
    KnowledgeCapabilitiesDto, KnowledgeChunkDto, KnowledgeChunkType, KnowledgeChunkingMode,
    KnowledgeDatasetCreateRequest, KnowledgeDatasetDto, KnowledgeDocumentCreateRequest,
    KnowledgeDocumentDto, KnowledgeDocumentImportLimitsDto, KnowledgeDocumentImportQueuedResponse,
    KnowledgeDocumentImportRequest, KnowledgeDocumentImportResponse,
    KnowledgeDocumentImportTypeDto, KnowledgeDocumentReindexRequest, KnowledgeDocumentStatus,
    KnowledgeEmbeddingPresetDto, KnowledgeEmbeddingStatusDto, KnowledgeEmbeddingTestRequest,
    KnowledgeEmbeddingTestResponse, KnowledgeImportSupportDto, KnowledgeIndexJobDto,
    KnowledgeIndexJobStatus, KnowledgeIndexingMode, KnowledgeMatchType, KnowledgeRetrievalMode,
    KnowledgeRetrieveRequest, KnowledgeRetrieveResponse, KnowledgeRuntimeStatus,
};
pub use vw_api_project::{
    ListProjectChangeRecordsRequest, ListProjectChangeRecordsResponse, ProjectChangeRecordDto,
};
pub use vw_api_workflow::{
    WorkflowNodeRunDto, WorkflowNodeRunStatus, WorkflowRecord, WorkflowRecordDeleteResponse,
    WorkflowRecordSummary, WorkflowRecordUpsertBody, WorkflowRunRequest, WorkflowRunResponse,
    WorkflowRunStatus,
};

pub use client::{
    ShijuConnector, ShijuConnectorAuthorizationStatus, ShijuConnectorAuthorizeRequest,
    ShijuConnectorBinding, ShijuConnectorCatalogEntry, ShijuConnectorCatalogScope,
    ShijuConnectorChallenge, ShijuConnectorPoll, ShijuConnectorPollRequest, ShijuConnectorSaveRequest,
    ShijuConnectorVariable,
};

pub use client::{
    ShijuKnowledgeBaseDto, ShijuKnowledgeDocumentDto, ShijuKnowledgePageDto,
    ShijuKnowledgePageQuery, ShijuKnowledgeReadDto, ShijuKnowledgeReadRequest,
    ShijuKnowledgeRecordDto, ShijuKnowledgeSearchDto, ShijuKnowledgeSearchRequest,
};

#[cfg(not(target_arch = "wasm32"))]
pub use client::VoiceApiError;

#[cfg(not(target_arch = "wasm32"))]
pub use gateway_voice::VoiceStream;

pub use client::AggregationOmoError;

pub use client::AggregationApiError;

pub use client::{HermesMemoryError, HermesMemoryScope};

pub use client::{OpenClawSettingsError, OpenClawSettingsScope};

#[cfg(not(target_arch = "wasm32"))]
pub use client::ExternalSessionStream;

pub use client::{UsageSourceSettings, UsageSourceSettingsState, UsageSettingsSaved, UsageJobSnapshot, UsageLastScan, UsageCacheRevision, UsageRevisionEvent, UsageScanError};

pub use client::{UsageReadError, UsageSummary};

pub use gateway_task_lifecycle::GatewayTaskLifecycleClient;

pub use gateway_task_pool::GatewayTaskPoolClient;

pub use gateway_cron::GatewayCronClient;

#[cfg(not(target_arch = "wasm32"))]
pub use gateway_host_tools::GatewayHostToolsClient;

pub use gateway_computer_control::GatewayComputerControlClient;

pub use gateway_desktop_settings::{AcpInstallConsent, AcpInstallTerms, AcpInstallInstructions};

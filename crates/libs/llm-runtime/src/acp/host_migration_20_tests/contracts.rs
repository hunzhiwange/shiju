use std::sync::Arc;

use super::super::cache::CachedAcpClient;
use super::super::options::AcpReplayStrategy;
use super::super::session::CachedAcpClientEntry;
use super::super::*;
use super::ParsedAcpOptions;
use acp_client::AcpClient;
use acp_types::AcpJsonRpcMessage;
use message_types as message;
use parking_lot::Mutex;
use tokio::sync::mpsc;

fn unknown_error(message: &str) -> Error {
    Error::Api(message::AssistantError::Unknown { message: message.to_string() })
}

fn api_error(message: &str) -> Error {
    Error::Api(message::AssistantError::APIError {
        message: message.to_string(),
        status_code: Some(409),
        is_retryable: false,
        response_headers: None,
        response_body: None,
        metadata: None,
    })
}

fn cached_client(
    client: Arc<AcpClient>,
    output_tx: Option<mpsc::UnboundedSender<AcpJsonRpcMessage>>,
) -> Arc<CachedAcpClient> {
    Arc::new(CachedAcpClient {
        validate_skill_view: None,
        worktree_use: Default::default(),
        permission_confirmation: Default::default(),
        tenant: vw_api_transport::TenantScope::default(),
        runtime_identity: None,
        client,
        prompt_lock: Arc::new(tokio::sync::Mutex::new(())),
        output_tx: Arc::new(Mutex::new(output_tx)),
        launch_profile: None,
        resolved_acp_cfg: None,
        session_model_lease_key: None,
        last_used_at: Mutex::new(web_time::Instant::now()),
        idle_ttl: None,
        use_generation: std::sync::atomic::AtomicU64::new(0),
    })
}

#[test]
fn to_api_error_wraps_display_text_with_acp_prefix() {
    let err = to_api_error("agent failed");

    match err {
        Error::Api(message::AssistantError::Unknown { message }) => {
            assert_eq!(message, "acp: agent failed");
        }
        other => panic!("unexpected error: {other:?}"),
    }
}

#[test]
fn acp_session_changed_message_detection_is_case_insensitive_and_requires_exact_marker() {
    assert!(is_acp_session_changed_message("ACP SESSION CHANGED: old -> new"));
    assert!(is_acp_session_changed_message("prefix acp session changed: details"));
    assert!(!is_acp_session_changed_message("acp session changed"));
    assert!(!is_acp_session_changed_message("acp session changed : details"));
    assert!(!is_acp_session_changed_message("session changed without acp marker"));
}

#[test]
fn acp_option_error_formats_as_api_unknown_error() {
    let err = acp_option_error("bad value");

    match err {
        Error::Api(message::AssistantError::Unknown { message }) => {
            assert_eq!(message, "acp option error: bad value");
        }
        other => panic!("unexpected error: {other:?}"),
    }
}

#[test]
fn is_acp_session_changed_error_checks_only_known_api_error_variants() {
    assert!(is_acp_session_changed_error(&unknown_error("acp session changed: one")));
    assert!(is_acp_session_changed_error(&api_error("acp session changed: two")));
    assert!(!is_acp_session_changed_error(&unknown_error("other error")));
    assert!(!is_acp_session_changed_error(&api_error("other error")));
    assert!(!is_acp_session_changed_error(&Error::Aborted));
}

#[test]
fn parsed_acp_options_default_keeps_every_optional_field_empty() {
    let parsed = ParsedAcpOptions::default();

    assert_eq!(parsed.permission_mode, None);
    assert_eq!(parsed.non_interactive_permissions, None);
    assert_eq!(parsed.auth_policy, None);
    assert_eq!(parsed.session_mode, None);
    assert_eq!(parsed.session_options, None);
    assert!(parsed.session_config_options.is_empty());
}

#[test]
fn acp_replay_strategy_values_are_distinct() {
    assert_ne!(AcpReplayStrategy::Discard, AcpReplayStrategy::Full);
    assert_ne!(AcpReplayStrategy::Summary, AcpReplayStrategy::Recent);
}

#[test]
fn cached_acp_client_stores_client_lock_and_forwards_output() {
    let (tx, mut rx) = mpsc::unbounded_channel();
    let client = Arc::new(AcpClient::new(
        "unit",
        acp_types::AcpAgentConfig {
            command: "unit-agent".to_string(),
            args: Vec::new(),
            env: Default::default(),
        },
    ));
    let cached = cached_client(client.clone(), Some(tx));

    assert!(Arc::ptr_eq(&cached.client, &client));
    assert!(cached.prompt_lock.try_lock().is_ok());
    assert!(cached.output_tx.lock().as_ref().is_some());

    let message: AcpJsonRpcMessage = serde_json::from_value(serde_json::json!({
        "jsonrpc": "2.0",
        "method": "session/update",
        "params": { "text": "hello" }
    }))
    .expect("json-rpc notification should deserialize");
    cached
        .output_tx
        .lock()
        .as_ref()
        .expect("sender should be present")
        .send(message)
        .expect("message should send");
    assert!(rx.try_recv().is_ok());
}

#[test]
fn cached_acp_client_entry_keeps_key_and_shared_client() {
    let client = Arc::new(AcpClient::new(
        "unit",
        acp_types::AcpAgentConfig {
            command: "unit-agent".to_string(),
            args: Vec::new(),
            env: Default::default(),
        },
    ));
    let cached = cached_client(client, None);
    let entry = CachedAcpClientEntry {
        request_owned: false,
        key: "unit-key".to_string(),
        client: cached.clone(),
    };

    assert_eq!(entry.key, "unit-key");
    assert!(Arc::ptr_eq(&entry.client, &cached));
}

#[test]
fn cached_acp_client_lease_tracks_generation_and_idle_ttl() {
    let client = Arc::new(AcpClient::new(
        "unit",
        acp_types::AcpAgentConfig {
            command: "unit-agent".to_string(),
            args: Vec::new(),
            env: Default::default(),
        },
    ));
    let active = CachedAcpClient {
        validate_skill_view: None,
        worktree_use: Default::default(),
        permission_confirmation: Default::default(),
        tenant: vw_api_transport::TenantScope::default(),
        runtime_identity: Some("session-1".to_string()),
        client: Arc::clone(&client),
        prompt_lock: Arc::new(tokio::sync::Mutex::new(())),
        output_tx: Arc::new(Mutex::new(None)),
        launch_profile: None,
        resolved_acp_cfg: None,
        session_model_lease_key: Some("lease-key".to_string()),
        last_used_at: Mutex::new(web_time::Instant::now()),
        idle_ttl: Some(std::time::Duration::from_secs(60)),
        use_generation: std::sync::atomic::AtomicU64::new(0),
    };
    assert!(!active.is_session_model_leased(), "lease requires both lease key and launch profile");
    assert_eq!(active.idle_ttl(), Some(std::time::Duration::from_secs(60)));
    assert!(!active.is_idle_expired());
    assert!(active.is_lease_valid());
    assert_eq!(active.use_generation(), 0);
    assert_eq!(active.touch(), 1);
    assert_eq!(active.touch(), 2);
    assert_eq!(active.use_generation(), 2);

    let expired = CachedAcpClient {
        validate_skill_view: None,
        worktree_use: Default::default(),
        permission_confirmation: Default::default(),
        tenant: vw_api_transport::TenantScope::default(),
        runtime_identity: None,
        client,
        prompt_lock: Arc::new(tokio::sync::Mutex::new(())),
        output_tx: Arc::new(Mutex::new(None)),
        launch_profile: None,
        resolved_acp_cfg: None,
        session_model_lease_key: Some("lease-expired".to_string()),
        last_used_at: Mutex::new(web_time::Instant::now()),
        idle_ttl: Some(std::time::Duration::ZERO),
        use_generation: std::sync::atomic::AtomicU64::new(0),
    };
    assert!(expired.is_idle_expired());
    assert!(!expired.is_lease_valid());
}

#[cfg(unix)]
#[test]
fn cached_acp_client_lease_invalidates_immediately_when_binding_revoked() {
    use super::super::model_source::profile::AcpLaunchProfile;
    use model_transport::RelayIdentity;

    let acp_cfg = agent_config::schema::AcpAgentConfig {
        command: "unit-agent".to_string(),
        args: Vec::new(),
        env: Default::default(),
    };
    let identity = RelayIdentity {
        tenant: vw_api_transport::TenantScope::default(),
        project: "project-1".to_string(),
        session: "session-1".to_string(),
        provider: "openai".to_string(),
        model: "gpt-5".to_string(),
        generation: 1,
    };
    let profile = Arc::new(AcpLaunchProfile::new(&acp_cfg, identity).expect("launch profile"));
    let client = Arc::new(AcpClient::new(
        "unit",
        acp_types::AcpAgentConfig {
            command: "unit-agent".to_string(),
            args: Vec::new(),
            env: Default::default(),
        },
    ));
    let leased = CachedAcpClient {
        validate_skill_view: None,
        worktree_use: Default::default(),
        permission_confirmation: Default::default(),
        tenant: vw_api_transport::TenantScope::default(),
        runtime_identity: Some("session-1".to_string()),
        client,
        prompt_lock: Arc::new(tokio::sync::Mutex::new(())),
        output_tx: Arc::new(Mutex::new(None)),
        launch_profile: Some(Arc::clone(&profile)),
        resolved_acp_cfg: Some(acp_cfg),
        session_model_lease_key: Some("lease-key".to_string()),
        last_used_at: Mutex::new(web_time::Instant::now()),
        idle_ttl: Some(super::super::cache::DEFAULT_SESSION_MODEL_IDLE_TTL),
        use_generation: std::sync::atomic::AtomicU64::new(0),
    };

    assert!(leased.is_session_model_leased());
    assert!(leased.is_lease_valid());

    profile.binding.revoke();
    assert!(!leased.is_lease_valid(), "revoked relay binding must immediately invalidate lease");
}

#[test]
fn turn_stream_cache_hits_on_matching_key_and_misses_on_revision_or_model_change() {
    use crate::prompt::{ResolvedStreamContext, TurnStreamCache, acp_route_model};

    let cache = TurnStreamCache::default();
    let model = acp_route_model(&serde_json::json!({ "acp_agent": "codex" }));
    let provider_info = crate::stream::acp_route_provider_info();
    let config = Arc::new(agent_config::runtime::Config::default());

    cache.store(
        10,
        "openai".to_string(),
        "gpt-5".to_string(),
        None,
        false,
        ResolvedStreamContext {
            model,
            provider_info,
            auth_info: None,
            config: Arc::clone(&config),
        },
    );

    let hit = cache
        .get_if_matching(10, "openai", "gpt-5", None, false)
        .expect("matching tuple should hit turn stream cache");
    assert!(Arc::ptr_eq(&hit.config, &config));
    assert!(cache.get_if_matching(11, "openai", "gpt-5", None, false).is_none());
    assert!(cache.get_if_matching(10, "openai", "gpt-4", None, false).is_none());
    assert!(cache.get_if_matching(10, "openai", "gpt-5", None, true).is_none());
}

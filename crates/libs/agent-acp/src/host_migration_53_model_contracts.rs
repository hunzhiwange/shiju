//! 通过原生配置和运行时请求验证模型选择与会话隔离。

use crate::protocol::{VibeWindowBackend, Host};
use agent_client_protocol::SessionModelState;
use serde_json::json;
use acp_server::server::{BackendEvent, BackendPrompt, SessionBackend};
use vw_api_transport::id::TenantScope;

#[async_trait::async_trait]
pub trait ModelPorts {
    type Host: Host + Default;
    async fn save_fixture(tenant: &TenantScope, provider: serde_json::Value);
    async fn prompt_selected(backend: &VibeWindowBackend<Self::Host>, id: &str) -> BackendPrompt;
}

fn ids(state: &SessionModelState) -> Vec<&str> {
    state.available_models.iter().map(|model| model.model_id.0.as_ref()).collect()
}

pub async fn model_selection_reaches_runtime_and_preserves_other_sessions<P: ModelPorts>() {
    let root = tempfile::tempdir().unwrap();
    let tenant = TenantScope::new("acp-model-platform", "acp-model-company").unwrap();
    P::save_fixture(&tenant,
        json!({
            "name": "Fixture",
            "models": {
                "second": {"name": "Second", "status": "active"},
                "first": {"name": "First", "status": "active"},
                "disabled": {"status": "disabled"}
            }
        }),
    ).await;
    let backend = VibeWindowBackend::<P::Host>::new(tenant.clone());
    let first = backend.create_session(root.path().into()).await.unwrap();
    let second = backend.create_session(root.path().into()).await.unwrap();
    let models = backend.session_models(&first.id).await.unwrap().unwrap();
    let fixture_ids =
        ids(&models).into_iter().filter(|id| id.starts_with("fixture/")).collect::<Vec<_>>();
    assert_eq!(fixture_ids, ["fixture/first", "fixture/second"]);
    assert!(!ids(&models).contains(&"auto"));
    let default_model = models.current_model_id.0.to_string();
    assert!(ids(&models).contains(&default_model.as_str()));
    backend.set_session_model(&first.id, "fixture/second").await.unwrap();
    for invalid in ["", "auto", "second", "fixture/disabled", "fixture/missing"] {
        assert!(backend.set_session_model(&first.id, invalid).await.is_err());
    }
    assert_eq!(
        backend.session_models(&second.id).await.unwrap().unwrap().current_model_id.0.as_ref(),
        default_model
    );
    backend.load_session(&first.id, root.path().into()).await.unwrap();
    let mut turn = P::prompt_selected(&backend, &first.id).await;
    let terminal = tokio::time::timeout(std::time::Duration::from_secs(5), turn.events.recv())
        .await
        .unwrap()
        .unwrap();
    assert!(matches!(terminal, BackendEvent::Terminal(_)), "{terminal:?}");
    let reconnected = VibeWindowBackend::<P::Host>::new(tenant);
    reconnected.load_session(&first.id, root.path().into()).await.unwrap();
    assert_eq!(
        reconnected.session_models(&first.id).await.unwrap().unwrap().current_model_id.0.as_ref(),
        "fixture/second"
    );
    backend.set_session_model(&first.id, &default_model).await.unwrap();
    assert_eq!(
        backend.session_models(&first.id).await.unwrap().unwrap().current_model_id.0.as_ref(),
        default_model
    );
    let other =
        VibeWindowBackend::<P::Host>::new(TenantScope::new("acp-model-platform", "other-company").unwrap());
    assert!(other.set_session_model(&first.id, "fixture/first").await.is_err());
    let foreign_session = other.create_session(root.path().into()).await.unwrap();
    let foreign_models = other.session_models(&foreign_session.id).await.unwrap().unwrap();
    assert!(!ids(&foreign_models).iter().any(|id| id.starts_with("fixture/")));
}

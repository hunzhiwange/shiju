use super::*;

struct NoUpstream;
#[async_trait::async_trait]
impl RelayBackend for NoUpstream {
    async fn execute(
        &self,
        _: &RelayIdentity,
        _: RelayRequest,
        _: CancellationToken,
    ) -> Result<Response, StatusCode> {
        panic!("rejected model requests must not reach upstream")
    }
}
#[async_trait::async_trait]
impl RelayHost for NoUpstream {
    fn usage(
        &self,
        _: &RelayIdentity,
        _: GenerationProtocol,
    ) -> anyhow::Result<agent_usage::relay::RequestUsage> {
        anyhow::bail!("usage unavailable in boundary test")
    }
    fn error(&self, _: GenerationProtocol, status: StatusCode) -> Response {
        status.into_response()
    }
    async fn control(&self, _: &RelayIdentity, _: &str, _: &Value) -> Result<Response, StatusCode> {
        panic!("Stakpak model extension has no control routes")
    }
}
fn binding(session: &str) -> Arc<RelayBinding> {
    RelayBinding::new(
        RelayIdentity {
            tenant: Default::default(),
            project: "project".into(),
            session: session.into(),
            provider: "provider".into(),
            model: "provider/model".into(),
            generation: 1,
        },
        Duration::from_secs(60),
    )
    .unwrap()
}
fn relay(binding: Arc<RelayBinding>) -> StakpakStdioRelay {
    StakpakStdioRelay::new_mimo(binding, Arc::new(NoUpstream), Arc::new(NoUpstream)).unwrap()
}

#[tokio::test]
async fn windows_mimo_relay_requires_its_own_active_binding() {
    assert!(StakpakStdioRelay::new_mimo(binding("session:stakpak"), Arc::new(NoUpstream), Arc::new(NoUpstream)).is_err());
    let binding = binding("session:mimo-code");
    let mut relay = relay(binding.clone());
    binding.revoke();
    assert_eq!(relay.request(json!({"op":"open","request":{"stream":true}})).await.unwrap_err(), StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn windows_mimo_relay_rejects_host_target_overrides_and_unopened_streams() {
    let mut relay = relay(binding("session:mimo-code"));
    for params in [
        json!({"op":"open","url":"http://other.invalid","request":{"stream":true}}),
        json!({"op":"open","request":{"stream":false}}),
        json!({"op":"fs/read","path":"C:/other"}),
    ] {
        assert_eq!(relay.request(params).await.unwrap_err(), StatusCode::BAD_REQUEST);
    }
    assert_eq!(relay.request(json!({"op":"read","stream":1})).await.unwrap_err(), StatusCode::CONFLICT);
}

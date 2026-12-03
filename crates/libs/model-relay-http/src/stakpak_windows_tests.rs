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
    StakpakStdioRelay::new(binding, Arc::new(NoUpstream), Arc::new(NoUpstream)).unwrap()
}

#[tokio::test]
async fn windows_stakpak_model_private_extension_rejects_overrides_and_revocation() {
    assert!(
        StakpakStdioRelay::new(
            binding("session:codex"),
            Arc::new(NoUpstream),
            Arc::new(NoUpstream)
        )
        .is_err()
    );
    let binding = binding("session:stakpak");
    let mut relay = relay(binding.clone());
    for params in [
        json!({"op":"open","request":{"model":"provider/model","stream":false}}),
        json!({"op":"open","request":{},"url":"https://untrusted.invalid"}),
        json!({"op":"read","stream":1}),
        json!({"op":"other"}),
    ] {
        assert!(relay.request(params).await.is_err());
    }
    // Production usage collection is mandatory even for in-memory stdio.
    assert_eq!(relay.request(json!({"op":"open","request":{"model":"provider/model","stream":true,"messages":[]}})).await.unwrap_err(), StatusCode::SERVICE_UNAVAILABLE);
    binding.revoke();
    assert_eq!(relay.request(json!({"op":"cancel"})).await.unwrap_err(), StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn windows_stakpak_model_stream_keeps_arbitrary_utf8_and_tool_id_bytes() {
    let mut relay = relay(binding("session:stakpak"));
    let body = format!(
        "data: {{\"id\":\"工具-call-17\",\"delta\":\"{}\"}}\n\ndata: [DONE]\n\n",
        "x".repeat(CHUNK_LIMIT * 2)
    );
    let expected = body.as_bytes().to_vec();
    relay.active = Some(Active {
        id: 5,
        remainder: Bytes::new(),
        stream: Box::pin(Body::from(body).into_data_stream()),
    });
    assert_eq!(
        relay.request(json!({"op":"read","stream":4})).await.unwrap_err(),
        StatusCode::CONFLICT
    );
    let mut collected = Vec::new();
    loop {
        let value = relay.request(json!({"op":"read","stream":5})).await.unwrap();
        if value["eof"] == true {
            break;
        }
        let bytes: Vec<u8> = serde_json::from_value(value["data"].clone()).unwrap();
        assert!(bytes.len() <= CHUNK_LIMIT);
        collected.extend(bytes);
    }
    assert_eq!(collected, expected);
    assert!(relay.active.is_none());
}

#[tokio::test]
async fn windows_stakpak_model_cancel_reclaims_the_active_response() {
    struct OnDrop(Arc<std::sync::atomic::AtomicBool>);
    impl Drop for OnDrop {
        fn drop(&mut self) {
            self.0.store(true, std::sync::atomic::Ordering::SeqCst);
        }
    }
    let dropped = Arc::new(std::sync::atomic::AtomicBool::new(false));
    let guard = OnDrop(dropped.clone());
    let source = futures_util::stream::unfold(guard, |guard| async move {
        std::future::pending::<()>().await;
        Some((Ok::<Bytes, std::io::Error>(Bytes::new()), guard))
    });
    let mut relay = relay(binding("session:stakpak"));
    relay.active = Some(Active {
        id: 1,
        remainder: Bytes::new(),
        stream: Box::pin(Body::from_stream(source).into_data_stream()),
    });
    assert_eq!(relay.request(json!({"op":"cancel"})).await.unwrap(), json!({"closed":true}));
    assert!(dropped.load(std::sync::atomic::Ordering::SeqCst));
    assert_eq!(
        relay.request(json!({"op":"close","stream":1})).await.unwrap_err(),
        StatusCode::CONFLICT
    );
}

struct ObservedHost(tempfile::TempDir);
struct Observer(model_protocol::stream_observer::StreamObserver);
impl agent_usage::relay::UsageStreamObserver for Observer {
    fn push(&mut self, bytes: &[u8]) -> anyhow::Result<u32> {
        self.0
            .push(bytes)
            .map(|update| update.text_events)
            .map_err(|_| anyhow::anyhow!("invalid usage stream"))
    }
    fn finish(&mut self) -> anyhow::Result<()> {
        self.0.finish().map(|_| ()).map_err(|_| anyhow::anyhow!("incomplete usage stream"))
    }
}
#[async_trait::async_trait]
impl RelayHost for ObservedHost {
    fn usage(
        &self,
        identity: &RelayIdentity,
        protocol: GenerationProtocol,
    ) -> anyhow::Result<agent_usage::relay::RequestUsage> {
        agent_usage::relay::RequestUsage::new(
            agent_usage::context::database(self.0.path())?,
            vw_api_transport::ProjectScope::new(
                identity.tenant.clone(),
                identity.project.clone().into(),
            )?,
            "test-host".into(),
            "shiju-relay".into(),
            Some(identity.provider.clone()),
            Some(identity.model.clone()),
            Some(identity.session.clone()),
            protocol,
            Box::new(Observer(model_protocol::stream_observer::StreamObserver::new(protocol))),
        )
    }
    fn error(&self, _: GenerationProtocol, status: StatusCode) -> Response {
        status.into_response()
    }
    async fn control(&self, _: &RelayIdentity, _: &str, _: &Value) -> Result<Response, StatusCode> {
        panic!("no control routes in stdio model transport")
    }
}
struct CapturedBackend(parking_lot::Mutex<Vec<Value>>);
#[async_trait::async_trait]
impl RelayBackend for CapturedBackend {
    async fn execute(
        &self,
        identity: &RelayIdentity,
        request: RelayRequest,
        _: CancellationToken,
    ) -> Result<Response, StatusCode> {
        assert_eq!(identity.session, "session:stakpak");
        assert_eq!(request.path, "/v1/chat/completions");
        self.0.lock().push(serde_json::from_slice(&request.body).unwrap());
        Ok(Response::builder().header("content-type", "text/event-stream").body(Body::from(
            concat!("data: {\"id\":\"r\",\"object\":\"chat.completion.chunk\",\"created\":0,\"model\":\"provider/model\",\"choices\":[{\"index\":0,\"delta\":{\"content\":\"hello\"},\"finish_reason\":null}]}\n\n",
                    "data: {\"id\":\"r\",\"object\":\"chat.completion.chunk\",\"created\":0,\"model\":\"provider/model\",\"choices\":[{\"index\":0,\"delta\":{},\"finish_reason\":\"stop\"}]}\n\n",
                    "data: [DONE]\n\n")
        )).unwrap())
    }
}

#[tokio::test]
async fn windows_stakpak_model_uses_production_handler_for_bound_chat_and_zero_request_denials() {
    let binding = binding("session:stakpak");
    let backend = Arc::new(CapturedBackend(parking_lot::Mutex::new(Vec::new())));
    let mut relay = StakpakStdioRelay::new(
        binding.clone(),
        backend.clone(),
        Arc::new(ObservedHost(tempfile::tempdir().unwrap())),
    )
    .unwrap();
    for body in [
        json!({"model":"wrong-model","stream":true,"messages":[]}),
        json!({"model":"provider/model","stream":true,"messages":[],"headers":{"authorization":"forbidden"}}),
    ] {
        assert!(relay.request(json!({"op":"open","request":body})).await.is_err());
    }
    assert!(backend.0.lock().is_empty());
    let request = json!({"model":"provider/model","stream":true,"messages":[{"role":"user","content":"hello"}]});
    let opened = relay.request(json!({"op":"open","request":request})).await.unwrap();
    let id = opened["stream"].as_u64().unwrap();
    assert_eq!(backend.0.lock().as_slice(), &[request]);
    let mut body = Vec::new();
    loop {
        let chunk = relay.request(json!({"op":"read","stream":id})).await.unwrap();
        if chunk["eof"] == true {
            break;
        }
        body.extend(serde_json::from_value::<Vec<u8>>(chunk["data"].clone()).unwrap());
    }
    assert!(String::from_utf8(body).unwrap().ends_with("data: [DONE]\n\n"));
    binding.revoke();
    assert_eq!(
        relay
            .request(json!({"op":"open","request":{"model":"provider/model","stream":true}}))
            .await
            .unwrap_err(),
        StatusCode::UNAUTHORIZED
    );
    assert_eq!(backend.0.lock().len(), 1);
}

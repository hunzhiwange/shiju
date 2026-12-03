//! Observe Host FS callbacks at the ACP session boundary.
use super::*;
use agent_client_protocol::{
    Agent, InitializeRequest, NewSessionRequest, PromptRequest, ProtocolVersion,
    SessionNotification, WriteTextFileRequest, WriteTextFileResponse,
};
use async_trait::async_trait;
use std::{
    path::PathBuf,
    sync::{Arc, Mutex},
};

struct Cancel;
impl BackendCancelHandle for Cancel {
    fn cancel(&self) -> bool {
        true
    }
}
struct Backend {
    denied: bool,
}
#[async_trait]
impl SessionBackend for Backend {
    async fn create_session(&self, cwd: PathBuf) -> Result<BackendSession, BackendError> {
        Ok(BackendSession { id: "owned".into(), cwd, history: vec![] })
    }
    async fn load_session(&self, _: &str, _: PathBuf) -> Result<BackendSession, BackendError> {
        unreachable!()
    }
    async fn start_prompt(
        &self,
        _: &str,
        _: Vec<PromptContent>,
    ) -> Result<BackendPrompt, BackendError> {
        let (events, receiver) = tokio::sync::mpsc::unbounded_channel();
        let (writes, requests) = tokio::sync::mpsc::unbounded_channel();
        let denied = self.denied;
        tokio::spawn(async move {
            let (response, answer) = tokio::sync::oneshot::channel();
            writes
                .send(BackendHostWrite {
                    path: "/workspace/file.txt".into(),
                    content: "replacement".into(),
                    response,
                })
                .ok()
                .unwrap();
            let result = answer.await.unwrap();
            assert_eq!(result.is_err(), denied);
            events.send(BackendEvent::Terminal(BackendTermination::EndTurn)).unwrap();
        });
        Ok(BackendPrompt::new(receiver, Arc::new(Cancel)).with_host_writes(requests))
    }
}
struct Sink {
    requests: Arc<Mutex<Vec<WriteTextFileRequest>>>,
    denied: bool,
}
#[async_trait(?Send)]
impl SessionUpdateSink for Sink {
    async fn send(&self, _: SessionNotification) -> agent_client_protocol::Result<()> {
        Ok(())
    }
    async fn write_text_file(
        &self,
        request: WriteTextFileRequest,
    ) -> agent_client_protocol::Result<WriteTextFileResponse> {
        self.requests.lock().unwrap().push(request);
        if self.denied {
            Err(agent_client_protocol::Error::invalid_params())
        } else {
            Ok(WriteTextFileResponse::new())
        }
    }
}

#[tokio::test]
async fn host_fs_callback_binds_the_owned_session_and_returns_client_denial() {
    for denied in [false, true] {
        let root = tempfile::tempdir().unwrap();
        let requests = Arc::new(Mutex::new(vec![]));
        let agent = VibeWindowAgent::with_update_sink(
            Backend { denied },
            Sink { requests: requests.clone(), denied },
        );
        agent.initialize(InitializeRequest::new(ProtocolVersion::V1)).await.unwrap();
        agent.new_session(NewSessionRequest::new(root.path())).await.unwrap();
        tokio::time::timeout(
            std::time::Duration::from_secs(2),
            agent.prompt(PromptRequest::new("owned", vec![])),
        )
        .await
        .unwrap()
        .unwrap();
        let requests = requests.lock().unwrap();
        assert_eq!(requests.len(), 1);
        assert_eq!(requests[0].session_id.to_string(), "owned");
        assert_eq!(requests[0].path, PathBuf::from("/workspace/file.txt"));
        assert_eq!(requests[0].content, "replacement");
    }
}

#[tokio::test]
async fn host_fs_default_sink_denies_callback() {
    struct DefaultSink;
    #[async_trait(?Send)]
    impl SessionUpdateSink for DefaultSink {
        async fn send(&self, _: SessionNotification) -> agent_client_protocol::Result<()> {
            Ok(())
        }
    }
    assert!(
        DefaultSink
            .write_text_file(WriteTextFileRequest::new("owned", "/workspace/file", "text"))
            .await
            .is_err()
    );
}

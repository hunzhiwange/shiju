use super::*;
use agent_client_protocol::Client as _;
use std::sync::atomic::{AtomicBool, Ordering};
use tokio::io::{AsyncReadExt, AsyncWriteExt};

fn session(ran: Arc<AtomicBool>) -> HarnLinuxSession {
    HarnLinuxSession::new(
        "vw-session-model:fixture".into(),
        Arc::new(move |_, started, revoked| {
            let ran = ran.clone();
            Box::pin(async move {
                ran.store(true, Ordering::SeqCst);
                let _ = started.send(1);
                let _ = revoked.await;
                Ok(())
            })
        }),
    )
}

#[test]
fn harn_unreviewed_session_cannot_bind_or_fall_back_to_generic_spawn() {
    let ran = Arc::new(AtomicBool::new(false));
    let client = AcpClient::new(
        "harn",
        AcpAgentConfig {
            command: "/unreviewed/harn".into(),
            env: HashMap::from([(
                "VW_ACP_LAUNCH_REFERENCE".into(),
                "vw-session-model:fixture".into(),
            )]),
            ..Default::default()
        },
    );
    assert!(client.bind_harn_linux_session(session(ran.clone())).is_err());
    assert!(!ran.load(Ordering::SeqCst));
    #[cfg(target_os = "linux")]
    assert!(client.spawn_child().is_err());
}

#[tokio::test(flavor = "current_thread")]
async fn harn_actor_lease_joins_owned_runner_cleanup() {
    tokio::task::LocalSet::new()
        .run_until(async {
            let cleaned = Arc::new(AtomicBool::new(false));
            let result = cleaned.clone();
            let session = HarnLinuxSession::new(
                "fixture".into(),
                Arc::new(move |mut io, started, revoked| {
                    let cleaned = result.clone();
                    Box::pin(async move {
                        let _ = started.send(1);
                        io.write_all(b"fixture").await?;
                        let _ = revoked.await;
                        cleaned.store(true, Ordering::SeqCst);
                        Ok(())
                    })
                }),
            );
            let (lease, mut stream) = SessionLease::start(&session).await.unwrap();
            let mut bytes = [0; 7];
            stream.read_exact(&mut bytes).await.unwrap();
            assert_eq!(&bytes, b"fixture");
            lease.close().await;
            assert!(cleaned.load(Ordering::SeqCst));
        })
        .await;
}

#[tokio::test]
async fn harn_host_reads_require_current_prompt_and_never_authorize_writes() {
    let root = tempfile::tempdir().unwrap();
    let file = root.path().join("file.txt");
    std::fs::write(&file, "fixture").unwrap();
    let client = AcpClient::new("harn", Default::default());
    *client.harn_linux.lock() = Some(session(Arc::new(AtomicBool::new(false))));
    let (events, _) = mpsc::unbounded_channel();
    let host =
        client.build_event_client(root.path(), Arc::new(Mutex::new(Some("owned".into()))), events);
    assert!(host.read_text_file(acp::ReadTextFileRequest::new("owned", &file)).await.is_err());
    let (cancel, _) = watch::channel(false);
    let (_, completed) = watch::channel(false);
    *host.active_prompt.lock() =
        Some(ActivePromptControl::new("owned".into(), cancel.clone(), completed));
    assert_eq!(
        host.read_text_file(acp::ReadTextFileRequest::new("owned", &file)).await.unwrap().content,
        "fixture"
    );
    assert!(host.read_text_file(acp::ReadTextFileRequest::new("other", &file)).await.is_err());
    assert!(
        host.write_text_file(acp::WriteTextFileRequest::new("owned", &file, "changed"))
            .await
            .is_err()
    );
    cancel.send_replace(true);
    assert!(host.read_text_file(acp::ReadTextFileRequest::new("owned", &file)).await.is_err());
    assert_eq!(std::fs::read_to_string(file).unwrap(), "fixture");
}

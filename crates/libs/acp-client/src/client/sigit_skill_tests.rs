use super::*;
use crate::client::AcpClient;
use acp::Client as _;
use std::{
    fs,
    os::unix::fs::symlink,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
};

struct Snapshot {
    root: File,
    path: PathBuf,
    revoked: AtomicBool,
}

impl SigitSkillSnapshot for Snapshot {
    fn mount_source(&self) -> io::Result<&Path> {
        if self.revoked.load(Ordering::SeqCst) {
            return Err(io::ErrorKind::PermissionDenied.into());
        }
        Ok(&self.path)
    }

    fn selected_sandbox_directories(&self) -> io::Result<Vec<PathBuf>> {
        self.mount_source()?;
        Ok(vec![Path::new(ROOT).join("chosen")])
    }

    fn resolve_read(&self, path: &Path) -> io::Result<(&File, PathBuf)> {
        self.mount_source()?;
        if !path.starts_with(Path::new(ROOT).join("chosen")) {
            return Err(io::ErrorKind::PermissionDenied.into());
        }
        Ok((&self.root, path.strip_prefix(ROOT).unwrap().to_owned()))
    }
}

#[tokio::test]
async fn sigit_skill_callback_requires_original_approval_for_one_read() {
    let directory = tempfile::tempdir().unwrap();
    fs::create_dir(directory.path().join("chosen")).unwrap();
    fs::write(directory.path().join("chosen/SKILL.md"), "selected body").unwrap();
    fs::write(directory.path().join("chosen/attachment"), "selected attachment").unwrap();
    let outside = directory.path().join("outside");
    fs::write(&outside, "outside").unwrap();
    symlink(&outside, directory.path().join("chosen/link")).unwrap();
    fs::write(directory.path().join("chosen/oversized"), vec![b'x'; LIMIT + 1]).unwrap();
    let snapshot = Arc::new(Snapshot {
        root: File::open(directory.path()).unwrap(),
        path: directory.path().into(),
        revoked: AtomicBool::new(false),
    });
    let mut config = crate::types::AcpAgentConfig::default();
    config.env.insert("VW_ACP_LAUNCH_REFERENCE".into(), "vw-session-model:abcd".into());
    let client = AcpClient::new("sigit", config)
        .with_permission_mode(PermissionMode::ApproveReads)
        .with_permission_confirmation(Arc::new(|_, _| Box::pin(async { true })))
        .with_sigit_skill_snapshot(snapshot.clone());
    let access = client.sigit_skill.as_ref().unwrap();
    assert!(access.bind_session("owned"));
    assert!(!access.bind_session("other"));
    let (events, _event_rx) = tokio::sync::mpsc::unbounded_channel();
    let (cancel_tx, _cancel_rx) = tokio::sync::watch::channel(false);
    let (_completed_tx, completed_rx) = tokio::sync::watch::channel(false);
    client.register_active_prompt("owned".into(), cancel_tx, completed_rx);
    let events = client.build_event_client(
        directory.path(),
        Arc::new(parking_lot::Mutex::new(Some("owned".into()))),
        events,
    );
    let approve = |id, title, input| {
        let request = serde_json::from_value::<acp::RequestPermissionRequest>(serde_json::json!({
            "sessionId": "owned", "toolCall": {
                "toolCallId": id, "title": title, "rawInput": input, "kind": "other"
            },
            "options": [
                {"optionId":"once", "name":"Allow", "kind":"allow_once"},
                {"optionId":"deny", "name":"Reject", "kind":"reject_once"}
            ]
        }))
        .unwrap();
        let events = &events;
        async move {
            let response = events.request_permission(request.clone()).await.unwrap();
            crate::classify_permission_decision(&request, &response)
                == crate::PermissionDecision::Approved
        }
    };
    let read = |session, path, id: &str| {
        acp::ReadTextFileRequest::new(session, path)
            .meta(acp::Meta::from_iter([("shijuCallId".into(), id.into())]))
    };
    let body = "/run/shiju/skills/chosen/SKILL.md";
    let activation = serde_json::json!({"name":"chosen"});
    assert!(events.read_text_file(read("owned", body, "call")).await.is_err());
    assert!(!approve("wrong", "skill", serde_json::json!({"name":"unselected"})).await);
    assert!(approve("call", "skill", activation.clone()).await);
    assert!(events.read_text_file(read("other", body, "call")).await.is_err());
    assert!(events.read_text_file(read("owned", body, "wrong")).await.is_err());
    assert!(events.read_text_file(read("owned", body, "call").line(1_u32)).await.is_err());
    assert!(
        events
            .read_text_file(read("owned", "/run/shiju/skills/chosen/./SKILL.md", "call"))
            .await
            .is_err()
    );
    assert!(
        events
            .read_text_file(read("owned", "/run/shiju/skills/chosen/oversized", "call"))
            .await
            .is_err()
    );
    assert_eq!(
        events.read_text_file(read("owned", body, "call")).await.unwrap().content,
        "selected body"
    );
    assert!(events.read_text_file(read("owned", body, "call")).await.is_err());
    assert!(!approve("call", "skill", activation.clone()).await);
    let attachment = "/run/shiju/skills/chosen/attachment";
    assert!(approve("attachment", "read_file", serde_json::json!({"path":attachment})).await);
    let (one, two) = tokio::join!(
        events.read_text_file(read("owned", attachment, "attachment")),
        events.read_text_file(read("owned", attachment, "attachment")),
    );
    assert_ne!(one.is_ok(), two.is_ok());
    assert_eq!(one.or(two).unwrap().content, "selected attachment");
    for (id, path) in
        [("link", "/run/shiju/skills/chosen/link"), ("large", "/run/shiju/skills/chosen/oversized")]
    {
        assert!(approve(id, "read_file", serde_json::json!({"path":path})).await);
        assert!(events.read_text_file(read("owned", path, id)).await.is_err());
    }
    assert!(
        events
            .write_text_file(acp::WriteTextFileRequest::new("owned", body, "changed"))
            .await
            .is_err()
    );
    assert!(approve("cancelled", "skill", activation.clone()).await);
    assert!(client.cancel("owned").await.unwrap());
    assert!(events.read_text_file(read("owned", body, "cancelled")).await.is_err());
    client.cancelling_session_ids.lock().clear();
    let (cancel_tx, _cancel_rx) = tokio::sync::watch::channel(false);
    let (_completed_tx, completed_rx) = tokio::sync::watch::channel(false);
    client.register_active_prompt("owned".into(), cancel_tx, completed_rx);
    assert!(events.read_text_file(read("owned", body, "cancelled")).await.is_err());
    assert!(approve("revoked", "skill", activation.clone()).await);
    snapshot.revoked.store(true, Ordering::SeqCst);
    assert!(events.read_text_file(read("owned", body, "revoked")).await.is_err());
    snapshot.revoked.store(false, Ordering::SeqCst);
    assert!(events.read_text_file(read("owned", body, "revoked")).await.is_err());
    assert!(!approve("after-revocation", "skill", activation).await);
}

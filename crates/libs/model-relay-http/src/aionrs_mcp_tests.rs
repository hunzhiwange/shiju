use super::*;
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};

#[tokio::test]
async fn acp_linux_aionrs_relay_observes_revocation_while_a_tool_is_running() {
    let allowed = Arc::new(AtomicBool::new(true));
    let check = allowed.clone();
    let socket = Socket {
        path: "/unused/private/socket".into(),
        token: "unused".into(),
        current: Some(Arc::new(move || check.load(Ordering::SeqCst))),
    };
    assert!(socket.accepts());
    allowed.store(false, Ordering::SeqCst);
    assert!(!socket.accepts());
    tokio::time::timeout(Duration::from_secs(1), wait_for_revocation(socket.current.clone()))
        .await
        .unwrap();
}

#[cfg(unix)]
#[tokio::test]
async fn acp_linux_aionrs_revoked_catalog_never_connects_to_the_private_broker() {
    let socket = Socket {
        path: "/unused/private/socket".into(),
        token: "unused".into(),
        current: Some(Arc::new(|| false)),
    };
    assert_eq!(
        exchange(&socket, json!({"catalog":true})).await.unwrap_err(),
        StatusCode::FORBIDDEN
    );
}

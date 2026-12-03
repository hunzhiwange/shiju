use super::*;
use std::sync::atomic::{AtomicBool, Ordering};

#[test]
fn aionrs_linux_native_mcp_requires_selected_name_call_id_current_review_and_live_permission() {
    let current = Arc::new(AtomicBool::new(true));
    let state = current.clone();
    let approve = approval(
        HashSet::from(["mcp__graph__rustcodegraph_node".into()]),
        Arc::new(move || state.load(Ordering::SeqCst)),
    );
    let live = || -> acp_client::ApprovalValidity { Box::new(|| true) };
    assert!(approve(
        "mcp__graph__rustcodegraph_node",
        "original-call",
        &serde_json::json!({}),
        live()
    ));
    assert!(!approve(
        "mcp__graph__rustcodegraph_explore",
        "original-call",
        &serde_json::json!({}),
        live()
    ));
    assert!(!approve("mcp__graph__rustcodegraph_node", " ", &serde_json::json!({}), live()));
    assert!(!approve(
        "mcp__graph__rustcodegraph_node",
        "original-call",
        &serde_json::json!({}),
        Box::new(|| false)
    ));
    current.store(false, Ordering::SeqCst);
    assert!(!approve(
        "mcp__graph__rustcodegraph_node",
        "original-call",
        &serde_json::json!({}),
        live()
    ));
}

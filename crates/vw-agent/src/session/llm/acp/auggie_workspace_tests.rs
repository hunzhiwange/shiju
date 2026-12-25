use super::{Host, RuntimeHost};
use std::sync::Arc;

#[test]
fn acp_linux_auggie_cli_context_requires_the_current_session_and_exact_workspace() {
    let root = tempfile::tempdir().unwrap();
    let other = tempfile::tempdir().unwrap();
    let context = Arc::new(
        crate::tools::ToolUseContext::new(
            "current",
            Some(root.path().to_string_lossy().into_owned()),
        )
        .with_channel("cli"),
    );
    assert!(RuntimeHost::desktop_context(&context).is_none());
    let bound = RuntimeHost::scoped_workspace_context(&context).unwrap();
    assert!(
        llm_runtime::acp::session::desktop_workspace(&bound, "foreign", Some(root.path())).is_err()
    );
    assert!(
        llm_runtime::acp::session::desktop_workspace(&bound, "current", Some(other.path()))
            .is_err()
    );
    assert!(
        llm_runtime::acp::session::desktop_workspace(&bound, "current", Some(root.path())).is_ok()
    );
    let no_workspace =
        Arc::new(crate::tools::ToolUseContext::new("current", None).with_channel("cli"));
    assert!(RuntimeHost::scoped_workspace_context(&no_workspace).is_none());
    let no_session = Arc::new(crate::tools::ToolUseContext::new(
        "",
        Some(root.path().to_string_lossy().into_owned()),
    ));
    assert!(RuntimeHost::scoped_workspace_context(&no_session).is_none());
}

#[tokio::test]
async fn acp_linux_auggie_cli_workspace_does_not_cross_tenant_scope() {
    let root = tempfile::tempdir().unwrap();
    let context = crate::session::ui_store::with_tenant_scope(
        vw_api_transport::TenantScope::new("platform", "company-a").unwrap(),
        async {
            Arc::new(
                crate::tools::ToolUseContext::new(
                    "current",
                    Some(root.path().to_string_lossy().into_owned()),
                )
                .with_channel("cli"),
            )
        },
    )
    .await;
    crate::session::ui_store::with_tenant_scope(
        vw_api_transport::TenantScope::new("platform", "company-b").unwrap(),
        async {
            assert!(RuntimeHost::scoped_workspace_context(&context).is_none());
        },
    )
    .await;
}

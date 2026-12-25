use super::{Host, RuntimeHost};
use std::sync::Arc;

#[test]
fn windows_mimo_gateway_access_is_separate_from_desktop_and_json_options() {
    let root = tempfile::tempdir().unwrap();
    let workspace = Some(root.path().to_string_lossy().into_owned());
    let context = Arc::new(
        crate::tools::ToolUseContext::new("current", workspace.clone())
            .with_channel("cli")
            .with_full_access_enabled(false),
    );
    let grant = RuntimeHost::gateway_native_context(&context).unwrap();
    assert!(!grant.full_access);
    assert!(
        llm_runtime::acp::session::desktop_workspace(&grant, "other", Some(root.path())).is_err()
    );
    let allowed = Arc::new(
        crate::tools::ToolUseContext::new("current", workspace.clone())
            .with_channel("cli")
            .with_full_access_enabled(true),
    );
    assert!(RuntimeHost::gateway_native_context(&allowed).unwrap().full_access);
    let desktop = Arc::new(
        crate::tools::ToolUseContext::new("current", workspace)
            .with_channel("desktop")
            .with_full_access_enabled(true),
    );
    assert!(RuntimeHost::gateway_native_context(&desktop).is_none());
    assert!(RuntimeHost::desktop_context(&desktop).unwrap().full_access);
    let unbound = Arc::new(crate::tools::ToolUseContext::new("current", None).with_channel("cli"));
    assert!(RuntimeHost::gateway_native_context(&unbound).is_none());
}

#[tokio::test]
async fn windows_mimo_gateway_access_cannot_cross_tenant() {
    let root = tempfile::tempdir().unwrap();
    let context = crate::session::ui_store::with_tenant_scope(
        vw_api_transport::TenantScope::new("platform", "company-a").unwrap(),
        async {
            Arc::new(
                crate::tools::ToolUseContext::new(
                    "current",
                    Some(root.path().to_string_lossy().into_owned()),
                )
                .with_channel("cli")
                .with_full_access_enabled(true),
            )
        },
    )
    .await;
    crate::session::ui_store::with_tenant_scope(
        vw_api_transport::TenantScope::new("platform", "company-b").unwrap(),
        async {
            assert!(RuntimeHost::gateway_native_context(&context).is_none());
        },
    )
    .await;
}

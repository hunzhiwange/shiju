use crate::system_settings_apps::{lifecycle, uninstall};
mod lifecycle_tests;
mod uninstall_tests;

struct LifecycleFixture {
    lifecycle: lifecycle::LifecycleState,
    installations: Vec<vw_api_app_identity::AppInstallation>,
    context: desktop_apps_ui::AgentAppsContext,
    notice: Option<crate::aggregation::Notice>,
}
fn lifecycle_app() -> (LifecycleFixture, desktop_apps_ui::AgentAppsContext) {
    let client = vw_gateway_client::GatewayClient::new(gateway_endpoint::GatewayEndpoint::new(
        "127.0.0.1",
        1,
    ))
    .unwrap();
    let context = desktop_apps_ui::AgentAppsContext {
        gateway: client.endpoint().base_url(),
        tenant: client.endpoint().tenant_scope().clone(),
        project: None,
    };
    (
        LifecycleFixture {
            lifecycle: Default::default(),
            installations: vec![],
            context: context.clone(),
            notice: None,
        },
        context,
    )
}
fn route(
    state: &mut LifecycleFixture,
    message: crate::system_settings_apps::lifecycle_update::LifecycleMessage,
) {
    let client = vw_gateway_client::GatewayClient::new(gateway_endpoint::GatewayEndpoint::new(
        "127.0.0.1",
        1,
    ))
    .unwrap();
    let _ = crate::system_settings_apps::lifecycle_update::update(
        &mut state.lifecycle,
        &state.installations,
        client,
        state.context.clone(),
        "fixture-host".into(),
        "fixture-grant".into(),
        message,
        &mut state.notice,
        &mut false,
    );
}

mod lifecycle_ui_tests;

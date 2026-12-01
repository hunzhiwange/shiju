//! Real Gateway and ordinary relay regressions independent of the library test harness.
#![cfg(not(target_arch = "wasm32"))]

use vw_agent::provider::model_connection_test_support as suite;

#[test]
fn model_connections_end_to_end_registry_covers_every_method() {
    suite::model_connections_end_to_end_registry_covers_every_method();
}

#[tokio::test]
async fn model_connections_end_to_end_gateway_denies_unavailable_methods() {
    suite::model_connections_end_to_end_gateway_denies_unavailable_methods().await;
}

#[tokio::test]
async fn model_connections_end_to_end_keys_run_in_ordinary_sessions() {
    suite::model_connections_end_to_end_keys_run_in_ordinary_sessions().await;
}

#[cfg(unix)]
#[tokio::test]
async fn model_connections_end_to_end_subscription_runs_in_ordinary_session() {
    suite::model_connections_end_to_end_subscription_runs_in_ordinary_session().await;
}

#[cfg(unix)]
#[tokio::test]
async fn model_connections_end_to_end_managed_account_checks_owner() {
    suite::model_connections_end_to_end_managed_account_checks_owner().await;
}

macro_rules! vendor_gateway_cases {
    ($($case:ident),+ $(,)?) => {
        $(
            #[tokio::test]
            async fn $case() {
                suite::$case().await;
            }
        )+
    };
}

vendor_gateway_cases!(
    model_connection_supergrok_device_rejection_preserves_selected_xai_key,
    model_connection_alibaba_coding_gateway,
    model_connection_alibaba_token_gateway,
    model_connection_minimax_token_gateway,
    model_connection_volcengine_coding_gateway,
    model_connection_tencent_coding_gateway,
    model_connection_tencent_token_gateway,
    model_connection_xiaomi_token_gateway,
    model_connection_scnet_token_gateway,
    model_connection_kuae_coding_gateway,
    model_connection_stepfun_plan_relays_each_selected_deployment,
    model_connection_opencode_go_gateway_routing,
    model_connection_opencode_console_key_gateway_workspace_and_stream,
    model_connection_opencode_console_oauth_gateway_reports_unavailable,
    model_connection_manual_key_remote_gateway_lifecycle,
    model_connection_environment_key_gateway_keeps_host_key_off_custom_endpoint,
    model_connection_kimi_code_gateway_routes_selected_account,
    model_connection_openrouter_key_gateway,
    model_connection_bedrock_key_gateway_uses_selected_connection_and_region,
    model_connection_azure_key_gateway,
    model_connection_vertex_express_key_gateway,
);

#[tokio::test]
async fn model_connection_poe_oauth_gateway_lifecycle() {
    suite::model_connection_poe_oauth_gateway_lifecycle().await;
}

#[tokio::test]
async fn model_connection_digitalocean_oauth_gateway_lifecycle() {
    suite::model_connection_digitalocean_oauth_gateway_lifecycle().await;
}

#[cfg(unix)]
#[tokio::test]
async fn model_connection_codex_browser_gateway_selects_only_legacy_codex() {
    suite::model_connection_codex_browser_gateway_selects_only_legacy_codex().await;
}

#[cfg(unix)]
#[tokio::test]
async fn model_connection_codex_device_gateway_lifecycle() {
    suite::model_connection_codex_device_gateway_lifecycle().await;
}

#[cfg(unix)]
#[tokio::test]
async fn model_connection_azure_entra_gateway_routes_selected_deployments() {
    suite::model_connection_azure_entra_gateway_routes_selected_deployments().await;
}

#[test]
fn model_connection_gitlab_pat_instance_validation() {
    suite::model_connection_gitlab_pat_instance_validation();
}

#[tokio::test]
async fn model_connection_gitlab_pat_gateway_project_permissions() {
    suite::model_connection_gitlab_pat_gateway_project_permissions().await;
}

#[tokio::test]
async fn model_connection_gitlab_oauth_scopes_models_and_streams_after_rotation() {
    suite::model_connection_gitlab_oauth_scopes_models_and_streams_after_rotation().await;
}

#[tokio::test]
async fn model_connection_snowflake_pat_gateway_account_and_protocol() {
    suite::model_connection_snowflake_pat_gateway_account_and_protocol().await;
}

#[tokio::test]
async fn model_connection_snowflake_oauth_gateway_scopes_refresh_and_stream() {
    suite::model_connection_snowflake_oauth_gateway_scopes_refresh_and_stream().await;
}

#[cfg(unix)]
#[tokio::test]
async fn model_connection_copilot_device_gateway_routes_enterprise_models_and_isolates_accounts() {
    suite::model_connection_copilot_device_gateway_routes_enterprise_models_and_isolates_accounts()
        .await;
}

#[cfg(unix)]
#[tokio::test]
async fn model_connection_bedrock_profile_gateway_routes_profile_and_rejects_cross_user() {
    suite::model_connection_bedrock_profile_gateway_routes_profile_and_rejects_cross_user().await;
}

#[cfg(unix)]
#[tokio::test]
async fn model_connection_vertex_adc_gateway_identity_permissions_and_protocols() {
    suite::model_connection_vertex_adc_gateway_identity_permissions_and_protocols().await;
}

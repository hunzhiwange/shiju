//! Real Gateway and ordinary relay regressions independent of the library test harness.
#![cfg(not(target_arch = "wasm32"))]

use vw_agent::provider::model_connection_test_support as suite;

#[cfg(all(target_os = "linux", target_env = "gnu", target_arch = "aarch64"))]
#[tokio::test]
#[ignore = "requires the fixed ARM64 VT Code candidate and an isolated acceptance account"]
async fn vtcode_linux_arm64_gateway_binding_revocation() {
    suite::vtcode_linux_arm64_gateway_binding_revocation().await;
}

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

// These top-level test identifiers are used by libtest's --ignored --exact.
#[path = "support/acp_bound.rs"]
mod acp_bound;

#[cfg(all(windows, target_arch = "x86_64"))]
#[tokio::test]
#[ignore = "requires native Gemini managed runtime and reviewed model-source acceptance; production gate remains closed"]
async fn acp_bound_windows_gemini_x64_positive() {
    acp_bound::run_gemini_windows_positive("acp_bound_windows_gemini_x64_positive").await;
}

#[tokio::test]
async fn acp_bound_connection_cross_backend_regression() {
    acp_bound::cross_backend_regression().await;
}

macro_rules! acp_bound_cases {
    ($($case:ident => $platform:literal / $key:literal),+ $(,)?) => {
        const ACP_BOUND_CASES: &[(&str, &str, &str)] = &[
            $((stringify!($case), $platform, $key)),+
        ];
        $(
            #[tokio::test]
            #[ignore = "requires a card fixture and its reviewed native ACP installation"]
            async fn $case() {
                acp_bound::run(stringify!($case), $platform, $key).await;
            }
        )+
    };
}

#[test]
fn acp_bound_connection_fixture_contract() {
    acp_bound::contract(ACP_BOUND_CASES);
}

acp_bound_cases!(
    acp_bound_macos_aionrs => "macos" / "aionrs",
    acp_bound_macos_amp_acp => "macos" / "amp-acp",
    acp_bound_macos_auggie => "macos" / "auggie",
    acp_bound_macos_autohand => "macos" / "autohand",
    acp_bound_macos_claude => "macos" / "claude",
    acp_bound_macos_codebuddy => "macos" / "codebuddy",
    acp_bound_macos_codex => "macos" / "codex",
    acp_bound_macos_copilot => "macos" / "copilot",
    acp_bound_macos_cortex_code => "macos" / "cortex-code",
    acp_bound_macos_corust_agent => "macos" / "corust-agent",
    acp_bound_macos_cursor => "macos" / "cursor",
    acp_bound_macos_deepagents => "macos" / "deepagents",
    acp_bound_macos_dimcode => "macos" / "dimcode",
    acp_bound_macos_dirac => "macos" / "dirac",
    acp_bound_macos_droid => "macos" / "droid",
    acp_bound_macos_employee_acp => "macos" / "employee-acp",
    acp_bound_macos_gemini => "macos" / "gemini",
    acp_bound_macos_glm_acp_agent => "macos" / "glm-acp-agent",
    acp_bound_macos_goose => "macos" / "goose",
    acp_bound_macos_grok => "macos" / "grok",
    acp_bound_macos_harn => "macos" / "harn",
    acp_bound_macos_hermes => "macos" / "hermes",
    acp_bound_macos_iflow => "macos" / "iflow",
    acp_bound_macos_junie => "macos" / "junie",
    acp_bound_macos_kilocode => "macos" / "kilocode",
    acp_bound_macos_kimi => "macos" / "kimi",
    acp_bound_macos_kiro => "macos" / "kiro",
    acp_bound_macos_mimo_code => "macos" / "mimo-code",
    acp_bound_macos_nova => "macos" / "nova",
    acp_bound_macos_omp => "macos" / "omp",
    acp_bound_macos_openclaw => "macos" / "openclaw",
    acp_bound_macos_opencode => "macos" / "opencode",
    acp_bound_macos_pi => "macos" / "pi",
    acp_bound_macos_poolside => "macos" / "poolside",
    acp_bound_macos_qoder => "macos" / "qoder",
    acp_bound_macos_qwen => "macos" / "qwen",
    acp_bound_macos_sigit => "macos" / "sigit",
    acp_bound_macos_snow => "macos" / "snow",
    acp_bound_macos_stakpak => "macos" / "stakpak",
    acp_bound_macos_trae => "macos" / "trae",
    acp_bound_macos_vibe => "macos" / "vibe",
    acp_bound_macos_vtcode => "macos" / "vtcode",
    acp_bound_linux_aionrs => "linux" / "aionrs",
    acp_bound_linux_amp_acp => "linux" / "amp-acp",
    acp_bound_linux_auggie => "linux" / "auggie",
    acp_bound_linux_autohand => "linux" / "autohand",
    acp_bound_linux_claude => "linux" / "claude",
    acp_bound_linux_codebuddy => "linux" / "codebuddy",
    acp_bound_linux_codex => "linux" / "codex",
    acp_bound_linux_copilot => "linux" / "copilot",
    acp_bound_linux_cortex_code => "linux" / "cortex-code",
    acp_bound_linux_corust_agent => "linux" / "corust-agent",
    acp_bound_linux_cursor => "linux" / "cursor",
    acp_bound_linux_deepagents => "linux" / "deepagents",
    acp_bound_linux_dimcode => "linux" / "dimcode",
    acp_bound_linux_dirac => "linux" / "dirac",
    acp_bound_linux_droid => "linux" / "droid",
    acp_bound_linux_employee_acp => "linux" / "employee-acp",
    acp_bound_linux_gemini => "linux" / "gemini",
    acp_bound_linux_glm_acp_agent => "linux" / "glm-acp-agent",
    acp_bound_linux_goose => "linux" / "goose",
    acp_bound_linux_grok => "linux" / "grok",
    acp_bound_linux_harn => "linux" / "harn",
    acp_bound_linux_hermes => "linux" / "hermes",
    acp_bound_linux_iflow => "linux" / "iflow",
    acp_bound_linux_junie => "linux" / "junie",
    acp_bound_linux_kilocode => "linux" / "kilocode",
    acp_bound_linux_kimi => "linux" / "kimi",
    acp_bound_linux_kiro => "linux" / "kiro",
    acp_bound_linux_mimo_code => "linux" / "mimo-code",
    acp_bound_linux_nova => "linux" / "nova",
    acp_bound_linux_omp => "linux" / "omp",
    acp_bound_linux_openclaw => "linux" / "openclaw",
    acp_bound_linux_opencode => "linux" / "opencode",
    acp_bound_linux_pi => "linux" / "pi",
    acp_bound_linux_poolside => "linux" / "poolside",
    acp_bound_linux_qoder => "linux" / "qoder",
    acp_bound_linux_qwen => "linux" / "qwen",
    acp_bound_linux_sigit => "linux" / "sigit",
    acp_bound_linux_snow => "linux" / "snow",
    acp_bound_linux_stakpak => "linux" / "stakpak",
    acp_bound_linux_trae => "linux" / "trae",
    acp_bound_linux_vibe => "linux" / "vibe",
    acp_bound_linux_vtcode => "linux" / "vtcode",
    acp_bound_windows_aionrs => "windows" / "aionrs",
    acp_bound_windows_amp_acp => "windows" / "amp-acp",
    acp_bound_windows_auggie => "windows" / "auggie",
    acp_bound_windows_autohand => "windows" / "autohand",
    acp_bound_windows_claude => "windows" / "claude",
    acp_bound_windows_codebuddy => "windows" / "codebuddy",
    acp_bound_windows_codex => "windows" / "codex",
    acp_bound_windows_copilot => "windows" / "copilot",
    acp_bound_windows_cortex_code => "windows" / "cortex-code",
    acp_bound_windows_corust_agent => "windows" / "corust-agent",
    acp_bound_windows_cursor => "windows" / "cursor",
    acp_bound_windows_deepagents => "windows" / "deepagents",
    acp_bound_windows_dimcode => "windows" / "dimcode",
    acp_bound_windows_dirac => "windows" / "dirac",
    acp_bound_windows_droid => "windows" / "droid",
    acp_bound_windows_employee_acp => "windows" / "employee-acp",
    acp_bound_windows_gemini => "windows" / "gemini",
    acp_bound_windows_glm_acp_agent => "windows" / "glm-acp-agent",
    acp_bound_windows_goose => "windows" / "goose",
    acp_bound_windows_grok => "windows" / "grok",
    acp_bound_windows_harn => "windows" / "harn",
    acp_bound_windows_hermes => "windows" / "hermes",
    acp_bound_windows_iflow => "windows" / "iflow",
    acp_bound_windows_junie => "windows" / "junie",
    acp_bound_windows_kilocode => "windows" / "kilocode",
    acp_bound_windows_kimi => "windows" / "kimi",
    acp_bound_windows_kiro => "windows" / "kiro",
    acp_bound_windows_mimo_code => "windows" / "mimo-code",
    acp_bound_windows_nova => "windows" / "nova",
    acp_bound_windows_omp => "windows" / "omp",
    acp_bound_windows_openclaw => "windows" / "openclaw",
    acp_bound_windows_opencode => "windows" / "opencode",
    acp_bound_windows_pi => "windows" / "pi",
    acp_bound_windows_poolside => "windows" / "poolside",
    acp_bound_windows_qoder => "windows" / "qoder",
    acp_bound_windows_qwen => "windows" / "qwen",
    acp_bound_windows_sigit => "windows" / "sigit",
    acp_bound_windows_snow => "windows" / "snow",
    acp_bound_windows_stakpak => "windows" / "stakpak",
    acp_bound_windows_trae => "windows" / "trae",
    acp_bound_windows_vibe => "windows" / "vibe",
    acp_bound_windows_vtcode => "windows" / "vtcode",
);

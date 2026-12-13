use vw_agent::approval::ApprovalManager;
use vw_agent::config::Config;
use model_types::ChatMessage;
use vw_agent::security::SecurityPolicy;
use anyhow::Result;
use std::sync::Arc;

use super::setup::CliSetup;
use vw_agent::agent::loop_::core::{
    run_tool_call_loop,
};

pub(crate) async fn run_single_message(
    config: &Config,
    setup: &CliSetup,
    message: String,
    temperature: f64,
) -> Result<String> {
    let now = chrono::Local::now().format("%Y-%m-%d %H:%M:%S %Z");

    let enriched = format!("[{now}] {message}");

    let mut history = vec![ChatMessage::system(&setup.system_prompt), ChatMessage::user(&enriched)];

    let approval = Some(Arc::new(ApprovalManager::from_config(&config.autonomy)));
    let security = Some(Arc::new(SecurityPolicy::from_configs(
        &config.autonomy,
        &config.security,
        &config.workspace_dir,
    )));

    let response = run_tool_call_loop(
        setup.provider.as_ref(),
        &mut history,
        &setup.tools_registry,
        setup.observer.as_ref(),
        &setup.provider_name,
        &setup.model_name,
        temperature,
        false,
        approval,
        setup.channel_name,
        &config.multimodal,
        config_agent::effective_main_agent_config(&config.agents).max_iterations,
        None,
        None,
        None,
        security,
        &[],
    )
    .await?;

    println!("{response}");

    setup.observer.record_event(&vw_agent::observability::ObserverEvent::TurnComplete);

    Ok(response)
}

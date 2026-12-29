#![warn(clippy::all, clippy::pedantic)]
#![allow(
    clippy::assigning_clones,
    clippy::bool_to_int_with_if,
    clippy::case_sensitive_file_extension_comparisons,
    clippy::cast_possible_wrap,
    clippy::doc_markdown,
    clippy::field_reassign_with_default,
    clippy::float_cmp,
    clippy::implicit_clone,
    clippy::items_after_statements,
    clippy::map_unwrap_or,
    clippy::manual_let_else,
    clippy::missing_errors_doc,
    clippy::missing_panics_doc,
    clippy::large_futures,
    clippy::module_name_repetitions,
    clippy::needless_pass_by_value,
    clippy::needless_raw_string_hashes,
    clippy::redundant_closure_for_method_calls,
    clippy::result_large_err,
    clippy::similar_names,
    clippy::single_match_else,
    clippy::struct_field_names,
    clippy::too_many_lines,
    clippy::uninlined_format_args,
    clippy::unused_self,
    clippy::cast_precision_loss,
    clippy::unnecessary_cast,
    clippy::unnecessary_lazy_evaluations,
    clippy::unnecessary_literal_bound,
    clippy::unnecessary_map_or,
    clippy::unnecessary_wraps,
    dead_code
)]

use anyhow::{Result, bail};
use clap::Parser;
use tracing::info;
use tracing_subscriber::{EnvFilter, fmt, prelude::*};

use agent_integrations as integrations;
use agent_service as service;
use vw_agent::channels::ChannelCommands;
use vw_agent::cron;
use vw_agent::{
    channels, config, daemon, doctor, gateway, initialize_runtime_build_id, observability, plugins,
    skills,
};

use config::Config;
use config::schema::ConfigExt;

mod acp;
use cli_command_schema as cli;

use cli::{Cli, Commands, ConfigCommands, DoctorCommands};

fn is_relax_gateway() -> bool {
    std::env::var_os("SHIJU_RELAX_GATEWAY").as_deref() == Some(std::ffi::OsStr::new("1"))
}

pub fn is_relax_gateway_port_conflict(error: &anyhow::Error) -> bool {
    is_relax_gateway()
        && error
            .downcast_ref::<gateway::GatewayBindError>()
            .is_some_and(gateway::GatewayBindError::is_address_in_use)
}

#[cfg(unix)]
pub use vw_agent::try_run_workbench_pty_host;

fn collaboration_args(command: &Commands) -> Option<(&str, &[String], bool)> {
    match command {
        Commands::Agent { collaborate: true, message, with_agent, jsonl, .. } => {
            Some((message.as_deref().unwrap_or_default(), with_agent, *jsonl))
        }
        _ => None,
    }
}

#[allow(clippy::too_many_lines)]
pub async fn run() -> Result<()> {
    #[cfg(unix)]
    if let Some(code) = try_run_workbench_pty_host() {
        if code == 0 {
            return Ok(());
        }
        bail!("workbench PTY host exited with status {code}");
    }
    if let Err(e) = rustls::crypto::ring::default_provider().install_default() {
        eprintln!("Warning: Failed to install default crypto provider: {e:?}");
    }

    #[cfg(not(target_arch = "wasm32"))]
    if std::env::args_os()
        .nth(1)
        .is_some_and(|argument| argument == vw_agent::acp::WORKFLOW_MCP_STDIO_COMMAND)
    {
        return vw_agent::acp::run_workflow_mcp_stdio(tokio::io::stdin(), tokio::io::stdout())
            .await;
    }

    let cli = Cli::parse();
    if let Commands::Update { apply } = cli.command {
        return app_self_update::official_cli_self_update(!apply).await;
    }
    if matches!(&cli.command, Commands::EmployeeAcpProbe) {
        return acp_server::employee::serve_initialize_probe(
            tokio::io::stdin(),
            tokio::io::stdout(),
        )
        .await
        .map_err(|error| anyhow::anyhow!("Employee ACP probe failed: {error}"));
    }
    if let Commands::EmployeeAcp { employee_id, employee_kind, state_dir, account_scope } =
        cli.command
    {
        return acp::run_employee_stdio(employee_id, employee_kind, state_dir, account_scope).await;
    }
    if matches!(&cli.command, Commands::Gateway { .. } | Commands::Daemon { .. }) {
        initialize_runtime_build_id().map_err(anyhow::Error::msg)?;
    }

    if let Some(config_dir) = &cli.config_dir {
        if config_dir.trim().is_empty() {
            bail!("--config-dir cannot be empty");
        }
        unsafe {
            std::env::set_var("VIBEWINDOW_CONFIG_DIR", config_dir);
        }
    }

    if let Commands::Completions { shell } = &cli.command {
        let mut stdout = std::io::stdout().lock();
        cli::write_shell_completion(*shell, &mut stdout)?;
        return Ok(());
    }

    if let Commands::Workbench(args) = cli.command {
        return cli_gateway_commands::cli_workbench::run(args).await;
    }

    // The gateway owns model setup and the session owns both output streams.
    if let Some((message, keys, jsonl)) = collaboration_args(&cli.command) {
        return Box::pin(cli_agent_session::run_collaboration(message, keys, jsonl)).await;
    }

    let acp_mode = matches!(&cli.command, Commands::Acp);
    let interactive_agent_mode = matches!(&cli.command, Commands::Agent { message: None, .. });

    init_tracing(interactive_agent_mode, acp_mode);

    let mut config = Box::pin(Config::load_or_init()).await?;
    config.apply_env_overrides();

    if acp_mode {
        return acp::run_stdio().await;
    }

    observability::runtime_trace::init_from_config(&config.observability, &config.workspace_dir);

    match cli.command {
        Commands::Completions { .. } | Commands::Workbench(_) => {
            unreachable!("command is routed before configuration initialization")
        }
        Commands::Acp
        | Commands::EmployeeAcp { .. }
        | Commands::EmployeeAcpProbe
        | Commands::Update { .. } => {
            unreachable!("command is routed before interactive initialization")
        }

        Commands::Api(api_commands) => cli_gateway_commands::run(api_commands.into_args()).await,

        Commands::Agent {
            message,
            provider,
            model,
            temperature,
            peripheral,
            autonomy_level,
            max_iterations,
            max_history_messages,
            ..
        } => {
            if let Some(level) = autonomy_level {
                config.autonomy.level = level;
            }
            let main_agent = config_agent::ensure_main_agent_config(&mut config.agents);
            if let Some(n) = max_iterations {
                main_agent.max_iterations = n;
            }
            if let Some(n) = max_history_messages {
                main_agent.max_history_messages = n;
            }
            Box::pin(cli_agent_session::run(
                config,
                message,
                provider,
                model,
                temperature,
                peripheral,
                interactive_agent_mode,
            ))
            .await
            .map(|_| ())
        }

        Commands::Gateway { port, host } => {
            let port = port.unwrap_or(config.gateway.port);
            let host = host.unwrap_or_else(|| config.gateway.host.clone());
            if !is_relax_gateway() {
                cli_gateway_process::prepare_gateway_port(&host, port).await?;
            }
            if port == 0 {
                info!(" Starting ShiJu Gateway on {host} (random port)");
            } else {
                info!(" Starting ShiJu Gateway on {host}:{port}");
            }
            gateway::run_gateway(&host, port, config).await
        }

        Commands::Daemon { port, host } => {
            let port = port.unwrap_or(config.gateway.port);
            let host = host.unwrap_or_else(|| config.gateway.host.clone());
            if port == 0 {
                info!("💡 Starting ShiJu Daemon on {host} (random port)");
            } else {
                info!("💡 Starting ShiJu Daemon on {host}:{port}");
            }
            daemon::run(config, host, port).await
        }

        Commands::Status => cli_runtime_status::show_status(&config, product_version::VERSION),

        Commands::Cron { cron_command } => cron::handle_command(cron_command, &config),

        Commands::Providers => cli_runtime_status::show_providers(&config).await,

        Commands::Service { service_command, service_init } => {
            let init_system = service_init.parse()?;
            service::handle_command(&service_command, &config, init_system)
        }

        Commands::Server { server_command, service_init } => {
            let init_system = service_init.parse()?;
            service::handle_command(&server_command, &config, init_system)
        }

        Commands::Doctor { doctor_command } => match doctor_command {
            Some(DoctorCommands::Models { provider, use_cache }) => {
                doctor::run_models(&config, provider.as_deref(), use_cache).await
            }
            Some(DoctorCommands::Traces { id, event, contains, limit }) => doctor::run_traces(
                &config,
                id.as_deref(),
                event.as_deref(),
                contains.as_deref(),
                limit,
            ),
            None => doctor::run(&config),
        },

        Commands::Channel { channel_command } => match channel_command {
            ChannelCommands::Start => Box::pin(channels::start_channels(config)).await,
            ChannelCommands::Doctor => channels::doctor_channels(config).await,
            other => channels::handle_command(other, &config).await,
        },

        Commands::Integrations { integration_command } => {
            integrations::handle_command(integration_command, &config)
        }

        Commands::Skills { skill_command } => skills::handle_command(skill_command, &config),

        Commands::Plugins { plugin_command } => plugins::handle_command(plugin_command, &config),

        Commands::Task { project_dir, task_command } => {
            cli_task_commands::handle_command(&project_dir, task_command).await
        }

        Commands::Config { api_options, config_command } => match config_command {
            ConfigCommands::Schema => {
                let schema = schemars::schema_for!(config::Config);
                println!(
                    "{}",
                    serde_json::to_string_pretty(&schema).expect("failed to serialize JSON Schema")
                );
                Ok(())
            }
            ConfigCommands::Gateway(command) => {
                cli_gateway_commands::run(cli_gateway_commands::config_args(api_options, command))
                    .await
            }
        },
    }
}

fn init_tracing(interactive_agent_mode: bool, acp_mode: bool) {
    let terminal_filter = default_tracing_filter();
    let file_filter = default_tracing_filter()
        .add_directive("shiju::tool_audit=info".parse().expect("valid tool audit directive"));
    let runtime_log_dir = runtime_log::default_runtime_log_dir();
    if let Err(err) = runtime_log::ensure_runtime_log_dir(&runtime_log_dir) {
        eprintln!("failed to create runtime log directory {}: {err}", runtime_log_dir.display());
    }

    if interactive_agent_mode {
        let terminal_layer = fmt::layer()
            .with_timer(tracing_subscriber::fmt::time::ChronoLocal::rfc_3339())
            .with_writer(std::io::sink)
            .with_filter(terminal_filter);
        let file_layer = fmt::layer()
            .with_timer(tracing_subscriber::fmt::time::ChronoLocal::rfc_3339())
            .with_ansi(false)
            .with_writer(runtime_log::RuntimeLogMakeWriter::new(runtime_log_dir))
            .with_filter(file_filter);
        let subscriber = tracing_subscriber::registry().with(terminal_layer).with(file_layer);
        tracing::subscriber::set_global_default(subscriber)
            .expect("setting default subscriber failed");
    } else if acp_mode {
        let terminal_layer = fmt::layer()
            .with_timer(tracing_subscriber::fmt::time::ChronoLocal::rfc_3339())
            .with_writer(std::io::stderr)
            .with_filter(terminal_filter);
        let file_layer = fmt::layer()
            .with_timer(tracing_subscriber::fmt::time::ChronoLocal::rfc_3339())
            .with_ansi(false)
            .with_writer(runtime_log::RuntimeLogMakeWriter::new(runtime_log_dir))
            .with_filter(file_filter);
        let subscriber = tracing_subscriber::registry().with(terminal_layer).with(file_layer);
        tracing::subscriber::set_global_default(subscriber)
            .expect("setting default subscriber failed");
    } else {
        let terminal_layer = fmt::layer()
            .with_timer(tracing_subscriber::fmt::time::ChronoLocal::rfc_3339())
            .with_filter(terminal_filter);
        let file_layer = fmt::layer()
            .with_timer(tracing_subscriber::fmt::time::ChronoLocal::rfc_3339())
            .with_ansi(false)
            .with_writer(runtime_log::RuntimeLogMakeWriter::new(runtime_log_dir))
            .with_filter(file_filter);
        let subscriber = tracing_subscriber::registry().with(terminal_layer).with(file_layer);
        tracing::subscriber::set_global_default(subscriber)
            .expect("setting default subscriber failed");
    }
}

fn default_tracing_filter() -> EnvFilter {
    EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info,rmcp=warn"))
}

pub fn shutdown_shell_processes() -> Result<()> {
    vw_agent::tools::shell::shutdown_shell_processes()
}

#[cfg(test)]
mod handlers;
#[cfg(test)]
mod lib_tests;

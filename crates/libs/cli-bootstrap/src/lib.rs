//! CLI 进程初始化与命令分发。
//!
//! 按既有顺序装配 TLS、配置、日志、安全验证和领域命令处理器。

#![warn(clippy::all, clippy::pedantic)]
// #![forbid(unsafe_code)]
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

use vw_agent::channels::ChannelCommands;
use vw_agent::cron;
use agent_integrations as integrations;
use agent_service as service;
use vw_agent::{
    channels, config, daemon, doctor, gateway, initialize_runtime_build_id, memory, observability,
    plugins, skills,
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
        && error.downcast_ref::<gateway::GatewayBindError>()
            .is_some_and(gateway::GatewayBindError::is_address_in_use)
}

/// CLI 主入口函数
///
/// 这是 `vibe-agent` 命令行工具的异步主函数，负责：
/// 1. 初始化 TLS 加密提供者
/// 2. 解析命令行参数
/// 3. 设置配置目录（如果指定）
/// 4. 处理 shell 补全命令（不初始化日志）
/// 5. 初始化日志系统（根据模式调整输出目标）
/// 6. 加载并应用配置
/// 7. 初始化可观测性和安全模块
/// 8. 路由到具体命令处理器
///
/// # 命令路由
///
/// 支持的命令包括：
/// - `agent`: 启动 AI 代理进行任务执行
/// - `gateway`: 启动 HTTP/WebSocket 网关服务
/// - `daemon`: 启动后台守护进程
/// - `status`: 显示系统状态信息
/// - `security`: 安全策略管理
/// - `cron`: 定时任务管理
/// - `providers`: 列出支持的 AI 提供者
/// - `service`: 系统服务管理
/// - `doctor`: 系统诊断工具
/// - `channel`: 消息通道管理
/// - `integrations`: 集成管理
/// - `skills`: 技能管理
/// - `task`: 任务管理
/// - `memory`: 记忆系统管理
/// - `config`: 配置管理
///
/// # 返回值
///
/// - `Ok(())` - 命令执行成功
/// - `Err(anyhow::Error)` - 命令执行失败
///
/// # 错误处理
///
/// 函数会在以下情况下返回错误：
/// - 配置加载失败
/// - 命令参数无效
/// - 命令执行过程中的任何错误
#[allow(clippy::too_many_lines)]
pub async fn run() -> Result<()> {
    // 安装 Rustls TLS 的默认加密提供者
    // 这可以防止当同时有多个加密库可用时出现的错误：
    // "could not automatically determine the process-level CryptoProvider"
    if let Err(e) = rustls::crypto::ring::default_provider().install_default() {
        eprintln!("Warning: Failed to install default crypto provider: {e:?}");
    }

    #[cfg(not(target_arch = "wasm32"))]
    if std::env::args_os().nth(1).is_some_and(|argument| argument == vw_agent::acp::WORKFLOW_MCP_STDIO_COMMAND) {
        return vw_agent::acp::run_workflow_mcp_stdio(tokio::io::stdin(), tokio::io::stdout()).await;
    }

    // 解析命令行参数
    let cli = Cli::parse();
    if let Commands::Update { apply } = cli.command {
        return app_self_update::official_cli_self_update(!apply).await;
    }
    if matches!(&cli.command, Commands::EmployeeAcpProbe) {
        return acp_server::employee::serve_initialize_probe(tokio::io::stdin(), tokio::io::stdout())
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

    // 设置自定义配置目录（如果通过 --config-dir 指定）
    if let Some(config_dir) = &cli.config_dir {
        if config_dir.trim().is_empty() {
            bail!("--config-dir cannot be empty");
        }
        // 注意：这里使用了 unsafe 代码块来设置环境变量
        // 在多线程环境下可能有竞争条件，但在这里是安全的
        unsafe {
            std::env::set_var("VIBEWINDOW_CONFIG_DIR", config_dir);
        }
    }

    // 处理 shell 补全命令
    // 补全命令必须保持仅输出到标准输出，不加载配置或初始化日志
    // 这可以避免警告/日志行破坏被 source 的补全脚本
    if let Commands::Completions { shell } = &cli.command {
        let mut stdout = std::io::stdout().lock();
        cli::write_shell_completion(*shell, &mut stdout)?;
        return Ok(());
    }

    if let Commands::Workbench(args) = cli.command {
        return cli_gateway_commands::cli_workbench::run(args).await;
    }

    // 检测是否为交互式代理模式（全屏 TUI 模式）
    let acp_mode = matches!(&cli.command, Commands::Acp);
    let interactive_agent_mode = matches!(&cli.command, Commands::Agent { message: None, .. });

    init_tracing(interactive_agent_mode, acp_mode);

    // 加载配置（所有其他命令都需要先加载配置）
    let mut config = Box::pin(Config::load_or_init()).await?;
    config.apply_env_overrides();

    if acp_mode {
        return acp::run_stdio().await;
    }

    // 从配置初始化运行时追踪
    observability::runtime_trace::init_from_config(&config.observability, &config.workspace_dir);

    // 根据命令类型路由到相应的处理器
    match cli.command {
        /* Commands::Onboard { .. } | */ Commands::Completions { .. } | Commands::Workbench(_) => {
            unreachable!("command is routed before configuration initialization")
        }
        Commands::Acp
        | Commands::EmployeeAcp { .. }
        | Commands::EmployeeAcpProbe
        | Commands::Update { .. } => {
            unreachable!("command is routed before interactive initialization")
        }

        // 处理根级远程 Gateway API 命令。
        Commands::Api(api_commands) => cli_gateway_commands::run(api_commands.into_args()).await,

        // 处理 Agent 命令：启动 AI 代理
        Commands::Agent {
            message,
            provider,
            model,
            temperature,
            peripheral,
            autonomy_level,
            max_iterations,
            max_history_messages,
            memory_backend,
        } => {
            // 应用命令行参数覆盖配置中的自主级别
            if let Some(level) = autonomy_level {
                config.autonomy.level = level;
            }
            let main_agent = config_agent::ensure_main_agent_config(&mut config.agents);
            // 应用工具迭代次数限制
            if let Some(n) = max_iterations {
                main_agent.max_iterations = n;
            }
            // 应用历史消息数量限制
            if let Some(n) = max_history_messages {
                main_agent.max_history_messages = n;
            }
            // 应用记忆后端配置
            if let Some(ref backend) = memory_backend {
                config.memory.backend = backend.clone();
            }
            // 启动代理运行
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

        // 处理 Gateway 命令：启动 HTTP/WebSocket 网关服务
        Commands::Gateway { port, host } => {
            // 确定监听端口（使用参数或配置中的值）
            let port = port.unwrap_or(config.gateway.port);
            // 确定监听主机（使用参数或配置中的值）
            let host = host.unwrap_or_else(|| config.gateway.host.clone());
            // Development gateways are supervised independently. Let binding arbitrate
            // the port so concurrent launches cannot try to replace each other.
            if !is_relax_gateway() {
                cli_gateway_process::prepare_gateway_port(&host, port).await?;
            }
            // 显示启动信息
            if port == 0 {
                info!(" Starting ShiJu Gateway on {host} (random port)");
            } else {
                info!(" Starting ShiJu Gateway on {host}:{port}");
            }
            // 启动网关服务
            gateway::run_gateway(&host, port, config).await
        }

        // 处理 Daemon 命令：启动后台守护进程
        Commands::Daemon { port, host } => {
            // 确定监听端口和主机
            let port = port.unwrap_or(config.gateway.port);
            let host = host.unwrap_or_else(|| config.gateway.host.clone());
            // 显示启动信息
            if port == 0 {
                info!("💡 Starting ShiJu Daemon on {host} (random port)");
            } else {
                info!("💡 Starting ShiJu Daemon on {host}:{port}");
            }
            // 启动守护进程
            daemon::run(config, host, port).await
        }

        // 处理 Status 命令：显示系统状态
        Commands::Status => cli_runtime_status::show_status(&config, product_version::VERSION),

        // 处理 Cron 命令：定时任务管理
        Commands::Cron { cron_command } => cron::handle_command(cron_command, &config),

        // 处理 Providers 命令：列出支持的 AI 提供者
        Commands::Providers => cli_runtime_status::show_providers(&config).await,

        // 处理 Service 命令：系统服务管理
        Commands::Service { service_command, service_init } => {
            // 解析初始化系统类型
            let init_system = service_init.parse()?;
            service::handle_command(&service_command, &config, init_system)
        }

        // 处理 Server 命令：service 的兼容别名
        Commands::Server { server_command, service_init } => {
            let init_system = service_init.parse()?;
            service::handle_command(&server_command, &config, init_system)
        }

        // 处理 Doctor 命令：系统诊断工具
        Commands::Doctor { doctor_command } => match doctor_command {
            // 检查可用的 AI 模型
            Some(DoctorCommands::Models { provider, use_cache }) => {
                doctor::run_models(&config, provider.as_deref(), use_cache).await
            }
            // 查看追踪记录
            Some(DoctorCommands::Traces { id, event, contains, limit }) => doctor::run_traces(
                &config,
                id.as_deref(),
                event.as_deref(),
                contains.as_deref(),
                limit,
            ),
            // 运行完整的系统诊断
            None => doctor::run(&config),
        },

        // 处理 Channel 命令：消息通道管理
        Commands::Channel { channel_command } => match channel_command {
            // 启动所有配置的通道
            ChannelCommands::Start => Box::pin(channels::start_channels(config)).await,
            // 诊断通道配置问题
            ChannelCommands::Doctor => channels::doctor_channels(config).await,
            // 处理其他通道命令
            other => channels::handle_command(other, &config).await,
        },

        // 处理 Integrations 命令：集成管理
        Commands::Integrations { integration_command } => {
            integrations::handle_command(integration_command, &config)
        }

        // 处理 Skills 命令：技能管理
        Commands::Skills { skill_command } => skills::handle_command(skill_command, &config),

        // 处理 Plugins 命令：插件管理
        Commands::Plugins { plugin_command } => plugins::handle_command(plugin_command, &config),

        // 处理 Task 命令：任务管理
        Commands::Task { project_dir, task_command } => {
            cli_task_commands::handle_command(&project_dir, task_command).await
        }

        /*
        Commands::Migrate { migrate_command } => {
            migration::handle_command(migrate_command, &config).await
        }
        */
        // 处理 Memory 命令：记忆系统管理
        Commands::Memory { memory_command } => {
            memory::cli::handle_command(memory_command, &config).await
        }

        /*
        Commands::Auth { auth_command } => handle_auth_command(auth_command, &config).await,
        */
        // 处理 Config 命令：配置管理
        Commands::Config { api_options, config_command } => match config_command {
            // 输出配置的 JSON Schema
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
    let file_filter = default_tracing_filter();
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

/// 关闭 CLI 进程持有的 Shell 子进程，由二进制在命令结束后调用。
pub fn shutdown_shell_processes() -> Result<()> {
    vw_agent::tools::shell::shutdown_shell_processes()
}

#[cfg(test)]
mod handlers;
#[cfg(test)]
mod lib_tests;

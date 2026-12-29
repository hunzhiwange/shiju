use clap::{CommandFactory, Parser, Subcommand, ValueEnum};

use crate::parse_temperature;
use agent_cli_types::{
    ChannelCommands, CronCommands, IntegrationCommands, PluginCommands,
    ServiceCommands, SkillCommands,
};
use config_security as security;

use cli_gateway_commands::{
    ApiOptions, RootApiCommands, RootConfigCommands, cli_workbench::WorkbenchArgs,
};

#[derive(Copy, Clone, Debug, Eq, PartialEq, ValueEnum)]
pub enum CompletionShell {
    #[value(name = "bash")]
    Bash,
    #[value(name = "fish")]
    Fish,
    #[value(name = "zsh")]
    Zsh,
    #[value(name = "powershell")]
    PowerShell,
    #[value(name = "elvish")]
    Elvish,
}

#[derive(Parser, Debug)]
#[command(name = "shiju")]
#[command(author = "theonlyhennygod")]
#[command(version = product_version::VERSION)]
#[command(about = "The fastest, smallest AI assistant.", long_about = None)]
pub struct Cli {
    #[arg(long, global = true)]
    pub config_dir: Option<String>,

    #[command(subcommand)]
    pub command: Commands,
}

#[derive(Clone, Copy, Debug, clap::ValueEnum)]
pub enum EmployeeAcpKind {
    Private,
    Shared,
}

#[derive(Subcommand, Debug)]
pub enum Commands {
    Acp,

    #[command(hide = true)]
    EmployeeAcpProbe,

    EmployeeAcp {
        #[arg(long)]
        employee_id: String,
        #[arg(long, value_enum)]
        employee_kind: EmployeeAcpKind,
        #[arg(long)]
        state_dir: std::path::PathBuf,
        #[arg(long)]
        account_scope: String,
    },

    #[command(flatten)]
    Api(RootApiCommands),

    #[command(long_about = "\
Start the AI agent loop.

Launches an interactive chat session with the configured AI provider. \
Use --message for single-shot queries without entering interactive mode.

Examples:
  shiju agent                              # interactive session
  shiju agent -m \"Summarize today's logs\"  # single message
  shiju agent -p anthropic --model claude-sonnet-4-20250514
  shiju agent --peripheral nucleo-f401re:/dev/ttyACM0
  shiju agent --collaborate --with-agent reviewer --with-agent coder -m \"Review and implement\"
  shiju agent --collaborate --jsonl -m \"Plan a review\"
  shiju agent --autonomy-level full
  shiju agent -m \"quick task\"")]
    Agent {
        /// Use the running project gateway for a single message. Approvals require another client.
        #[arg(long, requires = "message", conflicts_with_all = ["provider", "model", "temperature",
            "peripheral", "autonomy_level", "max_iterations", "max_history_messages"])]
        collaborate: bool,

        /// Require an agent by stable key. Repeat in dispatch order.
        #[arg(long, requires = "collaborate", value_name = "KEY")]
        with_agent: Vec<String>,

        /// Emit collaboration progress and one final result as newline-delimited JSON.
        #[arg(long, requires = "collaborate")]
        jsonl: bool,

        #[arg(short, long)]
        message: Option<String>,

        #[arg(short, long)]
        provider: Option<String>,

        #[arg(long)]
        model: Option<String>,

        #[arg(short, long, default_value = "0.7", value_parser = parse_temperature)]
        temperature: f64,

        #[arg(long)]
        peripheral: Vec<String>,

        #[arg(long, value_parser = clap::value_parser!(security::AutonomyLevel))]
        autonomy_level: Option<security::AutonomyLevel>,

        #[arg(long)]
        max_iterations: Option<usize>,

        #[arg(long)]
        max_history_messages: Option<usize>,
    },

    #[command(long_about = "\
Start the gateway server (webhooks, websockets).

Runs the HTTP/WebSocket gateway that accepts incoming webhook events \
and WebSocket connections. Bind address defaults to the values in \
your config file (gateway.host / gateway.port).

Examples:
  shiju gateway                  # use config defaults
  shiju gateway -p 8080          # listen on port 8080
  shiju gateway --host 0.0.0.0   # bind to all interfaces
  shiju gateway -p 0             # random available port")]
    Gateway {
        #[arg(short, long)]
        port: Option<u16>,

        #[arg(long)]
        host: Option<String>,
    },

    #[command(long_about = "\
Start the long-running autonomous daemon.

Launches the full VibeWindow runtime: gateway server, all configured \
channels (Feishu, DingTalk, QQ, etc.) and \
the cron scheduler. This is the recommended way to run VibeWindow in \
production or as an always-on assistant.

Use 'shiju service install' to register the daemon as an OS \
service (systemd/launchd) for auto-start on boot.

Examples:
  shiju daemon                   # use config defaults
  shiju daemon -p 9090           # gateway on port 9090
  shiju daemon --host 127.0.0.1  # localhost only")]
    Daemon {
        #[arg(short, long)]
        port: Option<u16>,

        #[arg(long)]
        host: Option<String>,
    },

    Service {
        #[arg(long, default_value = "auto", value_parser = ["auto", "systemd", "openrc"])]
        service_init: String,

        #[command(subcommand)]
        service_command: ServiceCommands,
    },

    Server {
        #[arg(long, default_value = "auto", value_parser = ["auto", "systemd", "openrc"])]
        service_init: String,

        #[command(subcommand)]
        server_command: ServiceCommands,
    },

    Doctor {
        #[command(subcommand)]
        doctor_command: Option<DoctorCommands>,
    },

    Status,

    Update {
        #[arg(long)]
        apply: bool,
    },
    #[command(long_about = "\
Configure and manage scheduled tasks.

Schedule recurring, one-shot, or interval-based tasks using cron \
expressions, RFC 3339 timestamps, durations, or fixed intervals.

Cron expressions use the standard 5-field format: \
'min hour day month weekday'. Timezones default to UTC; \
override with --tz and an IANA timezone name.

Examples:
  shiju cron list
  shiju cron add '0 9 * * 1-5' 'Good morning' --tz America/New_York
  shiju cron add '*/30 * * * *' 'Check system health'
  shiju cron add-at 2025-01-15T14:00:00Z 'Send reminder'
  shiju cron add-every 60000 'Ping heartbeat'
  shiju cron once 30m 'Run backup in 30 minutes'
  shiju cron pause <task-id>
  shiju cron update <task-id> --expression '0 8 * * *' --tz Europe/London")]
    Cron {
        #[command(subcommand)]
        cron_command: CronCommands,
    },

    Providers,

    Channel {
        #[command(subcommand)]
        channel_command: ChannelCommands,
    },

    Integrations {
        #[command(subcommand)]
        integration_command: IntegrationCommands,
    },

    Skills {
        #[command(subcommand)]
        skill_command: SkillCommands,
    },

    Plugins {
        #[command(subcommand)]
        plugin_command: PluginCommands,
    },

    #[command(long_about = "\
Create and read project tasks stored in .vibewindow/tasks.

Use --project-dir to target a specific project path. Defaults to the \
current working directory.

Examples:
  shiju task create --prompt \"检查 OAuth 回调并修复\"
  shiju task create --prompt \"检查 OAuth 回调并修复\" --task-split off
  shiju task create --project-dir /path/to/repo --description \"补充测试\" --subtask \"单元测试\" --subtask \"集成测试\"
  shiju task read
  shiju task read --id T20260317.0001
  shiju task read --project-dir /path/to/repo --status pending --limit 20")]
    Task {
        #[arg(long, default_value = ".")]
        project_dir: String,
        #[command(subcommand)]
        task_command: TaskCommands,
    },

    #[command(long_about = "\
Manage VibeWindow configuration.

Inspect and export configuration settings. Use 'schema' to dump \
the full JSON Schema for the config file, which documents every \
available key, type, and default value.

Examples:
  shiju config schema              # print JSON Schema to stdout
  shiju config schema > schema.json")]
    Config {
        #[command(flatten)]
        api_options: ApiOptions,

        #[command(subcommand)]
        config_command: ConfigCommands,
    },

    Workbench(WorkbenchArgs),

    #[command(long_about = "\
Generate shell completion scripts for `shiju`.

The script is printed to stdout so it can be sourced directly:

Examples:
  source <(shiju completions bash)
  shiju completions zsh > ~/.zfunc/_shiju
  shiju completions fish > ~/.config/fish/completions/shiju.fish")]
    Completions {
        #[arg(value_enum)]
        shell: CompletionShell,
    },
}

#[cfg(test)]
impl Commands {
    pub(crate) fn into_api_args(self) -> Option<cli_gateway_commands::ApiArgs> {
        match self {
            Self::Api(commands) => Some(commands.into_args()),
            Self::Config { api_options, config_command: ConfigCommands::Gateway(command) } => {
                Some(cli_gateway_commands::config_args(api_options, command))
            }
            _ => None,
        }
    }
}

#[derive(Subcommand, Debug)]
pub enum ConfigCommands {
    Schema,

    #[command(flatten)]
    Gateway(RootConfigCommands),
}

#[derive(Subcommand, Debug)]
pub enum TaskCommands {
    Create {
        #[arg(long, default_value = "999")]
        priority: u32,
        #[arg(long)]
        prompt: Option<String>,
        #[arg(long)]
        description: Option<String>,
        #[arg(long)]
        assignee: Option<String>,
        #[arg(long)]
        model: Option<String>,
        #[arg(long)]
        executor: Option<String>,
    },
    Read {
        #[arg(long)]
        id: Option<String>,
        #[arg(long)]
        status: Option<String>,
        #[arg(long)]
        include_archived: bool,
        #[arg(long)]
        include_deleted: bool,
        #[arg(long, default_value = "50")]
        limit: usize,
    },
}

#[derive(Subcommand, Debug)]
pub enum DoctorCommands {
    Models {
        #[arg(long)]
        provider: Option<String>,

        #[arg(long)]
        use_cache: bool,
    },
    Traces {
        #[arg(long)]
        id: Option<String>,
        #[arg(long)]
        event: Option<String>,
        #[arg(long)]
        contains: Option<String>,
        #[arg(long, default_value = "20")]
        limit: usize,
    },
}

pub fn write_shell_completion<W: std::io::Write>(
    shell: CompletionShell,
    writer: &mut W,
) -> anyhow::Result<()> {
    use clap_complete::generate;
    use clap_complete::shells;

    let mut cmd = Cli::command();
    let bin_name = cmd.get_name().to_string();

    match shell {
        CompletionShell::Bash => generate(shells::Bash, &mut cmd, bin_name.clone(), writer),
        CompletionShell::Fish => generate(shells::Fish, &mut cmd, bin_name.clone(), writer),
        CompletionShell::Zsh => generate(shells::Zsh, &mut cmd, bin_name.clone(), writer),
        CompletionShell::PowerShell => {
            generate(shells::PowerShell, &mut cmd, bin_name.clone(), writer);
        }
        CompletionShell::Elvish => generate(shells::Elvish, &mut cmd, bin_name, writer),
    }

    writer.flush()?;
    Ok(())
}

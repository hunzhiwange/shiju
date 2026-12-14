pub mod cli_workbench;

use std::io::{Read, Write};

use anyhow::Result;
use clap::{ArgMatches, Args, Command, Error, FromArgMatches, Subcommand};

use cli_api_system::config::{self, ConfigCommands};
use cli_api_core::context::ApiContext;
pub use cli_api_core::ApiOptions;
#[cfg(all(not(test), not(target_arch = "wasm32")))]
use cli_api_core::ensure_confirmed;
#[cfg(any(test, target_arch = "wasm32"))]
use cli_api_core::{ApiOutputFormat, ensure_confirmed};
use cli_api_system::control::{self, ControlCommands, ProviderCommands};
use cli_api_system::desktop::{self, DesktopCommands};
use cli_api_system::extensions::{self, ExtensionCommands};
use cli_api_session::interactive::{self, InteractiveCommands};
use cli_api_workspace::knowledge::{self, KnowledgeCommands};
use cli_api_system::operations::{self, OperationsCommands};
use cli_api_workspace::project::{self, ProjectCommands};
use cli_api_session::realtime::{self, RealtimeCommands};
use cli_api_automation::scheduler::{self, SchedulerCommands};
use cli_api_session::session::{self, SessionCommands};
use cli_api_session::session_content::{self, SessionContentCommands};
use cli_api_system::shiju_apps::{self, ShijuAppsCommands};
use cli_api_system::skill_market::{self, SkillMarketCommands};
use cli_api_automation::task_lifecycle::{self, TaskLifecycleCommands};
use cli_api_automation::task_pool::{self, TaskPoolCommands};
use cli_api_automation::workflow::{self, WorkflowCommands};
use cli_api_workspace::workspace::{self, WorkspaceCommands};

use cli_api_system::system::{self, SystemCommands};

#[derive(Debug)]
pub struct ApiArgs {
    options: ApiOptions,
    command: ApiCommands,
}

impl ApiArgs {
    fn new(options: ApiOptions, command: ApiCommands) -> Self {
        Self { options, command }
    }
}

#[derive(Subcommand, Debug)]
enum ApiCommands {
    Config {
        #[command(subcommand)]
        command: ConfigCommands,
    },
    Provider {
        #[command(subcommand)]
        command: ProviderCommands,
    },
    Control {
        #[command(subcommand)]
        command: ControlCommands,
    },
    Operations {
        #[command(subcommand)]
        command: OperationsCommands,
    },
    Interactive {
        #[command(subcommand)]
        command: InteractiveCommands,
    },
    Project {
        #[command(subcommand)]
        command: ProjectCommands,
    },
    Realtime {
        #[command(subcommand)]
        command: RealtimeCommands,
    },
    Knowledge {
        #[command(subcommand)]
        command: KnowledgeCommands,
    },
    TaskPool {
        #[command(subcommand)]
        command: TaskPoolCommands,
    },
    TaskLifecycle {
        #[command(subcommand)]
        command: TaskLifecycleCommands,
    },
    Scheduler {
        #[command(subcommand)]
        command: SchedulerCommands,
    },
    Session {
        #[command(subcommand)]
        command: SessionCommands,
    },
    SessionContent {
        #[command(subcommand)]
        command: SessionContentCommands,
    },
    ShijuApps {
        #[command(subcommand)]
        command: ShijuAppsCommands,
    },
    SkillMarket {
        #[command(subcommand)]
        command: SkillMarketCommands,
    },
    Extensions {
        #[command(subcommand)]
        command: ExtensionCommands,
    },
    Desktop {
        #[command(subcommand)]
        command: DesktopCommands,
    },
    Workflow {
        #[command(subcommand)]
        command: WorkflowCommands,
    },
    Workspace {
        #[command(subcommand)]
        command: WorkspaceCommands,
    },
    System {
        #[command(subcommand)]
        command: SystemCommands,
    },
}

#[derive(Debug)]
pub struct RootApiCommands(ApiArgs);

impl RootApiCommands {
    pub fn into_args(self) -> ApiArgs {
        self.0
    }
}

impl FromArgMatches for RootApiCommands {
    fn from_arg_matches(matches: &ArgMatches) -> Result<Self, Error> {
        let command = ApiCommands::from_arg_matches(matches)?;
        let subcommand_matches = matches.subcommand().map_or(matches, |(_, matches)| matches);
        let options = ApiOptions::from_arg_matches(subcommand_matches)?;
        Ok(Self(ApiArgs::new(options, command)))
    }

    fn update_from_arg_matches(&mut self, matches: &ArgMatches) -> Result<(), Error> {
        *self = Self::from_arg_matches(matches)?;
        Ok(())
    }
}

impl Subcommand for RootApiCommands {
    fn augment_subcommands(command: Command) -> Command {
        augment_api_subcommands(command, false)
    }

    fn augment_subcommands_for_update(command: Command) -> Command {
        augment_api_subcommands(command, true)
    }

    fn has_subcommand(name: &str) -> bool {
        name != "config" && ApiCommands::has_subcommand(name)
    }
}

fn augment_api_subcommands(command: Command, for_update: bool) -> Command {
    let api_root = if for_update {
        ApiCommands::augment_subcommands_for_update(Command::new("api"))
    } else {
        ApiCommands::augment_subcommands(Command::new("api"))
    };
    let subcommands = api_root
        .get_subcommands()
        .filter(|subcommand| subcommand.get_name() != "config")
        .cloned()
        .map(|subcommand| {
            if for_update {
                ApiOptions::augment_args_for_update(subcommand)
            } else {
                ApiOptions::augment_args(subcommand)
            }
        })
        .collect::<Vec<_>>();
    command.subcommands(subcommands)
}

#[derive(Debug)]
pub struct RootConfigCommands(config::ConfigCommands);

impl FromArgMatches for RootConfigCommands {
    fn from_arg_matches(matches: &ArgMatches) -> Result<Self, Error> {
        config::ConfigCommands::from_arg_matches(matches).map(Self)
    }

    fn update_from_arg_matches(&mut self, matches: &ArgMatches) -> Result<(), Error> {
        self.0.update_from_arg_matches(matches)
    }
}

impl Subcommand for RootConfigCommands {
    fn augment_subcommands(command: Command) -> Command {
        config::ConfigCommands::augment_subcommands(command)
    }

    fn augment_subcommands_for_update(command: Command) -> Command {
        config::ConfigCommands::augment_subcommands_for_update(command)
    }

    fn has_subcommand(name: &str) -> bool {
        config::ConfigCommands::has_subcommand(name)
    }
}

pub fn config_args(options: ApiOptions, command: RootConfigCommands) -> ApiArgs {
    ApiArgs::new(options, ApiCommands::Config { command: command.0 })
}

impl ApiCommands {
    fn dangerous_operation(
        &self,
        directory: Option<&str>,
        platform: &str,
        company: &str,
        host: &str,
        port: u16,
    ) -> Option<String> {
        match self {
            Self::Config { command } => command.dangerous_operation(directory, platform, company),
            Self::Control { command } => command.dangerous_operation(directory, platform, company),
            Self::Operations { command } => {
                command.dangerous_operation(directory, platform, company)
            }
            Self::Interactive { command } => command.dangerous_operation(),
            Self::Project { command } => command.dangerous_operation(),
            Self::Realtime { command } => command.dangerous_operation(),
            Self::Knowledge { command } => command.dangerous_operation(),
            Self::TaskPool { command } => command.dangerous_operation(),
            Self::TaskLifecycle { command } => command.dangerous_operation(),
            Self::Scheduler { command } => command.dangerous_operation(),
            Self::Session { command } => command.dangerous_operation(),
            Self::SessionContent { command } => command.dangerous_operation(),
            Self::ShijuApps { command } => command.dangerous_operation(),
            Self::SkillMarket { command } => command.dangerous_operation(),
            Self::Extensions { command } => command.dangerous_operation(),
            Self::Desktop { command } => command.dangerous_operation(host, port),
            Self::Workflow { command } => command.dangerous_operation(),
            Self::Provider { .. } | Self::System { .. } | Self::Workspace { .. } => None,
        }
    }
}

pub async fn run(args: ApiArgs) -> Result<()> {
    let mut stdin = std::io::stdin().lock();
    let mut stdout = std::io::stdout().lock();
    run_with_io(args, &mut stdin, &mut stdout).await
}

#[cfg(test)]
async fn run_with_writer<W: Write>(args: ApiArgs, writer: &mut W) -> Result<()> {
    let mut stdin = std::io::empty();
    run_with_io(args, &mut stdin, writer).await
}

async fn run_with_io<R: Read, W: Write>(
    args: ApiArgs,
    stdin: &mut R,
    writer: &mut W,
) -> Result<()> {
    let yes = args.options.yes();
    if let Some(operation) = args.command.dangerous_operation(
        args.options.directory(),
        args.options.platform(),
        args.options.company(),
        args.options.host(),
        args.options.port(),
    ) {
        ensure_confirmed(args.options.yes(), &operation)?;
    }

    let context = ApiContext::from_options(&args.options)?;
    match args.command {
        ApiCommands::Config { command } => config::run(command, &context, stdin, writer).await,
        ApiCommands::Provider { command } => {
            control::run_provider(command, &context, stdin, writer).await
        }
        ApiCommands::Control { command } => control::run(command, &context, stdin, writer).await,
        ApiCommands::Operations { command } => {
            operations::run(command, &context, stdin, writer).await
        }
        ApiCommands::Interactive { command } => {
            interactive::run(command, &context, stdin, writer).await
        }
        ApiCommands::Project { command } => {
            project::run(command, &context, yes, stdin, writer).await
        }
        ApiCommands::Realtime { command } => realtime::run(command, &context, stdin, writer).await,
        ApiCommands::Knowledge { command } => {
            knowledge::run(command, &context, stdin, writer).await
        }
        ApiCommands::TaskPool { command } => task_pool::run(command, &context, stdin, writer).await,
        ApiCommands::TaskLifecycle { command } => {
            task_lifecycle::run(command, &context, stdin, writer).await
        }
        ApiCommands::Scheduler { command } => {
            scheduler::run(command, &context, stdin, writer).await
        }
        ApiCommands::Session { command } => session::run(command, &context, stdin, writer).await,
        ApiCommands::SessionContent { command } => {
            session_content::run(command, &context, stdin, writer).await
        }
        ApiCommands::ShijuApps { command } => {
            shiju_apps::run(command, &context, stdin, writer).await
        }
        ApiCommands::SkillMarket { command } => {
            skill_market::run(command, &context, stdin, writer).await
        }
        ApiCommands::Extensions { command } => extensions::run(command, &context, writer).await,
        ApiCommands::Desktop { command } => desktop::run(command, &context, stdin, writer).await,
        ApiCommands::Workflow { command } => workflow::run(command, &context, stdin, writer).await,
        ApiCommands::System { command } => system::run(command, &context, writer).await,
        ApiCommands::Workspace { command } => {
            workspace::run(command, &context, yes, stdin, writer).await
        }
    }
}

#[cfg(test)]
mod config_tests;
#[cfg(test)]
mod control_tests;
#[cfg(test)]
mod desktop_tests;
#[cfg(test)]
mod extensions_tests;
#[cfg(test)]
mod interactive_tests;
#[cfg(test)]
mod knowledge_tests;
#[cfg(test)]
mod operations_tests;
#[cfg(test)]
mod project_tests;
#[cfg(test)]
mod realtime_tests;
#[cfg(test)]
mod scheduler_tests;
#[cfg(test)]
mod session_content_tests;
#[cfg(test)]
mod session_tests;
#[cfg(test)]
mod shiju_apps_tests;
#[cfg(test)]
mod skill_market_tests;
#[cfg(test)]
mod system_tests;
#[cfg(test)]
mod task_lifecycle_tests;
#[cfg(test)]
mod task_pool_tests;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod workflow_tests;
#[cfg(test)]
mod workspace_tests;

#[cfg(test)]
mod test_cli;

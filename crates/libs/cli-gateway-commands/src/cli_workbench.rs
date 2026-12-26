use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::time::Duration;

use anyhow::Result;
use base64::{Engine as _, engine::general_purpose::URL_SAFE_NO_PAD};
use clap::{Args, Subcommand, ValueEnum};
use cli_api_core::{ApiOptions, context::ApiContext, ensure_confirmed, output::write_json};
use cli_gateway_transport::gateway::GatewayClientBootstrapConfig;
use serde::Serialize;
use serde_json::Value;
use tokio::time::{Instant, timeout_at};
use vw_api_transport::UserId;
use vw_gateway_client::cli_workbench::{
    AcpModelSource, CHILD_CONTEXT_ENV, CliWorkbenchAcpOptions, CliWorkbenchChildContext,
    CliWorkbenchError, CliWorkbenchErrorCode, CliWorkbenchMessage, CliWorkbenchMessageState,
    CliWorkbenchTarget, MAX_WORKBENCH_MESSAGE_BYTES, SendCliWorkbenchMessage,
    StartCliWorkbenchSession,
};
use vw_gateway_client::{GatewayAuth, GatewayClient, GatewayEndpoint};

const MAX_TEXT_BYTES: u64 = MAX_WORKBENCH_MESSAGE_BYTES as u64;

#[derive(Debug, Args)]
pub struct WorkbenchArgs {
    #[command(flatten)]
    options: ApiOptions,

    #[arg(long, global = true)]
    project: Option<String>,

    #[arg(long, global = true)]
    user: Option<String>,

    #[command(subcommand)]
    command: WorkbenchCommand,
}

#[derive(Debug, Subcommand)]
enum WorkbenchCommand {
    List,
    Start {
        #[command(subcommand)]
        target: StartTarget,
    },
    Send {
        session_id: String,
        #[arg(long)]
        request_id: String,
    },
    Status(Delivery),
    Wait {
        #[command(flatten)]
        delivery: Delivery,

        #[arg(long, default_value_t = 60, value_parser = clap::value_parser!(u64).range(1..=3600))]
        timeout_secs: u64,
    },
    Read(Delivery),
}

#[derive(Debug, Subcommand)]
enum StartTarget {
    Codex {
        #[arg(long, value_enum, default_value = "native")]
        engine: CodexEngine,
        #[arg(long)]
        model: Option<String>,
        #[arg(long)]
        prompt_stdin: bool,
    },
    Acp {
        agent: String,
        #[arg(long, value_enum)]
        model_source: ModelSource,
        #[arg(long)]
        model: Option<String>,
        /// Cli-local only. Pass --acp-native-selection=<base64url-no-pad of UTF-8 AcpNativeSelection JSON> as one argv element.
        #[arg(long, conflicts_with = "model", require_equals = true)]
        acp_native_selection: Option<String>,
    },
    NativeCli {
        app_id: String,
        #[arg(long)]
        prompt_stdin: bool,
    },
    Shell,
}

#[derive(Debug, Clone, Copy, ValueEnum)]
enum CodexEngine {
    Native,
    Acp,
}

#[derive(Debug, Clone, Copy, ValueEnum)]
enum ModelSource {
    SessionModel,
    CliLocal,
}

impl ModelSource {
    fn options(self, model: Option<String>) -> Result<CliWorkbenchAcpOptions, Failure> {
        let model_source = match self {
            Self::SessionModel => AcpModelSource::SessionModel,
            Self::CliLocal if model.is_none() => AcpModelSource::CliLocal,
            Self::CliLocal => {
                return Err(Failure::invalid("--model requires --model-source session-model"));
            }
        };
        Ok(CliWorkbenchAcpOptions {
            acp_native_selection: None,
            model_source,
            model,
            reasoning_effort: None,
            employee_target: None,
        })
    }
}

impl StartTarget {
    fn into_request(
        self,
        directory: Option<&str>,
        stdin: &mut impl Read,
    ) -> Result<StartCliWorkbenchSession, Failure> {
        let (target, acp, initial_prompt) = match self {
            Self::Codex { engine: CodexEngine::Native, model: None, prompt_stdin } => (
                CliWorkbenchTarget::NativeCli { app_id: "codex".into() },
                None,
                read_initial_prompt(stdin, prompt_stdin)?,
            ),
            Self::Codex { engine: CodexEngine::Native, .. } => {
                return Err(Failure::invalid("--model requires --engine acp"));
            }
            Self::Codex { engine: CodexEngine::Acp, prompt_stdin: true, .. } => {
                return Err(Failure::invalid("--prompt-stdin requires --engine native"));
            }
            Self::Codex { engine: CodexEngine::Acp, model, .. } => (
                CliWorkbenchTarget::Acp { agent: "acp-codex".into() },
                Some(CliWorkbenchAcpOptions {
                    acp_native_selection: None,
                    model_source: AcpModelSource::SessionModel,
                    model,
                    reasoning_effort: None,
                    employee_target: None,
                }),
                None,
            ),
            Self::Acp { agent, model_source, model, acp_native_selection } => {
                let mut options = model_source.options(model)?;
                if let Some(encoded) = acp_native_selection {
                    let invalid =
                        || Failure::invalid("invalid --acp-native-selection (requires cli-local)");
                    if encoded.len() > 256 * 1024 {
                        return Err(invalid());
                    }
                    let bytes = URL_SAFE_NO_PAD.decode(encoded).map_err(|_| invalid())?;
                    if bytes.iter().any(u8::is_ascii_control) {
                        return Err(invalid());
                    }
                    options.acp_native_selection =
                        Some(serde_json::from_slice(&bytes).map_err(|_| invalid())?);
                    if !options.valid_native_selection() {
                        return Err(invalid());
                    }
                }
                (CliWorkbenchTarget::Acp { agent }, Some(options), None)
            }
            Self::NativeCli { app_id, prompt_stdin } => (
                CliWorkbenchTarget::NativeCli { app_id },
                None,
                read_initial_prompt(stdin, prompt_stdin)?,
            ),
            Self::Shell => (CliWorkbenchTarget::Shell, None, None),
        };
        Ok(StartCliWorkbenchSession {
            target,
            directory: directory.map(str::to_owned),
            ssh_surface: None,
            acp,
            auto_resume: false,
            continue_latest: false,
            initial_prompt,
        })
    }
}

#[derive(Debug, Args)]
struct Delivery {
    session_id: String,
    #[arg(long)]
    request_id: String,
}

#[derive(Serialize)]
struct Failure {
    error: CliWorkbenchError,
    #[serde(skip_serializing_if = "Option::is_none")]
    message: Option<Box<CliWorkbenchMessage>>,
}

impl Failure {
    fn new(code: CliWorkbenchErrorCode, message: impl Into<String>) -> Self {
        CliWorkbenchError { code, message: message.into() }.into()
    }

    fn invalid(message: impl Into<String>) -> Self {
        Self::new(CliWorkbenchErrorCode::InvalidRequest, message)
    }
}

impl From<CliWorkbenchError> for Failure {
    fn from(error: CliWorkbenchError) -> Self {
        Self { error, message: None }
    }
}

pub async fn run(args: WorkbenchArgs) -> Result<()> {
    let config_path = std::env::var_os("VIBEWINDOW_CONFIG_DIR")
        .filter(|value| !value.is_empty())
        .map(PathBuf::from)
        .or_else(|| std::env::home_dir().map(config_runtime_paths::home_config_dir))
        .map(|directory| directory.join(config_runtime_paths::CONFIG_JSON_FILENAME));
    run_with_io(
        args,
        &mut std::io::stdin().lock(),
        &mut std::io::stdout().lock(),
        std::env::var_os(CHILD_CONTEXT_ENV),
        config_path.as_deref(),
    )
    .await
}

async fn run_with_io(
    args: WorkbenchArgs,
    stdin: &mut impl Read,
    writer: &mut impl Write,
    child_context: Option<std::ffi::OsString>,
    config_path: Option<&Path>,
) -> Result<()> {
    let format = args.options.output();
    match execute(args, stdin, child_context, config_path).await {
        Ok(result) => {
            write_json(writer, &serde_json::json!({ "ok": true, "result": result }), format)
        }
        Err(failure) => {
            #[derive(Serialize)]
            struct ErrorOutput<'a> {
                ok: bool,
                #[serde(flatten)]
                failure: &'a Failure,
            }
            write_json(writer, &ErrorOutput { ok: false, failure: &failure }, format)?;
            anyhow::bail!("{}", failure.error.message);
        }
    }
}

async fn connection(
    args: &WorkbenchArgs,
    child_context: Option<std::ffi::OsString>,
    config_path: Option<&Path>,
) -> Result<(GatewayClient, String), Failure> {
    if let Some(context) = child_context {
        let parse_error = || Failure::invalid("invalid workbench child context");
        let context = context.into_string().map_err(|_| parse_error())?;
        let context: CliWorkbenchChildContext =
            serde_json::from_str(&context).map_err(|_| parse_error())?;
        if context.port == 0 || context.project_id.trim().is_empty() || context.token.is_empty() {
            return Err(parse_error());
        }
        if args.user.is_some() {
            return Err(Failure::invalid("--user is only available outside a workbench child"));
        }
        if args.project.as_ref().is_some_and(|id| id != &context.project_id) {
            return Err(Failure::new(
                CliWorkbenchErrorCode::Unauthorized,
                "workbench child is bound to its current project",
            ));
        }
        let endpoint = GatewayEndpoint::new("127.0.0.1", context.port)
            .with_auth(GatewayAuth { skey: Some(context.token) });
        let client = GatewayClient::new(endpoint)
            .map_err(|_| Failure::invalid("invalid workbench endpoint"))?;
        return Ok((client, context.project_id));
    }

    let client = match args.user.as_deref() {
        Some(user) => {
            let user = UserId::new(user).map_err(|e| Failure::invalid(e.to_string()))?;
            ApiContext::for_user(&args.options, user).map(|context| context.client().clone())
        }
        None if args.options.has_explicit_gateway_connection() => {
            ApiContext::from_options(&args.options).map(|context| context.client().clone())
        }
        None => {
            let bootstrap = config_path.map(GatewayClientBootstrapConfig::load).unwrap_or_default();
            GatewayClient::new(bootstrap.endpoint()).map_err(anyhow::Error::msg)
        }
    }
    .map_err(|e| Failure::invalid(e.to_string()))?;
    if let Some(project) = &args.project {
        if project.trim().is_empty() {
            return Err(Failure::invalid("--project must not be blank"));
        }
        return Ok((client, project.clone()));
    }

    let current_directory;
    let directory = match args.options.directory() {
        Some(directory) if directory.trim().is_empty() => {
            return Err(Failure::invalid("--directory must not be blank"));
        }
        Some(directory) => directory,
        None => {
            current_directory = std::env::current_dir()
                .map_err(|e| Failure::invalid(format!("could not read current directory: {e}")))?;
            current_directory
                .to_str()
                .ok_or_else(|| Failure::invalid("current directory is not UTF-8"))?
        }
    };
    let project = client
        .cli_workbench_registered_project(directory)
        .await?
        .ok_or_else(|| {
            Failure::new(
                CliWorkbenchErrorCode::NotFound,
                format!(
                    "no registered workbench project for {directory:?}. Open it in ShiJu or specify --project"
                ),
            )
        })?;
    Ok((client, project))
}

async fn execute(
    args: WorkbenchArgs,
    stdin: &mut impl Read,
    child_context: Option<std::ffi::OsString>,
    config_path: Option<&Path>,
) -> Result<Value, Failure> {
    let operation = match &args.command {
        WorkbenchCommand::Start { .. } => Some("workbench start"),
        WorkbenchCommand::Send { .. } => Some("workbench send"),
        _ => None,
    };
    if let Some(operation) = operation {
        ensure_confirmed(args.options.yes(), operation)
            .map_err(|e| Failure::invalid(e.to_string()))?;
    }
    let (client, project) = connection(&args, child_context, config_path).await?;

    match args.command {
        WorkbenchCommand::List => encode(&client.cli_workbench_list(&project).await?),
        WorkbenchCommand::Start { target } => {
            let request = target.into_request(args.options.directory(), stdin)?;
            encode(&client.cli_workbench_start(&project, &request).await?)
        }
        WorkbenchCommand::Send { session_id, request_id } => {
            let text = read_message(stdin)?;
            let request = SendCliWorkbenchMessage { request_id, text };
            encode(&client.cli_workbench_send(&project, &session_id, &request).await?)
        }
        WorkbenchCommand::Status(delivery) | WorkbenchCommand::Read(delivery) => {
            encode(&receive(&client, &project, &delivery).await?)
        }
        WorkbenchCommand::Wait { delivery, timeout_secs } => {
            encode(&wait(&client, &project, &delivery, Duration::from_secs(timeout_secs)).await?)
        }
    }
}

fn read_message(stdin: &mut impl Read) -> Result<String, Failure> {
    let mut bytes = Vec::new();
    stdin
        .take(MAX_TEXT_BYTES + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| Failure::invalid("could not read message from stdin"))?;
    if bytes.len() as u64 > MAX_TEXT_BYTES {
        return Err(Failure::invalid(format!("message exceeds {MAX_TEXT_BYTES} UTF-8 bytes")));
    }
    let text = String::from_utf8(bytes).map_err(|_| Failure::invalid("message must use UTF-8"))?;
    if text.trim().is_empty() {
        return Err(Failure::invalid("message must not be blank"));
    }
    Ok(text)
}

fn read_initial_prompt(
    stdin: &mut impl Read,
    prompt_stdin: bool,
) -> Result<Option<String>, Failure> {
    let prompt = prompt_stdin.then(|| read_message(stdin)).transpose()?;
    if prompt.as_deref().is_some_and(|text| text.contains('\0')) {
        return Err(Failure::invalid("initial prompt must not contain NUL"));
    }
    Ok(prompt)
}

async fn receive(
    client: &GatewayClient,
    project: &str,
    delivery: &Delivery,
) -> Result<CliWorkbenchMessage, CliWorkbenchError> {
    client.cli_workbench_receive(project, &delivery.session_id, &delivery.request_id).await
}

async fn wait(
    client: &GatewayClient,
    project: &str,
    delivery: &Delivery,
    timeout: Duration,
) -> Result<CliWorkbenchMessage, Failure> {
    let deadline = Instant::now() + timeout;
    let mut message = timeout_at(deadline, receive(client, project, delivery))
        .await
        .map_err(|_| wait_timeout(None))??;
    while !message.is_settled()
        && !matches!(
            message.state,
            CliWorkbenchMessageState::PendingSubmission
                | CliWorkbenchMessageState::WaitingForApproval
        )
    {
        message = match timeout_at(
            deadline,
            client.cli_workbench_subscribe(
                project,
                &delivery.session_id,
                &delivery.request_id,
                message.revision,
            ),
        )
        .await
        {
            Ok(result) => result?,
            Err(_) => return Err(wait_timeout(Some(message))),
        };
    }
    Ok(message)
}

fn wait_timeout(message: Option<CliWorkbenchMessage>) -> Failure {
    let mut failure = Failure::new(
        CliWorkbenchErrorCode::TimedOut,
        "wait timed out; use status or read with the same session and request IDs",
    );
    failure.message = message.map(Box::new);
    failure
}

fn encode(value: &impl Serialize) -> Result<Value, Failure> {
    serde_json::to_value(value).map_err(|_| {
        Failure::new(CliWorkbenchErrorCode::GatewayFailure, "could not encode workbench response")
    })
}

#[cfg(test)]
#[path = "cli_workbench_tests.rs"]
mod tests;

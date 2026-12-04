//! Read-only Harn actor wiring, conditional on independent native model review.
use super::super::{AcpLaunchProfile, LinuxDriver};
use std::{
    fs,
    io::{self, Write},
    os::unix::fs::{DirBuilderExt, OpenOptionsExt},
    path::{Path, PathBuf},
    sync::Arc,
};

pub(super) fn driver() -> Option<LinuxDriver> {
    // Absence retains the existing UnsupportedCli and launch refusal paths.
    acp_agent_registry::reviewed_agent_command("harn").ok().flatten()?;
    Some(LinuxDriver {
        protocol: model_protocols::ModelProtocol::Chat,
        verify_host: |config| {
            anyhow::ensure!(
                config.args.is_empty()
                    && config
                        .env
                        .keys()
                        .all(|key| key == super::super::super::profile::REFERENCE_ENV),
                "Invalid Harn fixed host launch"
            );
            acp_agent_registry::verify_reviewed_agent_executable("harn", &config.command)
                .map_err(anyhow::Error::msg)
        },
        configure,
    })
}

pub(super) fn configure(
    profile: &mut AcpLaunchProfile,
    endpoint: &str,
    directory: &str,
) -> anyhow::Result<()> {
    let driver =
        driver().ok_or_else(|| anyhow::anyhow!("harn: no verified Linux session_model launch"))?;
    driver.verify("harn", profile.config())?;
    anyhow::ensure!(
        profile.model_has_connection
            && profile.model_supports_tool_call
            && !profile.model_alias.is_empty()
            && profile.managed_mcp.is_none(),
        "Harn requires a bound tool-capable Chat model without MCP"
    );
    let reference = super::super::super::profile::launch_reference(profile.binding.identity())?;
    anyhow::ensure!(
        profile.config().env.get(super::super::super::profile::REFERENCE_ENV) == Some(&reference),
        "Harn launch belongs to another model binding"
    );
    let endpoint = reqwest::Url::parse(endpoint)?;
    anyhow::ensure!(
        endpoint.scheme() == "http"
            && endpoint.host_str() == Some("127.0.0.1")
            && endpoint.port().is_some_and(|port| port != 0)
            && endpoint.path() == "/"
            && endpoint.username().is_empty()
            && endpoint.password().is_none()
            && endpoint.query().is_none()
            && endpoint.fragment().is_none(),
        "Invalid Harn private relay"
    );
    let upstream =
        std::net::SocketAddrV4::new(std::net::Ipv4Addr::LOCALHOST, endpoint.port().unwrap());
    let workspace = Path::new(directory).canonicalize()?;
    anyhow::ensure!(workspace.is_dir(), "Invalid Harn workspace");
    let config = profile.config().clone();
    let binding = profile.binding.clone();
    let model = profile.model_alias.clone();
    let provider = binding.identity().provider.clone();
    anyhow::ensure!(
        !provider.is_empty()
            && !provider.contains(['/', ':'])
            && !model.chars().any(char::is_control),
        "Invalid Harn provider/model selector"
    );
    let model_id = format!("{provider}/{model}");
    let providers = providers_config(&provider, &model_id, profile.model_output_limit)?;
    profile.harn_linux_session = Some(acp_client::HarnLinuxSession::new(
        reference,
        Arc::new(move |io, started, revoked| {
            Box::pin(run(
                config.clone(),
                workspace.clone(),
                upstream,
                binding.clone(),
                providers.clone(),
                io,
                started,
                revoked,
            ))
        }),
    ));
    profile.session_model_id = Some(model_id);
    Ok(())
}

pub(super) fn providers_config(
    provider: &str,
    model_id: &str,
    output_limit: u64,
) -> serde_json::Result<String> {
    const HARN_OUTPUT_DEFAULT: u64 = 16_384;
    let provider = serde_json::to_string(provider)?;
    let mut config = format!(
        "default_provider = {provider}\n[providers.{provider}]\n\
         base_url = \"http://127.0.0.1:1/v1\"\nchat_endpoint = \"/chat/completions\"\n\
         auth_style = \"bearer\"\nauth_env = \"SHIJU_HARN_RELAY_TOKEN\"\n"
    );
    if output_limit > 0 {
        // Harn uses a route-specific generation default before constructing its Chat request.
        let selector = serde_json::to_string(model_id)?;
        let cap = output_limit.min(HARN_OUTPUT_DEFAULT);
        config.push_str(&format!("[model_defaults.{selector}]\nmax_tokens = {cap}\n"));
    }
    Ok(config)
}

async fn run(
    config: agent_config::schema::AcpAgentConfig,
    workspace: PathBuf,
    upstream: std::net::SocketAddrV4,
    binding: Arc<model_transport::RelayBinding>,
    providers: String,
    mut io: tokio::io::DuplexStream,
    started: tokio::sync::oneshot::Sender<u32>,
    revoked: tokio::sync::oneshot::Receiver<()>,
) -> io::Result<()> {
    let result = async {
        if binding.cancelled().is_cancelled() { return Err(io::Error::other("Harn model binding was revoked")); }
        // The ordinary host verifier repeats install, engine and model-isolation
        // review at the last point before deriving the exact native executable.
        acp_agent_registry::verify_reviewed_agent_executable("harn", &config.command).map_err(io::Error::other)?;
        let native = Path::new(&config.command).canonicalize()?.with_file_name("harn-native");
        let stage = tempfile::Builder::new().prefix("shiju-harn-session-").tempdir()?;
        let root = stage.path().canonicalize()?;
        for name in ["workspace", "state", "config"] { fs::DirBuilder::new().mode(0o700).create(root.join(name))?; }
        let private_config = root.join("config");
        write(&private_config.join("harn.json"), &serde_json::to_vec(&serde_json::json!({
            "schema":1,"token":binding.bearer_token()
        })).map_err(io::Error::other)?)?;
        write(&private_config.join("providers.toml"), providers.as_bytes())?;
        write(&private_config.join("agent.harn"), include_bytes!("../../../../../../../patches/acp-model-source/harn/agent.harn"))?;
        let relay = acp_host_io::isolated_stdio::PrivateStdioRelay::start(upstream)?;
        let mut worker = acp_host_io::isolated_stdio::harn::Worker::spawn(&native, &workspace,
            &root.join("workspace"), &root.join("state"), &private_config, relay.socket_path())?;
        let mut stream = worker.take_stream().ok_or_else(|| io::Error::other("Missing Harn control stream"))?;
        let pid = worker.id().ok_or_else(|| io::Error::other("Harn supervisor did not start"))?;
        let _ = started.send(pid);
        let cancelled = binding.cancelled();
        let outcome = tokio::select! {
            biased;
            _ = cancelled.cancelled() => Ok(()),
            _ = revoked => Ok(()),
            result = tokio::io::copy_bidirectional(&mut io, &mut stream) => result.map(|_| ()),
        };
        let cleanup = worker.cancel().await;
        relay.shutdown().await;
        outcome.and(cleanup)
    }.await;
    binding.revoke();
    result
}

fn write(path: &Path, bytes: &[u8]) -> io::Result<()> {
    fs::OpenOptions::new().write(true).create_new(true).mode(0o600).open(path)?.write_all(bytes)
}

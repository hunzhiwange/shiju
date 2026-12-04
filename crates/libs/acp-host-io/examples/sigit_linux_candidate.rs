//! Run a private siGit candidate with the production supervisor and test relays.
//! Usage: <stage> <loopback-model-port>, <stage> --unix-sockets <model> <mcp>,
//! or <stage> --skill-snapshot <model>. In Unix modes the caller owns the listeners.
#[cfg(all(
    target_os = "linux",
    target_env = "gnu",
    any(target_arch = "aarch64", target_arch = "x86_64")
))]
#[tokio::main(flavor = "current_thread")]
async fn main() -> std::io::Result<()> {
    use acp_host_io::isolated_stdio::{
        PrivateStdioRelay, RestrictedStdioPaths, prepare_restricted_stdio,
    };
    use std::{
        io::{Error, ErrorKind},
        net::{Ipv4Addr, SocketAddrV4},
        path::PathBuf,
        process::Stdio,
        time::Duration,
    };

    let mut args = std::env::args_os().skip(1);
    let stage = PathBuf::from(args.next().ok_or(ErrorKind::InvalidInput)?);
    if !stage.is_absolute() || stage.canonicalize()? != stage {
        return Err(ErrorKind::InvalidInput.into());
    }
    let args: Vec<_> = args.collect();
    let (relay, model_socket, mcp_socket, skills) = match args.as_slice() {
        [port] => {
            let port = port
                .to_str()
                .and_then(|value| value.parse::<u16>().ok())
                .filter(|port| *port != 0)
                .ok_or(ErrorKind::InvalidInput)?;
            let relay = PrivateStdioRelay::start(SocketAddrV4::new(Ipv4Addr::LOCALHOST, port))?;
            let socket = relay.socket_path().to_owned();
            (Some(relay), socket, None, None)
        }
        [flag, model, mcp] if flag == "--unix-sockets" => {
            (None, PathBuf::from(model), Some(PathBuf::from(mcp)), None)
        }
        [flag, model] if flag == "--skill-snapshot" => {
            (None, PathBuf::from(model), None, Some(stage.join("skills")))
        }
        _ => return Err(ErrorKind::InvalidInput.into()),
    };
    let workspace = stage.join("workspace");
    if (mcp_socket.is_some() || skills.is_some()) && workspace.read_dir()?.next().is_some() {
        return Err(Error::new(
            ErrorKind::InvalidInput,
            "siGit tool candidate requires an empty workspace",
        ));
    }
    let libraries = stage.join("libraries");
    let loader =
        if cfg!(target_arch = "x86_64") { "ld-linux-x86-64.so.2" } else { "ld-linux-aarch64.so.1" };
    let mut command = prepare_restricted_stdio(
        &libraries.join(loader),
        &[
            "--inhibit-cache".into(),
            "--library-path".into(),
            "/app/libraries".into(),
            "/app/package/sigit".into(),
            "--acp".into(),
        ],
        RestrictedStdioPaths {
            state: Some(&stage.join("state")),
            config: Some(&stage.join("config")),
            package: Some(&stage.join("package")),
            libraries: Some(&libraries),
            model_socket: Some(&model_socket),
            mcp_socket: mcp_socket.as_deref(),
            skills: skills.as_deref(),
            threads_only: true,
            ..RestrictedStdioPaths::new(&workspace)
        },
    )?;
    command.stdin(Stdio::inherit()).stdout(Stdio::inherit()).stderr(Stdio::inherit());
    let mut child = command.spawn()?;
    let status = match tokio::time::timeout(Duration::from_secs(120), child.wait()).await {
        Ok(status) => status?,
        Err(error) => {
            child.kill().await?;
            return Err(Error::new(ErrorKind::TimedOut, error));
        }
    };
    if let Some(relay) = relay {
        relay.shutdown().await;
        if model_socket.try_exists()? {
            return Err(Error::other("siGit candidate relay socket survived shutdown"));
        }
    }
    if !status.success() {
        return Err(Error::other(format!("siGit sandbox exited with {status}")));
    }
    Ok(())
}

#[cfg(not(all(
    target_os = "linux",
    target_env = "gnu",
    any(target_arch = "aarch64", target_arch = "x86_64")
)))]
fn main() {
    eprintln!("The siGit candidate probe requires GNU Linux aarch64 or x86_64.");
    std::process::exit(1);
}

//! Run the private siGit candidate with the production supervisor and synthetic model relay.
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
    let port = args
        .next()
        .and_then(|value| value.to_str()?.parse::<u16>().ok())
        .filter(|port| *port != 0)
        .ok_or(ErrorKind::InvalidInput)?;
    if args.next().is_some() || !stage.is_absolute() || stage.canonicalize()? != stage {
        return Err(ErrorKind::InvalidInput.into());
    }
    let relay = PrivateStdioRelay::start(SocketAddrV4::new(Ipv4Addr::LOCALHOST, port))?;
    let relay_socket = relay.socket_path().to_owned();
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
            model_socket: Some(&relay_socket),
            threads_only: true,
            ..RestrictedStdioPaths::new(&stage.join("workspace"))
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
    relay.shutdown().await;
    if relay_socket.try_exists()? {
        return Err(Error::other("siGit candidate relay socket survived shutdown"));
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

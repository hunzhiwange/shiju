//! Launch a review candidate through the real VT Code sandbox before release pinning.
#[cfg(all(
    target_os = "linux",
    target_env = "gnu",
    any(target_arch = "x86_64", target_arch = "aarch64")
))]
fn main() -> Result<std::process::ExitCode, Box<dyn std::error::Error>> {
    use acp_host_io::isolated_stdio::vtcode_linux_command;
    use std::{
        io,
        path::Path,
        process::{ExitCode, Stdio},
    };

    let args: Vec<_> = std::env::args_os().skip(1).collect();
    if args == ["--config", "/run/shiju/vtcode.toml", "acp"] {
        check_readonly_mounts()?;
        return Ok(ExitCode::SUCCESS);
    }
    let [entry, socket, config] = args.as_slice() else {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "expected candidate, socket and config paths",
        )
        .into());
    };
    let mut command =
        vtcode_linux_command(Path::new(entry), Path::new(socket), Path::new(config))?.into_std();
    let mut child = command
        .stdin(Stdio::inherit())
        .stdout(Stdio::inherit())
        .stderr(Stdio::inherit())
        .spawn()?;
    eprintln!("sandbox_pid={}", child.id());
    Ok(ExitCode::from(child.wait()?.code().unwrap_or(1) as u8))
}

#[cfg(all(
    target_os = "linux",
    target_env = "gnu",
    any(target_arch = "x86_64", target_arch = "aarch64")
))]
fn check_readonly_mounts() -> std::io::Result<()> {
    use std::{fs, io, os::unix::net::UnixStream};

    let config = "/run/shiju/vtcode.toml";
    let contents = fs::read_to_string(config)?;
    if !contents.starts_with("# shiju-relay-bearer = ")
        || std::env::var_os("SHIJU_VTCODE_RELAY_TOKEN").is_some()
    {
        return Err(io::Error::other("unexpected sandbox credential placement"));
    }
    for path in [config, "/tmp/work/vtcode-probe-write"] {
        let error = fs::OpenOptions::new().write(true).create(true).truncate(false).open(path);
        if !matches!(error, Err(error) if error.raw_os_error() == Some(libc::EROFS)) {
            return Err(io::Error::other(
                "sandbox accepted a write or returned an unexpected error",
            ));
        }
    }
    UnixStream::connect("/run/shiju/relay.sock")?;
    println!("vtcode-readonly-mounts-verified");
    Ok(())
}

#[cfg(not(all(
    target_os = "linux",
    target_env = "gnu",
    any(target_arch = "x86_64", target_arch = "aarch64")
)))]
fn main() {
    eprintln!("VT Code candidate sandbox requires Linux GNU x86_64 or aarch64");
    std::process::exit(2);
}

use std::{ffi::OsString, path::PathBuf, process::Stdio};
use process_sandbox::bubblewrap::{restricted_stdio_command, RestrictedStdioPaths};
fn main() -> std::io::Result<()> {
    let mut input = std::env::args_os().skip(1);
    let candidate = PathBuf::from(input.next().expect("candidate"));
    let staging = PathBuf::from(input.next().expect("staging"));
    let code = std::fs::read_to_string(input.next().expect("probe source"))?;
    let mode = input.next().expect("mode");
    assert!(input.next().is_none());
    let workspace = staging.join("workspace");
    let state = staging.join("state");
    let package = candidate.join("package");
    let libraries = candidate.join("libraries");
    let config = staging.join("config");
    let skills = staging.join("skills");
    let socket = staging.join("relay.sock");
    let loader = libraries.join(if cfg!(target_arch="aarch64") {"ld-linux-aarch64.so.1"} else {"ld-linux-x86-64.so.2"});
    let mut paths = RestrictedStdioPaths::new(&workspace);
    paths.state = Some(&state); paths.package = Some(&package); paths.libraries = Some(&libraries);
    paths.threads_only = true;
    let args: Vec<OsString> = if mode == "vendor" {
        paths.config = Some(&config); paths.skills = Some(&skills); paths.model_socket = Some(&socket);
        ["--inhibit-cache", "--library-path", "/app/libraries", "/app/package/node", "/app/package/linux-launch.mjs", "--acp"].into_iter().map(Into::into).collect()
    } else {
        ["--inhibit-cache", "--library-path", "/app/libraries", "/app/package/node", "-e"].into_iter().map(Into::into).chain([code.into(), mode]).collect()
    };
    let mut child = restricted_stdio_command(&loader, &args, paths)?;
    let status = child.stdin(Stdio::inherit()).stdout(Stdio::inherit()).stderr(Stdio::inherit()).status()?;
    std::process::exit(status.code().unwrap_or(1));
}

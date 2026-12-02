//! JSON Stream is upstream-only; stdout exposes ACP JSON-RPC exclusively.
use std::ffi::OsStr;

#[tokio::main(flavor = "current_thread")]
async fn main() {
    let mut args = std::env::args_os().skip(1);
    match args.next().as_deref() {
        None => {}
        Some(flag) if flag == OsStr::new("--version") && args.next().is_none() => {
            println!("aionrs-acp {}", env!("CARGO_PKG_VERSION"));
            return;
        }
        Some(_) => {
            eprintln!("aionrs-acp accepts no arguments; configure the model through the environment");
            std::process::exit(2);
        }
    }
    #[cfg(windows)]
    // A partial managed binding must not fall through to the unrestricted CLI.
    if [
        "SHIJU_AIONRS_SANDBOX",
        "SHIJU_AIONRS_MCP",
        "SHIJU_AIONRS_MCP_TOKEN",
        "SHIJU_AIONRS_STATE",
        "SHIJU_AIONRS_SKILL_ROOT",
        "SHIJU_AIONRS_WORKSPACE",
        "SHIJU_AIONRS_WRITE_ROOT",
        "SHIJU_AIONRS_READ_ONLY_SKILLS",
    ]
    .iter()
    .any(|key| std::env::var_os(key).is_some())
    {
        eprintln!("aionrs managed execution requires a reviewed Windows isolation transport");
        std::process::exit(1);
    }
    if acp_server::server::serve_with_io(
        acp_server::aionrs::AionrsBackend::default(), tokio::io::stdin(), tokio::io::stdout(),
    ).await.is_err() {
        eprintln!("aionrs ACP connection failed");
        std::process::exit(1);
    }
}

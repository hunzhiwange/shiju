#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = std::env::args_os().skip(1);
    if args.next().is_some_and(|arg| arg == "--build-version") && args.next().is_none() {
        println!("vw-acp {}", env!("CARGO_PKG_VERSION"));
        return Ok(());
    }

    acp_cli_app::run(acp_cli_model::version::VersionSource {
        package_name: env!("CARGO_PKG_NAME"),
        package_version: env!("CARGO_PKG_VERSION"),
        module_dir: concat!(env!("CARGO_MANIFEST_DIR"), "/src"),
    })
    .await
}

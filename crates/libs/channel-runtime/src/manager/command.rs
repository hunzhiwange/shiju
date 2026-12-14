use super::*;
use agent_config::runtime_schema::ChannelsConfigExt;

pub async fn handle_command(command: ChannelCommands, config: &Config) -> Result<()> {
    match command {
        ChannelCommands::Start => {
            anyhow::bail!("Start must be handled in main.rs (requires async runtime)")
        }
        ChannelCommands::Doctor => {
            anyhow::bail!("Doctor must be handled in main.rs (requires async runtime)")
        }
        ChannelCommands::List => {
            println!("Channels:");
            println!("  ✅ CLI (always available)");

            for (channel, configured) in config.channels_config.channels() {
                println!("  {} {}", if configured { "✅" } else { "❌" }, channel.name());
            }

            if !cfg!(feature = "channel-lark") {
                println!(
                    "  ℹ️ Feishu channel support is disabled in this build (enable `channel-lark`)."
                );
            }

            println!("\nTo start channels: shiju channel start");
            println!("To check health:    shiju channel doctor");
            Ok(())
        }
        ChannelCommands::Add { channel_type, config: _ } => {
            anyhow::bail!("Channel type '{channel_type}' is not supported in this build.")
        }
        ChannelCommands::Remove { name } => {
            anyhow::bail!(
                "Remove channel '{name}' — edit {} directly",
                config.config_path.display()
            )
        }
    }
}

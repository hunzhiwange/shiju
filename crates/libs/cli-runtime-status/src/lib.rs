use anyhow::Result;
use vw_agent::config::Config;
use vw_agent::config::schema::ChannelsConfigExt;
use vw_agent::{memory, provider::provider};

pub fn show_status(config: &Config, version: &str) -> Result<()> {
    println!("ShiJu Status");
    println!();
    println!("Version:     {}", version);
    println!("Workspace:   {}", config.workspace_dir.display());
    println!("Config:      {}", config.config_path.display());
    println!();
    println!(
        "🤖 Provider:      {}",
        config.default_provider.as_deref().unwrap_or("openrouter")
    );
    println!(
        "   Model:         {}",
        config.default_model.as_deref().unwrap_or("(default)")
    );
    println!("📊 Observability:  {}", config.observability.backend);
    println!(
        "🧾 Trace storage:  {} ({})",
        config.observability.runtime_trace_mode, config.observability.runtime_trace_path
    );
    println!("🛡️  Autonomy:      {:?}", config.autonomy.level);
    println!("Docker sandbox: {}", config.security.sandbox.enabled);
    let effective_memory_backend = memory::effective_memory_backend_name(
        &config.memory.backend,
        Some(&config.storage.provider.config),
    );
    println!(
        "Memory:         {} (auto-save: {})",
        effective_memory_backend,
        if config.memory.auto_save { "on" } else { "off" }
    );

    println!();
    println!("Security:");
    println!("  Workspace only:    {}", config.autonomy.workspace_only);
    println!(
        "  Allowed roots:     {}",
        if config.autonomy.allowed_roots.is_empty() {
            "(none)".to_string()
        } else {
            config.autonomy.allowed_roots.join(", ")
        }
    );
    println!("  Allowed commands:  {}", config.autonomy.allowed_commands.join(", "));
    println!();
    println!("Channels:");
    println!("  CLI:      ✅ always");
    for (channel, configured) in config.channels_config.channels() {
        println!(
            "  {:9} {}",
            channel.name(),
            if configured { "✅ configured" } else { "❌ not configured" }
        );
    }

    Ok(())
}

pub async fn show_providers(config: &Config) -> Result<()> {
    let provider_map = provider::list().await?;
    let mut providers = provider_map.values().collect::<Vec<_>>();
    providers.sort_by(|a, b| a.id.cmp(&b.id));
    let current = config
        .default_provider
        .as_deref()
        .unwrap_or("openrouter")
        .trim()
        .to_ascii_lowercase();
    println!("Supported providers ({} total):\n", providers.len());
    println!("  ID (use in config)  DESCRIPTION");
    println!("  ─────────────────── ───────────");
    for p in &providers {
        let is_active = p.id.eq_ignore_ascii_case(&current);
        let marker = if is_active { " (active)" } else { "" };
        println!("  {:<19} {}{}", p.id, p.name, marker);
    }
    println!("\n  custom:<URL>   Any OpenAI-compatible endpoint");
    println!("  anthropic-custom:<URL>  Any Anthropic-compatible endpoint");
    Ok(())
}

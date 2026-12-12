use super::DiagItem;
use agent_config::runtime::Config;
use agent_config::runtime_schema::ChannelsConfigExt;

pub(super) fn check_config_semantics(config: &Config, items: &mut Vec<DiagItem>) {
    let cat = "config";

    if config.config_path.exists() {
        items.push(DiagItem::ok(cat, format!("config file: {}", config.config_path.display())));
    } else {
        items.push(DiagItem::error(
            cat,
            format!("config file not found: {}", config.config_path.display()),
        ));
    }

    if let Some(ref provider) = config.default_provider {
        if let Some(reason) = provider_validation_error(provider) {
            items.push(DiagItem::error(
                cat,
                format!("default provider \"{provider}\" is invalid: {reason}"),
            ));
        } else {
            items.push(DiagItem::ok(cat, format!("provider \"{provider}\" is valid")));
        }
    } else {
        items.push(DiagItem::error(cat, "no default_provider configured"));
    }

    if config.default_provider.as_deref() != Some("ollama") {
        if config.api_key.is_some() {
            items.push(DiagItem::ok(cat, "API key configured"));
        } else {
            items.push(DiagItem::warn(
                cat,
                "no api_key set (may rely on env vars or provider defaults)",
            ));
        }
    }

    if config.default_model.is_some() {
        items.push(DiagItem::ok(
            cat,
            format!("default model: {}", config.default_model.as_deref().unwrap_or("?")),
        ));
    } else {
        items.push(DiagItem::warn(cat, "no default_model configured"));
    }

    if (0.0..=2.0).contains(&config.default_temperature) {
        items.push(DiagItem::ok(
            cat,
            format!("temperature {:.1} (valid range 0.0–2.0)", config.default_temperature),
        ));
    } else {
        items.push(DiagItem::error(
            cat,
            format!(
                "temperature {:.1} is out of range (expected 0.0–2.0)",
                config.default_temperature
            ),
        ));
    }

    let port = config.gateway.port;
    if port > 0 {
        items.push(DiagItem::ok(cat, format!("gateway port: {port}")));
    } else {
        items.push(DiagItem::error(cat, "gateway port is 0 (invalid)"));
    }

    for route in &config.model_routes {
        if route.hint.is_empty() {
            items.push(DiagItem::warn(cat, "model route with empty hint"));
        }
        if let Some(reason) = provider_validation_error(&route.provider) {
            items.push(DiagItem::warn(
                cat,
                format!(
                    "model route \"{}\" uses invalid provider \"{}\": {}",
                    route.hint, route.provider, reason
                ),
            ));
        }
        if route.model.is_empty() {
            items.push(DiagItem::warn(
                cat,
                format!("model route \"{}\" has empty model", route.hint),
            ));
        }
    }

    for route in &config.embedding_routes {
        if route.hint.trim().is_empty() {
            items.push(DiagItem::warn(cat, "embedding route with empty hint"));
        }
        if let Some(reason) = embedding_provider_validation_error(&route.provider) {
            items.push(DiagItem::warn(
                cat,
                format!(
                    "embedding route \"{}\" uses invalid provider \"{}\": {}",
                    route.hint, route.provider, reason
                ),
            ));
        }
        if route.model.trim().is_empty() {
            items.push(DiagItem::warn(
                cat,
                format!("embedding route \"{}\" has empty model", route.hint),
            ));
        }
        if route.dimensions.is_some_and(|value| value == 0) {
            items.push(DiagItem::warn(
                cat,
                format!("embedding route \"{}\" has invalid dimensions=0", route.hint),
            ));
        }
    }

    if let Some(hint) = config
        .memory
        .embedding_model
        .strip_prefix("hint:")
        .map(str::trim)
        .filter(|value| !value.is_empty())
        && !config.embedding_routes.iter().any(|route| route.hint.trim() == hint) {
            items.push(DiagItem::warn(
                cat,
                format!(
                    "memory.embedding_model uses hint \"{hint}\" but no matching [[embedding_routes]] entry exists"
                ),
            ));
        }

    let has_channel = config.channels_config.channels().iter().any(|(_, enabled)| *enabled);
    if has_channel {
        items.push(DiagItem::ok(cat, "at least one channel configured"));
    } else {
        items.push(DiagItem::warn(cat, "no channels configured"));
    }

    let mut agent_names: Vec<_> = config.agents.keys().collect();
    agent_names.sort();
    for name in agent_names {
        let agent = config.agents.get(name).expect("agent key derived from map keys");
        if !agent.enabled {
            continue;
        }
        if let Some(reason) = provider_validation_error(&agent.provider) {
            items.push(DiagItem::warn(
                cat,
                format!(
                    "agent \"{name}\" uses invalid provider \"{}\": {}",
                    agent.provider, reason
                ),
            ));
        }
    }
}

pub(super) fn provider_validation_error(name: &str) -> Option<String> {
    match agent_providers::create_provider(name, None) {
        Ok(_) => None,
        Err(err) => Some(err.to_string().lines().next().unwrap_or("invalid provider").into()),
    }
}

pub(super) fn embedding_provider_validation_error(name: &str) -> Option<String> {
    let normalized = name.trim();

    if normalized.eq_ignore_ascii_case("none")
        || normalized.eq_ignore_ascii_case("openai")
        || normalized.eq_ignore_ascii_case("alibaba")
        || normalized.eq_ignore_ascii_case("alibaba-cn")
    {
        return None;
    }

    let Some(url) = normalized.strip_prefix("custom:") else {
        return Some("supported values: none, openai, alibaba, alibaba-cn, custom:<url>".into());
    };

    let url = url.trim();
    if url.is_empty() {
        return Some("custom provider requires a non-empty URL after 'custom:'".into());
    }

    match reqwest::Url::parse(url) {
        Ok(parsed) if matches!(parsed.scheme(), "http" | "https") => None,
        Ok(parsed) => {
            Some(format!("custom provider URL must use http/https, got '{}'", parsed.scheme()))
        }
        Err(err) => Some(format!("invalid custom provider URL: {err}")),
    }
}
